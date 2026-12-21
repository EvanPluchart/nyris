//! Liens du terminal : URL détectées dans le texte, liens OSC 8 portés par les cellules, et leur
//! ouverture. Règles de bornes et longueur d'après Orca (`src/shared/text/prose-url-boundary.ts`,
//! `src/shared/terminal/links/terminal-http-link-limits.ts`), valeurs seulement.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    App, ClipboardItem, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Point, Styled, Window, anchored, deferred, div, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme, Sizable as _, ThemeStyled as _, v_flex};
use nyris_protocol::term::{cells, logical_lines_with_cols};
use nyris_protocol::v1;

use super::model::ScreenModel;
use super::view::TerminalView;

/// Au-delà, une URL détectée est ignorée (et le démon n'envoie pas une cible OSC 8 plus longue).
pub const MAX_URL: usize = nyris_protocol::term::MAX_LINK;
/// Rangées repliées lues au plus de part et d'autre de la cellule pour trouver sa ligne logique.
const MAX_WRAPPED: i64 = 64;

/// Lien sous une cellule : sa cible, s'il vient d'OSC 8 (texte affiché peut-être autre que la
/// cible), et ses cellules, par ligne de la grille.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkHit {
    pub uri: String,
    pub osc8: bool,
    pub cells: Vec<(i64, Range<u16>)>,
}

/// Lien de la cellule (`line`, `col`) de la grille : OSC 8 d'abord, sinon URL détectée dans sa
/// ligne logique (rangées repliées recollées).
pub fn link_at(model: &ScreenModel, line: i64, col: u16) -> Option<LinkHit> {
    let wrapped = |l: i64| model.row_at(l).is_some_and(|r| r.wrapped);
    let mut first = line;
    while line - first < MAX_WRAPPED && wrapped(first - 1) {
        first -= 1;
    }
    let mut last = line;
    while last - line < MAX_WRAPPED && wrapped(last) {
        last += 1;
    }
    let empty = v1::Row::default();
    let rows: Vec<&v1::Row> = (first..=last)
        .map(|l| model.row_at(l).unwrap_or(&empty))
        .collect();

    // OSC 8 : cellules voisines de même cible, à travers les replis.
    let all: Vec<(i64, u16, Option<&str>)> = rows
        .iter()
        .zip(first..)
        .flat_map(|(row, l)| {
            cells(row)
                .into_iter()
                .enumerate()
                .map(move |(c, cell)| (l, c as u16, cell.link))
        })
        .collect();
    if let Some(i) = all.iter().position(|&(l, c, _)| (l, c) == (line, col))
        && let Some(uri) = all[i].2
    {
        let same = |&&(_, _, u): &&(i64, u16, Option<&str>)| u == Some(uri);
        let before = all[..i].iter().rev().take_while(same).count();
        let after = all[i..].iter().take_while(same).count();
        let mut out: Vec<(i64, Range<u16>)> = Vec::new();
        for &(l, c, _) in &all[i - before..i + after] {
            match out.last_mut() {
                Some((ol, r)) if *ol == l && r.end == c => r.end += 1,
                _ => out.push((l, c..c + 1)),
            }
        }
        return Some(LinkHit {
            uri: uri.to_owned(),
            osc8: true,
            cells: out,
        });
    }

    // URL détectée dans le texte de la ligne logique.
    let owned: Vec<v1::Row> = rows.into_iter().cloned().collect();
    let text = logical_lines_with_cols(&owned, usize::from(model.cols))
        .into_iter()
        .next()?;
    let at = (line - first) as usize;
    let byte = text
        .cells
        .iter()
        .find(|c| c.row == at && (c.col..c.col + u32::from(c.width)).contains(&u32::from(col)))?
        .byte;
    let (range, uri) = find_urls(&text.text)
        .into_iter()
        .find(|(r, _)| r.contains(&byte))?;
    let ((r0, c0), (r1, c1)) = text.span(range)?;
    let cols = u32::from(model.cols);
    let cells = (r0..=r1)
        .map(|r| {
            let start = if r == r0 { c0 } else { 0 };
            let end = if r == r1 { c1 } else { cols };
            (first + r as i64, start as u16..end.min(cols) as u16)
        })
        .collect();
    Some(LinkHit {
        uri,
        osc8: false,
        cells,
    })
}

/// Menu d'actions d'un lien, ouvert par un clic simple : sa cible, et où (coordonnées de la
/// fenêtre).
#[derive(Clone, Debug)]
pub struct LinkMenu {
    pub uri: String,
    pub position: Point<Pixels>,
}

impl TerminalView {
    pub(super) fn open_link_menu(
        &mut self,
        uri: String,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.link_menu = Some(LinkMenu { uri, position });
        // Échap le ferme : rien ne part au shell tant qu'il est ouvert.
        self.menu_focus.focus(window, cx);
        cx.notify();
    }

    /// Ferme le menu ; `refocus` : le terminal reprend le focus (Échap, action choisie), pas après
    /// un clic ailleurs, qui le donne où il tombe.
    fn close_link_menu(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.link_menu.take().is_some() && refocus {
            self.focus_handle().clone().focus(window, cx);
        }
        cx.notify();
    }

    /// Cible d'un lien OSC 8 survolé, en bas à gauche : son texte peut dire autre chose, elle se
    /// voit avant tout clic.
    pub(super) fn link_target(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let uri = self.shown_target()?;
        let theme = cx.theme();
        Some(
            div()
                .debug_selector(|| "link-target".into())
                .absolute()
                .bottom_0()
                .left_0()
                .max_w_full()
                .px_2()
                .py_1()
                .text_xs()
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .child(uri.to_owned()),
        )
    }

    /// Cible montrée par `link_target`.
    pub(super) fn shown_target(&self) -> Option<&str> {
        self.hover
            .as_ref()
            .filter(|h| h.osc8)
            .map(|h| h.uri.as_str())
    }

    /// Menu « Ouvrir le lien » (cible ouvrable seulement), « Copier le lien », cible affichée.
    pub(super) fn link_menu_element(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let menu = self.link_menu.as_ref()?;
        let open_button = openable(&menu.uri).then(|| {
            Button::new("link-open")
                .debug_selector(|| "link-open".into())
                .label("Ouvrir le lien")
                .accessibility_label("Ouvrir le lien")
                .ghost()
                .xsmall()
                .on_click(cx.listener(|v, _, window, cx| {
                    if let Some(m) = &v.link_menu {
                        open(&m.uri, cx);
                    }
                    v.close_link_menu(true, window, cx);
                }))
        });
        let copy_button = Button::new("link-copy")
            .debug_selector(|| "link-copy".into())
            .label("Copier le lien")
            .accessibility_label("Copier le lien")
            .ghost()
            .xsmall()
            .on_click(cx.listener(|v, _, window, cx| {
                if let Some(m) = &v.link_menu {
                    cx.write_to_clipboard(ClipboardItem::new_string(m.uri.clone()));
                }
                v.close_link_menu(true, window, cx);
            }));
        let theme = cx.theme();
        let body = v_flex()
            .id("link-menu")
            .debug_selector(|| "link-menu".into())
            .occlude()
            .track_focus(&self.menu_focus)
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    v.close_link_menu(true, window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_link_menu(false, window, cx)))
            .popover_style(cx)
            .p_1()
            .gap_1()
            .max_w(px(420.))
            .child(
                div()
                    .debug_selector(|| "link-menu-target".into())
                    .px_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(menu.uri.clone()),
            )
            .children(open_button)
            .child(copy_button);
        Some(deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(body),
        ))
    }
}

/// Ouvre `uri` si son schéma le permet : `http` et `https` au navigateur système ; `file` montré
/// dans le gestionnaire de fichiers, jamais ouvert (un `.app`, un `.command` s'exécuteraient).
pub fn open(uri: &str, cx: &App) {
    match target(uri) {
        Some(Target::Url) => cx.open_url(uri),
        Some(Target::Reveal(path)) => cx.reveal_path(&path),
        None => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// `http`, `https` : au navigateur système.
    Url,
    /// `file` : montré, jamais lancé.
    Reveal(PathBuf),
}

fn target(uri: &str) -> Option<Target> {
    if !openable(uri) {
        None
    } else if is_file(uri) {
        file_path(uri).map(Target::Reveal)
    } else {
        Some(Target::Url)
    }
}

fn is_file(uri: &str) -> bool {
    uri.get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("file:"))
}

/// Chemin local d'une URL `file:` (`file://hôte/chemin`, hôte ignoré), décodé (`%20`…).
pub fn file_path(uri: &str) -> Option<PathBuf> {
    if !is_file(uri) {
        return None;
    }
    let rest = uri[5..].strip_prefix("//")?;
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    let path = String::from_utf8(out).ok()?;
    // `file:///C:/x` : le chemin Windows commence à la lettre du lecteur.
    #[cfg(windows)]
    let path = match path.as_bytes() {
        [b'/', d, b':', ..] if d.is_ascii_alphabetic() => path[1..].to_owned(),
        _ => path,
    };
    Some(PathBuf::from(path))
}

/// URL `http`, `https` et `file` de `line`, en octets, après coupe de la ponctuation de fin.
pub fn find_urls(line: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some((start, body)) = next_scheme(line, from) {
        let end = url_end(line, body);
        if end > body && end - start <= MAX_URL {
            out.push((start..end, line[start..end].to_owned()));
        }
        from = end.max(body);
    }
    out
}

const SCHEMES: [&str; 3] = ["https://", "http://", "file://"];

/// Début du prochain schéma à partir de `from`, et la fin de son `://`. Un schéma collé à un mot
/// (`xhttps://`) n'en est pas un.
fn next_scheme(line: &str, from: usize) -> Option<(usize, usize)> {
    let mut prev: Option<char> = line[..from].chars().next_back();
    for (i, c) in line[from..].char_indices() {
        let i = from + i;
        if prev.is_none_or(|p| !p.is_alphanumeric())
            && let Some(s) = SCHEMES.iter().find(|s| {
                line.get(i..i + s.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(s))
            })
        {
            return Some((i, i + s.len()));
        }
        prev = Some(c);
    }
    None
}

/// Fin de l'URL dont le corps (après `://`) commence à `body` : arrêt au premier caractère exclu
/// (parenthèses permises après `/`, `?` ou `#`), puis ponctuation de fin coupée, sauf une `)` qui
/// ferme une parenthèse de l'URL.
fn url_end(line: &str, body: usize) -> usize {
    let mut path = false;
    let mut end = body;
    for (i, c) in line[body..].char_indices() {
        let paren = matches!(c, '(' | ')');
        if c.is_whitespace() || (paren && !path) || "\"'*{}|\\^<>`".contains(c) {
            break;
        }
        path |= matches!(c, '/' | '?' | '#');
        end = body + i + c.len_utf8();
    }
    while let Some(c) = line[body..end].chars().next_back() {
        let url = &line[body..end];
        let closes = c == ')' && url.matches('(').count() >= url.matches(')').count();
        if closes || !"\"'*:,.!?{}|\\^~[]`()<>".contains(c) {
            break;
        }
        end -= c.len_utf8();
    }
    end
}

/// Seuls `http`, `https` et `file` s'ouvrent ; jamais une cible à caractère de contrôle ou de
/// direction (U+202E… : la cible affichée mentirait).
pub fn openable(uri: &str) -> bool {
    !uri.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
        && uri.split_once(':').is_some_and(|(scheme, _)| {
            ["http", "https", "file"]
                .iter()
                .any(|s| scheme.eq_ignore_ascii_case(s))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, link: Option<u32>) -> v1::StyleRun {
        v1::StyleRun {
            text: text.into(),
            link,
            ..Default::default()
        }
    }

    fn model(cols: u32, rows: Vec<v1::Row>) -> ScreenModel {
        ScreenModel::from_snapshot(&v1::TerminalSnapshot {
            cols,
            rows: 4,
            primary: Some(v1::TerminalGrid {
                rows,
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            ..Default::default()
        })
    }

    /// URL repliée sur deux rangées : trouvée depuis l'une ou l'autre, ses cellules sur les deux ;
    /// un lien OSC 8 l'emporte sur l'URL de son texte.
    #[test]
    fn link_at_wrapped_url_and_osc8_first() {
        let m = model(
            10,
            vec![
                v1::Row {
                    runs: vec![run("va https:/", None)],
                    wrapped: true,
                    ..Default::default()
                },
                v1::Row {
                    runs: vec![run("/a.b/c ", None)],
                    ..Default::default()
                },
                v1::Row {
                    runs: vec![run("x ", None), run("https://t.co", Some(0))],
                    links: vec!["https://ailleurs.fr".into()],
                    ..Default::default()
                },
            ],
        );
        let want = LinkHit {
            uri: "https://a.b/c".into(),
            osc8: false,
            cells: vec![(0, 3..10), (1, 0..6)],
        };
        assert_eq!(link_at(&m, 0, 4).as_ref(), Some(&want));
        assert_eq!(link_at(&m, 1, 5).as_ref(), Some(&want));
        assert_eq!(link_at(&m, 1, 6), None);
        assert_eq!(link_at(&m, 0, 1), None);
        let hit = link_at(&m, 2, 4).unwrap();
        assert_eq!(hit.uri, "https://ailleurs.fr");
        assert!(hit.osc8);
        assert_eq!(hit.cells, [(2, 2..14)]);
        assert_eq!(link_at(&m, 2, 0), None);
        assert_eq!(link_at(&m, 3, 0), None);
    }

    /// `open` : `http(s)` au navigateur ; `file` jamais par `open_url` (montré dans le gestionnaire
    /// de fichiers, qui ne lance rien) ; schéma refusé, rien.
    #[gpui::test]
    fn open_never_hands_file_or_other_schemes_to_open_url(cx: &mut gpui::TestAppContext) {
        assert_eq!(
            target("file:///tmp/x.command"),
            Some(Target::Reveal(PathBuf::from("/tmp/x.command")))
        );
        assert_eq!(target("file:relative"), None);
        assert_eq!(target("HTTPS://a.b"), Some(Target::Url));
        for uri in ["javascript:alert(1)", "ssh://h", "data:,x"] {
            assert_eq!(target(uri), None, "{uri}");
            cx.update(|cx| open(uri, cx));
            assert_eq!(cx.opened_url(), None, "{uri}");
        }
        cx.update(|cx| open("https://a.b/c", cx));
        assert_eq!(cx.opened_url().as_deref(), Some("https://a.b/c"));
    }

    #[test]
    fn file_url_to_path() {
        assert_eq!(
            file_path("file:///tmp/a%20b/%C3%A9.txt"),
            Some(PathBuf::from("/tmp/a b/é.txt"))
        );
        assert_eq!(
            file_path("FILE://mac.local/Users/x"),
            Some(PathBuf::from("/Users/x"))
        );
        assert_eq!(file_path("file:///a%+1"), Some(PathBuf::from("/a%+1")));
        assert_eq!(file_path("https://a.b/c"), None);
        assert_eq!(file_path("file:relative"), None);
    }

    fn urls(line: &str) -> Vec<String> {
        find_urls(line).into_iter().map(|(_, u)| u).collect()
    }

    #[test]
    fn find_urls_trims_trailing_punctuation() {
        let line = "voir https://a.b/c.";
        let found = find_urls(line);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "https://a.b/c");
        assert_eq!(&line[found[0].0.clone()], "https://a.b/c");
        assert_eq!(
            urls("« http://x.y/z?q=1, » puis file:///tmp/a.txt!"),
            ["http://x.y/z?q=1", "file:///tmp/a.txt"]
        );
        // Guillemets, chevrons et accolades bornent ; un schéma collé à un mot n'en est pas un.
        assert_eq!(
            urls("\"https://a.b/c\" <https://d.e>"),
            ["https://a.b/c", "https://d.e"]
        );
        assert!(urls("xhttps://a.b ftp://a.b https://").is_empty());
        // Octets comptés en UTF-8 : la plage tombe sur l'URL après un caractère large.
        let line = "日本 https://é.fr/ü";
        let (range, url) = &find_urls(line)[0];
        assert_eq!(&line[range.clone()], url);
        assert_eq!(url, "https://é.fr/ü");
    }

    #[test]
    fn find_urls_balances_parens() {
        assert_eq!(urls("https://w.org/A_(b)"), ["https://w.org/A_(b)"]);
        assert_eq!(urls("(https://a.b)"), ["https://a.b"]);
        assert_eq!(urls("(voir https://a.b/c)"), ["https://a.b/c"]);
        assert_eq!(urls("https://w.org/A_(b))."), ["https://w.org/A_(b)"]);
    }

    #[test]
    fn url_longer_than_2048_ignored() {
        let long = format!("https://a.b/{}", "x".repeat(MAX_URL));
        assert_eq!(urls(&format!("{long} https://ok.fr")), ["https://ok.fr"]);
        let fits = format!("https://a.b/{}", "x".repeat(MAX_URL - 12));
        assert_eq!(fits.len(), MAX_URL);
        assert_eq!(urls(&fits), [fits]);
    }

    #[test]
    fn link_scheme_allowlist() {
        for ok in ["http://a.b", "HTTPS://a.b/c", "file:///tmp/x"] {
            assert!(openable(ok), "{ok}");
        }
        for no in [
            "javascript:alert(1)",
            "ssh://host",
            "data:text/html,x",
            "vscode://file/x",
            "/tmp/x",
            "https://a.b/\u{7}",
            "https://evil.fr/\u{202e}rf.nob",
            "",
        ] {
            assert!(!openable(no), "{no}");
        }
    }
}
