//! Dialogue « Nouvel espace » (⌘N, « + » ; spec J3 §5.7). Le démon fait foi : le dialogue envoie
//! `WorkspaceCreate` et se ferme ; la ligne en attente vient de l'instantané, et l'espace créé
//! devient actif à la fin si l'utilisateur n'a pas changé d'espace entre-temps (C7). Le dialogue est
//! construit de ses données (`CreatePreview`), sans démon dans les tests (C13).

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Action as _, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, SharedString,
    Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use nyris_protocol::v1;
use nyris_protocol::v1::operation_done::Outcome;
use nyris_runtime::client::{ClientError, Connection};

use super::operations::{self, Claim};
use super::text_order::compare_text;
use super::{call, error_text, menu, model, plan, project_conn};
use crate::commands::NewWorkspace as NewWorkspaceAction;
use crate::keymap::shortcut_text;
use crate::menus::show_toast;
use crate::shell::Shell;

/// Aperçu relu après la dernière frappe.
const DEBOUNCE: Duration = Duration::from_millis(150);
/// Références montrées par « Partir de » et l'onglet « Branche ».
const REFS: usize = 25;

/// Lance la création : `activate` si l'espace doit s'afficher à la fin. Rend l'issue de la
/// requête (l'opération lancée, ou le refus du démon).
pub(crate) type Launch =
    Rc<dyn Fn(v1::WorkspaceCreate, bool, &mut Window, &mut App) -> Task<Result<(), ClientError>>>;

/// Une entrée de liste : projet ou espace parent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choice {
    id: String,
    name: String,
}

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.name.clone().into()
    }

    fn value(&self) -> &String {
        &self.id
    }
}

type ChoiceSelect = Entity<SelectState<SearchableVec<Choice>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Name,
    Branch,
}

/// Champs du formulaire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Existing,
    Base,
    Branch,
    Note,
}

/// Valeurs des champs, relues à chaque frappe : `request()` reste pure.
#[derive(Clone, Debug, Default, PartialEq)]
struct Form {
    name: String,
    existing: String,
    base: String,
    branch: String,
    parent: String,
    note: String,
}

/// Données du dialogue : projets où créer (ceux qui ont un emplacement local), projet choisi,
/// espaces candidats au rôle de parent, aperçu du démon.
pub(crate) struct Init {
    pub projects: Vec<Choice>,
    pub project_id: String,
    pub spaces: Vec<(String, Choice)>,
    pub preview: v1::CreatePreview,
}

impl Init {
    pub(crate) fn new(
        snap: &v1::ProjectSnapshot,
        project_id: &str,
        preview: v1::CreatePreview,
    ) -> Self {
        let mut projects: Vec<Choice> = snap
            .projects
            .iter()
            .filter(|p| has_location(p))
            .map(|p| Choice {
                id: p.id.clone(),
                name: p.name.clone(),
            })
            .collect();
        projects.sort_by(|a, b| compare_text(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        let spaces = snap
            .workspaces
            .iter()
            .filter(|w| !w.project_id.is_empty() && w.gone_at.is_none())
            .map(|w| {
                let choice = Choice {
                    id: w.id.clone(),
                    name: plan::label(w),
                };
                (w.project_id.clone(), choice)
            })
            .collect();
        Self {
            projects,
            project_id: project_id.into(),
            spaces,
            preview,
        }
    }
}

/// Un emplacement local présent sur le disque.
fn has_location(p: &v1::Project) -> bool {
    p.checkouts.iter().any(|c| !c.missing)
}

/// Projet proposé : celui de l'espace affiché, sinon le premier (par nom) qui a un emplacement.
pub(crate) fn default_project(snap: &v1::ProjectSnapshot, current: &str) -> Option<String> {
    let eligible = |id: &str| snap.projects.iter().any(|p| p.id == id && has_location(p));
    snap.workspaces
        .iter()
        .find(|w| w.id == current && eligible(&w.project_id))
        .map(|w| w.project_id.clone())
        .or_else(|| {
            Init::new(snap, "", Default::default())
                .projects
                .first()
                .map(|c| c.id.clone())
        })
}

/// ⌘N et « + » (gestionnaire racine) : rien sous un dialogue ; hors ligne ou démon trop ancien,
/// un toast. Projet : celui que vise la barre (ligne sélectionnée, liste focalisée), sinon celui de
/// l'espace affiché.
pub fn new_workspace(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let project = menu::project(shell, window, cx).map(|p| p.id);
    open(shell, project, model::worktree_supported(&conn), window, cx);
}

/// Ouvre le dialogue sur `project_id` (`None`, ou projet sans emplacement : celui de l'espace
/// affiché), aperçu lu d'abord. `supported` : l'appelant a vu `CAP_WORKTREE` (C13) ; sinon un
/// toast, aucun dialogue.
pub fn open(
    shell: &Shell,
    project_id: Option<String>,
    supported: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if window.has_active_dialog(cx) {
        return;
    }
    if !supported {
        operations::unavailable(cx);
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let snap = shell
        .projects
        .read(cx)
        .snapshot()
        .cloned()
        .unwrap_or_default();
    let eligible = |id: &String| snap.projects.iter().any(|p| p.id == *id && has_location(p));
    let project = project_id
        .filter(eligible)
        .or_else(|| default_project(&snap, &shell.current_space(cx)));
    let Some(project) = project else {
        struct NoProject;
        show_toast(
            Notification::info("Aucun projet où créer un espace : ajoutez-en un (⌘O)")
                .id::<NoProject>(),
            cx,
        );
        return;
    };
    let launch = launcher(cx.weak_entity(), conn.clone());
    let req = v1::WorkspaceCreatePreview {
        project_id: project.clone(),
        ..Default::default()
    };
    cx.spawn_in(window, async move |_, cx| {
        let preview = {
            let conn = conn.clone();
            call(cx, async move { conn.workspace_create_preview(req).await }).await
        };
        cx.update(|window, cx| match preview {
            // Un autre dialogue ouvert pendant la lecture : il garde la place.
            Ok(_) if window.has_active_dialog(cx) => {}
            Ok(preview) => show(
                Init::new(&snap, &project, preview),
                Some(conn),
                launch,
                window,
                cx,
            ),
            Err(e) => show_toast(
                Notification::error(error_text(&e)).title("Nouvel espace indisponible"),
                cx,
            ),
        })
        .ok();
    })
    .detach();
}

/// Envoi réel : `WorkspaceCreate`, puis l'issue réclamée (C8) : avertissements (C29) et
/// activation si l'espace affiché n'a pas changé depuis l'envoi (C7).
pub(crate) fn launcher(shell: WeakEntity<Shell>, conn: Arc<Connection>) -> Launch {
    Rc::new(move |req, activate, window, cx| {
        let from = shell
            .upgrade()
            .map(|s| s.read(cx).current_space(cx))
            .unwrap_or_default();
        let (shell, conn) = (shell.clone(), conn.clone());
        let handle = window.window_handle();
        window.spawn(cx, async move |cx| {
            let op_id = {
                let conn = conn.clone();
                call(cx, async move { conn.workspace_create(req).await }).await?
            };
            let then = finish(shell.clone(), conn, handle, from, activate);
            shell
                .update(cx, |s, cx| {
                    s.projects.update(cx, |m, cx| m.claim(&op_id, then, cx))
                })
                .ok();
            Ok(())
        })
    })
}

/// Issue d'une création lancée ici : ses avertissements en toast ; espace affiché si `activate` et
/// que l'utilisateur est resté sur `from` (instantané relu d'abord : l'espace doit y être).
pub(crate) fn finish(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    window: AnyWindowHandle,
    from: String,
    activate: bool,
) -> Claim {
    Box::new(move |done, cx| {
        let Some(Outcome::Result(result)) = done.outcome else {
            // Échec : la ligne en attente le montre, avec Réessayer et Fermer.
            return;
        };
        operations::warnings_toast("Espace créé, avec des avertissements", &result.warnings, cx);
        if !activate || result.workspace_id.is_empty() {
            return;
        }
        cx.spawn(async move |cx| {
            let listed = call(cx, async move { conn.project_list().await }).await;
            window
                .update(cx, |_, window, cx| {
                    let Some(shell) = shell.upgrade() else {
                        return;
                    };
                    shell.update(cx, |s, cx| {
                        if let Ok(snapshot) = listed {
                            s.projects.update(cx, |m, cx| m.take_snapshot(snapshot, cx));
                        }
                        if s.current_space(cx) == from {
                            s.activate_workspace(&result.workspace_id, true, window, cx);
                        }
                    })
                })
                .ok();
        })
        .detach();
    })
}

/// Ouvre le dialogue (C13 : de ses données ; `conn` absente, ni aperçu relu ni recherche).
pub(crate) fn show(
    init: Init,
    conn: Option<Arc<Connection>>,
    launch: Launch,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| NewWorkspace::new(init, conn, launch, window, cx));
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    window.open_dialog(cx, move |dialog, _, cx| {
        let busy = view.read(cx).busy;
        let submit = view.clone();
        dialog
            .title("Nouvel espace")
            .keyboard(true)
            .w(px(520.))
            .child(view.clone())
            // Entrée seule ne crée pas (un champ de recherche la reçoit aussi) : ⌘Entrée crée.
            .on_ok(|_, _, _| false)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("new-workspace-cancel")
                            .label("Annuler")
                            .debug_selector(|| "new-workspace-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("new-workspace-create")
                            .label("Créer")
                            .primary()
                            .loading(busy)
                            .debug_selector(|| "new-workspace-create".into())
                            .on_click(move |_, window, cx| {
                                submit.update(cx, |v, cx| v.submit(window, cx))
                            }),
                    ),
            )
    });
}

/// Bouton « + » de l'en-tête « PROJETS » (C28 : un appel depuis la vue).
pub(crate) fn header_button(
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let tip = match shortcut_text(&NewWorkspaceAction, focus, window, cx) {
        Some(keys) => format!("Nouvel espace ({keys})"),
        None => "Nouvel espace".into(),
    };
    div().debug_selector(|| "sidebar-new".into()).child(
        Button::new("sidebar-new")
            .label("+")
            .accessibility_label("Nouvel espace")
            .ghost()
            .xsmall()
            .tooltip(tip)
            .on_click(|_, window, cx| window.dispatch_action(NewWorkspaceAction.boxed_clone(), cx)),
    )
}

pub(crate) struct NewWorkspace {
    conn: Option<Arc<Connection>>,
    launch: Launch,
    spaces: Vec<(String, Choice)>,
    pub(crate) project_id: String,
    project: ChoiceSelect,
    parent: ChoiceSelect,
    pub(crate) preview: v1::CreatePreview,
    pub(crate) tab: Tab,
    form: Form,
    pub(crate) name: Entity<InputState>,
    existing: Entity<InputState>,
    base: Entity<InputState>,
    branch: Entity<InputState>,
    note: Entity<InputState>,
    /// Résultats de la dernière recherche de références, et le champ qui les a demandés.
    refs: Vec<v1::Ref>,
    searching: Option<Field>,
    advanced: bool,
    pub(crate) run_setup: bool,
    /// Prochain aperçu : la case du setup reprend la politique du projet (ouverture, autre projet).
    reset_setup: bool,
    /// Le démon a répondu `setup_decision_required` : le setup ne peut que sauter.
    decision_required: bool,
    pub(crate) create_more: bool,
    pub(crate) error: Option<String>,
    busy: bool,
    /// Erreur de fichier déjà dite par un toast (C27).
    told: String,
    focus_name: bool,
    reload: Task<()>,
    search: Task<()>,
    _subs: Vec<Subscription>,
}

impl NewWorkspace {
    fn new(
        init: Init,
        conn: Option<Arc<Connection>>,
        launch: Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected = init.projects.iter().position(|p| p.id == init.project_id);
        let project = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(init.projects.clone()),
                selected.map(|i| IndexPath::default().row(i)),
                window,
                cx,
            )
            .searchable(true)
        });
        let parent = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(parents(&init.spaces, &init.project_id)),
                Some(IndexPath::default()),
                window,
                cx,
            )
        });
        let input = |placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let name = input("", window, cx);
        let existing = input("Rechercher une branche", window, cx);
        let base = input("", window, cx);
        let branch = input("", window, cx);
        let note = input("", window, cx);
        let mut subs = vec![
            cx.subscribe_in(&project, window, |v, _, e: &SelectEvent<_>, window, cx| {
                if let SelectEvent::Confirm(Some(id)) = e {
                    v.choose_project(id.clone(), window, cx);
                }
            }),
            cx.subscribe_in(&parent, window, |v, _, e: &SelectEvent<_>, _, _| {
                let SelectEvent::Confirm(id) = e;
                v.form.parent = id.clone().unwrap_or_default();
            }),
        ];
        for (field, state) in [
            (Field::Name, &name),
            (Field::Existing, &existing),
            (Field::Base, &base),
            (Field::Branch, &branch),
            (Field::Note, &note),
        ] {
            subs.push(
                cx.subscribe_in(state, window, move |v, input, e, window, cx| {
                    v.on_input(field, input, e, window, cx)
                }),
            );
        }
        let mut view = Self {
            conn,
            launch,
            spaces: init.spaces,
            project_id: init.project_id,
            project,
            parent,
            preview: v1::CreatePreview::default(),
            tab: Tab::Name,
            form: Form::default(),
            name,
            existing,
            base,
            branch,
            note,
            refs: Vec::new(),
            searching: None,
            advanced: false,
            run_setup: true,
            reset_setup: true,
            decision_required: false,
            create_more: false,
            error: None,
            busy: false,
            told: String::new(),
            focus_name: true,
            reload: Task::ready(()),
            search: Task::ready(()),
            _subs: subs,
        };
        view.set_preview(init.preview, window, cx);
        view
    }

    /// Requête que « Créer » envoie, d'après le formulaire (pure).
    pub fn request(&self) -> v1::WorkspaceCreate {
        let f = &self.form;
        let existing = self.tab == Tab::Branch;
        v1::WorkspaceCreate {
            project_id: self.project_id.clone(),
            name: f.name.trim().into(),
            branch: if existing { &f.existing } else { &f.branch }.trim().into(),
            existing_branch: existing,
            base_ref: if existing { "" } else { f.base.trim() }.into(),
            setup: self.setup_choice().into(),
            parent_id: f.parent.clone(),
            comment: f.note.trim().into(),
            ..Default::default()
        }
    }

    /// Le setup du projet : aucun → la politique (`""`) ; non approuvé → sauté (la tâche 11
    /// demandera l'approbation) ; sinon la case.
    fn setup_choice(&self) -> &'static str {
        match &self.preview.setup {
            Some(s) if !s.source.is_empty() => {
                if self.untrusted() || !self.run_setup {
                    "skip"
                } else {
                    "run"
                }
            }
            _ => "",
        }
    }

    /// Script de setup du fichier du dépôt pas encore approuvé.
    pub(crate) fn untrusted(&self) -> bool {
        self.decision_required
            || self
                .preview
                .setup
                .as_ref()
                .is_some_and(|s| !s.file.is_empty() && !s.trusted)
    }

    fn input(&self, field: Field) -> &Entity<InputState> {
        match field {
            Field::Name => &self.name,
            Field::Existing => &self.existing,
            Field::Base => &self.base,
            Field::Branch => &self.branch,
            Field::Note => &self.note,
        }
    }

    fn value_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Name => &mut self.form.name,
            Field::Existing => &mut self.form.existing,
            Field::Base => &mut self.form.base,
            Field::Branch => &mut self.form.branch,
            Field::Note => &mut self.form.note,
        }
    }

    /// ⌘Entrée crée ; une frappe relit l'aperçu (et, dans un champ de référence, la recherche)
    /// après `DEBOUNCE`.
    fn on_input(
        &mut self,
        field: Field,
        input: &Entity<InputState>,
        e: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            InputEvent::PressEnter {
                secondary: true, ..
            } => self.submit(window, cx),
            InputEvent::Change => {
                let value = input.read(cx).value().to_string();
                // Posée par nous (`pick`, « Créer d'autres ») : rien à relire.
                if *self.value_mut(field) == value {
                    return;
                }
                *self.value_mut(field) = value.clone();
                self.error = None;
                if matches!(field, Field::Existing | Field::Base) {
                    self.searching = Some(field);
                    self.find_refs(value, window, cx);
                }
                if field != Field::Note {
                    self.reload(true, window, cx);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Autre projet : aperçu relu de suite, parent et recherche remis à zéro, case du setup
    /// reprise de sa politique.
    fn choose_project(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if id == self.project_id {
            return;
        }
        self.project_id = id;
        self.form.parent.clear();
        let items = SearchableVec::new(parents(&self.spaces, &self.project_id));
        self.parent.update(cx, |s, cx| {
            s.set_items(items, window, cx);
            s.set_selected_index(Some(IndexPath::default()), window, cx);
        });
        self.refs.clear();
        self.searching = None;
        self.decision_required = false;
        self.reset_setup = true;
        self.reload(false, window, cx);
        cx.notify();
    }

    /// Relit l'aperçu (après `DEBOUNCE` si `debounce`) ; la relecture précédente est abandonnée.
    fn reload(&mut self, debounce: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let req = self.request();
        let req = v1::WorkspaceCreatePreview {
            project_id: req.project_id,
            name: req.name,
            branch: req.branch,
            existing_branch: req.existing_branch,
            base_ref: req.base_ref,
            ..Default::default()
        };
        let project = self.project_id.clone();
        self.reload = cx.spawn_in(window, async move |this, cx| {
            if debounce {
                cx.background_executor().timer(DEBOUNCE).await;
            }
            let preview = call(cx, async move { conn.workspace_create_preview(req).await }).await;
            this.update_in(cx, |v, window, cx| match preview {
                Ok(p) if v.project_id == project => v.set_preview(p, window, cx),
                Ok(_) => {}
                Err(e) => {
                    v.error = Some(error_text(&e));
                    cx.notify();
                }
            })
            .ok();
        });
    }

    /// Références du projet qui contiennent `query`, après `DEBOUNCE`.
    fn find_refs(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let project = self.project_id.clone();
        self.search = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let found = call(cx, async move { conn.ref_search(&project, &query).await }).await;
            this.update(cx, |v, cx| {
                match found {
                    Ok(mut refs) => {
                        refs.truncate(REFS);
                        v.refs = refs;
                    }
                    Err(e) => v.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Nouvel aperçu : noms proposés en indice, fichier invalide dit (C27) ; après `reset_setup`,
    /// la case du setup reprend la politique du projet.
    fn set_preview(
        &mut self,
        preview: v1::CreatePreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = match preview.base_ref.as_str() {
            "" => String::new(),
            b => format!("{b} (par défaut)"),
        };
        for (input, hint) in [
            (&self.name, preview.name.clone()),
            (&self.branch, preview.branch.clone()),
            (&self.base, base),
        ] {
            input.update(cx, |i, cx| i.set_placeholder(hint, window, cx));
        }
        let setup = preview.setup.clone().unwrap_or_default();
        if std::mem::take(&mut self.reset_setup) {
            self.run_setup = setup.policy != "skip-by-default";
        }
        if !setup.file_error.is_empty() && setup.file_error != self.told {
            self.told = setup.file_error.clone();
            struct SetupFileError;
            show_toast(
                Notification::error(file_error(&setup))
                    .title("Fichier du dépôt ignoré")
                    .id::<SetupFileError>(),
                cx,
            );
        }
        self.preview = preview;
        cx.notify();
    }

    /// Référence choisie dans la liste : elle remplit le champ qui l'a cherchée.
    fn pick(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.searching.take() else {
            return;
        };
        *self.value_mut(field) = name.clone();
        let input = self.input(field).clone();
        input.update(cx, |i, cx| i.set_value(name, window, cx));
        self.refs.clear();
        self.reload(false, window, cx);
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.searching = None;
            self.reload(false, window, cx);
            cx.notify();
        }
    }

    /// Envoie la requête ; lancée : dialogue fermé, ou, « Créer d'autres » cochée, gardé ouvert,
    /// nom vidé. Refusée : l'erreur sous les champs.
    pub(crate) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        // « Créer d'autres » : l'utilisateur reste dans le dialogue, l'espace ne s'affiche pas.
        let sent = (self.launch)(self.request(), !self.create_more, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let sent = sent.await;
            this.update_in(cx, |v, window, cx| {
                v.busy = false;
                match sent {
                    Ok(()) if v.create_more => {
                        v.form.name.clear();
                        v.name.update(cx, |i, cx| {
                            i.set_value("", window, cx);
                            i.focus(window, cx);
                        });
                        v.reload(false, window, cx);
                    }
                    Ok(()) => window.close_dialog(cx),
                    Err(e) => {
                        if matches!(&e, ClientError::Daemon(d) if d.code == "setup_decision_required")
                        {
                            v.decision_required = true;
                        }
                        v.error = Some(error_text(&e));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn results(&self, field: Field, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.searching != Some(field) || self.refs.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        Some(
            v_flex().children(self.refs.iter().enumerate().map(|(n, r)| {
                let name = r.name.clone();
                let mut shown = r.name.clone();
                if r.remote {
                    shown += " · distante";
                }
                if r.is_default {
                    shown += " · par défaut";
                }
                let selector = format!("new-workspace-ref-{n}");
                Button::new(("new-workspace-ref", n))
                    .label(shown)
                    .ghost()
                    .xsmall()
                    .text_color(muted)
                    .debug_selector(move || selector)
                    .on_click(cx.listener(move |v, _, window, cx| v.pick(name.clone(), window, cx)))
            })),
        )
    }
}

/// Parents possibles : « Aucun », puis les espaces du projet.
fn parents(spaces: &[(String, Choice)], project: &str) -> Vec<Choice> {
    let none = Choice {
        id: String::new(),
        name: "Aucun".into(),
    };
    std::iter::once(none)
        .chain(
            spaces
                .iter()
                .filter(|(p, _)| p == project)
                .map(|(_, c)| c.clone()),
        )
        .collect()
}

/// « <fichier> invalide, ignoré : <erreur> ».
fn file_error(setup: &v1::SetupInfo) -> String {
    let file = if setup.file.is_empty() {
        "Fichier du dépôt"
    } else {
        setup.file.as_str()
    };
    format!("{file} invalide, ignoré : {}", setup.file_error)
}

impl Render for NewWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_name) {
            self.name.update(cx, |i, cx| i.focus(window, cx));
        }
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        let setup = self.preview.setup.clone().unwrap_or_default();
        let by_name = self.tab == Tab::Name;
        let tab = |id: &'static str, text: &'static str, t: Tab, cx: &mut Context<Self>| {
            Button::new(id)
                .label(text)
                .small()
                .ghost()
                .selected(self.tab == t)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |v, _, window, cx| v.set_tab(t, window, cx)))
        };
        let name_tab = tab("new-workspace-tab-name", "Nom", Tab::Name, cx);
        let branch_tab = tab("new-workspace-tab-branch", "Branche", Tab::Branch, cx);
        let base_results = self.results(Field::Base, cx);
        let branch_results = self.results(Field::Existing, cx);
        let advanced = self.advanced.then(|| {
            let setup_row = if setup.source.is_empty() {
                None
            } else if self.untrusted() {
                Some(
                    div()
                        .debug_selector(|| "new-workspace-untrusted".into())
                        .text_sm()
                        .text_color(muted)
                        .child("Script de setup non approuvé")
                        .into_any_element(),
                )
            } else {
                Some(
                    Checkbox::new("new-workspace-setup")
                        .label("Lancer le setup")
                        .checked(self.run_setup)
                        .on_click(cx.listener(|v, checked: &bool, _, cx| {
                            v.run_setup = *checked;
                            cx.notify();
                        }))
                        .into_any_element(),
                )
            };
            v_flex()
                .gap_2()
                .when(by_name, |c| {
                    c.child(label("Branche"))
                        .child(Input::new(&self.branch).aria_label("Branche"))
                })
                .children(setup_row)
                .child(label("Parent"))
                .child(Select::new(&self.parent).accessibility_label("Parent"))
                .child(label("Note"))
                .child(Input::new(&self.note).aria_label("Note"))
        });
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ces champs.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(label("Projet"))
            .child(
                Select::new(&self.project)
                    .accessibility_label("Projet")
                    .search_placeholder("Filtrer les projets"),
            )
            .child(h_flex().gap_1().child(name_tab).child(branch_tab))
            .when(by_name, |c| {
                c.child(Input::new(&self.name).aria_label("Nom"))
                    .child(label("Partir de"))
                    .child(Input::new(&self.base).aria_label("Partir de"))
                    .children(base_results)
            })
            .when(!by_name, |c| {
                c.child(Input::new(&self.existing).aria_label("Branche"))
                    .children(branch_results)
            })
            .child(
                Button::new("new-workspace-advanced")
                    .label(if self.advanced {
                        "▾ Avancé"
                    } else {
                        "▸ Avancé"
                    })
                    .ghost()
                    .small()
                    .debug_selector(|| "new-workspace-advanced".into())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.advanced = !v.advanced;
                        cx.notify();
                    })),
            )
            .children(advanced)
            .when(!setup.file_error.is_empty(), |c| {
                c.child(
                    div()
                        .debug_selector(|| "new-workspace-file-error".into())
                        .text_sm()
                        .text_color(danger)
                        .child(file_error(&setup)),
                )
            })
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "new-workspace-error".into())
                    .text_sm()
                    .text_color(danger)
                    .child(error)
            }))
            .when(!self.preview.path.is_empty(), |c| {
                c.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .truncate()
                        .child(format!("Dossier : {}", self.preview.path)),
                )
            })
            .child(
                Checkbox::new("new-workspace-more")
                    .label("Créer d'autres")
                    .checked(self.create_more)
                    .on_click(cx.listener(|v, checked: &bool, _, cx| {
                        v.create_more = *checked;
                        cx.notify();
                    })),
            )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::{Focusable as _, Modifiers, TestAppContext, VisualTestContext};

    use super::*;

    thread_local! {
        /// Dernier dialogue « Nouvel espace » ouvert.
        pub(crate) static OPEN: RefCell<Option<Entity<NewWorkspace>>> = const { RefCell::new(None) };
    }

    /// Requêtes envoyées par un dialogue de test, avec `activate`.
    type Sent = Rc<RefCell<Vec<(v1::WorkspaceCreate, bool)>>>;

    pub(crate) fn preview() -> v1::CreatePreview {
        v1::CreatePreview {
            name: "crabe".into(),
            branch: "evan/crabe".into(),
            path: "/w/orca/crabe".into(),
            base_ref: "origin/main".into(),
            setup: Some(v1::SetupInfo {
                source: "local".into(),
                script: "npm install".into(),
                policy: "run-by-default".into(),
                trusted: true,
                ..Default::default()
            }),
        }
    }

    /// Dialogue ouvert sur `orca` (instantané de la tâche 2), sans démon ; ce qu'il envoie est noté.
    fn opened(
        cx: &mut VisualTestContext,
        preview: v1::CreatePreview,
    ) -> (Entity<NewWorkspace>, Sent) {
        let sent: Sent = Rc::default();
        let noted = sent.clone();
        let launch: Launch = Rc::new(move |req, activate, _, _| {
            noted.borrow_mut().push((req, activate));
            Task::ready(Ok(()))
        });
        cx.update(|window, cx| {
            let init = Init::new(&plan::fixture(), "p-orca", preview);
            show(init, None, launch, window, cx);
        });
        frame(cx);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue");
        (view, sent)
    }

    fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    fn submit_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    }

    fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        crate::shell::tests::setup(cx, "[]").1
    }

    #[test]
    fn default_project_follows_current_space() {
        let snap = plan::fixture();
        assert_eq!(default_project(&snap, "w2").as_deref(), Some("p-orca"));
        assert_eq!(default_project(&snap, "lab").as_deref(), Some("p-lab"));
        // Hors projet, ou espace d'un dossier : le premier par nom qui a un emplacement (`p-empty`
        // n'en a pas).
        assert_eq!(default_project(&snap, "").as_deref(), Some("p-api"));
        assert_eq!(default_project(&snap, "notes").as_deref(), Some("p-api"));
        let names: Vec<_> = Init::new(&snap, "", Default::default())
            .projects
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["api", "ext", "lab", "old", "orca", "shared"]);
    }

    /// ⌘Entrée dans « Nom » : la requête part (projet, nom tapé, setup de la case), l'espace
    /// s'affichera à la fin ; dialogue fermé.
    #[gpui::test]
    fn cmd_enter_creates(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        let name = view.read_with(cx, |v, _| v.name.clone());
        assert!(cx.update(|window, cx| name.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("h o m a r d");
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        let sent = sent.borrow();
        let (req, activate) = sent.first().expect("envoyée");
        assert_eq!(
            (
                req.project_id.as_str(),
                req.name.as_str(),
                req.setup.as_str()
            ),
            ("p-orca", "homard", "run")
        );
        assert!(!req.existing_branch && req.branch.is_empty() && req.base_ref.is_empty());
        assert!(*activate);
        assert!(!dialog_open(cx));
    }

    #[gpui::test]
    fn escape_closes(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (_, sent) = opened(cx, preview());
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert!(!dialog_open(cx));
        assert!(sent.borrow().is_empty());
    }

    /// « Créer d'autres » : le dialogue reste, le nom est vidé, l'espace ne s'affichera pas.
    #[gpui::test]
    fn create_more_keeps_dialog(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        view.update(cx, |v, cx| {
            v.create_more = true;
            cx.notify();
        });
        cx.simulate_keystrokes("a");
        let b = cx.debug_bounds("new-workspace-create").expect("Créer");
        cx.simulate_click(b.center(), Modifiers::none());
        frame(cx);
        assert!(dialog_open(cx));
        assert_eq!(sent.borrow().len(), 1);
        assert_eq!(sent.borrow()[0].0.name, "a");
        assert!(!sent.borrow()[0].1, "pas affiché");
        let name = view.read_with(cx, |v, cx| v.name.read(cx).value().to_string());
        assert_eq!(name, "");
        assert_eq!(view.read_with(cx, |v, _| v.request().name), "");
    }

    /// Onglet « Branche » : branche existante, sans base ; Avancé : note et setup décoché.
    #[gpui::test]
    fn branch_tab_and_advanced(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, _) = opened(cx, preview());
        let click = |cx: &mut VisualTestContext, selector: &'static str| {
            let b = cx.debug_bounds(selector).expect(selector);
            cx.simulate_click(b.center(), Modifiers::none());
            frame(cx);
        };
        click(cx, "new-workspace-advanced");
        // Les champs ne relisent que les frappes : on tape.
        let type_in = |cx: &mut VisualTestContext, input: Entity<InputState>, keys: &str| {
            cx.update(|window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
            cx.simulate_keystrokes(keys);
            frame(cx);
        };
        let note = view.read_with(cx, |v, _| v.note.clone());
        type_in(cx, note, "space r e v o i r space");
        view.update(cx, |v, _| v.run_setup = false);
        click(cx, "new-workspace-tab-branch");
        let existing = view.read_with(cx, |v, _| v.existing.clone());
        type_in(cx, existing, "f e a t / x");
        let req = view.read_with(cx, |v, _| v.request());
        assert_eq!(req.branch, "feat/x");
        assert!(req.existing_branch);
        assert_eq!(
            (req.comment.as_str(), req.setup.as_str()),
            ("revoir", "skip")
        );
    }

    /// Script du fichier non approuvé : le message, et « Créer » sans setup (tâche 11 : invite).
    #[gpui::test]
    fn untrusted_setup_creates_without_it(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.setup = Some(v1::SetupInfo {
            source: "file".into(),
            file: "orca.yaml".into(),
            script: "make".into(),
            policy: "run-by-default".into(),
            ..Default::default()
        });
        let (view, _) = opened(cx, p);
        let b = cx.debug_bounds("new-workspace-advanced").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        frame(cx);
        assert!(cx.debug_bounds("new-workspace-untrusted").is_some());
        assert_eq!(view.read_with(cx, |v, _| v.request().setup), "skip");
    }

    /// Autre projet : la case du setup reprend sa politique (ici `skip-by-default`).
    #[gpui::test]
    fn project_change_resets_setup_policy(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, _) = opened(cx, preview());
        assert!(view.read_with(cx, |v, _| v.run_setup));
        let mut skip = preview();
        if let Some(setup) = skip.setup.as_mut() {
            setup.policy = "skip-by-default".into();
        }
        view.update_in(cx, |v, window, cx| {
            v.run_setup = true;
            v.choose_project("p-api".into(), window, cx);
            v.set_preview(skip, window, cx);
        });
        assert!(!view.read_with(cx, |v, _| v.run_setup));
        assert_eq!(view.read_with(cx, |v, _| v.request().setup), "skip");
    }

    /// `orca.yaml` invalide (C27) : l'erreur en rouge dans le dialogue, et un toast.
    #[gpui::test]
    fn file_error_shown_and_toasted(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.setup = Some(v1::SetupInfo {
            file: "orca.yaml".into(),
            file_error: "ligne 3 : tabulation".into(),
            ..Default::default()
        });
        opened(cx, p);
        assert!(cx.debug_bounds("new-workspace-file-error").is_some());
        cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1));
    }

    // Par la coquille, sur un faux démon (C13 : aucun vrai démon ; `unknown_method` du démon de la
    // voie B évité).

    const WORKTREE: [&str; 3] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_WORKTREE,
    ];

    /// Faux démon qui annonce `caps` : aperçu `preview()`, instantané de la tâche 2 (révision 7), une
    /// référence ;
    /// le reste : `Ok`.
    fn fake(cx: &mut TestAppContext, caps: &[&str]) -> (Arc<Connection>, tempfile::TempDir) {
        use nyris_protocol::v1::{request::Method, response};
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = nyris_runtime::Paths::from_home(dir.path().join("home")).unwrap();
        let answer = |method: Option<&Method>| match method {
            Some(Method::WorkspaceCreatePreview(_)) => response::Result::CreatePreview(preview()),
            // Révision 7 : relu après la fin d'une création (`finish`).
            Some(Method::ProjectList(_)) => {
                response::Result::ProjectSnapshot(v1::ProjectSnapshot {
                    revision: 7,
                    ..plan::fixture()
                })
            }
            Some(Method::RefSearch(_)) => response::Result::RefList(v1::RefList {
                refs: vec![v1::Ref {
                    name: "origin/main".into(),
                    remote: true,
                    is_default: true,
                }],
            }),
            _ => response::Result::Ok(v1::Empty {}),
        };
        let conn = cx
            .update(|cx| crate::gpui_tokio::Tokio::handle(cx))
            .block_on(crate::workspace::close_tests::fake_daemon_answering(
                paths, caps, answer,
            ));
        (Arc::new(conn), dir)
    }

    /// Coquille sur `conn`, instantané de la tâche 2, espace `space` affiché.
    fn shell_on<'a>(
        cx: &'a mut TestAppContext,
        conn: Arc<Connection>,
        space: &str,
    ) -> (Entity<Shell>, &'a mut VisualTestContext) {
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_snapshot(plan::fixture(), cx));
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace(space, false, window, cx)
        });
        let main = shell.read_with(cx, |s, _| s.workspace.clone());
        main.update(cx, |ws, _| ws.set_connection(conn));
        frame(cx);
        (shell, cx)
    }

    /// Attend `cond` (réponses du faux démon sur Tokio), 10 s au plus.
    fn wait_for(
        cx: &mut VisualTestContext,
        what: &str,
        mut cond: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !cond(cx) {
            assert!(std::time::Instant::now() < deadline, "jamais : {what}");
            std::thread::sleep(Duration::from_millis(10));
            frame(cx);
        }
    }

    fn new_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-n"
        } else {
            "ctrl-shift-n"
        }
    }

    fn toasts(cx: &mut VisualTestContext) -> usize {
        cx.update(|window, cx| window.notifications(cx).len())
    }

    /// ⌘N sur `w2` (projet `orca`) : le dialogue s'ouvre sur `orca`, aperçu en indice ; un second
    /// ⌘N sous le dialogue ne fait rien.
    #[gpui::test]
    fn cmd_n_opens_dialog_with_current_project(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (_shell, cx) = shell_on(cx, conn, "w2");
        OPEN.with(|c| c.borrow_mut().take());
        cx.simulate_keystrokes(new_keys());
        wait_for(cx, "dialogue ouvert", dialog_open);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue");
        view.read_with(cx, |v, _| {
            assert_eq!(v.project_id, "p-orca");
            assert_eq!(v.preview.name, "crabe");
        });
        OPEN.with(|c| c.borrow_mut().take());
        cx.simulate_keystrokes(new_keys());
        frame(cx);
        assert!(
            OPEN.with(|c| c.borrow().is_none()),
            "pas de second dialogue"
        );
    }

    /// L'opener appelé avec `supported = false` (C13) : un toast, aucun dialogue, aucune requête.
    #[gpui::test]
    fn no_capability_shows_toast(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn, "w2");
        shell.update_in(cx, |s, window, cx| {
            open(s, Some("p-orca".into()), false, window, cx)
        });
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1, "« Création d'espaces indisponible »");
    }

    /// Démon J3b (sans `CAP_WORKTREE`) : ⌘N dit la même chose.
    #[gpui::test]
    fn cmd_n_on_j3b_daemon_shows_toast(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE[..2]);
        let (_shell, cx) = shell_on(cx, conn, "w2");
        cx.simulate_keystrokes(new_keys());
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1, "« Création d'espaces indisponible »");
    }

    /// Liste de la barre focalisée sur l'en-tête de `api` : ⌘N vise ce projet, pas celui de
    /// l'espace affiché (`menu::project`).
    #[gpui::test]
    fn cmd_n_uses_selected_project(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        sidebar.update(cx, |v, _| v.selected = Some("project:p-api".into()));
        cx.update(|window, cx| window.focus(&sidebar.read(cx).focus_handle().clone(), cx));
        OPEN.with(|c| c.borrow_mut().take());
        cx.simulate_keystrokes(new_keys());
        wait_for(cx, "dialogue ouvert", dialog_open);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue");
        assert_eq!(view.read_with(cx, |v, _| v.project_id.clone()), "p-api");
    }

    /// « + » de l'en-tête « PROJETS » : le même dialogue.
    #[gpui::test]
    fn plus_button_opens_dialog(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (_shell, cx) = shell_on(cx, conn, "w2");
        let b = cx.debug_bounds("sidebar-new").expect("+");
        cx.simulate_click(b.center(), Modifiers::none());
        wait_for(cx, "dialogue ouvert", dialog_open);
    }

    /// Issue avec avertissements (C29) : un toast qui les dit.
    #[gpui::test]
    fn create_warnings_toast(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let done = v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: "api".into(),
                warnings: vec!["archive_untrusted".into(), "node_modules non lié".into()],
                ..Default::default()
            })),
        };
        cx.update(|window, cx| {
            let then = finish(
                shell.downgrade(),
                conn,
                window.window_handle(),
                "w2".into(),
                false,
            );
            then(done, cx);
        });
        frame(cx);
        assert_eq!(toasts(cx), 1);
        assert_eq!(
            shell.read_with(cx, |s, cx| s.current_space(cx)),
            "w2",
            "pas affiché"
        );
    }

    /// Fin d'une création lancée depuis `w2` (C7) : affichée si l'utilisateur y est resté, pas s'il
    /// est passé à un autre espace.
    #[gpui::test]
    fn activation_only_if_space_unchanged(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let done = |ws: &str| v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: ws.into(),
                ..Default::default()
            })),
        };
        let run = |cx: &mut VisualTestContext, ws: &str, from: &str| {
            let (shell, conn, done) = (shell.downgrade(), conn.clone(), done(ws));
            cx.update(|window, cx| {
                finish(shell, conn, window.window_handle(), from.into(), true)(done, cx)
            });
        };
        let current = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.current_space(cx));
        run(cx, "api", "lab");
        // L'instantané relu est pris dans la même mise à jour que la décision.
        wait_for(cx, "instantané relu", |cx| {
            shell.read_with(cx, |s, cx| {
                s.projects.read(cx).snapshot().map(|s| s.revision) == Some(7)
            })
        });
        assert_eq!(current(cx), "w2", "parti de `lab` : pas affiché");
        run(cx, "api", "w2");
        wait_for(cx, "espace créé affiché", |cx| current(cx) == "api");
    }
}
