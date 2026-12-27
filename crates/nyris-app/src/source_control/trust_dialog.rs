//! Boîte d'approbation d'un dépôt (spec J5 §5.2, §5.6) : « Ce dépôt lance des commandes », ses
//! crochets puis chaque clé exécutable avec sa valeur exacte et son fichier d'origine
//! (`Checkout.git_trust`). « Approuver » retient l'empreinte montrée (`HookTrust` de sorte
//! `git-checkout`) puis relance le geste refusé ; « Annuler le geste » ne fait rien.
//!
//! Rien ne s'y fait passer pour autre chose : chaque entrée dans son cadre, clé, valeur et origine
//! dans trois textes à part, caractères cachés échappés, suites de blancs comptées, hôte
//! international en punycode ; Entrée ne décide rien d'elle-même.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Role, Window, div, prelude::*, px};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use nyris_protocol::git_config::{is_transport, parts};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::{conn, location, model_of, reread, send, toast};
use crate::sidebar::trust::{enter_presses_the_button, first_focus};

/// Geste à relancer une fois le dépôt approuvé.
pub(crate) type Retry = Rc<dyn Fn(&mut App)>;

#[cfg(test)]
thread_local! {
    /// Boîtes ouvertes : leurs entrées (`TrustLine::text`), et si un geste attend.
    pub(crate) static DIALOGS: std::cell::RefCell<Vec<(Vec<String>, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Défilement de la liste de la dernière boîte ouverte.
    pub(crate) static SCROLL: std::cell::RefCell<Option<gpui::ScrollHandle>> =
        const { std::cell::RefCell::new(None) };
}

/// Une entrée de la boîte : un crochet (`key` vide) ou une clé, sa valeur montrée et son origine.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TrustLine {
    pub key: String,
    /// Avertissements (hôte international, identifiants masqués, longueur), sur leur ligne au-dessus
    /// de la valeur : une valeur longue ne les pousse pas hors de vue.
    pub notes: String,
    pub value: String,
    pub origin: String,
}

#[cfg(test)]
impl TrustLine {
    /// « Crochet : pre-commit », « diff.x.textconv=./tc (file:.git/config) ».
    pub(crate) fn text(&self) -> String {
        if self.hook() {
            return format!("Crochet : {}", self.value);
        }
        match self.origin.as_str() {
            "" => format!("{}={}", self.key, self.value),
            origin => format!("{}={} ({origin})", self.key, self.value),
        }
    }

    fn hook(&self) -> bool {
        self.key == "Crochet"
    }
}

/// Entrées de la boîte : les crochets, puis chaque clé, sa valeur montrée entière (`shown`) et son
/// origine. Seule exception : l'identité d'une valeur d'une clé d'URL qui est une URL entière, sans
/// caractère du shell (`masked_url`), et c'est dit. Au-delà de 200 caractères, la longueur suit.
pub(crate) fn trust_lines(trust: &v1::GitTrust) -> Vec<TrustLine> {
    let line = |key: &str, raw: &str, origin: &str| {
        let (value, masked) = match masked_url(key, raw) {
            Some(masked) => (shown(&masked), " (identifiants masqués)"),
            None => (shown(raw), ""),
        };
        let n = raw.chars().count();
        let length = if n > 200 {
            format!(" ({n} caractères)")
        } else {
            String::new()
        };
        // Hôte d'abord (de la clé, puis de la valeur) : le plus grave en tête.
        let notes = format!("{}{}{masked}{length}", key_note(key), host_note(key, raw));
        TrustLine {
            key: shown(key),
            notes: notes.trim_start().to_owned(),
            value,
            origin: shown(origin),
        }
    };
    let hooks = trust.hooks.iter().map(|h| TrustLine {
        key: "Crochet".into(),
        ..line("", h, "")
    });
    let keys = trust.keys.iter().map(|k| line(&k.key, &k.value, &k.origin));
    hooks.chain(keys).collect()
}

/// « N commande(s) », au-dessus de la liste : rien ne s'y cache en bas.
pub(crate) fn commands(n: usize) -> String {
    if n == 1 {
        "1 commande".into()
    } else {
        format!("{n} commandes")
    }
}

/// `raw` à identité masquée, refait de l'URL analysée, si `key` est une clé de transport (`url_key`) et `raw` une URL entière avec identité, sans blanc, caractère
/// caché ni caractère du shell ; sinon `None` : montrée entière.
fn masked_url(key: &str, raw: &str) -> Option<String> {
    const SHELL: &str = ";|&$`<>()\\'\"*?[]{}!~#";
    let plain = !raw.chars().any(|c| {
        use crate::terminal::hyperlink::{blank, hidden};
        c.is_whitespace() || SHELL.contains(c) || hidden(c) || blank(c)
    });
    let url = url::Url::parse(raw)
        .ok()
        .filter(|_| url_key(key) && plain)?;
    // Fait de l'URL analysée (jamais d'un découpage au dernier `@`) : l'hôte montré est le sien.
    (!url.username().is_empty() || url.password().is_some()).then(|| {
        format!(
            "{}://***@{}",
            url.scheme(),
            &url[url::Position::BeforeHost..]
        )
    })
}

/// Note d'une valeur de clé de transport : son hôte international (`host_text`) ; un proxy
/// (`*.proxy*`) sans schéma ni port est un hôte nu.
fn host_note(key: &str, raw: &str) -> String {
    if !url_key(key) {
        return String::new();
    }
    let (_, _, name) = parts(key);
    host_text(raw, name.starts_with("proxy"))
}

/// Note d'une clé de transport : l'URL de sa sous-section (`url.<base>.*`, `http.<url>.*`), lue
/// comme une valeur (hôte nu permis) ; une autre sous-section (nom d'un distant) n'a que le signal
/// des caractères non ASCII.
fn key_note(key: &str) -> String {
    match parts(key) {
        (section, Some(sub), _) if matches!(section.as_str(), "url" | "http") => {
            host_text(sub, true)
        }
        _ if url_key(key) && !key.is_ascii() => " (caractères non ASCII)".into(),
        _ => String::new(),
    }
}

/// Hôte international de `raw` (`scheme://[id@]hôte…`, `[id@]hôte:chemin`, ou, si `bare`, un hôte
/// nu) : « (hôte : xn--… ; Unicode : …) », la forme punycode d'abord (un homoglyphe s'y voit). Sinon,
/// un caractère non ASCII ailleurs : « (caractères non ASCII) » ; rien pour du texte ASCII.
fn host_text(raw: &str, bare: bool) -> String {
    // L'autorité finit au premier `/`, `?`, `#` ou `\` (comme `url`) ; l'hôte suit son dernier `@`.
    let authority = |s: &str| {
        let a = s.split(['/', '?', '#', '\\']).next().unwrap_or_default();
        a.rsplit('@').next().unwrap_or_default().to_owned()
    };
    let host = if let Some((_, rest)) = raw.split_once("://") {
        let host = authority(rest);
        Some(match host.rsplit_once(':') {
            Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h.to_owned(),
            _ => host,
        })
    } else {
        match raw.split_once(':') {
            // Forme scp, ou `hôte:port` : `[id@]hôte:…`, sans `/` avant le `:`.
            Some((head, _)) if !head.contains('/') => Some(authority(head)),
            Some(_) => None,
            None if bare => Some(authority(raw)),
            None => None,
        }
    };
    match host {
        Some(host) if !host.is_ascii() => {
            let ascii = url::quirks::domain_to_ascii(&host);
            let ascii = if ascii.is_empty() {
                "invalide".to_owned()
            } else {
                ascii
            };
            format!(" (hôte : {ascii} ; Unicode : {})", shown(&host))
        }
        _ if !raw.is_ascii() => " (caractères non ASCII)".into(),
        _ => String::new(),
    }
}

/// Clé de transport (`git_config::is_transport`, la liste du démon), plus `remote.<n>.url`, dont
/// la valeur est une URL.
fn url_key(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    is_transport(key) || (section == "remote" && sub.is_some() && name == "url")
}

/// Texte montré dans la boîte : suite de 3 blancs ou plus (espaces, blancs Unicode, U+2800,
/// remplissages hangul…) en `␠×N`, chaque autre caractère caché échappé (`\u{202e}`) : rien ne
/// s'étend sur deux lignes, ne se fait passer pour autre chose ni ne pousse la suite hors de vue.
pub(crate) fn shown(s: &str) -> String {
    use crate::terminal::hyperlink::display;
    let blank = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '\u{2800}'
                    | '\u{3164}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{ffa0}'
                    | '\u{200b}'
                    | '\u{feff}'
            )
    };
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let flush = |out: &mut String, run: &mut String| {
        match run.chars().count() {
            0..3 => out.push_str(&display(run)),
            n => out.push_str(&format!("␠×{n}")),
        }
        run.clear();
    };
    for c in s.chars() {
        if blank(c) {
            run.push(c);
            continue;
        }
        flush(&mut out, &mut run);
        out.push_str(&display(&c.to_string()));
    }
    flush(&mut out, &mut run);
    out
}

/// La boîte, sur la fenêtre des toasts (le refus d'un geste n'a pas de `Window`).
pub(crate) fn ask(space: &str, retry: Option<Retry>, cx: &mut App) {
    let space = space.to_owned();
    cx.defer(move |cx| {
        if let Some(window) = crate::menus::toast_window(cx) {
            window
                .update(cx, |_, window, cx| open(&space, retry, window, cx))
                .ok();
        }
    });
}

/// Ouvre la boîte de l'espace `space` ; `retry` : le geste refusé, relancé après l'approbation.
/// L'empreinte envoyée est celle du relevé montré. Démon sans `CAP_WORKTREE` (qui n'approuve rien) :
/// la boîte se lit, sans « Approuver ».
pub(crate) fn open(space: &str, retry: Option<Retry>, window: &mut Window, cx: &mut App) {
    let Some((ws, Some(trust))) =
        location(space, cx).filter(|(_, t)| t.as_ref().is_some_and(|t| !t.hash.is_empty()))
    else {
        let text = "Configuration du dépôt pas encore lue : réessayez dans un instant".to_owned();
        toast(Notification::warning(text.clone()), &text, cx);
        return;
    };
    let lines = trust_lines(&trust);
    #[cfg(test)]
    DIALOGS.with(|d| {
        let texts = lines.iter().map(TrustLine::text).collect();
        d.borrow_mut().push((texts, retry.is_some()))
    });
    let can_approve = conn(cx).is_some_and(|c| c.supports(nyris_protocol::CAP_WORKTREE));
    // La liste : focalisable, défile au clavier, focus à l'ouverture (comme le script d'un setup,
    // `sidebar::trust::Script`). « Approuver » n'est un arrêt de tabulation qu'une fois lue au bout.
    // Arrêt de tabulation porté par la poignée : avec `track_focus`, gpui lit le sien, pas celui du div.
    let focus = cx.focus_handle().tab_stop(true).tab_index(0);
    let scroll = gpui::ScrollHandle::new();
    // `read` : lue au bout ; `measured` : une image redemandée après la première mise en page.
    let (read, measured) = (Rc::new(Cell::new(false)), Cell::new(false));
    let first = first_focus(&focus);
    #[cfg(test)]
    SCROLL.with(|s| *s.borrow_mut() = Some(scroll.clone()));
    let cancel = if retry.is_some() {
        "Annuler le geste"
    } else {
        "Annuler"
    };
    let space = space.to_owned();
    let approve = Rc::new(move |cx: &mut App| {
        let (ws, hash, space, retry) =
            (ws.clone(), trust.hash.clone(), space.clone(), retry.clone());
        send(
            &space.clone(),
            cx,
            move |conn, _| async move {
                let req = v1::HookTrust {
                    project_id: ws.project_id.clone(),
                    file: ws.checkout_id.clone(),
                    kind: "git-checkout".into(),
                    hash,
                    always: false,
                };
                conn.hook_trust(req).await
            },
            move |got, cx| match got {
                Ok(()) => {
                    reread(&space, cx);
                    if let Some(retry) = retry {
                        // Le geste relancé, refusé encore, dit son erreur : jamais une 2e boîte.
                        if let Some(m) = model_of(&space, cx) {
                            m.update(cx, |m, _| m.retried = true);
                        }
                        retry(cx);
                    }
                }
                Err(e) => super::refused(&space, &e, None, cx),
            },
        );
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        first(window, cx);
        // Lue au bout : mesurée (une image après l'ouverture), puis tout en bas.
        if scroll.bounds().size.height > px(0.) {
            if scroll.offset().y <= -scroll.max_offset().y + px(1.) {
                read.set(true);
            }
        } else if !measured.replace(true) {
            window.on_next_frame(|window, _| window.refresh());
        }
        let theme = cx.theme();
        let list = v_flex()
            .id("scm-trust-lines")
            .debug_selector(|| "scm-trust-lines".into())
            .role(Role::List)
            .aria_label("Commandes à approuver")
            .track_focus(&focus)
            .on_key_down({
                let scroll = scroll.clone();
                move |e, window, cx| scroll_key(&scroll, e, window, cx)
            })
            .track_scroll(&scroll)
            .max_h(scaled(240., cx))
            .overflow_y_scroll()
            .p(scaled(2., cx))
            .rounded(scaled(4., cx))
            .border_1()
            .border_color(if focus.is_focused(window) {
                theme.ring
            } else {
                theme.border
            })
            .gap(scaled(4., cx))
            .text_sm()
            .font_family(theme.mono_font_family.clone())
            .children(lines.iter().enumerate().map(|(i, line)| entry(i, line, cx)));
        let intro = if lines.is_empty() {
            "Aucune commande relevée".to_owned()
        } else {
            format!("Nyris lancera {} :", commands(lines.len()))
        };
        let footer = DialogFooter::new().child(
            Button::new("scm-trust-cancel")
                .label(cancel)
                .debug_selector(|| "scm-trust-cancel".into())
                .on_click(|_, window, cx| window.close_dialog(cx)),
        );
        let footer = if can_approve {
            let approve = approve.clone();
            footer.child(
                Button::new("scm-trust-ok")
                    .label("Approuver")
                    .danger()
                    .tab_stop(read.get())
                    .debug_selector(|| "scm-trust-ok".into())
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        approve(cx);
                    }),
            )
        } else {
            footer
        };
        dialog
            .title("Ce dépôt lance des commandes")
            .keyboard(true)
            .child(div().text_sm().child(intro))
            .child(list)
            .when(!can_approve, |d| {
                d.child(
                    div()
                        .id("scm-trust-read-only")
                        .debug_selector(|| "scm-trust-read-only".into())
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Ce démon ne sait pas approuver un dépôt : mettez Nyris à jour"),
                )
            })
            // Entrée ne va qu'au bouton focalisé : approuver demande de le choisir.
            .on_ok(enter_presses_the_button)
            .footer(footer)
    });
}

/// ↑/↓, PgPréc/PgSuiv, Début/Fin dans la liste de la boîte.
fn scroll_key(
    scroll: &gpui::ScrollHandle,
    e: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let step = scaled(20., cx);
    let (line, page) = (step, scroll.bounds().size.height - step);
    let at = scroll.offset();
    let bottom = -scroll.max_offset().y;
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
    scroll.set_offset(gpui::point(at.x, to.max(bottom).min(px(0.))));
    window.refresh();
}

/// Une entrée dans son cadre : la clé (ou « Crochet »), sa valeur repliée (mot long compris), son
/// origine ; trois textes à part, et un libellé AccessKit qui les dit dans l'ordre.
fn entry(i: usize, line: &TrustLine, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let small = |text: String| {
        div()
            .text_xs()
            .text_color(theme.muted_foreground)
            .whitespace_normal()
            .child(text)
    };
    let mut aria = line.key.clone();
    for part in [&line.notes, &line.value] {
        if !part.is_empty() {
            aria.push_str(&format!(", {part}"));
        }
    }
    if !line.origin.is_empty() {
        aria.push_str(&format!(", depuis {}", line.origin));
    }
    v_flex()
        .id(("scm-trust-line", i))
        .role(Role::Group)
        .aria_label(aria)
        .w_full()
        .min_w_0()
        .px(scaled(6., cx))
        .py(scaled(2., cx))
        .rounded(scaled(4., cx))
        .bg(theme.muted)
        .child(small(line.key.clone()).font_weight(gpui::FontWeight::SEMIBOLD))
        // Les avertissements au-dessus de la valeur, jamais après elle.
        .when(!line.notes.is_empty(), |el| {
            el.child(
                div()
                    .id(("scm-trust-notes", i))
                    .debug_selector(move || format!("scm-trust-notes:{i}"))
                    .text_xs()
                    .text_color(theme.danger)
                    .whitespace_normal()
                    .child(line.notes.clone()),
            )
        })
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .child(line.value.clone()),
        )
        .when(!line.origin.is_empty(), |el| {
            el.child(small(format!("depuis {}", line.origin)))
        })
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};
    use nyris_protocol::v1;
    use nyris_protocol::v1::request::Method;

    use super::super::tests::{click, entry, git_fake, opened, painted, refused, set_snapshot};
    use super::*;
    use crate::daemon_link::tests::{Fake, until};
    use crate::windows::tests::frame;

    fn dialogs() -> Vec<(Vec<String>, bool)> {
        DIALOGS.with(|d| d.borrow().clone())
    }

    /// `lab` : un crochet et une clé exécutable, non approuvés, d'empreinte `h1`.
    fn untrusted_lab(fake: &Fake) {
        set_snapshot(fake, |snap| {
            let checkout = snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
                .find(|c| c.id == "c-lab")
                .unwrap();
            checkout.git_trust = Some(v1::GitTrust {
                hooks: vec!["pre-commit".into()],
                keys: vec![v1::GitTrustKey {
                    key: "diff.x.textconv".into(),
                    value: "./tc".into(),
                    origin: "file:.git/config".into(),
                }],
                approved: false,
                hash: "h1".into(),
                partial: false,
            });
        });
    }

    fn trusts(fake: &Fake) -> Vec<v1::HookTrust> {
        fake.sent(|m| match m {
            Method::HookTrust(t) => Some(t.clone()),
            _ => None,
        })
    }

    fn commits(fake: &Fake) -> Vec<(String, bool)> {
        fake.sent(|m| match m {
            Method::GitCommit(c) => Some((c.message.clone(), c.amend)),
            _ => None,
        })
    }

    /// « Valider » refusé (`git_trust_required`) : la boîte, son crochet et sa clé avec valeur et
    /// origine ; Entrée seule n'approuve rien ; « Approuver » : `HookTrust` du projet de l'espace, du
    /// checkout, jamais « toujours », puis le même `GitCommit`.
    #[gpui::test]
    fn trust_dialog_lists_and_retries(cx: &mut TestAppContext) {
        DIALOGS.with(|d| d.borrow_mut().clear());
        let fake = git_fake(cx);
        untrusted_lab(&fake);
        super::super::tests::set_status(&fake, vec![entry("a.rs", "M", ".")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        let message = o.panel.read_with(&vcx, |p, _| p.message.clone());
        vcx.update(|window, cx| message.update(cx, |s, cx| s.set_value("Corrige x", window, cx)));
        fake.reply("GitCommit", refused("git_trust_required", "approve first"));
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-commit");
        until(cx, "boîte ouverte", |_| !dialogs().is_empty());
        let (lines, retry) = dialogs().remove(0);
        assert!(retry, "un geste attend");
        assert_eq!(
            lines,
            [
                "Crochet : pre-commit",
                "diff.x.textconv=./tc (file:.git/config)"
            ]
        );
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-trust-ok").is_some());
        vcx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(trusts(&fake).is_empty(), "Entrée seule n'approuve rien");
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-trust-ok");
        until(cx, "approuvé puis relancé", |_| commits(&fake).len() == 2);
        assert_eq!(
            trusts(&fake),
            [v1::HookTrust {
                project_id: "p-lab".into(),
                file: "c-lab".into(),
                kind: "git-checkout".into(),
                hash: "h1".into(),
                always: false,
            }]
        );
        assert_eq!(commits(&fake)[1], ("Corrige x".to_owned(), false));
        assert_eq!(dialogs().len(), 1, "une seule boîte");
    }

    /// « Annuler le geste », ou Échap : ni approbation ni geste relancé.
    #[gpui::test]
    fn cancel_drops_gesture(cx: &mut TestAppContext) {
        DIALOGS.with(|d| d.borrow_mut().clear());
        let fake = git_fake(cx);
        untrusted_lab(&fake);
        super::super::tests::set_status(&fake, vec![entry("a.rs", "M", ".")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        let message = o.panel.read_with(&vcx, |p, _| p.message.clone());
        vcx.update(|window, cx| message.update(cx, |s, cx| s.set_value("Corrige x", window, cx)));
        for close in ["scm-trust-cancel", "escape"] {
            fake.reply("GitCommit", refused("git_trust_required", "approve first"));
            let before = dialogs().len();
            let mut vcx = frame(cx, o.win.1);
            click(&mut vcx, "scm-commit");
            until(cx, "boîte ouverte", |_| dialogs().len() == before + 1);
            let mut vcx = frame(cx, o.win.1);
            if close == "escape" {
                vcx.simulate_keystrokes("escape");
            } else {
                click(&mut vcx, "scm-trust-cancel");
            }
            cx.run_until_parked();
            let mut vcx = frame(cx, o.win.1);
            assert!(
                vcx.debug_bounds("scm-trust-ok").is_none(),
                "{close} : fermée"
            );
        }
        assert!(trusts(&fake).is_empty());
        assert_eq!(commits(&fake).len(), 2, "aucun geste relancé");
    }

    /// Configuration exécutable non approuvée : le bandeau « Dépôt non approuvé » ; « Voir » ouvre la
    /// boîte, sans geste en attente. Approuvée : pas de bandeau.
    #[gpui::test]
    fn untrusted_banner_shown(cx: &mut TestAppContext) {
        DIALOGS.with(|d| d.borrow_mut().clear());
        let fake = git_fake(cx);
        untrusted_lab(&fake);
        super::super::tests::set_status(&fake, Vec::new());
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-untrusted").is_some());
        click(&mut vcx, "scm-untrusted-view");
        until(cx, "boîte ouverte", |_| dialogs().len() == 1);
        assert!(!dialogs()[0].1, "aucun geste en attente");
        let mut vcx = frame(cx, o.win.1);
        vcx.simulate_keystrokes("escape");
        set_snapshot(&fake, |snap| {
            for c in snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
            {
                if let Some(t) = &mut c.git_trust {
                    t.approved = true;
                }
            }
        });
        let projects = o.link.read_with(cx, |l, _| l.projects.clone());
        let snap = fake.snapshot.lock().unwrap().clone().unwrap();
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        cx.run_until_parked();
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-untrusted").is_none());
    }

    /// Démon sans `CAP_WORKTREE` : la boîte se lit, sans « Approuver » ; la base ne se choisit pas.
    #[gpui::test]
    fn read_only_without_worktree(cx: &mut TestAppContext) {
        DIALOGS.with(|d| d.borrow_mut().clear());
        let (lab, api) = (
            crate::windows::tests::tabs_json(&["l1"]),
            crate::windows::tests::tabs_json(&["a1"]),
        );
        use crate::daemon_link::tests::{J5, in_space};
        let fake = Fake::with(
            cx,
            &J5,
            &[("ws:lab", &lab), ("ws:api", &api)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        untrusted_lab(&fake);
        super::super::tests::set_status(&fake, Vec::new());
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        click(&mut vcx, "scm-untrusted-view");
        until(cx, "boîte ouverte", |_| dialogs().len() == 1);
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-trust-read-only").is_some());
        assert!(vcx.debug_bounds("scm-trust-ok").is_none());
        vcx.simulate_keystrokes("escape");
        let mut vcx = frame(cx, o.win.1);
        if let Some(b) = vcx.debug_bounds("scm-base") {
            vcx.simulate_click(b.center(), Modifiers::none());
        }
        cx.run_until_parked();
        assert_eq!(fake.asked("RefSearch"), 0);
    }

    /// Hôte international d'une clé d'URL (https, ssh, scp) : sa forme punycode, et la forme Unicode à
    /// côté ; un hôte ASCII ne change pas.
    #[test]
    fn url_hosts_show_punycode() {
        let key = |k: &str, v: &str| v1::GitTrustKey {
            key: k.into(),
            value: v.into(),
            origin: "file:.git/config".into(),
        };
        let trust = v1::GitTrust {
            keys: vec![
                key("remote.origin.url", "https://g\u{456}thub.com/x"),
                key("remote.up.url", "ssh://git@g\u{456}thub.com/x"),
                key("remote.scp.url", "git@g\u{456}thub.com:x"),
                key("http.proxy", "https://u:p@g\u{456}thub.com"),
                key("remote.ascii.url", "https://github.com/x"),
            ],
            ..Default::default()
        };
        let lines = trust_lines(&trust);
        let host = url::quirks::domain_to_ascii("g\u{456}thub.com");
        assert!(host.starts_with("xn--"), "{host}");
        let note = format!("(hôte : {host} ; Unicode : g\u{456}thub.com)");
        assert_eq!(lines[0].value, "https://g\u{456}thub.com/x");
        assert_eq!(lines[0].notes, note);
        // `git@` est une identité (masquée par T10) ; l'hôte d'un schéma non spécial reste encodé
        // par `url`, la note dit le punycode.
        assert_eq!(
            (lines[1].value.as_str(), lines[1].notes.clone()),
            (
                "ssh://***@g%D1%96thub.com/x",
                format!("{note} (identifiants masqués)")
            )
        );
        assert_eq!(lines[2].value, "git@g\u{456}thub.com:x");
        assert_eq!(lines[2].notes, note);
        assert_eq!(lines[3].notes, format!("{note} (identifiants masqués)"));
        assert!(!lines[3].value.contains('('), "{}", lines[3].value);
        assert_eq!(
            (lines[4].value.as_str(), lines[4].notes.as_str()),
            ("https://github.com/x", "")
        );
        // Clé, valeur et origine à part : une valeur ne forge pas d'origine.
        assert_eq!(lines[0].origin, "file:.git/config");
        assert_eq!(lines[0].key, "remote.origin.url");
    }

    /// Clés de transport du démon (`is_transport`) : l'URL de la sous-section (`url.<base>.*`,
    /// `http.<url>.*`) a sa note à côté de la clé ; un proxy sans schéma ni port est un hôte nu ;
    /// tout autre caractère non ASCII d'une clé ou valeur de transport est signalé.
    #[test]
    fn transport_keys_show_punycode() {
        let key = |k: &str, v: &str| v1::GitTrustKey {
            key: k.into(),
            value: v.into(),
            origin: "file:.git/config".into(),
        };
        let evil = "g\u{456}thub.com";
        let trust = v1::GitTrust {
            keys: vec![
                key(
                    &format!("url.https://{evil}/.insteadOf"),
                    "https://github.com/",
                ),
                key(&format!("url.git@{evil}:.pushInsteadOf"), "x"),
                key(
                    &format!("http.https://{evil}.proxy"),
                    "http://proxy.local:3128",
                ),
                key("remote.origin.proxy", evil),
                key("http.proxy", evil),
                key("http.https://example.com/.proxy", &format!("{evil}:8080")),
                key("remote.r\u{456}.proxy", "proxy.local"),
                key("http.cookieFile", "/tmp/\u{456}"),
                key("core.editor", evil),
            ],
            ..Default::default()
        };
        let lines = trust_lines(&trust);
        let host = url::quirks::domain_to_ascii(evil);
        let note = format!("(hôte : {host} ; Unicode : {evil})");
        let flag = "(caractères non ASCII)";
        let got: Vec<(&str, &str, &str)> = lines
            .iter()
            .map(|l| (l.key.as_str(), l.notes.as_str(), l.value.as_str()))
            .collect();
        let (k0, k1, k2) = (
            format!("url.https://{evil}/.insteadOf"),
            format!("url.git@{evil}:.pushInsteadOf"),
            format!("http.https://{evil}.proxy"),
        );
        let (bare, port) = (evil.to_owned(), format!("{evil}:8080"));
        let k6 = "remote.r\u{456}.proxy".to_owned();
        assert_eq!(
            got,
            vec![
                (k0.as_str(), note.as_str(), "https://github.com/"),
                (k1.as_str(), note.as_str(), "x"),
                (k2.as_str(), note.as_str(), "http://proxy.local:3128"),
                ("remote.origin.proxy", note.as_str(), bare.as_str()),
                ("http.proxy", note.as_str(), bare.as_str()),
                (
                    "http.https://example.com/.proxy",
                    note.as_str(),
                    port.as_str()
                ),
                (k6.as_str(), flag, "proxy.local"),
                ("http.cookieFile", flag, "/tmp/\u{456}"),
                // Hors transport : rien d'ajouté.
                ("core.editor", "", evil),
            ]
        );
    }

    /// Une valeur très longue ne pousse pas ses avertissements hors de vue : ils ont leur ligne,
    /// au-dessus d'elle, et AccessKit les lit avant elle.
    #[gpui::test]
    fn notes_sit_above_a_long_value(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        let long = format!("https://g\u{456}thub.com/{}", "a".repeat(5_000));
        let trust = v1::GitTrust {
            keys: vec![v1::GitTrustKey {
                key: "http.proxy".into(),
                value: long.clone(),
                origin: "file:.git/config".into(),
            }],
            hash: "h1".into(),
            ..Default::default()
        };
        let lines = trust_lines(&trust);
        let host = url::quirks::domain_to_ascii("g\u{456}thub.com");
        let notes = format!("(hôte : {host} ; Unicode : g\u{456}thub.com) (5019 caractères)");
        assert_eq!(lines[0].notes, notes);
        assert_eq!(lines[0].value, long);

        let fake = git_fake(cx);
        set_snapshot(&fake, |snap| {
            let lab = snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
                .find(|c| c.id == "c-lab")
                .unwrap();
            lab.git_trust = Some(trust.clone());
        });
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        vcx.simulate_accessibility_activation();
        vcx.update(|window, cx| open("lab", None, window, cx));
        let mut f = frame(cx, o.win.1);
        let (nodes, _) = a11y_tree(&mut f);
        let label = nodes
            .values()
            .filter_map(|n| n["aria"]["label"].as_str())
            .find(|l| l.starts_with("http.proxy, "))
            .map(str::to_owned)
            .expect("entrée http.proxy");
        assert!(
            label.starts_with(&format!("http.proxy, {notes}, https://")),
            "{}",
            &label[..120]
        );
    }

    /// La liste prend le focus à l'ouverture et défile au clavier (↓, Fin) ; « Approuver » n'est
    /// un arrêt de tabulation qu'une fois la liste lue jusqu'au bout.
    #[gpui::test]
    fn trust_list_scrolls_from_keyboard(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        let fake = git_fake(cx);
        set_snapshot(&fake, |snap| {
            let lab = snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
                .find(|c| c.id == "c-lab")
                .unwrap();
            lab.git_trust = Some(v1::GitTrust {
                keys: (0..40)
                    .map(|n| v1::GitTrustKey {
                        key: format!("diff.d{n}.textconv"),
                        value: format!("./tc{n}"),
                        origin: "file:.git/config".into(),
                    })
                    .collect(),
                hash: "h1".into(),
                ..Default::default()
            });
        });
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        vcx.simulate_accessibility_activation();
        vcx.update(|window, cx| open("lab", None, window, cx));
        let focused = |cx: &mut TestAppContext| {
            let mut f = frame(cx, o.win.1);
            let (nodes, focus) = a11y_tree(&mut f);
            focus
                .and_then(|k| nodes.get(&k).cloned())
                .and_then(|n| n["aria"]["label"].as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        let tabs = |cx: &mut TestAppContext| {
            (0..4)
                .map(|_| {
                    frame(cx, o.win.1).simulate_keystrokes("tab");
                    focused(cx)
                })
                .collect::<Vec<_>>()
        };
        let list = "Commandes à approuver";
        assert_eq!(focused(cx), list, "la liste a le focus à l'ouverture");
        let offset = || SCROLL.with(|s| s.borrow().clone().unwrap());
        let before = tabs(cx);
        assert!(before.iter().any(|l| l == "Annuler"), "{before:?}");
        assert!(
            !before.iter().any(|l| l == "Approuver"),
            "pas d'Approuver avant la fin : {before:?}"
        );
        let mut seen = vec![];
        for _ in 0..8 {
            if focused(cx) == list {
                break;
            }
            seen.push(focused(cx));
            frame(cx, o.win.1).simulate_keystrokes("tab");
        }
        assert_eq!(
            focused(cx),
            list,
            "la liste, atteinte par Tab : {before:?} puis {seen:?}"
        );
        let scroll = offset();
        assert!(scroll.max_offset().y > gpui::px(0.), "défilable");
        // Le pas suit le zoom : 20 px à 100 %, 40 à 200 %.
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx, o.win.1).simulate_keystrokes("down");
        assert_eq!(
            scroll.offset().y,
            gpui::px(-40.),
            "↓ défile d'un pas mis à l'échelle"
        );
        frame(cx, o.win.1).simulate_keystrokes("end");
        assert_eq!(scroll.offset().y, -scroll.max_offset().y, "Fin : le bout");
        let after = tabs(cx);
        assert!(after.iter().any(|l| l == "Approuver"), "{after:?}");
        assert!(
            trusts(&fake).is_empty(),
            "rien d'approuvé au clavier sans le vouloir"
        );
    }
}
