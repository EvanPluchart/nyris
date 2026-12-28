//! Fenêtres de l'app (spec J4 §5.8) : document `ui.windows` lu au lancement, tenu par `Link` (un
//! écrivain) et écrit 500 ms après le dernier changement ; placement des fenêtres restaurées.
//!
//! D'après Orca (MIT, commit `aa011193`), valeurs et règles seulement : écriture 500 ms après le
//! dernier changement, bornes non agrandies gardées en plein écran
//! (`window/presentation/remembered-window-bounds.ts`) ; ordre de reprise, la principale d'abord,
//! puis les complètes avant les fenêtres d'onglets (`window/window-list/window-list-restore-plan.ts`) ;
//! décalage de 28 px d'une fenêtre ouverte depuis une autre
//! (`window/ownership/secondary-window-initial-bounds.ts`).

pub(crate) mod doc;
pub(crate) mod place;
pub(crate) mod title;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Context, DisplayId, Entity,
    FutureExt as _, SharedString, Subscription, Task, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowId, WindowOptions,
};
use gpui_kit::component::TitleBar;
use gpui_kit::component::notification::Notification;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, LayoutError};

use crate::daemon_link::{Link, old_daemon_toast};
use crate::gpui_tokio::Tokio;
use crate::menus::show_toast;
use crate::parking::{self, TabKey};
use crate::shell::{Shell, StartSpace, WindowInit};
use crate::source_control::model::ScModel;
use crate::space_doc::ReadOnly;
use doc::{
    WinKind, WinRecord, WinState, WindowsDoc, new_window_id, parse_windows, to_json_windows,
};
use place::{
    DEFAULT_SIZE, MIN_FULL, MIN_TABS, TAB_WINDOW_SIZE, TearTarget, WinGeom, displays, place,
    positions_supported, tab_window_at, tear_target, window_bounds,
};

/// Écriture d'`ui.windows` après le dernier déplacement ou changement.
pub(crate) const WINDOWS_SAVE_DELAY: Duration = Duration::from_millis(500);
/// Attente du document au lancement avant d'ouvrir une fenêtre par défaut.
pub(crate) const LAUNCH_WAIT: Duration = Duration::from_millis(300);
/// Essais d'une écriture refusée (`conflict`), comme `LAYOUT_TRIES` de la CLI.
const WINDOWS_TRIES: usize = 3;

/// Fenêtre ouverte et suivie.
struct Open {
    handle: AnyWindowHandle,
    /// Déplacée, redimensionnée ou passée en plein écran depuis son ouverture.
    moved: bool,
    shell: WeakEntity<Shell>,
    _observe: [Subscription; 2],
}

/// État des fenêtres de l'app, dans `Link`.
pub(crate) struct WindowSet {
    /// En mémoire : écrit tel quel (l'app possède ce document).
    doc: WindowsDoc,
    open: HashMap<String, Open>,
    version: Option<u64>,
    read_only: Option<ReadOnly>,
    /// Lu (ou illisible, donc à remplacer) : les écritures sont permises.
    loaded: bool,
    /// Écriture différée ; la remplacer relance le délai.
    save: Task<()>,
    /// Sortie de l'app : plus d'écriture différée, plus de retrait d'enregistrement.
    quitting: bool,
    /// `load_windows` demandé avant que la liaison soit prête.
    waiting: Option<tokio::sync::oneshot::Sender<Option<WindowsDoc>>>,
    load: Task<()>,
    /// Toast à montrer une fois une fenêtre ouverte.
    notice: Option<&'static str>,
}

impl Default for WindowSet {
    fn default() -> Self {
        WindowSet {
            doc: WindowsDoc::default(),
            open: HashMap::new(),
            version: None,
            read_only: None,
            loaded: false,
            save: Task::ready(()),
            quitting: false,
            waiting: None,
            load: Task::ready(()),
            notice: None,
        }
    }
}

const TOO_NEW: &str = "Fenêtres enregistrées par une version plus récente de Nyris : leur place n'est pas enregistrée";
const UNREADABLE: &str = "Place des fenêtres illisible : fenêtres ouvertes à leur place par défaut";

/// Code de l'erreur de `set_windows` quand le document relu vient d'une version plus récente.
const NEWER: &str = "ui.windows:newer";

/// `ui.windows` écrit ; `conflict` (un autre écrivain entre-temps) : version relue, même contenu
/// réécrit, `WINDOWS_TRIES` fois en tout. Document relu d'une version plus récente : rien
/// d'écrit, erreur `NEWER`.
async fn set_windows(
    conn: Arc<Connection>,
    json: String,
    mut expected: Option<u64>,
) -> Result<u64, ClientError> {
    let mut tries = 1;
    loop {
        match conn.layout_set_in(layout::WINDOWS, &json, expected).await {
            Err(ClientError::Daemon(e)) if e.code == "conflict" && tries < WINDOWS_TRIES => {
                tries += 1;
                let seen = conn.layout_get_in(layout::WINDOWS).await?;
                if layout::doc_version(&seen.tree_json) > 1 {
                    return Err(ClientError::Daemon(nyris_protocol::v1::Error {
                        code: NEWER.into(),
                        message: "ui.windows écrit par une version plus récente".into(),
                    }));
                }
                expected = Some(seen.version);
            }
            other => return other,
        }
    }
}

/// État, bornes (fenêtre non agrandie seulement : Orca garde les bornes normales) et écran de
/// `window`.
fn record_bounds(window: &Window, cx: &App, rec: &mut WinRecord) {
    rec.state = if window.is_fullscreen() {
        WinState::Fullscreen
    } else if window.is_maximized() {
        WinState::Maximized
    } else {
        WinState::Windowed
    };
    if rec.state == WinState::Windowed {
        rec.bounds = window.bounds();
    }
    rec.display = display_of(window, cx);
}

/// UUID de l'écran de `window`.
fn display_of(window: &Window, cx: &App) -> Option<String> {
    window
        .display(cx)
        .and_then(|d| d.uuid().ok())
        .map(|u| u.to_string())
}

/// Ce que la fermeture d'une fenêtre demande (`Link::window_closed`).
pub(crate) enum Closed {
    /// Hors du registre (Réglages).
    Untracked,
    /// Retirée ; d'autres fenêtres complètes restent.
    Other,
    /// La dernière fenêtre complète : son enregistrement est gardé, l'app quitte.
    LastFull,
}

impl Link {
    /// `ui.windows`, lu une fois la liaison prête (projets relus). `None` : rien à restaurer (absent,
    /// vide, démon sans `layout.tabs.v1`, version plus récente, illisible, erreur).
    pub(crate) fn load_windows(&mut self, cx: &mut Context<Self>) -> Task<Option<WindowsDoc>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if self.ready() {
            self.read_windows(tx, true, cx);
        } else {
            self.windows.waiting = Some(tx);
        }
        cx.background_spawn(async move { rx.await.ok().flatten() })
    }

    /// La liaison vient d'être prête : la lecture demandée part.
    /// Pas encore lu (lecture en échec, démon trop ancien redémarré) : relu à chaque connexion, sans
    /// rien ouvrir (le lancement est fini). Une version plus récente reste en lecture seule
    /// (décision 6).
    pub(crate) fn windows_ready(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.windows.waiting.take() {
            self.read_windows(tx, true, cx);
        } else if !self.windows.loaded && self.windows.read_only != Some(ReadOnly::TooNew) {
            self.windows.read_only = None;
            self.read_windows(tokio::sync::oneshot::channel().0, false, cx);
        }
    }

    /// `launch` : la lecture du lancement, qui ouvre ensuite les fenêtres du document.
    fn read_windows(
        &mut self,
        tx: tokio::sync::oneshot::Sender<Option<WindowsDoc>>,
        launch: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.connection() else {
            let _ = tx.send(None);
            return;
        };
        // Sans `layout.tabs.v1`, le client refuse sans rien envoyer (`unknown_method`).
        let read = Tokio::spawn(cx, async move { conn.layout_get_in(layout::WINDOWS).await });
        self.windows.load = cx.spawn(async move |this, cx| {
            let read = read.await;
            let doc = this
                .update(cx, |link, cx| link.windows_read(read, launch, cx))
                .ok()
                .flatten();
            let _ = tx.send(doc);
        });
    }

    fn windows_read(
        &mut self,
        read: Result<Result<nyris_protocol::v1::Layout, ClientError>, tokio::task::JoinError>,
        launch: bool,
        cx: &mut Context<Self>,
    ) -> Option<WindowsDoc> {
        let ws = &mut self.windows;
        let layout = match read {
            Ok(Ok(layout)) => layout,
            Ok(Err(ClientError::Daemon(e))) if e.code == "unknown_method" => {
                // Le toast « Démon trop ancien » est déjà posé par `Link::connected`.
                ws.read_only = Some(ReadOnly::OldDaemon);
                return None;
            }
            Ok(Err(e)) => {
                tracing::warn!("ui.windows non lu : {e}");
                return None;
            }
            Err(e) => {
                tracing::warn!("ui.windows non lu : {e}");
                return None;
            }
        };
        let parsed = match parse_windows(&layout.tree_json) {
            Ok(doc) => Some(doc),
            Err(LayoutError::TooNew(v)) => {
                tracing::warn!("ui.windows en version {v} : lu seulement");
                ws.read_only = Some(ReadOnly::TooNew);
                ws.notice = Some(TOO_NEW);
                self.notice_if_open(cx);
                return None;
            }
            // Pas une disposition (ni terminal ni contenu) : remplacé à la première écriture.
            Err(LayoutError::Unreadable(e)) => {
                tracing::warn!("ui.windows illisible, remplacé : {e}");
                ws.notice = Some(UNREADABLE);
                None
            }
        };
        ws.version = Some(layout.version);
        ws.loaded = true;
        let mut doc = parsed.clone().unwrap_or_default();
        // Fenêtres d'onglets enregistrées : vivantes pour leur document dès maintenant, avant
        // l'ouverture de toute fenêtre complète (leurs onglets n'y sont jamais montrés). Relu à une
        // reconnexion : rien ne les ouvrirait, leurs onglets restent à la complète.
        let tabs = doc
            .windows
            .iter()
            .filter(|r| launch && r.kind == WinKind::Tabs);
        for rec in tabs {
            let Some(space) = &rec.space else {
                continue;
            };
            let dir = self
                .projects
                .read(cx)
                .snapshot()
                .and_then(|s| s.workspaces.iter().find(|w| w.id == *space))
                .map(|w| w.path.clone())
                .unwrap_or_default();
            let entry = self.doc_entry(&Shell::layout_of(space), &dir, false, cx);
            let (id, tab) = (rec.id.clone(), rec.active_tab.clone());
            entry.update(cx, |d, cx| d.attach_window(id, tab, cx));
        }
        let ws = &mut self.windows;
        // Fenêtres déjà ouvertes (document arrivé après l'échéance, ou relu à une reconnexion) :
        // gardées en tête, une écriture suit.
        let mut open = std::mem::take(&mut ws.doc.windows);
        open.retain(|rec| !doc.windows.iter().any(|r| r.id == rec.id));
        doc.windows.splice(0..0, open);
        doc.focused = ws.doc.focused.take().or(doc.focused);
        ws.doc = doc;
        if !ws.open.is_empty() {
            self.schedule_save(cx);
        }
        self.notice_if_open(cx);
        parsed
    }

    /// Relu alors qu'une fenêtre est ouverte (reconnexion, document arrivé tard) : son toast tout de
    /// suite ; au lancement, `launch` le montre après la première ouverture.
    fn notice_if_open(&mut self, cx: &mut App) {
        if !self.windows.open.is_empty() {
            self.windows_notice(cx);
        }
    }

    /// Document arrivé après l'échéance : la fenêtre par défaut `id` prend l'identifiant du premier
    /// enregistrement complet pas encore ouvert, et son espace, mais garde ses bornes. Rend le nouvel
    /// identifiant et l'espace à monter.
    pub(crate) fn adopt(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Option<(String, Option<String>)> {
        let ws = &mut self.windows;
        let mine = ws.doc.windows.iter().position(|r| r.id == id)?;
        // La fenêtre par défaut est suivie : seul un enregistrement pas encore ouvert convient.
        let first = ws
            .doc
            .windows
            .iter()
            .position(|r| r.kind == WinKind::Full && !ws.open.contains_key(&r.id))?;
        let first = first - usize::from(mine < first);
        let mine = ws.doc.windows.remove(mine);
        let first = &mut ws.doc.windows[first];
        // Fenêtre jamais touchée : la place enregistrée reste (gpui ne déplace pas une fenêtre).
        if ws.open.get(id).is_some_and(|open| open.moved) {
            first.bounds = mine.bounds;
            first.state = mine.state;
            first.display = mine.display;
        }
        let adopted = (first.id.clone(), first.space.clone());
        if ws.doc.focused.as_deref() == Some(id) {
            ws.doc.focused = Some(adopted.0.clone());
        }
        if let Some(open) = ws.open.remove(id) {
            ws.open.insert(adopted.0.clone(), open);
        }
        if let Some(hidden) = self.hidden.remove(id) {
            self.hidden.insert(adopted.0.clone(), hidden);
        }
        if self.floating_in.as_deref() == Some(id) {
            self.floating_in = Some(adopted.0.clone());
        }
        self.schedule_save(cx);
        // L'entrée de la fenêtre nomme son nouvel identifiant.
        crate::menus::set_menus(cx);
        Some(adopted)
    }

    /// Toast du document (version plus récente, illisible), une fois.
    fn windows_notice(&mut self, cx: &mut App) {
        if let Some(text) = self.windows.notice.take() {
            show_toast(Notification::warning(text), cx);
        }
    }

    /// Suit la fenêtre `rec` : ses déplacements, redimensionnements et son activation sont écrits.
    pub(crate) fn track(
        &mut self,
        rec: WinRecord,
        handle: AnyWindowHandle,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moved = cx.observe_window_bounds(window, |link, window, cx| {
            if let Some(id) = link.window_of(window) {
                let ws = &mut link.windows;
                if let Some(rec) = ws.doc.windows.iter_mut().find(|r| r.id == id) {
                    let before = rec.clone();
                    record_bounds(window, cx, rec);
                    if *rec != before {
                        if let Some(open) = ws.open.get_mut(&id) {
                            open.moved = true;
                        }
                        link.schedule_save(cx);
                    }
                }
            }
        });
        let activated = cx.observe_window_activation(window, |link, window, cx| {
            if !window.is_window_active() {
                return;
            }
            // La coche de la liste des fenêtres suit l'active.
            crate::menus::set_menus(cx);
            let id = link.window_of(window);
            if id.is_some() && link.windows.doc.focused != id {
                link.windows.doc.focused = id;
                link.schedule_save(cx);
                // `GitWatch.selected` suit la fenêtre focalisée (J5d).
                link.sync_git_watch(cx);
            }
        });
        let mut rec = rec;
        // Écran noté dès l'ouverture : le premier rappel des bornes ne le prend pas pour un
        // déplacement (R1).
        if rec.display.is_none() {
            rec.display = display_of(window, cx);
        }
        let id = rec.id.clone();
        let docs = &mut self.windows.doc.windows;
        match docs.iter_mut().find(|r| r.id == id) {
            Some(known) if *known == rec => {}
            Some(known) => {
                *known = rec;
                self.schedule_save(cx);
            }
            None => {
                docs.push(rec);
                self.schedule_save(cx);
            }
        }
        self.windows.open.insert(
            id,
            Open {
                handle,
                moved: false,
                shell,
                _observe: [moved, activated],
            },
        );
        crate::menus::set_menus(cx);
        self.sync_git_watch(cx);
    }

    /// Identifiant de la fenêtre suivie `window`.
    fn window_of(&self, window: &Window) -> Option<String> {
        let handle = window.window_handle();
        self.windows
            .open
            .iter()
            .find(|(_, open)| open.handle == handle)
            .map(|(id, _)| id.clone())
    }

    /// Enregistrement `id`, tel qu'en mémoire.
    pub(crate) fn record(&self, id: &str) -> Option<&WinRecord> {
        self.windows.doc.windows.iter().find(|r| r.id == id)
    }

    /// Enregistrement `id` changé en mémoire tout de suite ; écrit `WINDOWS_SAVE_DELAY` après le
    /// dernier changement.
    pub(crate) fn update_record(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut WinRecord),
    ) {
        let Some(rec) = self.windows.doc.windows.iter_mut().find(|r| r.id == id) else {
            return;
        };
        let before = rec.clone();
        f(rec);
        if *rec != before {
            self.schedule_save(cx);
            // Les autres fenêtres repeignent « Dans une autre fenêtre ».
            cx.notify();
            // Barre de droite ou espace montré changés : la veille git suit.
            self.sync_git_watch(cx);
        }
    }

    /// Écriture dans `WINDOWS_SAVE_DELAY`, minuterie relancée ; jamais avant la lecture, en lecture
    /// seule ni pendant la sortie.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        let ws = &self.windows;
        if !ws.loaded || ws.read_only.is_some() || ws.quitting {
            return;
        }
        self.windows.save = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WINDOWS_SAVE_DELAY).await;
            let Ok(Some((conn, json, expected))) =
                this.update(cx, |link, _| link.windows_payload())
            else {
                return;
            };
            let set = Tokio::spawn(cx, set_windows(conn, json, expected));
            let version = match set.await {
                Ok(Ok(version)) => version,
                Ok(Err(ClientError::Daemon(e))) if e.code == NEWER => {
                    tracing::warn!("ui.windows d'une version plus récente : plus écrit");
                    this.update(cx, |link, cx| {
                        link.windows.read_only = Some(ReadOnly::TooNew);
                        show_toast(Notification::warning(TOO_NEW), cx);
                    })
                    .ok();
                    return;
                }
                Ok(Err(e)) => return tracing::warn!("ui.windows non enregistré : {e}"),
                Err(e) => return tracing::warn!("ui.windows non enregistré : {e}"),
            };
            this.update(cx, |link, _| link.windows.version = Some(version))
                .ok();
        });
    }

    /// Ce qu'une écriture enverrait ; `None` si elle n'est pas permise (pas lu, lecture seule, hors
    /// ligne).
    fn windows_payload(&self) -> Option<(Arc<Connection>, String, Option<u64>)> {
        let ws = &self.windows;
        if !ws.loaded || ws.read_only.is_some() {
            return None;
        }
        Some((self.connection()?, to_json_windows(&ws.doc), ws.version))
    }

    /// Sortie de l'app, avant `cx.quit()` : plus d'écriture différée ni de retrait d'enregistrement
    /// (une fenêtre fermée pendant l'arrêt reste pour la prochaine ouverture).
    pub(crate) fn begin_quit(&mut self) {
        self.windows.quitting = true;
        self.windows.save = Task::ready(());
    }

    /// L'état en mémoire envoyé une fois les écritures `after` finies (les `SpaceDoc` d'abord : le
    /// dernier changement d'onglet part avant) ; seule écriture permise malgré la sortie. Tâche Tokio
    /// détachée : elle aboutit tant que le processus vit.
    pub(crate) fn flush_windows(
        &mut self,
        after: Vec<tokio::task::JoinHandle<()>>,
        cx: &mut Context<Self>,
    ) -> impl Future<Output = ()> + use<> {
        self.windows.save = Task::ready(());
        let payload = self.windows_payload();
        let write = Tokio::handle(cx).spawn(async move {
            for flush in after {
                flush.await.ok();
            }
            if let Some((conn, json, expected)) = payload
                && let Err(e) = set_windows(conn, json, expected).await
            {
                tracing::warn!("ui.windows non enregistré à la sortie : {e}");
            }
        });
        async move {
            write.await.ok();
        }
    }
}

impl Link {
    /// Fenêtres complètes ouvertes et leur espace, dans l'ordre du document.
    fn full_open(&self) -> impl Iterator<Item = (&WinRecord, &Open)> {
        let ws = &self.windows;
        ws.doc
            .windows
            .iter()
            .filter(|r| r.kind == WinKind::Full)
            .filter_map(|r| Some((r, ws.open.get(&r.id)?)))
    }

    /// La fenêtre complète qui montre `space` (`""` : « Hors projet »), et son handle.
    pub(crate) fn window_showing(&self, space: &str) -> Option<(String, AnyWindowHandle)> {
        self.full_open()
            .find(|(r, _)| r.space.as_deref() == Some(space))
            .map(|(r, open)| (r.id.clone(), open.handle))
    }

    /// Espaces montrés par les fenêtres complètes autres que `window`.
    pub(crate) fn spaces_elsewhere(&self, window: &str) -> HashSet<String> {
        self.full_open()
            .filter(|(r, _)| r.id != window)
            .filter_map(|(r, _)| r.space.clone())
            .collect()
    }

    /// La première fenêtre complète ouverte, dans l'ordre du document.
    pub(crate) fn first_full(&self) -> Option<AnyWindowHandle> {
        self.full_open().next().map(|(_, open)| open.handle)
    }

    /// La dernière fenêtre complète active, sinon la première.
    pub(crate) fn last_full(&self) -> Option<AnyWindowHandle> {
        let focused = self.windows.doc.focused.as_deref();
        self.full_open()
            .find(|(r, _)| Some(r.id.as_str()) == focused)
            .map(|(_, open)| open.handle)
            .or_else(|| self.first_full())
    }

    /// Fenêtres complètes ouvertes (Réglages n'en est pas).
    pub(crate) fn full_windows(&self) -> usize {
        self.full_open().count()
    }

    /// Espaces montrés par une fenêtre ouverte, complète ou d'onglets (veille, C2).
    pub(crate) fn shown_spaces(&self) -> HashSet<String> {
        let ws = &self.windows;
        ws.doc
            .windows
            .iter()
            .filter(|r| ws.open.contains_key(&r.id))
            .filter_map(|r| r.space.clone())
            .collect()
    }

    /// Espaces suivis par la veille git (`GitWatch`) : ceux des fenêtres complètes ouvertes dont la
    /// barre de droite est ouverte sur « Modifications », et ceux montrés par une fenêtre ouverte (de
    /// toute sorte) dont le document porte une feuille d'une sorte de `WATCHED_VIEWS` (onglet caché
    /// compris) ; triés ; jamais « Hors projet ».
    pub(crate) fn git_watch_union(&self, cx: &App) -> Vec<String> {
        let ws = &self.windows;
        let mut spaces: Vec<String> = ws
            .doc
            .windows
            .iter()
            .filter(|r| r.kind == WinKind::Full && ws.open.contains_key(&r.id))
            .filter(|r| {
                r.right
                    .as_ref()
                    .is_some_and(|right| right.open && right.panel == "changes")
            })
            .filter_map(|r| r.space.clone().filter(|s| !s.is_empty()))
            .collect();
        // Lu dans les documents, jamais dans les coquilles ni les zones : l'appel peut venir de l'une
        // d'elles, en pleine mise à jour.
        for space in self.shown_spaces() {
            let name = layout::workspace_layout(&space);
            let watched = self
                .docs()
                .find(|(n, _)| n.as_ref() == name)
                .and_then(|(_, d)| d.read(cx).doc.as_ref())
                .is_some_and(|d| {
                    d.tabs.iter().any(|t| {
                        t.tree.leaf_ids().iter().any(|l| {
                            t.tree
                                .view_kind(l)
                                .is_some_and(|k| crate::daemon_link::WATCHED_VIEWS.contains(&k))
                        })
                    })
                });
            if watched && !space.is_empty() {
                spaces.push(space);
            }
        }
        spaces.sort();
        spaces.dedup();
        spaces
    }

    /// `GitWatch.selected` : espace de la fenêtre focalisée (à défaut, de la première fenêtre complète
    /// ouverte) ; vide : aucun, ou « Hors projet ».
    fn selected_space(&self) -> String {
        let ws = &self.windows;
        let open = |r: &&WinRecord| ws.open.contains_key(&r.id);
        let focused = ws.doc.focused.as_ref();
        let rec = ws
            .doc
            .windows
            .iter()
            .filter(open)
            .find(|r| Some(&r.id) == focused);
        let rec = rec.or_else(|| {
            ws.doc
                .windows
                .iter()
                .filter(open)
                .find(|r| r.kind == WinKind::Full)
        });
        rec.and_then(|r| r.space.clone()).unwrap_or_default()
    }

    /// `GitWatch.visible` : espaces montrés par une fenêtre ouverte (`shown_spaces`), triés, sans
    /// « Hors projet ».
    fn visible_spaces(&self) -> Vec<String> {
        let mut spaces: Vec<String> = self
            .shown_spaces()
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        spaces.sort();
        spaces
    }

    /// `GitWatch` envoyé si l'union a changé depuis le dernier envoi (toujours après une connexion,
    /// même vide) ; chaque espace qui y entre a son modèle, relu. Les envois partent dans l'ordre.
    pub(crate) fn sync_git_watch(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self
            .connection()
            .filter(|c| c.supports(nyris_protocol::CAP_GIT))
        else {
            return;
        };
        let union = self.git_watch_union(cx);
        let focus = (self.selected_space(), self.visible_spaces());
        if self.git_watched.as_ref() == Some(&union) && self.watch_focus == focus {
            return;
        }
        self.watch_focus = focus.clone();
        let (selected, visible) = focus;
        let before = self.git_watched.replace(union.clone()).unwrap_or_default();
        for space in union.iter().filter(|s| !before.contains(s)) {
            let model = self
                .scm
                .entry(space.clone())
                .or_insert_with(|| cx.new(|_| ScModel::new(space.clone())))
                .clone();
            model.update(cx, |m, cx| m.refresh(conn.clone(), cx));
        }
        let previous = std::mem::replace(&mut self.git_watch, Task::ready(()));
        self.git_watch = cx.spawn(async move |this, cx| {
            previous.await;
            let sent = Tokio::spawn(
                cx,
                async move { conn.git_watch(union, selected, visible).await },
            );
            match sent.await {
                Ok(Ok(())) => {}
                // Git du démon trop ancien : un toast par connexion (la veille repart à chaque
                // changement de l'union), et l'état des panneaux.
                Ok(Err(e)) if matches!(&e, ClientError::Daemon(d) if d.code == "git_too_old") => {
                    this.update(cx, |l, cx| {
                        if l.git_too_old.is_some() {
                            return;
                        }
                        let text = crate::source_control::error_text(&e);
                        l.git_too_old = Some(text.clone());
                        crate::source_control::toast(
                            gpui_kit::component::notification::Notification::error(text.clone()),
                            &text,
                            cx,
                        );
                        cx.refresh_windows();
                    })
                    .ok();
                }
                Ok(Err(e)) => tracing::warn!("veille git refusée : {e}"),
                Err(e) => tracing::warn!("veille git : {e}"),
            }
        });
    }

    /// Fenêtres ouvertes du registre (Réglages n'y est pas), bornes tenues par `record_bounds`.
    pub(crate) fn geoms(&self) -> Vec<WinGeom> {
        let ws = &self.windows;
        ws.doc
            .windows
            .iter()
            .filter(|r| ws.open.contains_key(&r.id))
            .map(|r| WinGeom {
                id: r.id.clone(),
                display: r.display.clone(),
                bounds: r.bounds,
                kind: r.kind,
                space: r.space.clone(),
            })
            .collect()
    }

    /// Coquilles des fenêtres ouvertes, dans l'ordre du document.
    pub(crate) fn shells(&self) -> Vec<(String, AnyWindowHandle, Entity<Shell>)> {
        let ws = &self.windows;
        ws.doc
            .windows
            .iter()
            .filter_map(|r| {
                let open = ws.open.get(&r.id)?;
                Some((r.id.clone(), open.handle, open.shell.upgrade()?))
            })
            .collect()
    }

    /// Onglets cachés de la fenêtre `window` (coquille `shell`) changés : la minuterie de l'app suit.
    pub(crate) fn hidden_changed(
        &mut self,
        window: &str,
        shell: WeakEntity<Shell>,
        hidden: Vec<(TabKey, Instant)>,
        cx: &mut Context<Self>,
    ) {
        if hidden.is_empty() {
            self.hidden.remove(window);
        } else {
            self.hidden.insert(window.to_owned(), (shell, hidden));
        }
        self.schedule_parking(cx);
    }

    /// Onglets cachés de toutes les fenêtres.
    fn all_hidden(&self) -> Vec<(TabKey, Instant)> {
        self.hidden
            .values()
            .flat_map(|(_, tabs)| tabs)
            .cloned()
            .collect()
    }

    /// Une seule minuterie pour l'app, posée à la prochaine échéance ; aucune s'il n'y a rien à
    /// stationner. À l'échéance, `park_due` (différé : les coquilles sont mises à jour une à une).
    pub(crate) fn schedule_parking(&mut self, cx: &mut Context<Self>) {
        let at = parking::next_deadline(&self.all_hidden(), &self.park_policy);
        if at == self.park_at {
            return;
        }
        self.park_at = at;
        self.park_timer = match at {
            None => Task::ready(()),
            Some(at) => cx.spawn(async move |link, cx| {
                let executor = cx.background_executor().clone();
                executor
                    .timer(at.saturating_duration_since(executor.now()))
                    .await;
                link.update(cx, |link, cx| {
                    link.park_at = None;
                    cx.defer(park_due);
                })
                .ok();
            }),
        };
    }

    /// La fenêtre `closed` s'est fermée : elle quitte le registre ; son enregistrement est retiré,
    /// sauf pendant la sortie ou si c'était la dernière fenêtre complète (l'app quitte alors).
    pub(crate) fn window_closed(&mut self, closed: WindowId, cx: &mut Context<Self>) -> Closed {
        let ws = &mut self.windows;
        let Some(id) = ws
            .open
            .iter()
            .find(|(_, open)| open.handle.window_id() == closed)
            .map(|(id, _)| id.clone())
        else {
            return Closed::Untracked;
        };
        ws.open.remove(&id);
        crate::menus::set_menus(cx);
        let tabs_of = ws
            .doc
            .windows
            .iter()
            .find(|r| r.id == id && r.kind == WinKind::Tabs)
            .and_then(|r| r.space.clone());
        self.hidden.remove(&id);
        self.schedule_parking(cx);
        self.sync_git_watch(cx);
        // Fenêtre d'onglets fermée hors de l'arrêt : ses onglets reviennent dans la complète (leur
        // clé désigne une fenêtre disparue), rien d'écrit dans le document.
        if let Some(space) = tabs_of.filter(|_| !self.windows.quitting) {
            let name = SharedString::from(Shell::layout_of(&space));
            if let Some(doc) = self
                .docs()
                .find(|(n, _)| **n == name)
                .map(|(_, d)| d.clone())
            {
                doc.update(cx, |d, cx| d.detach_window(&id, cx));
            }
        }
        if self.floating_in.as_deref() == Some(&id) {
            self.floating_in = None;
            let floating = self.doc_entry(layout::FLOATING, "", false, cx);
            floating.update(cx, |doc, _| doc.park());
        }
        cx.notify();
        let ws = &mut self.windows;
        if ws.quitting {
            return Closed::Other;
        }
        let full = ws
            .doc
            .windows
            .iter()
            .any(|r| r.id == id && r.kind == WinKind::Full);
        if full && self.full_windows() == 0 {
            return Closed::LastFull;
        }
        let ws = &mut self.windows;
        ws.doc.windows.retain(|r| r.id != id);
        if ws.doc.focused.as_deref() == Some(&id) {
            ws.doc.focused = None;
        }
        self.schedule_save(cx);
        Closed::Other
    }
}

/// Échéance de stationnement : chaque coquille stationne ses onglets dus ; la minuterie suivante
/// suit leurs changements (et se repose ici si rien n'a changé).
pub(crate) fn park_due(cx: &mut App) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let now = cx.background_executor().now();
    let (due, shells) = {
        let l = link.read(cx);
        let due = parking::to_park(&l.all_hidden(), now, &l.park_policy);
        let shells: Vec<_> = l.hidden.values().map(|(shell, _)| shell.clone()).collect();
        (due, shells)
    };
    if !due.is_empty() {
        for shell in shells {
            shell.update(cx, |s, cx| s.park_tabs(&due, cx)).ok();
        }
    }
    link.update(cx, |l, cx| l.schedule_parking(cx));
}

/// Avant que `by` monte `space` : toute autre fenêtre le lâche, affiché ou gardé chaud (vues
/// lâchées ; leurs flux se détachent ensuite, sans ordre avec le rattachement de `by` : le démon
/// tient chaque flux à part). `by` est sautée : c'est elle qu'on met à
/// jour, l'appelant lâche lui-même ses vues.
pub(crate) fn claim_space(space: &str, by: &str, cx: &mut App) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let name = Shell::layout_of(space);
    for (id, handle, shell) in link.read(cx).shells() {
        if id == by {
            continue;
        }
        // Une fenêtre d'onglets garde sa portée : elle ne montre jamais l'espace entier.
        let shell_ref = shell.read(cx);
        if shell_ref.kind == WinKind::Tabs || !shell_ref.areas.contains_key(name.as_str()) {
            continue;
        }
        handle
            .update(cx, |_, window, cx| {
                shell.update(cx, |s, cx| s.release_space(space, window, cx))
            })
            .ok();
    }
}

/// ⌘⌥A dans `by` alors qu'une autre fenêtre montre le flottant : elle le lâche (vues seulement,
/// document laissé montré).
pub(crate) fn claim_floating(by: &str, cx: &mut App) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let Some(owner) = link.read(cx).floating_in.clone().filter(|w| w != by) else {
        return;
    };
    for (id, handle, shell) in link.read(cx).shells() {
        if id == owner {
            handle
                .update(cx, |_, window, cx| {
                    shell.update(cx, |s, cx| s.release_floating(window, cx))
                })
                .ok();
        }
    }
}

#[cfg(test)]
thread_local! {
    /// `activate_window` et `cx.quit()` demandés (la plateforme de test ne fait ni l'un ni l'autre
    /// d'elle-même).
    pub(crate) static ACTIVATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static QUITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Entrée de la liste des fenêtres du menu « Fenêtre » : la fenêtre `id` du registre passe au
/// premier plan. Hors de l'espace `nyris` : `no_json` la laisse au registre de gpui, où
/// `every_command_has_label_and_category` exige que tout `nyris::*` soit une commande ; ni commande
/// ni raccourci.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = windows, no_json)]
pub(crate) struct FocusWindow {
    pub id: String,
}

/// `FocusWindow` : la fenêtre `id` devant ; fermée entre-temps, rien.
pub(crate) fn focus_window(id: &str, cx: &mut App) {
    let handle = Link::global(cx).and_then(|l| l.read(cx).windows.open.get(id).map(|o| o.handle));
    if let Some(handle) = handle {
        activate(handle, cx);
    }
}

/// Ramène la fenêtre `handle` au premier plan.
pub(crate) fn activate(handle: AnyWindowHandle, cx: &mut App) {
    #[cfg(test)]
    ACTIVATED.with(|n| n.set(n.get() + 1));
    handle
        .update(cx, |_, window, _| window.activate_window())
        .ok();
}

/// Sortie de l'app : enregistrements gardés (`begin_quit`), puis `cx.quit()` (`on_app_quit` vide
/// les écritures retenues).
pub(crate) fn quit(cx: &mut App) {
    if let Some(link) = Link::global(cx) {
        link.update(cx, |l, _| l.begin_quit());
    }
    #[cfg(test)]
    QUITS.with(|n| n.set(n.get() + 1));
    cx.quit();
}

/// Fermeture des fenêtres (avant le test « dernière fenêtre » de gpui, que `QuitMode::Explicit`
/// désactive) : Réglages, rien ; une fenêtre complète parmi d'autres, son enregistrement retiré ;
/// la dernière, l'app quitte (fenêtres d'onglets et Réglages fermées par l'arrêt). Plus aucune
/// fenêtre : l'app quitte. Le démon, détaché, continue.
pub(crate) fn install(cx: &mut App) {
    cx.on_window_closed(|cx, closed| {
        let outcome = match Link::global(cx) {
            Some(link) => link.update(cx, |l, cx| l.window_closed(closed, cx)),
            None => Closed::Untracked,
        };
        match outcome {
            Closed::LastFull => quit(cx),
            Closed::Untracked | Closed::Other if cx.windows().is_empty() => quit(cx),
            Closed::Untracked | Closed::Other => {}
        }
    })
    .detach();
}

/// Démon sans `layout.tabs.v1` : une fenêtre de plus est refusée, avec le toast « Démon trop
/// ancien » (spec §5.3). Vrai si refusée.
pub(crate) fn refuse_new_window(cx: &mut App) -> bool {
    let old = Link::global(cx).is_some_and(|link| {
        link.read(cx)
            .connection()
            .is_some_and(|c| !c.supports(nyris_protocol::CAP_LAYOUT_TABS))
    });
    if old {
        old_daemon_toast(ReadOnly::OldDaemon.text(), cx);
    }
    old
}

/// « Nouvelle fenêtre » : une fenêtre complète vide, placée par gpui (cascade). Démon trop ancien :
/// refusée (`refuse_new_window`).
pub(crate) fn new_window(cx: &mut App) {
    if Link::global(cx).is_none() || refuse_new_window(cx) {
        return;
    }
    let rec = WinRecord::new(new_window_id(), WinKind::Full, Bounds::default());
    open_window(rec, cx).detach();
}

/// Décalage d'une fenêtre ouverte depuis une autre (Orca).
const BESIDE: f32 = 28.;

/// Une fenêtre complète sur `space`, sur l'écran de la fenêtre `from`, à ses bornes non agrandies
/// décalées de (+28, +28), même taille ; `from` hors registre : en cascade.
pub(crate) fn open_beside(space: &str, from: &str, cx: &mut App) {
    let origin = Link::global(cx).and_then(|link| {
        let doc = &link.read(cx).windows.doc;
        let r = doc.windows.iter().find(|r| r.id == from)?;
        Some((r.bounds, r.display.clone()))
    });
    let mut rec = WinRecord::new(new_window_id(), WinKind::Full, Bounds::default());
    if let Some((bounds, display)) = origin {
        let shift = gpui::point(gpui::px(BESIDE), gpui::px(BESIDE));
        rec.bounds = Bounds::new(bounds.origin + shift, bounds.size);
        rec.display = display;
    }
    rec.space = Some(space.to_owned());
    open_window(rec, cx).detach();
}

/// Document de l'espace `space` au registre de la liaison, s'il y est.
pub(crate) fn space_doc(space: &str, cx: &App) -> Option<Entity<crate::space_doc::SpaceDoc>> {
    let name = Shell::layout_of(space);
    Link::global(cx)?
        .read(cx)
        .docs()
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, d)| d.clone())
}

/// « Déplacer vers une nouvelle fenêtre » (spec J4 §5.8) : l'onglet `tab` de `space` dans une
/// fenêtre d'onglets neuve, 1120×740. `at` (relâché d'un glisser, position globale) : son coin à
/// (x − 560, y − 18) (Orca), ramené dans la zone visible de `display` ; sans `at`, la fenêtre active
/// décalée de (28, 28). Document en lecture seule, démon trop ancien : rien d'ouvert, le toast.
/// Sinon : enregistrement `Tabs`, fenêtre vivante pour le document, une écriture (la clé), puis
/// l'ouverture. Aucun terminal ne bouge. Rend l'identifiant de la fenêtre.
pub(crate) fn open_tab_window(
    space: &str,
    tab: &str,
    at: Option<gpui::Point<gpui::Pixels>>,
    display: Option<DisplayId>,
    cx: &mut App,
) -> Task<Option<String>> {
    let Some(doc) = space_doc(space, cx) else {
        return Task::ready(None);
    };
    if doc.update(cx, |d, cx| d.refused(cx)) || refuse_new_window(cx) {
        return Task::ready(None);
    }
    let id = new_window_id();
    // Sans fenêtre source ni `at` : 1120×740 quand même, placée par `place`.
    let size = Bounds::new(gpui::Point::default(), TAB_WINDOW_SIZE);
    let mut rec = WinRecord::new(id.clone(), WinKind::Tabs, size);
    rec.space = Some(space.to_owned());
    rec.active_tab = Some(tab.to_owned());
    let screens = displays(cx);
    match at {
        Some(at) => {
            let screen = screens
                .iter()
                .find(|d| Some(d.id) == display)
                .or_else(|| screens.iter().find(|d| d.primary));
            rec.bounds = match screen {
                Some(screen) => tab_window_at(at, screen.visible),
                None => Bounds::new(
                    gpui::point(at.x - gpui::px(560.), at.y - gpui::px(18.)),
                    TAB_WINDOW_SIZE,
                ),
            };
            rec.display = screen.and_then(|d| d.uuid.clone());
        }
        None => {
            let from = Link::global(cx).and_then(|link| {
                let active = cx.active_window()?;
                let l = link.read(cx);
                let (id, _) = l.windows.open.iter().find(|(_, o)| o.handle == active)?;
                let r = l.windows.doc.windows.iter().find(|r| r.id == *id)?;
                Some((r.bounds, r.display.clone()))
            });
            if let Some((bounds, display)) = from {
                let shift = gpui::point(gpui::px(BESIDE), gpui::px(BESIDE));
                rec.bounds = Bounds::new(bounds.origin + shift, TAB_WINDOW_SIZE);
                rec.display = display;
            }
        }
    }
    doc.update(cx, |d, cx| {
        d.attach_window(id.clone(), Some(tab.to_owned()), cx)
    });
    if !doc.update(cx, |d, cx| d.set_window(tab, Some(&id), cx)) {
        doc.update(cx, |d, cx| d.detach_window(&id, cx));
        return Task::ready(None);
    }
    let open = open_window(rec, cx);
    let tab = tab.to_owned();
    cx.spawn(async move |cx| {
        let opened = open.await;
        if opened.is_none() {
            // Ouverture en échec : la clé retirée, l'onglet rendu à la complète.
            cx.update(|cx| {
                doc.update(cx, |d, cx| {
                    d.set_window(&tab, None, cx);
                    d.detach_window(&id, cx);
                })
            });
            return None;
        }
        Some(id)
    })
}

/// Onglet `tab` de `space` lâché hors de sa fenêtre `from` (bornes `bounds`, écran `display`), au
/// point `at` (espace de `Window::bounds()`) : `tear_target` décide. Une fenêtre du même espace :
/// **une** écriture (sa clé, retirée pour la complète), qui l'y montre, puis elle passe devant ; une
/// fenêtre d'onglets neuve, ramenée sur l'écran de la source ; dans la marge ou sur des fenêtres
/// qui se recouvrent, rien. Aucun terminal ne bouge. Lecture seule : le toast, rien d'autre.
pub(crate) fn tear_off(
    space: &str,
    tab: &str,
    from: AnyWindowHandle,
    bounds: Bounds<gpui::Pixels>,
    at: gpui::Point<gpui::Pixels>,
    display: Option<DisplayId>,
    cx: &mut App,
) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let (source, others): (Vec<WinGeom>, Vec<WinGeom>) = {
        let l = link.read(cx);
        let id = l.windows.open.iter().find(|(_, o)| o.handle == from);
        let Some((id, _)) = id else {
            return;
        };
        l.geoms().into_iter().partition(|g| g.id == *id)
    };
    let Some(mut source) = source.into_iter().next() else {
        return;
    };
    // Bornes réelles des autres (une fenêtre agrandie couvre plus que ses bornes normales
    // enregistrées) ; en plein écran, jamais visée (son propre Space sous macOS).
    let handles: Vec<Option<AnyWindowHandle>> = {
        let ws = &link.read(cx).windows;
        others
            .iter()
            .map(|g| {
                let fullscreen = ws
                    .doc
                    .windows
                    .iter()
                    .any(|r| r.id == g.id && r.state == WinState::Fullscreen);
                if fullscreen {
                    return None;
                }
                ws.open.get(&g.id).map(|o| o.handle)
            })
            .collect()
    };
    let others: Vec<WinGeom> = others
        .into_iter()
        .zip(handles)
        .filter_map(|(mut g, handle)| {
            g.bounds = handle?.update(cx, |_, w, _| w.bounds()).ok()?;
            Some(g)
        })
        .collect();
    // Bornes et écran réels : l'enregistrement d'une fenêtre agrandie garde ses bornes normales,
    // celui d'une fenêtre restaurée sur un autre écran, l'ancien.
    source.bounds = bounds;
    if let Some(screen) = displays(cx).into_iter().find(|d| Some(d.id) == display) {
        source.display = screen.uuid;
    }
    match tear_target(at, &source, &others, space, positions_supported(cx)) {
        TearTarget::Window(to) => {
            let Some(doc) = space_doc(space, cx) else {
                return;
            };
            let full = others.iter().any(|g| g.id == to && g.kind == WinKind::Full);
            let key = (!full).then_some(to.as_str());
            // La clé seule le montre là-bas (préférence de la fenêtre d'onglets, ou l'actif de la
            // complète) : pas de `reveal`, dont l'activation retenue ferait une seconde écriture.
            let handle = link.read(cx).windows.open.get(&to).map(|o| o.handle);
            if doc.update(cx, |d, cx| d.set_window(tab, key, cx))
                && let Some(handle) = handle
            {
                activate(handle, cx);
            }
        }
        TearTarget::NewWindow(at) => open_tab_window(space, tab, at, display, cx).detach(),
        TearTarget::Local | TearTarget::Cancel => {}
    }
}

/// Met au premier plan la fenêtre qui montre `tab` (sa fenêtre d'onglets), sinon la fenêtre
/// complète qui montre `space`, et y montre `tab`. Vrai si une fenêtre le montre ; faux sinon
/// (l'appelant garde son chemin : monter l'espace chez lui). Ctrl-Tab, ⌘J, puces.
pub(crate) fn reveal(space: &str, tab: Option<&str>, cx: &mut App) -> bool {
    let Some(link) = Link::global(cx) else {
        return false;
    };
    let scope = tab
        .zip(space_doc(space, cx))
        .map(|(tab, doc)| doc.read(cx).scope_of(tab));
    let l = link.read(cx);
    let target = match scope {
        Some(crate::space_doc::Scope::Window(w)) => l
            .windows
            .open
            .get(&w)
            .and_then(|o| Some((o.handle, o.shell.upgrade()?))),
        _ => l.window_showing(space).and_then(|(id, handle)| {
            let shell = l.windows.open.get(&id)?.shell.upgrade()?;
            Some((handle, shell))
        }),
    };
    let Some((handle, shell)) = target else {
        return false;
    };
    let tab = tab.map(str::to_owned);
    // Différé : l'appelant met peut-être à jour une fenêtre (la sienne, ou celle-ci).
    cx.defer(move |cx| {
        activate(handle, cx);
        let Some(tab) = tab else {
            return;
        };
        handle
            .update(cx, |_, window, cx| {
                let area = shell.read(cx).workspace.clone();
                if let Some(area) = area {
                    area.update(cx, |a, cx| a.activate(tab, window, cx));
                }
            })
            .ok();
    });
    true
}

/// La fenêtre complète qui montre `space`, sinon une neuve ouverte sur lui (C5).
pub(crate) fn full_window_of(space: &str, cx: &mut App) -> Task<Option<AnyWindowHandle>> {
    if let Some((_, handle)) = Link::global(cx).and_then(|l| l.read(cx).window_showing(space)) {
        return Task::ready(Some(handle));
    }
    let mut rec = WinRecord::new(new_window_id(), WinKind::Full, Bounds::default());
    rec.space = Some(space.to_owned());
    open_window(rec, cx)
}

/// La fenêtre `handle` (complète) monte l'espace `space` (⌘J d'une fenêtre d'onglets, C5).
pub(crate) fn show_space(handle: AnyWindowHandle, space: &str, cx: &mut App) {
    let Some(shell) = Link::global(cx).and_then(|l| {
        let l = l.read(cx);
        l.shells()
            .into_iter()
            .find(|(_, h, _)| *h == handle)
            .map(|(.., s)| s)
    }) else {
        return;
    };
    let space = space.to_owned();
    handle
        .update(cx, |_, window, cx| {
            shell.update(cx, |s, cx| s.activate_workspace(&space, true, window, cx));
        })
        .ok();
}

/// Fenêtre à ouvrir au lancement : son départ, son enregistrement (bornes placées), ses bornes et
/// son écran. Sans enregistrement complet : une fenêtre par défaut, sur l'espace que rend le démon.
fn first_window(
    doc: Option<&WindowsDoc>,
    cx: &App,
) -> (
    WindowInit,
    WinRecord,
    Option<WindowBounds>,
    Option<DisplayId>,
) {
    let restored = doc.and_then(|d| d.windows.iter().find(|r| r.kind == WinKind::Full));
    if let Some(rec) = restored {
        return placed(rec.clone(), cx);
    }
    let bounds = Bounds::centered(None, DEFAULT_SIZE, cx);
    let init = WindowInit {
        id: new_window_id(),
        kind: WinKind::Full,
        space: StartSpace::LastActive,
    };
    let rec = WinRecord::new(init.id.clone(), WinKind::Full, bounds);
    (init, rec, Some(WindowBounds::Windowed(bounds)), None)
}

/// `rec` placé (`place`) ; bornes vides (`Bounds::default()`) : `None`, gpui place la fenêtre
/// (cascade). Départ : l'espace de l'enregistrement, ou aucun.
fn placed(
    mut rec: WinRecord,
    cx: &App,
) -> (
    WindowInit,
    WinRecord,
    Option<WindowBounds>,
    Option<DisplayId>,
) {
    let init = WindowInit {
        id: rec.id.clone(),
        kind: rec.kind,
        space: match &rec.space {
            Some(space) => StartSpace::Space(space.clone()),
            None => StartSpace::Empty,
        },
    };
    if rec.bounds.size.width <= gpui::px(0.) {
        return (init, rec, None, None);
    }
    let min = match rec.kind {
        WinKind::Full => MIN_FULL,
        WinKind::Tabs => MIN_TABS,
    };
    let p = place(&rec, &displays(cx), min, positions_supported(cx));
    rec.bounds = p.bounds;
    rec.state = p.state;
    (init, rec, Some(window_bounds(&p)), p.display)
}

/// Ouvre la fenêtre de l'enregistrement `rec` (placé, ou en cascade si ses bornes sont vides), sur
/// son espace ou vide. Le seul chemin d'ouverture d'une fenêtre de l'app avec `launch`.
pub(crate) fn open_window(rec: WinRecord, cx: &mut App) -> Task<Option<AnyWindowHandle>> {
    let (init, rec, bounds, display) = placed(rec, cx);
    let open = open_shell(init, rec, bounds, display, cx);
    cx.spawn(async move |_| match open.await {
        Ok((handle, _)) => Some(handle),
        Err(e) => {
            tracing::error!("ouverture d'une fenêtre : {e:#}");
            None
        }
    })
}

/// Chemin d'ouverture commun : options de la fenêtre, apparence du système, coquille, suivi.
fn open_shell(
    init: WindowInit,
    mut rec: WinRecord,
    bounds: Option<WindowBounds>,
    display: Option<DisplayId>,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<Shell>)>> {
    let cascade = bounds.is_none();
    let options = WindowOptions {
        window_bounds: bounds,
        display_id: display,
        window_min_size: Some(match init.kind {
            WinKind::Full => MIN_FULL,
            WinKind::Tabs => MIN_TABS,
        }),
        titlebar: Some(TitlebarOptions {
            title: Some("Nyris".into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        nyris_ui::follow_system_appearance(window, cx);
        // Placée par gpui : ses bornes réelles enregistrées (le rappel ne vient qu'au changement).
        if cascade {
            record_bounds(window, cx, &mut rec);
        }
        let shell = cx.new(|cx| Shell::build(&init, window, cx));
        // Suivie avant le lancement : le premier branchement note son espace.
        if let Some(link) = Link::global(cx) {
            let handle = window.window_handle();
            link.update(cx, |l, cx| {
                l.track(rec, handle, shell.downgrade(), window, cx)
            });
        }
        shell.update(cx, |s, cx| s.launch(window, cx));
        shell
    })
}

/// Ouvre, dans l'ordre de `doc`, ses fenêtres complètes pas encore ouvertes, puis ses fenêtres
/// d'onglets (déjà vivantes pour leur document, `windows_read`) ; une fenêtre d'onglets qui ne
/// s'ouvre pas rend ses onglets à la complète, toujours montrés quelque part. Un espace déjà montré
/// par une précédente la laisse vide (`Shell::attach`). S'arrête si l'app quitte. Rend les fenêtres
/// ouvertes.
async fn open_pending(
    link: &Entity<Link>,
    doc: &WindowsDoc,
    cx: &mut AsyncApp,
) -> Vec<(String, AnyWindowHandle)> {
    let mut handles = Vec::new();
    let full = doc.windows.iter().filter(|r| r.kind == WinKind::Full);
    let tabs = doc.windows.iter().filter(|r| r.kind == WinKind::Tabs);
    for rec in full.chain(tabs) {
        let (quitting, open) = link.update(cx, |l, _| {
            (l.windows.quitting, l.windows.open.contains_key(&rec.id))
        });
        if quitting {
            break;
        }
        if open {
            continue;
        }
        let (id, kind, space) = (rec.id.clone(), rec.kind, rec.space.clone());
        let rec = rec.clone();
        match cx.update(|cx| open_window(rec, cx)).await {
            Some(handle) => handles.push((id, handle)),
            None if kind == WinKind::Tabs => cx.update(|cx| {
                if let Some(doc) = space.and_then(|s| space_doc(&s, cx)) {
                    doc.update(cx, |d, cx| d.detach_window(&id, cx));
                }
            }),
            None => {}
        }
    }
    handles
}

/// Lancement : connexion au démon (une seule), `ui.windows` attendu `LAUNCH_WAIT` au plus, puis les
/// fenêtres complètes du document, dans son ordre (ou une par défaut), et ses fenêtres d'onglets
/// (`open_pending`) ; deux sur le même espace : la seconde s'ouvre vide. Document arrivé plus tard :
/// la fenêtre par défaut reprend le premier enregistrement complet, les autres s'ouvrent ensuite. La fenêtre au premier plan enregistrée est ramenée devant. `opened` : ce qui
/// suit la première ouverture (toasts du keymap et des réglages). Aucune fenêtre : l'app quitte.
pub(crate) fn launch(cx: &mut App, opened: impl FnOnce(AnyWindowHandle, &mut App) + 'static) {
    let link = Link::global(cx).expect("liaison installée avant la première fenêtre");
    link.update(cx, |l, cx| l.connect(true, cx));
    let mut load = link.update(cx, |l, cx| l.load_windows(cx));
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let early = (&mut load).with_timeout(LAUNCH_WAIT, &executor).await;
        let late = early.is_err();
        let doc = early.ok().flatten();
        let open = cx.update(|cx| {
            let (init, rec, bounds, display) = first_window(doc.as_ref(), cx);
            let id = init.id.clone();
            (id, open_shell(init, rec, bounds, display, cx))
        });
        let (id, open) = open;
        let (handle, shell) = match open.await {
            Ok(opened) => opened,
            Err(e) => {
                tracing::error!("ouverture de la fenêtre : {e:#}");
                cx.update(quit);
                return;
            }
        };
        cx.update(|cx| {
            opened(handle, cx);
            link.update(cx, |l, cx| l.windows_notice(cx));
            cx.activate(true);
        });
        if let Some(doc) = &doc {
            let mut handles = vec![(id.clone(), handle)];
            handles.extend(open_pending(&link, doc, cx).await);
            let focused = doc
                .focused
                .as_ref()
                .and_then(|f| handles.iter().find(|(id, _)| id == f));
            if let Some((_, handle)) = focused {
                cx.update(|cx| activate(*handle, cx));
            }
        }
        let late_doc = if late { load.await } else { None };
        let Some(late_doc) = late_doc else {
            // Arrivé à temps, ou rien de lisible : rien à reprendre.
            link.update(cx, |l, cx| l.windows_notice(cx));
            return;
        };
        // Document arrivé tard : la fenêtre par défaut reprend le premier enregistrement complet, les
        // autres s'ouvrent ensuite.
        let adopted = link.update(cx, |l, cx| l.adopt(&id, cx));
        if let Some((id, space)) = adopted {
            handle
                .update(cx, |_, window, cx| {
                    shell.update(cx, |s, cx| s.adopt(id, space, window, cx));
                })
                .ok();
        }
        open_pending(&link, &late_doc, cx).await;
    })
    .detach();
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::Ordering::SeqCst;

    use gpui::{Pixels, TestAppContext, point, px, size};
    use nyris_protocol::v1;
    use nyris_runtime::Paths;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::daemon_link::tests::{ANSWER, Fake, HOLD, NEVER, barrier, until, wait};
    use crate::menus::AppSettings;
    use crate::settings::Settings;

    /// App prête pour une coquille (thème, réglages, raccourcis, menus), liaison installée sur
    /// `paths`, sans connexion.
    pub(crate) fn app(cx: &mut TestAppContext, paths: Paths) -> Entity<Link> {
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            crate::keymap::install_defaults(cx);
            crate::menus::init(cx);
            Link::install(paths, cx)
        })
    }

    /// `windows::launch` sur `fake`.
    pub(crate) fn launched(cx: &mut TestAppContext, fake: &Fake) -> Entity<Link> {
        let link = app(cx, fake.paths());
        cx.update(|cx| launch(cx, |_, _| {}));
        link
    }

    /// La fenêtre ouverte (et suivie) par `launch`, attendue.
    fn opened(cx: &mut TestAppContext, link: &Entity<Link>) -> (AnyWindowHandle, Entity<Shell>) {
        until(cx, "fenêtre ouverte", |cx| {
            link.read_with(cx, |l, _| !l.windows.open.is_empty())
        });
        link.read_with(cx, |l, _| {
            let open = l.windows.open.values().next().unwrap();
            (open.handle, open.shell.upgrade().unwrap())
        })
    }

    fn bounds_of(cx: &mut TestAppContext, handle: AnyWindowHandle) -> Bounds<Pixels> {
        cx.update(|cx| handle.update(cx, |_, window, _| window.bounds()).unwrap())
    }

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    fn sets(fake: &Fake) -> usize {
        fake.asked("LayoutSet:ui.windows")
    }

    fn stored(fake: &Fake) -> WindowsDoc {
        parse_windows(&fake.docs.lock().unwrap()["ui.windows"].0).unwrap()
    }

    /// Les requêtes de la liaison envoyées jusqu'ici sont toutes arrivées au faux démon.
    fn settled(cx: &mut TestAppContext, link: &Entity<Link>) {
        let conn = link.read_with(cx, |l, _| l.connection()).unwrap();
        barrier(cx, &conn);
    }

    fn space(cx: &mut TestAppContext, shell: &Entity<Shell>) -> String {
        shell.read_with(cx, |s, cx| s.current_space(cx))
    }

    /// Fenêtre par défaut ouverte, ses premières écritures (enregistrement, espace) faites.
    fn default_written(cx: &mut TestAppContext, fake: &Fake) -> (Entity<Link>, AnyWindowHandle) {
        let link = launched(cx, fake);
        let (handle, _) = opened(cx, &link);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "première écriture", |_| sets(fake) == 1);
        settled(cx, &link);
        (link, handle)
    }

    const ONE: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"lab",
        "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"}]}"#;

    /// Deux déplacements à 100 ms d'écart : rien à 499 ms du second, une écriture à 500 ms, avec
    /// les secondes bornes.
    #[gpui::test]
    fn windows_write_debounced_500ms(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.simulate_window_resize(handle, size(px(1000.), px(650.)));
        cx.executor().advance_clock(Duration::from_millis(499));
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), 1, "rien à 499 ms");
        cx.executor().advance_clock(Duration::from_millis(1));
        until(cx, "écrit à 500 ms", |_| sets(&fake) == 2);
        settled(cx, &link);
        assert_eq!(sets(&fake), 2, "une seule écriture");
        assert_eq!(
            stored(&fake).windows[0].bounds.size,
            size(px(1000.), px(650.))
        );
    }

    /// Plein écran : l'état écrit, avec les bornes de la fenêtre d'avant.
    #[gpui::test]
    fn fullscreen_keeps_windowed_bounds(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.update(|cx| handle.update(cx, |_, window, _| window.toggle_fullscreen()))
            .unwrap();
        cx.run_until_parked();
        cx.simulate_window_resize(handle, size(px(1920.), px(1080.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) == 2);
        settled(cx, &link);
        let rec = &stored(&fake).windows[0];
        assert_eq!(rec.state, WinState::Fullscreen);
        assert_eq!(rec.bounds.size, size(px(900.), px(600.)));
        let json = &fake.docs.lock().unwrap()["ui.windows"].0;
        assert!(json.contains(r#""state":"fullscreen""#), "{json}");
    }

    /// Un enregistrement complet : la fenêtre ouverte à ses bornes, sur son espace.
    #[gpui::test]
    fn launch_restores_first_full_record(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", ONE)], Vec::new());
        let link = launched(cx, &fake);
        let (handle, shell) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle), b(40., 60., 1000., 700.));
        until(cx, "espace lab", |cx| space(cx, &shell) == "lab");
        assert_eq!(shell.read_with(cx, |s, _| s.window_id.clone()), "w-1");
    }

    /// `ui.windows` sans réponse : une fenêtre par défaut à 300 ms, pas avant.
    #[gpui::test]
    fn launch_waits_300ms_then_default(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", ONE)], Vec::new());
        fake.windows_get.store(NEVER, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor()
            .advance_clock(LAUNCH_WAIT - Duration::from_millis(1));
        cx.run_until_parked();
        assert!(
            link.read_with(cx, |l, _| l.windows.open.is_empty()),
            "pas avant 300 ms"
        );
        cx.executor().advance_clock(Duration::from_millis(1));
        let (handle, _) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle).size, DEFAULT_SIZE);
    }

    /// Démon sans `layout.tabs.v1` : `ui.windows` jamais lu ni écrit, même après un déplacement ;
    /// une fenêtre par défaut.
    #[gpui::test]
    fn old_daemon_never_touches_windows(cx: &mut TestAppContext) {
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_NAMED,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
        ];
        let fake = Fake::with(cx, &caps, &[("ui.windows", ONE)], Vec::new());
        let link = launched(cx, &fake);
        let (handle, _) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle).size, DEFAULT_SIZE);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(fake.asked("LayoutGet:ui.windows"), 0);
        assert_eq!(sets(&fake), 0);
        assert_eq!(
            link.read_with(cx, |l, _| l.windows.read_only),
            Some(ReadOnly::OldDaemon)
        );
    }

    /// Document d'une version plus récente : fenêtre par défaut, jamais écrit.
    #[gpui::test]
    fn too_new_windows_doc_never_written(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", r#"{"v":2,"windows":[]}"#)], Vec::new());
        let link = launched(cx, &fake);
        let (handle, _) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle).size, DEFAULT_SIZE);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), 0);
    }

    /// Document illisible : remplacé par un document lisible à la première écriture.
    #[gpui::test]
    fn unreadable_windows_doc_replaced(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", "[")], Vec::new());
        let link = launched(cx, &fake);
        let (handle, _) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle).size, DEFAULT_SIZE);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) >= 1);
        settled(cx, &link);
        assert_eq!(
            stored(&fake).windows[0].bounds.size,
            size(px(900.), px(600.))
        );
    }

    /// Lecture retardée : la fenêtre par défaut déplacée n'écrit rien. Le document arrive (deux
    /// enregistrements) : la fenêtre prend l'identifiant du premier et son espace ; une écriture,
    /// avec les deux, le second à ses bornes d'origine.
    #[gpui::test]
    fn no_windows_write_before_load(cx: &mut TestAppContext) {
        const TWO: &str = r#"{"windows":[
            {"id":"w-1","kind":"full","space":"lab","bounds":{"x":40,"y":60,"w":1000,"h":700},
             "state":"windowed"},
            {"id":"w-2","kind":"full","space":"api","bounds":{"x":500,"y":300,"w":800,"h":500},
             "state":"windowed"}],"focused":"w-1"}"#;
        let fake = Fake::new(cx, &[("ui.windows", TWO)], Vec::new());
        fake.windows_get.store(HOLD, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        let (handle, shell) = opened(cx, &link);
        assert_eq!(bounds_of(cx, handle).size, DEFAULT_SIZE);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        assert!(
            !link.read_with(cx, |l, _| l.windows.loaded),
            "pas encore lu"
        );
        fake.windows_get.store(ANSWER, SeqCst);
        until(cx, "fenêtre reprise sur lab", |cx| {
            shell.read_with(cx, |s, _| s.window_id == "w-1") && space(cx, &shell) == "lab"
        });
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) >= 1);
        settled(cx, &link);
        assert_eq!(sets(&fake), 1, "une seule écriture");
        let doc = stored(&fake);
        assert_eq!(doc.windows.len(), 2, "{doc:?}");
        assert_eq!(doc.windows[0].id, "w-1");
        assert_eq!(doc.windows[0].space.as_deref(), Some("lab"));
        assert_eq!(doc.windows[0].bounds.size, size(px(900.), px(600.)));
        assert_eq!(doc.windows[1].id, "w-2");
        assert_eq!(doc.windows[1].bounds, b(500., 300., 800., 500.));
    }

    /// Document arrivé après l'échéance, fenêtre par défaut jamais touchée : la place enregistrée
    /// reste ; la fenêtre prend son identifiant et son espace.
    #[gpui::test]
    fn late_doc_keeps_saved_placement_when_unmoved(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", ONE)], Vec::new());
        fake.windows_get.store(HOLD, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        let (handle, shell) = opened(cx, &link);
        // Rappel des bornes à l'ouverture, sans déplacement (R1 : l'écran noté n'en fait pas un).
        cx.simulate_window_resize(handle, DEFAULT_SIZE);
        cx.run_until_parked();
        fake.windows_get.store(ANSWER, SeqCst);
        until(cx, "fenêtre reprise sur lab", |cx| {
            shell.read_with(cx, |s, _| s.window_id == "w-1") && space(cx, &shell) == "lab"
        });
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) >= 1);
        settled(cx, &link);
        let mine = link.read_with(cx, |l, _| l.windows.doc.clone());
        assert_eq!(mine.windows.len(), 1);
        assert_eq!(mine.windows[0].bounds, b(40., 60., 1000., 700.));
        // R3 : une écriture a bien eu lieu, c'est elle qui garde la place.
        assert_eq!(sets(&fake), 1);
        assert_eq!(stored(&fake).windows[0].bounds, b(40., 60., 1000., 700.));
    }

    /// Lecture d'`ui.windows` sans réponse : fenêtre par défaut, rien d'écrit ; à la reconnexion,
    /// relu, et les changements s'écrivent de nouveau.
    #[gpui::test]
    fn reconnect_rereads_windows_after_failed_read(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", ONE)], Vec::new());
        fake.windows_get.store(NEVER, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        let (handle, _) = opened(cx, &link);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        assert!(!link.read_with(cx, |l, _| l.windows.loaded));
        fake.windows_get.store(ANSWER, SeqCst);
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "relu", |cx| link.read_with(cx, |l, _| l.windows.loaded));
        // Le branchement de la coquille, encore en route, relance le délai : le temps passe à chaque
        // tour.
        until(cx, "écrit", |cx| {
            cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
            sets(&fake) >= 1
        });
        assert_eq!(fake.asked("LayoutGet:ui.windows"), 2);
        let doc = stored(&fake);
        assert_eq!(doc.windows.len(), 2, "{doc:?}");
        assert_eq!(
            doc.windows[0].bounds.size,
            size(px(900.), px(600.)),
            "ouverte en tête"
        );
        assert_eq!(doc.windows[1].id, "w-1");
    }

    /// `conflict` à la première écriture : version relue, état en mémoire réécrit.
    #[gpui::test]
    fn windows_conflict_rewrites_own_state(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        // Un autre écrivain entre-temps.
        fake.docs.lock().unwrap().get_mut("ui.windows").unwrap().1 += 1;
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "réécrit", |_| sets(&fake) == 3);
        settled(cx, &link);
        assert_eq!(sets(&fake), 3, "refusée, puis réécrite");
        assert_eq!(fake.asked("LayoutGet:ui.windows"), 2, "version relue");
        let mine = link.read_with(cx, |l, _| l.windows.doc.clone());
        assert_eq!(stored(&fake), mine);
        assert_eq!(mine.windows[0].bounds.size, size(px(900.), px(600.)));
    }

    /// `conflict` sur un document qu'une version plus récente vient d'écrire : rien d'écrit par-dessus,
    /// plus aucune écriture.
    #[gpui::test]
    fn conflict_with_newer_doc_stops_writes(cx: &mut TestAppContext) {
        const NEWER_DOC: &str = r#"{"v":2,"windows":[]}"#;
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        {
            let mut docs = fake.docs.lock().unwrap();
            let entry = docs.get_mut("ui.windows").unwrap();
            *entry = (NEWER_DOC.into(), entry.1 + 1);
        }
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "lecture seule", |cx| {
            link.read_with(cx, |l, _| l.windows.read_only == Some(ReadOnly::TooNew))
        });
        cx.simulate_window_resize(handle, size(px(800.), px(500.)));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), 2, "la première, puis celle refusée");
        assert_eq!(fake.docs.lock().unwrap()["ui.windows"].0, NEWER_DOC);
    }

    /// `flush_windows` attend les écritures des documents : rien d'envoyé tant que l'une d'elles
    /// n'a pas fini.
    #[gpui::test]
    fn windows_flush_waits_for_docs(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = fake.link(cx);
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        let load = link.update(cx, |l, cx| l.load_windows(cx));
        wait(cx, load);
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let held = cx.update(|cx| {
            Tokio::handle(cx).spawn(async move {
                rx.await.ok();
            })
        });
        drop(link.update(cx, |l, cx| l.flush_windows(vec![held], cx)));
        barrier(cx, &fake.conn);
        assert_eq!(sets(&fake), 0, "le document d'abord");
        tx.send(()).unwrap();
        until(cx, "ui.windows écrit", |_| sets(&fake) == 1);
    }

    /// Sortie : la disposition `main` retenue part avant `ui.windows`.
    #[gpui::test]
    fn quit_flushes_windows_after_docs(cx: &mut TestAppContext) {
        const MAIN: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"terminal":"a","active":true}},
            {"id":"B","tree":{"terminal":"b","active":true}}
        ],"active":"A","mru":["A","B"]}"#;
        let alive = |id: &str| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 1,
            ..Default::default()
        };
        let fake = Fake::new(cx, &[("main", MAIN)], vec![alive("a"), alive("b")]);
        let link = fake.link(cx);
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        let load = link.update(cx, |l, cx| l.load_windows(cx));
        assert!(wait(cx, load).is_some(), "ui.windows lu");
        let doc = link.update(cx, |l, cx| l.doc(layout::MAIN, "", false, cx));
        until(cx, "main lue", |cx| {
            doc.read_with(cx, |d, _| d.loaded.count > 0)
        });
        doc.update(cx, |d, cx| d.activate("B", cx));
        let flush = link.update(cx, |l, cx| l.flush_all(cx));
        let flush = cx.update(|cx| cx.foreground_executor().spawn(flush));
        wait(cx, flush);
        let asked = fake.asked.lock().unwrap().clone();
        let main = asked.iter().rposition(|a| a == "LayoutSet:main");
        let windows = asked.iter().rposition(|a| a == "LayoutSet:ui.windows");
        assert!(main.is_some() && main < windows, "{asked:?}");
    }

    /// `launch` : une seule connexion. Une coquille créée ensuite (liaison prête) monte son espace
    /// sans autre `Connected` ni autre connexion.
    #[gpui::test]
    fn launch_connects_once(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = launched(cx, &fake);
        opened(cx, &link);
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        let connected = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = connected.clone();
        cx.update(|cx| {
            cx.subscribe(&link, move |_, event, _| {
                if let crate::daemon_link::LinkEvent::Connected { .. } = event {
                    seen.set(seen.get() + 1);
                }
            })
            .detach()
        });
        let mut second = None;
        cx.add_window(|window, cx| {
            let init = WindowInit {
                id: "w-b".into(),
                kind: WinKind::Full,
                space: StartSpace::Space("lab".into()),
            };
            let shell = cx.new(|cx| Shell::new(init, window, cx));
            second = Some(shell.clone());
            gpui_kit::component::Root::new(shell, window, cx)
        });
        let second = second.unwrap();
        until(cx, "espace lab", |cx| space(cx, &second) == "lab");
        settled(cx, &link);
        assert_eq!(connected.get(), 0, "aucun autre Connected");
        assert_eq!(fake.asked("GetStatus"), 1, "une seule connexion");
    }

    // ---- Plusieurs fenêtres (J4c T2) ----

    use crate::daemon_link::tests::in_space;
    use gpui::VisualTestContext;
    use gpui_kit::component::WindowExt as _;

    /// Disposition v2 d'un onglet par terminal de `terminals`, le premier actif.
    pub(crate) fn tabs_json(terminals: &[&str]) -> String {
        let tabs: Vec<String> = terminals
            .iter()
            .map(|t| format!(r#"{{"id":"t-{t}","tree":{{"terminal":"{t}","active":true}}}}"#))
            .collect();
        format!(
            r#"{{"v":2,"tabs":[{}],"active":"t-{}"}}"#,
            tabs.join(","),
            terminals[0]
        )
    }

    /// Faux démon : `lab` (terminal `l1`) et `api` (`a1`), le flottant sur `f1`.
    pub(crate) fn spaces_fake(cx: &mut TestAppContext) -> Fake {
        let lab = tabs_json(&["l1"]);
        let api = tabs_json(&["a1"]);
        Fake::new(
            cx,
            &[
                ("ws:lab", &lab),
                ("ws:api", &api),
                ("floating", r#"{"terminal":"f1","active":true}"#),
            ],
            vec![
                in_space("l1", "lab"),
                in_space("a1", "api"),
                in_space("f1", ""),
            ],
        )
    }

    pub(crate) type Win = (String, AnyWindowHandle, Entity<Shell>);

    fn wins(cx: &mut TestAppContext, link: &Entity<Link>) -> Vec<Win> {
        link.read_with(cx, |l, _| l.shells())
    }

    /// La fenêtre de lancement, branchée (son espace monté).
    pub(crate) fn first(cx: &mut TestAppContext, link: &Entity<Link>) -> Win {
        opened(cx, link);
        until(cx, "branchée", |cx| {
            link.read_with(cx, |l, _| l.ready())
                && wins(cx, link)[0]
                    .2
                    .read_with(cx, |s, _| s.workspace.is_some())
        });
        wins(cx, link).remove(0)
    }

    /// « Nouvelle fenêtre », attendue.
    pub(crate) fn new_win(cx: &mut TestAppContext, link: &Entity<Link>) -> Win {
        let before = wins(cx, link).len();
        cx.update(new_window);
        until(cx, "nouvelle fenêtre", |cx| {
            wins(cx, link).len() == before + 1
        });
        wins(cx, link).pop().unwrap()
    }

    pub(crate) fn in_win<R>(
        cx: &mut TestAppContext,
        win: &Win,
        f: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) -> R,
    ) -> R {
        let (_, handle, shell) = win;
        cx.update(|cx| {
            handle
                .update(cx, |_, window, cx| {
                    shell.update(cx, |s, cx| f(s, window, cx))
                })
                .unwrap()
        })
    }

    pub(crate) fn show(cx: &mut TestAppContext, win: &Win, id: &str) {
        let id = id.to_owned();
        in_win(cx, win, move |s, w, cx| {
            s.activate_workspace(&id, true, w, cx)
        });
        cx.run_until_parked();
    }

    fn shown(cx: &mut TestAppContext, win: &Win) -> Option<String> {
        win.2.read_with(cx, |s, cx| s.shown_space(cx))
    }

    /// Vues de la zone `name` de la fenêtre (`None` : pas de zone).
    fn views(cx: &mut TestAppContext, win: &Win, name: &str) -> Option<usize> {
        win.2.read_with(cx, |s, cx| {
            s.areas.get(name).map(|a| a.read(cx).views.len())
        })
    }

    pub(crate) fn frame(cx: &mut TestAppContext, handle: AnyWindowHandle) -> VisualTestContext {
        let mut vcx = VisualTestContext::from_window(handle, cx);
        vcx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.refresh();
        });
        vcx.run_until_parked();
        vcx
    }

    /// `NewWindow` : une fenêtre de plus, à l'état vide ; `ui.windows` en a deux, la seconde sans
    /// espace (`null`, jamais « Hors projet »).
    #[gpui::test]
    fn new_window_opens_empty_state(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "première écriture", |_| sets(&fake) >= 1);
        let before = cx.windows().len();
        let b = new_win(cx, &link);
        assert_eq!(cx.windows().len(), before + 1);
        assert_eq!(shown(cx, &b), None);
        let mut vcx = frame(cx, b.1);
        assert!(
            vcx.debug_bounds("choose-space").is_some(),
            "Choisir un espace"
        );
        let written = sets(&fake);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrite", |_| sets(&fake) > written);
        settled(cx, &link);
        let doc = stored(&fake);
        assert_eq!(doc.windows.len(), 2, "{doc:?}");
        assert_eq!(doc.windows[0].id, a.0);
        assert_eq!(doc.windows[1].space, None);
        let json = &fake.docs.lock().unwrap()["ui.windows"].0;
        assert!(json.contains(r#""space":null"#), "{json}");
    }

    /// C4 : le flottant montré dans A ; une nouvelle fenêtre ne relit ni `main` ni `floating`, et
    /// A le montre toujours, avec ses vues.
    #[gpui::test]
    fn second_window_does_not_reload_shared_docs(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        in_win(cx, &a, |s, w, cx| s.toggle_floating(w, cx));
        let floating = a.2.read_with(cx, |s, cx| s.floating_ws(cx));
        until(cx, "flottant montré dans A", |cx| {
            floating.read_with(cx, |f, _| f.views.len() == 1)
        });
        settled(cx, &link);
        let (main, float) = (
            fake.asked("LayoutGet:main"),
            fake.asked("LayoutGet:floating"),
        );
        new_win(cx, &link);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(fake.asked("LayoutGet:main"), main, "main relue");
        assert_eq!(fake.asked("LayoutGet:floating"), float, "flottant relu");
        assert!(a.2.read_with(cx, |s, cx| s.floating.read(cx).visible));
        assert_eq!(floating.read_with(cx, |f, _| f.views.len()), 1);
    }

    /// A sur `lab`, B sur `api` : activer `lab` dans B ramène A devant, et rien d'autre.
    #[gpui::test]
    fn activating_space_shown_elsewhere_focuses_it(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        until(cx, "vues de api", |cx| views(cx, &b, "ws:api") == Some(1));
        settled(cx, &link);
        let attached = fake.asked("TerminalAttach");
        let activated = ACTIVATED.with(|n| n.get());
        show(cx, &b, "lab");
        settled(cx, &link);
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        assert_eq!(fake.asked("TerminalAttach"), attached, "aucun rattachement");
        assert_eq!(
            ACTIVATED.with(|n| n.get()),
            activated + 1,
            "un activate_window"
        );
        assert_eq!(cx.update(|cx| cx.active_window()), Some(a.1));
    }

    /// A a quitté `lab` (vues chaudes) pour `api` ; B prend `lab` : A lâche ses vues et sa zone
    /// avant que B ne monte la sienne, et son flux est détaché. L'ordre `TerminalDetach` puis
    /// `TerminalAttach` sur le fil n'est pas garanti : le flux tombe dans sa tâche Tokio, annulée.
    #[gpui::test]
    fn claim_drops_warm_views_first(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        until(cx, "vues de lab", |cx| views(cx, &a, "ws:lab") == Some(1));
        show(cx, &a, "api");
        until(cx, "vues de api", |cx| views(cx, &a, "ws:api") == Some(1));
        assert_eq!(views(cx, &a, "ws:lab"), Some(1), "lab gardé chaud");
        let b = new_win(cx, &link);
        settled(cx, &link);
        let detached = fake.asked("TerminalDetach");
        let (id, a_shell) = ("lab".to_owned(), a.2.clone());
        let a_views = in_win(cx, &b, move |s, w, cx| {
            s.activate_workspace(&id, true, w, cx);
            // Dans la même mise à jour que le montage de B : A a déjà tout lâché.
            a_shell
                .read(cx)
                .areas
                .get("ws:lab")
                .map(|a| a.read(cx).views.len())
        });
        assert_eq!(a_views, None, "zone partie de A avant le montage de B");
        until(cx, "vues de lab dans B", |cx| {
            views(cx, &b, "ws:lab") == Some(1)
        });
        until(cx, "détaché", |_| fake.asked("TerminalDetach") > detached);
        assert_eq!(shown(cx, &a).as_deref(), Some("api"));
    }

    /// Deux enregistrements complets sur `lab` : la seconde fenêtre s'ouvre vide.
    #[gpui::test]
    fn duplicate_space_records_restore_once(cx: &mut TestAppContext) {
        const TWO: &str = r#"{"windows":[
            {"id":"w-1","kind":"full","space":"lab","bounds":{"x":40,"y":60,"w":1000,"h":700},
             "state":"windowed"},
            {"id":"w-2","kind":"full","space":"lab","bounds":{"x":500,"y":300,"w":800,"h":500},
             "state":"windowed"}]}"#;
        let fake = Fake::new(cx, &[("ui.windows", TWO)], Vec::new());
        let link = launched(cx, &fake);
        until(cx, "deux fenêtres branchées", |cx| {
            let w = wins(cx, &link);
            w.len() == 2 && w[0].2.read_with(cx, |s, _| s.workspace.is_some())
        });
        let w = wins(cx, &link);
        assert_eq!(shown(cx, &w[0]).as_deref(), Some("lab"));
        assert_eq!(shown(cx, &w[1]), None, "la seconde vide");
        let rec = link.read_with(cx, |l, _| l.windows.doc.windows[1].clone());
        assert_eq!((rec.id.as_str(), rec.space), ("w-2", None));
    }

    /// Chaque barre surligne l'espace de sa fenêtre ; la carte de l'autre dit « Dans une autre
    /// fenêtre », à l'écran et à l'accessibilité.
    #[gpui::test]
    fn sidebar_marks_space_in_other_window(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        let active = |cx: &mut TestAppContext, w: &Win| {
            w.2.read_with(cx, |s, cx| s.sidebar.read(cx).active.clone())
        };
        assert_eq!(active(cx, &a).as_deref(), Some("lab"));
        assert_eq!(active(cx, &b).as_deref(), Some("api"));
        assert_eq!(
            link.read_with(cx, |l, _| l.shown_spaces()),
            HashSet::from(["lab".to_owned(), "api".to_owned()])
        );
        let mut va = frame(cx, a.1);
        assert!(va.debug_bounds("card-elsewhere-ws:api").is_some());
        assert!(va.debug_bounds("card-elsewhere-ws:lab").is_none());
        let mut vb = frame(cx, b.1);
        assert!(vb.debug_bounds("card-elsewhere-ws:lab").is_some());
        vb.simulate_accessibility_activation();
        let mut vb = frame(cx, b.1);
        let (nodes, _) = crate::test_support::a11y_tree(&mut vb);
        let labels: Vec<String> = crate::test_support::a11y_role(&nodes, "TreeItem")
            .iter()
            .filter_map(|n| n["label"].as_str().map(str::to_owned))
            .collect();
        assert!(
            labels
                .iter()
                .any(|l| l.starts_with("lab") && l.ends_with(", dans une autre fenêtre")),
            "{labels:?}"
        );
        assert!(
            !labels
                .iter()
                .any(|l| l.starts_with("api") && l.contains("autre fenêtre"))
        );
    }

    /// C2 par le menu : A montre `w2`, B `feat-a` (deux espaces avec terminaux) ; dans chaque
    /// fenêtre, ni l'un ni l'autre n'offre « Mettre en veille… ».
    #[gpui::test]
    fn sleep_menu_refused_for_space_in_any_window(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        let b = new_win(cx, &link);
        show(cx, &b, "feat-a");
        assert_eq!(shown(cx, &a).as_deref(), Some("w2"));
        for (win, id) in [(&a, "w2"), (&a, "feat-a"), (&b, "w2"), (&b, "feat-a")] {
            let key = format!("ws:{id}");
            let items = in_win(cx, win, move |s, w, cx| {
                s.sidebar.update(cx, |v, cx| v.menu_items(key, w, cx))
            });
            assert!(!items.is_empty(), "menu de {id}");
            let sleep = crate::sidebar::menu::MenuItem::Org(crate::sidebar::org::Item::Sleep);
            assert!(!items.contains(&sleep), "{id} montré : pas de veille");
        }
    }

    /// B fermée : `ui.windows` sans elle après 500 ms, l'app vit.
    #[gpui::test]
    fn closing_non_last_full_window_drops_record(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        let b = new_win(cx, &link);
        let quits = QUITS.with(|n| n.get());
        cx.update(|cx| b.1.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        let written = sets(&fake);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) > written);
        settled(cx, &link);
        let doc = stored(&fake);
        assert_eq!(doc.windows.len(), 1, "{doc:?}");
        assert_eq!(doc.windows[0].id, a.0);
        assert_eq!(QUITS.with(|n| n.get()), quits, "l'app vit");
        assert!(!link.read_with(cx, |l, _| l.windows.quitting));
    }

    /// La dernière fenêtre complète (déplacée 100 ms avant) fermée : `begin_quit` puis `quit` ;
    /// l'arrêt ferme la fenêtre d'onglets ; `ui.windows` garde les deux, la complète à ses bornes
    /// nouvelles.
    #[gpui::test]
    fn closing_last_full_window_quits_and_keeps_records(cx: &mut TestAppContext) {
        // `api` : un onglet tenu par la fenêtre d'onglets (vide, elle se fermerait, tâche 4).
        let lab = tabs_json(&["l1"]);
        let api = r#"{"v":2,"tabs":[{"id":"t-a1","tree":{"terminal":"a1","active":true}},
            {"id":"t-a2","window":"w-tabs","tree":{"terminal":"a2","active":true}}],"active":"t-a1"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", &lab), ("ws:api", api)],
            vec![
                in_space("l1", "lab"),
                in_space("a1", "api"),
                in_space("a2", "api"),
            ],
        );
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        let mut tabs = WinRecord::new("w-tabs".into(), WinKind::Tabs, b(300., 200., 700., 500.));
        tabs.space = Some("api".into());
        let tabs_id = tabs.id.clone();
        cx.update(|cx| open_window(tabs, cx)).detach();
        until(cx, "fenêtre d'onglets", |cx| wins(cx, &link).len() == 2);
        cx.simulate_window_resize(a.1, size(px(900.), px(600.)));
        cx.executor().advance_clock(Duration::from_millis(100));
        let quits = QUITS.with(|n| n.get());
        cx.update(|cx| a.1.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        assert!(link.read_with(cx, |l, _| l.windows.quitting), "begin_quit");
        assert_eq!(QUITS.with(|n| n.get()), quits + 1, "quit demandé");
        settled(cx, &link);
        cx.quit();
        assert!(cx.windows().is_empty(), "fermée par l'arrêt");
        let doc = stored(&fake);
        let ids: Vec<&str> = doc.windows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, [a.0.as_str(), tabs_id.as_str()]);
        assert_eq!(doc.windows[0].bounds.size, size(px(900.), px(600.)));
    }

    /// Une fenêtre hors du registre (Réglages) fermée : ni sortie ni écriture.
    #[gpui::test]
    fn closing_settings_does_nothing(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        cx.update(install);
        first(cx, &link);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "première écriture", |_| sets(&fake) >= 1);
        settled(cx, &link);
        let (written, quits) = (sets(&fake), QUITS.with(|n| n.get()));
        let settings = cx.add_window(|window, cx| {
            gpui_kit::component::Root::new(cx.new(|_| gpui::EmptyView), window, cx)
        });
        cx.update(|cx| settings.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), written, "aucune écriture");
        assert_eq!(QUITS.with(|n| n.get()), quits, "aucune sortie");
    }

    /// Le flottant montré dans A ; ⌘⌥A dans B : caché dans A (vues lâchées, document non
    /// stationné), montré dans B, une seule vue par terminal.
    #[gpui::test]
    fn floating_moves_between_windows(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        in_win(cx, &a, |s, w, cx| s.toggle_floating(w, cx));
        let fa = a.2.read_with(cx, |s, cx| s.floating_ws(cx));
        until(cx, "montré dans A", |cx| {
            fa.read_with(cx, |f, _| f.views.len() == 1)
        });
        let b = new_win(cx, &link);
        in_win(cx, &b, |s, w, cx| s.toggle_floating(w, cx));
        let fb = b.2.read_with(cx, |s, cx| s.floating_ws(cx));
        until(cx, "montré dans B", |cx| {
            fb.read_with(cx, |f, _| f.views.len() == 1)
        });
        assert!(!a.2.read_with(cx, |s, cx| s.floating.read(cx).visible));
        assert_eq!(
            fa.read_with(cx, |f, _| f.views.len()),
            0,
            "vues de A lâchées"
        );
        let doc = fa.read_with(cx, |f, _| f.doc.clone());
        // `park` le remettrait « pas lancé » : son affichage dans B relirait tout.
        assert!(
            doc.read_with(cx, |d, _| d.launched),
            "document non stationné"
        );
        assert!(b.2.read_with(cx, |s, cx| s.floating.read(cx).visible));
        assert_eq!(
            link.read_with(cx, |l, _| l.floating_in.clone()),
            Some(b.0.clone())
        );
    }

    /// A va de `w2` (son espace de lancement) à `api` ; `w2` est montré par B : précédent dans A,
    /// rien. B fermée : précédent dans A, `w2`.
    #[gpui::test]
    fn history_step_skips_space_shown_elsewhere(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        assert_eq!(shown(cx, &a).as_deref(), Some("w2"));
        show(cx, &a, "api");
        let b = new_win(cx, &link);
        show(cx, &b, "w2");
        assert_eq!(shown(cx, &b).as_deref(), Some("w2"));
        in_win(cx, &a, |s, w, cx| s.history_step(true, w, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx, &a).as_deref(), Some("api"), "w2 sauté");
        cx.update(|cx| b.1.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        in_win(cx, &a, |s, w, cx| s.history_step(true, w, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx, &a).as_deref(), Some("w2"), "gardé, pas jeté");
    }

    /// Rang des 4 onglets chauds compté sur toute l'app : A cache `lab`, puis B cache quatre
    /// espaces ; 31 s plus tard, seul `lab` (le plus ancien) est stationné.
    #[gpui::test]
    fn warm_limit_is_per_app(cx: &mut TestAppContext) {
        const B: [&str; 5] = ["feat-b", "Zeta", "w10", "api-y", "notes"];
        let docs: Vec<(String, String)> = ["lab", "api"]
            .iter()
            .chain(&B)
            .map(|id| (format!("ws:{id}"), tabs_json(&[&format!("t-{id}")])))
            .collect();
        let docs: Vec<(&str, &str)> = docs.iter().map(|(n, j)| (n.as_str(), j.as_str())).collect();
        let terminals = ["lab", "api"]
            .iter()
            .chain(&B)
            .map(|id| in_space(&format!("t-{id}"), id))
            .collect();
        let fake = Fake::new(cx, &docs, terminals);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        show(cx, &a, "api");
        let b = new_win(cx, &link);
        cx.executor().advance_clock(Duration::from_secs(1));
        for id in B {
            show(cx, &b, id);
            until(cx, "vue", |cx| {
                views(cx, &b, &format!("ws:{id}")) == Some(1)
            });
        }
        assert_eq!(views(cx, &a, "ws:lab"), Some(1), "lab chaud");
        cx.executor().advance_clock(Duration::from_secs(31));
        cx.run_until_parked();
        assert_eq!(
            views(cx, &a, "ws:lab"),
            Some(0),
            "lab stationné : 5e caché de l'app"
        );
        for id in &B[..4] {
            assert_eq!(views(cx, &b, &format!("ws:{id}")), Some(1), "{id} chaud");
        }
    }

    /// Démon réel : activation d'onglet retenue et déplacement retenu, puis sortie dans les 300 ms.
    /// Relus après la sortie : `active` et bornes à jour, `main` écrite avant `ui.windows`. Sans
    /// fenêtre, comme `quit_flushes_held_active` : la sortie d'un contexte de test qui en a une
    /// plante dans gpui.
    #[cfg(unix)]
    #[gpui::test]
    fn quit_flushes_docs_then_windows(cx: &mut TestAppContext) {
        use crate::tab_area::tests::{held_first_tab, stored_active};
        let Some((daemon, conn)) = crate::tab_area::harness::init(cx) else {
            return;
        };
        let (rt, _doc, first) = held_first_tab(cx, &daemon.paths, &conn);
        let link = cx.update(|cx| Link::global(cx).unwrap());
        let mut events = conn.events();
        let moved = b(120., 80., 900., 600.);
        link.update(cx, |l, cx| {
            l.set_connection(conn.clone());
            l.windows.loaded = true;
            l.windows.doc.windows = vec![WinRecord::new("w-1".into(), WinKind::Full, moved)];
            l.schedule_save(cx);
        });
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.quit();
        stored_active(&rt, &conn, &first);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut order: Vec<String> = Vec::new();
        while !order.iter().any(|n| n == layout::WINDOWS) {
            assert!(
                std::time::Instant::now() < deadline,
                "ui.windows jamais écrit : {order:?}"
            );
            let next = rt.block_on(async {
                tokio::time::timeout(Duration::from_millis(100), events.recv()).await
            });
            if let Ok(Ok(event)) = next
                && let Some(v1::event::Kind::LayoutChanged(c)) = event.kind
            {
                order.push(if c.name.is_empty() {
                    layout::MAIN.into()
                } else {
                    c.name
                });
            }
        }
        let stored = rt.block_on(conn.layout_get_in(layout::WINDOWS)).unwrap();
        let stored = parse_windows(&stored.tree_json).unwrap();
        assert_eq!(stored.windows[0].bounds, moved);
        let main = order.iter().rposition(|n| n == layout::MAIN);
        let windows = order.iter().rposition(|n| n == layout::WINDOWS);
        assert!(main.is_some() && main < windows, "{order:?}");
    }

    /// Démon sans `layout.tabs.v1` : « Nouvelle fenêtre » refusée.
    #[gpui::test]
    fn old_daemon_refuses_new_window(cx: &mut TestAppContext) {
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_NAMED,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
        ];
        let fake = Fake::with(cx, &caps, &[], Vec::new());
        let link = launched(cx, &fake);
        first(cx, &link);
        let before = cx.windows().len();
        cx.update(new_window);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before);
        assert_eq!(wins(cx, &link).len(), 1);
    }

    /// Deux fenêtres, deux et trois vues : la « Ressources » de chacune en compte cinq.
    #[gpui::test]
    fn resources_sum_all_windows(cx: &mut TestAppContext) {
        let lab = r#"{"v":2,"tabs":[{"id":"t-l","tree":{"split":"h","children":[
            {"terminal":"l1","active":true},{"terminal":"l2"}]}}],"active":"t-l"}"#;
        let api = r#"{"v":2,"tabs":[{"id":"t-a","tree":{"split":"h","children":[
            {"terminal":"a1","active":true},{"terminal":"a2"},{"terminal":"a3"}]}}],
            "active":"t-a"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab), ("ws:api", api)],
            ["l1", "l2"]
                .map(|t| in_space(t, "lab"))
                .into_iter()
                .chain(["a1", "a2", "a3"].map(|t| in_space(t, "api")))
                .collect(),
        );
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        until(cx, "vues", |cx| {
            views(cx, &a, "ws:lab") == Some(2) && views(cx, &b, "ws:api") == Some(3)
        });
        for (win, shown) in [(&a, 2), (&b, 3)] {
            let r = win
                .2
                .read_with(cx, crate::status_bar::resources)
                .expect("connecté");
            assert_eq!((r.shown, r.shown + r.warm), (shown, 5));
        }
    }

    /// Le dernier espace activé est celui qu'une fenêtre « dernier actif » ouverte ensuite prend,
    /// pas celui de la connexion.
    #[gpui::test]
    fn last_active_follows_activation(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        show(cx, &a, "api");
        assert_eq!(
            link.read_with(cx, |l, _| l.offered.clone()),
            Ok(Some("api".into()))
        );
    }

    /// Lancement fini ; un autre client écrit `ui.windows` en version plus récente ; relu à la
    /// reconnexion : son toast paraît dans la fenêtre ouverte.
    #[gpui::test]
    fn reconnect_reread_too_new_shows_toast(cx: &mut TestAppContext) {
        // Démon à jour (`agent.v1`) : seul le toast de la version plus récente compte.
        let mut caps = crate::daemon_link::tests::J5.to_vec();
        caps.push(nyris_protocol::CAP_AGENT);
        let fake = Fake::with(cx, &caps, &[("ui.windows", ONE)], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        let toasts = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                handle
                    .update(cx, |_, window, cx| window.notifications(cx).len())
                    .unwrap()
            })
        };
        let before = toasts(cx);
        fake.docs.lock().unwrap().get_mut("ui.windows").unwrap().0 =
            r#"{"v":2,"windows":[]}"#.into();
        link.update(cx, |l, _| l.windows.loaded = false);
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "lecture seule", |cx| {
            link.read_with(cx, |l, _| l.windows.read_only == Some(ReadOnly::TooNew))
        });
        cx.run_until_parked();
        assert_eq!(toasts(cx), before + 1, "toast de la version plus récente");
    }

    /// `OldDaemon` levé à la reconnexion (démon redémarré) : relu, puis écrit de nouveau.
    #[gpui::test]
    fn reconnect_clears_old_daemon(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ui.windows", ONE)], Vec::new());
        let (link, handle) = default_written(cx, &fake);
        link.update(cx, |l, _| {
            l.windows.read_only = Some(ReadOnly::OldDaemon);
            l.windows.loaded = false;
        });
        let (got, written) = (fake.asked("LayoutGet:ui.windows"), sets(&fake));
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "relu", |cx| link.read_with(cx, |l, _| l.windows.loaded));
        assert_eq!(fake.asked("LayoutGet:ui.windows"), got + 1);
        cx.simulate_window_resize(handle, size(px(900.), px(600.)));
        until(cx, "écrit", |cx| {
            cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
            sets(&fake) > written
        });
        assert_eq!(link.read_with(cx, |l, _| l.windows.read_only), None);
    }

    /// Fenêtre ouverte par un déplacement, attendue (la dernière du registre).
    fn moved_win(cx: &mut TestAppContext, link: &Entity<Link>) -> Win {
        until(cx, "fenêtre du déplacement", |cx| {
            wins(cx, link).len() == 2
        });
        wins(cx, link).pop().unwrap()
    }

    /// `MoveSpaceToNewWindow` lancée dans la fenêtre, focus dans la zone principale.
    fn move_by_command(cx: &mut TestAppContext, win: &Win) {
        let mut vcx = frame(cx, win.1);
        let focused = win
            .2
            .read_with(&vcx, |s, _| s.region(crate::regions::Region::Main).clone());
        vcx.update(|window, cx| window.focus(&focused, cx));
        vcx.dispatch_action(crate::commands::MoveSpaceToNewWindow);
        cx.run_until_parked();
    }

    /// A va de `lab` à `api` ; la commande ouvre B sur `api`, A revient sur `lab`, sans terminal
    /// créé ni tué ; `ui.windows` a deux enregistrements, B aux bornes de A décalées de (28, 28).
    #[gpui::test]
    fn move_space_opens_window_and_origin_goes_back(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        show(cx, &a, "api");
        until(cx, "vues de api", |cx| views(cx, &a, "ws:api") == Some(1));
        settled(cx, &link);
        let (created, killed) = (fake.asked("TerminalCreate"), fake.asked("TerminalKill"));
        move_by_command(cx, &a);
        let b = moved_win(cx, &link);
        until(cx, "vues de api dans B", |cx| {
            views(cx, &b, "ws:api") == Some(1)
        });
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        assert_eq!(views(cx, &a, "ws:api"), None, "A n'a plus api");
        let written = sets(&fake);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) > written);
        settled(cx, &link);
        assert_eq!(fake.asked("TerminalCreate"), created, "aucun terminal créé");
        assert_eq!(fake.asked("TerminalKill"), killed, "aucun terminal tué");
        let doc = stored(&fake);
        assert_eq!(doc.windows.len(), 2, "{doc:?}");
        let rec = |id: &str| doc.windows.iter().find(|r| r.id == id).unwrap().clone();
        assert_eq!(rec(&a.0).space.as_deref(), Some("lab"));
        assert_eq!(rec(&b.0).space.as_deref(), Some("api"));
        let from = bounds_of(cx, a.1);
        let to = Bounds::new(from.origin + point(px(28.), px(28.)), from.size);
        assert_eq!(rec(&b.0).bounds, to);
        assert_eq!(bounds_of(cx, b.1), to);
    }

    /// A sur son seul espace : A passe à l'état vide, « Choisir un espace ».
    #[gpui::test]
    fn move_space_without_history_leaves_empty(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        let only = shown(cx, &a).unwrap();
        let id = only.clone();
        in_win(cx, &a, move |s, w, cx| {
            s.move_space_to_new_window(&id, w, cx)
        });
        let b = moved_win(cx, &link);
        cx.run_until_parked();
        assert_eq!(shown(cx, &a), None);
        assert_eq!(shown(cx, &b), Some(only));
        let mut vcx = frame(cx, a.1);
        assert!(
            vcx.debug_bounds("choose-space").is_some(),
            "Choisir un espace"
        );
    }

    /// Après le déplacement, « suivant » dans A ne fait rien (`api` est dans B) ; B fermée,
    /// « suivant » ramène `api` dans A.
    #[gpui::test]
    fn moved_space_forward_skipped_then_back(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        show(cx, &a, "api");
        in_win(cx, &a, |s, w, cx| s.move_space_to_new_window("api", w, cx));
        let b = moved_win(cx, &link);
        cx.run_until_parked();
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        in_win(cx, &a, |s, w, cx| s.history_step(false, w, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"), "api sauté");
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
        cx.update(|cx| b.1.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(wins(cx, &link).len(), 1);
        in_win(cx, &a, |s, w, cx| s.history_step(false, w, cx));
        cx.run_until_parked();
        assert_eq!(
            shown(cx, &a).as_deref(),
            Some("api"),
            "api gardé, jamais jeté"
        );
    }

    /// Le déplacement lâche la zone de `api` dans A (affichée) avant que B ne monte la sienne, et
    /// le flux de A se détache (ordre avec l'attache de B libre, décision de la revue T2) ; jamais
    /// deux vues sur `a1`.
    #[gpui::test]
    fn moved_space_detached_before_attach(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        show(cx, &a, "api");
        until(cx, "vues de api", |cx| views(cx, &a, "ws:api") == Some(1));
        settled(cx, &link);
        let detached = fake.asked("TerminalDetach");
        let (gone, alone) = in_win(cx, &a, move |s, w, cx| {
            s.move_space_to_new_window("api", w, cx);
            // Dans la même mise à jour : B n'est pas encore montée, A n'a plus de zone `api`.
            let gone = !s.areas.contains_key("ws:api");
            let alone = Link::global(cx).unwrap().read(cx).shells().len() == 1;
            (gone, alone)
        });
        assert!(gone, "zone de api partie de A");
        assert!(alone, "B pas encore ouverte");
        let b = moved_win(cx, &link);
        until(cx, "vues de api dans B", |cx| {
            views(cx, &b, "ws:api") == Some(1)
        });
        until(cx, "détaché", |_| fake.asked("TerminalDetach") > detached);
        assert_eq!(views(cx, &a, "ws:api"), None, "une seule vue sur a1");
    }

    /// A sur « Hors projet », focus dans la zone : la commande ouvre B sur `""`.
    #[gpui::test]
    fn move_out_of_project_by_command(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "");
        assert_eq!(shown(cx, &a).as_deref(), Some(""));
        move_by_command(cx, &a);
        let b = moved_win(cx, &link);
        cx.run_until_parked();
        assert_eq!(shown(cx, &b).as_deref(), Some(""));
        assert_ne!(shown(cx, &a).as_deref(), Some(""));
    }

    /// A sur `lab`, focus dans la barre sur la ligne « Hors projet » : la commande ouvre B sur `""`,
    /// A garde `lab` (jamais l'espace affiché à la place de la ligne choisie).
    #[gpui::test]
    fn move_selected_out_of_project_row(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let mut vcx = frame(cx, a.1);
        let sidebar = a.2.read_with(&vcx, |s, _| s.sidebar.clone());
        vcx.update(|window, cx| {
            sidebar.update(cx, |v, cx| {
                v.selected = Some("out".into());
                window.focus(v.focus_handle(), cx);
            })
        });
        vcx.dispatch_action(crate::commands::MoveSpaceToNewWindow);
        cx.run_until_parked();
        let b = moved_win(cx, &link);
        cx.run_until_parked();
        assert_eq!(shown(cx, &b).as_deref(), Some(""));
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
    }

    /// Barre focalisée sur la carte d'un espace disparu : la commande ne fait rien, comme le menu
    /// qui cache l'entrée (`window_items`).
    #[gpui::test]
    fn move_selected_gone_space_does_nothing(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let mut vcx = frame(cx, a.1);
        let sidebar = a.2.read_with(&vcx, |s, _| s.sidebar.clone());
        vcx.update(|window, cx| {
            sidebar.update(cx, |v, cx| {
                v.selected = Some("ws:gone".into());
                window.focus(v.focus_handle(), cx);
            })
        });
        vcx.dispatch_action(crate::commands::MoveSpaceToNewWindow);
        cx.run_until_parked();
        assert_eq!(wins(cx, &link).len(), 1);
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
    }

    /// A montre `lab` et garde `api` chaud ; « Ouvrir dans une nouvelle fenêtre » sur `api` : A lâche
    /// sa zone dans la même mise à jour (pas seulement quand B la réclame), garde `lab`, et B est
    /// seule à montrer `a1`.
    #[gpui::test]
    fn move_warm_space_not_shown(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "api");
        until(cx, "vues de api", |cx| views(cx, &a, "ws:api") == Some(1));
        show(cx, &a, "lab");
        assert_eq!(views(cx, &a, "ws:api"), Some(1), "api gardé chaud");
        let gone = in_win(cx, &a, |s, w, cx| {
            s.move_space_to_new_window("api", w, cx);
            !s.areas.contains_key("ws:api")
        });
        assert!(gone, "zone de api lâchée par le déplacement");
        let b = moved_win(cx, &link);
        until(cx, "vues de api dans B", |cx| {
            views(cx, &b, "ws:api") == Some(1)
        });
        assert_eq!(views(cx, &a, "ws:api"), None, "A n'a plus api");
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
    }

    /// « Afficher la fenêtre » choisie au clavier dans le menu de `api` (montré par B) : B passe
    /// devant, A garde `lab`.
    #[gpui::test]
    fn show_window_entry_activates_other(cx: &mut TestAppContext) {
        use crate::sidebar::menu::MenuItem::ShowWindow;
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        let items = in_win(cx, &a, |s, w, cx| {
            s.sidebar
                .update(cx, |v, cx| v.menu_items("ws:api".into(), w, cx))
        });
        let at = items.iter().position(|i| *i == ShowWindow).unwrap();
        let activated = ACTIVATED.with(|n| n.get());
        let mut vcx = frame(cx, a.1);
        for _ in 0..at {
            vcx.simulate_keystrokes("down");
        }
        vcx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(ACTIVATED.with(|n| n.get()), activated + 1);
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
    }

    /// Démon sans `layout.tabs.v1` : refusé, A garde son espace, aucune fenêtre.
    #[gpui::test]
    fn old_daemon_refuses_move(cx: &mut TestAppContext) {
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_NAMED,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
        ];
        let fake = Fake::with(cx, &caps, &[], Vec::new());
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        let before = shown(cx, &a);
        let id = before.clone().unwrap();
        in_win(cx, &a, move |s, w, cx| {
            s.move_space_to_new_window(&id, w, cx)
        });
        cx.run_until_parked();
        assert_eq!(wins(cx, &link).len(), 1);
        assert_eq!(shown(cx, &a), before);
    }

    /// Menu de carte dans A (sur `lab`), B sur `api` : `api` offre « Afficher la fenêtre », `lab`
    /// (ici) et `w2` (nulle part) « Ouvrir dans une nouvelle fenêtre ».
    #[gpui::test]
    fn card_menu_window_entries(cx: &mut TestAppContext) {
        use crate::sidebar::menu::MenuItem::{MoveToNewWindow, ShowWindow};
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        for (id, want) in [
            ("api", ShowWindow),
            ("lab", MoveToNewWindow),
            ("w2", MoveToNewWindow),
        ] {
            let key = format!("ws:{id}");
            let items = in_win(cx, &a, move |s, w, cx| {
                s.sidebar.update(cx, |v, cx| v.menu_items(key, w, cx))
            });
            let window: Vec<_> = items
                .into_iter()
                .filter(|i| matches!(i, MoveToNewWindow | ShowWindow))
                .collect();
            assert_eq!(window, [want], "{id}");
        }
    }

    // --- Tâche 4 : fenêtres d'onglets ---

    use crate::tab_area::TabArea;
    use crate::tab_bar::{Item, MenuLevel};

    /// `lab` : `t-l1` (actif), `t-l2`, `t-l3` ; `api` : `t-a1`. `extra` : clés ajoutées à `t-l2`.
    fn tabs_fake(cx: &mut TestAppContext, l2: &str, windows: Option<&str>) -> Fake {
        tabs_fake_with(cx, &crate::daemon_link::tests::J5, l2, windows)
    }

    /// `tabs_fake`, capacités `caps`.
    fn tabs_fake_with(
        cx: &mut TestAppContext,
        caps: &[&str],
        l2: &str,
        windows: Option<&str>,
    ) -> Fake {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-l2"{l2},"tree":{{"terminal":"l2","active":true}}}},
            {{"id":"t-l3","tree":{{"terminal":"l3","active":true}}}}],"active":"t-l1"}}"#
        );
        let api = tabs_json(&["a1"]);
        let mut docs = vec![("ws:lab", lab.as_str()), ("ws:api", api.as_str())];
        if let Some(w) = windows {
            docs.push(("ui.windows", w));
        }
        Fake::with(
            cx,
            caps,
            &docs,
            vec![
                in_space("l1", "lab"),
                in_space("l2", "lab"),
                in_space("l3", "lab"),
                in_space("a1", "api"),
            ],
        )
    }

    /// Fenêtre complète `a` sur `lab`, branchée et posée.
    fn on_lab(cx: &mut TestAppContext, fake: &Fake) -> (Entity<Link>, Win) {
        let link = launched(cx, fake);
        cx.update(install);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        until(cx, "lab chargé", |cx| {
            area_of(cx, &a)
                .is_some_and(|ar| ar.read_with(cx, |ar, cx| ar.tab_ids_in_scope(cx).len() >= 3))
        });
        settled(cx, &link);
        (link, a)
    }

    fn area_of(cx: &mut TestAppContext, win: &Win) -> Option<Entity<TabArea>> {
        win.2.read_with(cx, |s, _| s.workspace.clone())
    }

    fn lab_doc(cx: &mut TestAppContext, link: &Entity<Link>) -> Entity<crate::space_doc::SpaceDoc> {
        cx.update(|cx| {
            let _ = link;
            space_doc("lab", cx).unwrap()
        })
    }

    /// Onglets de la zone de `win`, dans sa portée.
    fn in_scope(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
        let area = area_of(cx, win).unwrap();
        area.read_with(cx, |a, cx| a.tab_ids_in_scope(cx))
    }

    fn shown_tab(cx: &mut TestAppContext, win: &Win) -> Option<String> {
        let area = area_of(cx, win).unwrap();
        area.read_with(cx, |a, cx| a.shown_id(cx))
    }

    fn active(cx: &mut TestAppContext, link: &Entity<Link>) -> Option<String> {
        let doc = lab_doc(cx, link);
        doc.read_with(cx, |d, _| d.doc.as_ref().unwrap().active.clone())
    }

    /// `tab` de `lab` dans une fenêtre d'onglets neuve, attendue.
    fn to_new_window(cx: &mut TestAppContext, link: &Entity<Link>, tab: &str) -> Win {
        let before = wins(cx, link).len();
        let tab = tab.to_owned();
        cx.update(|cx| open_tab_window("lab", &tab, None, None, cx))
            .detach();
        until(cx, "fenêtre d'onglets", |cx| {
            wins(cx, link).len() == before + 1
        });
        let w = wins(cx, link).pop().unwrap();
        until(cx, "zone montée", |cx| area_of(cx, &w).is_some());
        cx.run_until_parked();
        w
    }

    fn lab_written(fake: &Fake) -> nyris_runtime::tabs::Doc {
        let json = fake.docs.lock().unwrap()["ws:lab"].0.clone();
        nyris_runtime::tabs::parse_doc(&json).unwrap().unwrap()
    }

    /// Menu de B → « Déplacer vers une nouvelle fenêtre » : une fenêtre de plus, une écriture de
    /// `lab` où B porte la clé, aucun terminal créé ni tué, B dans une puce de la complète.
    #[gpui::test]
    fn menu_moves_tab_to_new_window(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let area = area_of(cx, &a).unwrap();
        let items = area.read_with(cx, |ar, cx| ar.menu_items("t-l2", &MenuLevel::Root, cx));
        assert!(items.unwrap().contains(&Item::MoveToNewWindow));
        let (sets, created, killed) = (
            fake.asked("LayoutSet:ws:lab"),
            fake.asked("TerminalCreate"),
            fake.asked("TerminalKill"),
        );
        let windows = cx.windows().len();
        area.update(cx, |ar, cx| ar.move_to_new_window("t-l2".into(), cx));
        let b = {
            until(cx, "fenêtre d'onglets", |cx| wins(cx, &link).len() == 2);
            wins(cx, &link).pop().unwrap()
        };
        settled(cx, &link);
        assert_eq!(cx.windows().len(), windows + 1);
        assert_eq!(fake.asked("LayoutSet:ws:lab"), sets + 1, "une écriture");
        let written = lab_written(&fake);
        assert_eq!(
            written.tab("t-l2").unwrap().window.as_deref(),
            Some(b.0.as_str())
        );
        assert_eq!(written.active.as_deref(), Some("t-l1"));
        assert_eq!(fake.asked("TerminalCreate"), created);
        assert_eq!(fake.asked("TerminalKill"), killed);
        assert_eq!(in_scope(cx, &a), ["t-l1", "t-l3"]);
        assert_eq!(in_scope(cx, &b), ["t-l2"]);
        let mut vcx = frame(cx, a.1);
        assert!(vcx.debug_bounds("tab-chip-0").is_some(), "puce de B");
    }

    /// Ouvrir la fenêtre d'onglets ne relit pas `lab` (montré par la complète).
    #[gpui::test]
    fn tab_window_open_sends_no_layout_get(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, _a) = on_lab(cx, &fake);
        let gets = fake.asked("LayoutGet:ws:lab");
        to_new_window(cx, &link, "t-l2");
        settled(cx, &link);
        assert_eq!(fake.asked("LayoutGet:ws:lab"), gets);
    }

    /// B montré puis caché (chaud) dans la complète, puis déplacé : ses vues et son entrée cachée
    /// quittent la complète avant le montage de la fenêtre d'onglets ; un `TerminalDetach` suit.
    #[gpui::test]
    fn warm_tab_moved_away_detached_first(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let area = area_of(cx, &a).unwrap();
        in_win(cx, &a, |s, w, cx| {
            let ar = s.workspace.clone().unwrap();
            ar.update(cx, |ar, cx| {
                ar.activate("t-l2".into(), w, cx);
            });
        });
        cx.run_until_parked();
        in_win(cx, &a, |s, w, cx| {
            let ar = s.workspace.clone().unwrap();
            ar.update(cx, |ar, cx| ar.activate("t-l1".into(), w, cx));
        });
        cx.run_until_parked();
        assert!(
            area.read_with(cx, |ar, _| ar.hidden.contains_key("t-l2")),
            "chaud"
        );
        settled(cx, &link);
        let detached = fake.asked("TerminalDetach");
        let (gone, alone) = in_win(cx, &a, |s, _, cx| {
            let ar = s.workspace.clone().unwrap();
            ar.update(cx, |ar, cx| ar.move_to_new_window("t-l2".into(), cx));
            let ar = ar.read(cx);
            let gone = !ar.views.contains_key("l2") && !ar.hidden.contains_key("t-l2");
            (gone, Link::global(cx).unwrap().read(cx).shells().len() == 1)
        });
        // Observateurs passés (fin de la mise à jour), tâches pas encore lancées.
        let gone = gone
            || cx.update(|cx| {
                let ar = area.read(cx);
                !ar.views.contains_key("l2") && !ar.hidden.contains_key("t-l2")
            });
        assert!(gone, "lâché avant le montage");
        assert!(alone, "fenêtre d'onglets pas encore montée");
        assert_eq!(wins(cx, &link).len(), 1, "toujours pas montée");
        let b = {
            until(cx, "fenêtre d'onglets", |cx| wins(cx, &link).len() == 2);
            wins(cx, &link).pop().unwrap()
        };
        until(cx, "vue de B", |cx| views(cx, &b, "ws:lab") == Some(1));
        until(cx, "détaché", |_| fake.asked("TerminalDetach") > detached);
        assert!(!area.read_with(cx, |ar, _| ar.hidden.contains_key("t-l2")));
    }

    /// Restauration : `ui.windows` tient une complète sur `lab` et une fenêtre d'onglets sur B.
    /// B n'est jamais attaché dans la complète : un attachement par onglet montré, aucun détachement.
    #[gpui::test]
    fn restored_tab_window_never_attached_in_full(cx: &mut TestAppContext) {
        const DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"lab",
            "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"}]}"#;
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(DOC));
        // `active` sur B (écrit par un autre client) : la complète ne le montre pas pour autant.
        {
            let mut docs = fake.docs.lock().unwrap();
            let lab = &mut docs.get_mut("ws:lab").unwrap().0;
            *lab = lab.replace(r#""active":"t-l1""#, r#""active":"t-l2""#);
        }
        let link = launched(cx, &fake);
        until(cx, "deux fenêtres", |cx| wins(cx, &link).len() == 2);
        let ws = wins(cx, &link);
        until(cx, "vues", |cx| {
            views(cx, &ws[0], "ws:lab") == Some(1) && views(cx, &ws[1], "ws:lab") == Some(1)
        });
        settled(cx, &link);
        assert_eq!(in_scope(cx, &ws[0]), ["t-l1", "t-l3"]);
        assert_eq!(in_scope(cx, &ws[1]), ["t-l2"]);
        assert_eq!(fake.asked("TerminalAttach"), 2);
        assert_eq!(fake.asked("TerminalDetach"), 0);
    }

    /// Clic dans le panneau de B, dans la fenêtre d'onglets : la complète garde A.
    #[gpui::test]
    fn click_pane_in_tab_window_keeps_full_active(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        to_new_window(cx, &link, "t-l2");
        let doc = lab_doc(cx, &link);
        doc.update(cx, |d, cx| d.activate_pane("l2", cx));
        cx.run_until_parked();
        assert_eq!(active(cx, &link).as_deref(), Some("t-l1"));
        assert_eq!(shown_tab(cx, &a).as_deref(), Some("t-l1"));
    }

    /// « Fermer les autres » dans la fenêtre d'onglets : les onglets de la complète restent.
    #[gpui::test]
    fn close_others_in_tab_window_stays_in_scope(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        // Les onglets visés (la fermeture elle-même attend la sonde des programmes en cours).
        let area = area_of(cx, &b).unwrap();
        let others = area.read_with(cx, |ar, cx| {
            ar.tab_ids(cx, |ix, t, at| ix != at && !t.pinned, "t-l2")
        });
        assert!(others.is_empty(), "{others:?}");
        let full = area_of(cx, &a).unwrap();
        let others = full.read_with(cx, |ar, cx| {
            ar.tab_ids(cx, |ix, t, at| ix != at && !t.pinned, "t-l1")
        });
        assert_eq!(others, ["t-l3"]);
    }

    /// `GoToTab2` dans la fenêtre d'onglets : son deuxième onglet ; la complète inchangée.
    #[gpui::test]
    fn go_to_tab_counts_window_order(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let doc = lab_doc(cx, &link);
        let id = b.0.clone();
        doc.update(cx, |d, cx| d.set_window("t-l3", Some(&id), cx));
        cx.run_until_parked();
        assert_eq!(in_scope(cx, &b), ["t-l2", "t-l3"]);
        in_win(cx, &b, |s, w, cx| {
            let ar = s.workspace.clone().unwrap();
            ar.update(cx, |ar, cx| ar.go_to_tab(1, w, cx));
        });
        cx.run_until_parked();
        assert_eq!(shown_tab(cx, &b).as_deref(), Some("t-l2"));
        assert_eq!(shown_tab(cx, &a).as_deref(), Some("t-l1"));
        assert_eq!(active(cx, &link).as_deref(), Some("t-l1"));
    }

    /// Fenêtre d'onglets fermée : B revient dans la complète, sans écriture de `lab` ;
    /// `ui.windows` ne la garde pas.
    #[gpui::test]
    fn closing_tab_window_returns_tabs_without_write(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        settled(cx, &link);
        let sets_lab = fake.asked("LayoutSet:ws:lab");
        cx.update(|cx| b.1.update(cx, |_, window, _| window.remove_window()))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(in_scope(cx, &a), ["t-l1", "t-l2", "t-l3"]);
        let written = sets(&fake);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "ui.windows écrit", |_| sets(&fake) > written);
        settled(cx, &link);
        assert!(stored(&fake).windows.iter().all(|r| r.id != b.0));
        assert_eq!(fake.asked("LayoutSet:ws:lab"), sets_lab, "lab non écrit");
    }

    /// « Revenir à la fenêtre principale » : clé retirée, B actif de la complète ; la fenêtre
    /// d'onglets vidée se ferme.
    #[gpui::test]
    fn return_to_main_removes_key(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let area = area_of(cx, &b).unwrap();
        let items = area.read_with(cx, |ar, cx| ar.menu_items("t-l2", &MenuLevel::Root, cx));
        assert!(items.unwrap().contains(&Item::ReturnToMain));
        area.update(cx, |ar, cx| ar.return_to_main(cx));
        until(cx, "fenêtre d'onglets fermée", |cx| {
            wins(cx, &link).len() == 1
        });
        settled(cx, &link);
        assert_eq!(lab_written(&fake).tab("t-l2").unwrap().window, None);
        assert_eq!(active(cx, &link).as_deref(), Some("t-l2"));
        assert_eq!(shown_tab(cx, &a).as_deref(), Some("t-l2"));
    }

    /// Deux fenêtres d'onglets : « Déplacer vers la fenêtre › » de B liste la principale et
    /// l'autre, pas la sienne.
    #[gpui::test]
    fn move_to_other_window_level(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, _a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let c = to_new_window(cx, &link, "t-l3");
        let area = area_of(cx, &b).unwrap();
        let items = area
            .read_with(cx, |ar, cx| ar.menu_items("t-l2", &MenuLevel::Windows, cx))
            .unwrap();
        let ids: Vec<&str> = items
            .iter()
            .map(|i| match i {
                Item::ToWindow(id, _) => id.as_str(),
                _ => panic!("autre entrée"),
            })
            .collect();
        assert_eq!(ids, ["", c.0.as_str()]);
    }

    /// « Déplacer vers la fenêtre › » d'un onglet non actif vers une fenêtre d'onglets : **une**
    /// écriture de `lab`, même après le délai d'une activation retenue (`mru` touché par
    /// `set_window`, pas par une retenue de `reveal`).
    #[gpui::test]
    fn move_to_tab_window_writes_once(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY + WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let sets = fake.asked("LayoutSet:ws:lab");
        let area = area_of(cx, &a).unwrap();
        let to = b.0.clone();
        area.update(cx, |ar, cx| ar.move_to_window("t-l2".into(), to, cx));
        until(cx, "B passé", |cx| in_scope(cx, &b) == ["t-l2", "t-l3"]);
        cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY + WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(fake.asked("LayoutSet:ws:lab"), sets + 1, "une écriture");
        assert_eq!(shown_tab(cx, &b).as_deref(), Some("t-l2"));
        assert_eq!(
            lab_written(&fake).mru.last().map(String::as_str),
            Some("t-l2")
        );
    }

    // --- Fusion des voies A et B : titre d'une fenêtre d'onglets ---

    /// Titre système de `win`, sans la forcer à se repeindre.
    fn title_of(cx: &mut TestAppContext, win: &Win) -> String {
        cx.run_until_parked();
        VisualTestContext::from_window(win.1, cx)
            .window_title()
            .unwrap_or_default()
    }

    /// Titre attendu de la fenêtre d'onglets `win` sur `lab`, qui montre `tab`.
    fn tab_window_title(cx: &mut TestAppContext, win: &Win, tab: &str) -> String {
        let area = area_of(cx, win).unwrap();
        let tab = area.read_with(cx, |a, cx| a.tab_title(tab, cx));
        let space = win.2.read_with(cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot().unwrap();
            let lab = snap.workspaces.iter().find(|w| w.id == "lab").unwrap();
            crate::sidebar::plan::label(lab)
        });
        title::window_title(WinKind::Tabs, Some(&space), Some(&tab), title::Marker::None)
    }

    /// Sonnerie sur le terminal `id`.
    fn bell(cx: &mut TestAppContext, link: &Entity<Link>, id: &str) {
        let bell = nyris_protocol::v1::Event {
            kind: Some(nyris_protocol::v1::event::Kind::TerminalBell(
                nyris_protocol::v1::TerminalBell {
                    terminal_id: id.into(),
                },
            )),
        };
        lab_doc(cx, link).update(cx, |d, cx| {
            d.on_event(&bell, cx);
        });
    }

    /// Le « ● » d'un onglet non lu ne marque que la fenêtre qui le tient (`SpaceDoc::tabs_in`) :
    /// onglet caché de la complète, puis onglet caché de la fenêtre d'onglets.
    #[gpui::test]
    fn unread_tab_marks_only_its_window_title(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        // Aucun espace non lu (`w2` l'est dans la fixture) : seul l'onglet allume le « ● ».
        let projects = a.2.read_with(cx, |s, _| s.projects.clone());
        let mut snap = crate::sidebar::plan::fixture();
        for w in &mut snap.workspaces {
            w.unread = false;
        }
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        let b = to_new_window(cx, &link, "t-l3");
        // t-l2, caché dans la complète.
        bell(cx, &link, "l2");
        until(cx, "« ● » de la complète", |cx| {
            title_of(cx, &a).starts_with(title::ATTENTION)
        });
        assert!(
            !title_of(cx, &b).starts_with(title::ATTENTION),
            "B : {}",
            title_of(cx, &b)
        );
        in_win(cx, &a, |s, w, cx| {
            let area = s.workspace.clone().unwrap();
            area.update(cx, |area, cx| area.activate("t-l2".into(), w, cx));
        });
        until(cx, "complète lue", |cx| {
            !title_of(cx, &a).starts_with(title::ATTENTION)
        });
        // t-l1 passe dans B, qui le montre : t-l3 y est caché.
        let to = b.0.clone();
        area_of(cx, &a)
            .unwrap()
            .update(cx, |ar, cx| ar.move_to_window("t-l1".into(), to, cx));
        until(cx, "t-l1 dans B", |cx| {
            shown_tab(cx, &b).as_deref() == Some("t-l1")
        });
        bell(cx, &link, "l3");
        until(cx, "« ● » de B", |cx| {
            title_of(cx, &b).starts_with(title::ATTENTION)
        });
        assert!(
            !title_of(cx, &a).starts_with(title::ATTENTION),
            "A : {}",
            title_of(cx, &a)
        );
    }

    /// Une fenêtre d'onglets nomme l'onglet qu'elle montre (`TabArea::shown_id`), pas l'actif de
    /// la complète, et le suit. Jamais de « ● » d'espace (`w2`, non lu dans la fixture, n'est
    /// montré nulle part) : seule la complète le porte.
    #[gpui::test]
    fn tab_window_title_names_its_shown_tab(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        let want = tab_window_title(cx, &b, "t-l3");
        until(cx, "titre de B", |cx| title_of(cx, &b).ends_with(&want));
        assert_eq!(title_of(cx, &b), want, "pas de « ● » d'espace");
        let to = b.0.clone();
        area_of(cx, &a)
            .unwrap()
            .update(cx, |ar, cx| ar.move_to_window("t-l2".into(), to, cx));
        until(cx, "t-l2 dans B", |cx| {
            shown_tab(cx, &b).as_deref() == Some("t-l2")
        });
        let want = tab_window_title(cx, &b, "t-l2");
        until(cx, "titre suivi", |cx| title_of(cx, &b).ends_with(&want));
        assert_eq!(title_of(cx, &b), want);
    }

    /// Instantané de la fixture où seul `unread` est non lu.
    fn only_unread(cx: &mut TestAppContext, win: &Win, unread: &str) {
        let projects = win.2.read_with(cx, |s, _| s.projects.clone());
        let mut snap = crate::sidebar::plan::fixture();
        for w in &mut snap.workspaces {
            w.unread = w.id == unread;
        }
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
    }

    /// I2 (fusion) : `lab` non lu, tenu seulement par la fenêtre d'onglets B (t-l3), la complète A
    /// sur `api` : A porte le « ● » (B ne montre pas `lab`, seulement ses onglets) ; B, jamais.
    #[gpui::test]
    fn unread_space_held_by_tab_window_marks_full_title(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        show(cx, &a, "api");
        only_unread(cx, &a, "lab");
        until(cx, "« ● » de A", |cx| {
            title_of(cx, &a).starts_with(title::ATTENTION)
        });
        assert!(
            !title_of(cx, &b).starts_with(title::ATTENTION),
            "B : {}",
            title_of(cx, &b)
        );
    }

    /// `MoveSpaceToNewWindow` lancée dans `win`, focus sur sa racine.
    fn move_from(cx: &mut TestAppContext, win: &Win) {
        frame(cx, win.1);
        in_win(cx, win, |s, w, cx| {
            w.focus(&s.focus_handle.clone(), cx);
            w.dispatch_action(Box::new(crate::commands::MoveSpaceToNewWindow), cx);
        });
        cx.run_until_parked();
    }

    /// La fenêtre complète ouverte en dernier, sa zone montée.
    fn last_full(cx: &mut TestAppContext, link: &Entity<Link>, count: usize) -> Win {
        until(cx, "fenêtre complète de plus", |cx| {
            wins(cx, link).len() == count
        });
        let c = wins(cx, link).pop().unwrap();
        assert_eq!(c.2.read_with(cx, |s, _| s.kind), WinKind::Full);
        until(cx, "zone montée", |cx| area_of(cx, &c).is_some());
        cx.run_until_parked();
        c
    }

    /// I1 : depuis la fenêtre d'onglets B, aucune complète sur `lab` (A sur `api`) : une seule
    /// complète neuve, sur `lab`, avec ses onglets ; A garde `api`.
    #[gpui::test]
    fn move_space_from_tab_window_without_full_opens_one(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        show(cx, &a, "api");
        settled(cx, &link);
        move_from(cx, &b);
        let c = last_full(cx, &link, 3);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        settled(cx, &link);
        assert_eq!(wins(cx, &link).len(), 3, "une seule fenêtre de plus");
        assert_eq!(cx.windows().len(), 3);
        assert_eq!(shown(cx, &c).as_deref(), Some("lab"));
        assert_eq!(in_scope(cx, &c), ["t-l1", "t-l2"]);
        assert_eq!(shown(cx, &a).as_deref(), Some("api"));
        assert_eq!(in_scope(cx, &b), ["t-l3"]);
    }

    /// Depuis la fenêtre d'onglets B, la complète A sur `lab` avec sa barre focalisée sur `api` :
    /// c'est `lab`, l'espace de B, qui part dans une nouvelle fenêtre, pas la ligne de A.
    #[gpui::test]
    fn move_space_from_tab_window_targets_its_space(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        let mut vcx = frame(cx, a.1);
        let sidebar = a.2.read_with(&vcx, |s, _| s.sidebar.clone());
        vcx.update(|window, cx| {
            sidebar.update(cx, |v, cx| {
                v.selected = Some("ws:api".into());
                window.focus(v.focus_handle(), cx);
            })
        });
        move_from(cx, &b);
        let c = last_full(cx, &link, 3);
        assert_eq!(shown(cx, &c).as_deref(), Some("lab"));
        assert_ne!(shown(cx, &a).as_deref(), Some("lab"), "A a lâché lab");
        assert_eq!(in_scope(cx, &b), ["t-l3"]);
    }

    /// `move_space_to_new_window` appelé dans la fenêtre d'onglets B sur son propre espace (palette
    /// « Ouvrir dans une nouvelle fenêtre… ») : B garde sa zone et t-l3 (jamais d'écran vide), c'est
    /// la complète A qui lâche `lab`, une complète neuve le montre.
    #[gpui::test]
    fn move_own_space_by_call_keeps_tab_window(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        frame(cx, b.1);
        in_win(cx, &b, |s, w, cx| s.move_space_to_new_window("lab", w, cx));
        cx.run_until_parked();
        let c = last_full(cx, &link, 3);
        assert_eq!(shown(cx, &c).as_deref(), Some("lab"));
        assert_ne!(shown(cx, &a).as_deref(), Some("lab"), "A a lâché lab");
        assert!(area_of(cx, &b).is_some(), "B garde sa zone");
        assert_eq!(in_scope(cx, &b), ["t-l3"]);
    }

    /// N4 : « Copier le chemin » depuis la fenêtre d'onglets B, la complète A sur `lab` avec sa barre
    /// focalisée sur `api` : le chemin de `lab`, l'espace de B, pas celui de la ligne de A.
    #[gpui::test]
    fn card_action_from_tab_window_targets_its_space(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        let mut vcx = frame(cx, a.1);
        let sidebar = a.2.read_with(&vcx, |s, _| s.sidebar.clone());
        vcx.update(|window, cx| {
            sidebar.update(cx, |v, cx| {
                v.selected = Some("ws:api".into());
                window.focus(v.focus_handle(), cx);
            })
        });
        frame(cx, b.1);
        in_win(cx, &b, |s, w, cx| {
            w.focus(&s.focus_handle.clone(), cx);
            w.dispatch_action(Box::new(crate::commands::CopyWorkspacePath), cx);
        });
        cx.run_until_parked();
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("/r/lab"));
    }

    /// Complète A sur `lab`, barre focalisée sur la ligne `api` ; fenêtre d'onglets B sur t-l3, focus
    /// à sa racine (`fake` : `tabs_fake`).
    fn row_on_api(
        cx: &mut TestAppContext,
        fake: &Fake,
    ) -> (Win, Win, Entity<crate::sidebar::view::SidebarView>) {
        let (link, a) = on_lab(cx, fake);
        let b = to_new_window(cx, &link, "t-l3");
        let mut vcx = frame(cx, a.1);
        let sidebar = a.2.read_with(&vcx, |s, _| s.sidebar.clone());
        vcx.update(|window, cx| {
            sidebar.update(cx, |v, cx| {
                v.selected = Some("ws:api".into());
                window.focus(v.focus_handle(), cx);
            })
        });
        frame(cx, b.1);
        in_win(cx, &b, |s, w, cx| w.focus(&s.focus_handle.clone(), cx));
        (a, b, sidebar)
    }

    /// J5d T12 tour 1 : « Ouvrir Revue » (palette, « Affichage › Revue ») depuis la fenêtre d'onglets ouvre
    /// « Revue » dans la fenêtre complète de l'espace, jamais « Démon déconnecté ».
    #[gpui::test]
    fn show_review_from_tab_window_opens_full(cx: &mut TestAppContext) {
        let mut caps = crate::daemon_link::tests::J5.to_vec();
        caps.push(nyris_protocol::CAP_FORGE);
        let fake = tabs_fake_with(cx, &caps, "", None);
        let (a, b, _) = row_on_api(cx, &fake);
        in_win(cx, &b, |_, w, cx| {
            w.dispatch_action(Box::new(crate::commands::ShowReview), cx)
        });
        cx.run_until_parked();
        let bar = a.2.read_with(cx, |s, _| s.right_bar.clone()).unwrap();
        let shown = bar.read_with(cx, |b, cx| (b.open, b.current(cx)));
        assert_eq!(shown, (true, crate::right_bar::Panel::Review));
    }

    /// M2 : une action transmise depuis la fenêtre d'onglets vise l'espace de B, mais la ligne
    /// choisie dans la barre de la complète reste `api` après coup.
    #[gpui::test]
    fn forwarded_action_keeps_full_window_row(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (_, b, sidebar) = row_on_api(cx, &fake);
        in_win(cx, &b, |_, w, cx| {
            w.dispatch_action(Box::new(crate::commands::CopyWorkspacePath), cx)
        });
        cx.run_until_parked();
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("/r/lab"), "l'espace de B visé");
        let row = sidebar.read_with(cx, |v, _| v.selected.clone());
        assert_eq!(row.as_deref(), Some("ws:api"), "ligne de A gardée");
    }

    /// Renommer depuis la fenêtre d'onglets : le champ s'ouvre sur `lab` dans la barre de A, et la
    /// ligne choisie le suit (sinon l'anneau resterait sur `api`, le champ sur `lab`).
    #[gpui::test]
    fn forwarded_rename_selects_the_edited_row(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (_, b, sidebar) = row_on_api(cx, &fake);
        in_win(cx, &b, |_, w, cx| {
            w.dispatch_action(Box::new(crate::commands::RenameWorkspace), cx)
        });
        cx.run_until_parked();
        let text = sidebar.read_with(cx, |v, cx| v.editing_text(cx));
        assert_eq!(text.as_deref(), Some("lab"), "champ ouvert sur lab");
        let row = sidebar.read_with(cx, |v, _| v.selected.clone());
        assert_eq!(row.as_deref(), Some("ws:lab"), "ligne du champ");
    }

    /// Renommage ouvert sur `api` dans A, action transmise depuis B (`lab`) : la ligne de A revient
    /// sur `api`, le champ y reste, et une suppression dans A vise `api`, pas `lab`.
    #[gpui::test]
    fn forwarded_action_with_rename_elsewhere_restores_row(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (a, b, sidebar) = row_on_api(cx, &fake);
        let mut vcx = frame(cx, a.1);
        vcx.dispatch_action(crate::commands::RenameWorkspace);
        let text = sidebar.read_with(cx, |v, cx| v.editing_text(cx));
        assert_eq!(text.as_deref(), Some("api"), "champ ouvert sur api");
        in_win(cx, &b, |_, w, cx| {
            w.dispatch_action(Box::new(crate::commands::CopyWorkspacePath), cx)
        });
        cx.run_until_parked();
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("/r/lab"), "l'espace de B visé");
        let row = sidebar.read_with(cx, |v, _| v.selected.clone());
        assert_eq!(row.as_deref(), Some("ws:api"), "ligne de A rendue");
        let text = sidebar.read_with(cx, |v, cx| v.editing_text(cx));
        assert_eq!(text.as_deref(), Some("api"), "champ resté sur api");
        let target = in_win(cx, &a, |s, w, cx| {
            crate::sidebar::menu::space(s, w, cx).map(|ws| ws.id)
        });
        assert_eq!(target.as_deref(), Some("api"), "suppression dans A");
    }

    /// M2 : ⌘N depuis la fenêtre d'onglets (sur `lab`) crée dans le projet de `lab`, pas dans celui
    /// de la ligne `api` choisie dans la barre de A ; la ligne reste `api`.
    #[gpui::test]
    fn cmd_n_from_tab_window_uses_its_project(cx: &mut TestAppContext) {
        use crate::sidebar::new_workspace::tests::OPEN;
        let mut caps = crate::daemon_link::tests::J5.to_vec();
        caps.push(nyris_protocol::CAP_WORKTREE);
        let fake = tabs_fake_with(cx, &caps, "", None);
        let (a, b, sidebar) = row_on_api(cx, &fake);
        OPEN.with(|c| c.borrow_mut().take());
        in_win(cx, &b, |_, w, cx| {
            w.dispatch_action(Box::new(crate::commands::NewWorkspace), cx)
        });
        until(cx, "dialogue « Nouvel espace » dans A", |cx| {
            OPEN.with(|c| c.borrow().is_some())
                && cx
                    .update(|cx| a.1.update(cx, |_, w, cx| w.has_active_dialog(cx)))
                    .unwrap()
        });
        let view = OPEN.with(|c| c.borrow().clone()).unwrap();
        assert_eq!(view.read_with(cx, |v, _| v.project_id.clone()), "p-lab");
        let row = sidebar.read_with(cx, |v, _| v.selected.clone());
        assert_eq!(row.as_deref(), Some("ws:api"), "ligne de A gardée");
    }

    /// Déplacer `lab` alors que t-l3 vit dans la fenêtre d'onglets B : la nouvelle complète C montre
    /// t-l1 et t-l2, B garde t-l3, A revient sur `api` ; aucun terminal créé ni tué, chaque fenêtre
    /// montre un onglet.
    #[gpui::test]
    fn move_space_with_tab_window_keeps_its_tabs(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l3");
        // A revient sur `api` (déjà lancé) après le déplacement.
        show(cx, &a, "api");
        until(cx, "vues de api", |cx| views(cx, &a, "ws:api") == Some(1));
        show(cx, &a, "lab");
        settled(cx, &link);
        let (created, killed) = (fake.asked("TerminalCreate"), fake.asked("TerminalKill"));
        move_by_command(cx, &a);
        let c = last_full(cx, &link, 3);
        settled(cx, &link);
        assert_eq!(shown(cx, &c).as_deref(), Some("lab"));
        assert_eq!(in_scope(cx, &c), ["t-l1", "t-l2"]);
        // t-l3 n'est monté qu'une fois : dans B, pas aussi dans C.
        let mounts = |cx: &mut TestAppContext, w: &Win| {
            w.2.read_with(cx, |s, cx| {
                s.areas
                    .get("ws:lab")
                    .is_some_and(|a| a.read(cx).views.contains_key("l3"))
            })
        };
        assert!(!mounts(cx, &c), "t-l3 monté dans C");
        assert!(mounts(cx, &b), "t-l3 monté dans B");
        assert!(shown_tab(cx, &c).is_some(), "C montre un onglet");
        assert_eq!(in_scope(cx, &b), ["t-l3"]);
        assert_eq!(shown_tab(cx, &b).as_deref(), Some("t-l3"));
        assert_eq!(fake.asked("TerminalCreate"), created, "aucun terminal créé");
        assert_eq!(fake.asked("TerminalKill"), killed, "aucun terminal tué");
        assert_eq!(shown(cx, &a).as_deref(), Some("api"));
        assert!(shown_tab(cx, &a).is_some(), "A montre un onglet");
    }

    /// Dernier onglet de la fenêtre d'onglets fermé : la fenêtre se ferme.
    #[gpui::test]
    fn last_tab_leaving_closes_tab_window(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        to_new_window(cx, &link, "t-l2");
        // ⌘W sur le terminal (contexte `Terminal`) : `close_pane`.
        let doc = lab_doc(cx, &link);
        doc.update(cx, |d, cx| d.close_pane("l2", cx));
        until(cx, "fenêtre d'onglets fermée", |cx| {
            wins(cx, &link).len() == 1
        });
        assert_eq!(in_scope(cx, &a), ["t-l1", "t-l3"]);
    }

    /// Clé `window` d'une fenêtre absente : B dans la complète, aucune puce, rien d'écrit.
    #[gpui::test]
    fn stale_window_key_shows_in_full_window_no_write(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, r#","window":"w-absent""#, None);
        let (link, a) = on_lab(cx, &fake);
        settled(cx, &link);
        assert_eq!(in_scope(cx, &a), ["t-l1", "t-l2", "t-l3"]);
        let mut vcx = frame(cx, a.1);
        assert!(vcx.debug_bounds("tab-2").is_some(), "B dans la barre");
        assert!(vcx.debug_bounds("tab-chip-0").is_none());
        assert_eq!(fake.asked("LayoutSet:ws:lab"), 0);
    }

    /// Ctrl-Tab (relâché) depuis la complète vers B, tenu par la fenêtre d'onglets : elle passe
    /// devant et le montre ; la complète garde A.
    #[gpui::test]
    fn ctrl_tab_to_tab_in_tab_window_focuses_it(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, r#""#, None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        // La complète n'a plus que A et C ; C passe dans la fenêtre d'onglets aussi.
        let doc = lab_doc(cx, &link);
        let id = b.0.clone();
        doc.update(cx, |d, cx| d.set_window("t-l3", Some(&id), cx));
        doc.update(cx, |d, cx| {
            d.attach_window(id.clone(), Some("t-l3".into()), cx)
        });
        cx.run_until_parked();
        let activated = ACTIVATED.with(|n| n.get());
        in_win(cx, &a, |s, w, cx| {
            crate::tab_switcher::recent_tab(s, true, w, cx)
        });
        cx.run_until_parked();
        assert!(
            ACTIVATED.with(|n| n.get()) > activated,
            "fenêtre d'onglets devant"
        );
        assert_eq!(active(cx, &link).as_deref(), Some("t-l1"));
        assert_eq!(shown_tab(cx, &a).as_deref(), Some("t-l1"));
    }

    /// Ctrl-Tab dans la fenêtre d'onglets : ses onglets seulement, jamais ceux de la complète.
    #[gpui::test]
    fn ctrl_tab_in_tab_window_lists_only_its_tabs(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let doc = lab_doc(cx, &link);
        let id = b.0.clone();
        doc.update(cx, |d, cx| d.set_window("t-l3", Some(&id), cx));
        cx.run_until_parked();
        let activated = ACTIVATED.with(|n| n.get());
        // Deux onglets : chaque Ctrl-Tab passe à l'autre, jamais à la complète.
        for _ in 0..3 {
            let before = shown_tab(cx, &b).unwrap();
            in_win(cx, &b, |s, w, cx| {
                crate::tab_switcher::recent_tab(s, true, w, cx)
            });
            cx.run_until_parked();
            let shown = shown_tab(cx, &b).unwrap();
            assert!(shown == "t-l2" || shown == "t-l3", "{shown}");
            assert_ne!(shown, before);
            assert_eq!(shown_tab(cx, &a).as_deref(), Some("t-l1"));
            assert_eq!(active(cx, &link).as_deref(), Some("t-l1"));
        }
        assert_eq!(
            ACTIVATED.with(|n| n.get()),
            activated,
            "aucune autre fenêtre devant"
        );
    }

    /// C5 : « Revenir à l'espace précédent » dans la fenêtre d'onglets change l'espace de la
    /// complète, pas le sien ;
    /// `ToggleSidebar` n'y fait rien.
    #[gpui::test]
    fn tab_window_forwards_space_actions(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let forwarded = in_win(cx, &b, |s, w, cx| {
            s.forward_to_full(Box::new(crate::commands::HistoryBack), w, cx)
        });
        assert!(forwarded);
        let not = in_win(cx, &a, |s, w, cx| {
            s.forward_to_full(Box::new(crate::commands::HistoryBack), w, cx)
        });
        assert!(!not, "complète : rien de transmis");
        // L'historique de la complète : l'espace d'avant `lab`.
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        let activated = ACTIVATED.with(|n| n.get());
        // Arbres de dispatch peints : l'action part du focus.
        frame(cx, a.1);
        frame(cx, b.1);
        in_win(cx, &b, |s, w, cx| {
            w.focus(&s.focus_handle.clone(), cx);
            w.dispatch_action(Box::new(crate::commands::HistoryBack), cx);
        });
        until(cx, "complète revenue en arrière", |cx| {
            shown(cx, &a).as_deref() != Some("lab")
        });
        assert!(ACTIVATED.with(|n| n.get()) > activated);
        assert_eq!(in_scope(cx, &b), ["t-l2"], "fenêtre d'onglets inchangée");
        in_win(cx, &b, |s, w, cx| {
            w.focus(&s.focus_handle.clone(), cx);
            w.dispatch_action(Box::new(crate::commands::ToggleSidebar), cx);
        });
        cx.run_until_parked();
        assert!(!b.2.read_with(cx, |s, _| s.sidebar_open));
    }

    /// ⌘J depuis la complète, ligne de B (tenu par la fenêtre d'onglets) : elle passe devant et
    /// montre B ; `active` et l'espace de la complète inchangés.
    #[gpui::test]
    fn jump_tab_in_tab_window_focuses_it(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        let doc = lab_doc(cx, &link);
        let id = b.0.clone();
        doc.update(cx, |d, cx| d.set_window("t-l3", Some(&id), cx));
        cx.run_until_parked();
        assert_eq!(shown_tab(cx, &b).as_deref(), Some("t-l3"));
        let activated = ACTIVATED.with(|n| n.get());
        in_win(cx, &a, |s, w, cx| {
            crate::jump::activate_tab(s, "lab", "t-l2".into(), w, cx)
        });
        cx.run_until_parked();
        assert_eq!(ACTIVATED.with(|n| n.get()), activated + 1);
        let pref = doc.read_with(cx, |d, _| d.windows[&id].clone());
        assert_eq!(pref.as_deref(), Some("t-l2"));
        assert_eq!(active(cx, &link).as_deref(), Some("t-l1"));
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
    }

    /// Document en version trop récente : aucune fenêtre ouverte.
    #[gpui::test]
    fn read_only_doc_refuses_move_to_window(cx: &mut TestAppContext) {
        let lab = r#"{"v":3,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","tree":{"terminal":"l2","active":true}}],"active":"t-l1"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab)],
            vec![in_space("l1", "lab"), in_space("l2", "lab")],
        );
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        until(cx, "lab chargé", |cx| {
            lab_doc(cx, &link).read_with(cx, |d, _| d.loaded.count > 0)
        });
        let windows = cx.windows().len();
        let toasts = |cx: &mut TestAppContext| {
            cx.update(|cx| a.1.update(cx, |_, w, cx| w.notifications(cx).len()))
                .unwrap()
        };
        // Les avis du chargement (dont le premier « lecture seule ») retirés, plus rien en route.
        cx.run_until_parked();
        cx.update(|cx| a.1.update(cx, |_, w, cx| w.clear_notifications(cx)))
            .unwrap();
        // Fermeture animée : finie.
        for _ in 0..5 {
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx, a.1);
        }
        assert_eq!(toasts(cx), 0);
        crate::tab_area::READ_ONLY_TOASTS.with(|t| t.borrow_mut().clear());
        cx.update(|cx| open_tab_window("lab", "t-l2", None, None, cx))
            .detach();
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1, "toast lecture seule");
        let texts = crate::tab_area::READ_ONLY_TOASTS.with(|t| t.take());
        assert_eq!(texts, [ReadOnly::TooNew.text()]);
        assert_eq!(cx.windows().len(), windows);
        assert_eq!(fake.asked("LayoutSet:ws:lab"), 0);
    }

    // --- Tâche 4, correctifs (tour 1) ---

    /// I1 : une fenêtre d'onglets ne change jamais d'espace. `activate_workspace` (fin de la création
    /// d'espace, de l'ajout de projet, de ⌘J) y ouvre l'espace dans une complète.
    #[gpui::test]
    fn tab_window_never_changes_space(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        in_win(cx, &b, |s, w, cx| s.activate_workspace("api", true, w, cx));
        until(cx, "api dans une complète", |cx| {
            wins(cx, &link).iter().any(|w| {
                w.2.read_with(cx, |s, cx| {
                    s.kind == WinKind::Full && s.shown_space(cx).as_deref() == Some("api")
                })
            })
        });
        assert_eq!(in_scope(cx, &b), ["t-l2"]);
        assert_eq!(space(cx, &b.2), "lab");
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        // « Nouvel espace » depuis la fenêtre d'onglets : transmis à la complète, qui passe devant
        // (sans la transmission, la fenêtre d'onglets le traiterait elle-même, sans rien activer).
        frame(cx, a.1);
        frame(cx, b.1);
        let activated = ACTIVATED.with(|n| n.get());
        in_win(cx, &b, |s, w, cx| {
            w.focus(&s.focus_handle.clone(), cx);
            w.dispatch_action(Box::new(crate::commands::NewWorkspace), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            ACTIVATED.with(|n| n.get()),
            activated + 1,
            "complète devant"
        );
    }

    /// I2 : `ui.windows` arrivé après 300 ms avec une fenêtre d'onglets enregistrée : elle s'ouvre,
    /// son onglet est montré.
    #[gpui::test]
    fn late_doc_opens_recorded_tab_window(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(TAB_WINDOW_DOC));
        fake.windows_get.store(HOLD, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        opened(cx, &link);
        fake.windows_get.store(ANSWER, SeqCst);
        until(cx, "fenêtre d'onglets ouverte", |cx| {
            wins(cx, &link).iter().any(|w| w.0 == "w-2")
        });
        let b = wins(cx, &link).into_iter().find(|w| w.0 == "w-2").unwrap();
        until(cx, "B montré", |cx| {
            area_of(cx, &b).is_some() && shown_tab(cx, &b).as_deref() == Some("t-l2")
        });
    }

    /// Complète `w-1` sur `lab`, fenêtre d'onglets `w-2` sur `lab` qui montre `t-l2`.
    const TAB_WINDOW_DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"lab",
        "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
        {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
        "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"}]}"#;

    fn win_of(cx: &mut TestAppContext, link: &Entity<Link>, id: &str) -> Win {
        wins(cx, link).into_iter().find(|w| w.0 == id).unwrap()
    }

    /// Vague finale I1 : `ui.windows` arrivé après 300 ms avec trois complètes et une fenêtre
    /// d'onglets : les quatre s'ouvrent, chacune sur son espace.
    #[gpui::test]
    fn late_doc_opens_other_full_windows(cx: &mut TestAppContext) {
        const DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"lab",
            "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"},
            {"id":"w-3","kind":"full","space":"api",
            "bounds":{"x":120,"y":130,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-4","kind":"full","space":null,
            "bounds":{"x":160,"y":170,"w":1000,"h":700},"state":"windowed"}]}"#;
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(DOC));
        fake.windows_get.store(HOLD, SeqCst);
        let link = launched(cx, &fake);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        opened(cx, &link);
        fake.windows_get.store(ANSWER, SeqCst);
        until(cx, "quatre fenêtres", |cx| wins(cx, &link).len() == 4);
        let ids: Vec<String> = wins(cx, &link).into_iter().map(|w| w.0).collect();
        for id in ["w-1", "w-2", "w-3", "w-4"] {
            assert!(ids.iter().any(|i| i == id), "{id} : {ids:?}");
        }
        let a = win_of(cx, &link, "w-1");
        until(cx, "lab sur la première", |cx| {
            shown(cx, &a).as_deref() == Some("lab")
        });
        let c = win_of(cx, &link, "w-3");
        until(cx, "api sur la seconde", |cx| {
            shown(cx, &c).as_deref() == Some("api")
        });
        let b = win_of(cx, &link, "w-2");
        until(cx, "B montré", |cx| {
            area_of(cx, &b).is_some() && shown_tab(cx, &b).as_deref() == Some("t-l2")
        });
    }

    /// Reconnexion : `ui.windows` relu, puis tout posé.
    fn reconnect(cx: &mut TestAppContext, link: &Entity<Link>, fake: &Fake) {
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "relu", |cx| link.read_with(cx, |l, _| l.windows.loaded));
        settled(cx, link);
        cx.run_until_parked();
    }

    /// `t-l2` montré quelque part : dans la portée de la complète `a`, ou par une fenêtre `w-2`
    /// ouverte.
    fn t_l2_shown(cx: &mut TestAppContext, link: &Entity<Link>, a: &Win) -> bool {
        in_scope(cx, a).iter().any(|t| t == "t-l2") || wins(cx, link).iter().any(|w| w.0 == "w-2")
    }

    /// Vague finale I2 : lecture d'`ui.windows` du lancement sans réponse, relue à la reconnexion
    /// avec une fenêtre d'onglets enregistrée : son onglet reste montré.
    #[gpui::test]
    fn reread_after_failed_read_keeps_tab_window_tabs_shown(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(TAB_WINDOW_DOC));
        fake.windows_get.store(NEVER, SeqCst);
        let link = launched(cx, &fake);
        cx.update(install);
        until(cx, "ui.windows demandé", |_| {
            fake.asked("LayoutGet:ui.windows") == 1
        });
        cx.executor().advance_clock(LAUNCH_WAIT);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        until(cx, "lab chargé", |cx| t_l2_shown(cx, &link, &a));
        fake.windows_get.store(ANSWER, SeqCst);
        reconnect(cx, &link, &fake);
        assert!(t_l2_shown(cx, &link, &a), "t-l2 montré après la relecture");
    }

    /// Vague finale I2 : démon trop ancien au lancement (`OldDaemon`), puis « Redémarrer le démon »
    /// sur un document écrit plus tôt par un démon J4c, avec une fenêtre d'onglets : son onglet
    /// reste montré.
    #[gpui::test]
    fn restart_after_old_daemon_keeps_tab_window_tabs_shown(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, r#","window":"w-2""#, None);
        let (link, a) = on_lab(cx, &fake);
        assert!(t_l2_shown(cx, &link, &a));
        link.update(cx, |l, _| {
            l.windows.read_only = Some(ReadOnly::OldDaemon);
            l.windows.loaded = false;
        });
        {
            let mut docs = fake.docs.lock().unwrap();
            let version = docs.get("ui.windows").map_or(0, |d| d.1) + 1;
            docs.insert("ui.windows".into(), (TAB_WINDOW_DOC.into(), version));
        }
        reconnect(cx, &link, &fake);
        assert!(t_l2_shown(cx, &link, &a), "t-l2 montré après la relecture");
    }

    /// Résiduel I4 : une fenêtre d'onglets restaurée seule sur son espace, terminal vivant : son
    /// lancement retenu ne la laisse pas blanche, sa zone est peinte avec la vue du terminal.
    #[gpui::test]
    fn lone_tab_window_shows_its_tabs(cx: &mut TestAppContext) {
        const DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"api",
            "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l1",
            "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"}]}"#;
        const LAB: &str = r#"{"v":2,"tabs":[{"id":"t-l1","window":"w-2",
            "tree":{"terminal":"l1","active":true}}],"active":"t-l1"}"#;
        let api = tabs_json(&["a1"]);
        let fake = Fake::new(
            cx,
            &[("ws:lab", LAB), ("ws:api", &api), ("ui.windows", DOC)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        let link = launched(cx, &fake);
        cx.update(install);
        first(cx, &link);
        until(cx, "fenêtre d'onglets ouverte", |cx| {
            wins(cx, &link).iter().any(|w| w.0 == "w-2")
        });
        let b = win_of(cx, &link, "w-2");
        until(cx, "lab lu par la fenêtre d'onglets", |cx| {
            cx.update(|cx| space_doc("lab", cx))
                .is_some_and(|d| d.read_with(cx, |d, _| d.loaded.count >= 1))
        });
        settled(cx, &link);
        cx.run_until_parked();
        let area = area_of(cx, &b).unwrap();
        assert!(
            !area.read_with(cx, |a, cx| a.is_loading(cx)),
            "zone peinte, pas en chargement"
        );
        assert_eq!(views(cx, &b, &Shell::layout_of("lab")), Some(1));
        assert_eq!(fake.asked("TerminalCreate"), 0);
    }

    /// Vague finale I4 : une fenêtre d'onglets restaurée seule sur son espace, dont l'unique panneau
    /// est fini : aucun terminal lancé derrière l'utilisateur ; la complète qui monte l'espace
    /// ensuite en ouvre un.
    #[gpui::test]
    fn lone_tab_window_launches_no_terminal(cx: &mut TestAppContext) {
        const DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"api",
            "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l1",
            "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"}]}"#;
        const LAB: &str = r#"{"v":2,"tabs":[{"id":"t-l1","window":"w-2",
            "tree":{"terminal":"l1","active":true}}],"active":"t-l1"}"#;
        let api = tabs_json(&["a1"]);
        let finished = v1::TerminalInfo {
            exited: true,
            exit_code: Some(0),
            ..in_space("l1", "lab")
        };
        let fake = Fake::new(
            cx,
            &[("ws:lab", LAB), ("ws:api", &api), ("ui.windows", DOC)],
            vec![finished, in_space("a1", "api")],
        );
        let link = launched(cx, &fake);
        cx.update(install);
        let a = first(cx, &link);
        assert_eq!(a.0, "w-1");
        until(cx, "lab lu par la fenêtre d'onglets", |cx| {
            cx.update(|cx| space_doc("lab", cx))
                .is_some_and(|d| d.read_with(cx, |d, _| d.loaded.count >= 1))
        });
        settled(cx, &link);
        cx.run_until_parked();
        assert_eq!(
            fake.asked("TerminalCreate"),
            0,
            "aucun terminal derrière l'utilisateur"
        );
        show(cx, &a, "lab");
        until(cx, "la complète lance l'espace", |_| {
            fake.asked("TerminalCreate") == 1
        });
    }

    /// I3 : « Revenir à la fenêtre principale » quand la complète montre un autre espace : une
    /// complète neuve s'ouvre sur `lab`, B y est l'onglet montré.
    #[gpui::test]
    fn return_to_main_without_full_window_opens_one(cx: &mut TestAppContext) {
        let fake = tabs_fake(cx, "", None);
        let (link, a) = on_lab(cx, &fake);
        let b = to_new_window(cx, &link, "t-l2");
        show(cx, &a, "api");
        assert_eq!(shown(cx, &a).as_deref(), Some("api"));
        let area = area_of(cx, &b).unwrap();
        area.update(cx, |ar, cx| ar.return_to_main(cx));
        until(cx, "complète neuve sur lab, B montré", |cx| {
            wins(cx, &link).iter().any(|w| {
                w.2.read_with(cx, |s, cx| {
                    s.kind == WinKind::Full
                        && s.shown_space(cx).as_deref() == Some("lab")
                        && s.workspace
                            .as_ref()
                            .and_then(|ar| ar.read(cx).shown_id(cx))
                            .as_deref()
                            == Some("t-l2")
                })
            })
        });
        assert_eq!(active(cx, &link).as_deref(), Some("t-l2"));
    }

    /// Réserve 1 : un onglet passe d'une fenêtre d'onglets ouverte à une autre, puis revient. Sa vue
    /// quitte l'une et naît dans l'autre ; un attachement et un détachement, aucun terminal créé ni
    /// tué ; la fenêtre visée passe devant.
    #[gpui::test]
    fn tab_moves_between_open_tab_windows(cx: &mut TestAppContext) {
        let lab = r#"{"v":2,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","tree":{"terminal":"l2","active":true}},
            {"id":"t-l3","tree":{"terminal":"l3","active":true}},
            {"id":"t-l4","tree":{"terminal":"l4","active":true}},
            {"id":"t-l5","tree":{"terminal":"l5","active":true}}],"active":"t-l1"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab)],
            ["l1", "l2", "l3", "l4", "l5"]
                .into_iter()
                .map(|t| in_space(t, "lab"))
                .collect(),
        );
        let (link, _a) = on_lab(cx, &fake);
        let w1 = to_new_window(cx, &link, "t-l4");
        let w2 = to_new_window(cx, &link, "t-l5");
        let doc = lab_doc(cx, &link);
        let (id1, id2) = (w1.0.clone(), w2.0.clone());
        doc.update(cx, |d, cx| d.set_window("t-l2", Some(&id1), cx));
        doc.update(cx, |d, cx| d.set_window("t-l3", Some(&id2), cx));
        cx.run_until_parked();
        let has = |cx: &mut TestAppContext, w: &Win, pane: &str| {
            let area = area_of(cx, w).unwrap();
            area.read_with(cx, |ar, _| ar.views.contains_key(pane))
        };
        until(cx, "l2 dans w1", |cx| has(cx, &w1, "l2"));
        let step = |cx: &mut TestAppContext, from: &Win, to: &Win, tab: &str, pane: &str| {
            settled(cx, &link);
            let counts = |f: &Fake| {
                [
                    f.asked("TerminalAttach"),
                    f.asked("TerminalDetach"),
                    f.asked("TerminalCreate"),
                    f.asked("TerminalKill"),
                ]
            };
            let before = counts(&fake);
            let activated = ACTIVATED.with(|n| n.get());
            let area = area_of(cx, from).unwrap();
            let (tab, to_id) = (tab.to_owned(), to.0.clone());
            area.update(cx, |ar, cx| ar.move_to_window(tab, to_id, cx));
            until(cx, "vue passée", |cx| {
                has(cx, to, pane) && !has(cx, from, pane)
            });
            until(cx, "flux échangés", |_| {
                let now = counts(&fake);
                now[0] == before[0] + 1 && now[1] == before[1] + 1
            });
            let now = counts(&fake);
            assert_eq!(now[2..], before[2..], "ni terminal créé ni tué");
            assert!(
                ACTIVATED.with(|n| n.get()) > activated,
                "fenêtre visée devant"
            );
        };
        step(cx, &w1, &w2, "t-l2", "l2");
        assert_eq!(in_scope(cx, &w2), ["t-l2", "t-l3", "t-l5"]);
        step(cx, &w2, &w1, "t-l2", "l2");
        assert_eq!(in_scope(cx, &w1), ["t-l2", "t-l4"]);
    }

    // --- Tâche 5 : arrachement d'un onglet au glisser ---

    /// `ui.windows` : la complète `w-1` sur `lab` à (0,0,1200,760), puis `extra`.
    fn tear_doc(extra: &str) -> String {
        format!(
            r#"{{"windows":[{{"id":"w-1","kind":"full","space":"lab",
            "bounds":{{"x":0,"y":0,"w":1200,"h":760}},"state":"windowed"}}{extra}]}}"#
        )
    }

    /// Fenêtres de `tear_doc` ouvertes (`n`), `lab` chargé, premières écritures faites. La
    /// complète d'abord.
    fn torn(cx: &mut TestAppContext, fake: &Fake, n: usize) -> (Entity<Link>, Vec<Win>) {
        let link = launched(cx, fake);
        cx.update(install);
        first(cx, &link);
        until(cx, "fenêtres ouvertes", |cx| {
            let ws = wins(cx, &link);
            ws.len() == n && ws.iter().all(|w| area_of(cx, w).is_some())
        });
        until(cx, "lab chargé", |cx| {
            lab_doc(cx, &link).read_with(cx, |d, _| d.loaded.count > 0)
        });
        cx.run_until_parked();
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        settled(cx, &link);
        let ws = wins(cx, &link);
        (link, ws)
    }

    /// L'onglet `tab` (sélecteur) de `win` pressé, glissé de 20 px puis jusqu'à `to` (relatif à la
    /// fenêtre), relâché là.
    fn drag_out(cx: &mut TestAppContext, win: &Win, tab: &'static str, to: gpui::Point<Pixels>) {
        use gpui::{Modifiers, MouseButton};
        let mut vcx = frame(cx, win.1);
        let from = vcx
            .debug_bounds(tab)
            .unwrap_or_else(|| panic!("{tab} absent"))
            .center();
        vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        frame(cx, win.1);
        let past = point(from.x + px(20.), from.y);
        vcx.simulate_mouse_move(past, MouseButton::Left, Modifiers::default());
        vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        frame(cx, win.1);
        vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        frame(cx, win.1);
    }

    fn dragging(cx: &mut TestAppContext) -> bool {
        cx.update(|cx| cx.has_active_drag())
    }

    /// [`LayoutSet` de `lab`, de `ui.windows`, `TerminalCreate`, `TerminalKill`].
    fn tear_counts(fake: &Fake) -> [usize; 4] {
        [
            fake.asked("LayoutSet:ws:lab"),
            fake.asked("LayoutSet:ui.windows"),
            fake.asked("TerminalCreate"),
            fake.asked("TerminalKill"),
        ]
    }

    fn at(x: f32, y: f32) -> gpui::Point<Pixels> {
        point(px(x), px(y))
    }

    /// B glissé de la complète (0,0,1200,760) et lâché à (1300,300) : une fenêtre d'onglets à
    /// (740,282,1120,740) où B vit, B hors de la barre de la complète ; une écriture de `lab` et
    /// une d'`ui.windows` (500 ms) ; aucun terminal créé ni tué ; plus de glisser.
    #[gpui::test]
    fn tear_off_outside_opens_tab_window(cx: &mut TestAppContext) {
        let doc = tear_doc("");
        let fake = tabs_fake(cx, "", Some(&doc));
        let (link, ws) = torn(cx, &fake, 1);
        let a = &ws[0];
        assert_eq!(bounds_of(cx, a.1), b(0., 0., 1200., 760.));
        let before = tear_counts(&fake);
        drag_out(cx, a, "tab-1", at(1300., 300.));
        until(cx, "fenêtre d'onglets", |cx| wins(cx, &link).len() == 2);
        let t = wins(cx, &link).pop().unwrap();
        until(cx, "B montré", |cx| {
            area_of(cx, &t).is_some() && shown_tab(cx, &t).as_deref() == Some("t-l2")
        });
        assert_eq!(bounds_of(cx, t.1), b(740., 282., 1120., 740.));
        assert_eq!(t.2.read_with(cx, |s, _| s.kind), WinKind::Tabs);
        assert_eq!(in_scope(cx, &t), ["t-l2"]);
        assert_eq!(in_scope(cx, a), ["t-l1", "t-l3"]);
        cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY + WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let now = tear_counts(&fake);
        assert_eq!(now[0], before[0] + 1, "une écriture de lab");
        assert_eq!(now[1], before[1] + 1, "une écriture d'ui.windows");
        assert_eq!(now[2..], before[2..], "ni terminal créé ni tué");
        assert!(!dragging(cx));
    }

    /// C lâché sur une fenêtre d'onglets de `lab` : il y passe (une écriture), elle passe devant ;
    /// aucune fenêtre neuve.
    #[gpui::test]
    fn tear_off_onto_same_space_tab_window_moves_there(cx: &mut TestAppContext) {
        let doc = tear_doc(
            r#",{"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(&doc));
        let (link, ws) = torn(cx, &fake, 2);
        let (a, t) = (&ws[0], &ws[1]);
        assert_eq!(in_scope(cx, a), ["t-l1", "t-l3"]);
        let before = tear_counts(&fake);
        let activated = ACTIVATED.with(|n| n.get());
        drag_out(cx, a, "tab-1", at(1500., 300.));
        until(cx, "C passé", |cx| in_scope(cx, t) == ["t-l2", "t-l3"]);
        until(cx, "C montré", |cx| {
            shown_tab(cx, t).as_deref() == Some("t-l3")
        });
        cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY + WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(in_scope(cx, a), ["t-l1"]);
        assert_eq!(wins(cx, &link).len(), 2, "aucune fenêtre neuve");
        assert!(ACTIVATED.with(|n| n.get()) > activated, "devant");
        let now = tear_counts(&fake);
        assert_eq!(now[0], before[0] + 1, "une écriture de lab");
        assert_eq!(now[2..], before[2..], "ni terminal créé ni tué");
    }

    /// Fenêtre cible agrandie (ses bornes réelles couvrent plus que l'enregistrement, qui garde les
    /// normales) : le lâcher dans ses bornes réelles l'y dépose. La plateforme de test n'agrandit
    /// pas : l'enregistrement de `w-2` est désaccordé à la main. Une fenêtre en plein écran (son
    /// propre Space sous macOS) n'est jamais visée : une fenêtre neuve.
    #[gpui::test]
    fn tear_off_targets_real_bounds_not_fullscreen(cx: &mut TestAppContext) {
        let doc = tear_doc(
            r#",{"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(&doc));
        let (link, ws) = torn(cx, &fake, 2);
        let (a, t) = (&ws[0], &ws[1]);
        let record = |cx: &mut TestAppContext, id: &str, f: &dyn Fn(&mut WinRecord)| {
            link.update(cx, |l, _| {
                f(l.windows
                    .doc
                    .windows
                    .iter_mut()
                    .find(|r| r.id == id)
                    .unwrap())
            })
        };
        record(cx, "w-2", &|r| r.bounds = b(1300., 700., 100., 100.));
        drag_out(cx, a, "tab-1", at(1500., 300.));
        until(cx, "C passé", |cx| in_scope(cx, t) == ["t-l2", "t-l3"]);
        assert_eq!(wins(cx, &link).len(), 2, "aucune fenêtre neuve");
        // B lâché de `w-2` (origine 1300,100) au milieu de la complète, marquée plein écran.
        record(cx, "w-1", &|r| r.state = WinState::Fullscreen);
        drag_out(cx, t, "tab-0", at(-700., 200.));
        until(cx, "fenêtre neuve", |cx| wins(cx, &link).len() == 3);
        assert_eq!(in_scope(cx, a), ["t-l1"], "la complète n'est pas visée");
    }

    /// B lâché sur la complète d'`api` : une fenêtre d'onglets neuve sur `lab` (un onglet ne change
    /// jamais d'espace), ramenée dans l'écran (800,282) ; `api` intact.
    #[gpui::test]
    fn tear_off_on_other_space_window_opens_new(cx: &mut TestAppContext) {
        let doc = tear_doc(
            r#",{"id":"w-3","kind":"full","space":"api",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let fake = tabs_fake(cx, "", Some(&doc));
        let (link, ws) = torn(cx, &fake, 2);
        let (a, other) = (&ws[0], &ws[1]);
        assert_eq!(shown(cx, other).as_deref(), Some("api"));
        drag_out(cx, a, "tab-1", at(1500., 300.));
        until(cx, "fenêtre d'onglets", |cx| wins(cx, &link).len() == 3);
        let t = wins(cx, &link).pop().unwrap();
        until(cx, "B montré", |cx| {
            area_of(cx, &t).is_some() && shown_tab(cx, &t).as_deref() == Some("t-l2")
        });
        assert_eq!(t.2.read_with(cx, |s, _| s.kind), WinKind::Tabs);
        assert_eq!(space(cx, &t.2), "lab");
        assert_eq!(bounds_of(cx, t.1), b(800., 282., 1120., 740.));
        assert_eq!(in_scope(cx, other), ["t-a1"]);
        assert_eq!(shown(cx, other).as_deref(), Some("api"));
    }

    /// Lâché à 30 px du bord droit (dans la marge de 36 px) : rien d'ouvert ni d'écrit.
    #[gpui::test]
    fn tear_off_in_margin_cancels(cx: &mut TestAppContext) {
        let doc = tear_doc("");
        let fake = tabs_fake(cx, "", Some(&doc));
        let (link, ws) = torn(cx, &fake, 1);
        let before = tear_counts(&fake);
        drag_out(cx, &ws[0], "tab-1", at(1230., 300.));
        cx.run_until_parked();
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        settled(cx, &link);
        assert_eq!(wins(cx, &link).len(), 1);
        assert_eq!(tear_counts(&fake), before);
        assert_eq!(in_scope(cx, &ws[0]), ["t-l1", "t-l2", "t-l3"]);
        assert!(!dragging(cx));
    }

    /// `lab` en version trop récente (`"v":3`) : aucune fenêtre, aucune écriture, le toast
    /// « version plus récente » tel quel.
    #[gpui::test]
    fn tear_off_read_only_does_nothing(cx: &mut TestAppContext) {
        let lab = r#"{"v":3,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","tree":{"terminal":"l2","active":true}}],"active":"t-l1"}"#;
        let doc = tear_doc("");
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab), ("ui.windows", &doc)],
            vec![in_space("l1", "lab"), in_space("l2", "lab")],
        );
        let (link, ws) = torn(cx, &fake, 1);
        let mut vcx = frame(cx, ws[0].1);
        assert!(vcx.debug_bounds("tab-1").is_some(), "deux onglets montrés");
        crate::tab_area::READ_ONLY_TOASTS.with(|t| t.borrow_mut().clear());
        drag_out(cx, &ws[0], "tab-1", at(1300., 300.));
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(wins(cx, &link).len(), 1, "aucune fenêtre");
        assert_eq!(fake.asked("LayoutSet:ws:lab"), 0);
        let texts = crate::tab_area::READ_ONLY_TOASTS.with(|t| t.take());
        assert_eq!(texts, [ReadOnly::TooNew.text()]);
    }

    /// C lâché sur la fenêtre d'onglets `w-2` de `lab`, le document passé en lecture seule (version
    /// plus récente) : rien d'écrit, aucune fenêtre devant, le toast « version plus récente » tel
    /// quel (T5 M3). Un document lu trop récent n'a pas de clé `window` (la fenêtre d'onglets se
    /// viderait) : la lecture seule est posée après l'ouverture.
    #[gpui::test]
    fn tear_off_onto_window_read_only_does_nothing(cx: &mut TestAppContext) {
        let doc = tear_doc(
            r#",{"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let fake = tabs_fake(cx, r#","window":"w-2""#, Some(&doc));
        let (link, ws) = torn(cx, &fake, 2);
        let (a, t) = (&ws[0], &ws[1]);
        assert_eq!(in_scope(cx, a), ["t-l1", "t-l3"]);
        lab_doc(cx, &link).update(cx, |d, _| d.set_read_only(Some(ReadOnly::TooNew)));
        crate::tab_area::READ_ONLY_TOASTS.with(|t| t.borrow_mut().clear());
        let before = tear_counts(&fake);
        let activated = ACTIVATED.with(|n| n.get());
        drag_out(cx, a, "tab-1", at(1500., 300.));
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(in_scope(cx, a), ["t-l1", "t-l3"]);
        assert_eq!(in_scope(cx, t), ["t-l2"]);
        assert_eq!(wins(cx, &link).len(), 2, "aucune fenêtre");
        assert_eq!(ACTIVATED.with(|n| n.get()), activated, "aucune devant");
        assert_eq!(tear_counts(&fake), before, "rien d'écrit");
        // Un avis par zone du document (A et `w-2`) : le doublon est noté au rapport T7.
        let texts = crate::tab_area::READ_ONLY_TOASTS.with(|t| t.take());
        assert!(!texts.is_empty(), "toast lecture seule");
        assert!(
            texts.iter().all(|t| *t == ReadOnly::TooNew.text()),
            "{texts:?}"
        );
    }

    /// Fenêtre d'onglets `w-2` (sans barre de gauche : son premier onglet touche le bord) tenant B
    /// et C, C montré. B pressé à 2 px du bord, relâché 10 px plus loin, hors de la fenêtre : sous
    /// `DRAG_START` depuis `press_origin`, un clic (B montré), rien d'ouvert ni d'écrit.
    #[gpui::test]
    fn short_drag_outside_is_not_a_tear(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let lab = r#"{"v":2,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","window":"w-2","tree":{"terminal":"l2","active":true}},
            {"id":"t-l3","window":"w-2","tree":{"terminal":"l3","active":true}}],"active":"t-l1"}"#;
        let doc = tear_doc(
            r#",{"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l3",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab), ("ui.windows", &doc)],
            ["l1", "l2", "l3"]
                .into_iter()
                .map(|t| in_space(t, "lab"))
                .collect(),
        );
        let (link, ws) = torn(cx, &fake, 2);
        let t = &ws[1];
        until(cx, "C montré", |cx| {
            shown_tab(cx, t).as_deref() == Some("t-l3")
        });
        let before = tear_counts(&fake);
        let mut vcx = frame(cx, t.1);
        let tab = vcx.debug_bounds("tab-0").expect("B dans la barre");
        let from = point(tab.left() + px(2.), tab.center().y);
        let to = point(tab.left() - px(8.), tab.center().y);
        assert!(to.x < px(0.), "hors de la fenêtre");
        vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        frame(cx, t.1);
        vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        assert!(dragging(cx), "gpui glisse dès 2 px");
        vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        frame(cx, t.1);
        cx.run_until_parked();
        settled(cx, &link);
        assert!(!dragging(cx));
        assert_eq!(shown_tab(cx, t).as_deref(), Some("t-l2"), "un clic");
        assert_eq!(wins(cx, &link).len(), 2, "rien d'ouvert");
        assert_eq!(in_scope(cx, t), ["t-l2", "t-l3"]);
        assert_eq!(tear_counts(&fake)[2..], before[2..]);
    }

    /// Dernier onglet de la complète (B tenu par `w-2`) lâché loin hors d'elle : il y reste,
    /// jamais d'écran vide ; rien d'ouvert ni d'écrit.
    #[gpui::test]
    fn tear_off_last_full_tab_stays(cx: &mut TestAppContext) {
        let doc = tear_doc(
            r#",{"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":1300,"y":100,"w":600,"h":500},"state":"windowed"}"#,
        );
        let lab = r#"{"v":2,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","window":"w-2","tree":{"terminal":"l2","active":true}}],"active":"t-l1"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", lab), ("ui.windows", &doc)],
            vec![in_space("l1", "lab"), in_space("l2", "lab")],
        );
        let (link, ws) = torn(cx, &fake, 2);
        let before = tear_counts(&fake);
        drag_out(cx, &ws[0], "tab-0", at(1250., 700.));
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(wins(cx, &link).len(), 2, "rien d'ouvert");
        assert_eq!(in_scope(cx, &ws[0]), ["t-l1"]);
        assert_eq!(tear_counts(&fake)[0], before[0], "rien d'écrit");
    }

    // --- Tâche 8 : reprise de bout en bout ---

    /// Un enregistrement sur un écran ajouté puis débranché : `place`, sur les écrans que rend gpui,
    /// l'ouvre sur l'écran principal, centrée (spec §5.8). Branché, il y restait.
    #[gpui::test]
    fn unplugged_display_restores_on_primary(cx: &mut TestAppContext) {
        cx.simulate_display_added(DisplayId::new(2), None);
        let screens = cx.update(|cx| displays(cx));
        let second = screens.iter().find(|d| d.id == DisplayId::new(2)).unwrap();
        let primary = screens.iter().find(|d| d.primary).unwrap().id;
        assert_ne!(primary, second.id);
        let mut rec = WinRecord::new("w-1".into(), WinKind::Full, b(100., 80., 1000., 700.));
        rec.display = second.uuid.clone();
        let p = place(&rec, &screens, MIN_FULL, true);
        assert_eq!(
            (p.display, p.bounds),
            (Some(second.id), rec.bounds),
            "branché : gardé"
        );
        cx.simulate_display_removed(DisplayId::new(2));
        let screens = cx.update(|cx| displays(cx));
        let p = place(&rec, &screens, MIN_FULL, true);
        let area = screens.iter().find(|d| d.primary).unwrap().visible;
        let centred = Bounds::new(
            point(
                area.origin.x + (area.size.width - px(1000.)) / 2.,
                area.origin.y + (area.size.height - px(700.)) / 2.,
            ),
            size(px(1000.), px(700.)),
        );
        assert_eq!((p.display, p.bounds), (Some(primary), centred));
        assert_eq!(p.state, WinState::Windowed);
    }

    /// Démon réel, plateforme de test (qui ouvre tout sur un écran et ne déplace jamais une
    /// fenêtre : les vrais écrans restent à vérifier à la main). Départ : complètes `w-m` (« Hors
    /// projet », disposition `main`, onglets A et B) et `w-a` (espace du projet, plein écran), et
    /// la fenêtre d'onglets `w-t` de `main` qui porte B, au premier plan.
    /// Démon tué puis relancé : reconnexion, `ui.windows` identique, mêmes fenêtres. Puis relance
    /// simulée (sortie, fenêtres fermées, liaison neuve, `launch`) : trois fenêtres, mêmes
    /// identifiants, sortes, espaces, bornes et plein écran ; B dans `w-t`, son onglet montré
    /// gardé ; mêmes terminaux vivants, aucun lancé ni tué ; une seule vue de B (un attachement).
    #[cfg(unix)]
    #[gpui::test]
    fn windows_resume_after_daemon_kill(cx: &mut TestAppContext) {
        use crate::daemon_link::LinkHandle;
        use crate::daemon_link::daemon_tests::retrying;
        use crate::daemon_link::tests::connected;
        use crate::tab_area::harness::{block, init};
        use nyris_runtime::tabs;

        let Some((mut daemon, conn)) = init(cx) else {
            return;
        };
        // Départ écrit au démon avant toute connexion de l'app.
        let dir = tempfile::tempdir().unwrap();
        let repo = crate::test_support::git_repo(dir.path());
        let cwd = dir.path().to_str().unwrap().to_owned();
        let seeded = {
            let (conn, repo, cwd) = (conn.clone(), repo.to_str().unwrap().to_owned(), cwd);
            block(cx, async move {
                let project = conn.project_add(&repo, false).await.unwrap().id;
                let snap = conn.project_list().await.unwrap();
                let ws = snap
                    .workspaces
                    .iter()
                    .find(|w| w.project_id == project)
                    .unwrap();
                let create = |ws: &str, cwd: &str| v1::TerminalCreate {
                    cwd: cwd.into(),
                    workspace_id: ws.into(),
                    ..Default::default()
                };
                let ta = conn.terminal_create(create("", &cwd)).await.unwrap();
                let tb = conn.terminal_create(create("", &cwd)).await.unwrap();
                let tc = conn
                    .terminal_create(create(&ws.id, &ws.path))
                    .await
                    .unwrap();
                let mut main = tabs::add_tab(None, &ta, None, None);
                main = tabs::add_tab(Some(main), &tb, None, None);
                let tab_a = main.tab_of(&ta).unwrap().to_owned();
                let tab_b = main.tab_of(&tb).unwrap().to_owned();
                main.tab_mut(&tab_b).unwrap().window = Some("w-t".into());
                main.activate(&tab_a);
                conn.layout_set_in(layout::MAIN, &tabs::to_json_doc(&main), None)
                    .await
                    .unwrap();
                let other = tabs::add_tab(None, &tc, None, None);
                let name = layout::workspace_layout(&ws.id);
                conn.layout_set_in(&name, &tabs::to_json_doc(&other), None)
                    .await
                    .unwrap();
                (ws.id.clone(), [ta, tb, tc], tab_a, tab_b)
            })
        };
        let (space_a, terminals, tab_a, tab_b) = seeded;
        let mut m = WinRecord::new("w-m".into(), WinKind::Full, b(0., 0., 1200., 760.));
        m.space = Some(String::new());
        let mut a = WinRecord::new("w-a".into(), WinKind::Full, b(300., 200., 1000., 700.));
        a.space = Some(space_a.clone());
        a.state = WinState::Fullscreen;
        let mut t = WinRecord::new("w-t".into(), WinKind::Tabs, b(80., 90., 700., 500.));
        t.space = Some(String::new());
        t.active_tab = Some(tab_b.clone());
        let mut start = WindowsDoc::default();
        start.windows = vec![m, a, t];
        start.focused = Some("w-t".into());
        {
            let (conn, json) = (conn.clone(), to_json_windows(&start));
            block(cx, async move {
                conn.layout_set_in(layout::WINDOWS, &json, None)
                    .await
                    .unwrap()
            });
        }

        let alive = |cx: &mut TestAppContext, daemon: &crate::test_support::Daemon| {
            let conn = block(cx, daemon.connect());
            let list = block(cx, async move { conn.terminal_list().await.unwrap() });
            let mut ids: Vec<String> = list
                .iter()
                .filter(|t| !t.exited)
                .map(|t| t.terminal_id.clone())
                .collect();
            ids.sort();
            ids
        };
        let mut expected_alive = terminals.to_vec();
        expected_alive.sort();
        assert_eq!(alive(cx, &daemon), expected_alive);
        let stored = |cx: &mut TestAppContext, daemon: &crate::test_support::Daemon| {
            let conn = block(cx, daemon.connect());
            let json = block(cx, async move {
                conn.layout_get_in(layout::WINDOWS).await.unwrap().tree_json
            });
            parse_windows(&json).unwrap()
        };
        // Écrit au démon, rien en route : le démon tient ce que l'app a en mémoire.
        let written =
            |cx: &mut TestAppContext, link: &Entity<Link>, daemon: &crate::test_support::Daemon| {
                cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
                until(cx, "ui.windows écrit", |cx| {
                    let mine = link.read_with(cx, |l, _| l.windows.doc.clone());
                    stored(cx, daemon) == mine
                });
            };
        // Les trois fenêtres, montées, telles que le départ les décrit.
        let restored = |cx: &mut TestAppContext, link: &Entity<Link>| {
            until(cx, "trois fenêtres montées, B montré dans w-t", |cx| {
                let ws = wins(cx, link);
                ws.len() == 3
                    && ws.iter().all(|w| area_of(cx, w).is_some())
                    && shown_tab(cx, &ws[2]).as_deref() == Some(tab_b.as_str())
            });
            let ws = wins(cx, link);
            let ids: Vec<&str> = ws.iter().map(|w| w.0.as_str()).collect();
            assert_eq!(ids, ["w-m", "w-a", "w-t"]);
            let kinds: Vec<WinKind> = ws
                .iter()
                .map(|w| w.2.read_with(cx, |s, _| s.kind))
                .collect();
            assert_eq!(kinds, [WinKind::Full, WinKind::Full, WinKind::Tabs]);
            let spaces: Vec<Option<String>> = ws.iter().map(|w| shown(cx, w)).collect();
            assert_eq!(
                spaces,
                [
                    Some(String::new()),
                    Some(space_a.clone()),
                    Some(String::new())
                ]
            );
            let positions = cx.update(|cx| positions_supported(cx));
            for (w, want, full) in [
                (&ws[0], b(0., 0., 1200., 760.), false),
                (&ws[1], b(300., 200., 1000., 700.), true),
                (&ws[2], b(80., 90., 700., 500.), false),
            ] {
                let got = bounds_of(cx, w.1);
                assert_eq!(got.size, want.size, "{}", w.0);
                if positions {
                    assert_eq!(got.origin, want.origin, "{}", w.0);
                } else {
                    // Spec §5.8 : sous Wayland, le compositeur place. La plateforme de test n'est
                    // jamais Wayland (`compositor_name` vide) : ce cas se vérifie à la main.
                    eprintln!("{} : position non restaurée (Wayland)", w.0);
                }
                let fullscreen = cx.update(|cx| w.1.update(cx, |_, w, _| w.is_fullscreen()));
                assert_eq!(fullscreen.unwrap(), full, "{}", w.0);
            }
            // B dans la fenêtre d'onglets, son onglet montré gardé ; A seul dans la complète.
            assert_eq!(in_scope(cx, &ws[2]), std::slice::from_ref(&tab_b));
            assert_eq!(in_scope(cx, &ws[0]), std::slice::from_ref(&tab_a));
            assert_eq!(shown_tab(cx, &ws[0]).as_deref(), Some(tab_a.as_str()));
            let rec = link.read_with(cx, |l, _| {
                l.windows
                    .doc
                    .windows
                    .iter()
                    .find(|r| r.id == "w-t")
                    .cloned()
            });
            assert_eq!(rec.unwrap().active_tab.as_deref(), Some(tab_b.as_str()));
            // Une seule vue de B à la fin, dans toute l'app. Ce n'est pas la preuve d'un seul
            // attachement (une vue montée puis lâchée ne compte plus) : celle-là est
            // `restored_tab_window_never_attached_in_full`, sur un faux démon qui les compte.
            let views_of_b: usize = ws
                .iter()
                .map(|w| {
                    w.2.read_with(cx, |s, cx| {
                        s.areas
                            .values()
                            .filter(|a| a.read(cx).views.contains_key(terminals[1].as_str()))
                            .count()
                    })
                })
                .sum();
            assert_eq!(views_of_b, 1, "une vue de B");
        };

        let link = cx.update(|cx| {
            crate::menus::init(cx);
            Link::install(daemon.paths.clone(), cx)
        });
        // Horloge figée jusqu'à l'ouverture : `LAUNCH_WAIT` n'échoit pas, le document arrive à temps.
        cx.update(|cx| launch(cx, |_, _| {}));
        restored(cx, &link);
        // `focused` = w-t : la fenêtre d'onglets revient au premier plan.
        let front = wins(cx, &link)[2].1;
        assert_eq!(
            cx.update(|cx| cx.active_window()),
            Some(front),
            "w-t devant"
        );
        written(cx, &link, &daemon);
        let before = stored(cx, &daemon);
        assert_eq!(before.focused.as_deref(), Some("w-t"));

        // Démon tué puis relancé (pty-host gardé) : reconnexion, rien de changé.
        daemon.stop_daemon();
        until(cx, "connexion perdue", |cx| retrying(&link, cx));
        let rt = cx.update(|cx| Tokio::handle(cx));
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_secs(2));
        until(cx, "reconnecté", |cx| connected(&link, cx));
        restored(cx, &link);
        written(cx, &link, &daemon);
        assert_eq!(stored(cx, &daemon), before, "ui.windows identique");
        assert_eq!(
            alive(cx, &daemon),
            expected_alive,
            "aucun terminal lancé ni tué"
        );

        // Relance simulée : sortie (écritures vidées), fenêtres fermées, liaison neuve, `launch`.
        link.update(cx, |l, _| l.begin_quit());
        let flush = link.update(cx, |l, cx| l.flush_all(cx));
        let flush = cx.update(|cx| cx.foreground_executor().spawn(flush));
        wait(cx, flush);
        for (_, handle, _) in wins(cx, &link) {
            cx.update(|cx| handle.update(cx, |_, w, _| w.remove_window()))
                .unwrap();
        }
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        drop(link);
        cx.update(|cx| drop(cx.remove_global::<LinkHandle>()));
        let link = cx.update(|cx| Link::install(daemon.paths.clone(), cx));
        cx.update(|cx| launch(cx, |_, _| {}));
        restored(cx, &link);
        let front = wins(cx, &link)[2].1;
        assert_eq!(
            cx.update(|cx| cx.active_window()),
            Some(front),
            "w-t devant"
        );
        assert_eq!(
            alive(cx, &daemon),
            expected_alive,
            "aucun terminal lancé ni tué"
        );
        written(cx, &link, &daemon);
        assert_eq!(stored(cx, &daemon).windows, before.windows);
    }
}

/// J6c : aller au terminal d'un agent (`attention::reveal_terminal`).
#[cfg(test)]
mod reveal_tests {
    use gpui::TestAppContext;

    use super::tests::{first, launched, new_win, show};
    use crate::agent_badge::AgentStates;
    use crate::daemon_link::tests::{Fake, until};

    /// Espace inconnu de la fenêtre : la dernière fenêtre complète le montre.
    #[gpui::test]
    fn reveal_switches_space(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "w2");
        let agents = cx.update(AgentStates::install);
        agents.update(cx, |m, _| m.set_space("t", "w10"));
        assert!(cx.update(|cx| crate::attention::reveal_terminal("t", cx)));
        until(cx, "w10 montré", |cx| {
            win.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref() == Some("w10")
        });
    }

    /// Deux fenêtres : celle qui montre l'espace du terminal passe au premier plan ; l'autre garde
    /// son espace.
    #[gpui::test]
    fn reveal_uses_window_showing_space(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "w2");
        let b = new_win(cx, &link);
        show(cx, &b, "w10");
        let agents = cx.update(AgentStates::install);
        agents.update(cx, |m, _| m.set_space("t", "w10"));
        let before = super::ACTIVATED.with(|n| n.get());
        assert!(cx.update(|cx| crate::attention::reveal_terminal("t", cx)));
        until(cx, "fenêtre de w10 activée", |_| {
            super::ACTIVATED.with(|n| n.get()) > before
        });
        assert_eq!(
            a.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref(),
            Some("w2")
        );
        assert_eq!(
            b.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref(),
            Some("w10")
        );
    }
}
