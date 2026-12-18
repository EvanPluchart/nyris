//! Vue racine de la fenêtre principale : barre de titre, barre de gauche, zone principale et
//! barre d'état, avec l'état du démon en direct.

use std::time::Duration;

use gpui::{
    AsyncApp, Context, FocusHandle, Keystroke, Task, WeakEntity, Window, div, prelude::*, px, svg,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::sidebar::{Sidebar, SidebarCollapsible, SidebarGroup, SidebarItem};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Collapsible, Sizable as _, TitleBar, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::Paths;
use nyris_runtime::client::ensure_daemon;
use tokio::time::timeout;

use crate::commands::{OpenPalette, RetryDaemon};
use crate::daemon_state::{DaemonState, after_close, status_label};
use crate::gpui_tokio::Tokio;
use crate::palette::open_palette;

/// Délai accordé à `status()` (R22) ; la connexion est abandonnée s'il expire.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Shell {
    paths: Paths,
    daemon: DaemonState,
    /// Connexion en cours, gardée jusqu'à sa fermeture ; la remplacer annule la précédente.
    connecting: Task<()>,
    focus_handle: FocusHandle,
}

impl Shell {
    pub fn new(paths: Paths, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let mut shell = Self {
            paths,
            daemon: DaemonState::Connecting,
            connecting: Task::ready(()),
            focus_handle,
        };
        shell.connect(cx);
        shell
    }

    /// « Réessayer » (bouton ou action) : le bouton quitte l'arbre une fois cliqué, et le focus
    /// avec lui ; on le rend à la coquille pour que ses actions (palette…) restent accessibles.
    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        self.connect(cx);
    }

    /// Démarre le démon au besoin, lit son état, puis garde la connexion jusqu'à sa fermeture.
    fn connect(&mut self, cx: &mut Context<Self>) {
        self.daemon = DaemonState::Connecting;
        cx.notify();
        let paths = self.paths.clone();
        let open = Tokio::spawn(cx, async move {
            let mut conn = ensure_daemon(&paths, v1::ClientKind::Desktop)
                .await
                .map_err(|e| e.to_string())?;
            match timeout(REQUEST_TIMEOUT, conn.status()).await {
                Ok(status) => status.map(|s| (s, conn)).map_err(|e| e.to_string()),
                Err(_) => Err(format!(
                    "le démon ne répond pas après {} s",
                    REQUEST_TIMEOUT.as_secs()
                )),
            }
        });
        self.connecting = cx.spawn(async move |this, cx| {
            let mut conn = match open.await {
                Ok(Ok((status, conn))) => {
                    tracing::info!(pid = status.pid, "connecté au démon");
                    set_state(&this, cx, DaemonState::Connected(status));
                    conn
                }
                Ok(Err(e)) => {
                    tracing::error!("connexion au démon : {e}");
                    set_state(&this, cx, DaemonState::Failed(e));
                    return;
                }
                Err(e) => {
                    tracing::error!("tâche de connexion : {e}");
                    set_state(&this, cx, DaemonState::Failed(e.to_string()));
                    return;
                }
            };
            // Annuler cette tâche abandonne `closed()` et ferme la connexion avec elle.
            let state = match Tokio::spawn(cx, async move { conn.closed().await }).await {
                Ok(reason) => {
                    tracing::info!("démon arrêté ({reason:?})");
                    after_close(reason)
                }
                Err(e) => DaemonState::Failed(e.to_string()),
            };
            set_state(&this, cx, state);
        });
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = nyris_ui::tokens(cx);
        let dot = match self.daemon {
            DaemonState::Connected(_) => tokens.daemon_ok,
            DaemonState::Stopped | DaemonState::Failed(_) => tokens.daemon_down,
            DaemonState::Connecting => cx.theme().muted_foreground,
        };
        let retry = matches!(self.daemon, DaemonState::Stopped | DaemonState::Failed(_));
        StatusBar::new()
            .h(px(24.))
            .py_0()
            .left(
                h_flex()
                    .gap_1p5()
                    .min_w_0()
                    .child(div().flex_shrink_0().size(px(7.)).rounded_full().bg(dot))
                    .child(
                        // Un long message d'échec se coupe au lieu de pousser « Réessayer » hors champ.
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(status_label(env!("CARGO_PKG_VERSION"), &self.daemon)),
                    ),
            )
            .when(retry, |bar| {
                bar.left(
                    Button::new("retry-daemon")
                        .label("Réessayer")
                        .accessibility_label("Réessayer la connexion au démon")
                        .ghost()
                        .xsmall()
                        .flex_shrink_0()
                        .on_click(cx.listener(|shell, _, window, cx| shell.retry(window, cx))),
                )
            })
    }
}

fn set_state(this: &WeakEntity<Shell>, cx: &mut AsyncApp, state: DaemonState) {
    this.update(cx, |shell, cx| {
        shell.daemon = state;
        cx.notify();
    })
    .ok();
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|shell, _: &RetryDaemon, window, cx| shell.retry(window, cx)))
            .on_action(cx.listener(|_, _: &OpenPalette, window, cx| open_palette(window, cx)))
            .child(title_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar())
                    .child(empty_main(cx)),
            )
            .child(self.status_bar(cx))
    }
}

fn title_bar(cx: &mut Context<Shell>) -> impl IntoElement {
    TitleBar::new().child(
        h_flex()
            .w_full()
            .pr_3()
            .justify_between()
            .child(div().text_sm().child("Nyris"))
            .child(
                h_flex()
                    .gap_1p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(shortcut("cmd-k", "ctrl-k"))
                    .child("Palette"),
            ),
    )
}

fn sidebar() -> impl IntoElement {
    Sidebar::new("sidebar")
        .collapsible(SidebarCollapsible::None)
        .w(px(240.))
        .child(SidebarGroup::new("Projets").child(EmptyHint::new(
            "Aucun projet ouvert",
            "Les projets arrivent avec la barre de projets.",
        )))
        .child(SidebarGroup::new("Agents").child(EmptyHint::new(
            "Aucun agent en cours",
            "Les agents arrivent avec les terminaux.",
        )))
}

fn empty_main(cx: &mut Context<Shell>) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .flex_1()
        .h_full()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            svg()
                .path(nyris_ui::MARK_PATH)
                .size(px(64.))
                .text_color(muted),
        )
        .child("Rien d'ouvert pour l'instant.")
        .child(
            v_flex()
                .gap_2()
                .text_sm()
                .text_color(muted)
                .child(hint(shortcut("cmd-k", "ctrl-k"), "Palette de commandes"))
                .child(hint(shortcut("cmd-,", "ctrl-,"), "Réglages")),
        )
}

fn hint(kbd: Kbd, label: &'static str) -> impl IntoElement {
    h_flex().gap_2().child(kbd).child(label)
}

/// Indice de raccourci : `mac` sur macOS, `other` ailleurs (chaînes littérales).
fn shortcut(mac: &'static str, other: &'static str) -> Kbd {
    let key = if cfg!(target_os = "macos") {
        mac
    } else {
        other
    };
    Kbd::new(Keystroke::parse(key).expect("raccourci littéral valide"))
}

/// État vide d'une section de la barre de gauche : ce qui manque, puis d'où ça viendra.
/// Du texte seul, sans rien de cliquable.
#[derive(Clone)]
struct EmptyHint {
    title: &'static str,
    detail: &'static str,
    collapsed: bool,
}

impl EmptyHint {
    fn new(title: &'static str, detail: &'static str) -> Self {
        Self {
            title,
            detail,
            collapsed: false,
        }
    }
}

impl Collapsible for EmptyHint {
    fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    fn is_collapsed(&self) -> bool {
        self.collapsed
    }
}

impl SidebarItem for EmptyHint {
    fn render(
        self,
        id: impl Into<gpui::ElementId>,
        _window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl IntoElement {
        v_flex()
            .id(id)
            .px_2()
            .gap_0p5()
            .child(div().text_sm().child(self.title))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.detail),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext};
    use gpui_kit::component::{Root, WindowExt as _};
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::keymap::{install_defaults, load_keymap};
    use crate::menus::AppSettings;
    use crate::settings::Settings;

    /// La vraie coquille, sans `connect` (qui démarrerait le démon) : un raccourci lié au
    /// contexte `Workspace` ouvre la palette, Échap rend le focus à la coquille.
    #[gpui::test]
    fn workspace_binding_opens_palette(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let keymap = dir.path().join("keybindings.json");
        std::fs::write(
            &keymap,
            r#"[{"context":"Workspace","bindings":{"cmd-j":"nyris::OpenPalette"}}]"#,
        )
        .unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
            assert!(load_keymap(&keymap, cx).is_empty());
        });
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let mut shell = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let focus_handle = cx.focus_handle();
                window.focus(&focus_handle, cx);
                Shell {
                    paths,
                    daemon: DaemonState::Connecting,
                    connecting: Task::ready(()),
                    focus_handle,
                }
            });
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        let shell = shell.unwrap();
        let frame = |cx: &mut VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        frame(cx);

        cx.simulate_keystrokes("cmd-j");
        frame(cx);
        cx.update(|window, cx| assert!(window.has_active_dialog(cx), "palette non ouverte"));
        cx.simulate_keystrokes("escape");
        frame(cx);
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(shell.read(cx).focus_handle.is_focused(window));
        });
    }
}
