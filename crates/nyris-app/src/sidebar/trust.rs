//! Confiance des scripts du dépôt (spec J3 §5.8) : l'invite qui montre le script entier avant de
//! l'approuver, « Relancer le setup », et le setup sauté parce que la branche porte un autre script.
//!
//! L'utilisateur approuve ce qu'il lit : rien n'est coupé, un caractère caché est échappé, et
//! l'empreinte rendue au démon est celle reçue avec le contenu montré.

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

use super::{call, error_text, menu, model, operations, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;
use crate::terminal::hyperlink;

/// Réponse à l'invite ; Échap ou ✕ n'en donnent aucune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustChoice {
    RunAndTrust,
    Skip,
    Always,
}

/// Invite sur `content`, d'empreinte `hash`, de nature `kind` (`setup`, `archive`, `commands`) dans
/// le fichier `file` du dépôt ; `on` reçoit le choix, l'invite fermée. Contenu ou empreinte
/// inconnus : rien ne s'approuve.
pub fn prompt(
    file: &str,
    kind: &str,
    content: &str,
    hash: &str,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    open(file, kind, content, hash, false, on, window, cx);
}

/// `prompt` sur le script de setup `s`. Source `both` : `s.script` n'est que la part du fichier, et
/// l'invite dit que le script local, jamais soumis à approbation, tourne après elle.
pub(crate) fn prompt_setup(
    s: &v1::SetupInfo,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let local = s.source == "both";
    open(&s.file, "setup", &s.script, &s.hash, local, on, window, cx);
}

#[allow(clippy::too_many_arguments)]
fn open(
    file: &str,
    kind: &str,
    content: &str,
    hash: &str,
    local: bool,
    on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (file, _) = visible(file);
    let short: String = hash.chars().take(12).collect();
    let lines = match content.lines().count() {
        n @ (0 | 1) => format!("{n} ligne"),
        n => format!("{n} lignes"),
    };
    let summary = format!("{file} · {lines} · empreinte {short}");
    let (title, run, skip) = (title(kind, &file), run_label(kind), skip_label(kind));
    let known = !content.trim().is_empty() && !hash.is_empty();
    let script = Script::view(Some(summary), content, cx);
    let on = Rc::new(on);
    window.open_dialog(cx, move |dialog, _, _| {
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
            .w(px(640.))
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
                        .text_sm()
                        .child("« Toujours pour ce projet » approuve aussi ses versions à venir."),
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

/// `on_ok` d'un dialogue où Entrée ne doit rien décider d'elle-même : elle va au bouton focalisé
/// (la liaison de gpui-kit la prendrait avant lui), et à rien d'autre.
pub(crate) fn enter_presses_the_button(_: &ClickEvent, _: &mut Window, cx: &mut App) -> bool {
    cx.propagate();
    false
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

/// `text` tel qu'on le lit avant de l'approuver, et le nombre de caractères cachés qu'il porte,
/// échappés en `\u{…}` : contrôles, sens d'écriture, invisibles, espaces autres que l'espace.
/// Tabulations en espaces, CRLF en fin de ligne simple.
pub(crate) fn visible(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut hidden = 0;
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            '\n' | ' ' => out.push(c),
            '\t' => out.push_str("    "),
            c if hyperlink::hidden(c) || c.is_whitespace() || blank(c) => {
                hidden += 1;
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    (out, hidden)
}

/// Caractère sans dessin que `hyperlink::hidden` ne compte pas : remplissages hangul, trait
/// d'union conditionnel, blanc braille, sélecteurs de variante, étiquettes, annotations.
fn blank(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{2065}' | '\u{206a}'..='\u{206f}' | '\u{2800}'
        | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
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
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            focus_now: true,
        });
        #[cfg(test)]
        tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
        view
    }

    /// ↑/↓, PgPréc/PgSuiv, Début/Fin.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (line, page) = (px(20.), self.scroll.bounds().size.height - px(20.));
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
        let hidden = match self.hidden {
            0 => None,
            1 => Some("1 caractère caché, montré en \\u{…}".to_owned()),
            n => Some(format!("{n} caractères cachés, montrés en \\u{{…}}")),
        };
        v_flex()
            .gap_2()
            .children(
                self.summary
                    .clone()
                    .map(|s| div().text_sm().text_color(theme.muted_foreground).child(s)),
            )
            .children(hidden.map(|h| {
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
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key))
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .max_h(px(320.))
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
            let (conn, project, id) = (conn.clone(), ws.project_id.clone(), ws.id.clone());
            call(cx, async move {
                // Sans setup, rien à relancer : `None`.
                let s = conn.project_settings_get(&project).await?;
                if s.local_setup.trim().is_empty() && s.file_setup.trim().is_empty() {
                    return Ok(None);
                }
                conn.setup_run(&id, "").await.map(Some)
            })
            .await
        };
        cx.update(|window, cx| match started {
            Ok(Some(())) => {}
            Ok(None) => {
                struct NoSetup;
                let text = "Aucun script de setup dans ce projet";
                show_toast(Notification::info(text).id::<NoSetup>(), cx)
            }
            Err(e) if code(&e) == "setup_trust_mismatch" => {
                review(shell, conn, ws.id, String::new(), window, cx)
            }
            Err(e) => not_started(&e, cx),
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
    struct Changed;
    let toast = Notification::warning("Setup sauté : le script a changé dans la branche")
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
                    review(shell.clone(), conn.clone(), id, approved, window, cx);
                    note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                })
        });
    show_toast(toast, cx);
}

/// Script de setup que porterait un espace neuf de la branche de `ws`. `approved` : l'empreinte que
/// le démon vient de refuser pour cet espace ; `None` si le script reçu est celui-là, ou un script
/// déjà approuvé : ce n'est pas celui de la branche, le montrer comme tel mentirait.
// ponytail: aucune requête ne donne le script d'un espace existant, et l'aperçu lit encore le
// checkout principal ; à remplacer par une requête du démon. D'ici là, `setup_run` compare
// l'empreinte montrée à celle de la branche, tant que le projet n'est pas « toujours » approuvé :
// d'où l'ordre de `start`.
async fn script_of(
    conn: Arc<Connection>,
    ws: v1::Workspace,
    approved: String,
) -> Result<Option<v1::SetupInfo>, ClientError> {
    let req = v1::WorkspaceCreatePreview {
        project_id: ws.project_id,
        branch: ws.branch,
        existing_branch: true,
        ..Default::default()
    };
    let setup = conn.workspace_create_preview(req).await?.setup;
    Ok(setup.filter(|s| needs_trust(s) && s.hash != approved))
}

/// Script du dépôt pas encore approuvé, dont le contenu et l'empreinte sont connus.
pub(crate) fn needs_trust(s: &v1::SetupInfo) -> bool {
    matches!(s.source.as_str(), "file" | "both")
        && !s.trusted
        && !s.script.trim().is_empty()
        && !s.hash.is_empty()
}

/// Montre le script de setup de l'espace `id`, puis le lance s'il est approuvé.
fn review(
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    id: String,
    approved: String,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(ws) = shell.upgrade().and_then(|s| {
        let snap = s.read(cx).projects.read(cx).snapshot()?;
        snap.workspaces.iter().find(|w| w.id == id).cloned()
    }) else {
        return;
    };
    window
        .spawn(cx, async move |cx| {
            let project = ws.project_id.clone();
            let found = call(cx, script_of(conn.clone(), ws, approved)).await;
            cx.update(|window, cx| match found {
                // Un autre dialogue ouvert pendant la lecture : il garde la place.
                Ok(_) if window.has_active_dialog(cx) => {}
                Ok(Some(s)) => {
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
                            TrustChoice::RunAndTrust => start(conn.clone(), &id, trust, false, cx),
                            TrustChoice::Always => start(conn.clone(), &id, trust, true, cx),
                        }
                    };
                    prompt_setup(&s, on, window, cx);
                }
                Ok(None) => show_toast(
                    Notification::warning(
                        "Lisez-le dans l'espace : Nyris ne peut pas encore montrer le script d'une \
                         branche",
                    )
                    .title("Script de setup non lancé"),
                    cx,
                ),
                Err(e) => not_started(&e, cx),
            })
            .ok();
        })
        .detach();
}

/// Lance le setup de l'espace `id` avec l'empreinte approuvée ; `always` : étend ensuite la confiance
/// au projet. Jamais avant : elle ferait accepter le script de la branche sans comparer
/// l'empreinte, alors que celui montré peut en être un autre (voir `script_of`).
fn start(conn: Arc<Connection>, id: &str, trust: v1::HookTrust, always: bool, cx: &mut App) {
    let (id, hash) = (id.to_owned(), trust.hash.clone());
    let run = call(cx, async move {
        conn.setup_run(&id, &hash).await?;
        Ok(match always {
            true => conn.hook_trust(trust).await.err(),
            false => None,
        })
    });
    cx.spawn(async move |cx| {
        let done = run.await;
        cx.update(|cx| match done {
            Ok(None) => {}
            Ok(Some(e)) => show_toast(
                Notification::error(error_text(&e)).title("Setup lancé, confiance non enregistrée"),
                cx,
            ),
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
            round_trip(cx, &conn, &asked);
            let last = asked.lock().unwrap().last().cloned();
            let trusted = matches!(last, Some(Method::HookTrust(t)) if t.always && t.kind == "setup" && t.hash == HASH && t.file == "orca.yaml" && t.project_id == "p-orca");
            assert_eq!(trusted, always, "{button} : après le lancement accepté");
        }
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
        cx.update(|window, cx| review(weak, link, "w2".into(), String::new(), window, cx));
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

    /// « Relancer le setup » : approuvé, il part ; script changé, l'invite ; sans setup, un toast.
    #[gpui::test]
    fn run_setup_again(cx: &mut TestAppContext) {
        let known = std::sync::atomic::AtomicBool::new(false);
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::ProjectSettingsGet(_) => Some(Reply::ProjectSettings(v1::ProjectSettings {
                file_setup: if known.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    "make autre".into()
                } else {
                    String::new()
                },
                ..Default::default()
            })),
            Method::SetupRun(r) if r.approved_hash.is_empty() => {
                Some(Reply::Error(refusal("setup_trust_mismatch")))
            }
            Method::WorkspaceCreatePreview(_) => Some(preview_of(branch_setup())),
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
