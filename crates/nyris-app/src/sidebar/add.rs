//! Ajouter un projet par son chemin, créer un dépôt (spec J3 §5.6). Le démon fait foi : l'espace
//! racine n'est affiché qu'une fois relu dans son instantané.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, AsyncWindowContext, Context, Entity, PathPromptOptions, Subscription,
    WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};

use super::trust::{enter_presses_the_button, enter_runs, first_focus};
use super::{call, error_text, project_conn, root_workspace};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Nom d'un dépôt à créer dans un dossier parent (Orca, `repo-creation-handlers.ts`) : un seul
/// composant de chemin.
pub fn validate_repo_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err("Nom invalide : ni / ni \\, ni . ou ..");
    }
    Ok(())
}

fn failed(message: String, cx: &mut App) {
    show_toast(Notification::error(message).title("Projet non ajouté"), cx);
}

/// « Ajouter un projet… » (⌘O) : un dossier choisi, déclaré au démon. Démon injoignable : rien
/// n'est demandé.
pub fn add_project(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Ajouter".into()),
    });
    cx.spawn_in(window, async move |shell, cx| {
        let path = match picked.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                cx.update(|_, cx| failed(e.to_string(), cx)).ok();
                None
            }
            _ => None,
        };
        if let Some(path) = path {
            add_path(shell, conn, path, false, cx).await;
        }
    })
    .detach();
}

/// Déclare `path` (`as_folder` : comme simple dossier). Pas un dépôt git : on propose de l'ajouter
/// comme dossier ; autre refus : un toast.
pub(super) async fn add_path(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    path: PathBuf,
    as_folder: bool,
    cx: &mut AsyncWindowContext,
) {
    let added = {
        let (conn, path) = (conn.clone(), path.to_string_lossy().into_owned());
        call(cx, async move { conn.project_add(&path, as_folder).await }).await
    };
    match added {
        Ok(created) => show_created(shell, conn, created, cx).await,
        Err(ClientError::Daemon(e)) if e.code == "not_a_git_repository" && !as_folder => {
            cx.update(|window, cx| offer_folder(shell, conn, path, window, cx))
                .ok();
        }
        Err(e) => {
            cx.update(|_, cx| failed(error_text(&e), cx)).ok();
        }
    }
}

/// « <nom> n'est pas un dépôt git. » : « Ajouter comme dossier », focalisé à l'ouverture (Entrée le
/// presse), ou « Annuler » (Échap).
fn offer_folder(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    path: PathBuf,
    window: &mut Window,
    cx: &mut App,
) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let add = Arc::new(move |window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        let (shell, conn, path) = (shell.clone(), conn.clone(), path.clone());
        window
            .spawn(cx, async move |cx| {
                add_path(shell, conn, path, true, cx).await
            })
            .detach();
    });
    let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
    let focus = first_focus(&confirm);
    window.open_alert_dialog(cx, move |alert, window, cx| {
        focus(window, cx);
        let (button, enter) = (add.clone(), add.clone());
        alert
            .title(format!("{name} n'est pas un dépôt git."))
            .description("Il peut être ajouté comme simple dossier, sans branches ni worktrees.")
            .keyboard(true)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("add-folder-cancel")
                            .label("Annuler")
                            .track_focus(&cancel)
                            .debug_selector(|| "add-folder-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("add-folder-confirm")
                            .label("Ajouter comme dossier")
                            .primary()
                            .track_focus(&confirm)
                            .debug_selector(|| "add-folder-confirm".into())
                            .on_click(move |_, window, cx| button(window, cx)),
                    ),
            )
            .on_ok(enter_runs(&cancel, move |window, cx| enter(window, cx)))
    });
}

/// Projet déclaré : instantané relu et repris par la barre, puis son espace racine affiché, focus
/// à son panneau ; déjà déclaré : un toast le dit.
async fn show_created(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    created: v1::Created,
    cx: &mut AsyncWindowContext,
) {
    let listed = call(cx, async move { conn.project_list().await }).await;
    shell
        .update_in(cx, |shell, window, cx| {
            match listed {
                Ok(snapshot) => {
                    let root = root_workspace(&snapshot, &created.id).map(|w| w.id.clone());
                    shell
                        .projects
                        .update(cx, |m, cx| m.take_snapshot(snapshot, cx));
                    if let Some(root) = root {
                        shell.activate_workspace(&root, true, window, cx);
                    }
                }
                Err(e) => show_toast(
                    Notification::error(error_text(&e)).title("Projet ajouté, liste non relue"),
                    cx,
                ),
            }
            if created.already_known {
                struct AlreadyKnown;
                show_toast(
                    Notification::info("Projet déjà déclaré").id::<AlreadyKnown>(),
                    cx,
                );
            }
        })
        .ok();
}

/// « Créer un dépôt… » : dialogue du dossier parent (le dossier personnel par défaut) et du nom.
pub fn create_repository(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let home = std::env::home_dir()
        .map(|h| h.display().to_string())
        .unwrap_or_default();
    open_create(cx.weak_entity(), conn, home, window, cx);
}

/// Dialogue « Créer un dépôt » : Entrée et ⌘Entrée dans un champ créent, sur un bouton elles le
/// pressent, Échap ferme ; une erreur s'affiche sous le nom, le dialogue reste ouvert.
fn open_create(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    parent: String,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| CreateRepo::new(shell, conn, parent, window, cx));
    #[cfg(test)]
    tests::CREATE.with(|c| *c.borrow_mut() = Some(view.clone()));
    let shown = view.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let view = shown.clone();
        let button_view = view.clone();
        let busy = view.read(cx).busy;
        dialog
            .title("Créer un dépôt")
            .keyboard(true)
            .w(px(480.))
            .child(view.clone())
            .on_ok(enter_presses_the_button)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("create-repo-cancel")
                            .label("Annuler")
                            .debug_selector(|| "create-repo-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("create-repo-confirm")
                            .label("Créer")
                            .primary()
                            .loading(busy)
                            .debug_selector(|| "create-repo-confirm".into())
                            .on_click(move |_, window, cx| {
                                button_view.update(cx, |v, cx| v.submit(window, cx))
                            }),
                    ),
            )
    });
}

pub(crate) struct CreateRepo {
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    pub(crate) parent: Entity<InputState>,
    pub(crate) name: Entity<InputState>,
    /// Nom refusé ici ou par le démon, sous le champ « Nom ».
    pub(crate) error: Option<String>,
    /// Création en route : Entrée ne la relance pas.
    busy: bool,
    /// « Nom » prend le focus à la première image (sinon le dialogue le donne au premier champ).
    focus_name: bool,
    _subs: [Subscription; 2],
}

impl CreateRepo {
    fn new(
        shell: WeakEntity<Shell>,
        conn: Arc<Connection>,
        parent: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let parent = cx.new(|cx| InputState::new(window, cx).default_value(parent));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("mon-projet"));
        // Entrée ou ⌘Entrée dans un champ ; sur un bouton, elle le presse (`on_ok`).
        fn on_input(
            v: &mut CreateRepo,
            _: &Entity<InputState>,
            e: &InputEvent,
            window: &mut Window,
            cx: &mut Context<CreateRepo>,
        ) {
            match e {
                InputEvent::PressEnter { .. } => v.submit(window, cx),
                InputEvent::Change if v.error.is_some() => {
                    v.error = None;
                    cx.notify();
                }
                _ => {}
            }
        }
        let subs = [
            cx.subscribe_in(&parent, window, on_input),
            cx.subscribe_in(&name, window, on_input),
        ];
        Self {
            shell,
            conn,
            parent,
            name,
            error: None,
            busy: false,
            focus_name: true,
            _subs: subs,
        }
    }

    /// Nom vérifié ici, puis `project_create` ; créé : dialogue fermé, racine affichée.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let name = self.name.read(cx).value().trim().to_owned();
        let parent = self.parent.read(cx).value().trim().to_owned();
        if let Err(rule) = validate_repo_name(&name) {
            self.error = Some(rule.into());
            cx.notify();
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let (shell, conn) = (self.shell.clone(), self.conn.clone());
        cx.spawn_in(window, async move |this, cx| {
            let created = {
                let conn = conn.clone();
                call(
                    cx,
                    async move { conn.project_create(&parent, &name, "").await },
                )
                .await
            };
            match created {
                Ok(created) => {
                    // Fermé entre-temps (Échap) : le dialogue du dessus n'est pas le nôtre.
                    if this.upgrade().is_some() {
                        cx.update(|window, cx| window.close_dialog(cx)).ok();
                    }
                    show_created(shell, conn, created, cx).await;
                }
                Err(e) => {
                    this.update(cx, |v, cx| {
                        v.busy = false;
                        v.error = Some(error_text(&e));
                        cx.notify();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

    /// « Choisir… » : le dossier choisi remplace le parent.
    fn choose_parent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parent = self.parent.clone();
        choose_folder(window, cx, move |path, window, cx| {
            parent.update(cx, |i, cx| i.set_value(path, window, cx))
        });
    }
}

/// Sélecteur de dossier ; `then` reçoit celui choisi.
pub(crate) fn choose_folder(
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(String, &mut Window, &mut App) + 'static,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Choisir".into()),
    });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            cx.update(|window, cx| then(path.display().to_string(), window, cx))
                .ok();
        })
        .detach();
}

impl Render for CreateRepo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_name) {
            self.name.update(cx, |i, cx| i.focus(window, cx));
        }
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ces champs.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(label("Dossier parent"))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.parent).aria_label("Dossier parent")),
                    )
                    .child(
                        Button::new("create-repo-choose")
                            .label("Choisir…")
                            .debug_selector(|| "create-repo-choose".into())
                            .on_click(cx.listener(|v, _, window, cx| v.choose_parent(window, cx))),
                    ),
            )
            .child(label("Nom"))
            .child(Input::new(&self.name).aria_label("Nom"))
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "create-repo-error".into())
                    .text_sm()
                    .text_color(danger)
                    .child(error)
            }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;

    use super::*;
    use crate::sidebar::new_workspace::tests::{
        WORKTREE, dialog_open, fake_with, frame, press, round_trip, shell_on, wait_for,
    };

    thread_local! {
        /// Dernier dialogue « Créer un dépôt » ouvert.
        pub(crate) static CREATE: RefCell<Option<Entity<CreateRepo>>> = const { RefCell::new(None) };
    }

    #[test]
    fn repo_name_rules() {
        for bad in ["", ".", "..", "a/b", "a\\b"] {
            assert_eq!(
                validate_repo_name(bad),
                Err("Nom invalide : ni / ni \\, ni . ou .."),
                "{bad:?}"
            );
        }
        for good in ["neuf", "é-1"] {
            assert_eq!(validate_repo_name(good), Ok(()), "{good:?}");
        }
    }

    /// Entrée à l'ouverture ajoute ; sur « Annuler » focalisé, elle n'ajoute rien.
    #[gpui::test]
    fn enter_on_cancel_adds_no_folder(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let open = |cx: &mut gpui::VisualTestContext| {
            let (shell, conn) = (shell.downgrade(), conn.clone());
            cx.update(|window, cx| offer_folder(shell, conn, "/r/notes".into(), window, cx));
            frame(cx);
        };
        let added = |m: &Method| matches!(m, Method::ProjectAdd(a) if a.as_folder);
        open(cx);
        press(cx, "shift-tab");
        press(cx, "enter");
        assert!(!dialog_open(cx));
        round_trip(cx, &conn, &asked);
        assert!(!asked.lock().unwrap().iter().any(added));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        open(cx);
        press(cx, "enter");
        wait_for(cx, "ajouté", |_| asked.lock().unwrap().iter().any(added));
        round_trip(cx, &conn, &asked);
        let sent = asked.lock().unwrap().iter().filter(|m| added(m)).count();
        assert_eq!(sent, 1);
    }

    /// Entrée sur « Choisir… » ouvre le sélecteur de dossier, sans créer.
    #[gpui::test]
    fn enter_on_choose_picks_a_parent(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let (weak, link) = (shell.downgrade(), conn.clone());
        cx.update(|window, cx| open_create(weak, link, "/r".into(), window, cx));
        frame(cx);
        cx.simulate_keystrokes("a");
        press(cx, "shift-tab");
        press(cx, "enter");
        assert!(cx.did_prompt_for_paths());
        round_trip(cx, &conn, &asked);
        let created = |m: &Method| matches!(m, Method::ProjectCreate(_));
        assert!(dialog_open(cx) && !asked.lock().unwrap().iter().any(created));
    }

    /// « Créer un dépôt » : Entrée dans « Nom » crée ; sur « Annuler » focalisé, elle ferme sans créer.
    #[gpui::test]
    fn enter_on_cancel_creates_nothing(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let created = |m: &Method| matches!(m, Method::ProjectCreate(c) if c.name == "a");
        for cancel in [true, false] {
            let (weak, link) = (shell.downgrade(), conn.clone());
            cx.update(|window, cx| open_create(weak, link, "/r".into(), window, cx));
            frame(cx);
            cx.simulate_keystrokes("a");
            if cancel {
                press(cx, "tab");
            }
            press(cx, "enter");
            assert_eq!(!dialog_open(cx), cancel);
            round_trip(cx, &conn, &asked);
            assert_eq!(asked.lock().unwrap().iter().any(created), !cancel);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            frame(cx);
        }
    }
}

/// Sur un vrai démon, par la coquille (commande, sélecteur de dossier simulé, dialogues).
#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::{Focusable as _, Modifiers, TestAppContext};

    use super::*;
    use crate::commands::{AddProject, CreateRepository};
    use crate::sidebar::model::ProjectsStatus;
    use crate::test_support::{Harness, git_repo, init, open_shell, wait};

    /// Coquille branchée au démon du test, barre prête.
    fn ready(cx: &mut TestAppContext) -> Option<(Harness<'_>, Entity<Shell>)> {
        let (daemon, conn) = init(cx)?;
        let (mut h, shell) = open_shell(cx, daemon, conn);
        wait(&mut h, "barre prête, connectée", |h| {
            shell.read_with(h.cx, |s, cx| {
                s.connection(cx).is_some() && s.projects.read(cx).status() == ProjectsStatus::Ready
            })
        });
        // Le premier panneau de « Hors projet » prend le focus à son chargement : attendu, il ne le
        // reprend pas à un dialogue ouvert ensuite.
        wait(&mut h, "premier panneau", |h| h.panes().len() == 1);
        let first = h.panes()[0].clone();
        wait(&mut h, "premier panneau focalisé", |h| h.focused(&first));
        Some((h, shell))
    }

    /// Projet nommé `name` de l'instantané de la barre, et l'espace affiché.
    fn shown(h: &mut Harness, shell: &Entity<Shell>, name: &str) -> Option<(v1::Project, String)> {
        shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            let project = snap.projects.iter().find(|p| p.name == name)?.clone();
            let root = root_workspace(snap, &project.id)?;
            (s.current_space(cx) == root.id).then(|| (project, root.id.clone()))
        })
    }

    /// Le sélecteur de dossier s'ouvre ; il rend `path`.
    fn pick(h: &mut Harness, path: PathBuf) {
        wait(h, "sélecteur ouvert", |h| h.cx.did_prompt_for_paths());
        h.cx.simulate_path_prompt_response(move |o| {
            assert!(o.directories && !o.files && !o.multiple, "{o:?}");
            assert_eq!(o.prompt.as_deref(), Some("Ajouter"));
            Some(vec![path])
        });
    }

    fn click(h: &mut Harness, selector: &'static str) {
        let b = h.cx.debug_bounds(selector).expect(selector);
        h.cx.simulate_click(b.center(), Modifiers::none());
    }

    /// ⌘O, dépôt choisi : déclaré, sa racine affichée.
    #[gpui::test]
    fn add_project_by_path_activates_root(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let Some((mut h, shell)) = ready(cx) else {
            return;
        };
        h.cx.dispatch_action(AddProject);
        pick(&mut h, repo);
        wait(&mut h, "racine du dépôt affichée", |h| {
            shown(h, &shell, "repo").is_some()
        });
        let (project, _) = shown(&mut h, &shell, "repo").unwrap();
        assert_eq!(project.kind, "git");
    }

    /// Dossier sans git : le dialogue propose de l'ajouter comme dossier ; accepté, projet
    /// `folder` affiché.
    #[gpui::test]
    fn add_non_git_offers_folder(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("notes");
        std::fs::create_dir(&plain).unwrap();
        let Some((mut h, shell)) = ready(cx) else {
            return;
        };
        h.cx.dispatch_action(AddProject);
        pick(&mut h, plain);
        wait(&mut h, "dialogue ouvert", |h| {
            h.cx.update(|window, cx| window.has_active_dialog(cx))
        });
        click(&mut h, "add-folder-confirm");
        wait(&mut h, "dossier affiché", |h| {
            shown(h, &shell, "notes").is_some()
        });
        let (project, _) = shown(&mut h, &shell, "notes").unwrap();
        assert_eq!(project.kind, "folder");
    }

    /// Ouvert depuis la liste de la barre (C7) : le nom se tape, espace compris ; un nom refusé
    /// s'affiche sous le champ, dialogue ouvert ; ⌘Entrée crée `neuf` (`.git` présent) et sa
    /// racine s'affiche.
    #[gpui::test]
    fn create_repository_creates_and_activates(cx: &mut TestAppContext) {
        let parent = tempfile::tempdir().unwrap();
        let Some((mut h, shell)) = ready(cx) else {
            return;
        };
        let list = shell.read_with(h.cx, |s, cx| s.sidebar.read(cx).focus_handle().clone());
        h.cx.update(|window, cx| window.focus(&list, cx));
        h.cx.dispatch_action(CreateRepository);
        wait(&mut h, "dialogue ouvert", |h| {
            h.cx.update(|window, cx| window.has_active_dialog(cx))
        });
        let view = tests::CREATE
            .with(|c| c.borrow().clone())
            .expect("dialogue");
        let (name, parent_input) = view.read_with(h.cx, |v, _| (v.name.clone(), v.parent.clone()));
        let home = std::env::home_dir().unwrap().display().to_string();
        assert_eq!(
            parent_input.read_with(h.cx, |i, _| i.value().to_string()),
            home
        );
        wait(&mut h, "« Nom » focalisé", |h| {
            h.cx.update(|window, cx| name.read(cx).focus_handle(cx).is_focused(window))
        });
        h.cx.simulate_keystrokes("a space b");
        assert_eq!(name.read_with(h.cx, |i, _| i.value().to_string()), "a b");

        let set = |h: &mut Harness, input: &Entity<InputState>, value: String| {
            h.cx.update(|window, cx| input.update(cx, |i, cx| i.set_value(value, window, cx)));
        };
        set(&mut h, &parent_input, parent.path().display().to_string());
        set(&mut h, &name, "a/b".into());
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "nom refusé", |h| {
            h.cx.debug_bounds("create-repo-error").is_some()
        });
        assert!(h.cx.update(|window, cx| window.has_active_dialog(cx)));

        set(&mut h, &name, "neuf".into());
        let submit = if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        };
        h.cx.simulate_keystrokes(submit);
        wait(&mut h, "dépôt affiché", |h| {
            shown(h, &shell, "neuf").is_some()
        });
        assert!(parent.path().join("neuf/.git").exists());
        assert!(!h.cx.update(|window, cx| window.has_active_dialog(cx)));
    }
}
