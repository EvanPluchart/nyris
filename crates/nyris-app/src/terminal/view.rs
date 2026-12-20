//! Vue d'un terminal : modèle d'écran nourri par le lien, focus, taille envoyée au démon, palette du
//! thème de l'app et bandeau de sortie.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, Font, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Task, Window, div, font,
};
use gpui_kit::component::{ActiveTheme, Theme};
use nyris_protocol::term::modes;
use nyris_protocol::v1;
use nyris_runtime::client::TerminalUpdate;

use super::element::{LineInput, TerminalElement};
use super::link::{INBOUND_CAPACITY, Inbound, Link, Outbound};
use super::metrics::{CellMetrics, cell_metrics, pick_family};
use super::model::ScreenModel;
use super::theme::{Rgb, TermPalette, effective_cursor, palette_for};
use crate::settings::TerminalSettings;

/// Un redimensionnement au plus par période.
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(50);
const BLINK: Duration = Duration::from_millis(530);

pub struct TerminalView {
    pub terminal_id: String,
    pub model: ScreenModel,
    pub cwd: Option<String>,
    link: Link,
    focus_handle: FocusHandle,
    pub(super) focused: bool,
    pub(super) settings: TerminalSettings,
    pub(super) metrics: CellMetrics,
    pub(super) font: Font,
    pub(super) palette: &'static TermPalette,
    /// Lignes affichées à la dernière image, par révision : une ligne qui défile garde la sienne.
    /// Vidé quand palette, police ou couleurs du programme changent.
    pub(super) line_cache: HashMap<u64, LineInput>,
    /// Grille mesurée par l'élément, et la dernière envoyée au démon.
    measured: Option<(u16, u16)>,
    sent: Option<(u16, u16)>,
    resize_timer: Option<Task<()>>,
    pub(super) blink_on: bool,
    blink_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
    _inbound: Task<()>,
    #[cfg(test)]
    pub painted_lines: Vec<gpui::SharedString>,
    /// Couleur du premier passage de texte de chaque ligne peinte.
    #[cfg(test)]
    pub painted_fg: Vec<Option<gpui::Hsla>>,
}

fn pack(c: Rgb) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}

fn terminal_font(settings: &TerminalSettings, cx: &App) -> Font {
    let names = cx.text_system().all_font_names();
    let mut f = font(pick_family(&names, settings.font_family.as_deref()));
    f.weight = FontWeight::MEDIUM;
    f
}

/// Cellule mesurée sur la police, `FALLBACK` si une mesure manque.
fn measure(f: &Font, settings: &TerminalSettings, window: &Window) -> CellMetrics {
    let ts = window.text_system();
    let id = ts.resolve_font(f);
    let size = gpui::px(settings.font_size);
    ts.advance(id, size, 'm')
        .ok()
        .and_then(|adv| {
            cell_metrics(
                adv.width.into(),
                ts.ascent(id, size).into(),
                ts.descent(id, size).into(),
                settings.line_height,
                window.scale_factor(),
            )
        })
        .unwrap_or(CellMetrics::FALLBACK)
}

impl TerminalView {
    pub fn new(
        terminal_id: String,
        link: Link,
        settings: &TerminalSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let font = terminal_font(settings, cx);
        let metrics = measure(&font, settings, window);
        Self::with_metrics(terminal_id, link, settings, font, metrics, window, cx)
    }

    /// `new` avec une police et une cellule données (les tests injectent la cellule : leur système de
    /// texte est factice).
    pub(super) fn with_metrics(
        terminal_id: String,
        link: Link,
        settings: &TerminalSettings,
        font: Font,
        metrics: CellMetrics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let subscriptions = vec![
            cx.on_focus_in(&focus_handle, window, |v, _, cx| v.focus_in(cx)),
            cx.on_focus_out(&focus_handle, window, |v, _, _, cx| v.focus_out(cx)),
            cx.observe_global::<Theme>(|v, cx| v.theme_changed(cx)),
        ];
        let rx = link.rx.clone();
        let inbound = cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                let alive = this.update(cx, |v, cx| {
                    v.on_inbound(msg);
                    // Une mise à jour pour une rafale, bornée : l'image suivante n'attend pas.
                    for msg in std::iter::from_fn(|| rx.try_recv().ok()).take(INBOUND_CAPACITY) {
                        v.on_inbound(msg);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
                // Reste en attente : rend la main (rendu, autres tâches) avant la suite.
                if !rx.is_empty() {
                    cx.background_executor().timer(Duration::ZERO).await;
                }
            }
        });
        Self {
            terminal_id,
            model: ScreenModel::from_snapshot(&v1::TerminalSnapshot::default()),
            cwd: None,
            link,
            focus_handle,
            focused: false,
            settings: settings.clone(),
            metrics,
            font,
            palette: palette_for(cx.theme().mode),
            line_cache: HashMap::new(),
            measured: None,
            sent: None,
            resize_timer: None,
            blink_on: true,
            blink_task: None,
            _subscriptions: subscriptions,
            _inbound: inbound,
            #[cfg(test)]
            painted_lines: Vec::new(),
            #[cfg(test)]
            painted_fg: Vec::new(),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Octets tapés : la vue revient en bas, le curseur se rallume.
    pub fn send(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        self.model.scroll_to_bottom();
        self.out(Outbound::Input(bytes));
        self.restart_blink(cx);
        cx.notify();
    }

    pub fn set_exited(&mut self, code: Option<i32>, cx: &mut Context<Self>) {
        self.model.set_exited(code);
        cx.notify();
    }

    /// Police ou cellule changées : cellule remesurée, cache vidé, palette et cellule renvoyées.
    pub fn set_settings(
        &mut self,
        settings: TerminalSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.font = terminal_font(&settings, cx);
        self.metrics = measure(&self.font, &settings, window);
        self.settings = settings;
        self.style_changed(cx);
    }

    fn out(&self, msg: Outbound) {
        // Lien fini : la vue va être remplacée, rien à faire.
        let _ = self.link.tx.send(msg);
    }

    /// Appelant : `cx.notify()` après une rafale.
    fn on_inbound(&mut self, msg: Inbound) {
        match msg {
            Inbound::Update(TerminalUpdate::Snapshot(s)) => {
                // La sortie vient des événements du démon, pas de l'instantané.
                let exited = self.model.exited;
                self.model = ScreenModel::from_snapshot(&s);
                self.model.exited = exited;
                self.line_cache.clear();
            }
            Inbound::Update(TerminalUpdate::Frame(f)) => {
                // OSC 4/10/11 : les lignes inchangées se résolvent à nouveau.
                if f.colors_changed {
                    self.line_cache.clear();
                }
                if let Some(fetch) = self.model.apply_frame(&f).fetch {
                    self.out(Outbound::Scrollback(fetch));
                }
            }
            Inbound::Rows { ticket, rows } => {
                // ponytail: une réponse en avance sur nos images se redemande aussitôt ; la rafale
                // cesse à l'arrivée de l'image qui a défilé (8 ms au plus).
                if let Some(next) = self.model.apply_fetch(ticket, rows) {
                    self.out(Outbound::Scrollback(next));
                }
            }
            Inbound::Reattaching => tracing::debug!("{} : réattache", self.terminal_id),
            Inbound::Forgotten => tracing::info!("{} : oublié du démon", self.terminal_id),
            Inbound::Relaunched => self.model.exited = None,
        }
    }

    fn client_info(&self) -> v1::TerminalSetClientInfo {
        v1::TerminalSetClientInfo {
            foreground: pack(self.palette.fg),
            background: pack(self.palette.bg),
            cell_width: f32::from(self.metrics.width).round() as u32,
            cell_height: f32::from(self.metrics.height).round() as u32,
        }
    }

    fn theme_changed(&mut self, cx: &mut Context<Self>) {
        let palette = palette_for(cx.theme().mode);
        if !std::ptr::eq(palette, self.palette) {
            self.palette = palette;
            self.style_changed(cx);
        }
    }

    fn style_changed(&mut self, cx: &mut Context<Self>) {
        self.line_cache.clear();
        self.out(Outbound::ClientInfo(self.client_info()));
        cx.notify();
    }

    /// Focus gagné : la vue devient pilote (sa taille part, par le même délai que les autres),
    /// donne sa palette, et le programme qui le demande reçoit `\e[I`.
    fn focus_in(&mut self, cx: &mut Context<Self>) {
        self.focused = true;
        self.sent = None;
        self.schedule_resize(cx);
        self.out(Outbound::ClientInfo(self.client_info()));
        if self.model.modes & modes::FOCUS_IN_OUT != 0 {
            self.out(Outbound::Input(b"\x1b[I".to_vec()));
        }
        self.restart_blink(cx);
        cx.notify();
    }

    fn focus_out(&mut self, cx: &mut Context<Self>) {
        self.focused = false;
        if self.model.modes & modes::FOCUS_IN_OUT != 0 {
            self.out(Outbound::Input(b"\x1b[O".to_vec()));
        }
        self.restart_blink(cx);
        cx.notify();
    }

    /// Grille mesurée par l'élément (`None` : vue trop petite, rien à envoyer) ; une taille neuve part
    /// après le délai.
    pub(super) fn measured(&mut self, size: Option<(u16, u16)>, cx: &mut Context<Self>) {
        if self.measured != size {
            self.measured = size;
            self.schedule_resize(cx);
        }
    }

    /// Délai fixe depuis le premier changement, la dernière taille part à son terme : un `Resize`
    /// au plus par période, et seulement de la vue focalisée (le pilote).
    fn schedule_resize(&mut self, cx: &mut Context<Self>) {
        if self.resize_timer.is_some() {
            return;
        }
        self.resize_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_DEBOUNCE).await;
            this.update(cx, |v, _| {
                v.resize_timer = None;
                if let Some((cols, rows)) = v.measured.filter(|_| v.focused && v.measured != v.sent)
                {
                    v.sent = v.measured;
                    v.out(Outbound::Resize(cols, rows));
                }
            })
            .ok();
        }));
    }

    fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.blink_on = true;
        if !self.focused {
            self.blink_task = None;
            return;
        }
        self.blink_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let alive = this.update(cx, |v, cx| {
                    if v.cursor_blinks() {
                        v.blink_on = !v.blink_on;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn cursor_blinks(&self) -> bool {
        let m = &self.model;
        effective_cursor(
            self.settings.cursor_style,
            self.settings.cursor_blink,
            m.cursor_shape,
            m.cursor_blinking,
            m.cursor_style_set,
        )
        .1
    }
}

fn banner_text(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("[processus terminé (code {code})] — Entrée pour relancer"),
        None => "[processus terminé] — Entrée pour relancer".into(),
    }
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let banner = self.model.exited.map(|code| {
            div()
                .debug_selector(|| "exit-banner".into())
                .px_2()
                .py_1()
                .text_sm()
                .bg(cx.theme().muted)
                .text_color(cx.theme().muted_foreground)
                .child(banner_text(code))
        });
        div()
            .key_context("Terminal")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .child(TerminalElement::new(cx.entity()))
            .children(banner)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
    use nyris_ui::ThemeChoice;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::terminal::element::hsla;
    use crate::terminal::link::test_link;
    use crate::terminal::theme::{ONE_DARK, TANGO_LIGHT};

    struct Setup<'a> {
        view: Entity<TerminalView>,
        out: UnboundedReceiver<Outbound>,
        inbound: async_channel::Sender<Inbound>,
        cx: &'a mut VisualTestContext,
    }

    fn row(text: &str) -> v1::Row {
        v1::Row {
            // Premier plan et fond par défaut (couleurs nommées 256 et 257).
            runs: vec![v1::StyleRun {
                text: text.into(),
                fg: 256,
                bg: 257,
                ..Default::default()
            }],
            wrapped: false,
        }
    }

    /// Instantané `cols` × `rows`, lignes `texts` en haut.
    fn snapshot(cols: u32, rows: u32, texts: &[&str], modes: u32) -> Inbound {
        Inbound::Update(TerminalUpdate::Snapshot(Box::new(v1::TerminalSnapshot {
            cols,
            rows,
            primary: Some(v1::TerminalGrid {
                rows: texts.iter().map(|t| row(t)).collect(),
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            modes,
            ..Default::default()
        })))
    }

    /// Vue en fenêtre 800 × 600, cellule `FALLBACK` (8 × 17), thème sombre.
    fn setup(cx: &mut TestAppContext) -> Setup<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes")));
        let (link, out, inbound) = test_link();
        let (view, cx) = cx.add_window_view(|window, cx| {
            TerminalView::with_metrics(
                "t1".into(),
                link,
                &TerminalSettings::default(),
                gpui::font("JetBrains Mono"),
                CellMetrics::FALLBACK,
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(800.), px(600.)));
        frame(cx);
        Setup {
            view,
            out,
            inbound,
            cx,
        }
    }

    fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    impl Setup<'_> {
        fn feed(&mut self, msg: Inbound) {
            self.inbound.try_send(msg).unwrap();
            frame(self.cx);
        }

        fn sent(&mut self) -> Vec<Outbound> {
            std::iter::from_fn(|| self.out.try_recv().ok()).collect()
        }

        fn focus(&mut self) {
            let view = self.view.clone();
            // Fenêtre de test inactive : aucun événement de focus sans activation.
            self.cx.update(|window, cx| {
                window.activate_window();
                view.read(cx).focus_handle.clone().focus(window, cx);
            });
            frame(self.cx);
        }

        fn painted(&mut self) -> Vec<String> {
            let view = self.view.clone();
            self.cx.update(|_, cx| {
                view.read(cx)
                    .painted_lines
                    .iter()
                    .map(|l| l.to_string())
                    .collect()
            })
        }
    }

    fn resizes(sent: &[Outbound]) -> Vec<(u16, u16)> {
        sent.iter()
            .filter_map(|m| match m {
                Outbound::Resize(c, r) => Some((*c, *r)),
                _ => None,
            })
            .collect()
    }

    #[gpui::test]
    fn snapshot_renders_rows(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        let painted = s.painted();
        assert_eq!(painted[0], "hello");
        assert_eq!(painted.len(), 3);
    }

    /// Cellule 8 × 17, marge 8 × 6 : 98 colonnes, 34 lignes ; une seule requête après 50 ms.
    #[gpui::test]
    fn resize_sent_once_after_debounce(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus();
        s.sent();
        s.cx.simulate_resize(size(px(700.), px(500.)));
        frame(s.cx);
        s.cx.simulate_resize(size(px(800.), px(600.)));
        frame(s.cx);
        assert!(resizes(&s.sent()).is_empty(), "rien avant 50 ms");
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        let cols = ((800. - 16.) / 8f32).floor() as u16;
        let rows = ((600. - 12.) / 17f32).floor() as u16;
        assert_eq!(resizes(&s.sent()), vec![(cols, rows)]);
    }

    /// Fenêtre vide : jamais de `Resize` ; contrôle : rendue à 800 × 600, un seul.
    #[gpui::test]
    fn zero_size_never_resizes(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(size(px(0.), px(0.)));
        frame(s.cx);
        s.focus();
        s.cx.executor().advance_clock(Duration::from_millis(200));
        frame(s.cx);
        assert!(resizes(&s.sent()).is_empty(), "aucune taille à 0");
        s.cx.simulate_resize(size(px(800.), px(600.)));
        frame(s.cx);
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        assert_eq!(resizes(&s.sent()), vec![(98, 34)]);
    }

    #[gpui::test]
    fn focus_sends_resize_and_focus_report(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::FOCUS_IN_OUT));
        assert!(s.sent().is_empty(), "rien sans focus");
        s.focus();
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        let sent = s.sent();
        assert_eq!(resizes(&sent), vec![(98, 34)], "pilote au focus");
        assert!(sent.iter().any(|m| matches!(m, Outbound::ClientInfo(_))));
        assert!(sent.contains(&Outbound::Input(b"\x1b[I".to_vec())));
        s.cx.update(|window, cx| window.blur(cx));
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Input(b"\x1b[O".to_vec())]);
    }

    /// Images 200 × 80 dans une vue de 34 lignes : rognées, rien peint hors des bornes.
    #[gpui::test]
    fn foreign_size_is_clipped(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let texts: Vec<String> = (0..80).map(|i| format!("{i:0>200}")).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        s.feed(snapshot(200, 80, &texts, 0));
        let painted = s.painted();
        assert_eq!(painted.len(), 34, "lignes visibles");
        assert_eq!(painted[0], texts[0]);
        // Plus petite que la vue : peinte entière, avec marge.
        s.feed(snapshot(20, 5, &["a"], 0));
        assert_eq!(s.painted().len(), 5);
    }

    #[gpui::test]
    fn theme_switch_repaints_and_resends_client_info(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        s.sent();
        let dark = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(dark, Some(hsla(ONE_DARK.fg)));
        s.cx.update(|_, cx| nyris_ui::set_theme_choice(ThemeChoice::Light, None, cx));
        frame(s.cx);
        // Ligne inchangée (même révision) mais repeinte : le cache a été vidé.
        s.view.read_with(s.cx, |v, _| {
            assert_eq!(*v.palette, TANGO_LIGHT);
            assert_eq!(
                v.painted_fg[0],
                Some(hsla(TANGO_LIGHT.fg)),
                "repeint en Tango"
            );
        });
        let infos: Vec<_> = s
            .sent()
            .into_iter()
            .filter_map(|m| match m {
                Outbound::ClientInfo(i) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].background, 0xffffff);
        assert_eq!(infos[0].foreground, 0x2e3434);
        assert_eq!(s.painted()[0], "hello");
    }

    /// Image qui ne change que les couleurs (OSC 11 : fond blanc) : la ligne inchangée est
    /// résolue à nouveau, son texte assombri pour le contraste minimal du fond composé.
    #[gpui::test]
    fn color_only_frame_repaints_unchanged_rows(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        let before = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(before, Some(hsla(ONE_DARK.fg)));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            colors_changed: true,
            colors: vec![v1::ColorOverride {
                index: 257,
                rgb: 0xffffff,
            }],
            ..Default::default()
        })));
        let after = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert!(after.is_some() && after != before, "{after:?}");
    }

    #[gpui::test]
    fn exit_banner_shows_code(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.cx.debug_bounds("exit-banner").is_none());
        s.view.update(s.cx, |v, cx| v.set_exited(Some(2), cx));
        frame(s.cx);
        assert!(s.cx.debug_bounds("exit-banner").is_some());
        s.feed(Inbound::Relaunched);
        assert!(
            s.cx.debug_bounds("exit-banner").is_none(),
            "relance : bandeau effacé"
        );
        assert_eq!(
            banner_text(None),
            "[processus terminé] — Entrée pour relancer"
        );
    }
}
