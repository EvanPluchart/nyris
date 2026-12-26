//! Invite de setup détecté (spec J3 §5.8), en pied de barre : le projet affiché n'a aucun setup, mais
//! le dépôt en suggère un (Conductor, gestionnaire de paquets). « Revoir » le montre en entier,
//! modifiable, et l'enregistre comme script local : l'utilisateur l'a lu, il ne s'approuve pas
//! ensuite. « Ignorer » vaut pour le projet, à jamais.

use std::sync::Arc;

use gpui::{App, Context, Entity, WeakEntity, Window, div, prelude::*};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;

use super::form::{self, Form, FormView};
use super::model::{ProjectsModel, ProjectsStatus};
use super::project_settings::{save, written};
use super::view::{SidebarEvent, SidebarView};
use super::{menu, project_conn, trust};
use crate::shell::Shell;

/// Un setup est proposé : détecté, pas écarté, et rien ne tient déjà lieu de setup. Pas avec un
/// fichier invalide (son setup est inconnu), ni « Fichier seulement » (un script local ne tournerait
/// pas).
fn offered(s: &v1::ProjectSettings) -> bool {
    !s.detected_setup.trim().is_empty()
        && !s.setup_invite_dismissed
        && s.local_setup.trim().is_empty()
        && s.file_setup.is_empty()
        && s.file_error.is_empty()
        && s.command_source != "shared-only"
}

/// D'où vient le setup détecté.
fn source(code: &str) -> &str {
    match code {
        "conductor" => "Conductor",
        "lockfile" => "gestionnaire de paquets",
        _ => code,
    }
}

/// La carte, pour le projet de l'espace `space` affiché par la fenêtre. Hors de la liste et de son
/// contexte de touches : ⌫ sur un de ses boutons ne supprime rien (C12).
pub(crate) fn card(
    model: &ProjectsModel,
    space: &str,
    cx: &Context<SidebarView>,
) -> Option<impl IntoElement + use<>> {
    if model.status() != ProjectsStatus::Ready {
        return None;
    }
    // Projet dossier : pas de worktree, un setup n'y tournerait jamais.
    let project = model.project_of(space).filter(|p| p.kind != "folder")?;
    let settings = model.settings(&project.id).filter(|s| offered(s))?;
    let from = source(&settings.detected_setup_source);
    let (script, _) = trust::visible(settings.detected_setup.trim());
    let theme = cx.theme();
    let (review, ignore) = (project.id.clone(), project.id.clone());
    Some(
        v_flex()
            .debug_selector(|| "setup-invite".into())
            .flex_shrink_0()
            .gap_1p5()
            .m_2()
            .p_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.sidebar_border)
            .text_sm()
            // Extrait : « Revoir » montre le script entier.
            .child(
                div()
                    .line_clamp(4)
                    .text_ellipsis()
                    .child(format!("Setup détecté ({from}) : {script}")),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("setup-invite-review")
                            .label("Revoir")
                            .outline()
                            .xsmall()
                            .debug_selector(|| "setup-invite-review".into())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(SidebarEvent::ReviewSetup(review.clone()))
                            })),
                    )
                    .child(
                        Button::new("setup-invite-ignore")
                            .label("Ignorer")
                            .ghost()
                            .xsmall()
                            .debug_selector(|| "setup-invite-ignore".into())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(SidebarEvent::IgnoreSetup(ignore.clone()))
                            })),
                    ),
            ),
    )
}

/// « Ignorer ».
pub(crate) fn ignore(shell: &Shell, project_id: &str, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let set = v1::ProjectSettingsSet {
        project_id: project_id.into(),
        setup_invite_dismissed: Some(true),
        ..Default::default()
    };
    let (shell, id) = (cx.weak_entity(), project_id.to_owned());
    menu::request(
        cx,
        async move { conn.project_settings_set(set).await },
        move |cx| written(&shell, &id, cx),
    );
}

/// « Revoir » : le script détecté que montrait la carte, dans une zone à modifier.
pub(crate) fn review(
    shell: &Shell,
    project_id: &str,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(was) = shell.projects.read(cx).settings(project_id).cloned() else {
        return;
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    // Texte du dépôt : un caractère caché s'y montre échappé. Sans aucun, tel quel (tabulations).
    let (escaped, hidden) = trust::visible(&was.detected_setup);
    let text = match hidden {
        0 => was.detected_setup.replace("\r\n", "\n"),
        _ => escaped,
    };
    let shell = cx.weak_entity();
    let script = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(4, 14)
            .default_value(text)
    });
    let view = cx.new(|_| Review {
        shell,
        conn,
        project_id: project_id.into(),
        was,
        script,
        hidden,
        form: Form::default(),
        focus_script: true,
    });
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    let spec = form::Spec {
        id: "setup-review",
        title: "Setup détecté".into(),
        submit: "Enregistrer le setup local",
    };
    form::show(spec, view, window, cx);
}

struct Review {
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    project_id: String,
    /// Réglages de la carte : un setup local écrit depuis n'est pas écrasé sans le dire.
    was: v1::ProjectSettings,
    script: Entity<TextareaState>,
    /// Caractères cachés du script détecté, montrés échappés.
    hidden: usize,
    form: Form,
    focus_script: bool,
}

impl FormView for Review {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let script = self.script.read(cx).value().to_string();
        if script.trim().is_empty() {
            self.form.error = Some("Script vide".into());
            return cx.notify();
        }
        let set = v1::ProjectSettingsSet {
            project_id: self.project_id.clone(),
            local_setup: Some(script),
            ..Default::default()
        };
        let (conn, shell, id) = (
            self.conn.clone(),
            self.shell.clone(),
            self.project_id.clone(),
        );
        let was = self.was.clone();
        let save = async move { save(&conn, set, was, None).await };
        let saved = move |(), _: &mut Window, cx: &mut App| written(&shell, &id, cx);
        form::send(self, "Setup non enregistré", save, saved, window, cx);
    }

    fn told(&mut self, was: v1::ProjectSettings) {
        self.was = was;
    }
}

impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_script) {
            self.script.update(cx, |i, cx| i.focus(window, cx));
        }
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        // Au-delà de la zone, le reste se fait défiler : sa longueur le dit.
        let script = self.script.read(cx).value();
        let count = script.lines().count();
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ce champ.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(div().text_sm().text_color(muted).child(
                "Relisez-le : enregistré, il s'exécute dans les nouveaux espaces du projet sans demander d'approbation.",
            ))
            .children(trust::hidden_text(self.hidden).map(|h| {
                div()
                    .debug_selector(|| "trust-hidden".into())
                    .text_sm()
                    .text_color(danger)
                    .child(h)
            }))
            .children((self.hidden > 0).then(|| {
                div()
                    .debug_selector(|| "setup-review-escaped".into())
                    .text_sm()
                    .text_color(danger)
                    .child("Enregistré tel qu'affiché ici : il ne fera pas ce que fait celui du dépôt.")
            }))
            .child(
                div()
                    .debug_selector(move || format!("setup-review-lines-{count}"))
                    .text_sm()
                    .text_color(muted)
                    .child(trust::lines(&script)),
            )
            .child(Textarea::new(&self.script).aria_label("Script de setup"))
            .children(self.form.error_el("setup-review", cx))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Duration;

    use gpui::{TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::sidebar::new_workspace::tests::{
        Asked, WORKTREE, click, dialog_open, fake_with, frame, round_trip, shell_on, wait_for,
    };

    thread_local! {
        /// Dernier dialogue ouvert.
        pub(super) static OPEN: RefCell<Option<Entity<Review>>> = const { RefCell::new(None) };
    }

    fn detected() -> v1::ProjectSettings {
        v1::ProjectSettings {
            detected_setup: "pnpm install".into(),
            detected_setup_source: "lockfile".into(),
            setup_run_policy: "run-by-default".into(),
            ..Default::default()
        }
    }

    /// Coquille sur `w2` (projet `orca`), dont les réglages lus sont `s`.
    fn with(
        cx: &mut TestAppContext,
        s: v1::ProjectSettings,
    ) -> (
        Entity<Shell>,
        Arc<Connection>,
        Asked,
        tempfile::TempDir,
        &mut VisualTestContext,
    ) {
        let now = s.clone();
        let (conn, dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectSettingsGet(_) => Some(Reply::ProjectSettings(now.clone())),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        put(&shell, s, cx);
        (shell, conn, asked, dir, cx)
    }

    fn put(shell: &Entity<Shell>, s: v1::ProjectSettings, cx: &mut VisualTestContext) {
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_settings("p-orca", s, cx));
        frame(cx);
    }

    fn shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("setup-invite").is_some()
    }

    fn saved(asked: &Asked) -> Vec<v1::ProjectSettingsSet> {
        let asked = asked.lock().unwrap();
        let set = |m: &Method| match m {
            Method::ProjectSettingsSet(s) => Some(s.clone()),
            _ => None,
        };
        asked.iter().filter_map(set).collect()
    }

    #[gpui::test]
    fn invite_shown_only_without_setup(cx: &mut TestAppContext) {
        let (shell, _conn, _asked, _dir, cx) = with(cx, detected());
        assert!(shown(cx));
        type Change = fn(&mut v1::ProjectSettings);
        let hiding: [(&str, Change); 6] = [
            ("rien de détecté", |s| s.detected_setup.clear()),
            ("écartée", |s| s.setup_invite_dismissed = true),
            ("setup local", |s| s.local_setup = "make".into()),
            ("setup du fichier", |s| s.file_setup = "make".into()),
            ("fichier invalide", |s| s.file_error = "ligne 3".into()),
            ("fichier seulement", |s| {
                s.command_source = "shared-only".into()
            }),
        ];
        for (why, change) in hiding {
            let mut s = detected();
            change(&mut s);
            put(&shell, s, cx);
            assert!(!shown(cx), "{why}");
        }
        put(&shell, detected(), cx);
        assert!(shown(cx));
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        for (space, there) in [("api", false), ("", false), ("w10", true)] {
            shell.update_in(cx, |s, window, cx| {
                s.activate_workspace(space, false, window, cx)
            });
            frame(cx);
            assert_eq!(shown(cx), there, "espace {space:?}");
        }
        projects.update(cx, |m, cx| m.set_status(ProjectsStatus::Offline, cx));
        frame(cx);
        assert!(!shown(cx), "hors ligne");
        projects.update(cx, |m, cx| {
            m.set_status(ProjectsStatus::Ready, cx);
            let mut snap = m.snapshot().unwrap().clone();
            snap.projects[0].kind = "folder".into();
            m.set_snapshot(snap, cx);
        });
        frame(cx);
        assert!(!shown(cx), "projet dossier");
    }

    /// Deux fenêtres, deux projets : la carte suit l'espace de sa fenêtre, pas le dernier activé de
    /// l'app (modèle partagé). L'autre fenêtre est figurée par le modèle (son activation) puis par
    /// l'espace de la barre.
    #[gpui::test]
    fn invite_follows_window_space(cx: &mut TestAppContext) {
        let (shell, _conn, _asked, _dir, cx) = with(cx, detected());
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        // B active `api` (autre projet, sans setup détecté).
        projects.update(cx, |m, cx| {
            m.set_active("api", cx);
            let id = m.project_of("api").unwrap().id.clone();
            m.set_settings(&id, v1::ProjectSettings::default(), cx);
        });
        frame(cx);
        assert!(shown(cx), "A sur w2 garde l'invite de son projet");
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        sidebar.update(cx, |v, cx| v.set_active(Some("api".into()), cx));
        frame(cx);
        assert!(!shown(cx), "une fenêtre sur api n'a pas l'invite de w2");
    }

    /// « Revoir » : le script entier, modifiable ; « Enregistrer le setup local » n'envoie que lui.
    #[gpui::test]
    fn review_saves_local_setup(cx: &mut TestAppContext) {
        let mut s = detected();
        s.detected_setup = "pnpm install\r\n\tpnpm build".into();
        let (_shell, _conn, asked, _dir, cx) = with(cx, s);
        click(cx, "setup-invite-review");
        assert!(dialog_open(cx));
        assert!(cx.debug_bounds("trust-hidden").is_none());
        let view = OPEN.with(|c| c.borrow().clone()).unwrap();
        let script = view.read_with(cx, |v, _| v.script.clone());
        let text = script.read_with(cx, |i, _| i.value().to_string());
        assert_eq!(text, "pnpm install\n\tpnpm build", "tabulation gardée");
        assert!(cx.debug_bounds("setup-review-lines-2").is_some());
        assert!(cx.debug_bounds("setup-review-escaped").is_none());
        // Le script a le focus ; Entrée y ajoute une ligne et n'enregistre pas.
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("make");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("make test");
        frame(cx);
        assert!(dialog_open(cx) && saved(&asked).is_empty());
        click(cx, "setup-review-submit");
        wait_for(cx, "enregistré", |cx| !dialog_open(cx));
        let expected = v1::ProjectSettingsSet {
            project_id: "p-orca".into(),
            local_setup: Some("make\nmake test".into()),
            ..Default::default()
        };
        assert_eq!(saved(&asked), [expected]);
    }

    /// Setup local écrit ailleurs depuis la carte : gardé, et dit ; enregistrer de nouveau l'écrase.
    #[gpui::test]
    fn setup_written_elsewhere_is_told(cx: &mut TestAppContext) {
        let mut now = detected();
        now.local_setup = "make".into();
        let (shell, _conn, asked, _dir, cx) = with(cx, now);
        put(&shell, detected(), cx);
        click(cx, "setup-invite-review");
        click(cx, "setup-review-submit");
        wait_for(cx, "refusé", |cx| {
            cx.debug_bounds("setup-review-error").is_some()
        });
        let view = OPEN.with(|c| c.borrow().clone()).unwrap();
        let error = view.read_with(cx, |v, _| v.form.error.clone()).unwrap();
        assert!(error.contains("« Script de setup »"), "{error}");
        assert!(dialog_open(cx) && saved(&asked).is_empty());
        click(cx, "setup-review-submit");
        wait_for(cx, "enregistré", |cx| !dialog_open(cx));
        assert_eq!(
            saved(&asked)[0].local_setup.as_deref(),
            Some("pnpm install")
        );
    }

    /// Script du dépôt aux caractères cachés : échappés dans la zone, et comptés. Vide : refusé.
    #[gpui::test]
    fn review_shows_hidden_characters(cx: &mut TestAppContext) {
        let mut s = detected();
        s.detected_setup = "npm ci\u{202e}".into();
        let (_shell, conn, asked, _dir, cx) = with(cx, s);
        click(cx, "setup-invite-review");
        assert!(cx.debug_bounds("trust-hidden").is_some());
        assert!(cx.debug_bounds("setup-review-escaped").is_some());
        assert!(cx.debug_bounds("setup-review-lines-1").is_some());
        let view = OPEN.with(|c| c.borrow().clone()).unwrap();
        let script = view.read_with(cx, |v, _| v.script.clone());
        assert_eq!(script.read_with(cx, |i, _| i.value()), "npm ci\\u{202e}");
        cx.update(|window, cx| script.update(cx, |i, cx| i.set_value(" \n", window, cx)));
        click(cx, "setup-review-submit");
        round_trip(cx, &conn, &asked);
        assert!(dialog_open(cx) && saved(&asked).is_empty());
        assert!(cx.debug_bounds("setup-review-error").is_some());
    }

    /// « Ignorer » : écartée pour ce projet ; les réglages relus, la carte part.
    #[gpui::test]
    fn ignore_dismisses(cx: &mut TestAppContext) {
        let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = gone.clone();
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectSettingsGet(g) if g.project_id == "p-orca" => {
                Some(Reply::ProjectSettings(v1::ProjectSettings {
                    setup_invite_dismissed: seen.load(std::sync::atomic::Ordering::Relaxed),
                    ..detected()
                }))
            }
            Method::ProjectSettingsSet(_) => {
                seen.store(true, std::sync::atomic::Ordering::Relaxed);
                None
            }
            Method::LayoutGet(_) => Some(Reply::Layout(v1::Layout::default())),
            Method::TerminalList(_) => Some(Reply::Terminals(Default::default())),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        // Modèle relié : les réglages du projet affiché sont lus avec l'instantané.
        projects
            .update(cx, |m, cx| m.connected(conn.clone(), cx))
            .detach();
        wait_for(cx, "carte", shown);
        click(cx, "setup-invite-ignore");
        wait_for(cx, "carte partie", |cx| !shown(cx));
        let expected = v1::ProjectSettingsSet {
            project_id: "p-orca".into(),
            setup_invite_dismissed: Some(true),
            ..Default::default()
        };
        assert_eq!(saved(&asked), [expected]);
        assert!(!dialog_open(cx));
        // Autre projet affiché : ses réglages sont demandés à leur tour.
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("api", false, window, cx)
        });
        wait_for(cx, "réglages d'api demandés", |_| {
            let api =
                |m: &Method| matches!(m, Method::ProjectSettingsGet(g) if g.project_id == "p-api");
            asked.lock().unwrap().iter().any(api)
        });
    }

    /// Focus sur un bouton de la carte, une carte d'espace choisie : ⌫ et Suppr ne font rien (C12).
    #[gpui::test]
    fn delete_keys_ignored_on_the_card(cx: &mut TestAppContext) {
        let (shell, _conn, asked, _dir, cx) = with(cx, detected());
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        sidebar.update(cx, |v, _| v.selected = Some("ws:w10".into()));
        let list = sidebar.read_with(cx, |v, _| v.focus_handle().clone());
        cx.update(|window, cx| {
            window.focus(&list, cx);
            window.focus_next(cx);
        });
        frame(cx);
        cx.update(|window, cx| assert!(!list.contains_focused(window, cx)));
        for key in ["backspace", "delete"] {
            cx.simulate_keystrokes(key);
            frame(cx);
        }
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        let check = |m: &Method| matches!(m, Method::WorkspaceDeleteCheck(_));
        assert!(!dialog_open(cx) && !asked.lock().unwrap().iter().any(check));
        // C'était bien « Revoir » : Entrée l'ouvre.
        crate::sidebar::new_workspace::tests::press(cx, "enter");
        assert!(cx.debug_bounds("setup-review-submit").is_some());
    }
}
