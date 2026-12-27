//! « Réglages du projet » (spec J3 §5.8) : base par défaut, scripts locaux, politiques et confiance.
//! Le dialogue est construit de ses données (`ProjectSettings`, C13) et n'envoie que ce qui a changé :
//! un réglage changé ailleurs pendant qu'il est ouvert n'est pas défait, ou pas sans le dire.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, Subscription, Task, WeakEntity, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;

use super::form::{self, Form, FormView};
use super::new_workspace::file_error;
use super::{call, error_text, menu, model, operations, project_conn, trust};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Recherche de références après la dernière frappe, et nombre de résultats montrés.
const DEBOUNCE: Duration = Duration::from_millis(150);
const REFS: usize = 25;

/// Valeurs du démon et leurs libellés.
const POLICIES: [(&str, &str); 3] = [
    ("ask", "Demander"),
    ("run-by-default", "Exécuter par défaut"),
    ("skip-by-default", "Ne pas exécuter par défaut"),
];
const SOURCES: [(&str, &str); 4] = [
    ("local-only", "Local seulement"),
    ("shared-only", "Fichier seulement"),
    ("run-both", "Les deux"),
    ("", "Automatique"),
];

/// « Réglages du projet… » (gestionnaire racine) : projet de la ligne choisie dans la barre, sinon de
/// l'espace affiché.
pub fn project_settings(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let Some(project) = menu::project(shell, window, cx) else {
        struct NoProject;
        let text = "Aucun projet visé : choisissez-en un dans la barre";
        return show_toast(Notification::info(text).id::<NoProject>(), cx);
    };
    let supported = model::worktree_supported(&conn);
    open(project, conn, supported, window, cx);
}

/// `supported` : l'appelant a vu `CAP_WORKTREE` (C13) ; sinon un toast.
fn open(
    project: v1::Project,
    conn: Arc<Connection>,
    supported: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if !supported {
        return operations::unavailable(cx);
    }
    cx.spawn_in(window, async move |shell, cx| {
        let read = {
            let (conn, id) = (conn.clone(), project.id.clone());
            call(cx, async move { conn.project_settings_get(&id).await }).await
        };
        cx.update(|window, cx| match read {
            // Un autre dialogue ouvert pendant la lecture : il garde la place.
            Ok(_) if window.has_active_dialog(cx) => {}
            Ok(was) => show(&project, was, conn, shell, window, cx),
            Err(e) => {
                let toast = Notification::error(error_text(&e)).title("Réglages non lus");
                show_toast(toast, cx)
            }
        })
        .ok();
    })
    .detach();
}

/// Ouvre le dialogue sur les réglages `was` de `project`.
fn show(
    project: &v1::Project,
    was: v1::ProjectSettings,
    conn: Arc<Connection>,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| ProjectSettings::new(project, was, conn, shell, window, cx));
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    let spec = form::Spec {
        id: "project-settings",
        title: format!("Réglages du projet {}", project.name).into(),
        submit: "Enregistrer",
    };
    form::show(spec, view, window, cx);
}

/// Réglages du projet `id` écrits : la barre les oublie ou les relit, sans attendre l'événement du
/// démon.
pub(crate) fn written(shell: &WeakEntity<Shell>, id: &str, cx: &mut App) {
    shell
        .update(cx, |s, cx| {
            s.projects.update(cx, |m, cx| m.settings_written(id, cx))
        })
        .ok();
}

/// Écrit `set` (vide : rien), sauf s'il écrasait un changement fait ailleurs depuis `was`, ou si
/// `always`, la case de confiance montrée, ne dit plus vrai. Jamais redonnée ni retirée d'elle-même :
/// au dialogue de la remettre à jour.
// ponytail: relu juste avant l'envoi, le démon n'a pas d'écriture conditionnelle ; un changement
// entre les deux requêtes est encore perdu.
pub(crate) async fn save(
    conn: &Connection,
    set: v1::ProjectSettingsSet,
    mut was: v1::ProjectSettings,
    always: Option<bool>,
) -> Result<(), form::Refusal> {
    let now = conn.project_settings_get(&set.project_id).await?;
    let mut changed = overwritten(&set, &mut was, &now);
    let fields = changed.join(", ");
    // Case changée ici aussi : elle vaut forcément la même chose des deux côtés.
    let intact = set.always_trusted.is_none();
    let trust = intact && always.is_some_and(|shown| shown != now.always_trusted);
    was.always_trusted = now.always_trusted;
    if trust {
        changed.push("« Faire toujours confiance à ce projet »");
    }
    if !changed.is_empty() {
        let text = format!(
            "Changé ailleurs depuis l'ouverture : {}. Rien n'est enregistré.",
            changed.join(", ")
        );
        let mut again = String::new();
        if !fields.is_empty() {
            again = format!(" Un second « Enregistrer » écrase {fields}.");
        }
        if trust {
            again.push_str(" La case de confiance montre maintenant l'état actuel.");
        }
        let elsewhere = Some((Box::new(was), again));
        return Err(form::Refusal { text, elsewhere });
    }
    let nothing = v1::ProjectSettingsSet {
        project_id: set.project_id.clone(),
        ..Default::default()
    };
    if set != nothing {
        conn.project_settings_set(set).await?;
    }
    Ok(())
}

/// Textes de `set` que `now` a changés depuis `was`, sauf s'ils y valent déjà la même chose ; `was`
/// les prend tels qu'ils sont maintenant.
fn overwritten(
    set: &v1::ProjectSettingsSet,
    was: &mut v1::ProjectSettings,
    now: &v1::ProjectSettings,
) -> Vec<&'static str> {
    let mut changed = Vec::new();
    let mut field = |name, to: &Option<String>, was: &mut String, now: &String| {
        let Some(to) = to else { return };
        if was != now && to != now {
            changed.push(name);
        }
        was.clone_from(now);
    };
    field(
        "« Base par défaut »",
        &set.base_ref,
        &mut was.base_ref,
        &now.base_ref,
    );
    field(
        "« Script de setup »",
        &set.local_setup,
        &mut was.local_setup,
        &now.local_setup,
    );
    field(
        "« Script d'archive »",
        &set.local_archive,
        &mut was.local_archive,
        &now.local_archive,
    );
    field(
        "« Exécution du setup »",
        &set.setup_run_policy,
        &mut was.setup_run_policy,
        &now.setup_run_policy,
    );
    field(
        "« Source des scripts »",
        &set.command_source,
        &mut was.command_source,
        &now.command_source,
    );
    changed
}

struct ProjectSettings {
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    project_id: String,
    /// Projet dossier : ni branche ni worktree, donc ni base ni scripts.
    folder: bool,
    /// Réglages lus à l'ouverture, avec les changements d'ailleurs déjà dits.
    was: v1::ProjectSettings,
    base: Entity<InputState>,
    /// Distant de l'hébergeur (`forge.remote`, J5d T10) ; vide : détecté.
    remote: Entity<InputState>,
    setup: Entity<TextareaState>,
    archive: Entity<TextareaState>,
    policy: String,
    source: String,
    always: bool,
    refs: Vec<v1::Ref>,
    search: Task<()>,
    form: Form,
    _subs: [Subscription; 1],
}

impl ProjectSettings {
    fn new(
        project: &v1::Project,
        was: v1::ProjectSettings,
        conn: Arc<Connection>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let base = was.base_ref.clone();
        let base = cx.new(|cx| InputState::new(window, cx).default_value(base));
        let remote = was.forge_remote.clone();
        let remote = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Détecté (origin)")
                .default_value(remote)
        });
        let mut script = |text: &str, cx: &mut Context<Self>| {
            let text = text.to_owned();
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(4, 14)
                    .default_value(text)
            })
        };
        let setup = script(&was.local_setup, cx);
        let archive = script(&was.local_archive, cx);
        let sub = cx.subscribe_in(&base, window, |v, input, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                let query = input.read(cx).value().trim().to_owned();
                v.find_refs(query, cx);
            }
        });
        Self {
            shell,
            conn,
            project_id: project.id.clone(),
            folder: project.kind == "folder",
            base,
            remote,
            setup,
            archive,
            policy: was.setup_run_policy.clone(),
            source: was.command_source.clone(),
            always: was.always_trusted,
            was,
            refs: Vec::new(),
            search: Task::ready(()),
            form: Form::default(),
            _subs: [sub],
        }
    }

    /// Champs changés depuis l'ouverture, et eux seuls. Une base vidée s'envoie vide (elle redevient
    /// celle détectée).
    fn request(&self, cx: &App) -> v1::ProjectSettingsSet {
        fn changed(now: String, was: &str) -> Option<String> {
            (now != was).then_some(now)
        }
        let was = &self.was;
        v1::ProjectSettingsSet {
            project_id: self.project_id.clone(),
            base_ref: changed(
                self.base.read(cx).value().trim().into(),
                was.base_ref.trim(),
            ),
            local_setup: changed(self.setup.read(cx).value().into(), &was.local_setup),
            local_archive: changed(self.archive.read(cx).value().into(), &was.local_archive),
            setup_run_policy: changed(self.policy.clone(), &was.setup_run_policy),
            command_source: changed(self.source.clone(), &was.command_source),
            setup_invite_dismissed: None,
            always_trusted: (self.always != was.always_trusted).then_some(self.always),
            forge_remote: changed(
                self.remote.read(cx).value().trim().into(),
                was.forge_remote.trim(),
            ),
        }
    }

    /// Références du projet qui contiennent `query`, après `DEBOUNCE`.
    fn find_refs(&mut self, query: String, cx: &mut Context<Self>) {
        self.refs.clear();
        self.form.error = None;
        cx.notify();
        let (conn, project) = (self.conn.clone(), self.project_id.clone());
        self.search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let found = call(cx, async move { conn.ref_search(&project, &query).await }).await;
            this.update(cx, |v, cx| {
                match found {
                    Ok(mut refs) => {
                        refs.truncate(REFS);
                        v.refs = refs;
                    }
                    Err(e) => v.form.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Référence choisie : elle remplit la base.
    fn pick(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.base.update(cx, |i, cx| i.set_value(name, window, cx));
        self.search = Task::ready(());
        self.refs.clear();
        cx.notify();
    }

    fn results(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let muted = cx.theme().muted_foreground;
        let row = |(n, r): (usize, &v1::Ref)| {
            let name = r.name.clone();
            Button::new(("project-settings-ref", n))
                .label(r.name.clone())
                .ghost()
                .xsmall()
                .text_color(muted)
                .debug_selector(move || format!("project-settings-ref-{n}"))
                .on_click(cx.listener(move |v, _, window, cx| v.pick(name.clone(), window, cx)))
        };
        self.refs.iter().enumerate().map(row).collect()
    }

    /// Un bouton par valeur de `list`, celui de `current` choisi ; `field` rend celle à changer.
    fn choices(
        &self,
        id: &'static str,
        list: &'static [(&'static str, &'static str)],
        current: &str,
        field: fn(&mut Self) -> &mut String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(list.iter().enumerate().map(|(n, (value, label))| {
                let on = *value == current;
                Button::new((id, n))
                    .label(*label)
                    .small()
                    .ghost()
                    .selected(on)
                    .toggled(on)
                    .debug_selector(move || format!("{id}-{value}"))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        *field(v) = (*value).into();
                        cx.notify();
                    }))
            }))
    }
}

impl FormView for ProjectSettings {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    /// « Enregistrer » ; rien de changé : le dialogue se ferme.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let (conn, shell, id) = (
            self.conn.clone(),
            self.shell.clone(),
            self.project_id.clone(),
        );
        let (set, was, always) = (self.request(cx), self.was.clone(), self.always);
        let save = async move { save(&conn, set, was, Some(always)).await };
        let saved = move |(), _: &mut Window, cx: &mut App| written(&shell, &id, cx);
        form::send(self, "Réglages non enregistrés", save, saved, window, cx);
    }

    fn told(&mut self, was: v1::ProjectSettings) {
        // Changée ailleurs : la case suit, elle n'écrase pas une confiance donnée ou retirée.
        if was.always_trusted != self.was.always_trusted {
            self.always = was.always_trusted;
        }
        self.was = was;
    }
}

impl Render for ProjectSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        let (file, error) = (&self.was.file, &self.was.file_error);
        let state = match (file.as_str(), error.as_str()) {
            ("", "") => div().text_color(muted).child("Ni nyris.yaml ni orca.yaml"),
            (_, "") => div().text_color(muted).child(format!("{file} lu")),
            _ => div().text_color(danger).child(file_error(file, error)),
        };
        let wrong = !error.is_empty();
        let state = state.text_sm().debug_selector(move || {
            let id = if wrong {
                "project-settings-file-error"
            } else {
                "project-settings-file"
            };
            id.into()
        });
        let git = (!self.folder).then(|| {
            let detected = Some(&self.was.detected_base).filter(|b| !b.is_empty());
            v_flex()
                .gap_2()
                .child(label("Base par défaut"))
                .child(Input::new(&self.base).aria_label("Base par défaut"))
                .children(detected.map(|b| {
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format!("Détectée : {b}"))
                }))
                .children(self.results(cx))
                .child(label("Distant de l'hébergeur"))
                .child(Input::new(&self.remote).aria_label("Distant de l'hébergeur"))
                .child(label("Script de setup"))
                .child(Textarea::new(&self.setup).aria_label("Script de setup"))
                .child(label("Script d'archive"))
                .child(Textarea::new(&self.archive).aria_label("Script d'archive"))
                .child(label("Exécution du setup"))
                .child(self.choices(
                    "project-settings-policy",
                    &POLICIES,
                    &self.policy,
                    |v| &mut v.policy,
                    cx,
                ))
                .child(label("Source des scripts"))
                .child(self.choices(
                    "project-settings-source",
                    &SOURCES,
                    &self.source,
                    |v| &mut v.source,
                    cx,
                ))
        });
        let always = Checkbox::new("project-settings-always")
            .label("Faire toujours confiance à ce projet")
            .checked(self.always)
            .on_click(cx.listener(|v, checked: &bool, _, cx| {
                v.always = *checked;
                cx.notify();
            }));
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ces champs.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .children(git)
            .child(state)
            .child(
                div()
                    .debug_selector(|| "project-settings-always".into())
                    .child(always),
            )
            .child(div().text_xs().text_color(muted).child(trust::ALWAYS))
            .child(
                div()
                    .debug_selector(|| "project-settings-approved".into())
                    .text_xs()
                    .text_color(muted)
                    .child(
                        "Décochée : les scripts déjà approuvés le restent tant qu'ils ne changent pas.",
                    ),
            )
            .children(self.form.error_el("project-settings", cx))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Mutex;

    use gpui::{Focusable as _, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::sidebar::new_workspace::tests::{
        Asked, WORKTREE, click, dialog_open, fake_with, frame, press, round_trip, shell_on, toasts,
        wait_for,
    };

    thread_local! {
        /// Dernier dialogue ouvert.
        pub(super) static OPEN: RefCell<Option<Entity<ProjectSettings>>> = const { RefCell::new(None) };
    }

    fn read() -> v1::ProjectSettings {
        v1::ProjectSettings {
            base_ref: "origin/dev".into(),
            detected_base: "origin/main".into(),
            local_setup: "npm ci\r\nnpm run build".into(),
            setup_run_policy: "run-by-default".into(),
            ..Default::default()
        }
    }

    fn daemon(
        cx: &mut TestAppContext,
        read: v1::ProjectSettings,
    ) -> (Arc<Connection>, tempfile::TempDir, Asked) {
        daemon_on(cx, Arc::new(Mutex::new(read)))
    }

    /// Faux démon dont les réglages changent avec `now`.
    fn daemon_on(
        cx: &mut TestAppContext,
        now: Arc<Mutex<v1::ProjectSettings>>,
    ) -> (Arc<Connection>, tempfile::TempDir, Asked) {
        fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectSettingsGet(g) if g.project_id == "p-orca" => {
                Some(Reply::ProjectSettings(now.lock().unwrap().clone()))
            }
            _ => None,
        })
    }

    /// « Réglages du projet… » sur `w2`.
    fn open_on(cx: &mut VisualTestContext) -> Entity<ProjectSettings> {
        OPEN.with(|c| c.borrow_mut().take());
        cx.dispatch_action(crate::commands::ProjectSettings);
        wait_for(cx, "dialogue", dialog_open);
        frame(cx);
        OPEN.with(|c| c.borrow().clone()).expect("dialogue")
    }

    fn saved(asked: &Asked) -> Vec<v1::ProjectSettingsSet> {
        let asked = asked.lock().unwrap();
        let set = |m: &Method| match m {
            Method::ProjectSettingsSet(s) => Some(s.clone()),
            _ => None,
        };
        asked.iter().filter_map(set).collect()
    }

    fn save(cx: &mut VisualTestContext) {
        click(cx, "project-settings-submit");
        wait_for(cx, "enregistré", |cx| !dialog_open(cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
    }

    fn click_always(cx: &mut VisualTestContext) {
        let b = cx.debug_bounds("project-settings-always").unwrap();
        let on_box = gpui::point(b.origin.x + gpui::px(8.), b.center().y);
        cx.simulate_click(on_box, gpui::Modifiers::none());
        frame(cx);
    }

    /// Réglage changé ailleurs, dialogue ouvert : un champ changé ici aussi n'est pas écrasé sans le
    /// dire, le texte reste, et « Enregistrer » de nouveau l'écrase. Un champ intact ne compte pas.
    #[gpui::test]
    fn change_made_elsewhere_is_told(cx: &mut TestAppContext) {
        let now = Arc::new(Mutex::new(read()));
        let (conn, _dir, asked) = daemon_on(cx, now.clone());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        type Change = fn(&mut v1::ProjectSettings);
        let changes: [(Change, Option<&str>); 4] = [
            (|s| s.local_archive = "ailleurs".into(), None),
            // Le même texte qu'ici : rien à écraser.
            (|s| s.local_setup = "make".into(), None),
            (
                |s| s.local_setup = "npm i".into(),
                Some("« Script de setup »"),
            ),
            (|s| s.local_setup.clear(), Some("« Script de setup »")),
        ];
        for (n, (change, told)) in changes.into_iter().enumerate() {
            *now.lock().unwrap() = read();
            asked.lock().unwrap().clear();
            let view = open_on(cx);
            let setup = view.read_with(cx, |v, _| v.setup.clone());
            cx.update(|window, cx| setup.update(cx, |i, cx| i.set_value("make", window, cx)));
            change(&mut now.lock().unwrap());
            let expected = v1::ProjectSettingsSet {
                project_id: "p-orca".into(),
                local_setup: Some("make".into()),
                ..Default::default()
            };
            if let Some(told) = told {
                click(cx, "project-settings-submit");
                wait_for(cx, "refusé", |cx| {
                    cx.debug_bounds("project-settings-error").is_some()
                });
                let error = view.read_with(cx, |v, _| v.form.error.clone()).unwrap();
                assert!(error.contains(told), "{error}");
                assert!(!error.contains("archive"), "{error}");
                assert!(saved(&asked).is_empty() && dialog_open(cx));
                assert_eq!(setup.read_with(cx, |i, _| i.value()), "make");
            }
            save(cx);
            assert_eq!(saved(&asked), [expected], "cas {n}");
        }
    }

    /// Confiance donnée ou retirée ailleurs, case intacte : c'est dit, la case montre l'état actuel, et
    /// « Enregistrer » de nouveau n'y touche pas (jamais redonnée sans que l'utilisateur la coche).
    #[gpui::test]
    fn trust_changed_elsewhere_is_shown_not_undone(cx: &mut TestAppContext) {
        let now = Arc::new(Mutex::new(read()));
        let (conn, _dir, asked) = daemon_on(cx, now.clone());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        for given in [true, false] {
            asked.lock().unwrap().clear();
            *now.lock().unwrap() = read();
            now.lock().unwrap().always_trusted = !given;
            let view = open_on(cx);
            let setup = view.read_with(cx, |v, _| v.setup.clone());
            cx.update(|window, cx| setup.update(cx, |i, cx| i.set_value("make", window, cx)));
            now.lock().unwrap().always_trusted = given;
            click(cx, "project-settings-submit");
            wait_for(cx, "refusé", |cx| {
                cx.debug_bounds("project-settings-error").is_some()
            });
            assert!(saved(&asked).is_empty());
            let (error, always) = view.read_with(cx, |v, _| (v.form.error.clone(), v.always));
            let error = error.unwrap();
            assert!(error.contains("« Faire toujours"), "{error}");
            save(cx);
            let expected = v1::ProjectSettingsSet {
                project_id: "p-orca".into(),
                local_setup: Some("make".into()),
                ..Default::default()
            };
            assert_eq!(saved(&asked), [expected], "donnée : {given}");
            assert_eq!(always, given, "case à jour");
            assert!(!error.contains("écrase"), "{error}");
        }
    }

    /// Script remis comme à l'ouverture après un refus : c'est lui qui est enregistré, pas celui
    /// d'ailleurs qui reste.
    #[gpui::test]
    fn opening_value_overwrites_too(cx: &mut TestAppContext) {
        let now = Arc::new(Mutex::new(read()));
        let (conn, _dir, asked) = daemon_on(cx, now.clone());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(cx);
        let setup = view.read_with(cx, |v, _| v.setup.clone());
        let write = |text: String, cx: &mut VisualTestContext| {
            cx.update(|window, cx| setup.update(cx, |i, cx| i.set_value(text, window, cx)))
        };
        write("make".into(), cx);
        now.lock().unwrap().local_setup = "npm i".into();
        click(cx, "project-settings-submit");
        wait_for(cx, "refusé", |cx| {
            cx.debug_bounds("project-settings-error").is_some()
        });
        write(read().local_setup, cx);
        save(cx);
        assert_eq!(saved(&asked)[0].local_setup, Some(read().local_setup));
    }

    /// Réglages d'un projet pas affiché enregistrés : ceux gardés pour lui ne servent plus.
    #[gpui::test]
    fn saved_settings_of_another_project_are_forgotten(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, read());
        let (shell, cx) = shell_on(cx, conn.clone(), "api");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_settings("p-orca", read(), cx));
        let project = projects.read_with(cx, |m, _| {
            let all = &m.snapshot().unwrap().projects;
            all.iter().find(|p| p.id == "p-orca").unwrap().clone()
        });
        let weak = shell.downgrade();
        cx.update(|window, cx| show(&project, read(), conn, weak, window, cx));
        frame(cx);
        click(cx, "project-settings-policy-ask");
        save(cx);
        projects.read_with(cx, |m, _| assert!(m.settings("p-orca").is_none()));
    }

    /// Champs remplis → requête exacte ; confiance cochée, puis décochée (C25) ; rien de changé →
    /// rien d'envoyé.
    #[gpui::test]
    fn settings_roundtrip(cx: &mut TestAppContext) {
        let now = Arc::new(Mutex::new(read()));
        let (conn, _dir, asked) = daemon_on(cx, now.clone());
        let (_shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(cx);
        let (base, setup, archive) = view.read_with(cx, |v, _| {
            (v.base.clone(), v.setup.clone(), v.archive.clone())
        });
        cx.update(|window, cx| {
            assert_eq!(setup.read(cx).value(), read().local_setup);
            base.update(cx, |i, cx| i.set_value("", window, cx));
            setup.update(cx, |i, cx| i.set_value("make\nmake test", window, cx));
            archive.update(cx, |i, cx| i.set_value("make clean", window, cx));
        });
        click(cx, "project-settings-policy-ask");
        click(cx, "project-settings-source-run-both");
        click_always(cx);
        save(cx);
        let mut expected = v1::ProjectSettingsSet {
            project_id: "p-orca".into(),
            base_ref: Some("".into()),
            local_setup: Some("make\nmake test".into()),
            local_archive: Some("make clean".into()),
            setup_run_policy: Some("ask".into()),
            command_source: Some("run-both".into()),
            setup_invite_dismissed: None,
            always_trusted: Some(true),
            forge_remote: None,
        };
        assert_eq!(saved(&asked), [expected.clone()]);

        now.lock().unwrap().always_trusted = true;
        open_on(cx);
        click_always(cx);
        click(cx, "project-settings-policy-skip-by-default");
        save(cx);
        expected = v1::ProjectSettingsSet {
            project_id: "p-orca".into(),
            setup_run_policy: Some("skip-by-default".into()),
            always_trusted: Some(false),
            ..Default::default()
        };
        assert_eq!(saved(&asked)[1..], [expected]);

        open_on(cx);
        save(cx);
        assert_eq!(saved(&asked).len(), 2, "rien de changé");
    }

    /// Fichier invalide : son erreur en rouge ; valide : « lu ».
    #[gpui::test]
    fn file_error_shown(cx: &mut TestAppContext) {
        for (error, wrong) in [("ligne 3 : tabulation", true), ("", false)] {
            let (conn, _dir, _) = daemon(
                cx,
                v1::ProjectSettings {
                    file: "orca.yaml".into(),
                    file_error: error.into(),
                    ..read()
                },
            );
            let (_shell, cx) = shell_on(cx, conn, "w2");
            open_on(cx);
            let shown = cx.debug_bounds("project-settings-file-error").is_some();
            assert_eq!(shown, wrong);
            assert_eq!(cx.debug_bounds("project-settings-file").is_some(), !wrong);
        }
    }

    /// Entrée dans « Base » n'enregistre pas ; une référence cherchée se choisit d'un clic.
    #[gpui::test]
    fn base_is_searched(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, read());
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let view = open_on(cx);
        let base = view.read_with(cx, |v, _| v.base.clone());
        cx.update(|window, cx| {
            base.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx)
            });
            assert!(base.read(cx).focus_handle(cx).is_focused(window));
        });
        cx.simulate_input("main");
        press(cx, "enter");
        round_trip(cx, &conn, &asked);
        assert!(dialog_open(cx) && saved(&asked).is_empty());
        cx.executor().advance_clock(DEBOUNCE);
        wait_for(cx, "références", |cx| {
            cx.debug_bounds("project-settings-ref-0").is_some()
        });
        click(cx, "project-settings-ref-0");
        assert_eq!(base.read_with(cx, |i, _| i.value()), "origin/main");
        assert!(cx.debug_bounds("project-settings-ref-0").is_none());
        save(cx);
        assert_eq!(saved(&asked)[0].base_ref.as_deref(), Some("origin/main"));
    }

    /// Projet dossier : ni base ni scripts, seulement le fichier et la confiance.
    #[gpui::test]
    fn folder_project_has_no_scripts(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, read());
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        for folder in [false, true] {
            let mut project = shell.read_with(cx, |s, cx| {
                s.projects.read(cx).snapshot().unwrap().projects[0].clone()
            });
            if folder {
                project.kind = "folder".into();
            }
            let (conn, weak) = (conn.clone(), shell.downgrade());
            cx.update(|window, cx| show(&project, read(), conn, weak, window, cx));
            frame(cx);
            assert_eq!(
                cx.debug_bounds("project-settings-policy-ask").is_none(),
                folder
            );
            assert!(cx.debug_bounds("project-settings-always").is_some());
            assert!(cx.debug_bounds("project-settings-approved").is_some());
            click(cx, "project-settings-cancel");
            cx.executor().advance_clock(Duration::from_secs(1));
            frame(cx);
        }
    }

    /// Démon sans `CAP_WORKTREE`, ou aucun projet visé : un toast, aucun dialogue.
    #[gpui::test]
    fn unavailable_shows_toast(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, read());
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        shell.update_in(cx, |s, window, cx| {
            let project = s.projects.read(cx).snapshot().unwrap().projects[0].clone();
            open(project, conn, false, window, cx)
        });
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1);
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("", false, window, cx)
        });
        cx.dispatch_action(crate::commands::ProjectSettings);
        frame(cx);
        assert_eq!(toasts(cx), 2);
    }
}
