//! Importer depuis Orca (spec J3 §5.6) : aperçu à blanc (`dry_run`), cases sur les projets et
//! les espaces dossier des groupes, puis import. Ré-importer n'ajoute que ce que Nyris ne connaît
//! pas (démon).

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, SharedString, Window, div, prelude::*, px};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::OrcaImportBucket::{
    Error as ERROR, Known as KNOWN, Missing as MISSING, New as NEW,
};
use nyris_runtime::client::{ClientError, Connection};

use super::trust::{enter_runs, first_focus};
use super::{call, error_text, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Une case : un projet, un espace dossier de groupe (`orca_id` sans `::`), ou les réglages des
/// agents (J6a, importés seulement cochés) ; les worktrees (`<repoId>::<chemin>`) suivent leur
/// projet, les groupes leurs membres.
fn has_box(item: &v1::OrcaImportItem) -> bool {
    matches!(item.kind.as_str(), "project" | "agent_settings")
        || (item.kind == "workspace" && !item.orca_id.contains("::"))
}

#[derive(Clone, Debug, PartialEq)]
struct Check {
    orca_id: String,
    project: bool,
    checked: bool,
    default: bool,
}

/// Cases de l'aperçu : `NEW` cochés, `MISSING` décochés, `KNOWN` et `ERROR` sans case. Le `NEW`
/// sans case fait toujours partie de l'import : les worktrees dont le dépôt est connu ou coché, et,
/// avec la sélection par défaut, les groupes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportSelection {
    checks: Vec<Check>,
    /// Groupes `NEW`.
    groups: usize,
    /// Worktrees et confiances `NEW` : `orca_id` de leur dépôt, et s'il est déjà connu de Nyris.
    worktrees: Vec<(String, bool)>,
}

impl ImportSelection {
    pub fn from_report(r: &v1::OrcaImportReport) -> Self {
        let checks = r
            .items
            .iter()
            .filter(|i| has_box(i) && matches!(i.bucket(), NEW | MISSING))
            .map(|i| Check {
                orca_id: i.orca_id.clone(),
                project: i.kind == "project",
                checked: i.bucket() == NEW,
                default: i.bucket() == NEW,
            })
            .collect();
        let known = |repo: &str| {
            r.items
                .iter()
                .any(|i| i.kind == "project" && i.orca_id == repo && i.bucket() == KNOWN)
        };
        let new = r.items.iter().filter(|i| i.bucket() == NEW);
        Self {
            checks,
            groups: new.clone().filter(|i| i.kind == "group").count(),
            worktrees: new
                .filter_map(|i| match i.kind.as_str() {
                    // Confiance des scripts (C6) : `orca_id` du dépôt, elle le suit.
                    "trust" => Some(i.orca_id.as_str()),
                    _ => i.orca_id.split_once("::").map(|(repo, _)| repo),
                })
                .map(|repo| (repo.to_owned(), known(repo)))
                .collect(),
        }
    }

    /// `None` : pas de case.
    pub fn checked(&self, orca_id: &str) -> Option<bool> {
        self.checks
            .iter()
            .find(|c| c.orca_id == orca_id)
            .map(|c| c.checked)
    }

    pub fn toggle(&mut self, orca_id: &str) {
        if let Some(c) = self.checks.iter_mut().find(|c| c.orca_id == orca_id) {
            c.checked = !c.checked;
        }
    }

    fn is_default(&self) -> bool {
        self.checks.iter().all(|c| c.checked == c.default)
    }

    /// Worktrees qui suivent leur dépôt : connu, ou coché.
    fn following(&self) -> impl Iterator<Item = &(String, bool)> {
        self.worktrees
            .iter()
            .filter(|(repo, known)| *known || self.checked(repo) == Some(true))
    }

    /// Groupes importés : tous les nouveaux avec la sélection par défaut ; avec une liste
    /// explicite, le démon ne prend que ceux de ses projets (non comptés ici).
    fn groups(&self) -> usize {
        if self.is_default() { self.groups } else { 0 }
    }

    /// Liste envoyée au démon. L'import n'apporterait rien : `None` (bouton désactivé ; une liste
    /// vide voudrait dire « tout le nouveau »). Sélection par défaut : `Some(vec![])`, tout le
    /// `NEW`. Sinon les cochés, plus les dépôts connus dont un worktree nouveau suit (le démon ne
    /// lit pas l'identifiant d'un worktree ni d'un groupe dans une liste explicite).
    pub fn orca_ids(&self) -> Option<Vec<String>> {
        if self.count() == 0 {
            return None;
        }
        if self.is_default() {
            return Some(Vec::new());
        }
        let mut ids: Vec<String> = self
            .checks
            .iter()
            .filter(|c| c.checked)
            .map(|c| c.orca_id.clone())
            .collect();
        for (repo, known) in self.following() {
            if *known && !ids.contains(repo) {
                ids.push(repo.clone());
            }
        }
        Some(ids)
    }

    /// Ce que l'import apporte (bouton « Importer (N) ») : cases cochées, worktrees qui suivent,
    /// groupes de la sélection par défaut.
    pub fn count(&self) -> usize {
        self.checks.iter().filter(|c| c.checked).count() + self.following().count() + self.groups()
    }

    /// Projets cochés (toast de fin).
    fn projects(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.checked && c.project)
            .count()
    }
}

/// « Importer depuis Orca… » : dialogue ouvert tout de suite, aperçu à blanc dedans.
pub fn import_from_orca(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    open(conn, window, cx);
}

enum Stage {
    Checking,
    NoProfile,
    Failed(String),
    Ready {
        report: v1::OrcaImportReport,
        selection: ImportSelection,
    },
}

pub(crate) struct ImportView {
    conn: Arc<Connection>,
    stage: Stage,
    /// Import en route : le bouton attend.
    importing: bool,
    /// Import refusé ; le dialogue reste ouvert.
    error: Option<String>,
}

impl ImportView {
    fn selection(&self) -> Option<&ImportSelection> {
        match &self.stage {
            Stage::Ready { selection, .. } => Some(selection),
            _ => None,
        }
    }
}

/// Le dialogue, « Vérification… » le temps de l'aperçu (profil par défaut, `user_data` vide). « Importer »
/// a le focus dès l'ouverture, même encore désactivé : Entrée ne fait rien avant l'aperçu.
pub(crate) fn open(conn: Arc<Connection>, window: &mut Window, cx: &mut App) -> Entity<ImportView> {
    let view = cx.new(|_| ImportView {
        conn: conn.clone(),
        stage: Stage::Checking,
        importing: false,
        error: None,
    });
    let (cancel, import) = (cx.focus_handle(), cx.focus_handle());
    let focus = first_focus(&import);
    window.open_dialog(cx, {
        let view = view.clone();
        move |dialog, window, cx| {
            focus(window, cx);
            let (ok_view, button_view) = (view.clone(), view.clone());
            let v = view.read(cx);
            let ready = v.selection().and_then(|s| s.orca_ids()).is_some();
            let n = v.selection().map_or(0, |s| s.count());
            let importing = v.importing;
            dialog
                .title("Importer depuis Orca")
                .keyboard(true)
                .w(px(560.))
                .child(view.clone())
                .on_ok(enter_runs(&cancel, move |window, cx| {
                    confirm(&ok_view, window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("orca-import-cancel")
                                .label("Annuler")
                                .track_focus(&cancel)
                                .debug_selector(|| "orca-import-cancel".into())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("orca-import-confirm")
                                .label(format!("Importer ({n})"))
                                .primary()
                                .disabled(!ready)
                                .track_focus(&import)
                                .loading(importing)
                                .debug_selector(|| "orca-import-confirm".into())
                                .on_click(move |_, window, cx| confirm(&button_view, window, cx)),
                        ),
                )
        }
    });
    let dry_run = call(cx, async move {
        conn.import_orca(v1::ImportOrca {
            dry_run: true,
            ..Default::default()
        })
        .await
    });
    let weak = view.downgrade();
    window
        .spawn(cx, async move |cx| {
            let stage = match dry_run.await {
                Ok(report) => Stage::Ready {
                    selection: ImportSelection::from_report(&report),
                    report,
                },
                Err(ClientError::Daemon(e)) if e.code == "orca_not_found" => Stage::NoProfile,
                Err(e) => Stage::Failed(error_text(&e)),
            };
            weak.update(cx, |v, cx| {
                v.stage = stage;
                cx.notify();
            })
            .ok();
        })
        .detach();
    view
}

/// « Importer (N) » ou Entrée (sauf sur « Annuler » focalisé) : import réel de la sélection ; fait : dialogue fermé, toasts du
/// compte et des avertissements. Rien de coché, ou import en route : rien.
fn confirm(view: &Entity<ImportView>, window: &mut Window, cx: &mut App) {
    let v = view.read(cx);
    let Some((ids, projects)) = v
        .selection()
        .filter(|_| !v.importing)
        .and_then(|s| Some((s.orca_ids()?, s.projects())))
    else {
        return;
    };
    let conn = v.conn.clone();
    view.update(cx, |v, cx| {
        v.importing = true;
        v.error = None;
        cx.notify();
    });
    let run = call(cx, async move {
        conn.import_orca(v1::ImportOrca {
            dry_run: false,
            orca_ids: ids,
            user_data: String::new(),
        })
        .await
    });
    let weak = view.downgrade();
    window
        .spawn(cx, async move |cx| match run.await {
            Ok(report) => {
                cx.update(|window, cx| {
                    // Fermé entre-temps (Échap) : le dialogue du dessus n'est pas le nôtre.
                    if weak.upgrade().is_some() {
                        window.close_dialog(cx);
                    }
                    imported(projects, &report.warnings, cx);
                })
                .ok();
            }
            Err(e) => {
                weak.update(cx, |v, cx| {
                    v.importing = false;
                    v.error = Some(error_text(&e));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
}

fn imported(projects: usize, warnings: &[String], cx: &mut App) {
    let s = if projects == 1 { "" } else { "s" };
    let done = match projects {
        // Seulement des espaces ou des groupes qui suivent.
        0 => "Import terminé".to_owned(),
        n => format!("{n} projet{s} importé{s}"),
    };
    show_toast(Notification::success(done), cx);
    if !warnings.is_empty() {
        show_toast(
            Notification::warning(warnings.join("\n")).title("Import d'Orca"),
            cx,
        );
    }
}

impl Render for ImportView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let note = |text: SharedString| div().text_sm().text_color(muted).child(text);
        // Contexte à lui (C7), comme tout dialogue de la barre.
        let body = v_flex()
            .key_context("ProjectDialog")
            .id("orca-import")
            .debug_selector(|| "orca-import".into())
            .max_h(px(420.))
            .overflow_y_scroll()
            .gap_2();
        let (report, selection) = match &self.stage {
            Stage::Checking => return body.child(note("Vérification…".into())),
            Stage::NoProfile => {
                return body.child(note("Aucun profil Orca sur cette machine.".into()));
            }
            Stage::Failed(message) => return body.child(note(message.clone().into())),
            Stage::Ready { report, selection } => (report, selection),
        };
        let mut body = body;
        let heading = |title: &'static str| {
            div()
                .pt_1()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(title)
        };
        let shown = |i: &v1::OrcaImportItem| -> String {
            [&i.name, &i.path, &i.orca_id]
                .into_iter()
                .find(|s| !s.is_empty())
                .cloned()
                .unwrap_or_default()
        };
        for (title, bucket) in [
            ("À importer", NEW),
            ("Absents du disque", MISSING),
            ("Déjà connus", KNOWN),
            ("Erreurs", ERROR),
        ] {
            let items: Vec<(usize, &v1::OrcaImportItem)> = report
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.bucket() == bucket && (bucket == ERROR || has_box(i)))
                .collect();
            if items.is_empty() {
                continue;
            }
            body = body.child(heading(title));
            for (n, item) in items {
                let id = item.orca_id.clone();
                let first: gpui::AnyElement = match selection.checked(&id) {
                    Some(checked) => Checkbox::new(("orca-item", n))
                        .label(shown(item))
                        .checked(checked)
                        .on_click(cx.listener(move |v, _: &bool, _, cx| {
                            if let Stage::Ready { selection, .. } = &mut v.stage {
                                selection.toggle(&id);
                                cx.notify();
                            }
                        }))
                        .into_any_element(),
                    None => div().text_sm().child(shown(item)).into_any_element(),
                };
                let selector = format!("orca-item-{}", item.orca_id);
                let mut row = v_flex()
                    .debug_selector(move || selector.clone())
                    .child(first);
                if !item.path.is_empty() && item.path != shown(item) {
                    row = row.child(
                        div()
                            .pl_6()
                            .text_xs()
                            .text_color(muted)
                            .child(item.path.clone()),
                    );
                }
                if !item.error.is_empty() {
                    row = row.child(
                        div()
                            .pl_6()
                            .text_xs()
                            .text_color(danger)
                            .child(item.error.clone()),
                    );
                }
                body = body.child(row);
            }
        }
        // Groupes et worktrees n'ont pas de case : ce qui suit vraiment, selon la sélection.
        let plural = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        let follow: Vec<String> = [
            plural(selection.groups(), "groupe", "groupes"),
            plural(selection.following().count(), "espace", "espaces"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !follow.is_empty() {
            body = body.child(note(
                format!("Suivent leurs projets : {}.", follow.join(", ")).into(),
            ));
        }
        if report.items.is_empty() {
            body = body.child(note("Rien à importer.".into()));
        }
        body.children(self.error.clone().map(|error| {
            div()
                .debug_selector(|| "orca-import-error".into())
                .text_sm()
                .text_color(danger)
                .child(error)
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use gpui::{EmptyView, Modifiers, TestAppContext, VisualTestContext, point};
    use gpui_kit::component::Root;
    use nyris_protocol::v1::{request::Method, response};
    use nyris_runtime::Paths;
    use nyris_ui::ThemeChoice;
    use v1::OrcaImportBucket::{Error, Known, Missing, New};

    use super::*;
    use crate::gpui_tokio::Tokio;
    use crate::test_support::fake_daemon_answering;

    fn item(kind: &str, id: &str, bucket: v1::OrcaImportBucket) -> v1::OrcaImportItem {
        v1::OrcaImportItem {
            orca_id: id.into(),
            kind: kind.into(),
            name: id.into(),
            path: format!("/orca/{id}"),
            bucket: bucket.into(),
            error: String::new(),
        }
    }

    /// Aperçu écrit à la main : deux nouveaux, un absent, un connu, une erreur, un groupe, un
    /// espace dossier de groupe (nouveau) et un worktree.
    fn report() -> v1::OrcaImportReport {
        v1::OrcaImportReport {
            dry_run: true,
            profile_id: "p".into(),
            items: vec![
                item("group", "g1", New),
                item("project", "r1", New),
                item("project", "r2", New),
                item("project", "r3", Missing),
                item("project", "r4", Known),
                item("project", "r5", Error),
                item("workspace", "f1", New),
                item("workspace", "r1::/p", New),
            ],
            warnings: Vec::new(),
        }
    }

    #[test]
    fn default_selection_checks_new_only() {
        let s = ImportSelection::from_report(&report());
        assert_eq!(s.checked("r1"), Some(true));
        assert_eq!(s.checked("f1"), Some(true), "espace dossier d'un groupe");
        assert_eq!(s.checked("r3"), Some(false), "absent du disque");
        assert_eq!(s.checked("r4"), None, "déjà connu");
        assert_eq!(s.checked("r5"), None, "erreur");
        assert_eq!(s.checked("g1"), None, "groupe");
        assert_eq!(s.orca_ids(), Some(vec![]));
    }

    #[test]
    fn changed_selection_is_explicit() {
        let mut s = ImportSelection::from_report(&report());
        s.toggle("r3");
        assert_eq!(s.checked("r3"), Some(true));
        let ids = ["r1", "r2", "r3", "f1"].map(String::from).to_vec();
        assert_eq!(s.orca_ids(), Some(ids));
        s.toggle("r3");
        assert_eq!(
            s.orca_ids(),
            Some(vec![]),
            "retour à la sélection par défaut"
        );
        s.toggle("r2");
        assert_eq!(s.orca_ids(), Some(["r1", "f1"].map(String::from).to_vec()));
    }

    #[test]
    fn nothing_checked_disables_import() {
        let mut s = ImportSelection::from_report(&report());
        for id in ["r1", "r2", "f1"] {
            s.toggle(id);
        }
        assert_eq!(s.orca_ids(), None);
        // Rien de nouveau dans l'aperçu : rien n'est coché, rien ne part.
        let known = v1::OrcaImportReport {
            items: vec![item("project", "r4", Known)],
            ..report()
        };
        assert_eq!(ImportSelection::from_report(&known).orca_ids(), None);
    }

    /// Réglages des agents (J6a) : une case cochée par défaut ; seuls nouveaux, ils ouvrent l'import ;
    /// décochés avec un projet coché, la liste explicite ne les nomme pas.
    #[test]
    fn agent_settings_have_a_box() {
        let only = v1::OrcaImportReport {
            items: vec![
                item("project", "r4", Known),
                item("agent_settings", "agents", New),
            ],
            ..report()
        };
        let mut s = ImportSelection::from_report(&only);
        assert_eq!(s.checked("agents"), Some(true));
        assert_eq!(s.count(), 1);
        assert_eq!(s.orca_ids(), Some(vec![]));
        s.toggle("agents");
        assert_eq!(s.orca_ids(), None, "décochés : rien à importer");
        let mut items = report().items;
        items.push(item("agent_settings", "agents", New));
        let mut s = ImportSelection::from_report(&v1::OrcaImportReport { items, ..report() });
        s.toggle("agents");
        assert_eq!(
            s.orca_ids(),
            Some(["r1", "r2", "f1"].map(String::from).to_vec())
        );
        s.toggle("agents");
        s.toggle("r1");
        assert_eq!(
            s.orca_ids(),
            Some(["r2", "f1", "agents"].map(String::from).to_vec())
        );
        // Déjà importés : sans case.
        let known = v1::OrcaImportReport {
            items: vec![item("agent_settings", "agents", Known)],
            ..report()
        };
        assert_eq!(ImportSelection::from_report(&known).checked("agents"), None);
    }

    /// Confiances d'Orca (C6) : celles d'un dépôt connu comptent et ouvrent l'import, celles d'un
    /// dépôt nouveau suivent sa case.
    #[test]
    fn trusts_count_like_worktrees() {
        let known = v1::OrcaImportReport {
            items: vec![item("project", "r4", Known), item("trust", "r4", New)],
            ..report()
        };
        let s = ImportSelection::from_report(&known);
        assert_eq!(s.count(), 1);
        assert_eq!(s.orca_ids(), Some(vec![]));
        let mut s = ImportSelection::from_report(&v1::OrcaImportReport {
            items: vec![item("project", "r1", New), item("trust", "r1", New)],
            ..report()
        });
        assert_eq!(s.count(), 2);
        s.toggle("r1");
        assert_eq!(s.count(), 0, "la confiance suit son dépôt décoché");
    }

    /// `orca_ids` reçus par le faux démon, un par import réel.
    type Sent = Arc<Mutex<Vec<Vec<String>>>>;

    /// Fenêtre à `Root` et faux démon qui rend `report()` à l'aperçu ; les `orca_ids` de chaque
    /// import réel sont notés.
    fn dialog(
        cx: &mut TestAppContext,
        report: fn() -> v1::OrcaImportReport,
    ) -> (
        &mut VisualTestContext,
        Entity<ImportView>,
        Sent,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
        });
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let seen = sent.clone();
        let report_of = report;
        let answer = move |method: Option<&Method>| match method {
            Some(Method::ImportOrca(req)) => {
                if !req.dry_run {
                    seen.lock().unwrap().push(req.orca_ids.clone());
                }
                response::Result::OrcaImportReport(v1::OrcaImportReport {
                    dry_run: req.dry_run,
                    warnings: vec!["icône ignorée".into()],
                    ..report_of()
                })
            }
            _ => response::Result::Error(v1::Error {
                code: "unknown_method".into(),
                message: String::new(),
            }),
        };
        let conn = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(fake_daemon_answering(
                paths,
                &[nyris_protocol::CAP_PROJECT],
                answer,
            ));
        let (_, vcx) =
            cx.add_window_view(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let view = vcx.update(|window, cx| open(Arc::new(conn), window, cx));
        let deadline = Instant::now() + Duration::from_secs(20);
        while !view.read_with(vcx, |v, _| matches!(v.stage, Stage::Ready { .. })) {
            assert!(Instant::now() < deadline, "aperçu jamais reçu");
            std::thread::sleep(Duration::from_millis(20));
            vcx.run_until_parked();
        }
        (vcx, view, sent, dir)
    }

    fn click(cx: &mut VisualTestContext, selector: &str) {
        let b = cx.debug_bounds(selector.to_owned().leak()).expect("absent");
        // La case est au début de sa ligne.
        cx.simulate_click(
            point(b.origin.x + px(8.), b.origin.y + px(8.)),
            Modifiers::none(),
        );
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// Libellé du bouton « Importer », et s'il se clique, lus dans l'arbre d'accessibilité.
    fn import_button(cx: &mut VisualTestContext) -> (String, bool) {
        fn find(v: &serde_json::Value) -> Option<&serde_json::Value> {
            if v["element_id"]
                .as_str()
                .is_some_and(|id| id.contains("orca-import-confirm"))
            {
                return Some(v);
            }
            v.as_object()?.values().find_map(find)
        }
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let aria = &find(&tree).expect("bouton « Importer »")["aria"];
        let clickable = aria["on_action"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == "Click"));
        (
            aria["label"].as_str().unwrap_or_default().to_owned(),
            clickable,
        )
    }

    fn shown(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    /// Tout décoché : « Importer » ne part pas (ni clic ni Entrée), le dialogue reste ouvert. Un
    /// absent coché : seule la liste explicite part ; fait, dialogue fermé, toasts du compte et des
    /// avertissements.
    #[gpui::test]
    fn import_dialog_sends_only_a_selection(cx: &mut TestAppContext) {
        let (cx, view, sent, _dir) = dialog(cx, report);
        assert!(
            cx.debug_bounds("orca-item-r4").is_some(),
            "déjà connu montré"
        );
        assert!(cx.debug_bounds("orca-item-r5").is_some(), "erreur montrée");
        for id in ["r1", "r2", "f1"] {
            click(cx, &format!("orca-item-{id}"));
        }
        let ids = view.read_with(cx, |v, _| v.selection().unwrap().orca_ids());
        assert_eq!(ids, None, "tout décoché");
        assert_eq!(
            import_button(cx),
            ("Importer (0)".into(), false),
            "désactivé"
        );
        click(cx, "orca-import-confirm");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(shown(cx), "dialogue ouvert");
        assert!(sent.lock().unwrap().is_empty(), "rien importé");
        assert!(!view.read_with(cx, |v, _| v.importing));

        click(cx, "orca-item-r3");
        assert_eq!(import_button(cx), ("Importer (1)".into(), true));
        click(cx, "orca-import-confirm");
        let deadline = Instant::now() + Duration::from_secs(20);
        while shown(cx) {
            assert!(Instant::now() < deadline, "jamais fermé");
            std::thread::sleep(Duration::from_millis(20));
            cx.run_until_parked();
        }
        assert_eq!(*sent.lock().unwrap(), [vec!["r3".to_owned()]]);
        cx.update(|window, cx| {
            assert_eq!(window.notifications(cx).len(), 2, "compte, avertissements")
        });
    }

    /// Entrée à l'ouverture importe la sélection proposée ; sur « Annuler » focalisé, rien.
    #[gpui::test]
    fn enter_imports_unless_on_cancel(cx: &mut TestAppContext) {
        use crate::sidebar::new_workspace::tests::{press, wait_for};
        let (cx, view, sent, _dir) = dialog(cx, report);
        press(cx, "shift-tab");
        press(cx, "enter");
        assert!(!shown(cx), "annulé");
        assert!(!view.read_with(cx, |v, _| v.importing));
        assert!(sent.lock().unwrap().is_empty());
        cx.executor().advance_clock(Duration::from_secs(1));

        let conn = view.read_with(cx, |v, _| v.conn.clone());
        let view = cx.update(|window, cx| open(conn, window, cx));
        // Aperçu pas encore reçu : Entrée ne fait rien, et ne ferme pas.
        view.update(cx, |v, _| v.stage = Stage::Checking);
        press(cx, "enter");
        assert!(shown(cx), "vérification");
        wait_for(cx, "aperçu", |cx| {
            view.read_with(cx, |v, _| v.selection().is_some())
        });
        press(cx, "enter");
        wait_for(cx, "fermé", |cx| !shown(cx));
        assert_eq!(*sent.lock().unwrap(), [Vec::<String>::new()]);
    }

    /// Ré-import où le seul nouveau est un worktree d'un dépôt connu.
    fn reimport() -> v1::OrcaImportReport {
        v1::OrcaImportReport {
            items: vec![
                item("project", "r4", Known),
                item("workspace", "r4::/w", New),
                item("project", "r3", Missing),
            ],
            ..report()
        }
    }

    /// Sans case, le nouveau part quand même : bouton actif, compté ; la liste par défaut reste
    /// vide. Une liste explicite y ajoute le dépôt connu (le démon n'y lit pas les worktrees).
    #[test]
    fn boxless_new_items_are_imported() {
        let mut s = ImportSelection::from_report(&reimport());
        assert_eq!(s.checked("r4::/w"), None);
        assert_eq!(s.count(), 1);
        assert_eq!(s.orca_ids(), Some(vec![]));
        s.toggle("r3");
        assert_eq!(s.count(), 2);
        assert_eq!(s.orca_ids(), Some(["r3", "r4"].map(String::from).to_vec()));
        // Groupe nouveau seul : il part avec la sélection par défaut.
        let group = v1::OrcaImportReport {
            items: vec![item("group", "g1", New)],
            ..report()
        };
        let g = ImportSelection::from_report(&group);
        assert_eq!((g.count(), g.orca_ids()), (1, Some(vec![])));
        // Worktree d'un dépôt nouveau décoché : il ne suit pas.
        let mut d = ImportSelection::from_report(&report());
        for id in ["r1", "r2", "f1"] {
            d.toggle(id);
        }
        assert_eq!(d.count(), 0);
    }

    /// GPUI : le ré-import d'un seul worktree active « Importer (1) » et envoie la liste vide.
    #[gpui::test]
    fn reimport_of_a_worktree_is_enabled(cx: &mut TestAppContext) {
        let (cx, _view, sent, _dir) = dialog(cx, reimport);
        assert_eq!(import_button(cx), ("Importer (1)".into(), true));
        click(cx, "orca-import-confirm");
        let deadline = Instant::now() + Duration::from_secs(20);
        while shown(cx) {
            assert!(Instant::now() < deadline, "jamais fermé");
            std::thread::sleep(Duration::from_millis(20));
            cx.run_until_parked();
        }
        assert_eq!(*sent.lock().unwrap(), [Vec::<String>::new()]);
    }

    #[test]
    fn worktree_items_follow_project() {
        let s = ImportSelection::from_report(&report());
        assert_eq!(s.checked("r1::/p"), None);
        let mut s2 = s.clone();
        s2.toggle("r1::/p");
        assert_eq!(s2, s, "pas de case : rien ne change");
    }
}
