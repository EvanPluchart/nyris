//! Boîte d'approbation d'un dépôt (spec J5 §5.2, §5.6) : « Ce dépôt lance des commandes », ses
//! crochets puis chaque clé exécutable avec sa valeur exacte et son fichier d'origine
//! (`Checkout.git_trust`). « Approuver » retient l'empreinte montrée (`HookTrust` de sorte
//! `git-checkout`) puis relance le geste refusé ; « Annuler le geste » ne fait rien.
//!
//! Rien ne s'y fait passer pour autre chose : chaque entrée dans son cadre, clé, valeur et origine
//! dans trois textes à part, caractères cachés échappés, suites de blancs comptées, hôte
//! international en punycode ; Entrée ne décide rien d'elle-même.

use std::rc::Rc;

use gpui::{App, Role, Window, div, prelude::*};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::{conn, location, model_of, reread, send, toast};
use crate::sidebar::trust::enter_presses_the_button;

/// Geste à relancer une fois le dépôt approuvé.
pub(crate) type Retry = Rc<dyn Fn(&mut App)>;

#[cfg(test)]
thread_local! {
    /// Boîtes ouvertes : leurs entrées (`TrustLine::text`), et si un geste attend.
    pub(crate) static DIALOGS: std::cell::RefCell<Vec<(Vec<String>, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Une entrée de la boîte : un crochet (`key` vide) ou une clé, sa valeur montrée et son origine.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TrustLine {
    pub key: String,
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
    let value = |raw: &str, key: &str| {
        let (text, note) = match masked_url(key, raw) {
            Some(masked) => (shown(&masked), " (identifiants masqués)"),
            None => (shown(raw), ""),
        };
        let n = raw.chars().count();
        let length = if n > 200 {
            format!(" ({n} caractères)")
        } else {
            String::new()
        };
        format!("{text}{note}{length}{}", host_note(key, raw))
    };
    let hooks = trust.hooks.iter().map(|h| TrustLine {
        key: "Crochet".into(),
        value: value(h, ""),
        origin: String::new(),
    });
    let keys = trust.keys.iter().map(|k| TrustLine {
        key: format!("{}{}", shown(&k.key), key_note(&k.key)),
        value: value(&k.value, &k.key),
        origin: shown(&k.origin),
    });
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

/// Section, sous-section et nom d'une clé, comme le démon (`scm::config::parts`).
fn parts(key: &str) -> (String, Option<&str>, String) {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let (sub, name) = match rest.rsplit_once('.') {
        Some((sub, name)) => (Some(sub), name),
        None => (None, rest),
    };
    (section.to_ascii_lowercase(), sub, name.to_ascii_lowercase())
}

/// Clé de transport, la liste du démon (`scm::config::is_transport`, à tenir identique) : `http.*`,
/// `remote.<n>.proxy*`, `url.<base>.*` ; plus `remote.<n>.url`, dont la valeur est une URL.
fn url_key(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    match section.as_str() {
        "http" => true,
        "remote" => sub.is_some() && (name.starts_with("proxy") || name == "url"),
        "url" => sub.is_some(),
        _ => false,
    }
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
    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme();
        let list = v_flex()
            .id("scm-trust-lines")
            .debug_selector(|| "scm-trust-lines".into())
            .max_h(scaled(240., cx))
            .overflow_y_scroll()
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
    let aria = match line.origin.as_str() {
        "" => format!("{}, {}", line.key, line.value),
        origin => format!("{}, {}, depuis {origin}", line.key, line.value),
    };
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
        let note = format!(" (hôte : {host} ; Unicode : g\u{456}thub.com)");
        assert_eq!(lines[0].value, format!("https://g\u{456}thub.com/x{note}"));
        // `git@` est une identité (masquée par T10) ; l'hôte d'un schéma non spécial reste encodé
        // par `url`, la note dit le punycode.
        assert_eq!(
            lines[1].value,
            format!("ssh://***@g%D1%96thub.com/x (identifiants masqués){note}")
        );
        assert_eq!(lines[2].value, format!("git@g\u{456}thub.com:x{note}"));
        assert!(lines[3].value.ends_with(&note), "{}", lines[3].value);
        assert!(lines[3].value.contains("(identifiants masqués)"));
        assert_eq!(lines[4].value, "https://github.com/x");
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
        let note = format!(" (hôte : {host} ; Unicode : {evil})");
        let flag = " (caractères non ASCII)";
        assert_eq!(lines[0].key, format!("url.https://{evil}/.insteadOf{note}"));
        assert_eq!(lines[0].value, "https://github.com/");
        assert_eq!(lines[1].key, format!("url.git@{evil}:.pushInsteadOf{note}"));
        assert_eq!(lines[2].key, format!("http.https://{evil}.proxy{note}"));
        assert_eq!(lines[2].value, "http://proxy.local:3128");
        assert_eq!(lines[3].value, format!("{evil}{note}"));
        assert_eq!(lines[4].value, format!("{evil}{note}"));
        assert_eq!(lines[5].value, format!("{evil}:8080{note}"));
        assert_eq!(lines[5].key, "http.https://example.com/.proxy");
        assert_eq!(lines[6].key, format!("remote.r\u{456}.proxy{flag}"));
        assert_eq!(lines[7].value, format!("/tmp/\u{456}{flag}"));
        // Hors transport : rien d'ajouté.
        assert_eq!(
            (lines[8].key.as_str(), lines[8].value.as_str()),
            ("core.editor", evil)
        );
    }
}
