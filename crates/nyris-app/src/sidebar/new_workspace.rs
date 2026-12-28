//! Dialogue « Nouvel espace » (⌘N, « + » ; spec J3 §5.7). Le démon fait foi : le dialogue envoie
//! `WorkspaceCreate` et se ferme ; la ligne en attente vient de l'instantané, et l'espace créé
//! devient actif à la fin si l'utilisateur n'a pas changé d'espace entre-temps (C7). Le dialogue est
//! construit de ses données (`CreatePreview`), sans démon dans les tests (C13).
//!
//! Section repliable « Agent » (J6b, spec §5.6) : fermée par défaut ; ouverte, la case « Lancer un
//! agent » et les champs partagés avec « Nouvel agent… » (`AgentFields`) posent `WorkspaceCreate.agent`.
//! Depuis une PR ou une issue dont le dépôt a une `issueCommand`, le choix « Lancer un agent » ou
//! « Commande du dépôt » la remplace ; l'invite se préremplit de l'URL de l'élément. Démon sans
//! `agent.v1` : rien de tout cela.
//!
//! Modes Smart, GitHub et GitLab d'après Orca (MIT), `smart-workspace-name-field-model.ts` (nom proposé
//! depuis une PR, une MR ou une issue). Code écrit pour Nyris.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Action as _, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, Modifiers,
    SharedString, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::radio::{Radio, RadioGroup};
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
use super::trust::{self, TrustChoice};
use super::{call, error_text, menu, model, plan, project_conn};
use crate::agents::launch_dialog::{AgentFields, AgentFieldsEvent};
use crate::commands::NewWorkspace as NewWorkspaceAction;
use crate::keymap::shortcut_text;
use crate::menus::show_toast;
use crate::shell::Shell;

/// Aperçu relu après la dernière frappe.
const DEBOUNCE: Duration = Duration::from_millis(150);
/// Références montrées par « Partir de » et l'onglet « Branche ».
const REFS: usize = 25;
/// Recherche de PR et d'issues : après 200 ms sans frappe (J5d T11).
const ITEM_DEBOUNCE: Duration = Duration::from_millis(200);
/// Titre d'une PR ou d'une issue montré au plus, en caractères.
const ITEM_TITLE: usize = 80;

/// Script local à côté des seules commandes d'onglet du dépôt : le contenu à approuver n'a aucun
/// script du fichier (le démon refuse un setup qui imite l'en-tête).
fn local_with_tabs(s: &v1::SetupInfo) -> bool {
    s.source == "both" && s.script.starts_with("# defaultTabs[")
}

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
    /// PR, MR ou issue : `#123`, `!45`, URL collée ou texte (PR et issues).
    Smart,
    /// PR (GitHub) ou MR (GitLab) seules, selon l'hébergeur du projet.
    Forge,
}

/// Champs du formulaire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Existing,
    Base,
    Branch,
    Note,
    Item,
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
    item: String,
}

/// Données du dialogue : projets où créer (ceux qui ont un emplacement local), projet choisi,
/// espaces candidats au rôle de parent, aperçu du démon (ou son refus, en français : le dialogue
/// s'ouvre quand même, un autre projet peut y être choisi).
pub(crate) struct Init {
    pub projects: Vec<Choice>,
    pub project_id: String,
    pub spaces: Vec<(String, Choice)>,
    pub preview: Result<v1::CreatePreview, String>,
    /// Texte du champ « Nom » à l'ouverture.
    pub name: String,
    /// Texte du champ « Partir de » à l'ouverture (« Créer un espace ici » du graphe : un sha).
    pub base: String,
    /// Recherche de PR ou d'issue à l'ouverture (⌘J « Créer un espace depuis #n ») : mode « Smart ».
    pub item: String,
    /// Ouvert en mode « Smart », même sans recherche (« Créer un espace depuis une PR ou une issue »).
    pub smart: bool,
    /// Hébergeur (`github`, `gitlab`) de chaque projet qui en a un.
    pub forges: Vec<(String, String)>,
    /// Catalogue des agents ; `None` (démon sans `agent.v1`, catalogue illisible) : pas de section
    /// « Agent ».
    pub agents: Option<v1::AgentCatalog>,
}

impl Init {
    pub(crate) fn new(
        snap: &v1::ProjectSnapshot,
        project_id: &str,
        preview: Result<v1::CreatePreview, String>,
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
        let forges = snap
            .projects
            .iter()
            .filter_map(|p| Some((p.id.clone(), p.forge.as_ref()?.provider.clone())))
            .collect();
        Self {
            projects,
            project_id: project_id.into(),
            spaces,
            preview,
            name: String::new(),
            base: String::new(),
            item: String::new(),
            smart: false,
            forges,
            agents: None,
        }
    }
}

/// Identité d'une PR ou d'une issue : (hébergeur, sorte, numéro).
fn item_key(i: &v1::WorkItem) -> String {
    format!("{}:{}:{}", i.provider, i.kind, i.number)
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
            Init::new(snap, "", Ok(Default::default()))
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
    open(
        shell,
        project,
        None,
        None,
        model::worktree_supported(&conn),
        window,
        cx,
    );
}

/// Ouvre le dialogue sur `project_id` (`None`, ou projet sans emplacement : celui de l'espace
/// affiché), aperçu lu d'abord ; refusé, le dialogue le dit. `name` remplit « Nom » (palette ⌘J) ;
/// `base`, « Partir de » (graphe). `supported` : l'appelant a vu `CAP_WORKTREE` (C13) ; sinon un toast,
/// aucun dialogue.
pub fn open(
    shell: &Shell,
    project_id: Option<String>,
    name: Option<String>,
    base: Option<String>,
    supported: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let fields = (
        name.unwrap_or_default(),
        base.unwrap_or_default(),
        String::new(),
    );
    open_with(shell, project_id, fields, false, supported, window, cx);
}

/// « Créer un espace depuis une PR ou une issue » (palette) : le dialogue en mode « Smart » sur le projet de
/// l'espace affiché s'il a un hébergeur, sinon le premier (par nom) qui en a un ; aucun : un toast.
pub fn new_workspace_from_item(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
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
    let forged = |id: &str| {
        (snap.projects.iter()).any(|p| {
            p.id == id
                && has_location(p)
                && p.forge.as_ref().is_some_and(|f| !f.provider.is_empty())
        })
    };
    let current = shell.current_space(cx);
    let here = (snap.workspaces.iter())
        .find(|w| w.id == current && forged(&w.project_id))
        .map(|w| w.project_id.clone());
    let first = || {
        (Init::new(&snap, "", Ok(Default::default()))
            .projects
            .into_iter())
        .map(|c| c.id)
        .find(|id| forged(id))
    };
    let Some(project) = here.or_else(first) else {
        struct NoForge;
        show_toast(
            Notification::info("Aucun projet relié à GitHub ou GitLab").id::<NoForge>(),
            cx,
        );
        return;
    };
    let fields = (String::new(), String::new(), String::new());
    let supported = model::worktree_supported(&conn);
    open_with(shell, Some(project), fields, true, supported, window, cx);
}

/// `open` en mode « Smart », la recherche `query` (`#412`, `!45`, URL) lancée : ⌘J « Créer un espace
/// depuis #n ».
pub fn open_item(
    shell: &Shell,
    project_id: Option<String>,
    query: String,
    supported: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let fields = (String::new(), String::new(), query);
    open_with(shell, project_id, fields, false, supported, window, cx);
}

/// `open` : (nom, base, recherche de PR ou d'issue) ; `smart` : mode « Smart » même sans recherche.
fn open_with(
    shell: &Shell,
    project_id: Option<String>,
    (name, base, item): (String, String, String),
    smart: bool,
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
        name: name.clone(),
        ..Default::default()
    };
    // Catalogue lu en même temps que l'aperçu ; illisible, la section « Agent » manque.
    let catalog = conn.supports(nyris_protocol::CAP_AGENT).then(|| {
        let conn = conn.clone();
        call(cx, async move { conn.agent_catalog().await })
    });
    cx.spawn_in(window, async move |_, cx| {
        let preview = {
            let conn = conn.clone();
            call(cx, async move { conn.workspace_create_preview(req).await }).await
        };
        let agents = match catalog {
            Some(read) => read
                .await
                .inspect_err(|e| tracing::warn!("catalogue des agents : {e}"))
                .ok(),
            None => None,
        };
        cx.update(|window, cx| {
            // Un autre dialogue ouvert pendant la lecture : il garde la place.
            if !window.has_active_dialog(cx) {
                let mut init = Init::new(&snap, &project, preview.map_err(|e| error_text(&e)));
                init.name = name;
                init.base = base;
                init.item = item;
                init.smart = smart;
                init.agents = agents;
                show(init, Some(conn), launch, window, cx);
            }
        })
        .ok();
    })
    .detach();
}

/// Envoi réel d'un dialogue : `create` depuis l'espace affiché à l'envoi.
pub(crate) fn launcher(shell: WeakEntity<Shell>, conn: Arc<Connection>) -> Launch {
    Rc::new(move |req, activate, window, cx| {
        let from = shell
            .upgrade()
            .map(|s| s.read(cx).current_space(cx))
            .unwrap_or_default();
        create(shell.clone(), conn.clone(), from, req, activate, window, cx)
    })
}

/// `WorkspaceCreate`, puis l'issue réclamée (C8) : avertissements (C29) et activation si l'espace
/// affiché est encore `from` (C7). `from` est donné : la coquille peut être en cours de mise à jour
/// (« Réessayer »).
pub(crate) fn create(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    from: String,
    req: v1::WorkspaceCreate,
    activate: bool,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<(), ClientError>> {
    let handle = window.window_handle();
    let approved = req.approved_setup_hash.clone();
    window.spawn(cx, async move |cx| {
        let op_id = {
            let conn = conn.clone();
            call(cx, async move { conn.workspace_create(req).await }).await?
        };
        let then = finish(shell.clone(), conn, handle, from, activate, approved);
        shell
            .update(cx, |s, cx| {
                s.projects.update(cx, |m, cx| m.claim(&op_id, then, cx))
            })
            .ok();
        Ok(())
    })
}

/// Issue d'une création lancée ici : ses avertissements en toast, et le setup sauté si la branche
/// porte un autre script que celui d'empreinte `approved` ; espace affiché si `activate` et
/// que l'utilisateur est resté sur `from` (instantané relu d'abord : l'espace doit y être). Sous un
/// dialogue ouvert depuis, le clavier reste au dialogue.
pub(crate) fn finish(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    window: AnyWindowHandle,
    from: String,
    activate: bool,
    approved: String,
) -> Claim {
    Box::new(move |done, cx| {
        let Some(Outcome::Result(result)) = done.outcome else {
            // Échec : la ligne en attente le montre, avec Réessayer et Fermer.
            return;
        };
        // Commandes d'onglet non lancées : leur propre toast, avec « Revoir », ou celui du setup sauté.
        let (tabs_not_run, warnings): (Vec<String>, Vec<String>) =
            (result.warnings.iter().cloned()).partition(|w| w == "default_tabs_not_run");
        operations::warnings_toast("Espace créé, avec des avertissements", &warnings, cx);
        // Connexion actuelle : celle du lancement est morte après une reconnexion.
        let live = shell.upgrade().and_then(|s| s.read(cx).connection(cx));
        let conn = live.unwrap_or(conn);
        let id = result.workspace_id.clone();
        if result.setup_skipped == "setup_trust_mismatch" {
            trust::changed_toast(shell.clone(), conn.clone(), id, approved, cx);
        } else if !tabs_not_run.is_empty() && result.setup_skipped.is_empty() {
            let text = "Commandes des onglets par défaut non lancées";
            trust::review_toast(text, true, shell.clone(), conn.clone(), id, approved, cx);
        }
        // Carte du nouvel espace ouverte avant la fin : son document, déjà chargé, n'a pas vu les
        // terminaux des onglets par défaut, créés après ; relu une fois, il les adopte.
        let name = nyris_runtime::layout::workspace_layout(&result.workspace_id);
        let loaded = crate::daemon_link::Link::global(cx).and_then(|link| {
            let link = link.read(cx);
            let mut docs = link.docs();
            docs.find(|(n, _)| n.as_ref() == name)
                .map(|(_, d)| d.clone())
        });
        if let Some(doc) = loaded.filter(|_| !result.workspace_id.is_empty()) {
            doc.update(cx, |doc, cx| doc.load(None, false, cx)).detach();
        }
        if !activate || result.workspace_id.is_empty() {
            return;
        }
        let space = move |_: &v1::ProjectSnapshot| Some(result.workspace_id);
        show_space(shell, conn, window, from, space, cx);
    })
}

/// Instantané relu, puis l'espace que `space` y trouve affiché, si l'utilisateur est resté sur `from`
/// (C7).
pub(crate) fn show_space(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    window: AnyWindowHandle,
    from: String,
    space: impl FnOnce(&v1::ProjectSnapshot) -> Option<String> + 'static,
    cx: &mut App,
) {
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
                    if s.current_space(cx) != from {
                        return;
                    }
                    if let Some(id) = s.projects.read(cx).snapshot().and_then(space) {
                        let focus = !window.has_active_dialog(cx);
                        s.activate_workspace(&id, focus, window, cx);
                    }
                })
            })
            .ok();
    })
    .detach();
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
    let opened = view.clone();
    let id = window.open_dialog(cx, move |dialog, _, cx| {
        let busy = view.read(cx).busy;
        let (submit, cancel, closed) = (view.clone(), view.clone(), view.clone());
        dialog
            .title("Nouvel espace")
            .keyboard(true)
            .w(px(520.))
            .child(view.clone())
            // Entrée seule presse le bouton focalisé et ne crée pas d'un champ (une recherche la
            // reçoit aussi) : ⌘Entrée crée de partout.
            .on_ok(trust::enter_presses_the_button)
            .on_close(move |_, _, cx| closed.update(cx, |v, _| v.closed = true))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("new-workspace-cancel")
                            .label("Annuler")
                            .debug_selector(|| "new-workspace-cancel".into())
                            .on_click(move |_, window, cx| {
                                // `close_dialog` n'appelle pas `on_close`.
                                cancel.update(cx, |v, _| v.closed = true);
                                window.close_dialog(cx)
                            }),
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
    // `open_dialog` vient de donner le focus au conteneur du dialogue.
    let container = window.focused(cx);
    opened.update(cx, |v, _| {
        v.dialog = Some(id);
        v.container = container;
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
    /// Nom proposé par le dernier aperçu sans nom tapé : montré en indice et envoyé tel quel, le nom
    /// montré est donc le nom créé. Vide : au démon d'en tirer un.
    proposed: String,
    pub(crate) tab: Tab,
    form: Form,
    pub(crate) name: Entity<InputState>,
    existing: Entity<InputState>,
    base: Entity<InputState>,
    branch: Entity<InputState>,
    note: Entity<InputState>,
    pub(crate) item: Entity<InputState>,
    /// Hébergeur de chaque projet (`Init::forges`).
    forges: Vec<(String, String)>,
    /// Résultats de la dernière recherche de PR ou d'issues, et celui choisi.
    pub(crate) items: Vec<v1::WorkItem>,
    pub(crate) chosen: Option<v1::WorkItem>,
    /// `issueCommand` de l'aperçu lancée à la création : (PR ou issue choisie, empreinte) approuvés par
    /// la case, qui ne valent que pour cet élément-là et tant que l'aperçu montre cette empreinte-là.
    issue_approved: Option<(String, String)>,
    /// Champs de la section « Agent » ; `None` : démon sans `agent.v1`.
    agent: Option<Entity<AgentFields>>,
    /// Section « Agent » ouverte, et sa case « Lancer un agent » : l'agent ne part que les deux vrais.
    agent_open: bool,
    pub(crate) agent_on: bool,
    /// Depuis une PR ou une issue avec `issueCommand` : « Lancer un agent » (vrai) ou « Commande du
    /// dépôt ».
    pub(crate) issue_agent: bool,
    /// URL mise dans l'invite au dernier choix d'élément : remplacée au suivant tant qu'on n'y a pas
    /// touché.
    prefilled: String,
    /// Prochaine image : l'invite reçoit l'URL de l'élément choisi.
    prefill: bool,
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
    /// Refus de la création, ou de la recherche de références.
    pub(crate) error: Option<String>,
    /// Refus du dernier aperçu : part avec le suivant.
    preview_error: Option<String>,
    busy: bool,
    /// Ce dialogue : un autre peut être posé dessus quand la réponse arrive.
    dialog: Option<DialogId>,
    /// Dialogue fermé, la création peut-être encore en route.
    closed: bool,
    /// Erreur de fichier déjà dite par un toast (C27).
    told: String,
    /// Prochaine image : focus au champ de l'onglet montré (absent de l'arbre avant elle).
    focus_field: bool,
    /// Conteneur du dialogue (barre de titre, contenu et pied), pour savoir si le focus y est.
    container: Option<FocusHandle>,
    reload: Task<()>,
    search: Task<()>,
    item_search: Task<()>,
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
        let item = input("#123, !45, URL ou texte", window, cx);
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
            (Field::Item, &item),
        ] {
            subs.push(
                cx.subscribe_in(state, window, move |v, input, e, window, cx| {
                    v.on_input(field, input, e, window, cx)
                }),
            );
        }
        // ⌘Entrée dans tout le dialogue. Pas une liaison de touches : gpui-kit la prend déjà pour ses
        // champs et ses listes, et rien ne la reçoit quand le focus est au conteneur du dialogue.
        let this = cx.weak_entity();
        subs.push(cx.intercept_keystrokes(move |e, window, cx| {
            let pressed =
                e.keystroke.key == "enter" && e.keystroke.modifiers == Modifiers::secondary_key(cx);
            // Liste ouverte : elle choisit l'entrée surlignée.
            if !pressed || e.context_stack.iter().any(|c| c.contains("List")) {
                return;
            }
            this.update(cx, |v, cx| {
                if v.has_focus(window, cx) {
                    cx.stop_propagation();
                    v.submit(window, cx);
                }
            })
            .ok();
        }));
        // Défaut depuis une issue : l'agent si celui par défaut est installé et activé.
        let issue_agent = init
            .agents
            .as_ref()
            .is_some_and(|c| crate::agents::launchable(c).any(|a| a.id == c.default_agent));
        let agent = init.agents.as_ref().map(|catalog| {
            let fields = cx.new(|cx| AgentFields::new("new-workspace-agent", catalog, window, cx));
            // ⌘↩ : déjà pris par l'interception ci-dessus.
            subs.push(cx.subscribe(&fields, |v, _, e: &AgentFieldsEvent, cx| {
                if matches!(e, AgentFieldsEvent::Edited | AgentFieldsEvent::Agent(_))
                    && v.error.take().is_some()
                {
                    cx.notify();
                }
            }));
            fields
        });
        let mut view = Self {
            conn,
            launch,
            spaces: init.spaces,
            project_id: init.project_id,
            project,
            parent,
            preview: v1::CreatePreview::default(),
            proposed: String::new(),
            tab: Tab::Name,
            form: Form::default(),
            name,
            existing,
            base,
            branch,
            note,
            item,
            forges: init.forges,
            items: Vec::new(),
            chosen: None,
            issue_approved: None,
            agent,
            agent_open: false,
            agent_on: false,
            issue_agent,
            prefilled: String::new(),
            prefill: false,
            refs: Vec::new(),
            searching: None,
            advanced: false,
            run_setup: true,
            reset_setup: true,
            decision_required: false,
            create_more: false,
            error: None,
            preview_error: None,
            busy: false,
            dialog: None,
            closed: false,
            told: String::new(),
            focus_field: true,
            container: None,
            reload: Task::ready(()),
            search: Task::ready(()),
            item_search: Task::ready(()),
            _subs: subs,
        };
        if !init.name.is_empty() {
            view.form.name.clone_from(&init.name);
            view.name
                .update(cx, |i, cx| i.set_value(init.name, window, cx));
        }
        if !init.base.is_empty() {
            view.form.base.clone_from(&init.base);
            view.base
                .update(cx, |i, cx| i.set_value(init.base, window, cx));
        }
        match init.preview {
            Ok(preview) => view.set_preview(preview, window, cx),
            Err(e) => view.preview_error = Some(e),
        }
        if init.smart && !view.provider().is_empty() {
            view.tab = Tab::Smart;
        }
        if !init.item.is_empty() {
            view.tab = Tab::Smart;
            view.form.item.clone_from(&init.item);
            let query = init.item.clone();
            view.item
                .update(cx, |i, cx| i.set_value(init.item, window, cx));
            view.find_items(query, window, cx);
        }
        view
    }

    /// Hébergeur du projet choisi (`github`, `gitlab`), sinon vide.
    fn provider(&self) -> &str {
        let found = self.forges.iter().find(|(p, _)| *p == self.project_id);
        found.map_or("", |(_, f)| f.as_str())
    }

    /// PR, MR et issues du projet qui répondent à `query`, après `ITEM_DEBOUNCE` ; la recherche
    /// précédente est abandonnée (aucun appel par frappe).
    fn find_items(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let req = v1::WorkItemSearch {
            project_id: self.project_id.clone(),
            query,
            kinds: match self.tab {
                Tab::Forge => vec!["pr".into()],
                _ => Vec::new(),
            },
        };
        self.item_search = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(ITEM_DEBOUNCE).await;
            let found = call(cx, async move { conn.work_item_search(req).await }).await;
            this.update(cx, |v, cx| {
                match found {
                    Ok(found) => v.items = found.items,
                    Err(e) => v.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Une PR, une MR ou une issue choisie : l'espace partira d'elle.
    fn choose_item(&mut self, item: v1::WorkItem, cx: &mut Context<Self>) {
        self.chosen = Some(item);
        self.issue_approved = None;
        self.prefill = true;
        self.items.clear();
        self.clear_errors();
        cx.notify();
    }

    /// `issueCommand` de l'aperçu, développée pour la PR ou l'issue choisie (texte exact écrit au
    /// terminal) ; `None` : rien de choisi, aucune commande, ou URL / numéro impossibles à citer.
    pub(crate) fn issue_command(&self) -> Option<(v1::SetupInfo, Option<String>)> {
        let chosen = self.chosen.as_ref()?;
        let info = self.preview.issue_command.clone()?;
        if info.script.is_empty() {
            return None;
        }
        let host = chosen
            .url
            .strip_prefix("https://")
            .and_then(|r| r.split('/').next())
            .unwrap_or("");
        let windows = cfg!(windows);
        let expanded = nyris_runtime::quote::issue_command(
            &info.script,
            &chosen.url,
            host,
            chosen.number,
            windows,
        );
        Some((info, expanded))
    }

    /// Choix « Lancer un agent » / « Commande du dépôt » montré : PR ou issue choisie dont le dépôt a
    /// une `issueCommand`, démon avec `agent.v1`.
    fn issue_choice(&self) -> bool {
        self.agent.is_some()
            && matches!(self.tab, Tab::Smart | Tab::Forge)
            && self.issue_command().is_some()
    }

    /// `WorkspaceCreate.agent` part : « Lancer un agent » choisi depuis l'issue, sinon la section ouverte
    /// et sa case cochée.
    pub(crate) fn sends_agent(&self) -> bool {
        match self.issue_choice() {
            true => self.issue_agent,
            false => self.agent.is_some() && self.agent_open && self.agent_on,
        }
    }

    /// Case de la commande d'issue cochée (`Some(empreinte)`) ou non, pour l'élément choisi.
    pub(crate) fn approve_issue(&mut self, hash: Option<String>) {
        let key = self.chosen.as_ref().map(item_key);
        self.issue_approved = hash.zip(key).map(|(h, k)| (k, h));
    }

    /// La commande d'issue `info` approuvée pour l'élément choisi et cette empreinte.
    fn issue_approved_for(&self, info: &v1::SetupInfo) -> bool {
        let chosen = self.chosen.as_ref().map(item_key);
        self.issue_approved
            .as_ref()
            .is_some_and(|(k, h)| Some(k) == chosen.as_ref() && *h == info.hash)
    }

    /// La commande d'issue part sans case à cocher : approuvée avant pour ce projet, et pas pour une PR (elle
    /// tournerait sur le contenu de la PR : le démon ne prend que l'approbation de cette création).
    pub(crate) fn issue_trusted(&self, info: &v1::SetupInfo) -> bool {
        info.trusted && self.chosen.as_ref().is_none_or(|i| i.kind != "pr")
    }

    /// L'URL de l'élément choisi dans l'invite, si l'invite est vide ou porte encore l'URL d'avant.
    /// Aucun élément choisi : l'URL encore intacte est retirée de l'invite.
    fn prefill_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fields) = self.agent.clone() else {
            return;
        };
        let url = self
            .chosen
            .as_ref()
            .map_or(String::new(), |i| i.url.clone());
        let typed = fields.read(cx).prompt_text(cx);
        let untouched = typed.trim().is_empty() || typed == self.prefilled;
        if untouched && typed != url {
            self.prefilled = fields.update(cx, |f, cx| f.prefill(&url, window, cx));
        }
    }

    /// Le focus est dans ce dialogue, pas dans un autre posé dessus.
    fn has_focus(&self, window: &Window, cx: &App) -> bool {
        let container = self.container.as_ref();
        container.is_some_and(|c| c.contains_focused(window, cx))
    }

    /// Requête que « Créer » envoie, d'après le formulaire (pure) ; « Nom » vide : le nom proposé.
    /// L'agent (champs d'une autre vue) est ajouté par `submit`.
    pub fn request(&self) -> v1::WorkspaceCreate {
        let f = &self.form;
        if matches!(self.tab, Tab::Smart | Tab::Forge) {
            let link = |i: &v1::WorkItem| format!("{}:{}", i.provider, i.number);
            let chosen = self.chosen.as_ref();
            let review = chosen.filter(|i| i.kind == "pr").map(link);
            let issue = chosen.filter(|i| i.kind == "issue").map(link);
            // L'agent remplace `issueCommand` : rien à approuver.
            let approved_issue_hash = match self.issue_command() {
                _ if self.sends_agent() => String::new(),
                Some((info, Some(_))) if self.issue_approved_for(&info) => info.hash,
                _ => String::new(),
            };
            return v1::WorkspaceCreate {
                project_id: self.project_id.clone(),
                name: f.name.trim().into(),
                setup: self.setup_choice().into(),
                parent_id: f.parent.clone(),
                comment: f.note.trim().into(),
                from_review: review.unwrap_or_default(),
                from_issue: issue.unwrap_or_default(),
                approved_issue_hash,
                ..Default::default()
            };
        }
        let existing = self.tab == Tab::Branch;
        let name = match f.name.trim() {
            "" => &self.proposed,
            name => name,
        };
        v1::WorkspaceCreate {
            project_id: self.project_id.clone(),
            name: name.into(),
            branch: if existing { &f.existing } else { &f.branch }.trim().into(),
            existing_branch: existing,
            base_ref: if existing { "" } else { f.base.trim() }.into(),
            setup: self.setup_choice().into(),
            parent_id: f.parent.clone(),
            comment: f.note.trim().into(),
            ..Default::default()
        }
    }

    /// Non approuvé, ou refusé par le démon → sauté, sauf si l'invite l'approuve (`submit`) ; aucun
    /// setup connu → la politique du projet (`""`) ; sinon la case.
    fn setup_choice(&self) -> &'static str {
        if self.untrusted() {
            return "skip";
        }
        match &self.preview.setup {
            Some(s) if !s.source.is_empty() => {
                if self.run_setup {
                    "run"
                } else {
                    "skip"
                }
            }
            _ => "",
        }
    }

    /// Script de setup du fichier du dépôt pas encore approuvé. Un script local n'a pas à l'être
    /// (§5.8), même à côté d'un fichier (ignoré ou invalide) ou des commandes d'onglet du dépôt.
    pub(crate) fn untrusted(&self) -> bool {
        self.decision_required
            || self.preview.setup.as_ref().is_some_and(|s| {
                matches!(s.source.as_str(), "file" | "both") && !s.trusted && !local_with_tabs(s)
            })
    }

    fn input(&self, field: Field) -> &Entity<InputState> {
        match field {
            Field::Name => &self.name,
            Field::Existing => &self.existing,
            Field::Base => &self.base,
            Field::Branch => &self.branch,
            Field::Note => &self.note,
            Field::Item => &self.item,
        }
    }

    fn value_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Name => &mut self.form.name,
            Field::Existing => &mut self.form.existing,
            Field::Base => &mut self.form.base,
            Field::Branch => &mut self.form.branch,
            Field::Note => &mut self.form.note,
            Field::Item => &mut self.form.item,
        }
    }

    /// Une frappe relit l'aperçu (et, dans un champ de référence, la recherche) après `DEBOUNCE`.
    fn on_input(
        &mut self,
        field: Field,
        input: &Entity<InputState>,
        e: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(e, InputEvent::Change) {
            return;
        }
        let value = input.read(cx).value().to_string();
        // Posée par nous (`pick`, « Créer d'autres ») : rien à relire.
        if *self.value_mut(field) == value {
            return;
        }
        *self.value_mut(field) = value.clone();
        if field == Field::Note {
            // Pas dans l'aperçu : son refus reste.
            self.error = None;
        } else {
            self.clear_errors();
        }
        if field == Field::Item {
            self.chosen = None;
            self.prefill_prompt(window, cx);
            self.find_items(value, window, cx);
            cx.notify();
            return;
        }
        if matches!(field, Field::Existing | Field::Base) {
            self.searching = Some(field);
            self.find_refs(value, window, cx);
        } else {
            self.end_search();
        }
        if field != Field::Note {
            self.reload(true, window, cx);
        }
        cx.notify();
    }

    fn clear_errors(&mut self) {
        self.error = None;
        self.preview_error = None;
    }

    /// Liste de références fermée ; une recherche en route est abandonnée.
    fn end_search(&mut self) {
        self.search = Task::ready(());
        self.searching = None;
        self.refs.clear();
    }

    /// Vide `field` et sa copie.
    fn clear(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.value_mut(field).clear();
        let input = self.input(field).clone();
        input.update(cx, |i, cx| i.set_value("", window, cx));
    }

    /// Autre projet : rien du précédent ne reste (aperçu, nom proposé, parent, recherche, erreurs),
    /// et l'aperçu est relu de suite ; la case du setup reprendra sa politique.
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
        self.end_search();
        self.item_search = Task::ready(());
        self.items.clear();
        self.chosen = None;
        self.prefill_prompt(window, cx);
        self.issue_approved = None;
        if self.tab == Tab::Forge && self.provider().is_empty() {
            self.tab = Tab::Smart;
        }
        self.clear_errors();
        self.decision_required = false;
        self.reset_setup = true;
        self.proposed.clear();
        self.preview = Default::default();
        self.show_hints(window, cx);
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
                    v.preview_error = Some(error_text(&e));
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
        // Un nom tapé revient tel quel : le nom proposé, lui, attend que le champ soit vidé.
        if self.form.name.trim().is_empty() {
            self.proposed = preview.name.clone();
        }
        let setup = preview.setup.clone().unwrap_or_default();
        // Setup connu : sa confiance et sa politique disent mieux qu'un refus d'avant l'aperçu.
        if !setup.source.is_empty() {
            self.decision_required = false;
        }
        if std::mem::take(&mut self.reset_setup) {
            self.run_setup = setup.policy != "skip-by-default";
        }
        if !setup.file_error.is_empty() && setup.file_error != self.told {
            self.told = setup.file_error.clone();
            struct SetupFileError;
            show_toast(
                Notification::error(file_error(&setup.file, &setup.file_error))
                    .title("Fichier du dépôt ignoré")
                    .id::<SetupFileError>(),
                cx,
            );
        }
        self.preview = preview;
        self.preview_error = None;
        self.show_hints(window, cx);
        cx.notify();
    }

    /// Indices des champs vides : nom proposé, branche et base de l'aperçu.
    fn show_hints(&self, window: &mut Window, cx: &mut Context<Self>) {
        let base = match self.preview.base_ref.as_str() {
            "" => String::new(),
            b => format!("{b} (par défaut)"),
        };
        for (input, hint) in [
            (&self.name, self.proposed.clone()),
            (&self.branch, self.preview.branch.clone()),
            (&self.base, base),
        ] {
            input.update(cx, |i, cx| i.set_placeholder(hint, window, cx));
        }
    }

    /// Référence choisie dans la liste : elle remplit le champ qui l'a cherchée.
    fn pick(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.searching else {
            return;
        };
        *self.value_mut(field) = name.clone();
        let input = self.input(field).clone();
        input.update(cx, |i, cx| i.set_value(name, window, cx));
        self.end_search();
        self.clear_errors();
        self.reload(false, window, cx);
        cx.notify();
    }

    /// Autre onglet : son champ prend le focus, celui de l'ancien quitte l'arbre.
    fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.focus_field = true;
            self.items.clear();
            self.chosen = None;
            self.prefill_prompt(window, cx);
            if matches!(tab, Tab::Smart | Tab::Forge) && !self.form.item.trim().is_empty() {
                self.find_items(self.form.item.clone(), window, cx);
            }
            self.end_search();
            self.clear_errors();
            self.reload(false, window, cx);
            cx.notify();
        }
    }

    /// « Créer » : script du dépôt non approuvé, l'invite le montre d'abord ; sinon la requête part.
    pub(crate) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.closed {
            return;
        }
        let mut req = self.request();
        if matches!(self.tab, Tab::Smart | Tab::Forge) && self.chosen.is_none() {
            self.error = Some("Choisissez une PR ou une issue".into());
            cx.notify();
            return;
        }
        if let Some(fields) = self.agent.as_ref().filter(|_| self.sends_agent()) {
            match fields.read(cx).launch(cx) {
                Ok(launch) => req.agent = Some(launch),
                Err(why) => {
                    self.error = Some(why.into());
                    cx.notify();
                    return;
                }
            }
        }
        if !self.ask_trust(&req, window, cx) {
            self.send(req, window, cx);
        }
    }

    /// Script du dépôt non approuvé et connu : l'invite, dont le choix envoie `req` telle quelle,
    /// avec l'empreinte du script montré ; Échap revient au dialogue. Faux : rien à demander.
    fn ask_trust(
        &mut self,
        req: &v1::WorkspaceCreate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(setup) = self.preview.setup.clone().filter(trust::needs_trust) else {
            return false;
        };
        let (view, req, hash) = (cx.weak_entity(), req.clone(), setup.hash.clone());
        let local_only = local_with_tabs(&setup);
        let on = move |choice, window: &mut Window, cx: &mut App| {
            let mut req = req.clone();
            if choice != TrustChoice::Skip {
                req.approved_setup_hash = hash.clone();
                req.always_trust = choice == TrustChoice::Always;
            }
            view.update(cx, |v, cx| {
                // Script local à côté des commandes d'onglet : la case décide du setup, l'invite
                // des seules commandes (J3c).
                req.setup = match (local_only, choice) {
                    (true, _) if v.run_setup => "run",
                    (true, _) | (false, TrustChoice::Skip) => "skip",
                    (false, _) => "run",
                }
                .into();
                v.send(req, window, cx)
            })
            .ok();
        };
        // Script local seul à côté des commandes : il ne part que case cochée.
        let local_runs = !local_only || self.run_setup;
        trust::prompt_setup(&setup, false, local_runs, on, window, cx);
        true
    }

    /// Envoie la requête ; lancée : dialogue fermé, ou, « Créer d'autres » cochée, gardé ouvert,
    /// nom et branches vidés. Refusée : l'erreur sous les champs, ou en toast si le dialogue a été
    /// fermé entre-temps ; refusée faute d'approbation : `ask_again`.
    fn send(&mut self, req: v1::WorkspaceCreate, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.closed {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        // « Créer d'autres » : l'utilisateur reste dans le dialogue, l'espace ne s'affiche pas.
        let sent = (self.launch)(req.clone(), !self.create_more, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let sent = sent.await;
            let refused = sent.as_ref().err().map(|e| refusal_text(&req, e));
            let open = this.update_in(cx, |v, window, cx| {
                if !v.closed {
                    v.answered(req, sent, window, cx);
                }
                !v.closed
            });
            if let (false, Some(text)) = (open.unwrap_or(false), refused) {
                cx.update(|_, cx| {
                    show_toast(Notification::error(text).title("Espace non créé"), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// Réponse du démon, dialogue encore ouvert.
    fn answered(
        &mut self,
        req: v1::WorkspaceCreate,
        sent: Result<(), ClientError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match sent {
            Ok(()) if self.create_more => {
                for field in [Field::Name, Field::Existing, Field::Branch] {
                    self.clear(field, window, cx);
                }
                self.end_search();
                self.proposed.clear();
                // Dossier et branche de l'espace qu'on vient de créer ; le setup vaut toujours.
                self.preview.path.clear();
                self.preview.branch.clear();
                self.show_hints(window, cx);
                self.focus_field = true;
                self.reload(false, window, cx);
            }
            Ok(()) => {
                self.closed = true;
                if let Some(id) = self.dialog {
                    window.close_dialog_by_id(id, cx);
                }
            }
            Err(e) => {
                self.error = Some(refusal_text(&req, &e));
                if matches!(&e, ClientError::Daemon(d) if d.code == "setup_decision_required") {
                    self.decision_required = true;
                    self.ask_again(req, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Le démon veut une décision que l'aperçu ne laissait pas prévoir (script ajouté ou changé
    /// depuis) : l'aperçu relu, l'invite montre ce script et relance `req`. Script approuvé
    /// entre-temps, ou politique `ask` : la case, à cocher ou non avant « Créer ».
    fn ask_again(&mut self, req: v1::WorkspaceCreate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        self.busy = true;
        let ask = v1::WorkspaceCreatePreview {
            project_id: req.project_id.clone(),
            name: req.name.clone(),
            branch: req.branch.clone(),
            existing_branch: req.existing_branch,
            base_ref: req.base_ref.clone(),
            ..Default::default()
        };
        cx.spawn_in(window, async move |this, cx| {
            let preview = call(cx, async move { conn.workspace_create_preview(ask).await }).await;
            this.update_in(cx, |v, window, cx| {
                v.busy = false;
                cx.notify();
                // Autre projet choisi, ou dialogue fermé entre-temps : la demande tombe.
                if v.closed || v.project_id != req.project_id {
                    return;
                }
                let Ok(preview) = preview else {
                    return;
                };
                v.set_preview(preview, window, cx);
                if v.ask_trust(&req, window, cx) {
                    v.error = None;
                } else if !v.untrusted() {
                    v.error = Some("Ce projet demande s'il faut lancer le setup".into());
                }
            })
            .ok();
        })
        .detach();
    }

    /// Lignes « PR #412 · Ajoute… · ouverte » des résultats, titre échappé et tronqué.
    fn item_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        v_flex().children(self.items.iter().enumerate().map(|(n, item)| {
            let selector = format!("new-workspace-item-{n}");
            let chosen = item.clone();
            Button::new(("new-workspace-item", n))
                .label(item_line(item))
                .ghost()
                .xsmall()
                .text_color(muted)
                .debug_selector(move || selector)
                .on_click(cx.listener(move |v, _, _, cx| v.choose_item(chosen.clone(), cx)))
        }))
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

/// « PR #412 · Ajoute la page · ouverte » ; « MR !45 » sur GitLab ; titre de l'hébergeur échappé
/// (`hyperlink::display`) et tronqué.
pub(crate) fn item_line(item: &v1::WorkItem) -> String {
    let noun = match (item.kind.as_str(), item.provider.as_str()) {
        ("pr", "gitlab") => format!("MR !{}", item.number),
        ("pr", _) => format!("PR #{}", item.number),
        _ => format!("Issue #{}", item.number),
    };
    let mut title: String = item.title.chars().take(ITEM_TITLE).collect();
    if item.title.chars().count() > ITEM_TITLE {
        title.push('…');
    }
    let title = crate::terminal::hyperlink::display(&title);
    let state = match item.state.as_str() {
        "open" => "ouverte",
        "draft" => "brouillon",
        "merged" => "fusionnée",
        "closed" => "fermée",
        _ => "",
    };
    let fork = if item.fork { " · fork" } else { "" };
    match state {
        "" => format!("{noun} · {title}{fork}"),
        s => format!("{noun} · {title} · {s}{fork}"),
    }
}

/// « <fichier> invalide, ignoré : <erreur> ».
pub(crate) fn file_error(file: &str, error: &str) -> String {
    let file = if file.is_empty() {
        "Fichier du dépôt"
    } else {
        file
    };
    format!("{file} invalide, ignoré : {error}")
}

impl Render for NewWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_field) {
            let field = match self.tab {
                Tab::Name => &self.name,
                Tab::Branch => &self.existing,
                Tab::Smart | Tab::Forge => &self.item,
            };
            field.update(cx, |i, cx| i.focus(window, cx));
        }
        if std::mem::take(&mut self.prefill) {
            self.prefill_prompt(window, cx);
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
        let forge = match self.provider() {
            "github" => Some("GitHub"),
            "gitlab" => Some("GitLab"),
            _ => None,
        };
        let smart_tab = forge.map(|_| tab("new-workspace-tab-smart", "Smart", Tab::Smart, cx));
        let forge_tab = forge.map(|f| tab("new-workspace-tab-forge", f, Tab::Forge, cx));
        let by_item = matches!(self.tab, Tab::Smart | Tab::Forge);
        let item_rows = by_item.then(|| self.item_rows(cx));
        let chosen = self.chosen.as_ref().filter(|_| by_item).map(|item| {
            div()
                .debug_selector(|| "new-workspace-chosen".into())
                .text_sm()
                .child(format!("Depuis : {}", item_line(item)))
        });
        let command_row = self
            .issue_command()
            .filter(|_| by_item)
            .map(|(info, expanded)| {
                let shown = match &expanded {
                    Some(c) => format!(
                        "Commande d'issue : {}",
                        crate::terminal::hyperlink::display(c)
                    ),
                    None => "Commande d'issue refusée : URL ou numéro impossibles à citer".into(),
                };
                let row = v_flex()
                    .gap_1()
                    .debug_selector(|| "new-workspace-issue-command".into())
                    .child(div().text_sm().text_color(muted).child(shown));
                let label = match self.chosen.as_ref().is_some_and(|i| i.kind == "pr") {
                    true => "Approuver et lancer cette commande sur le contenu de la PR",
                    false => "Approuver et lancer cette commande",
                };
                match (expanded.is_some(), self.issue_trusted(&info)) {
                    (false, _) => row,
                    (true, true) => row.child(div().text_xs().text_color(muted).child("Approuvée")),
                    (true, false) => row.child(
                        Checkbox::new("new-workspace-issue-run")
                            .label(label)
                            .checked(self.issue_approved_for(&info))
                            .on_click(cx.listener(move |v, checked: &bool, _, cx| {
                                v.approve_issue(checked.then(|| info.hash.clone()));
                                cx.notify();
                            })),
                    ),
                }
            });
        // Depuis une PR ou une issue avec `issueCommand` : l'agent ou la commande du dépôt.
        let issue_row = match self.issue_choice() {
            false => command_row.map(IntoElement::into_any_element),
            true => {
                let this = cx.weak_entity();
                let choice = RadioGroup::vertical("new-workspace-issue-choice")
                    .child(
                        Radio::new("new-workspace-issue-agent")
                            .label("Lancer un agent")
                            .accessibility_label("Lancer un agent")
                            .debug_selector(|| "new-workspace-issue-agent".into()),
                    )
                    .child(
                        Radio::new("new-workspace-issue-repo")
                            .label("Commande du dépôt")
                            .accessibility_label("Commande du dépôt")
                            .debug_selector(|| "new-workspace-issue-repo".into()),
                    )
                    .selected_index(Some(if self.issue_agent { 0 } else { 1 }))
                    .on_click(move |ix, _, cx| {
                        this.update(cx, |v, cx| {
                            v.issue_agent = *ix == 0;
                            v.error = None;
                            cx.notify();
                        })
                        .ok();
                    });
                let shown = match self.issue_agent {
                    true => self.agent.clone().map(IntoElement::into_any_element),
                    false => command_row.map(IntoElement::into_any_element),
                };
                Some(
                    v_flex()
                        .gap_2()
                        .debug_selector(|| "new-workspace-issue-choice".into())
                        .child(choice)
                        .children(shown)
                        .into_any_element(),
                )
            }
        };
        // Section « Agent » : fermée par défaut ; la case, puis les champs.
        let agent_section = self
            .agent
            .clone()
            .filter(|_| !self.issue_choice())
            .map(|fields| {
                let open = self.agent_open;
                v_flex()
                    .gap_2()
                    .child(
                        Button::new("new-workspace-agent")
                            .label(if open { "▾ Agent" } else { "▸ Agent" })
                            .accessibility_label("Agent")
                            .aria_expanded(open)
                            .ghost()
                            .small()
                            .debug_selector(|| "new-workspace-agent".into())
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.agent_open = !v.agent_open;
                                v.error = None;
                                cx.notify();
                            })),
                    )
                    .when(open, |c| {
                        c.child(
                            div()
                                .debug_selector(|| "new-workspace-agent-on".into())
                                .child(
                                    Checkbox::new("new-workspace-agent-on")
                                        .label("Lancer un agent")
                                        .checked(self.agent_on)
                                        .on_click(cx.listener(|v, checked: &bool, _, cx| {
                                            v.agent_on = *checked;
                                            v.error = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .when(self.agent_on, |c| c.child(fields))
                    })
            });
        let base_results = self.results(Field::Base, cx);
        let branch_results = self.results(Field::Existing, cx);
        let setup_row = if self.untrusted() {
            Some(
                div()
                    .debug_selector(|| "new-workspace-untrusted".into())
                    .text_sm()
                    .text_color(muted)
                    .child("Script de setup non approuvé"),
            )
        } else if setup.source.is_empty() {
            None
        } else {
            Some(
                div().debug_selector(|| "new-workspace-setup".into()).child(
                    Checkbox::new("new-workspace-setup")
                        .label("Lancer le setup")
                        .checked(self.run_setup)
                        .on_click(cx.listener(|v, checked: &bool, _, cx| {
                            v.run_setup = *checked;
                            cx.notify();
                        })),
                ),
            )
        };
        // Script non approuvé, ou politique qui demande : jamais caché sous « Avancé ».
        let (told, setup_row) = if self.untrusted() || setup.policy == "ask" {
            (setup_row, None)
        } else {
            (None, setup_row)
        };
        // Texte à moitié tapé : pas d'erreur sous la liste où choisir.
        let listed = self.searching.is_some() && !self.refs.is_empty();
        let preview_error = self.preview_error.clone().filter(|_| !listed);
        let error = self.error.clone().or(preview_error);
        let advanced = self.advanced.then(|| {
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
            .child(
                h_flex()
                    .gap_1()
                    .child(name_tab)
                    .child(branch_tab)
                    .children(smart_tab)
                    .children(forge_tab),
            )
            .when(by_item, |c| {
                c.child(Input::new(&self.item).aria_label("PR ou issue"))
                    .children(item_rows)
                    .children(chosen)
                    .children(issue_row)
            })
            .when(by_name, |c| {
                c.child(Input::new(&self.name).aria_label("Nom"))
                    .child(label("Partir de"))
                    .child(Input::new(&self.base).aria_label("Partir de"))
                    .children(base_results)
            })
            .when(self.tab == Tab::Branch, |c| {
                c.child(Input::new(&self.existing).aria_label("Branche"))
                    .children(branch_results)
            })
            .children(told)
            .children(agent_section)
            .child(
                Button::new("new-workspace-advanced")
                    .label(if self.advanced {
                        "▾ Avancé"
                    } else {
                        "▸ Avancé"
                    })
                    .aria_expanded(self.advanced)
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
                        .child(file_error(&setup.file, &setup.file_error)),
                )
            })
            .children(error.map(|error| {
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

/// Refus de « Créer » : avec un agent, les textes du dialogue « Nouvel agent… »
/// (`agents::launch_error_text`), sinon ceux des espaces.
fn refusal_text(req: &v1::WorkspaceCreate, e: &ClientError) -> String {
    match &req.agent {
        Some(launch) => crate::agents::launch_error_text(e, &launch.agent),
        None => error_text(e),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::sync::Mutex;

    use gpui::{Focusable as _, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::sidebar::{pending, trust};

    /// Refus de « Créer » avec un agent : textes du dialogue « Nouvel agent… » ; sans agent, ceux des
    /// espaces.
    #[test]
    fn agent_refusals_read_like_the_dialog() {
        let refused = |code: &str, message: &str| {
            ClientError::Daemon(v1::Error {
                code: code.into(),
                message: message.into(),
            })
        };
        let with = |agent: &str| v1::WorkspaceCreate {
            agent: Some(v1::AgentLaunch {
                agent: agent.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            refusal_text(
                &with(""),
                &refused("agent_not_installed", "aucun agent installé")
            ),
            "Aucun agent installé et activé : Réglages > Agents"
        );
        assert_eq!(
            refusal_text(
                &with("claude"),
                &refused("invalid_argument", "modèle invalide")
            ),
            "Modèle invalide"
        );
        assert_eq!(
            refusal_text(
                &v1::WorkspaceCreate::default(),
                &refused("invalid_name", "x")
            ),
            "Nom invalide"
        );
    }

    thread_local! {
        /// Dernier dialogue « Nouvel espace » ouvert.
        pub(crate) static OPEN: RefCell<Option<Entity<NewWorkspace>>> = const { RefCell::new(None) };
    }

    /// Requêtes envoyées par un dialogue de test, avec `activate`.
    pub(crate) type Sent = Rc<RefCell<Vec<(v1::WorkspaceCreate, bool)>>>;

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
            issue_command: None,
        }
    }

    /// Dialogue ouvert sur `orca` (instantané de la tâche 2), sans démon ; ce qu'il envoie est noté.
    pub(crate) fn opened(
        cx: &mut VisualTestContext,
        preview: v1::CreatePreview,
    ) -> (Entity<NewWorkspace>, Sent) {
        let sent: Sent = Rc::default();
        let noted = sent.clone();
        let launch: Launch = Rc::new(move |req, activate, _, _| {
            noted.borrow_mut().push((req, activate));
            Task::ready(Ok(()))
        });
        (opened_with(cx, preview, launch), sent)
    }

    /// `opened`, dont la création est `launch`.
    pub(crate) fn opened_with(
        cx: &mut VisualTestContext,
        preview: v1::CreatePreview,
        launch: Launch,
    ) -> Entity<NewWorkspace> {
        cx.update(|window, cx| {
            let init = Init::new(&plan::fixture(), "p-orca", Ok(preview));
            show(init, None, launch, window, cx);
        });
        frame(cx);
        OPEN.with(|c| c.borrow().clone()).expect("dialogue")
    }

    pub(crate) fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let b = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(b.center(), Modifiers::none());
        frame(cx);
    }

    /// Frappes dans `input`, focalisé d'abord : les champs ne relisent que les frappes.
    pub(crate) fn type_in(cx: &mut VisualTestContext, input: &Entity<InputState>, keys: &str) {
        cx.update(|window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
        cx.simulate_keystrokes(keys);
        frame(cx);
    }

    pub(crate) fn create_more(cx: &mut VisualTestContext, view: &Entity<NewWorkspace>) {
        view.update(cx, |v, cx| {
            v.create_more = true;
            cx.notify();
        });
        frame(cx);
    }

    /// Frappe `key` et la relâche : gpui presse le bouton focalisé au relâchement.
    pub(crate) fn press(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        frame(cx);
    }

    /// Clic sur le bouton d'un toast, une fois son arrivée à l'écran finie.
    pub(crate) fn click_toast(cx: &mut VisualTestContext, selector: &'static str) {
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        click(cx, selector);
    }

    pub(crate) fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    pub(crate) fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    pub(crate) fn submit_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    }

    pub(crate) fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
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
        let names: Vec<_> = Init::new(&snap, "", Ok(Default::default()))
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
        click(cx, "new-workspace-advanced");
        let note = view.read_with(cx, |v, _| v.note.clone());
        type_in(cx, &note, "space r e v o i r space");
        view.update(cx, |v, _| v.run_setup = false);
        click(cx, "new-workspace-tab-branch");
        let existing = view.read_with(cx, |v, _| v.existing.clone());
        type_in(cx, &existing, "f e a t / x");
        let req = view.read_with(cx, |v, _| v.request());
        assert_eq!(req.branch, "feat/x");
        assert!(req.existing_branch);
        assert_eq!(
            (req.comment.as_str(), req.setup.as_str()),
            ("revoir", "skip")
        );
    }

    fn untrusted_preview() -> v1::CreatePreview {
        v1::CreatePreview {
            setup: Some(v1::SetupInfo {
                source: "file".into(),
                file: "orca.yaml".into(),
                script: "make".into(),
                hash: trust::tests::HASH.into(),
                policy: "run-by-default".into(),
                ..Default::default()
            }),
            ..preview()
        }
    }

    /// Script du fichier non approuvé : dit sans ouvrir « Avancé » ; « Créer » montre le script, et le
    /// choix relance la création, la saisie intacte. Échap revient au dialogue, rien d'envoyé.
    #[gpui::test]
    fn untrusted_setup_asks_first(cx: &mut TestAppContext) {
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let hash = trust::tests::HASH;
        for (button, expected) in [
            ("trust-run", ("run", hash, false)),
            ("trust-skip", ("skip", "", false)),
            ("trust-always", ("run", hash, true)),
        ] {
            let (view, sent) = opened(cx, untrusted_preview());
            assert!(cx.debug_bounds("new-workspace-untrusted").is_some());
            cx.simulate_keystrokes("h o m a r d");
            cx.simulate_keystrokes(submit_keys());
            frame(cx);
            trust::tests::shown().read_with(cx, |v, _| assert_eq!(v.text.as_ref(), "make"));
            // ⌘Entrée sur l'invite ne vaut pas « Créer ».
            cx.simulate_keystrokes(submit_keys());
            cx.simulate_keystrokes("escape");
            frame(cx);
            assert!(sent.borrow().is_empty() && dialog_open(cx), "Échap");
            assert_eq!(view.read_with(cx, |v, _| v.request().name), "homard");
            click(cx, "new-workspace-create");
            // Un aperçu qui change dessous ne change ni la requête ni l'empreinte montrées.
            view.update_in(cx, |v, window, cx| {
                let mut other = untrusted_preview();
                other.setup.as_mut().unwrap().hash = "autre".into();
                v.set_preview(other, window, cx)
            });
            click(cx, button);
            let sent = sent.borrow();
            assert_eq!(sent.len(), 1, "{button}");
            let req = &sent[0].0;
            assert_eq!(
                (
                    req.setup.as_str(),
                    req.approved_setup_hash.as_str(),
                    req.always_trust
                ),
                expected
            );
            assert_eq!(req.name, "homard");
            assert!(!dialog_open(cx));
            // Deux dialogues fermés d'un coup : le clavier revient à la coquille.
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
            let root = shell.read_with(cx, |s, _| s.focus_handle.clone());
            assert!(cx.update(|window, cx| root.contains_focused(window, cx)));
        }
    }

    /// Script local à côté des seules commandes d'onglet du dépôt, politique `policy`.
    fn local_tabs_preview(policy: &str) -> v1::CreatePreview {
        let mut p = untrusted_preview();
        if let Some(s) = p.setup.as_mut() {
            s.source = "both".into();
            s.script = "# defaultTabs[1] Dev\nmake dev".into();
            s.policy = policy.into();
        }
        p
    }

    /// Requêtes envoyées par chaque bouton de l'invite des onglets, la case « Lancer le setup »
    /// (sous « Avancé », présente) cochée ou décochée au clic selon `run` (`None` : laissée à la
    /// politique), et si l'invite annonce le script local.
    fn local_tabs_sent(
        cx: &mut TestAppContext,
        policy: &str,
        run: Option<bool>,
    ) -> Vec<(String, String, bool)> {
        let (_shell, cx) = crate::shell::tests::setup(cx, "[]");
        let mut out = Vec::new();
        for button in ["trust-skip", "trust-run"] {
            let (view, sent) = opened(cx, local_tabs_preview(policy));
            assert!(cx.debug_bounds("new-workspace-untrusted").is_none());
            click(cx, "new-workspace-advanced");
            assert!(cx.debug_bounds("new-workspace-setup").is_some(), "la case");
            if let Some(run) = run
                && view.read_with(cx, |v, _| v.run_setup) != run
            {
                click(cx, "new-workspace-setup");
                assert_eq!(view.read_with(cx, |v, _| v.run_setup), run, "cliquée");
            }
            cx.simulate_keystrokes("h o m a r d");
            click(cx, "new-workspace-create");
            frame(cx);
            let local = cx.debug_bounds("trust-local").is_some();
            click(cx, button);
            let sent = sent.borrow();
            let req = &sent[0].0;
            out.push((req.setup.clone(), req.approved_setup_hash.clone(), local));
        }
        out
    }

    /// Script local et commandes d'onglet du dépôt : la case « Lancer le setup » reste, et décide du
    /// setup local quel que soit le choix sur les commandes (J3c).
    #[gpui::test]
    fn skipping_repo_tabs_keeps_local_setup(cx: &mut TestAppContext) {
        let hash = trust::tests::HASH.to_owned();
        assert_eq!(
            local_tabs_sent(cx, "run-by-default", None),
            [
                ("run".into(), String::new(), true),
                ("run".into(), hash, true)
            ]
        );
    }

    /// Case décochée : le script local ne part pas, et l'invite ne l'annonce pas ; les commandes
    /// s'approuvent quand même.
    #[gpui::test]
    fn unchecked_local_setup_not_run(cx: &mut TestAppContext) {
        let hash = trust::tests::HASH.to_owned();
        assert_eq!(
            local_tabs_sent(cx, "run-by-default", Some(false)),
            [
                ("skip".into(), String::new(), false),
                ("skip".into(), hash, false)
            ]
        );
    }

    /// `skip-by-default` : la case part décochée, le script local ne part pas.
    #[gpui::test]
    fn local_setup_skip_by_default_respected(cx: &mut TestAppContext) {
        let hash = trust::tests::HASH.to_owned();
        assert_eq!(
            local_tabs_sent(cx, "skip-by-default", None),
            [
                ("skip".into(), String::new(), false),
                ("skip".into(), hash, false)
            ]
        );
    }

    /// Le démon répond `setup_decision_required` à une création partie sans setup connu : l'aperçu
    /// est relu, l'invite montre le script, et le choix relance la même création.
    #[gpui::test]
    fn required_decision_opens_the_prompt(cx: &mut TestAppContext) {
        let refused = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(_) => {
                let mut p = untrusted_preview();
                if !refused.load(std::sync::atomic::Ordering::Relaxed) {
                    p.setup = None;
                }
                Some(Reply::CreatePreview(p))
            }
            Method::WorkspaceCreate(c) if c.setup.is_empty() => {
                refused.store(true, std::sync::atomic::Ordering::Relaxed);
                Some(Reply::Error(refusal("setup_decision_required")))
            }
            Method::WorkspaceCreate(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op-new".into(),
            })),
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn, "w2");
        open_by_keys(cx);
        cx.simulate_keystrokes("a");
        cx.simulate_keystrokes(submit_keys());
        wait_for(cx, "invite", |cx| cx.debug_bounds("trust-run").is_some());
        click(cx, "trust-run");
        wait_for(cx, "créé", |cx| !dialog_open(cx));
        let sent: Vec<_> = creations(&asked)
            .into_iter()
            .map(|c| (c.name, c.setup, c.approved_setup_hash))
            .collect();
        let hash = trust::tests::HASH.to_owned();
        assert_eq!(
            sent,
            [
                ("a".into(), "".into(), "".into()),
                ("a".into(), "run".into(), hash)
            ]
        );
    }

    /// Setup sauté parce que la branche porte un autre script : un toast avec « Revoir ».
    #[gpui::test]
    fn changed_setup_toast(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let done = v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: "api".into(),
                setup_skipped: "setup_trust_mismatch".into(),
                ..Default::default()
            })),
            ..Default::default()
        };
        cx.update(|window, cx| {
            let handle = window.window_handle();
            let approved = String::new();
            finish(
                shell.downgrade(),
                conn,
                handle,
                "w2".into(),
                false,
                approved,
            )(done, cx)
        });
        frame(cx);
        assert_eq!(toasts(cx), 1);
        assert!(cx.debug_bounds("trust-review").is_some());
    }

    /// `OperationDone` d'une création dont les commandes d'onglet ne sont pas parties : un seul toast,
    /// avec « Revoir », jamais le code dans celui des avertissements.
    fn tabs_not_run(cx: &mut TestAppContext, skipped: &str) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let done = v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: "api".into(),
                warnings: vec!["default_tabs_not_run".into()],
                setup_skipped: skipped.into(),
                ..Default::default()
            })),
            ..Default::default()
        };
        cx.update(|window, cx| {
            let handle = window.window_handle();
            finish(
                shell.downgrade(),
                conn,
                handle,
                "w2".into(),
                false,
                String::new(),
            )(done, cx)
        });
        frame(cx);
        assert_eq!(toasts(cx), 1);
        assert!(cx.debug_bounds("trust-review").is_some());
    }

    /// Commandes des onglets par défaut non lancées : leur toast, avec « Revoir ».
    #[gpui::test]
    fn default_tabs_not_run_toast(cx: &mut TestAppContext) {
        tabs_not_run(cx, "");
    }

    /// Setup sauté en plus : le toast du setup suffit.
    #[gpui::test]
    fn default_tabs_not_run_with_skipped_setup(cx: &mut TestAppContext) {
        tabs_not_run(cx, "setup_trust_mismatch");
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

    pub(crate) const WORKTREE: [&str; 3] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_WORKTREE,
    ];

    /// Requêtes reçues par le faux démon, dans l'ordre.
    pub(crate) type Asked = Arc<Mutex<Vec<Method>>>;

    /// Faux démon qui annonce `caps` : aperçu `preview()`, instantané de la tâche 2 (révision 7),
    /// une référence ; le reste : `Ok`.
    fn fake(cx: &mut TestAppContext, caps: &[&str]) -> (Arc<Connection>, tempfile::TempDir) {
        let (conn, dir, _) = fake_with(cx, caps, |_| None);
        (conn, dir)
    }

    /// `fake`, dont `special` impose des réponses ; rend aussi les requêtes reçues.
    pub(crate) fn fake_with(
        cx: &mut TestAppContext,
        caps: &[&str],
        special: impl Fn(&Method) -> Option<Reply> + Send + 'static,
    ) -> (Arc<Connection>, tempfile::TempDir, Asked) {
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = nyris_runtime::Paths::from_home(dir.path().join("home")).unwrap();
        let asked = Asked::default();
        let noted = asked.clone();
        let answer = move |method: Option<&Method>| {
            let Some(method) = method else {
                return Reply::Ok(v1::Empty {});
            };
            noted.lock().unwrap().push(method.clone());
            special(method).unwrap_or_else(|| match method {
                Method::WorkspaceCreatePreview(_) => Reply::CreatePreview(preview()),
                // Révision 7 : relu après la fin d'une création (`finish`).
                Method::ProjectList(_) => Reply::ProjectSnapshot(v1::ProjectSnapshot {
                    revision: 7,
                    ..plan::fixture()
                }),
                Method::RefSearch(_) => Reply::RefList(v1::RefList {
                    refs: vec![v1::Ref {
                        name: "origin/main".into(),
                        remote: true,
                        is_default: true,
                    }],
                }),
                _ => Reply::Ok(v1::Empty {}),
            })
        };
        let conn = cx
            .update(|cx| crate::gpui_tokio::Tokio::handle(cx))
            .block_on(crate::test_support::fake_daemon_answering(
                paths, caps, answer,
            ));
        (Arc::new(conn), dir, asked)
    }

    pub(crate) fn refusal(code: &str) -> v1::Error {
        v1::Error {
            code: code.into(),
            message: "english".into(),
        }
    }

    /// Aperçus demandés au faux démon.
    fn previews(asked: &Asked) -> Vec<v1::WorkspaceCreatePreview> {
        let asked = asked.lock().unwrap();
        let preview = |m: &Method| match m {
            Method::WorkspaceCreatePreview(p) => Some(p.clone()),
            _ => None,
        };
        asked.iter().filter_map(preview).collect()
    }

    /// Créations demandées au faux démon.
    fn creations(asked: &Asked) -> Vec<v1::WorkspaceCreate> {
        let asked = asked.lock().unwrap();
        let create = |m: &Method| match m {
            Method::WorkspaceCreate(c) => Some(c.clone()),
            _ => None,
        };
        asked.iter().filter_map(create).collect()
    }

    /// Un aller-retour de plus sur `conn`, dont le faux démon sert les requêtes une à une : ce qui
    /// était parti avant lui a sa réponse, prise en compte.
    pub(crate) fn round_trip(cx: &mut VisualTestContext, conn: &Arc<Connection>, asked: &Asked) {
        frame(cx);
        let conn = conn.clone();
        let done = Rc::new(std::cell::Cell::new(false));
        let seen = done.clone();
        cx.update(|_, cx| {
            let ask = call(cx, async move { conn.workspace_delete_check("fin").await });
            cx.spawn(async move |_| {
                ask.await.ok();
                seen.set(true);
            })
            .detach()
        });
        wait_for(cx, "aller-retour", |_| done.get());
        asked
            .lock()
            .unwrap()
            .retain(|m| !matches!(m, Method::WorkspaceDeleteCheck(_)));
    }

    /// Passe le délai de relecture.
    fn debounce(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(DEBOUNCE);
        frame(cx);
    }

    /// ⌘N sur `w2` : le dialogue ouvert.
    pub(crate) fn open_by_keys(cx: &mut VisualTestContext) -> Entity<NewWorkspace> {
        OPEN.with(|c| c.borrow_mut().take());
        cx.simulate_keystrokes(new_keys());
        wait_for(cx, "dialogue ouvert", dialog_open);
        frame(cx);
        OPEN.with(|c| c.borrow().clone()).expect("dialogue")
    }

    /// Coquille sur `conn`, instantané de la tâche 2, espace `space` affiché.
    pub(crate) fn shell_on<'a>(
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
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |ws, cx| ws.set_connection(conn, cx));
        frame(cx);
        (shell, cx)
    }

    /// Attend `cond` (réponses du faux démon sur Tokio), 10 s au plus.
    pub(crate) fn wait_for(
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

    pub(crate) fn new_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-n"
        } else {
            "ctrl-shift-n"
        }
    }

    pub(crate) fn toasts(cx: &mut VisualTestContext) -> usize {
        cx.update(|window, cx| window.notifications(cx).len())
    }

    /// ⌘N sur `w2` (projet `orca`) : le dialogue s'ouvre sur `orca`, aperçu en indice ; un second
    /// ⌘N sous le dialogue ne fait rien, pas même une requête.
    #[gpui::test]
    fn cmd_n_opens_dialog_with_current_project(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.project_id, "p-orca");
            assert_eq!(v.preview.name, "crabe");
        });
        OPEN.with(|c| c.borrow_mut().take());
        cx.simulate_keystrokes(new_keys());
        // La touche n'atteint pas la coquille sous un dialogue ; la commande, elle, le peut.
        shell.update_in(cx, |s, window, cx| new_workspace(s, window, cx));
        round_trip(cx, &conn, &asked);
        assert_eq!(previews(&asked).len(), 1, "aucun autre aperçu demandé");
        assert!(
            OPEN.with(|c| c.borrow().is_none()),
            "pas de second dialogue"
        );
    }

    /// « Créer un espace depuis une PR ou une issue » : le dialogue en mode « Smart » sur le projet de
    /// l'espace affiché s'il a un hébergeur, sinon le premier (par nom) qui en a un.
    #[gpui::test]
    fn from_item_opens_smart(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let mut snap = plan::fixture();
        for p in &mut snap.projects {
            if p.id == "p-api" {
                p.forge = Some(v1::ForgeRef {
                    provider: "github".into(),
                    ..Default::default()
                });
            }
        }
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        OPEN.with(|c| c.borrow_mut().take());
        shell.update_in(cx, |s, window, cx| new_workspace_from_item(s, window, cx));
        wait_for(cx, "dialogue ouvert", dialog_open);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue");
        view.read_with(cx, |v, _| {
            assert_eq!(v.project_id, "p-api");
            assert_eq!(v.tab, Tab::Smart);
        });
    }

    /// Aucun projet relié à un hébergeur : un toast, aucun dialogue.
    #[gpui::test]
    fn from_item_without_forge_toasts(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn, "w2");
        shell.update_in(cx, |s, window, cx| new_workspace_from_item(s, window, cx));
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1, "« Aucun projet relié à GitHub ou GitLab »");
    }

    /// Ouvert avec un nom (⌘J, « Créer l'espace ») : le champ « Nom » le porte (texte, pas
    /// indication), le premier aperçu le demande, « Créer » l'envoie.
    #[gpui::test]
    fn open_prefills_name(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn, "w2");
        OPEN.with(|c| c.borrow_mut().take());
        shell.update_in(cx, |s, window, cx| {
            open(s, None, Some("feature-x".into()), None, true, window, cx)
        });
        wait_for(cx, "dialogue ouvert", dialog_open);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue");
        view.read_with(cx, |v, cx| {
            assert_eq!(v.name.read(cx).value(), "feature-x");
            assert_eq!(v.request().name, "feature-x");
            assert_eq!(v.project_id, "p-orca");
        });
        assert_eq!(previews(&asked)[0].name, "feature-x");
    }

    /// L'opener appelé avec `supported = false` (C13) : un toast, aucun dialogue, aucune requête.
    #[gpui::test]
    fn no_capability_shows_toast(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn, "w2");
        shell.update_in(cx, |s, window, cx| {
            open(s, Some("p-orca".into()), None, None, false, window, cx)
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
            ..Default::default()
        };
        cx.update(|window, cx| {
            let then = finish(
                shell.downgrade(),
                conn,
                window.window_handle(),
                "w2".into(),
                false,
                String::new(),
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

    /// Carte du nouvel espace ouverte avant la fin de sa création : son document, déjà chargé, est
    /// relu une fois à la fin, pour adopter les onglets par défaut créés entre-temps.
    #[gpui::test]
    fn created_space_doc_reloaded_once(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let name = nyris_runtime::layout::workspace_layout("w2");
        let reads = |asked: &Asked| {
            let asked = asked.lock().unwrap();
            let of_w2 = |m: &&Method| matches!(m, Method::LayoutGet(g) if g.name == name);
            asked.iter().filter(of_w2).count()
        };
        round_trip(cx, &conn, &asked);
        let before = reads(&asked);
        let done = v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: "w2".into(),
                ..Default::default()
            })),
            ..Default::default()
        };
        cx.update(|window, cx| {
            let handle = window.window_handle();
            let (shell, conn) = (shell.downgrade(), conn.clone());
            finish(shell, conn, handle, "w2".into(), false, String::new())(done, cx)
        });
        round_trip(cx, &conn, &asked);
        assert_eq!(reads(&asked), before + 1);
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
            ..Default::default()
        };
        let run = |cx: &mut VisualTestContext, ws: &str, from: &str| {
            let (shell, conn, done) = (shell.downgrade(), conn.clone(), done(ws));
            cx.update(|window, cx| {
                let handle = window.window_handle();
                finish(shell, conn, handle, from.into(), true, String::new())(done, cx)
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

    // Corrections de la revue de la tâche 10.

    /// ⌘Entrée après un passage à l'onglet « Branche » : son champ a le focus, la frappe y va, et la
    /// création part.
    #[gpui::test]
    fn cmd_enter_after_tab_switch(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (_, sent) = opened(cx, preview());
        click(cx, "new-workspace-tab-branch");
        cx.simulate_keystrokes("f e a t");
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        let sent = sent.borrow();
        assert_eq!(sent.len(), 1, "envoyée");
        assert_eq!(sent[0].0.branch, "feat");
    }

    /// ⌘Entrée vaut pour tout le dialogue : liste « Projet » focalisée, ou clic à côté des boutons.
    /// Liste ouverte, elle choisit d'abord l'entrée surlignée.
    #[gpui::test]
    fn cmd_enter_outside_text_fields(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        create_more(cx, &view);
        let project = view.read_with(cx, |v, _| v.project.clone());
        cx.update(|window, cx| project.update(cx, |p, cx| p.focus(window, cx)));
        frame(cx);
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 1, "liste focalisée");

        let b = cx.debug_bounds("new-workspace-cancel").unwrap();
        let beside = gpui::point(b.left() - px(80.), b.center().y);
        cx.simulate_click(beside, Modifiers::none());
        frame(cx);
        assert!(dialog_open(cx));
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 2, "clic dans le vide");

        cx.update(|window, cx| project.update(cx, |p, cx| p.focus(window, cx)));
        frame(cx);
        cx.simulate_keystrokes("enter");
        frame(cx);
        cx.simulate_keystrokes("up");
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 2, "liste ouverte : un choix");
        let chosen = view.read_with(cx, |v, _| v.project_id.clone());
        assert_ne!(chosen, "p-orca", "autre projet choisi");
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 3, "projet choisi");
        assert_eq!(sent.borrow()[2].0.project_id, chosen);
    }

    /// « Créer d'autres » : la branche, existante ou explicite, est vidée comme le nom, et le champ
    /// de l'onglet montré reprend le focus.
    #[gpui::test]
    fn create_more_clears_branches(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        create_more(cx, &view);
        click(cx, "new-workspace-advanced");
        let branch = view.read_with(cx, |v, _| v.branch.clone());
        type_in(cx, &branch, "f i x");
        click(cx, "new-workspace-create");
        assert_eq!(sent.borrow()[0].0.branch, "fix");
        assert_eq!(view.read_with(cx, |v, _| v.request().branch), "");
        assert_eq!(branch.read_with(cx, |i, _| i.value().to_string()), "");

        click(cx, "new-workspace-tab-branch");
        let existing = view.read_with(cx, |v, _| v.existing.clone());
        type_in(cx, &existing, "a");
        click(cx, "new-workspace-create");
        assert_eq!(sent.borrow()[1].0.branch, "a");
        cx.simulate_keystrokes("b");
        frame(cx);
        assert_eq!(view.read_with(cx, |v, _| v.request().branch), "b");
    }

    /// « Créer d'autres » : ni dossier ni branche de l'espace qu'on vient de créer, même si l'aperçu
    /// suivant est refusé ; le setup du projet reste connu.
    #[gpui::test]
    fn create_more_forgets_old_preview(cx: &mut TestAppContext) {
        let created = std::sync::atomic::AtomicBool::new(false);
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(_)
                if created.load(std::sync::atomic::Ordering::Relaxed) =>
            {
                Some(Reply::Error(refusal("git_timeout")))
            }
            Method::WorkspaceCreate(_) => {
                created.store(true, std::sync::atomic::Ordering::Relaxed);
                Some(Reply::OperationStarted(v1::OperationStarted {
                    op_id: "op-new".into(),
                }))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        create_more(cx, &view);
        // Aperçu du nom tapé encore en route à l'envoi : il ne revient pas après.
        cx.simulate_keystrokes("a");
        debounce(cx);
        cx.simulate_keystrokes(submit_keys());
        wait_for(cx, "aperçu suivant refusé", |cx| {
            view.read_with(cx, |v, _| v.preview_error.is_some())
        });
        round_trip(cx, &conn, &asked);
        view.read_with(cx, |v, cx| {
            assert_eq!(v.preview.path, "", "« Dossier »");
            let hint = v.branch.read(cx).presentation().placeholder().to_string();
            assert_eq!(hint, "", "branche");
            assert!(v.preview.setup.is_some(), "même projet");
        });
    }

    /// ⌘Entrée depuis chaque arrêt de Tab du dialogue, ✕ de la barre de titre compris.
    #[gpui::test]
    fn cmd_enter_from_every_tab_stop(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        create_more(cx, &view);
        for tabs in 0..14 {
            for _ in 0..tabs {
                cx.simulate_keystrokes("tab");
            }
            // « Créer d'autres » rend ensuite le focus à « Nom ».
            cx.simulate_keystrokes(submit_keys());
            frame(cx);
            assert_eq!(sent.borrow().len(), tabs + 1, "{tabs} Tab depuis « Nom »");
        }
    }

    /// Entrée presse le bouton focalisé (« Créer », « Annuler ») et rien d'autre : ni un champ ni la
    /// recherche ne créent, et le texte tapé reste.
    #[gpui::test]
    fn enter_presses_only_a_focused_button(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        let (name, base) = view.read_with(cx, |v, _| (v.name.clone(), v.base.clone()));
        type_in(cx, &name, "a b");
        press(cx, "enter");
        type_in(cx, &base, "o");
        press(cx, "enter");
        assert!(sent.borrow().is_empty() && dialog_open(cx));
        assert_eq!(name.read_with(cx, |i, _| i.value().to_string()), "ab");
        cx.update(|window, cx| window.close_all_dialogs(cx));

        // Un dialogue neuf par arrêt de Tab depuis « Nom ».
        let (mut created, mut cancelled) = (0, 0);
        for tabs in 0..9 {
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
            let (_view, sent) = opened(cx, preview());
            for _ in 0..tabs {
                press(cx, "tab");
            }
            press(cx, "enter");
            match (sent.borrow().len(), dialog_open(cx)) {
                (1, false) => created += 1,
                (0, false) => cancelled += 1,
                (0, true) => cx.update(|window, cx| window.close_all_dialogs(cx)),
                other => panic!("{tabs} Tab : {other:?}"),
            }
        }
        assert_eq!(created, 1, "« Créer »");
        assert!(cancelled >= 1, "« Annuler »");
    }

    /// Politique `ask` : la case est montrée sans ouvrir « Avancé » ; sinon elle y reste.
    #[gpui::test]
    fn ask_policy_shows_the_choice(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, _) = opened(cx, preview());
        assert!(cx.debug_bounds("new-workspace-setup").is_none(), "repliée");
        let mut ask = preview();
        ask.setup.as_mut().unwrap().policy = "ask".into();
        view.update_in(cx, |v, window, cx| v.set_preview(ask, window, cx));
        frame(cx);
        assert!(cx.debug_bounds("new-workspace-setup").is_some());
    }

    /// Script local et `orca.yaml` invalide : le fichier est ignoré, le script local se passe de
    /// confiance (§5.8) et se lance.
    #[gpui::test]
    fn local_setup_needs_no_trust(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        let setup = p.setup.as_mut().unwrap();
        setup.file = "orca.yaml".into();
        setup.file_error = "ligne 3 : tabulation".into();
        setup.trusted = false;
        let (view, _) = opened(cx, p);
        assert_eq!(view.read_with(cx, |v, _| v.request().setup), "run");
        assert!(cx.debug_bounds("new-workspace-untrusted").is_none());
    }

    /// Autre projet : rien de l'aperçu du précédent ne reste, avant même le nouvel aperçu.
    #[gpui::test]
    fn project_change_forgets_old_preview(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, _) = opened(cx, preview());
        view.update_in(cx, |v, window, cx| {
            v.error = Some("ancienne erreur".into());
            v.choose_project("p-api".into(), window, cx)
        });
        frame(cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.request().setup, "", "politique du nouveau projet");
            assert_eq!(v.request().name, "");
            assert_eq!(v.preview.path, "");
        });
        assert!(cx.debug_bounds("new-workspace-error").is_none());
    }

    /// Frappes rapprochées dans la base : une seule recherche part, sur le texte final.
    #[gpui::test]
    fn ref_search_is_debounced(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        let base = view.read_with(cx, |v, _| v.base.clone());
        for text in ["m", "a", "i"] {
            type_in(cx, &base, text);
        }
        debounce(cx);
        round_trip(cx, &conn, &asked);
        let queries: Vec<String> = asked
            .lock()
            .unwrap()
            .iter()
            .filter_map(|m| match m {
                Method::RefSearch(q) => Some(q.query.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(queries, ["mai"]);
    }

    /// Recherche en route au changement de projet : abandonnée, ses références ne reviennent pas.
    #[gpui::test]
    fn project_change_drops_ref_search(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        let base = view.read_with(cx, |v, _| v.base.clone());
        type_in(cx, &base, "m");
        view.update_in(cx, |v, window, cx| {
            v.choose_project("p-api".into(), window, cx)
        });
        debounce(cx);
        round_trip(cx, &conn, &asked);
        let searched = asked
            .lock()
            .unwrap()
            .iter()
            .any(|m| matches!(m, Method::RefSearch(_)));
        assert!(!searched, "recherche de l'ancien projet");
        assert!(view.read_with(cx, |v, _| v.refs.is_empty()));
    }

    /// Base à moitié tapée : son refus ne se montre pas sous la liste de résultats, et part quand
    /// une base valable est choisie. Sans résultat, il se montre, puis part avec l'onglet.
    #[gpui::test]
    fn base_error_follows_the_field(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreatePreview(p)
                if !p.base_ref.is_empty() && p.base_ref != "origin/main" =>
            {
                Some(Reply::Error(refusal("invalid_argument")))
            }
            Method::RefSearch(q) if q.query.contains('z') => {
                Some(Reply::RefList(Default::default()))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        let base = view.read_with(cx, |v, _| v.base.clone());
        type_in(cx, &base, "m a i");
        debounce(cx);
        let asked_for = |base: &str| previews(&asked).last().unwrap().base_ref == base;
        let shown = |cx: &mut VisualTestContext| cx.debug_bounds("new-workspace-error").is_some();
        wait_for(cx, "références", |cx| {
            asked_for("mai") && cx.debug_bounds("new-workspace-ref-0").is_some()
        });
        round_trip(cx, &conn, &asked);
        assert!(!shown(cx), "pas sous la liste ouverte");
        click(cx, "new-workspace-ref-0");
        wait_for(cx, "aperçu relu", |_| asked_for("origin/main"));
        round_trip(cx, &conn, &asked);
        assert!(!shown(cx), "base valable");

        type_in(cx, &base, "z");
        debounce(cx);
        wait_for(cx, "base introuvable", shown);
        // La note ne relit pas l'aperçu : son refus vaut toujours.
        click(cx, "new-workspace-advanced");
        let note = view.read_with(cx, |v, _| v.note.clone());
        type_in(cx, &note, "a");
        assert!(shown(cx), "note tapée");
        click(cx, "new-workspace-tab-branch");
        wait_for(cx, "aperçu relu", |_| asked_for(""));
        round_trip(cx, &conn, &asked);
        assert!(!shown(cx), "sans base");
    }

    /// Fin d'une création sous un dialogue ouvert depuis : l'espace s'affiche, le clavier reste au
    /// dialogue.
    #[gpui::test]
    fn end_of_creation_leaves_focus_to_dialog(cx: &mut TestAppContext) {
        let (conn, _dir) = fake(cx, &WORKTREE);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let (view, _) = opened(cx, preview());
        let name = view.read_with(cx, |v, _| v.name.clone());
        let focused = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| name.read(cx).focus_handle(cx).is_focused(window))
        };
        assert!(focused(cx));
        // `w2`, déjà affiché : `activate_workspace` ne fait que le focus, tout de suite.
        let done = v1::OperationDone {
            op_id: "op".into(),
            outcome: Some(Outcome::Result(v1::OperationResult {
                workspace_id: "w2".into(),
                ..Default::default()
            })),
            ..Default::default()
        };
        cx.update(|window, cx| {
            let handle = window.window_handle();
            let approved = String::new();
            finish(shell.downgrade(), conn, handle, "w2".into(), true, approved)(done, cx)
        });
        wait_for(cx, "instantané relu", |cx| {
            shell.read_with(cx, |s, cx| {
                s.projects.read(cx).snapshot().map(|s| s.revision) == Some(7)
            })
        });
        assert!(focused(cx), "focus pris par le terminal");
    }

    /// Refus `setup_decision_required` alors que l'aperçu ne connaît aucun setup : dit, et le
    /// « Créer » suivant saute le setup.
    #[gpui::test]
    fn refused_setup_is_skipped_next_time(cx: &mut TestAppContext) {
        let cx = window(cx);
        let sent = Rc::new(RefCell::new(Vec::new()));
        let noted = sent.clone();
        let launch: Launch = Rc::new(move |req, _, _, _| {
            noted.borrow_mut().push(req.setup);
            Task::ready(Err(ClientError::Daemon(refusal("setup_decision_required"))))
        });
        let mut p = preview();
        p.setup = None;
        let view = opened_with(cx, p, launch);
        click(cx, "new-workspace-create");
        assert!(cx.debug_bounds("new-workspace-untrusted").is_some());
        click(cx, "new-workspace-create");
        assert_eq!(*sent.borrow(), ["", "skip"]);
        // Un aperçu qui connaît le setup (demandé avant d'être lu : autre projet) rend le choix.
        let mut ask = preview();
        ask.setup.as_mut().unwrap().policy = "ask".into();
        view.update_in(cx, |v, window, cx| v.set_preview(ask, window, cx));
        frame(cx);
        assert!(cx.debug_bounds("new-workspace-setup").is_some());
        assert_eq!(view.read_with(cx, |v, _| v.request().setup), "run");
    }

    /// Issue d'une création, donnée par le test.
    type Outcomes = Rc<RefCell<Option<async_channel::Sender<Result<(), ClientError>>>>>;

    fn pending_launch() -> (Launch, Outcomes) {
        let outcome = Outcomes::default();
        let set = outcome.clone();
        let launch: Launch = Rc::new(move |_, _, _, cx| {
            let (tx, rx) = async_channel::bounded(1);
            *set.borrow_mut() = Some(tx);
            cx.background_spawn(async move { rx.recv().await.unwrap() })
        });
        (launch, outcome)
    }

    /// Échap pendant l'envoi : un refus se dit en toast.
    #[gpui::test]
    fn refusal_after_escape_is_told(cx: &mut TestAppContext) {
        let cx = window(cx);
        for close in ["escape", "annuler"] {
            let (launch, outcome) = pending_launch();
            opened_with(cx, preview(), launch);
            let before = toasts(cx);
            cx.simulate_keystrokes(submit_keys());
            match close {
                "escape" => cx.simulate_keystrokes("escape"),
                _ => click(cx, "new-workspace-cancel"),
            }
            frame(cx);
            assert!(!dialog_open(cx));
            let tx = outcome.borrow_mut().take().expect("envoyée");
            tx.try_send(Err(ClientError::Daemon(refusal("branch_exists"))))
                .unwrap();
            frame(cx);
            assert_eq!(toasts(cx), before + 1, "{close} : le refus");
        }
    }

    /// Échap pendant l'envoi, autre dialogue ouvert depuis : la création acceptée ne le ferme pas.
    #[gpui::test]
    fn success_after_escape_closes_nothing(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (launch, outcome) = pending_launch();
        // Gardée : la vue survit à la fermeture le temps de sa transition.
        let _view = opened_with(cx, preview(), launch);
        cx.simulate_keystrokes(submit_keys());
        cx.simulate_keystrokes("escape");
        frame(cx);
        opened(cx, preview());
        assert!(dialog_open(cx));
        outcome
            .borrow_mut()
            .take()
            .unwrap()
            .try_send(Ok(()))
            .unwrap();
        frame(cx);
        assert!(dialog_open(cx), "autre dialogue fermé");
    }

    /// Autre dialogue posé dessus : ⌘Entrée ne vaut que pour lui, et la création acceptée de celui de
    /// dessous ne ferme que le sien.
    #[gpui::test]
    fn stacked_dialog_keeps_its_keys(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (launch, outcome) = pending_launch();
        let below = opened_with(cx, preview(), launch);
        let (above, sent) = opened(cx, preview());
        create_more(cx, &above);
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 1);
        assert!(outcome.borrow().is_none(), "envoyée par celui de dessous");
        below.update_in(cx, |v, window, cx| v.submit(window, cx));
        outcome
            .borrow_mut()
            .take()
            .unwrap()
            .try_send(Ok(()))
            .unwrap();
        frame(cx);
        cx.simulate_keystrokes(submit_keys());
        frame(cx);
        assert_eq!(sent.borrow().len(), 2, "celui de dessus est resté");
    }

    /// Aperçu refusé à l'ouverture : le dialogue s'ouvre quand même, l'erreur dite ; un autre projet
    /// se choisit, avec la politique de setup de son premier aperçu.
    #[gpui::test]
    fn failed_first_preview_still_opens(cx: &mut TestAppContext) {
        let (conn, _dir, _) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreatePreview(p) if p.project_id == "p-orca" => {
                Some(Reply::Error(refusal("git_missing")))
            }
            Method::WorkspaceCreatePreview(_) => {
                let mut p = preview();
                p.setup.as_mut().unwrap().policy = "skip-by-default".into();
                Some(Reply::CreatePreview(p))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn, "w2");
        let view = open_by_keys(cx);
        assert!(cx.debug_bounds("new-workspace-error").is_some());
        assert_eq!(toasts(cx), 0);
        view.update_in(cx, |v, window, cx| {
            v.choose_project("p-api".into(), window, cx)
        });
        wait_for(cx, "aperçu de l'autre projet", |cx| {
            view.read_with(cx, |v, _| v.preview.name == "crabe")
        });
        assert!(cx.debug_bounds("new-workspace-error").is_none());
        assert_eq!(view.read_with(cx, |v, _| v.request().setup), "skip");
    }

    /// Le nom proposé est le nom créé : gardé tant que « Nom » est vide, renvoyé au démon à chaque
    /// aperçu ; un autre projet, ou « Créer d'autres », en demande un neuf.
    #[gpui::test]
    fn shown_name_is_the_created_one(cx: &mut TestAppContext) {
        let drawn = std::sync::atomic::AtomicUsize::new(0);
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(p) => {
                let name = match p.name.as_str() {
                    "" => {
                        let n = drawn.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        format!("crabe-{n}")
                    }
                    name => name.to_owned(),
                };
                Some(Reply::CreatePreview(v1::CreatePreview {
                    name,
                    ..preview()
                }))
            }
            Method::WorkspaceCreate(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op-new".into(),
            })),
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        // Nom envoyé, et nom montré en indice.
        let names = |cx: &mut VisualTestContext| {
            view.read_with(cx, |v, cx| {
                (
                    v.request().name,
                    v.name.read(cx).presentation().placeholder().to_string(),
                )
            })
        };
        let both = |n: &str| (n.to_owned(), n.to_owned());
        assert_eq!(names(cx), both("crabe-0"));
        let base = view.read_with(cx, |v, _| v.base.clone());
        type_in(cx, &base, "m");
        debounce(cx);
        wait_for(cx, "aperçu relu", |_| previews(&asked).len() == 2);
        assert_eq!(previews(&asked)[1].name, "crabe-0");
        round_trip(cx, &conn, &asked);
        assert_eq!(names(cx), both("crabe-0"));
        // Un nom tapé puis effacé : le nom proposé revient, pas le nom tapé.
        let name = view.read_with(cx, |v, _| v.name.clone());
        type_in(cx, &name, "a");
        debounce(cx);
        wait_for(cx, "aperçu du nom tapé", |cx| {
            view.read_with(cx, |v, _| v.preview.name == "a")
        });
        assert_eq!(names(cx).0, "a");
        type_in(cx, &name, "backspace");
        assert_eq!(names(cx), both("crabe-0"));
        view.update_in(cx, |v, window, cx| {
            v.choose_project("p-api".into(), window, cx)
        });
        assert_eq!(names(cx), both(""), "pas encore de nom");
        wait_for(cx, "nom neuf", |cx| names(cx) == both("crabe-1"));
        create_more(cx, &view);
        cx.simulate_keystrokes(submit_keys());
        wait_for(cx, "nom suivant", |cx| names(cx) == both("crabe-2"));
        assert_eq!(creations(&asked)[0].name, "crabe-1");
    }

    /// Création par le dialogue, de bout en bout sur le faux démon : réponse, réclamation, fin
    /// (l'espace s'affiche). Une création refusée garde le dialogue et ses champs.
    #[gpui::test]
    fn creation_round_trip_and_refusal(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreate(c) if c.name == "pris" => {
                Some(Reply::Error(refusal("branch_exists")))
            }
            Method::WorkspaceCreate(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op-new".into(),
            })),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        cx.simulate_keystrokes("p r i s");
        cx.simulate_keystrokes(submit_keys());
        wait_for(cx, "refus montré", |cx| {
            cx.debug_bounds("new-workspace-error").is_some()
        });
        assert!(dialog_open(cx));
        assert_eq!(view.read_with(cx, |v, _| v.request().name), "pris");

        cx.simulate_keystrokes("e");
        cx.simulate_keystrokes(submit_keys());
        wait_for(cx, "dialogue fermé", |cx| !dialog_open(cx));
        let sent: Vec<String> = creations(&asked).into_iter().map(|c| c.name).collect();
        assert_eq!(sent, ["pris", "prise"]);
        let current = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.current_space(cx));
        assert_eq!(current(cx), "w2", "pas avant la fin");
        let done = v1::Event {
            kind: Some(v1::event::Kind::OperationDone(v1::OperationDone {
                op_id: "op-new".into(),
                outcome: Some(Outcome::Result(v1::OperationResult {
                    workspace_id: "api".into(),
                    ..Default::default()
                })),
                ..Default::default()
            })),
        };
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.on_event(&done, cx);
        });
        wait_for(cx, "espace créé affiché", |cx| current(cx) == "api");
    }

    /// Deux clics sur « Réessayer » : une seule création ; relance refusée : on peut réessayer.
    #[gpui::test]
    fn retry_twice_creates_once(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreate(c) if c.name == "pris" => {
                Some(Reply::Error(refusal("branch_exists")))
            }
            Method::WorkspaceCreate(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op-new".into(),
            })),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let retry = |cx: &mut VisualTestContext, name: &str, op: &str| {
            let req = v1::WorkspaceCreate {
                name: name.into(),
                ..Default::default()
            };
            let action = pending::PendingAction::Retry(req, op.into());
            shell.update_in(cx, |s, window, cx| pending::run(s, action, window, cx));
        };
        retry(cx, "libre", "op-a");
        retry(cx, "libre", "op-a");
        // L'ancienne est fermée une fois la nouvelle acceptée : un troisième clic, sa ligne encore là.
        wait_for(cx, "ancienne fermée", |_| {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::OperationCancel(c) if c.op_id == "op-a"))
        });
        retry(cx, "libre", "op-a");
        round_trip(cx, &conn, &asked);
        assert_eq!(creations(&asked).len(), 1);
        for n in 1..3 {
            retry(cx, "pris", "op-b");
            // Un toast par refus : la relance suivante est permise.
            wait_for(cx, "refus", |cx| toasts(cx) == n);
            assert_eq!(creations(&asked).len(), 1 + n, "relancée");
        }
    }

    const FORGED: [&str; 4] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_WORKTREE,
        nyris_protocol::CAP_FORGE,
    ];

    fn issue_item() -> v1::WorkItem {
        v1::WorkItem {
            provider: "github".into(),
            kind: "issue".into(),
            number: 5,
            title: "Corrige\u{202e} la page".into(),
            state: "open".into(),
            url: "https://github.com/o/r/issues/5".into(),
            ..Default::default()
        }
    }

    fn item_searches(asked: &Asked) -> Vec<String> {
        let asked = asked.lock().unwrap();
        asked
            .iter()
            .filter_map(|m| match m {
                Method::WorkItemSearch(q) => Some(q.query.clone()),
                _ => None,
            })
            .collect()
    }

    /// Mode « Smart » : `WorkItemSearch` 200 ms après la dernière frappe, une seule fois ; à 150 ms
    /// (délai de l'aperçu), rien n'est parti.
    #[gpui::test]
    fn smart_mode_debounces_200ms(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &FORGED, |m| match m {
            Method::WorkItemSearch(_) => Some(Reply::WorkItems(v1::WorkItems {
                items: vec![issue_item()],
            })),
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_by_keys(cx);
        view.update_in(cx, |v, window, cx| v.set_tab(Tab::Smart, window, cx));
        let input = view.read_with(cx, |v, _| v.item.clone());
        for text in ["#", "4", "1"] {
            type_in(cx, &input, text);
        }
        cx.executor().advance_clock(Duration::from_millis(150));
        round_trip(cx, &conn, &asked);
        assert!(item_searches(&asked).is_empty(), "parti avant 200 ms");
        cx.executor().advance_clock(Duration::from_millis(60));
        round_trip(cx, &conn, &asked);
        assert_eq!(item_searches(&asked), ["#41"]);
        frame(cx);
        assert!(cx.debug_bounds("new-workspace-item-0").is_some());
    }

    /// Ligne de résultat : « Issue #5 · <titre échappé> · ouverte » ; choisie, la requête porte
    /// `from_issue`, et la commande d'issue (aperçu) montrée développée part approuvée si la case
    /// est cochée.
    #[gpui::test]
    fn chosen_issue_sends_from_issue_and_approval(cx: &mut TestAppContext) {
        let line = item_line(&issue_item());
        assert_eq!(line, "Issue #5 · Corrige\\u{202e} la page · ouverte");
        let mr = v1::WorkItem {
            provider: "gitlab".into(),
            kind: "pr".into(),
            number: 45,
            state: "draft".into(),
            fork: true,
            ..issue_item()
        };
        assert!(
            item_line(&mr).starts_with("MR !45 · "),
            "{}",
            item_line(&mr)
        );
        assert!(item_line(&mr).ends_with(" · brouillon · fork"));
        let cx = window(cx);
        let mut p = preview();
        p.issue_command = Some(v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{artifact_url}}".into(),
            hash: "h1".into(),
            ..Default::default()
        });
        let (view, sent) = opened(cx, p);
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        frame(cx);
        let (_, expanded) = view.read_with(cx, |v, _| v.issue_command()).unwrap();
        assert_eq!(
            expanded.as_deref(),
            Some("claude https://github.com/o/r/issues/5")
        );
        assert!(cx.debug_bounds("new-workspace-issue-command").is_some());
        view.update(cx, |v, _| v.approve_issue(Some("h1".into())));
        click(cx, "new-workspace-create");
        let sent = sent.borrow();
        let req = &sent[0].0;
        assert_eq!(
            (
                req.from_issue.as_str(),
                req.from_review.as_str(),
                req.approved_issue_hash.as_str()
            ),
            ("github:5", "", "h1")
        );
    }

    /// L'approbation de la commande d'issue retient son empreinte : une commande changée depuis (aperçu
    /// relu) n'est pas approuvée par la case cochée avant ; un autre projet l'efface.
    #[gpui::test]
    fn issue_approval_bound_to_hash(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.issue_command = Some(v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{artifact_url}}".into(),
            hash: "h1".into(),
            ..Default::default()
        });
        let (view, _) = opened(cx, p);
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        view.update(cx, |v, _| v.approve_issue(Some("h1".into())));
        let sent =
            |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.request().approved_issue_hash);
        assert_eq!(sent(cx), "h1");
        // Une autre issue (même commande, même empreinte) : l'approbation ne la suit pas, ni au retour.
        let other = v1::WorkItem {
            number: 6,
            url: "https://github.com/o/r/issues/6".into(),
            ..issue_item()
        };
        view.update(cx, |v, cx| v.choose_item(other, cx));
        assert_eq!(sent(cx), "", "autre issue : non approuvée");
        view.update(cx, |v, cx| v.choose_item(issue_item(), cx));
        assert_eq!(sent(cx), "", "approbation effacée au changement");
        view.update(cx, |v, _| v.approve_issue(Some("h1".into())));
        assert_eq!(sent(cx), "h1");
        view.update(cx, |v, _| {
            v.preview.issue_command.as_mut().unwrap().hash = "h2".into();
        });
        assert_eq!(sent(cx), "", "commande changée : non approuvée");
    }

    /// Une PR choisie : la commande d'issue part aussi (URL de la PR, son numéro).
    #[gpui::test]
    fn issue_command_for_a_review(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.issue_command = Some(v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{artifact_url}} {{issue}}".into(),
            hash: "h1".into(),
            ..Default::default()
        });
        let (view, _) = opened(cx, p);
        let pr = v1::WorkItem {
            kind: "pr".into(),
            number: 7,
            url: "https://github.com/o/r/pull/7".into(),
            ..issue_item()
        };
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(pr, cx);
        });
        let (_, expanded) = view
            .read_with(cx, |v, _| v.issue_command())
            .expect("commande");
        assert_eq!(
            expanded.as_deref(),
            Some("claude https://github.com/o/r/pull/7 7")
        );
    }

    /// Commande approuvée avant pour ce projet : retenue pour une issue, redemandée pour une PR (elle
    /// tournerait sur le contenu de la PR).
    #[gpui::test]
    fn issue_command_reasked_for_a_review(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        let info = v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{issue}}".into(),
            hash: "h1".into(),
            trusted: true,
            ..Default::default()
        };
        p.issue_command = Some(info.clone());
        let (view, _) = opened(cx, p);
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        assert!(view.read_with(cx, |v, _| v.issue_trusted(&info)));
        let pr = v1::WorkItem {
            kind: "pr".into(),
            number: 7,
            url: "https://github.com/o/r/pull/7".into(),
            ..issue_item()
        };
        view.update(cx, |v, cx| v.choose_item(pr, cx));
        assert!(!view.read_with(cx, |v, _| v.issue_trusted(&info)));
    }

    /// Mode « Smart » sans choix : rien ne part.
    #[gpui::test]
    fn smart_mode_needs_a_choice(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened(cx, preview());
        view.update_in(cx, |v, window, cx| v.set_tab(Tab::Smart, window, cx));
        click(cx, "new-workspace-create");
        assert!(sent.borrow().is_empty());
        assert!(cx.debug_bounds("new-workspace-error").is_some());
    }

    /// `set_ui_zoom(2.0)` : lignes de résultat à l'échelle.
    #[gpui::test]
    fn item_modes_scale_with_zoom(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, _) = opened(cx, preview());
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.items = vec![issue_item(), issue_item()];
        });
        frame(cx);
        let height = |cx: &mut VisualTestContext| {
            let a = cx.debug_bounds("new-workspace-item-0").unwrap();
            a.size.height
        };
        let one = height(cx);
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx);
        let two = height(cx);
        assert!(two > one, "{one:?} → {two:?}");
    }

    /// `opened`, démon avec `agent.v1` : catalogue des tests (Claude par défaut).
    fn opened_agents(
        cx: &mut VisualTestContext,
        preview: v1::CreatePreview,
        catalog: v1::AgentCatalog,
    ) -> (Entity<NewWorkspace>, Sent) {
        let sent: Sent = Rc::default();
        let noted = sent.clone();
        let launch: Launch = Rc::new(move |req, activate, _, _| {
            noted.borrow_mut().push((req, activate));
            Task::ready(Ok(()))
        });
        cx.update(|window, cx| {
            let mut init = Init::new(&plan::fixture(), "p-orca", Ok(preview));
            init.agents = Some(catalog);
            show(init, None, launch, window, cx);
        });
        frame(cx);
        (OPEN.with(|c| c.borrow().clone()).expect("dialogue"), sent)
    }

    /// Frappe `text` dans l'invite de la section « Agent ».
    fn type_prompt(cx: &mut VisualTestContext, view: &Entity<NewWorkspace>, text: &str) {
        let fields = view.read_with(cx, |v, _| v.agent.clone().expect("champs d'agent"));
        let prompt = fields.read_with(cx, |f, _| f.prompt.clone());
        cx.update(|window, cx| prompt.update(cx, |p, cx| p.focus(window, cx)));
        cx.simulate_input(text);
        frame(cx);
    }

    fn prompt_of(cx: &mut VisualTestContext, view: &Entity<NewWorkspace>) -> String {
        let fields = view.read_with(cx, |v, _| v.agent.clone().expect("champs d'agent"));
        fields.read_with(cx, |f, cx| f.prompt_text(cx))
    }

    /// Section « Agent » ouverte, « Lancer un agent » cochée, invite tapée : `WorkspaceCreate.agent`
    /// porte l'agent par défaut et l'invite ; une invite refusée reste dans le dialogue.
    #[gpui::test]
    fn agent_section_sends_launch(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened_agents(cx, preview(), crate::agents::tests::catalog());
        assert!(
            cx.debug_bounds("new-workspace-agent-on").is_none(),
            "fermée"
        );
        click(cx, "new-workspace-agent");
        click(cx, "new-workspace-agent-on");
        assert!(view.read_with(cx, |v, _| v.agent_on));
        assert!(cx.debug_bounds("new-workspace-agent-agent").is_some());
        type_prompt(cx, &view, "a\\b");
        click(cx, "new-workspace-create");
        assert!(sent.borrow().is_empty(), "invite refusée");
        assert!(cx.debug_bounds("new-workspace-error").is_some());
        let fields = view.read_with(cx, |v, _| v.agent.clone().unwrap());
        let prompt = fields.read_with(cx, |f, _| f.prompt.clone());
        cx.update(|window, cx| prompt.update(cx, |p, cx| p.set_value("", window, cx)));
        type_prompt(cx, &view, "Corrige le test");
        let (model, effort) = fields.read_with(cx, |f, _| (f.model.clone(), f.effort.clone()));
        type_in(cx, &model, "o p u s");
        type_in(cx, &effort, "h i g h");
        click(cx, "new-workspace-create");
        let sent = sent.borrow();
        let req = &sent.first().expect("envoyée").0;
        assert_eq!(
            req.agent,
            Some(v1::AgentLaunch {
                agent: "claude".into(),
                prompt: "Corrige le test".into(),
                model: "opus".into(),
                effort: "high".into(),
                ..Default::default()
            })
        );
    }

    /// Section fermée (défaut), ou refermée après la case cochée : aucun agent ; démon sans `agent.v1`
    /// (aucun catalogue) : pas de section.
    #[gpui::test]
    fn agent_section_closed_sends_nothing(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (view, sent) = opened_agents(cx, preview(), crate::agents::tests::catalog());
        create_more(cx, &view);
        click(cx, "new-workspace-create");
        click(cx, "new-workspace-agent");
        click(cx, "new-workspace-agent-on");
        type_prompt(cx, &view, "rien");
        click(cx, "new-workspace-agent");
        click(cx, "new-workspace-create");
        let agents: Vec<_> = sent.borrow().iter().map(|(r, _)| r.agent.clone()).collect();
        assert_eq!(agents, [None, None]);
        cx.update(|window, cx| window.close_dialog(cx));
        frame(cx);
        let (_, sent) = opened(cx, preview());
        assert!(cx.debug_bounds("new-workspace-agent").is_none());
        click(cx, "new-workspace-create");
        assert_eq!(sent.borrow()[0].0.agent, None);
    }

    /// Depuis une issue dont le dépôt a une `issueCommand` : « Lancer un agent » par défaut (Claude,
    /// défaut du catalogue, installé et activé), invite préremplie de l'URL, sans approbation de la
    /// commande ; « Commande du dépôt » : pas d'`agent`, l'approbation de la commande. Agent par
    /// défaut non installé : la commande par défaut.
    #[gpui::test]
    fn issue_mode_agent_choice(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.issue_command = Some(v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{artifact_url}}".into(),
            hash: "h1".into(),
            ..Default::default()
        });
        let (view, sent) = opened_agents(cx, p.clone(), crate::agents::tests::catalog());
        create_more(cx, &view);
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        frame(cx);
        assert!(cx.debug_bounds("new-workspace-issue-choice").is_some());
        assert!(
            cx.debug_bounds("new-workspace-agent").is_none(),
            "pas deux choix"
        );
        assert!(view.read_with(cx, |v, _| v.issue_agent));
        assert_eq!(prompt_of(cx, &view), "https://github.com/o/r/issues/5");
        assert!(cx.debug_bounds("new-workspace-issue-command").is_none());
        click(cx, "new-workspace-create");
        click(cx, "new-workspace-issue-repo");
        assert!(cx.debug_bounds("new-workspace-issue-command").is_some());
        view.update(cx, |v, _| v.approve_issue(Some("h1".into())));
        click(cx, "new-workspace-create");
        {
            let sent = sent.borrow();
            let (agent, command) = (&sent[0].0, &sent[1].0);
            assert_eq!(agent.from_issue, "github:5");
            assert_eq!(agent.approved_issue_hash, "");
            assert_eq!(
                agent.agent,
                Some(v1::AgentLaunch {
                    agent: "claude".into(),
                    prompt: "https://github.com/o/r/issues/5".into(),
                    ..Default::default()
                })
            );
            assert_eq!(command.from_issue, "github:5");
            assert_eq!(command.agent, None);
            assert_eq!(command.approved_issue_hash, "h1");
        }
        // Une autre issue : l'URL encore intacte suit.
        click(cx, "new-workspace-issue-agent");
        let other = v1::WorkItem {
            number: 6,
            url: "https://github.com/o/r/issues/6".into(),
            ..issue_item()
        };
        view.update(cx, |v, cx| v.choose_item(other, cx));
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "https://github.com/o/r/issues/6");
        cx.update(|window, cx| window.close_dialog(cx));
        frame(cx);
        let mut catalog = crate::agents::tests::catalog();
        catalog.default_agent = "gemini".into();
        let (view, _) = opened_agents(cx, p, catalog);
        assert!(!view.read_with(cx, |v, _| v.issue_agent));
    }

    /// L'URL préremplie suit l'élément tant qu'on n'y touche pas : retirée quand l'élément disparaît
    /// (onglet Nom), remise au choix suivant ; un texte tapé n'est jamais écrasé par une autre issue.
    #[gpui::test]
    fn prefilled_url_follows_item(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut p = preview();
        p.issue_command = Some(v1::SetupInfo {
            source: "file".into(),
            file: ".orca/issue-command".into(),
            script: "claude {{artifact_url}}".into(),
            hash: "h1".into(),
            ..Default::default()
        });
        let (view, _) = opened_agents(cx, p, crate::agents::tests::catalog());
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "https://github.com/o/r/issues/5");
        view.update_in(cx, |v, window, cx| v.set_tab(Tab::Name, window, cx));
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "", "élément parti : URL retirée");
        view.update_in(cx, |v, window, cx| {
            v.set_tab(Tab::Smart, window, cx);
            v.choose_item(issue_item(), cx);
        });
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "https://github.com/o/r/issues/5");
        let fields = view.read_with(cx, |v, _| v.agent.clone().unwrap());
        let prompt = fields.read_with(cx, |f, _| f.prompt.clone());
        cx.update(|window, cx| prompt.update(cx, |p, cx| p.set_value("", window, cx)));
        type_prompt(cx, &view, "Mon texte");
        let other = v1::WorkItem {
            number: 6,
            url: "https://github.com/o/r/issues/6".into(),
            ..issue_item()
        };
        view.update(cx, |v, cx| v.choose_item(other, cx));
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "Mon texte");
        view.update_in(cx, |v, window, cx| v.set_tab(Tab::Name, window, cx));
        frame(cx);
        assert_eq!(prompt_of(cx, &view), "Mon texte", "texte tapé gardé");
    }
}
