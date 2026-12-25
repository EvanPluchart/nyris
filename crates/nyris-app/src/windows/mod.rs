//! Fenêtres de l'app (spec J4 §5.8) : document `ui.windows` lu au lancement, tenu par `Link` (un
//! écrivain) et écrit 500 ms après le dernier changement ; placement des fenêtres restaurées.

pub(crate) mod doc;
pub(crate) mod place;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, DisplayId, Entity, FutureExt as _,
    Subscription, Task, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowOptions,
};
use gpui_kit::component::TitleBar;
use gpui_kit::component::notification::Notification;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, LayoutError};

use crate::daemon_link::Link;
use crate::gpui_tokio::Tokio;
use crate::menus::{MainWindow, show_toast};
use crate::shell::{Shell, StartSpace, WindowInit};
use crate::space_doc::ReadOnly;
use doc::{
    WinKind, WinRecord, WinState, WindowsDoc, new_window_id, parse_windows, to_json_windows,
};
use place::{
    DEFAULT_SIZE, MIN_FULL, MIN_TABS, displays, place, positions_supported, window_bounds,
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
    #[allow(dead_code)] // J4c T2 (fermeture, activation d'une autre fenêtre).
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
    rec.display = window
        .display(cx)
        .and_then(|d| d.uuid().ok())
        .map(|u| u.to_string());
}

impl Link {
    /// `ui.windows`, lu une fois la liaison prête (projets relus). `None` : rien à restaurer (absent,
    /// vide, démon sans `layout.tabs.v1`, version plus récente, illisible, erreur).
    pub(crate) fn load_windows(&mut self, cx: &mut Context<Self>) -> Task<Option<WindowsDoc>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if self.ready() {
            self.read_windows(tx, cx);
        } else {
            self.windows.waiting = Some(tx);
        }
        cx.background_spawn(async move { rx.await.ok().flatten() })
    }

    /// La liaison vient d'être prête : la lecture demandée part.
    /// Pas encore lu (lecture en échec, démon trop ancien redémarré) : relu à chaque connexion. Une
    /// version plus récente reste en lecture seule (décision 6).
    pub(crate) fn windows_ready(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.windows.waiting.take() {
            self.read_windows(tx, cx);
        } else if !self.windows.loaded && self.windows.read_only != Some(ReadOnly::TooNew) {
            self.windows.read_only = None;
            self.read_windows(tokio::sync::oneshot::channel().0, cx);
        }
    }

    fn read_windows(
        &mut self,
        tx: tokio::sync::oneshot::Sender<Option<WindowsDoc>>,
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
                .update(cx, |link, cx| link.windows_read(read, cx))
                .ok()
                .flatten();
            let _ = tx.send(doc);
        });
    }

    fn windows_read(
        &mut self,
        read: Result<Result<nyris_protocol::v1::Layout, ClientError>, tokio::task::JoinError>,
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
        parsed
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
        self.schedule_save(cx);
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
            let id = link.window_of(window);
            if id.is_some() && link.windows.doc.focused != id {
                link.windows.doc.focused = id;
                link.schedule_save(cx);
            }
        });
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

/// Fenêtre à ouvrir : son départ, son enregistrement (bornes placées), ses bornes et son écran.
fn first_window(
    doc: Option<&WindowsDoc>,
    cx: &App,
) -> (WindowInit, WinRecord, WindowBounds, Option<DisplayId>) {
    let restored = doc.and_then(|d| d.windows.iter().find(|r| r.kind == WinKind::Full));
    if let Some(rec) = restored {
        let p = place(rec, &displays(cx), MIN_FULL, positions_supported(cx));
        let init = WindowInit {
            id: rec.id.clone(),
            kind: WinKind::Full,
            space: match &rec.space {
                Some(space) => StartSpace::Space(space.clone()),
                None => StartSpace::Empty,
            },
        };
        let mut rec = rec.clone();
        rec.bounds = p.bounds;
        rec.state = p.state;
        return (init, rec, window_bounds(&p), p.display);
    }
    let bounds = Bounds::centered(None, DEFAULT_SIZE, cx);
    let init = WindowInit {
        id: new_window_id(),
        kind: WinKind::Full,
        space: StartSpace::LastActive,
    };
    let rec = WinRecord::new(init.id.clone(), WinKind::Full, bounds);
    (init, rec, WindowBounds::Windowed(bounds), None)
}

/// Chemin d'ouverture commun : options de la fenêtre, apparence du système, coquille, suivi.
fn open_window(
    init: WindowInit,
    rec: WinRecord,
    bounds: WindowBounds,
    display: Option<DisplayId>,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<Shell>)>> {
    let options = WindowOptions {
        window_bounds: Some(bounds),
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
        cx.set_global(MainWindow(window.window_handle()));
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

/// Lancement : connexion au démon (une seule), `ui.windows` attendu `LAUNCH_WAIT` au plus, puis la
/// première fenêtre complète (ou une par défaut). `opened` : ce qui suit la première ouverture
/// (toasts du keymap et des réglages). Aucune fenêtre : l'app quitte.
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
            (id, open_window(init, rec, bounds, display, cx))
        });
        let (id, open) = open;
        let (handle, shell) = match open.await {
            Ok(opened) => opened,
            Err(e) => {
                tracing::error!("ouverture de la fenêtre : {e:#}");
                cx.update(|cx| {
                    link.update(cx, |l, _| l.begin_quit());
                    cx.quit();
                });
                return;
            }
        };
        cx.update(|cx| {
            opened(handle, cx);
            link.update(cx, |l, cx| l.windows_notice(cx));
            cx.activate(true);
        });
        if !late || load.await.is_none() {
            // Arrivé à temps, ou rien de lisible : rien à reprendre.
            link.update(cx, |l, cx| l.windows_notice(cx));
            return;
        }
        let adopted = link.update(cx, |l, cx| l.adopt(&id, cx));
        if let Some((id, space)) = adopted {
            handle
                .update(cx, |_, window, cx| {
                    shell.update(cx, |s, cx| s.adopt(id, space, window, cx));
                })
                .ok();
        }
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
    fn launched(cx: &mut TestAppContext, fake: &Fake) -> Entity<Link> {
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
        let (_, shell) = opened(cx, &link);
        fake.windows_get.store(ANSWER, SeqCst);
        until(cx, "fenêtre reprise sur lab", |cx| {
            shell.read_with(cx, |s, _| s.window_id == "w-1") && space(cx, &shell) == "lab"
        });
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let mine = link.read_with(cx, |l, _| l.windows.doc.clone());
        assert_eq!(mine.windows.len(), 1);
        assert_eq!(mine.windows[0].bounds, b(40., 60., 1000., 700.));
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
}
