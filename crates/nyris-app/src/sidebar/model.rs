//! Modèle de la barre de projets : l'instantané du démon (groupes, projets, espaces), relu à chaque
//! `ProjectsChanged` et gardé hors ligne, jamais changé par l'app ; le document `ui.sidebar` ; le
//! nombre de terminaux de « Hors projet ».
//!
//! Le document est celui de l'app : un changement s'applique tout de suite, puis s'écrit au démon,
//! une écriture à la fois, sur la version connue. Refusée (`conflict` : l'import d'Orca, une autre
//! fenêtre), le document est relu et seules les clés que nous avons changées y sont reposées ; le
//! reste, `orca` comprise, vient du démon.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use gpui::{App, Context, Entity, Global, Task, WeakEntity};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, MAIN, SIDEBAR};

use super::state::{SidebarDoc, SidebarState, Status};
use crate::gpui_tokio::Tokio;
use crate::menus::show_toast;

/// Écritures du document refusées de suite (`conflict`) avant d'abandonner.
const WRITE_ATTEMPTS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectsStatus {
    Connecting,
    Offline,
    /// Démon sans `CAP_PROJECT` ou sans `CAP_LAYOUT_WORKSPACE` : `main` seule, comme en J2.
    Unsupported,
    Ready,
}

pub struct ProjectsModel {
    conn: Option<Arc<Connection>>,
    status: ProjectsStatus,
    /// Dernier instantané lu ; gardé hors ligne.
    snapshot: Option<v1::ProjectSnapshot>,
    /// Document `ui.sidebar`, nos changements compris avant même d'être écrits.
    doc: SidebarDoc,
    /// Version du document du démon sur laquelle se fonde la prochaine écriture.
    doc_version: u64,
    /// Nos documents écrits dont l'écho (`LayoutChanged`) n'est pas revenu.
    written: Vec<String>,
    main_terminals: usize,
    orca_profile: Option<bool>,
    active: String,
    /// Clés changées pas encore écrites, puis celles de l'écriture en route : un document relu ou
    /// venu d'ailleurs ne les défait pas.
    dirty: BTreeSet<String>,
    sending: BTreeSet<String>,
    /// Écrivain du document, gardé en vie ; `writing` tant qu'il tourne.
    writer: Task<()>,
    writing: bool,
    /// Relecture de l'instantané en route ; `reload_again` : un `ProjectsChanged` est arrivé pendant.
    reloading: bool,
    reload_again: bool,
    /// Profil d'Orca déjà cherché sur cette connexion, et sa recherche, gardée en vie à part : la
    /// relecture qui l'a lancée (attendue avant l'événement suivant) ne l'attend pas.
    orca_probed: bool,
    orca_probe: Task<()>,
    /// Progression et issues des opérations longues (J3c).
    pub(crate) ops: super::operations::Ops,
    /// Réglages lus, par projet (C23) : celui de l'espace affiché, relu quand il change et à chaque
    /// instantané.
    settings: HashMap<String, v1::ProjectSettings>,
    settings_read: Task<()>,
    /// Relecture demandée par un menu de terminal, à part : elle ne coupe pas celle de l'espace
    /// affiché.
    menu_read: Task<()>,
    /// Statuts de `settings.json` (`statuses::load`) ; `None` : ceux du document.
    statuses: Option<Vec<Status>>,
    /// Derniers avertissements de statuts montrés (C16).
    status_warned: Vec<String>,
}

/// Modèle de la coquille, pour qui n'a pas de chemin vers elle : le menu d'un terminal (commandes
/// rapides du projet).
pub(crate) struct Current(WeakEntity<ProjectsModel>);

impl Global for Current {}

impl Current {
    pub(crate) fn model(&self) -> Option<Entity<ProjectsModel>> {
        self.0.upgrade()
    }
}

/// `model` devient celui que lisent les menus des terminaux.
pub(crate) fn set_current(model: &Entity<ProjectsModel>, cx: &mut App) {
    cx.set_global(Current(model.downgrade()));
}

/// Projet de l'espace `workspace_id` et ses réglages déjà lus (`None` : pas encore) ; ils sont relus
/// pour la fois suivante (C23). Espace inconnu, hors projet ou sans modèle : `None`.
pub(crate) fn project_settings_of(
    workspace_id: &str,
    cx: &mut App,
) -> Option<(String, Option<v1::ProjectSettings>)> {
    if workspace_id.is_empty() {
        return None;
    }
    let model = cx.try_global::<Current>()?.model()?;
    model.update(cx, |m, cx| {
        let snap = m.snapshot.as_ref()?;
        let ws = snap.workspaces.iter().find(|w| w.id == workspace_id)?;
        let id = ws.project_id.clone();
        m.menu_read = m.read_settings(id.clone(), cx);
        Some((id.clone(), m.settings.get(&id).cloned()))
    })
}

/// Terminaux vivants de « Hors projet » : ni d'un espace, ni du flottant (`background`).
fn count_main(list: &[v1::TerminalInfo]) -> usize {
    layout::terminals_for(MAIN, list)
        .filter(|t| !t.exited && !t.background)
        .count()
}

/// Démon sans `CAP_PROJECT` ou sans `CAP_LAYOUT_WORKSPACE` : un seul toast (l'identifiant le
/// remplace), à la connexion comme à une commande « Projets ».
pub(crate) fn unavailable(cx: &mut App) {
    struct ProjectsUnavailable;
    show_toast(
        Notification::warning("Barre de projets indisponible : redémarrez le démon")
            .id::<ProjectsUnavailable>(),
        cx,
    );
}

/// Les deux capacités de la barre de projets.
pub(crate) fn supported(conn: &Connection) -> bool {
    conn.supports(nyris_protocol::CAP_PROJECT)
        && conn.supports(nyris_protocol::CAP_LAYOUT_WORKSPACE)
}

/// Création, suppression et clonage d'espaces (`CAP_WORKTREE`), en plus de la barre.
pub(crate) fn worktree_supported(conn: &Connection) -> bool {
    supported(conn) && conn.supports(nyris_protocol::CAP_WORKTREE)
}

impl ProjectsModel {
    pub fn new() -> Self {
        Self {
            conn: None,
            status: ProjectsStatus::Connecting,
            snapshot: None,
            doc: SidebarDoc::default(),
            doc_version: 0,
            written: Vec::new(),
            main_terminals: 0,
            orca_profile: None,
            active: String::new(),
            dirty: BTreeSet::new(),
            sending: BTreeSet::new(),
            writer: Task::ready(()),
            writing: false,
            reloading: false,
            reload_again: false,
            orca_probed: false,
            orca_probe: Task::ready(()),
            ops: Default::default(),
            settings: HashMap::new(),
            settings_read: Task::ready(()),
            menu_read: Task::ready(()),
            statuses: None,
            status_warned: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> Option<&v1::ProjectSnapshot> {
        self.snapshot.as_ref()
    }

    pub fn status(&self) -> ProjectsStatus {
        self.status
    }

    /// État du document ; les statuts de `settings.json` passent avant les siens.
    pub fn state(&self) -> SidebarState {
        let mut state = self.doc.resolve();
        if let Some(statuses) = &self.statuses {
            state.statuses = statuses.clone();
        }
        state
    }

    /// Statuts de `settings.json` ; `None` : ceux du document (`ui.sidebar`, Orca, défauts).
    pub fn set_statuses(&mut self, statuses: Option<Vec<Status>>, cx: &mut Context<Self>) {
        if self.statuses != statuses {
            self.statuses = statuses;
            cx.notify();
        }
    }

    /// Avertissements de statuts à montrer : seulement s'ils diffèrent des derniers montrés.
    pub(crate) fn status_warnings(&mut self, warnings: Vec<String>) -> Option<Vec<String>> {
        if self.status_warned == warnings {
            return None;
        }
        self.status_warned = warnings.clone();
        (!warnings.is_empty()).then_some(warnings)
    }

    pub fn main_terminals(&self) -> usize {
        self.main_terminals
    }

    /// Un profil d'Orca à importer : cherché une fois par connexion, quand le démon n'a aucun projet ;
    /// `None` tant que ce n'est pas fait.
    pub fn orca_profile(&self) -> Option<bool> {
        self.orca_profile
    }

    #[cfg(test)]
    pub fn active(&self) -> &str {
        &self.active
    }

    /// Espace affiché par la coquille (`""` : hors projet).
    pub fn set_active(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.active != id {
            self.active = id.to_owned();
            self.refresh_settings(cx);
            cx.notify();
        }
    }

    /// Projet de l'espace activé en dernier.
    pub(crate) fn active_project(&self) -> Option<&v1::Project> {
        self.project_of(&self.active)
    }

    /// Projet de l'espace `space`.
    pub(crate) fn project_of(&self, space: &str) -> Option<&v1::Project> {
        let snap = self.snapshot.as_ref()?;
        let ws = snap.workspaces.iter().find(|w| w.id == space)?;
        snap.projects.iter().find(|p| p.id == ws.project_id)
    }

    /// Réglages du projet `id`, s'ils ont été lus sur cette connexion.
    pub(crate) fn settings(&self, id: &str) -> Option<&v1::ProjectSettings> {
        self.settings.get(id)
    }

    /// Réglages posés sans démon (tests de vue).
    #[cfg(test)]
    pub(crate) fn set_settings(
        &mut self,
        id: &str,
        s: v1::ProjectSettings,
        cx: &mut Context<Self>,
    ) {
        self.settings.insert(id.into(), s);
        cx.notify();
    }

    /// Réglages de `id` écrits : ceux gardés ne valent plus, même si la relecture échoue.
    pub(crate) fn settings_written(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.remove(id);
        self.settings_read = Task::ready(());
        self.refresh_settings(cx);
        cx.notify();
    }

    /// Relit les réglages du projet affiché. Un refus se tait : les anciens restent.
    fn refresh_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.active_project().map(|p| p.id.clone()) {
            self.settings_read = self.read_settings(id, cx);
        }
    }

    /// Connexion du modèle (`None` : hors ligne).
    pub(crate) fn conn(&self) -> Option<Arc<Connection>> {
        self.conn.clone()
    }

    /// Relecture des réglages du projet `id`, à garder en vie ; sans démon qui les a : rien.
    fn read_settings(&self, id: String, cx: &mut Context<Self>) -> Task<()> {
        let Some(conn) = self.conn.clone().filter(|c| worktree_supported(c)) else {
            return Task::ready(());
        };
        let read = {
            let (conn, id) = (conn.clone(), id.clone());
            super::call(cx, async move { conn.project_settings_get(&id).await })
        };
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |m, cx| match read {
                Ok(settings) if m.is_conn(&conn) => {
                    m.settings.insert(id, settings);
                    cx.notify();
                }
                Ok(_) => {}
                Err(e) => tracing::debug!("réglages du projet non relus : {e}"),
            })
            .ok();
        })
    }

    fn is_conn(&self, conn: &Arc<Connection>) -> bool {
        self.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn))
    }

    /// Connexion faite : sans les deux capacités, barre indisponible (un toast) ; sinon instantané,
    /// document et terminaux relus. Rend l'espace actif du démon, s'il est dans l'instantané.
    pub fn connected(
        &mut self,
        conn: Arc<Connection>,
        cx: &mut Context<Self>,
    ) -> Task<Option<String>> {
        self.drop_connection();
        if !supported(&conn) {
            self.status = ProjectsStatus::Unsupported;
            cx.notify();
            unavailable(cx);
            return Task::ready(None);
        }
        self.conn = Some(conn);
        self.status = ProjectsStatus::Connecting;
        cx.notify();
        self.load(cx)
    }

    /// Connexion perdue : instantané et document gardés, montrés hors ligne.
    pub fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.drop_connection();
        self.status = ProjectsStatus::Offline;
        cx.notify();
    }

    /// Tâches de la connexion arrêtées ; une écriture en route sera refaite à la suivante.
    fn drop_connection(&mut self) {
        self.conn = None;
        // Un autre démon (`NYRIS_HOME` neuf) peut repartir d'une version plus basse.
        self.doc_version = 0;
        self.written.clear();
        self.dirty.append(&mut self.sending);
        self.writer = Task::ready(());
        self.writing = false;
        self.reloading = false;
        self.reload_again = false;
        self.orca_probed = false;
        self.orca_probe = Task::ready(());
        self.ops.forget_progress();
        // Peut-être un autre démon.
        self.settings.clear();
        self.settings_read = Task::ready(());
    }

    /// Événements perdus : tout est relu ; les échos perdus avec eux ne reviendront pas.
    pub fn resync(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.written.clear();
        self.ops.forget_progress();
        let load = self.load(cx);
        cx.spawn(async move |_, _| {
            load.await;
        })
    }

    /// Un événement du démon ; rend la relecture qu'il lance.
    pub fn on_event(&mut self, event: &v1::Event, cx: &mut Context<Self>) -> Option<Task<()>> {
        match event.kind.as_ref()? {
            Kind::ProjectsChanged(changed) => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.revision >= changed.revision)
                {
                    return None;
                }
                if self.reloading {
                    self.reload_again = true;
                    return None;
                }
                self.reload_snapshot(cx)
            }
            Kind::LayoutChanged(changed) if changed.name == SIDEBAR => {
                if let Some(i) = self.written.iter().position(|w| *w == changed.tree_json) {
                    self.written.remove(i);
                    self.doc_version = self.doc_version.max(changed.version);
                } else if changed.version > self.doc_version {
                    self.adopt_doc(&changed.tree_json, changed.version);
                    cx.notify();
                }
                None
            }
            Kind::LayoutChanged(changed) if changed.name.is_empty() || changed.name == MAIN => {
                self.recount(cx)
            }
            Kind::TerminalExited(_) => self.recount(cx),
            Kind::OperationProgress(_) | Kind::OperationDone(_) => {
                super::operations::on_event(&mut self.ops, self.snapshot.as_mut(), event, cx)
            }
            _ => None,
        }
    }

    /// Change le document : appliqué tout de suite, puis écrit au démon (hors ligne : à la
    /// reconnexion).
    pub fn update_doc(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut SidebarDoc)) {
        let before = self.doc.clone();
        f(&mut self.doc);
        let changed = before.changed_keys(&self.doc);
        if changed.is_empty() {
            return;
        }
        self.dirty.extend(changed);
        cx.notify();
        self.start_writer(cx);
    }

    /// Instantané que l'app vient de lire (ajout, création) : pris s'il n'est pas plus ancien que
    /// le nôtre, pour afficher aussitôt l'espace créé sans attendre `ProjectsChanged`.
    pub fn take_snapshot(&mut self, snapshot: v1::ProjectSnapshot, cx: &mut Context<Self>) {
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.revision > snapshot.revision)
        {
            return;
        }
        self.adopt_snapshot(snapshot, cx);
    }

    /// Document tel que l'app le voit, nos changements compris.
    pub(crate) fn doc(&self) -> &SidebarDoc {
        &self.doc
    }

    /// Profil d'Orca posé sans démon (tests de vue).
    #[cfg(test)]
    pub(crate) fn set_orca_profile(&mut self, found: Option<bool>, cx: &mut Context<Self>) {
        self.orca_profile = found;
        cx.notify();
    }

    /// Instantané posé sans démon (tests de vue).
    #[cfg(test)]
    pub(crate) fn set_snapshot(&mut self, snapshot: v1::ProjectSnapshot, cx: &mut Context<Self>) {
        self.snapshot = Some(snapshot);
        self.status = ProjectsStatus::Ready;
        cx.notify();
    }

    /// Terminaux de « Hors projet » posés sans démon (tests de vue).
    #[cfg(test)]
    pub(crate) fn set_main_terminals(&mut self, n: usize, cx: &mut Context<Self>) {
        self.main_terminals = n;
        cx.notify();
    }

    /// État posé sans démon (tests de vue).
    #[cfg(test)]
    pub(crate) fn set_status(&mut self, status: ProjectsStatus, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    /// Document du démon (version `version`), nos clés en attente gardées.
    fn adopt_doc(&mut self, json: &str, version: u64) {
        let pending: BTreeSet<String> = self.dirty.union(&self.sending).cloned().collect();
        self.doc = self.doc.merge_into(&SidebarDoc::parse(json), &pending);
        self.doc_version = version;
    }

    /// Nouvel instantané ; sans projet, le profil d'Orca est cherché.
    fn adopt_snapshot(&mut self, mut snapshot: v1::ProjectSnapshot, cx: &mut Context<Self>) {
        self.ops.overlay(&mut snapshot);
        self.ops.reread(cx.background_executor().now());
        self.snapshot = Some(snapshot);
        cx.notify();
        self.refresh_settings(cx);
        self.probe_orca(cx);
    }

    /// Instantané, document et terminaux relus ; rend l'espace actif du démon s'il existe.
    fn load(&mut self, cx: &mut Context<Self>) -> Task<Option<String>> {
        let Some(conn) = self.conn.clone() else {
            return Task::ready(None);
        };
        let fetch = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move {
                Ok::<_, ClientError>((
                    conn.project_list().await?,
                    conn.layout_get_in(SIDEBAR).await?,
                    conn.terminal_list().await?,
                ))
            })
        };
        cx.spawn(async move |this, cx| {
            let fetched = match fetch.await {
                Ok(Ok(loaded)) => Ok(loaded),
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let (snapshot, doc, list) = match fetched {
                Ok(loaded) => loaded,
                Err(e) => {
                    // Montrée hors ligne (instantané gardé, aucune écriture) jusqu'à la prochaine
                    // relecture : resynchronisation ou reconnexion.
                    tracing::warn!("projets non relus : {e}");
                    this.update(cx, |m, cx| {
                        if m.is_conn(&conn) {
                            m.status = ProjectsStatus::Offline;
                            cx.notify();
                        }
                    })
                    .ok();
                    return None;
                }
            };
            this.update(cx, |m, cx| {
                if !m.is_conn(&conn) {
                    return None;
                }
                let active = &snapshot.active_workspace_id;
                let offered = (!active.is_empty()
                    && snapshot.workspaces.iter().any(|w| &w.id == active))
                .then(|| active.clone());
                // Plus ancien qu'une de nos écritures faite entre-temps (resynchronisation) : gardé.
                if doc.version >= m.doc_version {
                    m.adopt_doc(&doc.tree_json, doc.version);
                }
                m.main_terminals = count_main(&list);
                m.status = ProjectsStatus::Ready;
                // Changements faits hors ligne : écrits maintenant.
                m.start_writer(cx);
                m.adopt_snapshot(snapshot, cx);
                offered
            })
            .ok()
            .flatten()
        })
    }

    /// Relit l'instantané ; un `ProjectsChanged` arrivé pendant en fait relire un de plus.
    fn reload_snapshot(&mut self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let conn = self.conn.clone()?;
        self.reloading = true;
        Some(cx.spawn(async move |this, cx| {
            loop {
                let list = {
                    let conn = conn.clone();
                    Tokio::spawn(cx, async move { conn.project_list().await })
                };
                let list = list.await;
                let again = this.update(cx, |m, cx| {
                    if !m.is_conn(&conn) {
                        return false;
                    }
                    match list {
                        // Plus ancien qu'un instantané pris entre-temps (`take_snapshot`) : ignoré.
                        Ok(Ok(snapshot)) => m.take_snapshot(snapshot, cx),
                        Ok(Err(e)) => tracing::warn!("projets non relus : {e}"),
                        Err(e) => tracing::warn!("projets non relus : {e}"),
                    }
                    let again = std::mem::take(&mut m.reload_again);
                    m.reloading = again;
                    again
                });
                if !again.unwrap_or(false) {
                    return;
                }
            }
        }))
    }

    /// Terminaux recomptés.
    fn recount(&mut self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let conn = self.conn.clone()?;
        let list = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move { conn.terminal_list().await })
        };
        Some(cx.spawn(async move |this, cx| match list.await {
            Ok(Ok(list)) => {
                this.update(cx, |m, cx| {
                    if m.is_conn(&conn) {
                        m.main_terminals = count_main(&list);
                        cx.notify();
                    }
                })
                .ok();
            }
            Ok(Err(e)) => tracing::warn!("terminaux non relus : {e}"),
            Err(e) => tracing::warn!("terminaux non relus : {e}"),
        }))
    }

    /// Démon sans projet : un import d'Orca à blanc, une fois par connexion, dit s'il y a un profil
    /// (introuvable ou toute autre erreur : non).
    fn probe_orca(&mut self, cx: &mut Context<Self>) {
        let empty = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.projects.is_empty());
        let Some(conn) = self.conn.clone().filter(|_| empty && !self.orca_probed) else {
            return;
        };
        self.orca_probed = true;
        let dry_run = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move {
                conn.import_orca(v1::ImportOrca {
                    dry_run: true,
                    ..Default::default()
                })
                .await
            })
        };
        self.orca_probe = cx.spawn(async move |this, cx| {
            let found = match dry_run.await {
                Ok(Ok(_)) => true,
                Ok(Err(e)) => {
                    tracing::debug!("profil d'Orca : {e}");
                    false
                }
                Err(e) => {
                    tracing::warn!("profil d'Orca : {e}");
                    false
                }
            };
            this.update(cx, |m, cx| {
                if m.is_conn(&conn) {
                    m.orca_profile = Some(found);
                    cx.notify();
                }
            })
            .ok();
        });
    }

    fn forget_written(&mut self, json: &str) {
        if let Some(i) = self.written.iter().position(|w| w == json) {
            self.written.remove(i);
        }
    }

    /// Lance l'écrivain s'il y a à écrire, que le document est relu (`Ready` : une écriture pendant
    /// la relecture serait défaite par elle) et qu'il ne tourne pas déjà.
    fn start_writer(&mut self, cx: &mut Context<Self>) {
        if self.writing
            || self.dirty.is_empty()
            || self.conn.is_none()
            || self.status != ProjectsStatus::Ready
        {
            return;
        }
        self.writing = true;
        self.writer = cx.spawn(async move |this, cx| {
            let mut refused = 0;
            loop {
                // Tout le document part, nos changements en attente compris.
                let Ok(Some((conn, json, expected))) = this.update(cx, |m, _| {
                    let conn = m.conn.clone().filter(|_| !m.dirty.is_empty());
                    let Some(conn) = conn else {
                        m.writing = false;
                        return None;
                    };
                    m.sending = std::mem::take(&mut m.dirty);
                    let json = m.doc.to_json();
                    m.written.push(json.clone());
                    Some((conn, json, m.doc_version))
                }) else {
                    return;
                };
                let set = {
                    let (conn, json) = (conn.clone(), json.clone());
                    Tokio::spawn(cx, async move {
                        conn.layout_set_in(SIDEBAR, &json, Some(expected)).await
                    })
                };
                let error = match set.await {
                    Ok(Ok(version)) => {
                        refused = 0;
                        let done = this.update(cx, |m, _| {
                            m.doc_version = m.doc_version.max(version);
                            m.sending.clear();
                        });
                        if done.is_err() {
                            return;
                        }
                        continue;
                    }
                    Ok(Err(e)) => e,
                    Err(e) => ClientError::Io(std::io::Error::other(e)),
                };
                let lost = matches!(error, ClientError::Io(_));
                if lost {
                    // Connexion perdue : écrite à la prochaine connexion, après sa relecture.
                    tracing::warn!("{SIDEBAR} non enregistrée : {error}");
                    this.update(cx, |m, _| {
                        m.forget_written(&json);
                        m.dirty.append(&mut m.sending);
                        m.writing = false;
                    })
                    .ok();
                    return;
                }
                // Refusée (`conflict` : écrite ailleurs entre-temps ; ou autre refus) : relue, nos
                // clés reposées dessus, puis réécrite ; au troisième refus de suite, abandonnée.
                refused += 1;
                let given_up = refused >= WRITE_ATTEMPTS;
                if given_up {
                    tracing::warn!("{SIDEBAR} non enregistrée après {refused} refus : {error}");
                    refused = 0;
                } else {
                    tracing::debug!("{SIDEBAR} refusée : {error}");
                }
                let forgot = this.update(cx, |m, _| {
                    m.forget_written(&json);
                    if given_up {
                        m.sending.clear();
                    } else {
                        m.dirty.append(&mut m.sending);
                    }
                });
                if forgot.is_err() {
                    return;
                }
                let theirs = {
                    let conn = conn.clone();
                    Tokio::spawn(cx, async move { conn.layout_get_in(SIDEBAR).await })
                };
                match theirs.await {
                    Ok(Ok(theirs)) => {
                        this.update(cx, |m, cx| {
                            m.adopt_doc(&theirs.tree_json, theirs.version);
                            cx.notify();
                        })
                        .ok();
                    }
                    Ok(Err(e)) => tracing::warn!("{SIDEBAR} non relue : {e}"),
                    Err(e) => tracing::warn!("{SIDEBAR} non relue : {e}"),
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    /// Connexion perdue ou événements perdus : la progression d'avant ne recouvre pas l'instantané
    /// relu ensuite.
    #[gpui::test]
    fn lost_connection_forgets_progress(cx: &mut TestAppContext) {
        let snapshot = |phase: &str| v1::ProjectSnapshot {
            operations: vec![v1::Operation {
                op_id: "a".into(),
                phase: phase.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let progress = v1::Event {
            kind: Some(Kind::OperationProgress(v1::OperationProgress {
                op_id: "a".into(),
                phase: "Création".into(),
                percent: Some(40),
                ..Default::default()
            })),
        };
        let model = cx.new(|_| ProjectsModel::new());
        for resync in [false, true] {
            model.update(cx, |m, cx| {
                let phase = |m: &ProjectsModel| m.snapshot().unwrap().operations[0].phase.clone();
                m.take_snapshot(snapshot("Préparation"), cx);
                m.on_event(&progress, cx);
                assert_eq!(phase(m), "Création");
                if resync {
                    m.resync(cx).detach();
                } else {
                    m.disconnected(cx);
                }
                m.take_snapshot(snapshot("Setup"), cx);
                assert_eq!(phase(m), "Setup", "resync : {resync}");
            });
        }
    }

    /// Sans démon : instantané posé, document changé tout de suite.
    #[gpui::test]
    fn offline_doc_update_applies_at_once(cx: &mut TestAppContext) {
        let model = cx.new(|_| ProjectsModel::new());
        model.update(cx, |m, cx| {
            assert_eq!(m.status(), ProjectsStatus::Connecting);
            let snapshot = v1::ProjectSnapshot {
                revision: 3,
                ..Default::default()
            };
            m.set_snapshot(snapshot, cx);
            m.update_doc(cx, |d| d.set("width", Some(300.)));
        });
        model.read_with(cx, |m, _| {
            assert_eq!(m.status(), ProjectsStatus::Ready);
            assert_eq!(m.snapshot().map(|s| s.revision), Some(3));
            assert_eq!(m.state().width, 300.);
            assert_eq!(
                (m.main_terminals(), m.orca_profile(), m.active()),
                (0, None, "")
            );
        });
    }

    /// `settings.json` d'abord, puis `statuses` du document, puis ceux d'Orca ; réglage retiré :
    /// le document.
    #[gpui::test]
    fn settings_statuses_win_over_ui_sidebar_and_orca(cx: &mut TestAppContext) {
        let status = |id: &str, label: &str| Status {
            id: id.into(),
            label: label.into(),
            color: "#112233".into(),
        };
        let model = cx.new(|_| ProjectsModel::new());
        let labels = |cx: &mut TestAppContext| -> Vec<String> {
            model.read_with(cx, |m, _| {
                m.state().statuses.into_iter().map(|s| s.label).collect()
            })
        };
        model.update(cx, |m, cx| {
            m.update_doc(cx, |d| {
                d.set("statuses", Some(vec![status("doc", "Document")]));
                d.set(
                    "orca",
                    Some(serde_json::json!({"workspaceStatuses": [
                        {"id": "o", "label": "Orca", "color": "#445566"}
                    ]})),
                );
            });
        });
        assert_eq!(labels(cx), ["Document"]);
        model.update(cx, |m, cx| {
            m.set_statuses(Some(vec![status("s", "Réglage")]), cx)
        });
        assert_eq!(labels(cx), ["Réglage"]);
        model.update(cx, |m, cx| m.set_statuses(None, cx));
        assert_eq!(labels(cx), ["Document"]);
    }

    #[test]
    fn main_count_skips_workspace_floating_and_exited() {
        let t = |id: &str, ws: &str, background: bool, exited: bool| v1::TerminalInfo {
            terminal_id: id.into(),
            workspace_id: ws.into(),
            background,
            exited,
            ..Default::default()
        };
        let list = [
            t("a", "", false, false),
            t("b", "w1", true, false),
            t("f", "", true, false),
            t("x", "", false, true),
        ];
        assert_eq!(count_main(&list), 1);
    }
}

#[cfg(all(test, unix))]
mod daemon_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::{AppContext as _, Entity, TestAppContext};
    use nyris_protocol::v1::{request::Method, response};
    use nyris_runtime::Paths;
    use serde_json::Value;

    use super::*;
    use crate::sidebar::state::{DEFAULT_WIDTH, SortBy};
    use crate::test_support::{Daemon, block, git_repo, init, open_shell, until, wait};
    use crate::test_support::{fake_daemon_answering, fake_daemon_with};

    const CAPS: [&str; 2] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
    ];

    /// Faux démon des projets : aucun projet ni terminal, `ui.sidebar` = `{"version":1}` en version
    /// 1 ; chaque écriture reçoit `set` (comptées dans `sets`). Rend aussi le modèle relié, prêt.
    fn fake(
        cx: &mut TestAppContext,
        set: response::Result,
    ) -> (Entity<ProjectsModel>, Arc<AtomicUsize>, tempfile::TempDir) {
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let sets = Arc::new(AtomicUsize::new(0));
        let counted = sets.clone();
        let answer = move |method: Option<&Method>| match method {
            Some(Method::ProjectList(_)) => response::Result::ProjectSnapshot(Default::default()),
            Some(Method::LayoutGet(_)) => response::Result::Layout(v1::Layout {
                tree_json: r#"{"version":1}"#.into(),
                version: 1,
                name: SIDEBAR.into(),
            }),
            Some(Method::TerminalList(_)) => response::Result::Terminals(Default::default()),
            Some(Method::LayoutSet(_)) => {
                counted.fetch_add(1, Ordering::SeqCst);
                set.clone()
            }
            _ => response::Result::Error(v1::Error {
                code: "orca_not_found".into(),
                message: String::new(),
            }),
        };
        let conn = Arc::new(block(cx, fake_daemon_answering(paths, &CAPS, answer)));
        let model = cx.new(|_| ProjectsModel::new());
        model.update(cx, |m, cx| m.connected(conn, cx)).detach();
        until(cx, "barre prête", |cx| {
            model.read_with(cx, |m, _| m.status() == ProjectsStatus::Ready)
        });
        (model, sets, dir)
    }

    /// Un modèle seul, sur sa propre connexion : aucun événement ne lui est relayé.
    fn connect(cx: &mut TestAppContext, daemon: &Daemon) -> Entity<ProjectsModel> {
        let conn = block(cx, daemon.connect());
        let model = cx.new(|_| ProjectsModel::new());
        model.update(cx, |m, cx| m.connected(conn, cx)).detach();
        until(cx, "barre prête", |cx| {
            model.read_with(cx, |m, _| m.status() == ProjectsStatus::Ready)
        });
        model
    }

    fn stored(cx: &TestAppContext, conn: &Arc<Connection>) -> Value {
        let conn = conn.clone();
        let json = block(cx, async move {
            conn.layout_get_in(SIDEBAR).await.unwrap().tree_json
        });
        serde_json::from_str(&json).unwrap_or(Value::Null)
    }

    /// Coquille ouverte ; une autre connexion ajoute un dépôt : la barre le relit.
    #[gpui::test]
    fn snapshot_reloads_on_projects_changed(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let projects = shell.read_with(h.cx, |s, _| s.projects.clone());
        wait(&mut h, "barre prête", |h| {
            projects.read_with(h.cx, |m, _| m.status() == ProjectsStatus::Ready)
        });
        assert_eq!(
            projects.read_with(h.cx, |m, _| m.snapshot().map(|s| s.projects.len())),
            Some(0)
        );
        let conn = h.conn.clone();
        h.block(async move {
            conn.project_add(repo.to_str().unwrap(), false)
                .await
                .unwrap()
        });
        wait(&mut h, "projet relu", |h| {
            projects.read_with(h.cx, |m, _| {
                m.snapshot()
                    .is_some_and(|s| s.projects.iter().map(|p| &p.name).eq(["repo"]))
            })
        });
    }

    /// Document changé ailleurs (clé `orca` de l'import, tri d'un autre client) sans que le modèle
    /// l'apprenne : sa largeur est refusée, puis reposée sur le document relu ; rien d'autre n'est
    /// défait.
    #[gpui::test]
    fn doc_conflict_keeps_orca_and_own_keys(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let model = connect(cx, &daemon);
        model.update(cx, |m, cx| {
            m.update_doc(cx, |d| d.set("sortBy", Some(SortBy::Recent)))
        });
        until(cx, "tri écrit", |cx| {
            stored(cx, &conn)["sortBy"] == "recent"
        });
        let other = conn.clone();
        block(cx, async move {
            let doc = r#"{"version":1,"sortBy":"name","orca":{"sortBy":"recent"}}"#;
            other.layout_set_in(SIDEBAR, doc, None).await.unwrap()
        });
        model.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(300.))));
        assert_eq!(
            model.read_with(cx, |m, _| m.state().width),
            300.,
            "appliqué tout de suite"
        );
        until(cx, "largeur écrite", |cx| {
            stored(cx, &conn)["width"] == 300.
        });
        let doc = stored(cx, &conn);
        assert_eq!(doc["orca"]["sortBy"], "recent", "{doc}");
        assert_eq!(doc["sortBy"], "name", "tri d'ailleurs gardé : {doc}");
        let state = model.read_with(cx, |m, _| m.state());
        assert_eq!((state.sort_by, state.width), (SortBy::Name, 300.));
    }

    /// Un terminal dans `main`, un dans l'espace d'un projet, un flottant : « Hors projet » en compte
    /// un.
    #[gpui::test]
    fn main_terminals_counts_main_only(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        block(cx, async move {
            let project = conn
                .project_add(repo.to_str().unwrap(), false)
                .await
                .unwrap()
                .id;
            let snapshot = conn.project_list().await.unwrap();
            let ws = snapshot
                .workspaces
                .iter()
                .find(|w| w.project_id == project)
                .unwrap()
                .id
                .clone();
            for create in [
                v1::TerminalCreate::default(),
                v1::TerminalCreate {
                    workspace_id: ws,
                    ..Default::default()
                },
                v1::TerminalCreate {
                    background: true,
                    ..Default::default()
                },
            ] {
                conn.terminal_create(create).await.unwrap();
            }
        });
        let model = connect(cx, &daemon);
        assert_eq!(model.read_with(cx, |m, _| m.main_terminals()), 1);
    }

    /// Largeur posée pendant que le démon est arrêté : l'écriture échoue, puis part à la connexion
    /// suivante, sur le document relu.
    #[gpui::test]
    fn doc_change_survives_daemon_restart(cx: &mut TestAppContext) {
        let Some((mut daemon, _conn)) = init(cx) else {
            return;
        };
        let model = connect(cx, &daemon);
        daemon.stop_daemon();
        model.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(300.))));
        until(cx, "écriture abandonnée", |cx| {
            model.read_with(cx, |m, _| !m.writing)
        });
        block(cx, daemon.start_daemon());
        let conn = block(cx, daemon.connect());
        model
            .update(cx, |m, cx| m.connected(conn.clone(), cx))
            .detach();
        until(cx, "largeur écrite", |cx| {
            stored(cx, &conn)["width"] == 300.
        });
    }

    /// Changement fait pendant la relecture de la connexion : pas écrit avant qu'elle finisse (elle
    /// le déferait), puis écrit sur le document relu.
    #[gpui::test]
    fn writer_waits_for_load(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let own = block(cx, daemon.connect());
        let model = cx.new(|_| ProjectsModel::new());
        model.update(cx, |m, cx| {
            m.connected(own, cx).detach();
            m.update_doc(cx, |d| d.set("width", Some(300.)));
            assert!(!m.writing, "aucune écriture avant la relecture");
        });
        until(cx, "largeur écrite", |cx| {
            stored(cx, &conn)["width"] == 300.
        });
        assert_eq!(model.read_with(cx, |m, _| m.state().width), 300.);
    }

    /// Resynchronisation qui relit un document plus ancien que notre écriture : la nôtre reste.
    #[gpui::test]
    fn resync_keeps_newer_write(cx: &mut TestAppContext) {
        let written = response::Result::Layout(v1::Layout {
            version: 5,
            ..Default::default()
        });
        let (model, sets, _dir) = fake(cx, written);
        model.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(300.))));
        until(cx, "largeur écrite", |cx| {
            model.read_with(cx, |m, _| !m.writing)
        });
        assert_eq!(sets.load(Ordering::SeqCst), 1);
        let resync = model.update(cx, |m, cx| m.resync(cx));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        cx.foreground_executor()
            .spawn(async move {
                resync.await;
                flag.store(true, Ordering::SeqCst);
            })
            .detach();
        until(cx, "relu", |_| done.load(Ordering::SeqCst));
        model.read_with(cx, |m, _| {
            assert_eq!(m.state().width, 300.);
            assert_eq!(m.doc_version, 5);
        });
    }

    /// Relecture refusée par un démon qui répond mal : hors ligne, pas « connexion » sans fin.
    #[gpui::test]
    fn failed_load_goes_offline(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn = Arc::new(block(
            cx,
            fake_daemon_with(paths, Default::default(), &CAPS),
        ));
        let model = cx.new(|_| ProjectsModel::new());
        model.update(cx, |m, cx| m.connected(conn, cx)).detach();
        until(cx, "hors ligne", |cx| {
            model.read_with(cx, |m, _| m.status() == ProjectsStatus::Offline)
        });
    }

    /// Écriture refusée (`db`) sur une connexion vivante : trois essais, puis abandonnée et le
    /// document relu ; la clé ne masque pas celle du démon.
    #[gpui::test]
    fn refused_write_given_up_and_reread(cx: &mut TestAppContext) {
        let refused = response::Result::Error(v1::Error {
            code: "db".into(),
            message: "database closing".into(),
        });
        let (model, sets, _dir) = fake(cx, refused);
        model.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(300.))));
        until(cx, "écriture abandonnée", |cx| {
            model.read_with(cx, |m, _| !m.writing)
        });
        assert_eq!(sets.load(Ordering::SeqCst), WRITE_ATTEMPTS as usize);
        model.read_with(cx, |m, _| {
            assert_eq!(m.state().width, DEFAULT_WIDTH, "document relu");
            assert!(m.dirty.is_empty() && m.sending.is_empty());
        });
    }

    /// `NYRIS_HOME` (et `HOME`) neuf : aucun profil d'Orca.
    #[gpui::test]
    fn orca_profile_absent_on_fresh_home(cx: &mut TestAppContext) {
        let Some((daemon, _conn)) = init(cx) else {
            return;
        };
        let model = connect(cx, &daemon);
        until(cx, "profil cherché", |cx| {
            model.read_with(cx, |m, _| m.orca_profile().is_some())
        });
        assert_eq!(model.read_with(cx, |m, _| m.orca_profile()), Some(false));
    }
}
