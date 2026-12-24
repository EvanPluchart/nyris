//! « Cloner un dépôt » (spec J3 §5.6) : une URL, un dossier parent et un nom, proposé par le démon. Le
//! clonage est une opération : sa ligne en attente vient de l'instantané, et le projet cloné
//! s'affiche à la fin si l'utilisateur n'a pas changé d'espace.
//!
//! L'URL peut porter un mot de passe : jamais écrite dans un document ni un journal, et masquée
//! (`sidebar::mask`) partout où le démon la redonne.

use std::path::{Path, is_separator};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Subscription, Task, WeakEntity, Window,
    div, prelude::*,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::operation_done::Outcome;
use nyris_runtime::client::{ClientError, CloneReply, Connection};

use super::add::{choose_folder, validate_repo_name};
use super::form::{self, Form, FormView};
use super::operations::{self, Claim};
use super::{call, model, new_workspace, project_conn, root_workspace};
use crate::shell::Shell;

/// Nom proposé relu après la dernière frappe.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// Clé de `ui.sidebar` : dernier dossier parent d'un clonage accepté.
const PARENT: &str = "cloneParent";

/// « Cloner un dépôt… » (gestionnaire racine) : rien sous un dialogue ; hors ligne ou démon trop
/// ancien, un toast.
pub fn clone_repository(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
        return;
    }
    if let Some(conn) = project_conn(shell, cx) {
        let supported = model::worktree_supported(&conn);
        open(shell, conn, supported, window, cx);
    }
}

/// `supported` : l'appelant a vu `CAP_WORKTREE` (C13) ; sinon un toast.
fn open(
    shell: &Shell,
    conn: Arc<Connection>,
    supported: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if !supported {
        return operations::unavailable(cx);
    }
    let last = shell.projects.read(cx).doc().raw.get(PARENT).cloned();
    let parent = last
        .as_ref()
        .and_then(|p| p.as_str())
        .filter(|p| Path::new(p).is_dir())
        .map(str::to_owned)
        .or_else(|| Some(std::env::home_dir()?.join("projects").display().to_string()))
        .unwrap_or_default();
    let shell = cx.weak_entity();
    let view = cx.new(|cx| CloneRepo::new(shell, conn, parent, window, cx));
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    let spec = form::Spec {
        id: "clone",
        title: "Cloner un dépôt".into(),
        submit: "Cloner",
    };
    form::show(spec, view, window, cx);
}

/// `path`, son `~` de tête remplacé par `home`.
fn expand(path: &str, home: Option<&Path>) -> String {
    match (path.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home.display().to_string(),
        (Some(rest), Some(home)) if rest.starts_with(is_separator) => home
            .join(rest.trim_start_matches(is_separator))
            .display()
            .to_string(),
        _ => path.to_owned(),
    }
}

struct CloneRepo {
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    url: Entity<InputState>,
    parent: Entity<InputState>,
    name: Entity<InputState>,
    /// Nom proposé pour l'URL et le parent affichés : en indice, et envoyé si « Nom » est vide.
    proposed: String,
    plan: Task<()>,
    form: Form,
    /// « URL » prend le focus à la première image.
    focus_url: bool,
    _subs: Vec<Subscription>,
}

impl CloneRepo {
    fn new(
        shell: WeakEntity<Shell>,
        conn: Arc<Connection>,
        parent: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = cx.new(|cx| InputState::new(window, cx).placeholder("https://… ou git@…"));
        let parent = cx.new(|cx| InputState::new(window, cx).default_value(parent));
        let name = cx.new(|cx| InputState::new(window, cx));
        let subs = [&url, &parent, &name].map(|input| {
            cx.subscribe_in(input, window, |v, input, e: &InputEvent, window, cx| {
                match e {
                    // Entrée ou ⌘Entrée dans un champ ; sur un bouton, elle le presse.
                    InputEvent::PressEnter { .. } => v.submit(window, cx),
                    InputEvent::Change => {
                        v.form.error = None;
                        if *input != v.name {
                            v.propose(window, cx);
                        }
                        cx.notify();
                    }
                    _ => {}
                }
            })
        });
        Self {
            shell,
            conn,
            url,
            parent,
            name,
            proposed: String::new(),
            plan: Task::ready(()),
            form: Form::default(),
            focus_url: true,
            _subs: subs.into(),
        }
    }

    /// Requête d'après les champs, ou ce qui l'empêche ; « Nom » vide : le nom proposé, sinon au
    /// démon de le tirer de l'URL.
    fn request(&self, cx: &App) -> Result<v1::ProjectClone, &'static str> {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (url, name) = (text(&self.url), text(&self.name));
        let parent = expand(&text(&self.parent), std::env::home_dir().as_deref());
        if url.is_empty() {
            return Err("URL vide");
        }
        // Une espace couperait en deux le mot que `mask` cache.
        if url.contains('@') && url.contains(char::is_whitespace) {
            return Err("URL invalide : une espace s'y écrit %20");
        }
        if !Path::new(&parent).is_absolute() {
            return Err("Dossier parent : un chemin absolu, ou qui commence par ~/");
        }
        if !name.is_empty() {
            validate_repo_name(&name)?;
        }
        Ok(v1::ProjectClone {
            url,
            parent,
            name: if name.is_empty() {
                self.proposed.clone()
            } else {
                name
            },
            dry_run: false,
        })
    }

    /// URL ou parent changé : le nom proposé ne vaut plus ; un autre est demandé après `DEBOUNCE`. Un
    /// refus se tait (URL à moitié tapée) : « Cloner » le dira.
    fn propose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_proposed(String::new(), window, cx);
        self.plan = Task::ready(());
        let Ok(req) = self.request(cx) else {
            return;
        };
        let ask = v1::ProjectClone {
            name: String::new(),
            dry_run: true,
            ..req
        };
        let conn = self.conn.clone();
        self.plan = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let plan = call(cx, async move { conn.project_clone(ask).await }).await;
            if let Ok(CloneReply::Plan(plan)) = plan {
                this.update_in(cx, |v, window, cx| v.set_proposed(plan.name, window, cx))
                    .ok();
            }
        });
    }

    fn set_proposed(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.proposed = name.clone();
        self.name
            .update(cx, |i, cx| i.set_placeholder(name, window, cx));
    }

    /// « Choisir… » : le dossier choisi remplace le parent.
    fn choose_parent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        choose_folder(window, cx, move |path, window, cx| {
            this.update(cx, |v, cx| {
                v.parent.update(cx, |i, cx| i.set_value(path, window, cx));
                v.propose(window, cx);
            })
            .ok();
        });
    }
}

impl FormView for CloneRepo {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    /// Clonage lancé : le parent est retenu (jamais l'URL) et l'issue réclamée.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let req = match self.request(cx) {
            Ok(req) => req,
            Err(why) => {
                self.form.error = Some(why.into());
                return cx.notify();
            }
        };
        let (shell, conn) = (self.shell.clone(), self.conn.clone());
        let from = shell
            .upgrade()
            .map(|s| s.read(cx).current_space(cx))
            .unwrap_or_default();
        let parent = req.parent.clone();
        let clone = {
            let conn = conn.clone();
            async move {
                match conn.project_clone(req).await.map_err(clone_refusal)? {
                    CloneReply::Started(op_id) => Ok(op_id),
                    CloneReply::Plan(_) => Err(ClientError::Protocol("ClonePlan".into()).into()),
                }
            }
        };
        let started = move |op_id: String, window: &mut Window, cx: &mut App| {
            let then = finish(shell.clone(), conn, window.window_handle(), from);
            shell
                .update(cx, |s, cx| {
                    s.projects.update(cx, |m, cx| {
                        m.update_doc(cx, |d| d.set(PARENT, Some(parent)));
                        m.claim(&op_id, then, cx);
                    })
                })
                .ok();
        };
        form::send(self, "Dépôt non cloné", clone, started, window, cx);
    }
}

/// Refus du démon ; `invalid_parent` y vise le dossier parent, pas un groupe ni un espace (J3d).
fn clone_refusal(e: ClientError) -> form::Refusal {
    match &e {
        ClientError::Daemon(d) if d.code == "invalid_parent" => form::Refusal {
            text: "Dossier parent invalide ou impossible à créer".into(),
            elsewhere: None,
        },
        _ => e.into(),
    }
}

/// Issue d'un clonage lancé ici : avertissements en toast, racine du projet affichée si l'utilisateur
/// est resté sur `from`. Échec : la ligne en attente le montre.
fn finish(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    window: AnyWindowHandle,
    from: String,
) -> Claim {
    Box::new(move |done, cx| {
        let Some(Outcome::Result(result)) = done.outcome else {
            return;
        };
        operations::warnings_toast("Dépôt cloné, avec des avertissements", &result.warnings, cx);
        let root = move |snap: &v1::ProjectSnapshot| {
            root_workspace(snap, &result.project_id).map(|w| w.id.clone())
        };
        new_workspace::show_space(shell, conn, window, from, root, cx);
    })
}

impl Render for CloneRepo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_url) {
            self.url.update(cx, |i, cx| i.focus(window, cx));
        }
        let muted = cx.theme().muted_foreground;
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ces champs.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(label("URL"))
            .child(Input::new(&self.url).aria_label("URL"))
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
                        Button::new("clone-choose")
                            .label("Choisir…")
                            .debug_selector(|| "clone-choose".into())
                            .on_click(cx.listener(|v, _, window, cx| v.choose_parent(window, cx))),
                    ),
            )
            .child(label("Nom"))
            .child(Input::new(&self.name).aria_label("Nom"))
            .children(self.form.error_el("clone", cx))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{Focusable as _, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::commands::CloneRepository;
    use crate::sidebar::delete::tests::finished;
    use crate::sidebar::new_workspace::tests::{
        Asked, WORKTREE, click, dialog_open, fake_with, frame, press, round_trip, shell_on, toasts,
        type_in, wait_for,
    };

    thread_local! {
        /// Dernier dialogue ouvert.
        pub(super) static OPEN: RefCell<Option<Entity<CloneRepo>>> = const { RefCell::new(None) };
    }

    const SECRET: &str = "https://evan:s3cret@h/org/repo.git";

    /// Clonages reçus, à blanc ou non.
    fn clones(asked: &Asked, dry_run: bool) -> Vec<v1::ProjectClone> {
        let asked = asked.lock().unwrap();
        let clone = |m: &Method| match m {
            Method::ProjectClone(c) if c.dry_run == dry_run => Some(c.clone()),
            _ => None,
        };
        asked.iter().filter_map(clone).collect()
    }

    /// Faux démon : à blanc, `repo` ; sinon `then`.
    fn daemon(cx: &mut TestAppContext, then: Reply) -> (Arc<Connection>, tempfile::TempDir, Asked) {
        fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectClone(c) if c.dry_run => Some(Reply::ClonePlan(v1::ClonePlan {
                name: "repo".into(),
                path: format!("{}/repo", c.parent),
            })),
            Method::ProjectClone(_) => Some(then.clone()),
            _ => None,
        })
    }

    fn started() -> Reply {
        Reply::OperationStarted(v1::OperationStarted { op_id: "op".into() })
    }

    /// « Cloner un dépôt… », le parent remplacé par `parent`.
    fn open_on(cx: &mut VisualTestContext, parent: &str) -> Entity<CloneRepo> {
        OPEN.with(|c| c.borrow_mut().take());
        cx.dispatch_action(CloneRepository);
        frame(cx);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue ouvert");
        let field = view.read_with(cx, |v, _| v.parent.clone());
        let parent = parent.to_owned();
        cx.update(|window, cx| field.update(cx, |i, cx| i.set_value(parent, window, cx)));
        view
    }

    /// `text` tapé dans « URL ».
    fn type_url(cx: &mut VisualTestContext, view: &Entity<CloneRepo>, text: &str) {
        let url = view.read_with(cx, |v, _| v.url.clone());
        type_in(cx, &url, "");
        cx.simulate_input(text);
        frame(cx);
    }

    fn proposed(cx: &mut VisualTestContext, view: &Entity<CloneRepo>) {
        cx.executor().advance_clock(DEBOUNCE);
        wait_for(cx, "nom proposé", |cx| {
            view.read_with(cx, |v, _| v.proposed == "repo")
        });
    }

    fn temp() -> String {
        std::env::temp_dir().display().to_string()
    }

    /// L'URL a le focus ; Entrée envoie la requête exacte, avec le nom proposé, ou celui tapé.
    #[gpui::test]
    fn clone_request(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        for (typed, name) in [("", "repo"), ("autre", "autre")] {
            asked.lock().unwrap().clear();
            let view = open_on(cx, &temp());
            let url = view.read_with(cx, |v, _| v.url.clone());
            assert!(cx.update(|window, cx| url.read(cx).focus_handle(cx).is_focused(window)));
            type_url(cx, &view, "  https://h/org/repo.git ");
            proposed(cx, &view);
            let field = view.read_with(cx, |v, _| v.name.clone());
            let hint = field.read_with(cx, |i, _| i.presentation().placeholder().to_string());
            assert_eq!(hint, "repo", "en indice");
            type_in(cx, &field, "");
            cx.simulate_input(typed);
            press(cx, "enter");
            wait_for(cx, "lancé", |cx| !dialog_open(cx));
            let expected = v1::ProjectClone {
                url: "https://h/org/repo.git".into(),
                parent: temp(),
                name: name.into(),
                dry_run: false,
            };
            assert_eq!(clones(&asked, false), [expected]);
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
        }
    }

    /// « Cloner un dépôt… » du menu ⊕ : le menu fermé laisse le focus à l'URL.
    #[gpui::test]
    fn add_menu_leaves_focus_to_the_url(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        OPEN.with(|c| c.borrow_mut().take());
        click(cx, "sidebar-add");
        cx.simulate_keystrokes("down down down enter");
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue ouvert");
        let url = view.read_with(cx, |v, _| v.url.clone());
        assert!(cx.update(|window, cx| url.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("escape");
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        // Le clavier n'est pas perdu : F6 passe encore d'une région à l'autre.
        assert!(cx.update(|window, cx| window.focused(cx).is_some()));
    }

    /// URL changée : le nom proposé pour l'ancienne n'est plus ni montré ni envoyé ; au démon.
    #[gpui::test]
    fn proposal_follows_the_url(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_on(cx, &temp());
        type_url(cx, &view, "https://h/a");
        proposed(cx, &view);
        type_url(cx, &view, "b");
        click(cx, "clone-submit");
        wait_for(cx, "lancé", |cx| !dialog_open(cx));
        assert_eq!(clones(&asked, false)[0].name, "");
        assert_eq!(clones(&asked, true).len(), 1);
    }

    /// Entrée dans un champ : le refus reste affiché (la touche n'est pas retapée dans le champ).
    #[gpui::test]
    fn enter_keeps_the_error_shown(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(cx, "projets");
        type_url(cx, &view, "https://h/a");
        press(cx, "enter");
        assert!(cx.debug_bounds("clone-error").is_some());
    }

    /// Ce que le démon ne pourrait pas prendre n'est pas envoyé, et c'est dit.
    #[gpui::test]
    fn bad_fields_are_refused_here(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        for (url, parent, name) in [
            ("", temp(), ""),
            // Une espace couperait le masque du mot de passe dans un message de git.
            ("https://u:mot de passe@h/r", temp(), ""),
            ("https://h/r", "projets".to_owned(), ""),
            ("https://h/r", temp(), "a/b"),
        ] {
            let view = open_on(cx, &parent);
            type_url(cx, &view, url);
            let field = view.read_with(cx, |v, _| v.name.clone());
            type_in(cx, &field, "");
            cx.simulate_input(name);
            click(cx, "clone-submit");
            round_trip(cx, &conn, &asked);
            assert!(clones(&asked, false).is_empty(), "{url} {parent} {name}");
            assert!(cx.debug_bounds("clone-error").is_some());
            click(cx, "clone-cancel");
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
        }
    }

    /// Entrée sur « Choisir… » ouvre le sélecteur de dossier, sans cloner.
    #[gpui::test]
    fn enter_on_choose_picks_a_folder(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_on(cx, &temp());
        type_url(cx, &view, "https://h/a");
        for key in ["tab", "tab", "enter"] {
            press(cx, key);
        }
        assert!(cx.did_prompt_for_paths());
        round_trip(cx, &conn, &asked);
        assert!(dialog_open(cx) && clones(&asked, false).is_empty());
    }

    #[gpui::test]
    fn enter_on_cancel_clones_nothing(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, started());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_on(cx, &temp());
        type_url(cx, &view, "https://h/a");
        // Parent, Choisir…, Nom, Annuler.
        for _ in 0..4 {
            press(cx, "tab");
        }
        press(cx, "enter");
        assert!(!dialog_open(cx));
        round_trip(cx, &conn, &asked);
        assert!(clones(&asked, false).is_empty());
    }

    /// Dossier parent retenu, puis supprimé : `~/projects`.
    #[gpui::test]
    fn gone_parent_is_not_offered(cx: &mut TestAppContext) {
        let (conn, dir, _) = daemon(cx, started());
        let (shell, cx) = shell_on(cx, conn, "w2");
        let here = dir.path().display().to_string();
        let gone = dir.path().join("parti").display().to_string();
        let home = std::env::home_dir().unwrap().join("projects");
        for (kept, offered) in [(here.clone(), here), (gone, home.display().to_string())] {
            let projects = shell.read_with(cx, |s, _| s.projects.clone());
            projects.update(cx, |m, cx| m.update_doc(cx, |d| d.set(PARENT, Some(kept))));
            cx.dispatch_action(CloneRepository);
            frame(cx);
            let view = OPEN.with(|c| c.borrow().clone()).expect("dialogue ouvert");
            let field = view.read_with(cx, |v, _| v.parent.clone());
            assert_eq!(field.read_with(cx, |i, _| i.value()), offered);
            click(cx, "clone-cancel");
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
        }
    }

    /// Clonage accepté : son parent est proposé la fois suivante, et l'URL n'est écrite nulle part.
    /// Refusé : rien n'est retenu.
    #[gpui::test]
    fn parent_is_remembered_not_the_url(cx: &mut TestAppContext) {
        for (then, kept) in [
            (started(), Some(temp())),
            (Reply::Error(refusal("target_not_empty", "")), None),
        ] {
            let (conn, _dir, _) = daemon(cx, then);
            let (shell, cx) = shell_on(cx, conn.clone(), "w2");
            let view = open_on(cx, &temp());
            type_url(cx, &view, SECRET);
            click(cx, "clone-submit");
            wait_for(cx, "répondu", |cx| {
                !dialog_open(cx) || view.read_with(cx, |v, _| v.form.error.is_some())
            });
            let doc = shell.read_with(cx, |s, cx| s.projects.read(cx).doc().clone());
            let parent = doc.raw.get(PARENT).and_then(|p| p.as_str());
            assert_eq!(parent, kept.as_deref());
            assert!(!doc.to_json().contains("s3cret"));
            if let Some(kept) = kept {
                cx.executor().advance_clock(Duration::from_secs(1));
                frame(cx);
                cx.dispatch_action(CloneRepository);
                frame(cx);
                let view = OPEN.with(|c| c.borrow().clone()).unwrap();
                let shown = view.read_with(cx, |v, cx| v.parent.read(cx).value().to_string());
                assert_eq!(shown, kept);
            }
        }
    }

    fn refusal(code: &str, message: &str) -> v1::Error {
        v1::Error {
            code: code.into(),
            message: message.into(),
        }
    }

    /// Refus de git, qui cite l'URL : montré sans le mot de passe ; dialogue fermé avant : un toast.
    #[gpui::test]
    fn refusal_hides_the_password(cx: &mut TestAppContext) {
        let message = format!("fatal: unable to access '{SECRET}': 403");
        // Tenu : la réponse au clonage attend.
        let gate = Arc::new(std::sync::Mutex::new(()));
        let wait = gate.clone();
        let (conn, _dir, _) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectClone(c) if !c.dry_run => {
                drop(wait.lock().unwrap());
                Some(Reply::Error(refusal("git_failed", &message)))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_on(cx, &temp());
        type_url(cx, &view, SECRET);
        click(cx, "clone-submit");
        wait_for(cx, "refusé", |cx| {
            view.read_with(cx, |v, _| v.form.error.is_some())
        });
        let error = view.read_with(cx, |v, _| v.form.error.clone()).unwrap();
        assert!(error.contains("h/org/repo.git': 403"), "{error}");
        assert!(
            !error.contains("s3cret") && !error.contains("evan"),
            "{error}"
        );
        assert!(dialog_open(cx));
        assert_eq!(toasts(cx), 0);
        let held = gate.lock().unwrap();
        click(cx, "clone-submit");
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 0);
        drop(held);
        wait_for(cx, "toast", |cx| toasts(cx) == 1);
    }

    /// Clonage fini : la racine du projet s'affiche, sauf si l'utilisateur est parti ailleurs.
    #[gpui::test]
    fn finished_clone_shows_the_project(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, started());
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        for moved in [true, false] {
            shell.update_in(cx, |s, window, cx| {
                s.activate_workspace("w2", false, window, cx)
            });
            let view = open_on(cx, &temp());
            type_url(cx, &view, "https://h/a");
            click(cx, "clone-submit");
            wait_for(cx, "lancé", |cx| !dialog_open(cx));
            if moved {
                shell.update_in(cx, |s, window, cx| {
                    s.activate_workspace("w10", false, window, cx)
                });
            }
            let before = toasts(cx);
            let result = v1::OperationResult {
                project_id: "p-api".into(),
                warnings: vec!["profondeur réduite".into()],
                ..Default::default()
            };
            finished(&shell, cx, "op", Outcome::Result(result));
            assert_eq!(toasts(cx), before + 1, "avertissements");
            let current =
                |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.current_space(cx));
            if moved {
                let projects = shell.read_with(cx, |s, _| s.projects.clone());
                wait_for(cx, "instantané relu", |cx| {
                    projects.read_with(cx, |m, _| m.snapshot().unwrap().revision == 7)
                });
                assert_eq!(current(cx), "w10");
            } else {
                wait_for(cx, "racine affichée", |cx| current(cx) == "api");
            }
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
        }
    }

    /// Démon sans `CAP_WORKTREE` : un toast, aucun dialogue.
    #[gpui::test]
    fn no_capability_shows_toast(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, started());
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        shell.update_in(cx, |s, window, cx| open(s, conn, false, window, cx));
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1);
    }

    /// `invalid_parent` du clonage parle du dossier parent, pas de la boucle des groupes (J3d).
    #[test]
    fn invalid_parent_names_the_folder() {
        let e = ClientError::Daemon(v1::Error {
            code: "invalid_parent".into(),
            message: "/r/x: not a directory".into(),
        });
        assert_eq!(
            clone_refusal(e).text,
            "Dossier parent invalide ou impossible à créer"
        );
    }

    #[test]
    fn expands_home() {
        let home = std::env::temp_dir();
        let at = |rest: &str| home.join(rest).display().to_string();
        assert_eq!(expand("~/a/b", Some(&home)), at("a/b"));
        assert_eq!(expand("~", Some(&home)), home.display().to_string());
        for same in ["~evan/a", "/a/~/b", ""] {
            assert_eq!(expand(same, Some(&home)), same);
        }
        assert_eq!(expand("~/a", None), "~/a");
    }
}
