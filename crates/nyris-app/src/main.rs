//! `nyris-app` : fenêtre de bureau de Nyris, connectée au démon.

mod gpui_tokio;
#[allow(dead_code)] // câblé en Task 5
mod settings;
mod status_view;

use std::process::ExitCode;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use nyris_protocol::v1;
use nyris_runtime::Paths;
use nyris_runtime::client::ensure_daemon;
use status_view::{ConnectionState, status_lines};
use tokio::time::timeout;

use crate::gpui_tokio::Tokio;

/// Délai accordé à `status()` (R22) ; la connexion est abandonnée s'il expire.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("nyris-app : {e}");
            return ExitCode::FAILURE;
        }
    };
    // `rolling::daily` panique s'il ne peut pas créer le dossier.
    if let Err(e) = std::fs::create_dir_all(&paths.logs_dir) {
        eprintln!("nyris-app : {} : {e}", paths.logs_dir.display());
        return ExitCode::FAILURE;
    }
    // Écriture directe, sans tampon : rien n'est perdu si l'app se termine
    // sans rendre la main à `main`.
    tracing_subscriber::fmt()
        .with_writer(tracing_appender::rolling::daily(&paths.logs_dir, "app.log"))
        .with_ansi(false)
        .init();

    gpui_platform::application().run(move |cx: &mut App| {
        gpui_tokio::init(cx);
        // Fermer la fenêtre quitte l'app ; le démon, détaché, continue.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(720.), px(480.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Nyris".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, |_, cx| cx.new(|cx| StatusView::new(paths, cx)))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

struct StatusView {
    paths: Paths,
    state: ConnectionState,
    /// Connexion en cours ; la remplacer annule la précédente.
    connecting: Task<()>,
}

impl StatusView {
    fn new(paths: Paths, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            paths,
            state: ConnectionState::Connecting,
            connecting: Task::ready(()),
        };
        view.connect(cx);
        view
    }

    /// Démarre le démon au besoin et lit son état, sur le runtime tokio.
    fn connect(&mut self, cx: &mut Context<Self>) {
        self.state = ConnectionState::Connecting;
        cx.notify();
        let paths = self.paths.clone();
        let request = Tokio::spawn(cx, async move {
            let mut conn = ensure_daemon(&paths, v1::ClientKind::Desktop)
                .await
                .map_err(|e| e.to_string())?;
            match timeout(REQUEST_TIMEOUT, conn.status()).await {
                Ok(status) => status.map_err(|e| e.to_string()),
                Err(_) => Err(format!(
                    "le démon ne répond pas après {} s",
                    REQUEST_TIMEOUT.as_secs()
                )),
            }
        });
        self.connecting = cx.spawn(async move |this, cx| {
            let state = match request.await {
                Ok(Ok(status)) => {
                    tracing::info!(pid = status.pid, "connecté au démon");
                    ConnectionState::Connected(status)
                }
                Ok(Err(e)) => {
                    tracing::error!("connexion au démon : {e}");
                    ConnectionState::Failed(e)
                }
                Err(e) => {
                    tracing::error!("tâche de connexion : {e}");
                    ConnectionState::Failed(e.to_string())
                }
            };
            this.update(cx, |view, cx| {
                view.state = state;
                cx.notify();
            })
            .ok();
        });
    }
}

impl Render for StatusView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let failed = matches!(self.state, ConnectionState::Failed(_));
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .justify_center()
            .items_center()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xe6e6e6))
            .children(status_lines(env!("CARGO_PKG_VERSION"), &self.state))
            .when(failed, |this| {
                this.child(
                    div()
                        .id("retry")
                        .mt_2()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(0x3a3a3a))
                        .hover(|style| style.bg(rgb(0x4a4a4a)))
                        .cursor_pointer()
                        .child("Réessayer")
                        .on_click(cx.listener(|view, _, _, cx| view.connect(cx))),
                )
            })
    }
}
