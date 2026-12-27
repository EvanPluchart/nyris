//! Confiance des scripts du dépôt (spec J3 §5.8) : l'invite qui montre le script entier avant de
//! l'approuver, « Relancer le setup », et le setup sauté parce que la branche porte un autre script.
//!
//! L'utilisateur approuve ce qu'il lit : rien n'est coupé, un caractère caché est échappé, et
//! l'empreinte rendue au démon est celle reçue avec le contenu montré.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, Role, ScrollHandle, SharedString,
    WeakEntity, Window, div, point, prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};

use super::new_workspace::file_error;
use super::{call, error_text, menu, model, operations, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;
use crate::terminal::quick_commands::Review;
use nyris_ui::zoom::scaled;

/// Portée de « Toujours » : `is_trusted` du démon ne compare plus rien, de quelque nature que soit
/// le script.
pub(crate) const ALWAYS: &str = "« Toujours pour ce projet » approuve tous les scripts du projet (setup, \
     archive et commandes), versions à venir comprises, sans plus les montrer.";

/// Réponse à l'invite ; Échap ou ✕ n'en donnent aucune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustChoice {
    RunAndTrust,
    Skip,
    Always,
}

/// Invite sur `content`, d'empreinte `hash`, de nature `kind` (`setup`, `archive`, `commands`) dans
/// le fichier `file` du dépôt ; `on` reçoit le choix, l'invite fermée. Contenu ou empreinte
/// inconnus : rien ne s'approuve. Les commandes rapides du dépôt passent par elle (`review_commands`).
pub fn prompt(
    file: &str,
    kind: &str,
    content: &str,
    hash: &str,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let labels = (title(kind, file), run_label(kind), skip_label(kind));
    open(file, labels, content, hash, false, on, window, cx);
}

/// Invite sur les commandes non approuvées du fichier du dépôt (menu des commandes rapides) :
/// « Faire confiance » enregistre leur empreinte, « Toujours » tout le projet ; les réglages sont
/// relus ensuite, et le menu suivant les montre.
pub(crate) fn review_commands(r: Review, window: &mut Window, cx: &mut App) {
    let (file, content, hash) = (r.file.clone(), r.content.clone(), r.hash.clone());
    let on = move |choice, _: &mut Window, cx: &mut App| {
        let always = match choice {
            TrustChoice::Skip => return,
            TrustChoice::RunAndTrust => false,
            TrustChoice::Always => true,
        };
        let model = cx.try_global::<model::Current>().and_then(|c| c.model());
        let Some((model, conn)) = model.and_then(|m| Some((m.clone(), m.read(cx).conn()?))) else {
            return crate::terminal::view::offline_hint(cx);
        };
        let trust = v1::HookTrust {
            project_id: r.project_id.clone(),
            file: r.file.clone(),
            kind: "commands".into(),
            hash: r.hash.clone(),
            always,
        };
        let project = r.project_id.clone();
        let sent = call(cx, async move { conn.hook_trust(trust).await });
        cx.spawn(async move |cx| {
            let sent = sent.await;
            cx.update(|cx| match sent {
                Ok(()) => model.update(cx, |m, cx| m.settings_written(&project, cx)),
                Err(e) => show_toast(
                    Notification::error(error_text(&e)).title("Commandes non approuvées"),
                    cx,
                ),
            });
        })
        .detach();
    };
    prompt(&file, "commands", &content, &hash, on, window, cx);
}

/// `prompt` sur le script de setup `s`. Source `both` : `s.script` n'est que la part du fichier, et
/// l'invite dit que le script local, jamais soumis à approbation, tourne après elle, si `local_runs`
/// (faux : case « Lancer le setup » décochée, ou rien ne part). `trust_only` : l'approbation ne lance
/// rien (« Revoir » des commandes d'onglet).
pub(crate) fn prompt_setup(
    s: &v1::SetupInfo,
    trust_only: bool,
    local_runs: bool,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let local = s.source == "both" && local_runs;
    let labels = setup_labels(&s.script, trust_only);
    open(&s.file, labels, &s.script, &s.hash, local, on, window, cx);
}

/// Titre et boutons de l'invite d'un contenu de setup : le script, les commandes des onglets par
/// défaut (`# defaultTabs[i]`, qu'aucun script ne peut imiter), ou les deux ; `trust_only` : rien ne
/// part à l'approbation.
fn setup_labels(content: &str, trust_only: bool) -> (String, &'static str, &'static str) {
    const TABS: &str = "# defaultTabs[";
    let mixed = !content.starts_with(TABS) && content.contains(&format!("\n{TABS}"));
    let what = if content.starts_with(TABS) {
        "les commandes des onglets par défaut"
    } else if mixed {
        "le script de setup et les commandes des onglets par défaut"
    } else {
        "le script de setup"
    };
    match trust_only {
        // Les onglets déjà ouverts ne relancent pas leurs commandes : seul le setup est exécuté.
        false if mixed => (
            "Exécuter le script de setup et approuver les commandes des onglets par défaut ?"
                .into(),
            "Exécuter et faire confiance",
            "Ne pas exécuter",
        ),
        true => (
            format!("Approuver {what} ?"),
            "Faire confiance",
            "Ne pas approuver",
        ),
        false => (
            format!("Exécuter {what} ?"),
            "Exécuter et faire confiance",
            "Ne pas exécuter",
        ),
    }
}

/// `prompt` sur le script d'archive de `c`, source `both` dite comme celle d'un setup.
pub(crate) fn prompt_archive(
    c: &v1::DeleteCheck,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (file, script, local) = (
        &c.archive_file,
        &c.archive_script,
        c.archive_source == "both",
    );
    open(
        file,
        (
            title("archive", file),
            run_label("archive"),
            skip_label("archive"),
        ),
        script,
        &c.archive_hash,
        local,
        on,
        window,
        cx,
    );
}

#[allow(clippy::too_many_arguments)]
fn open(
    file: &str,
    (title, run, skip): (String, &'static str, &'static str),
    content: &str,
    hash: &str,
    local: bool,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (file, _) = visible(file);
    let short: String = hash.chars().take(12).collect();
    let summary = format!("{file} · {} · empreinte {short}", lines(content));
    let known = !content.trim().is_empty() && !hash.is_empty();
    #[cfg(test)]
    tests::RUN_LABEL.with(|c| c.set(Some(run)));
    let script = Script::view(Some(summary), content, cx);
    let on = Rc::new(on);
    window.open_dialog(cx, move |dialog, _, cx| {
        let button = |id: &'static str, label: &'static str, choice: TrustChoice| {
            let on = on.clone();
            Button::new(id)
                .label(label)
                .debug_selector(move || id.into())
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    on(choice, window, cx);
                })
        };
        dialog
            .title(title.clone())
            .keyboard(true)
            .w(scaled(640., cx))
            .child(script.clone())
            .when(local, |d| {
                d.child(
                    div()
                        .debug_selector(|| "trust-local".into())
                        .text_sm()
                        .child("Votre script local, non montré ici, s'exécutera ensuite."),
                )
            })
            .when(known, |d| {
                d.child(
                    div()
                        .debug_selector(|| "trust-scope".into())
                        .text_sm()
                        .child(ALWAYS),
                )
            })
            .on_ok(enter_presses_the_button)
            .footer(
                DialogFooter::new()
                    .when(known, |f| {
                        f.child(button(
                            "trust-always",
                            "Toujours pour ce projet",
                            TrustChoice::Always,
                        ))
                    })
                    .child(button("trust-skip", skip, TrustChoice::Skip))
                    .when(known, |f| {
                        f.child(button("trust-run", run, TrustChoice::RunAndTrust).primary())
                    }),
            )
    });
}

/// « N lignes ».
pub(crate) fn lines(script: &str) -> String {
    match script.lines().count() {
        n @ (0 | 1) => format!("{n} ligne"),
        n => format!("{n} lignes"),
    }
}

/// Focus à l'ouverture d'un dialogue, sur `target` (son bouton principal) ; à appeler dans son
/// constructeur, exécuté à chaque image. Demandé après `open_dialog`, il se perd : le bouton n'est pas
/// encore dans l'arbre, et le premier arrêt de tabulation (« Annuler ») le prend.
pub(crate) fn first_focus(target: &FocusHandle) -> impl Fn(&mut Window, &mut App) + 'static {
    let (target, first) = (target.clone(), Cell::new(true));
    move |window, cx| {
        if first.take() {
            window.focus(&target, cx);
        }
    }
}

/// `on_ok` d'un dialogue où Entrée ne doit rien décider d'elle-même : elle va au bouton focalisé
/// (la liaison de gpui-kit la prendrait avant lui), et à rien d'autre. Un champ focalisé l'a déjà
/// reçue (`PressEnter`) : propagée, elle s'y taperait, et ce changement effacerait l'erreur affichée.
pub(crate) fn enter_presses_the_button(_: &ClickEvent, window: &mut Window, cx: &mut App) -> bool {
    if !window.has_focused_input(cx) {
        cx.propagate();
    }
    false
}

/// `on_ok` d'un dialogue où Entrée lance `run`, sauf « Annuler » (`cancel`) focalisé, qu'elle presse.
pub(crate) fn enter_runs(
    cancel: &FocusHandle,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static {
    let cancel = cancel.clone();
    move |e, window, cx| {
        if cancel.is_focused(window) {
            return enter_presses_the_button(e, window, cx);
        }
        run(window, cx);
        false
    }
}

fn title(kind: &str, file: &str) -> String {
    match kind {
        "archive" => "Exécuter le script d'archive ?".into(),
        "commands" => format!("Approuver les commandes de {file} ?"),
        _ => "Exécuter le script de setup ?".into(),
    }
}

fn run_label(kind: &str) -> &'static str {
    match kind {
        "commands" => "Faire confiance",
        _ => "Exécuter et faire confiance",
    }
}

fn skip_label(kind: &str) -> &'static str {
    match kind {
        "commands" => "Ne pas approuver",
        _ => "Ne pas exécuter",
    }
}

/// `text` tel qu'on le lit avant de l'approuver, et le nombre de caractères cachés qu'il porte
/// (`escape_hidden`, sur le texte d'origine : un CR seul devant un CRLF reste compté). Tabulations
/// en espaces, CRLF en fin de ligne simple.
pub(crate) fn visible(text: &str) -> (String, usize) {
    let (out, hidden) = escape_hidden(text);
    (out.replace("\r\n", "\n").replace('\t', "    "), hidden)
}

/// `text` avec chaque caractère caché échappé en `\u{…}`, et leur nombre : contrôles, sens
/// d'écriture, invisibles, blancs autres que l'espace. Gardés : `\n`, `\t`, `\r` suivi de `\n`.
/// Règle unique de l'approbation et du diff.
pub(crate) fn escape_hidden(text: &str) -> (String, usize) {
    escape_hidden_but(text, |_| false)
}

/// `escape_hidden` qui garde les insécables d'un texte français (U+00A0, U+202F) : le résultat d'un
/// conflit, qu'on édite, n'est pas en lecture seule pour une espace de typographie.
pub(crate) fn escape_hidden_keeping_french_spaces(text: &str) -> (String, usize) {
    escape_hidden_but(text, nyris_runtime::hidden::french_space)
}

fn escape_hidden_but(text: &str, keep: impl Fn(char) -> bool) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut hidden = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let kept =
            matches!(c, '\n' | '\t' | ' ') || keep(c) || (c == '\r' && chars.peek() == Some(&'\n'));
        if !kept && nyris_runtime::hidden::hidden(c) {
            hidden += 1;
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    (out, hidden)
}

/// Avertissement pour `n` caractères cachés échappés par `visible`.
pub(crate) fn hidden_text(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 caractère caché, montré en \\u{…}".to_owned()),
        n => Some(format!("{n} caractères cachés, montrés en \\u{{…}}")),
    }
}

/// Texte du dépôt (script, sortie), en entier : passe à la ligne, défile au clavier.
pub(crate) struct Script {
    /// Ligne au-dessus du texte : fichier, longueur, empreinte.
    summary: Option<String>,
    /// Texte montré (`visible`).
    pub(crate) text: SharedString,
    /// Caractères cachés échappés dans `text`.
    hidden: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// Première image : le texte prend le focus, pas un bouton.
    focus_now: bool,
}

impl Script {
    pub(crate) fn view(summary: Option<String>, content: &str, cx: &mut App) -> Entity<Self> {
        let (text, hidden) = visible(content);
        let view = cx.new(|cx| Self {
            summary,
            text: text.into(),
            hidden,
            // Avec `track_focus`, gpui lit l'arrêt de tabulation sur la poignée, pas sur le div.
            focus: cx.focus_handle().tab_stop(true).tab_index(0),
            scroll: ScrollHandle::new(),
            focus_now: true,
        });
        #[cfg(test)]
        tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
        view
    }

    /// ↑/↓, PgPréc/PgSuiv, Début/Fin.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let step = scaled(20., cx);
        let (line, page) = (step, self.scroll.bounds().size.height - step);
        let at = self.scroll.offset();
        let bottom = -self.scroll.max_offset().y;
        let to = match e.keystroke.key.as_str() {
            "up" => at.y + line,
            "down" => at.y - line,
            "pageup" => at.y + page,
            "pagedown" => at.y - page,
            "home" => px(0.),
            "end" => bottom,
            _ => return,
        };
        cx.stop_propagation();
        self.scroll
            .set_offset(point(at.x, to.max(bottom).min(px(0.))));
        cx.notify();
    }
}

impl Render for Script {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_now) {
            window.focus(&self.focus, cx);
        }
        let theme = cx.theme();
        let focused = self.focus.is_focused(window);
        v_flex()
            .gap_2()
            .children(
                self.summary
                    .clone()
                    .map(|s| div().text_sm().text_color(theme.muted_foreground).child(s)),
            )
            .children(hidden_text(self.hidden).map(|h| {
                div()
                    .debug_selector(|| "trust-hidden".into())
                    .text_sm()
                    .text_color(theme.danger)
                    .child(h)
            }))
            .child(
                div()
                    .id("trust-script")
                    .debug_selector(|| "trust-script".into())
                    .role(Role::Document)
                    .aria_label(self.text.clone())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key))
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .max_h(scaled(320., cx))
                    .w_full()
                    .p_2()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(if focused { theme.ring } else { theme.border })
                    .bg(theme.muted)
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .child(self.text.clone()),
            )
    }
}

/// « Relancer le setup » de l'espace visé ; le script a changé depuis son approbation : l'invite.
pub(crate) fn run_setup(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(ws) = menu::space(shell, window, cx).filter(|w| w.gone_at.is_none()) else {
        return;
    };
    if ws.kind != "worktree" {
        struct NotWorktree;
        let text = "Le setup ne se lance que dans un worktree";
        show_toast(Notification::info(text).id::<NotWorktree>(), cx);
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    if !model::worktree_supported(&conn) {
        operations::unavailable(cx);
        return;
    }
    let shell = cx.weak_entity();
    cx.spawn_in(window, async move |_, cx| {
        let started = {
            let (conn, ws) = (conn.clone(), ws.clone());
            call(cx, async move {
                let s = setup_of(&conn, &ws).await?;
                // Fichier invalide : ignoré, et dit ; le script local, lui, tourne.
                let ignored =
                    (!s.file_error.is_empty()).then(|| file_error(&s.file, &s.file_error));
                // Sans setup, rien à relancer : `None`.
                if s.source.is_empty() {
                    return Ok((ignored, None));
                }
                Ok((ignored, Some(conn.setup_run(&ws.id, "").await)))
            })
            .await
        };
        cx.update(|window, cx| {
            let (ignored, started) = match started {
                Ok(read) => read,
                Err(e) => return not_started(&e, cx),
            };
            let told = ignored.is_some();
            if let Some(text) = ignored {
                struct FileIgnored;
                let toast = Notification::error(text).title("Fichier du dépôt ignoré");
                show_toast(toast.id::<FileIgnored>(), cx);
            }
            match started {
                Some(Ok(())) => {}
                None if told => {}
                None => {
                    struct NoSetup;
                    let text = "Aucun script de setup dans cet espace";
                    show_toast(Notification::info(text).id::<NoSetup>(), cx)
                }
                Some(Err(e)) if code(&e) == "setup_trust_mismatch" => {
                    review(shell, conn, ws.id, String::new(), None, false, window, cx)
                }
                Some(Err(e)) => not_started(&e, cx),
            }
        })
        .ok();
    })
    .detach();
}

fn code(e: &ClientError) -> &str {
    match e {
        ClientError::Daemon(e) => &e.code,
        _ => "",
    }
}

fn not_started(e: &ClientError, cx: &mut App) {
    let text = match code(e) {
        // Le terminal du setup précédent vit encore.
        "conflict" => "Le setup de cet espace tourne encore".into(),
        _ => error_text(e),
    };
    show_toast(Notification::error(text).title("Setup non lancé"), cx);
}

/// Setup sauté à la création (`setup_trust_mismatch`) : la branche porte un autre script que celui
/// d'empreinte `approved`. « Revoir » le montre.
pub(crate) fn changed_toast(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    workspace_id: String,
    approved: String,
    cx: &mut App,
) {
    let text = "Setup sauté : le script a changé dans la branche";
    review_toast(text, false, shell, conn, workspace_id, approved, cx);
}

/// Toast `text` d'un contenu du dépôt non lancé à la création (setup, commandes des onglets par
/// défaut), avec « Revoir » : le contenu de l'espace, puis `setup_run`, qui retient la confiance.
/// `trust_only` : seulement la confiance, aucun setup lancé (« Relancer le setup » le fera).
pub(crate) fn review_toast(
    text: &'static str,
    trust_only: bool,
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    workspace_id: String,
    approved: String,
    cx: &mut App,
) {
    struct Changed;
    let toast = Notification::warning(text)
        .id1::<Changed>(SharedString::from(workspace_id.clone()))
        .action(move |_, _, cx| {
            let (shell, conn) = (shell.clone(), conn.clone());
            let (id, approved) = (workspace_id.clone(), approved.clone());
            let note = cx.entity().downgrade();
            Button::new("trust-review")
                .label("Revoir")
                .debug_selector(|| "trust-review".into())
                .on_click(move |_, window, cx| {
                    // Rien ne s'ouvrirait par-dessus : le toast reste, seul accès au script.
                    if window.has_active_dialog(cx) {
                        return;
                    }
                    let (id, approved) = (id.clone(), approved.clone());
                    let (shell, conn, note) = (shell.clone(), conn.clone(), note.clone());
                    let note = Some(note);
                    review(shell, conn, id, approved, note, trust_only, window, cx);
                })
        });
    show_toast(toast, cx);
}

/// Setup de l'espace `ws`, lu dans son worktree. Un démon qui ne connaît pas `workspace_id` rend
/// celui du checkout principal.
async fn setup_of(conn: &Connection, ws: &v1::Workspace) -> Result<v1::SetupInfo, ClientError> {
    let req = v1::WorkspaceCreatePreview {
        project_id: ws.project_id.clone(),
        branch: ws.branch.clone(),
        existing_branch: true,
        workspace_id: ws.id.clone(),
        ..Default::default()
    };
    let preview = conn.workspace_create_preview(req).await?;
    Ok(preview.setup.unwrap_or_default())
}

/// Ce qu'on dit d'un setup qui n'est pas à approuver.
fn not_to_review(s: &v1::SetupInfo) -> &'static str {
    let read = matches!(s.source.as_str(), "file" | "both") && s.file_error.is_empty();
    if read && s.trusted {
        "Ce script est déjà approuvé : « Relancer le setup » le lance"
    } else {
        "Nyris n'a pas reçu le script de cet espace : lisez-le dans son dossier"
    }
}

/// Script du dépôt pas encore approuvé, dont le contenu et l'empreinte sont connus.
pub(crate) fn needs_trust(s: &v1::SetupInfo) -> bool {
    matches!(s.source.as_str(), "file" | "both")
        && !s.trusted
        && !s.script.trim().is_empty()
        && !s.hash.is_empty()
}

/// Montre le script de setup de l'espace `id`, puis le lance s'il est approuvé. `approved` :
/// l'empreinte que le démon vient de refuser pour cet espace. S'il rend ce script-là, ou un script déjà
/// approuvé, ce n'est pas celui de l'espace (démon qui a lu le checkout principal) : le montrer comme
/// tel mentirait. `setup_run` compare encore l'empreinte montrée à celle de l'espace, tant que le
/// projet n'est pas « toujours » approuvé : d'où l'ordre de `start`. `note` : le toast qui y mène, fermé une fois le script (ou l'avis qui en tient lieu) montré, pas avant.
#[allow(clippy::too_many_arguments)]
fn review(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    id: String,
    approved: String,
    note: Option<WeakEntity<Notification>>,
    trust_only: bool,
    window: &mut Window,
    cx: &mut App,
) {
    // Résolu une fois, pour l'invite et pour l'action : un ancien démon (sans `trust_only`) lance le
    // setup, son invite le dit. Jamais « approuver seulement » suivi d'un lancement.
    let trust_only = trust_only && conn.supports(nyris_protocol::CAP_SETUP_TRUST_ONLY);
    let dismiss = move |window: &mut Window, cx: &mut App| {
        if let Some(note) = note {
            note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
        }
    };
    let Some(ws) = shell.upgrade().and_then(|s| {
        let snap = s.read(cx).projects.read(cx).snapshot()?;
        snap.workspaces.iter().find(|w| w.id == id).cloned()
    }) else {
        return dismiss(window, cx);
    };
    window
        .spawn(cx, async move |cx| {
            let project = ws.project_id.clone();
            let found = {
                let conn = conn.clone();
                call(cx, async move { setup_of(&conn, &ws).await }).await
            };
            cx.update(|window, cx| match found {
                // Un autre dialogue ouvert pendant la lecture : il garde la place.
                Ok(_) if window.has_active_dialog(cx) => {}
                Ok(s) if needs_trust(&s) && s.hash != approved => {
                    let (file, hash) = (s.file.clone(), s.hash.clone());
                    let on = move |choice, _: &mut Window, cx: &mut App| {
                        let trust = v1::HookTrust {
                            project_id: project.clone(),
                            file: file.clone(),
                            kind: "setup".into(),
                            hash: hash.clone(),
                            always: true,
                        };
                        match choice {
                            TrustChoice::Skip => {}
                            TrustChoice::RunAndTrust => {
                                start(conn.clone(), &id, trust, false, trust_only, cx)
                            }
                            TrustChoice::Always => {
                                start(conn.clone(), &id, trust, true, trust_only, cx)
                            }
                        }
                    };
                    dismiss(window, cx);
                    prompt_setup(&s, trust_only, !trust_only, on, window, cx);
                }
                Ok(s) => {
                    struct Unread;
                    dismiss(window, cx);
                    let toast =
                        Notification::warning(not_to_review(&s)).title("Script de setup non lancé");
                    show_toast(toast.id::<Unread>(), cx)
                }
                Err(e) => not_started(&e, cx),
            })
            .ok();
        })
        .detach();
}

/// Lance le setup de l'espace `id` avec l'empreinte approuvée ; `always` : étend ensuite la confiance
/// au projet. Jamais avant : elle ferait accepter le script de la branche sans comparer
/// l'empreinte, alors que celui montré peut en être un autre (voir `review`).
/// `trust_only` : seulement la confiance (`setup_trust`), déjà accordé à la capacité du démon par
/// `review`, comme l'invite qui l'a promis.
fn start(
    conn: Arc<Connection>,
    id: &str,
    trust: v1::HookTrust,
    always: bool,
    trust_only: bool,
    cx: &mut App,
) {
    let (id, hash) = (id.to_owned(), trust.hash.clone());
    let run = call(cx, async move {
        match trust_only {
            true => conn.setup_trust(&id, &hash).await?,
            false => conn.setup_run(&id, &hash).await?,
        }
        Ok(match always {
            true => conn.hook_trust(trust).await.err(),
            false => None,
        })
    });
    cx.spawn(async move |cx| {
        let done = run.await;
        let (partial, refused) = match trust_only {
            true => (
                "Confiance retenue pour ce contenu, pas pour tout le projet",
                "Confiance non enregistrée",
            ),
            false => ("Setup lancé, confiance non enregistrée", ""),
        };
        cx.update(|cx| match done {
            Ok(None) => {}
            Ok(Some(e)) => show_toast(Notification::error(error_text(&e)).title(partial), cx),
            Err(e) if trust_only => {
                show_toast(Notification::error(error_text(&e)).title(refused), cx)
            }
            Err(e) => not_started(&e, cx),
        });
    })
    .detach();
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::{TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::sidebar::new_workspace::tests::{
        Asked, WORKTREE, click, click_toast, dialog_open, fake_with, frame, press, refusal,
        round_trip, shell_on, toasts, wait_for, window,
    };

    thread_local! {
        /// Dernier script montré.
        pub(crate) static OPEN: RefCell<Option<Entity<Script>>> = const { RefCell::new(None) };
        /// Bouton d'approbation de la dernière invite.
        pub(crate) static RUN_LABEL: Cell<Option<&'static str>> = const { Cell::new(None) };
    }

    pub(crate) const HASH: &str = "0123456789abcdef0123456789abcdef";

    pub(crate) fn shown() -> Entity<Script> {
        OPEN.with(|c| c.borrow().clone()).expect("script montré")
    }

    type Choices = Rc<RefCell<Vec<TrustChoice>>>;

    fn prompted(cx: &mut VisualTestContext, kind: &str, content: &str) -> Choices {
        let choices = Choices::default();
        let noted = choices.clone();
        cx.update(|window, cx| {
            let on = move |c, _: &mut Window, _: &mut App| noted.borrow_mut().push(c);
            prompt("orca.yaml", kind, content, HASH, on, window, cx)
        });
        frame(cx);
        choices
    }

    /// Le script en entier, son fichier, son nombre de lignes, l'empreinte abrégée ; un long script
    /// défile jusqu'à sa fin au clavier.
    #[gpui::test]
    fn prompt_shows_script_and_short_hash(cx: &mut TestAppContext) {
        let cx = window(cx);
        let script: String = (0..500).map(|n| format!("echo {n}\n")).collect();
        prompted(cx, "setup", script.trim());
        assert!(cx.debug_bounds("trust-script").is_some());
        let view = shown();
        view.read_with(cx, |v, _| {
            let summary = v.summary.clone().unwrap();
            assert_eq!(v.text.as_ref(), script.trim(), "rien de coupé");
            for part in ["orca.yaml", "500 lignes", "0123456789ab"] {
                assert!(summary.contains(part), "{part} : {summary}");
            }
            assert!(!summary.contains(&HASH[..13]), "{summary}");
            assert!(v.scroll.max_offset().y > px(0.), "défilable");
        });
        cx.simulate_keystrokes("end");
        frame(cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.scroll.offset().y, -v.scroll.max_offset().y, "la fin");
        });
        cx.simulate_keystrokes("home");
        frame(cx);
        view.read_with(cx, |v, _| assert_eq!(v.scroll.offset().y, px(0.)));
        // Pas d'une ligne à l'échelle de l'interface : 40 px à 200 %.
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx);
        cx.simulate_keystrokes("down");
        frame(cx);
        view.read_with(cx, |v, _| assert_eq!(v.scroll.offset().y, px(-40.)));
    }

    /// Le script est un arrêt de tabulation : quitté par Tab, il revient dans le cycle.
    #[gpui::test]
    fn script_is_reachable_by_tab(cx: &mut TestAppContext) {
        let cx = window(cx);
        prompted(cx, "setup", "make");
        let on_script = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| shown().read(cx).focus.is_focused(window))
        };
        assert!(on_script(cx), "le script a le focus à l'ouverture");
        press(cx, "tab");
        assert!(!on_script(cx), "Tab quitte le script");
        let back = (0..8).any(|_| {
            press(cx, "tab");
            on_script(cx)
        });
        assert!(back, "le script, atteint par Tab");
    }

    /// Une ligne très longue passe à la ligne : rien hors du cadre.
    #[gpui::test]
    fn long_line_wraps(cx: &mut TestAppContext) {
        let cx = window(cx);
        prompted(cx, "setup", &format!("true;{}rm x", "a".repeat(5000)));
        shown().read_with(cx, |v, _| {
            assert_eq!(v.scroll.max_offset().x, px(0.));
            assert!(v.scroll.max_offset().y > px(0.), "sur plusieurs lignes");
        });
    }

    /// Texte que l'on écrit (résultat d'un conflit) : U+00A0 et U+202F restent, le reste est échappé.
    #[test]
    fn french_spaces_are_kept_when_editing() {
        assert_eq!(
            escape_hidden_keeping_french_spaces("a\u{a0}b\u{202f}c\u{202e}\u{3000}"),
            ("a\u{a0}b\u{202f}c\\u{202e}\\u{3000}".into(), 2)
        );
        assert_eq!(escape_hidden("a\u{a0}").1, 1);
    }

    /// Contrôles, sens d'écriture, invisibles, espaces exotiques : échappés et comptés ; accents,
    /// tabulations et fins de ligne restent lisibles.
    #[test]
    fn hidden_characters_are_shown() {
        assert_eq!(
            visible("a\u{202e}b\u{200b}\u{1b}[2K"),
            ("a\\u{202e}b\\u{200b}\\u{1b}[2K".into(), 3)
        );
        for c in [
            '\r',
            '\u{a0}',
            '\u{ad}',
            '\u{34f}',
            '\u{115f}',
            '\u{2028}',
            '\u{2800}',
            '\u{3000}',
            '\u{3164}',
            '\u{fe0f}',
            '\u{fff9}',
            '\u{e0041}',
            '\u{e0101}',
        ] {
            let (text, n) = visible(&format!("a{c}b"));
            assert_eq!((text.contains(c), n), (false, 1), "{c:?}");
        }
        assert_eq!(visible("é\r\n\tà"), ("é\n    à".into(), 0));
    }

    /// Un CR seul devant un CRLF reste caché : l'échappement passe avant la normalisation.
    #[test]
    fn lone_cr_before_crlf_is_hidden() {
        assert_eq!(visible("a\r\r\nb"), ("a\\u{d}\nb".into(), 1));
        assert_eq!(visible("a\r\nb\r\n"), ("a\nb\n".into(), 0));
    }

    /// Le titre et les boutons suivent la nature de ce qu'on approuve (C23).
    #[test]
    fn title_fits_the_kind() {
        assert_eq!(title("setup", "x"), "Exécuter le script de setup ?");
        assert_eq!(title("archive", "x"), "Exécuter le script d'archive ?");
        assert_eq!(
            title("commands", "orca.yaml"),
            "Approuver les commandes de orca.yaml ?"
        );
    }

    /// Chaque bouton rend son choix, une fois, et ferme l'invite.
    #[gpui::test]
    fn buttons_give_their_choice(cx: &mut TestAppContext) {
        let cx = window(cx);
        for (button, choice) in [
            ("trust-run", TrustChoice::RunAndTrust),
            ("trust-skip", TrustChoice::Skip),
            ("trust-always", TrustChoice::Always),
        ] {
            let choices = prompted(cx, "setup", "make");
            click(cx, button);
            assert_eq!(*choices.borrow(), [choice]);
            assert!(!dialog_open(cx));
        }
    }

    /// Entrée dès l'ouverture n'approuve rien ; sur un bouton choisi au clavier, elle le presse.
    /// Échap ne répond rien.
    #[gpui::test]
    fn stray_enter_approves_nothing(cx: &mut TestAppContext) {
        let cx = window(cx);
        let choices = prompted(cx, "setup", "make");
        press(cx, "enter");
        press(cx, "space");
        assert!(choices.borrow().is_empty() && dialog_open(cx));
        // Le script, puis « Toujours », « Ne pas exécuter ».
        press(cx, "tab");
        press(cx, "tab");
        press(cx, "enter");
        assert_eq!(*choices.borrow(), [TrustChoice::Skip]);
        assert!(!dialog_open(cx));
        let choices = prompted(cx, "setup", "make");
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert!(choices.borrow().is_empty() && !dialog_open(cx));
    }

    /// Contenu ou empreinte manquants : rien à approuver.
    #[gpui::test]
    fn unknown_content_cannot_be_approved(cx: &mut TestAppContext) {
        let cx = window(cx);
        prompted(cx, "setup", " ");
        assert!(cx.debug_bounds("trust-skip").is_some());
        assert!(cx.debug_bounds("trust-run").is_none());
        assert!(cx.debug_bounds("trust-always").is_none());
    }

    /// Setup d'un espace de branche `branch` ; `info` : ce que dit l'aperçu de cette branche.
    fn preview_of(info: v1::SetupInfo) -> Reply {
        Reply::CreatePreview(v1::CreatePreview {
            setup: Some(info),
            ..Default::default()
        })
    }

    fn branch_setup() -> v1::SetupInfo {
        v1::SetupInfo {
            source: "file".into(),
            file: "orca.yaml".into(),
            script: "make autre".into(),
            hash: HASH.into(),
            ..Default::default()
        }
    }

    fn setup_runs(asked: &Asked) -> Vec<(String, String)> {
        let asked = asked.lock().unwrap();
        let run = |m: &Method| match m {
            Method::SetupRun(r) => Some((r.workspace_id.clone(), r.approved_hash.clone())),
            _ => None,
        };
        asked.iter().filter_map(run).collect()
    }

    /// Espaces dont le setup a été demandé.
    fn asked_of(asked: &Asked) -> Vec<String> {
        let asked = asked.lock().unwrap();
        let of = |m: &Method| match m {
            Method::WorkspaceCreatePreview(p) => Some(p.workspace_id.clone()),
            _ => None,
        };
        asked.iter().filter_map(of).collect()
    }

    /// Setup sauté (`setup_trust_mismatch`) : toast, « Revoir » montre le script de la branche, puis
    /// `setup_run` avec son empreinte ; « Toujours » étend ensuite la confiance au projet.
    #[gpui::test]
    fn skipped_setup_is_reviewed(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreatePreview(_) => Some(preview_of(branch_setup())),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        for (button, always) in [("trust-run", false), ("trust-always", true)] {
            asked.lock().unwrap().clear();
            let weak = shell.downgrade();
            let link = conn.clone();
            cx.update(|_, cx| changed_toast(weak, link, "w2".into(), "ancienne".into(), cx));
            frame(cx);
            click_toast(cx, "trust-review");
            wait_for(cx, "invite", dialog_open);
            frame(cx);
            shown().read_with(cx, |v, _| assert_eq!(v.text.as_ref(), "make autre"));
            click(cx, button);
            wait_for(cx, "relancé", |_| !setup_runs(&asked).is_empty());
            assert_eq!(setup_runs(&asked), [("w2".to_owned(), HASH.to_owned())]);
            assert_eq!(asked_of(&asked), ["w2"], "le script de cet espace");
            round_trip(cx, &conn, &asked);
            let last = asked.lock().unwrap().last().cloned();
            let trusted = matches!(last, Some(Method::HookTrust(t)) if t.always && t.kind == "setup" && t.hash == HASH && t.file == "orca.yaml" && t.project_id == "p-orca");
            assert_eq!(trusted, always, "{button} : après le lancement accepté");
        }
    }

    /// Invite d'un contenu de setup : nomme ce qu'elle approuve (script, commandes des onglets, les
    /// deux), et ne promet aucune exécution quand rien ne part (`trust_only`).
    #[test]
    fn setup_prompt_names_tab_commands() {
        let tabs = "# defaultTabs[1] Dev\nmake dev";
        let both = "make\n\n# defaultTabs[1] Dev\nmake dev";
        let run = ("Exécuter et faire confiance", "Ne pas exécuter");
        let trust = ("Faire confiance", "Ne pas approuver");
        for (content, trust_only, title, (ok, skip)) in [
            ("make", false, "Exécuter le script de setup ?", run),
            (
                tabs,
                false,
                "Exécuter les commandes des onglets par défaut ?",
                run,
            ),
            (
                both,
                false,
                "Exécuter le script de setup et approuver les commandes des onglets par défaut ?",
                run,
            ),
            (
                tabs,
                true,
                "Approuver les commandes des onglets par défaut ?",
                trust,
            ),
        ] {
            assert_eq!(
                setup_labels(content, trust_only),
                (title.to_owned(), ok, skip),
                "{content:?}"
            );
        }
    }

    /// « Revoir » des commandes d'onglet : démon qui sait (`CAP_SETUP_TRUST_ONLY`), la confiance seule
    /// (`trust_only`) ; ancien démon, `setup_run` comme avant.
    fn tabs_reviewed(cx: &mut TestAppContext, caps: &[&str]) -> (Option<&'static str>, Vec<bool>) {
        let tabs = v1::SetupInfo {
            script: "# defaultTabs[1] Dev\nmake dev".into(),
            ..branch_setup()
        };
        let (conn, _dir, asked) = fake_with(cx, caps, move |m| match m {
            Method::WorkspaceCreatePreview(_) => Some(preview_of(tabs.clone())),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let (weak, link) = (shell.downgrade(), conn.clone());
        let text = "Commandes des onglets par défaut non lancées";
        cx.update(|_, cx| review_toast(text, true, weak, link, "w2".into(), String::new(), cx));
        frame(cx);
        click_toast(cx, "trust-review");
        wait_for(cx, "invite", dialog_open);
        frame(cx);
        let label = RUN_LABEL.with(Cell::take);
        click(cx, "trust-run");
        wait_for(cx, "confiance demandée", |_| {
            !setup_runs(&asked).is_empty()
        });
        let asked = asked.lock().unwrap();
        let only = |m: &Method| match m {
            Method::SetupRun(r) => Some(r.trust_only),
            _ => None,
        };
        (label, asked.iter().filter_map(only).collect())
    }

    #[gpui::test]
    fn tabs_review_trusts_only(cx: &mut TestAppContext) {
        let mut caps = WORKTREE.to_vec();
        caps.push(nyris_protocol::CAP_SETUP_TRUST_ONLY);
        let sent = tabs_reviewed(cx, &caps);
        assert_eq!(sent, (Some("Faire confiance"), vec![true]));
    }

    /// Ancien démon : l'invite annonce le lancement qui suivra, jamais « approuver seulement ».
    #[gpui::test]
    fn tabs_review_on_old_daemon_runs_setup(cx: &mut TestAppContext) {
        let sent = tabs_reviewed(cx, &WORKTREE);
        assert_eq!(sent, (Some("Exécuter et faire confiance"), vec![false]));
    }

    /// « Toujours » sur un script que le démon refuse pour cet espace (celui de la branche est un
    /// autre) : la confiance n'est pas étendue au projet, sinon le script jamais montré tournerait.
    #[gpui::test]
    fn always_is_not_sent_for_a_refused_script(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreatePreview(_) => Some(preview_of(branch_setup())),
            Method::SetupRun(_) => Some(Reply::Error(refusal("setup_trust_mismatch"))),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let (weak, link) = (shell.downgrade(), conn.clone());
        cx.update(|window, cx| {
            review(
                weak,
                link,
                "w2".into(),
                String::new(),
                None,
                false,
                window,
                cx,
            )
        });
        wait_for(cx, "invite", dialog_open);
        frame(cx);
        click(cx, "trust-always");
        wait_for(cx, "refus dit", |cx| toasts(cx) == 1);
        round_trip(cx, &conn, &asked);
        let trust = |m: &Method| matches!(m, Method::HookTrust(_));
        assert!(!asked.lock().unwrap().iter().any(trust));
    }

    /// « Revoir » sous un dialogue ouvert : rien, et le toast reste pour plus tard.
    #[gpui::test]
    fn review_waits_for_the_open_dialog(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let weak = shell.downgrade();
        cx.update(|_, cx| changed_toast(weak, conn, "w2".into(), String::new(), cx));
        frame(cx);
        prompted(cx, "setup", "make");
        click_toast(cx, "trust-review");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        frame(cx);
        assert!(cx.debug_bounds("trust-review").is_some(), "toast gardé");
        assert!(asked.lock().unwrap().is_empty());
    }

    /// `both` : l'aperçu ne porte que la part du fichier ; l'invite dit que le script local suit.
    #[gpui::test]
    fn local_part_is_announced(cx: &mut TestAppContext) {
        for (source, told) in [("file", false), ("both", true)] {
            let cx = window(cx);
            let mut preview = crate::sidebar::new_workspace::tests::preview();
            preview.setup = Some(v1::SetupInfo {
                source: source.into(),
                ..branch_setup()
            });
            crate::sidebar::new_workspace::tests::opened(cx, preview);
            click(cx, "new-workspace-create");
            assert!(cx.debug_bounds("trust-run").is_some());
            let shown = cx.debug_bounds("trust-local").is_some();
            assert_eq!(shown, told, "{source}");
        }
    }

    /// Fichier invalide : le démon répond `trusted`, avec ou sans script local. L'erreur est montrée
    /// et la création part sans rien faire approuver.
    #[gpui::test]
    fn invalid_file_asks_nothing(cx: &mut TestAppContext) {
        for (source, script, setup) in [("", "", ""), ("local", "make", "run")] {
            let cx = window(cx);
            let mut preview = crate::sidebar::new_workspace::tests::preview();
            preview.setup = Some(v1::SetupInfo {
                source: source.into(),
                file: "orca.yaml".into(),
                script: script.into(),
                trusted: true,
                policy: "run-by-default".into(),
                file_error: "ligne 3 : tabulation".into(),
                ..Default::default()
            });
            let (_view, sent) = crate::sidebar::new_workspace::tests::opened(cx, preview);
            assert!(cx.debug_bounds("new-workspace-file-error").is_some());
            click(cx, "new-workspace-create");
            assert!(cx.debug_bounds("trust-run").is_none());
            let req = &sent.borrow()[0].0;
            let sent = (req.setup.as_str(), req.approved_setup_hash.as_str());
            assert_eq!(sent, (setup, ""), "{source}");
        }
    }

    /// « Toujours » vaut pour tous les scripts du projet, versions à venir comprises : l'invite le
    /// dit, quel que soit celui qu'elle montre.
    #[gpui::test]
    fn always_says_what_it_covers(cx: &mut TestAppContext) {
        let cx = window(cx);
        for kind in ["setup", "archive", "commands"] {
            prompted(cx, kind, "make");
            assert!(cx.debug_bounds("trust-scope").is_some(), "{kind}");
            click(cx, "trust-skip");
        }
        for part in ["tous les scripts", "setup, archive et commandes", "à venir"] {
            assert!(ALWAYS.contains(part), "{part}");
        }
    }

    /// Un autre dialogue s'ouvre pendant la lecture du script : le toast, seul accès, reste.
    #[gpui::test]
    fn review_keeps_its_toast_until_shown(cx: &mut TestAppContext) {
        let gate = Arc::new(std::sync::Mutex::new(()));
        let wait = gate.clone();
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(_) => {
                drop(wait.lock().unwrap());
                Some(preview_of(branch_setup()))
            }
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let (weak, link) = (shell.downgrade(), conn.clone());
        cx.update(|_, cx| changed_toast(weak, link, "w2".into(), String::new(), cx));
        frame(cx);
        let held = gate.lock().unwrap();
        click_toast(cx, "trust-review");
        prompted(cx, "commands", "autre");
        drop(held);
        round_trip(cx, &conn, &asked);
        click(cx, "trust-skip");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        frame(cx);
        click_toast(cx, "trust-review");
        wait_for(cx, "invite", dialog_open);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        frame(cx);
        assert_eq!(toasts(cx), 0, "montré : le toast part");
    }

    /// « Relancer le setup », fichier invalide : son erreur est dite, à la place de « Aucun script » ;
    /// un script local tourne quand même.
    #[gpui::test]
    fn run_setup_tells_the_file_error(cx: &mut TestAppContext) {
        let setup = Arc::new(std::sync::Mutex::new(v1::SetupInfo {
            source: "local".into(),
            file: "orca.yaml".into(),
            file_error: "ligne 3 : tabulation".into(),
            script: "make".into(),
            trusted: true,
            ..Default::default()
        }));
        let now = setup.clone();
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(p) if p.workspace_id == "w2" => {
                Some(preview_of(now.lock().unwrap().clone()))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn.clone(), "w2");
        let run = |cx: &mut VisualTestContext| {
            cx.dispatch_action(crate::commands::RunSetup);
            round_trip(cx, &conn, &asked);
            round_trip(cx, &conn, &asked);
            (toasts(cx), setup_runs(&asked).len())
        };
        assert_eq!(run(cx), (1, 1), "l'erreur, et le script local");
        setup.lock().unwrap().source.clear();
        assert_eq!(run(cx), (1, 1), "l'erreur seule");
        // Un toast par identifiant : « Aucun script » s'ajoute à l'erreur au lieu de la remplacer.
        setup.lock().unwrap().file_error.clear();
        assert_eq!(run(cx), (2, 1), "« Aucun script », un autre toast");
    }

    /// Commandes du dépôt non approuvées (spec §5.11) : le menu d'un panneau de leur projet les tait
    /// et propose « revoir », pas celui du flottant ; « Faire confiance » enregistre leur empreinte,
    /// les réglages relus les montrent.
    #[gpui::test]
    fn file_commands_reviewed_from_quick_menu(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicBool, Ordering};

        use crate::terminal::quick_commands::menu_commands;

        let trusted = Arc::new(AtomicBool::new(false));
        let now = trusted.clone();
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectSettingsGet(g) if g.project_id == "p-orca" => {
                Some(Reply::ProjectSettings(v1::ProjectSettings {
                    file: "orca.yaml".into(),
                    commands: vec![v1::FileCommand {
                        name: "Lint".into(),
                        command: "pnpm lint".into(),
                    }],
                    commands_content: "# commands[1] Lint (9 octets)\npnpm lint\n".into(),
                    commands_hash: HASH.into(),
                    commands_trusted: now.load(Ordering::SeqCst),
                    ..Default::default()
                }))
            }
            Method::HookTrust(_) => {
                now.store(true, Ordering::SeqCst);
                None
            }
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects
            .update(cx, |m, cx| m.connected(conn.clone(), cx))
            .detach();
        let menu = |cx: &mut VisualTestContext, ws: &str| {
            let ws = ws.to_owned();
            cx.update(|_, cx| menu_commands(&ws, cx))
        };
        let labels = |list: &[crate::terminal::quick_commands::QuickCommand]| {
            list.iter().any(|c| c.label == "Lint")
        };
        wait_for(cx, "réglages lus", |cx| menu(cx, "w2").1.is_some());
        let (list, review) = menu(cx, "w2");
        assert!(!labels(&list), "non approuvées : cachées");
        let review = review.unwrap();
        assert_eq!(
            (review.file.as_str(), review.hash.as_str()),
            ("orca.yaml", HASH)
        );
        assert_eq!(
            menu(cx, ""),
            (Vec::new(), None),
            "flottant : rien du projet"
        );
        cx.update(|window, cx| review_commands(review, window, cx));
        frame(cx);
        assert!(cx.debug_bounds("trust-run").is_some(), "invite ouverte");
        click(cx, "trust-run");
        wait_for(cx, "commandes montrées", |cx| labels(&menu(cx, "w2").0));
        assert_eq!(menu(cx, "w2").1, None);
        let sent: Vec<_> = asked
            .lock()
            .unwrap()
            .iter()
            .filter_map(|m| match m {
                Method::HookTrust(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            sent,
            [v1::HookTrust {
                project_id: "p-orca".into(),
                file: "orca.yaml".into(),
                kind: "commands".into(),
                hash: HASH.into(),
                always: false,
            }]
        );
    }

    /// « Toujours » : `always_trust`, et l'empreinte du script montré.
    #[gpui::test]
    fn always_sets_flag(cx: &mut TestAppContext) {
        let cx = window(cx);
        let mut preview = crate::sidebar::new_workspace::tests::preview();
        preview.setup = Some(branch_setup());
        let (_view, sent) = crate::sidebar::new_workspace::tests::opened(cx, preview);
        click(cx, "new-workspace-create");
        click(cx, "trust-always");
        let req = &sent.borrow()[0].0;
        assert!(req.always_trust);
        assert_eq!(req.approved_setup_hash, HASH);
    }

    /// Le démon ne rend que le script déjà approuvé, pas celui de la branche : il n'est pas montré
    /// comme tel ; un toast le dit.
    #[gpui::test]
    fn wrong_script_is_never_prompted(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, |m| match m {
            Method::WorkspaceCreatePreview(_) => Some(preview_of(branch_setup())),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let weak = shell.downgrade();
        let link = conn.clone();
        cx.update(|_, cx| changed_toast(weak, link, "w2".into(), HASH.into(), cx));
        frame(cx);
        click_toast(cx, "trust-review");
        wait_for(cx, "aperçu demandé", |_| {
            !asked.lock().unwrap().is_empty()
        });
        round_trip(cx, &conn, &asked);
        // « Setup sauté » s'en va.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        frame(cx);
        assert!(cx.debug_bounds("trust-review").is_none());
        assert_eq!(toasts(cx), 1, "« Script de setup non lancé »");
        assert!(!dialog_open(cx));
        assert!(setup_runs(&asked).is_empty());
    }

    /// Rien à approuver : approuvé entre-temps, « Relancer le setup » ; sinon, lire le script.
    #[test]
    fn reviewed_script_already_approved() {
        let trusted = v1::SetupInfo {
            trusted: true,
            ..branch_setup()
        };
        assert!(not_to_review(&trusted).contains("« Relancer le setup »"));
        let unread = v1::SetupInfo {
            script: String::new(),
            ..branch_setup()
        };
        // Fichier invalide : le démon le dit `trusted`, mais rien n'en tournerait.
        let invalid = v1::SetupInfo {
            file_error: "ligne 3".into(),
            ..trusted
        };
        for s in [Default::default(), branch_setup(), unread, invalid] {
            assert!(!not_to_review(&s).contains("Relancer"), "{s:?}");
        }
    }

    /// « Relancer le setup » lit le setup de l'espace, pas celui du checkout principal : approuvé, il
    /// part ; script changé, l'invite ; sans setup, un toast.
    #[gpui::test]
    fn run_setup_again(cx: &mut TestAppContext) {
        let known = std::sync::atomic::AtomicBool::new(false);
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceCreatePreview(p) if p.workspace_id == "w2" => Some(
                match known.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    true => preview_of(branch_setup()),
                    false => preview_of(Default::default()),
                },
            ),
            Method::SetupRun(r) if r.approved_hash.is_empty() => {
                Some(Reply::Error(refusal("setup_trust_mismatch")))
            }
            _ => None,
        });
        let (_shell, cx) = shell_on(cx, conn, "w2");
        cx.dispatch_action(crate::commands::RunSetup);
        wait_for(cx, "sans setup", |cx| toasts(cx) == 1);
        assert!(setup_runs(&asked).is_empty());
        cx.dispatch_action(crate::commands::RunSetup);
        wait_for(cx, "invite", dialog_open);
        frame(cx);
        click(cx, "trust-run");
        wait_for(cx, "relancé", |_| setup_runs(&asked).len() == 2);
        assert_eq!(setup_runs(&asked)[1].1, HASH);
    }
}
