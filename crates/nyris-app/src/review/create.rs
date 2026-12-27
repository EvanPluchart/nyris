//! « Créer la PR » / « Créer la MR » (J5d T10) : dialogue prérempli par le démon (`ReviewCreate
//! { dry_run }` : titre, corps, base, envoi à faire), confirmation « base ← tête » du dépôt, puis
//! l'opération `git-forge-create`, suivie jusqu'à son `OperationDone` (un `git-*` en échec n'est ni gardé
//! ni montré en carte) : son refus en toast, « Se connecter » s'il manque la connexion.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, Render, SharedString, Subscription, Task,
    Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection, ReviewCreated};
use nyris_ui::zoom::scaled;

use super::hosts::{login, login_argv};
use super::{error_text, provider_name};
use crate::daemon_link::Link;
use crate::sidebar::call;
use crate::sidebar::form::{self, Form, FormView, Refusal};
use crate::sidebar::trust::{escape_hidden, hidden_text};
use crate::source_control::{claim, confirm, toast};

/// Titre (limite de GitHub) et corps envoyés au plus, en caractères.
const TITLE_MAX: usize = 256;
const BODY_MAX: usize = 65_536;
/// Recherche de branches après la dernière frappe, et nombre de résultats montrés.
const DEBOUNCE: Duration = Duration::from_millis(150);
const REFS: usize = 8;

/// « PR » (GitHub) ou « MR » (GitLab).
pub(crate) fn noun(provider: &str) -> &'static str {
    match provider {
        "gitlab" => "MR",
        _ => "PR",
    }
}

/// Ouvre le dialogue de l'espace `space` (projet `project`, hébergeur `forge`) : brouillon demandé
/// d'abord ; refusé, un toast.
pub(crate) fn open(
    space: &str,
    project: &str,
    forge: &v1::ForgeRef,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return;
    };
    let req = v1::ReviewCreate {
        workspace_id: space.to_owned(),
        dry_run: true,
        ..Default::default()
    };
    let asked = {
        let conn = conn.clone();
        call(cx, async move { conn.review_create(req).await })
    };
    let (space, project, forge) = (space.to_owned(), project.to_owned(), forge.clone());
    window
        .spawn(cx, async move |cx| {
            let got = asked.await;
            cx.update(|window, cx| match got {
                Ok(ReviewCreated::Draft(draft)) => {
                    let title = format!("Créer la {}", noun(&forge.provider));
                    let view = cx.new(|cx| {
                        CreateReview::new(space, project, forge, draft, conn, window, cx)
                    });
                    #[cfg(test)]
                    tests::OPEN.with(|o| *o.borrow_mut() = Some(view.clone()));
                    let spec = form::Spec {
                        id: "review-create",
                        title: title.into(),
                        submit: "Créer",
                    };
                    form::show(spec, view, window, cx);
                }
                Ok(ReviewCreated::Started(_)) => {}
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
            })
            .ok();
        })
        .detach();
}

pub(crate) struct CreateReview {
    space: String,
    project: String,
    forge: v1::ForgeRef,
    draft: v1::ReviewDraft,
    conn: Arc<Connection>,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    base: Entity<InputState>,
    is_draft: bool,
    refs: Vec<v1::Ref>,
    search: Task<()>,
    form: Form,
    _subs: [Subscription; 2],
}

impl CreateReview {
    fn new(
        space: String,
        project: String,
        forge: v1::ForgeRef,
        draft: v1::ReviewDraft,
        conn: Arc<Connection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut body = draft.body.clone();
        if !draft.closes.is_empty() {
            body = format!("{}\n\n{}", body.trim_end(), draft.closes);
        }
        let body: String = body.trim_start().chars().take(BODY_MAX).collect();
        let title_text: String = draft.title.chars().take(TITLE_MAX).collect();
        let title = cx.new(|cx| InputState::new(window, cx).default_value(title_text));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(6, 16)
                .default_value(body)
        });
        let base = draft.base.clone();
        let base = cx.new(|cx| InputState::new(window, cx).default_value(base));
        let find = cx.subscribe_in(&base, window, |v, input, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                let query = input.read(cx).value().trim().to_owned();
                v.find_refs(query, cx);
            }
        });
        // ⌘↩ crée, depuis le titre comme depuis le corps.
        let enter = cx.subscribe_in(&title, window, |v, _, e: &InputEvent, window, cx| {
            if matches!(
                e,
                InputEvent::PressEnter {
                    secondary: true,
                    ..
                }
            ) {
                v.submit(window, cx);
            }
        });
        Self {
            space,
            project,
            forge,
            draft,
            conn,
            title,
            body,
            base,
            is_draft: false,
            refs: Vec::new(),
            search: Task::ready(()),
            form: Form::default(),
            _subs: [find, enter],
        }
    }

    /// Branches du projet qui contiennent `query`, après `DEBOUNCE`.
    fn find_refs(&mut self, query: String, cx: &mut Context<Self>) {
        self.refs.clear();
        cx.notify();
        let (conn, project) = (self.conn.clone(), self.project.clone());
        self.search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let found = call(cx, async move { conn.ref_search(&project, &query).await }).await;
            this.update(cx, |v, cx| {
                if let Ok(mut refs) = found {
                    refs.truncate(REFS);
                    v.refs = refs;
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Branche choisie : nom chez l'hébergeur (`origin/main` → `main`).
    fn pick(&mut self, r: &v1::Ref, window: &mut Window, cx: &mut Context<Self>) {
        let name = match r.remote {
            true => r.name.split_once('/').map_or(r.name.as_str(), |(_, b)| b),
            false => r.name.as_str(),
        }
        .to_owned();
        self.base.update(cx, |i, cx| i.set_value(name, window, cx));
        self.search = Task::ready(());
        self.refs.clear();
        cx.notify();
    }

    /// La requête de création, bornée ; vide ou trop long : la raison.
    fn request(&self, cx: &App) -> Result<v1::ReviewCreate, &'static str> {
        let title = self.title.read(cx).value().trim().to_owned();
        let body = self.body.read(cx).value().to_string();
        let base = self.base.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return Err("Titre requis");
        }
        if title.chars().count() > TITLE_MAX {
            return Err("256 caractères au plus pour le titre");
        }
        if body.chars().count() > BODY_MAX {
            return Err("65 536 caractères au plus pour la description");
        }
        if base.is_empty() {
            return Err("Branche de base requise");
        }
        // Ce que la confirmation montre revient au démon, qui refuse tout écart (`forge_moved`).
        Ok(v1::ReviewCreate {
            workspace_id: self.space.clone(),
            title,
            body,
            expected_base: base.clone(),
            base,
            draft: self.is_draft,
            dry_run: false,
            expected_head: self.draft.head.clone(),
            expected_head_sha: self.draft.head_sha.clone(),
            expected_repo: self.draft.repo.clone(),
            expected_head_repo: self.draft.head_repo.clone(),
        })
    }
}

impl FormView for CreateReview {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    /// « Créer » : la confirmation dit le dépôt, base ← tête et brouillon ou prête ; « Annuler » par
    /// défaut. Confirmée : la création part.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let req = match self.request(cx) {
            Ok(req) => req,
            Err(why) => {
                self.form.error = Some(why.into());
                cx.notify();
                return;
            }
        };
        let noun = noun(&self.forge.provider);
        let (head, _) = escape_hidden(&self.draft.head);
        let (base, _) = escape_hidden(&req.base);
        let (repo, _) = escape_hidden(&self.draft.repo);
        let short: String = self.draft.head_sha.chars().take(12).collect();
        let state = match req.draft {
            true => "brouillon",
            false => "prête pour la revue",
        };
        let mut description = format!("Dépôt {repo} · commit {short} · {state}");
        // Fork : la branche part ailleurs que dans le dépôt cible, dit avant la confirmation.
        if !self.draft.head_repo.is_empty() && self.draft.head_repo != self.draft.repo {
            let (fork, _) = escape_hidden(&self.draft.head_repo);
            description.push_str(&format!(" · branche poussée vers {fork}"));
        }
        if self.draft.needs_push {
            description.push_str(" · la branche sera poussée d'abord");
        }
        let view = cx.entity();
        confirm(
            window,
            cx,
            format!("Créer la {noun} {base} ← {head} ?"),
            description,
            "Créer",
            move |window, cx| {
                let req = req.clone();
                view.update(cx, |v, cx| v.send(req, window, cx));
            },
        );
    }
}

impl CreateReview {
    fn send(&mut self, req: v1::ReviewCreate, window: &mut Window, cx: &mut Context<Self>) {
        let conn = self.conn.clone();
        let sent = async move {
            match conn.review_create(req).await {
                Ok(ReviewCreated::Started(op)) => Ok(op),
                Ok(ReviewCreated::Draft(_)) => Err(Refusal::from(ClientError::Daemon(v1::Error {
                    code: "unexpected".into(),
                    message: "draft".into(),
                }))),
                Err(e) => Err(e.into()),
            }
        };
        let (space, forge) = (self.space.clone(), self.forge.clone());
        let started = move |op: String, _: &mut Window, cx: &mut App| {
            claim(&op, cx, move |outcome, cx| {
                done(&space, &forge, outcome, cx)
            })
        };
        form::send(self, "Création refusée", sent, started, window, cx);
    }
}

/// Issue de la création : faite, un toast ; refusée, son texte, et « Se connecter à … » si la connexion
/// manque.
fn done(space: &str, forge: &v1::ForgeRef, outcome: Result<(), ClientError>, cx: &mut App) {
    let noun = noun(&forge.provider);
    let e = match outcome {
        Ok(()) => {
            let text = format!("{noun} créée");
            return toast(Notification::success(text.clone()), &text, cx);
        }
        Err(e) => e,
    };
    let text = error_text(&e);
    let unauthenticated = matches!(&e, ClientError::Daemon(d) if d.code == "forge_unauthenticated");
    let argv = login_argv(&forge.provider, &forge.host).filter(|_| unauthenticated);
    let Some(argv) = argv else {
        return toast(Notification::error(text.clone()), &text, cx);
    };
    let name = provider_name(&forge.provider).unwrap_or("l'hébergeur");
    let label: SharedString = format!("Se connecter à {name}").into();
    let space = space.to_owned();
    let shown = format!("{text} [{label}]");
    let note = Notification::error(text).action(move |_, _, cx| {
        let (note, argv, space) = (cx.entity().downgrade(), argv.clone(), space.clone());
        Button::new("review-create-login")
            .label(label.clone())
            .debug_selector(|| "review-create-login".into())
            .on_click(move |_, window, cx| {
                login(&space, argv.clone(), window, cx);
                note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
            })
    });
    toast(note, &shown, cx);
}

impl Render for CreateReview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        // Modèle et sujets viennent du dépôt : un caractère caché y serait envoyé sans être vu.
        let typed = format!(
            "{}{}",
            self.title.read(cx).value(),
            self.body.read(cx).value()
        );
        let hidden = hidden_text(escape_hidden(&typed).1).map(|t| {
            div()
                .debug_selector(|| "review-create-hidden".into())
                .text_xs()
                .text_color(cx.theme().warning)
                .child(format!("{t} : relisez le texte avant de l'envoyer"))
        });
        let source = (!self.draft.template.is_empty()).then(|| {
            div().text_xs().text_color(muted).child(format!(
                "Modèle : {}",
                escape_hidden(&self.draft.template).0
            ))
        });
        let push = self.draft.needs_push.then(|| {
            div()
                .debug_selector(|| "review-create-push".into())
                .text_xs()
                .text_color(muted)
                .child("La branche sera poussée d'abord")
        });
        let refs = self.refs.clone();
        let results = refs.into_iter().enumerate().map(|(n, r)| {
            // Nom choisi par le dépôt ou l'hébergeur : une ligne, caractères cachés échappés.
            let shown = crate::terminal::hyperlink::display(&r.name);
            Button::new(("review-create-ref", n))
                .label(shown)
                .ghost()
                .xsmall()
                .debug_selector(move || format!("review-create-ref-{n}"))
                .on_click(cx.listener(move |v, _, window, cx| v.pick(&r, window, cx)))
        });
        let is_draft = Checkbox::new("review-create-draft")
            .label("Brouillon")
            .checked(self.is_draft)
            .on_click(cx.listener(|v, checked: &bool, _, cx| {
                v.is_draft = *checked;
                cx.notify();
            }));
        v_flex()
            .key_context("ReviewCreate")
            .debug_selector(|| "review-create".into())
            .gap(scaled(6., cx))
            .child(label("Titre"))
            .child(Input::new(&self.title).aria_label("Titre"))
            .child(label("Description"))
            .child(Textarea::new(&self.body).aria_label("Description"))
            .children(source)
            .children(hidden)
            .child(label("Branche de base"))
            .child(Input::new(&self.base).aria_label("Branche de base"))
            .children(results)
            .child(
                div()
                    .debug_selector(|| "review-create-draft".into())
                    .child(is_draft),
            )
            .children(push)
            .children(self.form.error_el("review-create", cx))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;
    use nyris_ui::zoom::set_ui_zoom;

    use super::*;
    use crate::daemon_link::tests::Fake;
    use crate::review::panel::tests::{click, opened as panel, painted};
    use crate::source_control::tests::{confirms, done_with, toasts};
    use crate::windows::tests::{Win, frame};

    thread_local! {
        pub(crate) static OPEN: RefCell<Option<Entity<CreateReview>>> = const { RefCell::new(None) };
    }

    fn draft() -> v1::ReviewDraft {
        v1::ReviewDraft {
            title: "Ajoute la page".into(),
            body: "- Ajoute la page\u{202e}".into(),
            base: "dev".into(),
            template: String::new(),
            needs_push: true,
            closes: "Closes #7".into(),
            head: "feat".into(),
            head_sha: "c".repeat(40),
            repo: "github.com/o/r".into(),
            head_repo: "github.com/me/r".into(),
        }
    }

    /// Faux démon `forge.v1`, `lab` sans PR : le brouillon, puis l'opération `op-create`.
    fn opened(cx: &mut TestAppContext) -> (Fake, Win, Entity<CreateReview>) {
        let fake = crate::review::tests::forge_fake(cx, "ok", "ok");
        fake.reply("ReviewCreate", response::Result::ReviewDraft(draft()));
        let started = v1::OperationStarted {
            op_id: "op-create".into(),
        };
        fake.reply("ReviewCreate", response::Result::OperationStarted(started));
        let win = panel(cx, &fake);
        click(cx, &win, "review-create-open");
        let view = OPEN.with(|o| o.borrow().clone()).expect("dialogue ouvert");
        (fake, win, view)
    }

    /// Prérempli du brouillon : titre, corps et « Closes », base ; caractère caché signalé ; envoi
    /// annoncé. « Créer » : la confirmation dit base ← tête, le dépôt et l'état, rien n'est envoyé avant.
    #[gpui::test]
    fn dialog_prefills(cx: &mut TestAppContext) {
        let (fake, win, view) = opened(cx);
        let (title, body, base) = view.read_with(cx, |v, cx| {
            (
                v.title.read(cx).value().to_string(),
                v.body.read(cx).value().to_string(),
                v.base.read(cx).value().to_string(),
            )
        });
        assert_eq!(title, "Ajoute la page");
        assert_eq!(body, "- Ajoute la page\u{202e}\n\nCloses #7");
        assert_eq!(base, "dev");
        assert!(painted(cx, &win, "review-create-hidden"));
        assert!(painted(cx, &win, "review-create-push"));
        let creates = |fake: &Fake| {
            fake.sent(|m| match m {
                Method::ReviewCreate(r) => Some((r.dry_run, r.title.clone(), r.base.clone())),
                _ => None,
            })
        };
        assert_eq!(creates(&fake), [(true, String::new(), String::new())]);
        click(cx, &win, "review-create-submit");
        let (title, description) = confirms().last().cloned().unwrap();
        assert_eq!(title, "Créer la PR dev ← feat ?");
        assert!(description.contains("github.com/o/r"), "{description}");
        assert!(description.contains("cccccccccccc"), "{description}");
        assert!(description.contains("prête pour la revue"), "{description}");
        assert!(
            description.contains("branche poussée vers github.com/me/r"),
            "fork dit avant la confirmation : {description}"
        );
        assert_eq!(
            creates(&fake).len(),
            1,
            "rien d'envoyé avant la confirmation"
        );
        click(cx, &win, "scm-confirm-ok");
        let sent = creates(&fake);
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1], (false, "Ajoute la page".into(), "dev".into()));
        // Ce que la confirmation a montré revient au démon.
        let bound = fake.sent(|m| match m {
            Method::ReviewCreate(r) if !r.dry_run => Some((
                r.expected_head.clone(),
                r.expected_head_sha.clone(),
                r.expected_repo.clone(),
                r.expected_base.clone(),
                r.expected_head_repo.clone(),
            )),
            _ => None,
        });
        assert_eq!(
            bound,
            [(
                "feat".into(),
                "c".repeat(40),
                "github.com/o/r".into(),
                "dev".into(),
                "github.com/me/r".into()
            )]
        );
    }

    /// `OperationDone` en erreur `forge_unauthenticated` : toast à « Se connecter à GitHub ».
    #[gpui::test]
    fn create_failure_toasts(cx: &mut TestAppContext) {
        let (_fake, win, _) = opened(cx);
        click(cx, &win, "review-create-submit");
        click(cx, &win, "scm-confirm-ok");
        let link = cx.update(|cx| Link::global(cx).unwrap());
        let refusal = v1::Error {
            code: "forge_unauthenticated".into(),
            message: "not logged in".into(),
        };
        done_with(
            cx,
            &link,
            "op-create",
            v1::operation_done::Outcome::Error(refusal),
        );
        let shown = toasts();
        assert!(
            shown
                .iter()
                .any(|t| t.contains("Non connecté") && t.contains("[Se connecter à GitHub]")),
            "{shown:?}"
        );
    }

    /// Zoom 2 : l'écart entre les champs suit.
    #[gpui::test]
    fn create_dialog_scales_with_zoom(cx: &mut TestAppContext) {
        let (_fake, win, _) = opened(cx);
        let gap = |cx: &mut TestAppContext| {
            let mut vcx = frame(cx, win.1);
            let a = vcx.debug_bounds("review-create-draft").unwrap();
            let b = vcx.debug_bounds("review-create-push").unwrap();
            b.origin.y - (a.origin.y + a.size.height)
        };
        let one = gap(cx);
        cx.update(|cx| set_ui_zoom(2.0, cx));
        cx.run_until_parked();
        let two = gap(cx);
        assert!(two > one, "{one:?} → {two:?}");
    }
}
