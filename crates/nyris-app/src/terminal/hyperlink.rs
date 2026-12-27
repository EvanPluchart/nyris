//! Liens du terminal : URL détectées dans le texte, liens OSC 8 portés par les cellules, et leur
//! ouverture. Règles de bornes et longueur d'après Orca (`src/shared/text/prose-url-boundary.ts`,
//! `src/shared/terminal/links/terminal-http-link-limits.ts`), valeurs seulement.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    Anchor, App, Bounds, ClipboardItem, Context, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Styled, Window, anchored, deferred, div, point, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme, Sizable as _, ThemeStyled as _, h_flex, v_flex};
use nyris_protocol::term::{cells, logical_lines_with_cols};
use nyris_protocol::v1;
use url::{Position, Url};

use super::model::ScreenModel;
use super::quick_commands::{QuickCommand, Review};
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

/// Menu du terminal : actions d'un lien (clic simple sur lui), celles du terminal (`context`, clic
/// droit, `context_menu.rs`), ou les deux (clic droit sur un lien) ; les commandes rapides lues à
/// l'ouverture (`quick` : clic droit, palette) ; et la rangée cliquée (à l'abscisse du clic, en
/// coordonnées de la fenêtre). Le menu s'ouvre dessous, ou dessus s'il n'y tient pas : jamais sur
/// elle, pour qu'un double clic retombe sur la grille. Sans rangée (palette) : en haut du panneau.
#[derive(Clone, Debug)]
pub struct LinkMenu {
    pub uri: Option<String>,
    pub context: bool,
    pub quick: Option<Vec<QuickCommand>>,
    /// Commandes du fichier du dépôt non approuvées : une entrée de la section ouvre l'invite.
    pub review: Option<Review>,
    pub row: Option<Bounds<Pixels>>,
}

/// Reste de la cible (chemin…) affiché au plus : barre d'état, menu.
const STATUS_TAIL: usize = 80;
const MENU_TAIL: usize = 180;

impl TerminalView {
    pub(super) fn open_link_menu(
        &mut self,
        menu: LinkMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.link_menu = Some(menu);
        // Échap le ferme : rien ne part au shell tant qu'il est ouvert.
        self.menu_focus.focus(window, cx);
        cx.notify();
    }

    /// Ferme le menu ; le terminal reprend le focus si le menu l'avait encore (Échap, action, clic
    /// hors de tout élément focalisable). Un clic sur un autre panneau le lui a déjà donné.
    pub(super) fn close_link_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.link_menu.take().is_some() && self.menu_focus.contains_focused(window, cx) {
            self.focus_handle().clone().focus(window, cx);
        }
        cx.notify();
    }

    /// Cible d'un lien OSC 8 survolé, en bas à gauche : son texte peut dire autre chose, elle se
    /// voit avant tout clic. L'hôte n'est jamais coupé (il passe à la ligne s'il est plus large que
    /// le panneau) ; le reste tient sur sa ligne, coupé au milieu puis par une ellipse.
    pub(super) fn link_target(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (head, tail) = self.shown_target()?;
        let theme = cx.theme();
        let line = h_flex()
            .debug_selector(|| "link-target".into())
            .max_w_full()
            .items_start()
            .px_2()
            .py_1()
            .text_xs()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .child(
                div()
                    .debug_selector(|| "link-target-host".into())
                    .flex_shrink_0()
                    .max_w_full()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(head),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(tail),
            );
        Some(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .flex()
                .child(line),
        )
    }

    /// Cible montrée par `link_target` : tête entière et reste (`shown_parts`).
    pub(super) fn shown_target(&self) -> Option<(String, String)> {
        self.hover
            .as_ref()
            .filter(|h| h.osc8)
            .map(|h| shown_parts(&h.uri, STATUS_TAIL))
    }

    /// Tête et reste de la cible du menu ouvert (`shown_parts`).
    #[cfg(test)]
    pub(super) fn menu_parts(&self) -> Option<(String, String)> {
        let uri = self.link_menu.as_ref()?.uri.as_ref()?;
        Some(shown_parts(uri, MENU_TAIL))
    }

    /// Menu ouvert : cible affichée, « Ouvrir le lien » (cible ouvrable seulement) et « Copier le
    /// lien » s'il vient d'un lien, puis les actions du terminal s'il vient d'un clic droit.
    pub(super) fn link_menu_element(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let menu = self.link_menu.as_ref()?;
        let link = menu.uri.as_deref().map(|uri| self.link_items(uri, cx));
        let context = menu
            .context
            .then(|| self.context_items(menu.uri.is_some(), cx));
        let quick = menu.quick.as_deref().map(|list| {
            let after = menu.context || menu.uri.is_some();
            self.quick_items(list, menu.review.clone(), after, cx)
        });
        let body = v_flex()
            .id("terminal-menu")
            .debug_selector(|| "terminal-menu".into())
            .occlude()
            .track_focus(&self.menu_focus)
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    v.close_link_menu(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_link_menu(window, cx)))
            .popover_style(cx)
            .p_1()
            .gap_1()
            .max_w(px(420.))
            .children(link)
            .children(context)
            .children(quick);
        let place = anchored().snap_to_window_with_margin(px(8.));
        let place = match menu.row {
            Some(row) => place
                .anchor(Anchor::TopLeft)
                .attach(row, Anchor::BottomLeft),
            // En place : au coin du panneau (élément absolu en haut à gauche de la vue).
            None => place.offset(point(px(8.), px(8.))),
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(deferred(place.child(body))),
        )
    }

    /// Partie « lien » du menu : cible affichée, « Ouvrir le lien », « Copier le lien ».
    fn link_items(&self, uri: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open_button = openable(uri).then(|| {
            Button::new("link-open")
                .debug_selector(|| "link-open".into())
                .label("Ouvrir le lien")
                .accessibility_label("Ouvrir le lien")
                .ghost()
                .xsmall()
                .on_click(cx.listener(|v, _, window, cx| {
                    if let Some(uri) = v.link_menu.as_ref().and_then(|m| m.uri.as_ref()) {
                        open(uri, cx);
                    }
                    v.close_link_menu(window, cx);
                }))
        });
        let copy_button = Button::new("link-copy")
            .debug_selector(|| "link-copy".into())
            .label("Copier le lien")
            .accessibility_label("Copier le lien")
            .ghost()
            .xsmall()
            .on_click(cx.listener(|v, _, window, cx| {
                if let Some(uri) = v.link_menu.as_ref().and_then(|m| m.uri.as_ref()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(display(uri)));
                }
                v.close_link_menu(window, cx);
            }));
        let (head, tail) = shown_parts(uri, MENU_TAIL);
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .child(
                v_flex()
                    .debug_selector(|| "link-menu-target".into())
                    .px_2()
                    .child(
                        div()
                            .debug_selector(|| "link-menu-host".into())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(head),
                    )
                    .children((!tail.is_empty()).then(|| {
                        div()
                            .debug_selector(|| "link-menu-path".into())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tail)
                    })),
            )
            .children(open_button)
            .child(copy_button)
    }
}

/// Ouvre `uri` si la vérification le permet (`target`) : `http` et `https` au navigateur système,
/// sous leur forme analysée (celle qui a été vérifiée et montrée) ; `file` montré dans le
/// gestionnaire de fichiers, jamais ouvert (un `.app`, un `.command` s'exécuteraient).
pub fn open(uri: &str, cx: &App) {
    match target(uri) {
        Some(Target::Url(url)) => cx.open_url(&url),
        Some(Target::Reveal(path)) => reveal(path, cx),
        None => {}
    }
}

/// `path` montré dans le gestionnaire de fichiers, jamais lancé (aussi le panneau
/// « Modifications » pour un exécutable).
pub(crate) fn reveal(path: PathBuf, cx: &App) {
    // La plateforme de test de gpui n'implémente pas `reveal_path`.
    #[cfg(test)]
    tests::REVEALED.with(|r| *r.borrow_mut() = Some(path));
    #[cfg(not(test))]
    cx.reveal_path(&path);
    #[cfg(test)]
    let _ = cx;
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// `http`, `https` : au navigateur système, sérialisation de `url`.
    Url(String),
    /// `file` : montré, jamais lancé.
    Reveal(PathBuf),
}

/// Une analyse (WHATWG, crate `url`) pour la vérification, l'affichage et l'ouverture. Refusé :
/// caractère caché, analyse en échec, schéma hors de `http`, `https`, `file` ; pour `http(s)`, un
/// texte qui ne commence pas par `schéma://hôte` (les navigateurs lisent `https:evil.fr`,
/// `https:\\evil.fr` ou `https:///a@evil.fr` autrement qu'on ne les lit) ou un hôte vide ; pour
/// `file`, un chemin qui n'est pas local (`file_path`).
fn target(uri: &str) -> Option<Target> {
    if uri.chars().any(hidden) {
        return None;
    }
    let url = Url::parse(uri).ok()?;
    match url.scheme() {
        scheme @ ("http" | "https") => {
            let prefix = format!("{scheme}://");
            let after = uri
                .get(..prefix.len())
                .filter(|p| p.eq_ignore_ascii_case(&prefix))
                .map(|_| &uri[prefix.len()..])?;
            let first = after.chars().next()?;
            let host = url.host_str().unwrap_or("");
            (!matches!(first, '/' | '\\') && !host.is_empty()).then(|| Target::Url(url.into()))
        }
        "file" => file_path(uri).map(Target::Reveal),
        _ => None,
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
    local_path(&path).map(PathBuf::from)
}

/// Chemin décodé gardé s'il est local et absolu, sans caractère caché : jamais un partage réseau
/// (`//hôte/partage`, qui sous Windows enverrait l'identité NTLM), ni un préfixe `\\?\` ou `\\.\`.
fn local_path(path: &str) -> Option<&str> {
    if path.chars().any(hidden) || path.starts_with("//") {
        return None;
    }
    // Windows : `file:///C:/x` seulement, chemin pris à la lettre du lecteur, sans `\`.
    #[cfg(windows)]
    let path = match path.as_bytes() {
        [b'/', d, b':', rest @ ..]
            if d.is_ascii_alphabetic()
                && (rest.is_empty() || rest[0] == b'/')
                && !path.contains('\\') =>
        {
            &path[1..]
        }
        _ => return None,
    };
    #[cfg(not(windows))]
    let path = path.starts_with('/').then_some(path)?;
    Some(path)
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
// Linéaire : parenthèses comptées au parcours, décomptées à la coupe (une ligne de 25 000 `)` ne
// recompte pas l'URL à chaque caractère coupé).
fn url_end(line: &str, body: usize) -> usize {
    let mut path = false;
    let mut end = body;
    let (mut opens, mut closes) = (0usize, 0usize);
    for (i, c) in line[body..].char_indices() {
        let paren = matches!(c, '(' | ')');
        if c.is_whitespace() || (paren && !path) || "\"'*{}|\\^<>`".contains(c) {
            break;
        }
        path |= matches!(c, '/' | '?' | '#');
        opens += usize::from(c == '(');
        closes += usize::from(c == ')');
        end = body + i + c.len_utf8();
    }
    while let Some(c) = line[body..end].chars().next_back() {
        let balanced = c == ')' && opens >= closes;
        if balanced || !"\"'*:,.!?{}|\\^~[]`()<>".contains(c) {
            break;
        }
        opens -= usize::from(c == '(');
        closes -= usize::from(c == ')');
        end -= c.len_utf8();
    }
    end
}

/// Caractère qui ferait mentir une cible et la fait refuser : contrôle, format (Cf : direction,
/// jointures, U+FEFF, étiquettes U+E0000…) ou ignorable par défaut (U+00AD, U+034F, U+115F, U+3164,
/// sélecteurs de variante…). Les blancs Unicode (`blank`) ne sont qu'échappés à l'affichage.
pub(crate) fn hidden(c: char) -> bool {
    nyris_runtime::hidden::format_char(c)
}

/// Blanc Unicode (U+00A0, U+202F avant AM/PM des captures macOS, U+2000 à U+200A, U+2028, U+3000…)
/// et blanc d'aspect (U+2800) : échappé à l'affichage, jamais une raison de refuser.
pub(crate) fn blank(c: char) -> bool {
    nyris_runtime::hidden::blank(c)
}

/// Cible telle qu'affichée ou copiée : caractères cachés et blancs Unicode échappés (`\u{202e}`), jamais bruts.
pub fn display(uri: &str) -> String {
    let mut out = String::with_capacity(uri.len());
    for c in uri.chars() {
        if hidden(c) || blank(c) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// Identifiant (`user:pass@`) d'une cible affichée : masqué, l'hôte réel reste lisible.
pub const MASKED_USER: &str = "‹identifiant masqué›";

/// Cible affichée en deux parties, d'après la même analyse que `target` (crate `url`) : la tête
/// (schéma, `‹identifiant masqué›@` s'il y a un identifiant, hôte — punycode `xn--` pour un nom
/// international — et port), jamais coupée ; le reste (chemin, requête, fragment), coupé au milieu
/// au-delà de `max` caractères, la fin d'un chemin `file` (nom du fichier) gardée entière. Cible
/// illisible : tout dans le reste. Caractères cachés échappés dans les deux.
pub fn shown_parts(uri: &str, max: usize) -> (String, String) {
    let (head, tail) = match Url::parse(uri) {
        Ok(url) => {
            let mut head = url[..Position::BeforeUsername].to_owned();
            if !url.username().is_empty() || url.password().is_some() {
                head.push_str(MASKED_USER);
                head.push('@');
            }
            head.push_str(url.host_str().unwrap_or(""));
            if let Some(port) = url.port() {
                head.push_str(&format!(":{port}"));
            }
            (head, url[Position::BeforePath..].to_owned())
        }
        Err(_) => (String::new(), uri.to_owned()),
    };
    let (head, tail) = (display(&head), display(&tail));
    let name = if is_file(uri) {
        tail.rsplit('/').next().map_or(0, |n| n.chars().count() + 1)
    } else {
        0
    };
    (head, cut_middle(&tail, max, name))
}

/// `s` coupé au milieu (`…`) au-delà de `max` caractères ; ses `keep_end` derniers au moins gardés.
fn cut_middle(s: &str, max: usize, keep_end: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_owned();
    }
    let end = keep_end.max(max / 2).min(n);
    let start = max.saturating_sub(end);
    let head: String = s.chars().take(start).collect();
    let tail: String = s.chars().skip(n - end).collect();
    format!("{head}…{tail}")
}

/// Cible que `open` ouvrirait (`target`) : sinon, « Copier le lien » seulement.
pub fn openable(uri: &str) -> bool {
    target(uri).is_some()
}

/// Lien venu d'ailleurs (texte de l'hébergeur, liens d'un espace) : confirmation bâtie de l'adresse
/// analysée qui sera ouverte (`shown_parts` : hôte en punycode, en titre, puis le reste), « Ouvrir »
/// passant par `open`. Refusé sans confirmation : identifiant (`user@`), ou cible que `open`
/// n'ouvrirait pas.
pub(crate) fn confirm_link(url: &str, window: &mut Window, cx: &mut App) {
    use crate::source_control::{confirm, toast};
    use gpui_kit::component::notification::Notification;
    let (head, tail) = shown_parts(url, 180);
    if head.contains(MASKED_USER) || !openable(url) {
        // Une ligne bornée, identifiant masqué : l'adresse vient d'un texte hostile.
        let text = format!(
            "Lien refusé : {}",
            crate::review::one_line(&(head + &tail), 120)
        );
        return toast(Notification::warning(text.clone()), &text, cx);
    }
    let url = url.to_owned();
    confirm(
        window,
        cx,
        format!("Ouvrir un lien vers {head} ?"),
        tail,
        "Ouvrir",
        move |_, cx| open(&url, cx),
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    thread_local! {
        /// Dernier chemin montré par `open`.
        pub(crate) static REVEALED: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }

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
        let (uri, path) = LOCAL;
        assert_eq!(target(uri), Some(Target::Reveal(PathBuf::from(path))));
        assert_eq!(target("file:relative"), None);
        assert_eq!(
            target("HTTPS://a.b"),
            Some(Target::Url("https://a.b/".into()))
        );
        for uri in ["javascript:alert(1)", "ssh://h", "data:,x"] {
            assert_eq!(target(uri), None, "{uri}");
            cx.update(|cx| open(uri, cx));
            assert_eq!(cx.opened_url(), None, "{uri}");
        }
        cx.update(|cx| open("https://a.b/c", cx));
        assert_eq!(cx.opened_url().as_deref(), Some("https://a.b/c"));
    }

    /// Une URL `file` locale de la plateforme, et son chemin.
    #[cfg(windows)]
    pub(crate) const LOCAL: (&str, &str) = ("file:///C:/x/y.cmd", "C:/x/y.cmd");
    #[cfg(not(windows))]
    pub(crate) const LOCAL: (&str, &str) = ("file:///tmp/x.command", "/tmp/x.command");

    /// Racine absolue de la plateforme : préfixe d'URL `file` et de chemin.
    #[cfg(windows)]
    const ROOT: (&str, &str) = ("file:///C:/", "C:/");
    #[cfg(not(windows))]
    const ROOT: (&str, &str) = ("file:///", "/");

    /// Décodage, hôte ignoré ; partages réseau (`//hôte`, encodés ou non) et caractères cachés
    /// (après décodage) refusés, sur toutes les plateformes.
    #[test]
    fn file_url_to_path() {
        assert_eq!(file_path("https://a.b/c"), None);
        assert_eq!(file_path("file:relative"), None);
        for unc in [
            "file:////host/share/x",
            "file://///host/share/x",
            "file:///%2Fhost/share/x",
        ] {
            assert_eq!(file_path(unc), None, "{unc}");
        }
        // Sous une racine valable de la plateforme : seul le caractère caché fait refuser.
        let (root, _) = ROOT;
        for hidden in ["tmp/%E2%80%AEtxt.exe", "tmp/a%00b", "tmp/%EF%BB%BFx"] {
            assert_eq!(file_path(&format!("{root}{hidden}")), None, "{hidden}");
        }
        assert!(file_path(&format!("{root}tmp/x")).is_some());
    }

    #[cfg(not(windows))]
    #[test]
    fn file_url_to_unix_path() {
        assert_eq!(
            file_path("file:///tmp/a%20b/%C3%A9.txt"),
            Some(PathBuf::from("/tmp/a b/é.txt"))
        );
        assert_eq!(
            file_path("FILE://mac.local/Users/x"),
            Some(PathBuf::from("/Users/x"))
        );
        assert_eq!(file_path("file:///a%+1"), Some(PathBuf::from("/a%+1")));
    }

    /// Windows : lettre de lecteur seulement ; ni `\\`, ni `\\?\` / `\\.\`, ni chemin sans lecteur.
    #[cfg(windows)]
    #[test]
    fn file_url_to_windows_path() {
        assert_eq!(
            file_path("file:///C:/a%20b/x.txt"),
            Some(PathBuf::from("C:/a b/x.txt"))
        );
        assert_eq!(file_path("file:///d:"), Some(PathBuf::from("d:")));
        for no in [
            "file:///C:%5C..%5Cx",
            "file:///%5C%5Chost%5Cshare",
            "file:///%5C%5C%3F%5CC:%5Cx",
            "file:///%5C%5C.%5Cpipe%5Cx",
            "file:///tmp/x",
            "file://host/share/x",
            "file:///C:x",
        ] {
            assert_eq!(file_path(no), None, "{no}");
        }
    }

    /// Cibles que les navigateurs (WHATWG) lisent autrement que leur texte : jamais ouvrables
    /// (copie seulement) ; l'hôte montré est celui de l'analyse.
    #[test]
    fn whatwg_lookalike_targets_not_openable() {
        for uri in [
            "https:///google.com.x@evil.fr/",
            "https:\\\\evil.fr",
            "https:/\\evil.fr",
            "https:evil.fr",
            "http:///evil.fr",
            "https://",
        ] {
            assert!(!openable(uri), "{uri}");
            assert_eq!(target(uri), None, "{uri}");
        }
        let (head, _) = shown_parts("https:///google.com.x@evil.fr/", 40);
        assert_eq!(head, format!("https://{MASKED_USER}@evil.fr"));
    }

    /// Identifiant masqué, hôte IDN montré en punycode, cible ouverte telle que montrée.
    #[test]
    fn display_and_open_follow_one_parse() {
        assert!(openable("https://user@evil.fr"));
        let (head, tail) = shown_parts("https://user:pw@evil.fr", 40);
        assert_eq!(
            (head.as_str(), tail.as_str()),
            (&*format!("https://{MASKED_USER}@evil.fr"), "/")
        );
        // « а » cyrillique.
        let (head, _) = shown_parts("https://\u{430}pple.com/x", 40);
        assert!(
            head.starts_with("https://xn--") && head.is_ascii(),
            "{head}"
        );
        assert_eq!(
            target("https://example.com/a?b#c"),
            Some(Target::Url("https://example.com/a?b#c".into()))
        );
        assert_eq!(
            target("HTTPS://Example.COM"),
            Some(Target::Url("https://example.com/".into()))
        );
    }

    /// Tête jamais coupée, identifiant masqué ; reste coupé au milieu, nom du fichier gardé.
    #[test]
    fn shown_parts_keep_host_and_cut_path_middle() {
        let user = format!("https://google.com.{}@evil.example/x", "a".repeat(300));
        assert_eq!(
            shown_parts(&user, 40),
            (format!("https://{MASKED_USER}@evil.example"), "/x".into())
        );
        let sub = format!("https://google.com.{}.evil.example/p?q#f", "a".repeat(300));
        let (head, tail) = shown_parts(&sub, 40);
        assert_eq!(head, sub[..sub.len() - 6]);
        assert_eq!(tail, "/p?q#f");
        let (head, tail) = shown_parts(&format!("https://a.b:8443/{}end", "x".repeat(500)), 40);
        assert_eq!(head, "https://a.b:8443");
        assert_eq!(tail.chars().count(), 41);
        assert!(
            tail.starts_with("/xx") && tail.contains('…') && tail.ends_with("xend"),
            "{tail}"
        );
        let file = format!("file:///{}/rapport-final.pdf", "dossier/".repeat(50));
        let (head, tail) = shown_parts(&file, 20);
        assert_eq!(head, "file://");
        assert!(
            tail.ends_with("/rapport-final.pdf") && tail.contains('…'),
            "{tail}"
        );
        // `\` vaut `/` (WHATWG) : l'hôte est celui avant lui.
        let (head, _) = shown_parts("https://evil.fr\\@bon.fr/", 40);
        assert_eq!(head, "https://evil.fr");
        // Hôte à caractère caché : illisible, tout dans le reste, échappé ; dans un chemin, l'analyse
        // le code en `%…`.
        let (head, tail) = shown_parts("https://e\u{202e}rf.x/\u{200b}", 40);
        assert_eq!(
            (head.as_str(), tail.as_str()),
            ("", "https://e\\u{202e}rf.x/\\u{200b}")
        );
        let (head, tail) = shown_parts("https://e.fr/\u{202e}x", 40);
        assert_eq!(
            (head.as_str(), tail.as_str()),
            ("https://e.fr", "/%E2%80%AEx")
        );
        assert_eq!(
            shown_parts("javascript:alert(1)", 40),
            ("javascript:".into(), "alert(1)".into())
        );
    }

    /// Caractères cachés (direction, sans chasse, U+FEFF, contrôle) échappés à l'affichage.
    #[test]
    fn display_escapes_hidden_characters() {
        assert_eq!(display("https://a.b/c"), "https://a.b/c");
        // Blancs non ASCII, formats, ignorables par défaut, étiquettes : tous échappés.
        for c in [
            '\u{a0}',
            '\u{2000}',
            '\u{200a}',
            '\u{3000}',
            '\u{2800}',
            '\u{3164}',
            '\u{115f}',
            '\u{1160}',
            '\u{ffa0}',
            '\u{ad}',
            '\u{2028}',
            '\u{2029}',
            '\u{e0041}',
            '\u{e007f}',
            '\u{180e}',
            '\u{34f}',
            '\u{fe0f}',
            '\u{206a}',
        ] {
            assert!(hidden(c) || blank(c), "U+{:04X}", u32::from(c));
            assert_eq!(
                display(&c.to_string()),
                format!("\\u{{{:x}}}", u32::from(c))
            );
        }
        assert!(!hidden('é') && !hidden(' ') && !hidden('→'));
        // Blancs Unicode : échappés, jamais refusés (noms de captures macOS, U+202F avant PM).
        for c in ['\u{a0}', '\u{202f}', '\u{2003}', '\u{3000}', '\u{2800}'] {
            assert!(!hidden(c) && blank(c), "U+{:04X}", u32::from(c));
        }
        let (url, path) = ROOT;
        let shot = format!("{url}tmp/Screenshot%202026-12-26%20at%203.00.00\u{202f}PM.png");
        assert_eq!(
            target(&shot),
            Some(Target::Reveal(PathBuf::from(format!(
                "{path}tmp/Screenshot 2026-12-26 at 3.00.00\u{202f}PM.png"
            ))))
        );
        assert_eq!(
            display("https://e.fr/\u{202e}gpj.exe\u{200b}\u{7}"),
            "https://e.fr/\\u{202e}gpj.exe\\u{200b}\\u{7}"
        );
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

    /// Lignes pathologiques (25 000 caractères) : temps linéaire, pas de parcours par caractère coupé.
    #[test]
    fn pathological_line_stays_fast() {
        let n = 25_000;
        for line in [
            format!("https://x/{}", ")".repeat(n)),
            format!("https://x/{}", "(".repeat(n)),
            format!("https://x/{}", ".".repeat(n)),
            format!("https://x/{}", "()".repeat(n / 2)),
            "https://a ".repeat(n / 10),
        ] {
            let t = std::time::Instant::now();
            let found = find_urls(&line);
            let took = t.elapsed();
            // ponytail: borne large (debug, CI partagée) ; un parcours quadratique sur 25 000 caractères prend des secondes.
            assert!(
                took < std::time::Duration::from_millis(500),
                "{took:?} sur {:?}…",
                &line[..20]
            );
            assert!(found.iter().all(|(r, _)| r.len() <= MAX_URL));
        }
        assert_eq!(
            urls(&format!("https://x/{}", ")".repeat(n))),
            ["https://x/"]
        );
        assert_eq!(
            urls(&format!("https://x/{}", ".".repeat(n))),
            ["https://x/"]
        );
        // Coupée de sa ponctuation, elle tient : gardée ; plus longue avant sa fin réelle : ignorée.
        let tail = format!("https://a.b/c{}", ".".repeat(3 * MAX_URL));
        assert_eq!(urls(&tail), ["https://a.b/c"]);
        let long = format!(
            "https://a.b/{}{}x",
            "c".repeat(MAX_URL - 20),
            ".".repeat(100)
        );
        assert!(urls(&long).is_empty());
    }

    #[test]
    fn link_scheme_allowlist() {
        // Cible `file` locale de la plateforme (`/tmp/x` ; sous Windows, une lettre de lecteur).
        #[cfg(not(windows))]
        let local = "file:///tmp/x";
        #[cfg(windows)]
        let local = "file:///C:/tmp/x";
        for ok in ["http://a.b", "HTTPS://a.b/c", local] {
            assert!(openable(ok), "{ok}");
        }
        // Sous Windows, un chemin sans lecteur n'est pas local.
        #[cfg(windows)]
        assert!(!openable("file:///tmp/x"));
        for no in [
            "javascript:alert(1)",
            "ssh://host",
            "data:text/html,x",
            "vscode://file/x",
            "/tmp/x",
            "https://a.b/\u{7}",
            "https://evil.fr/\u{202e}rf.nob",
            "https://a.b/\u{61c}",
            "https://a.b/\u{2067}",
            "https://a\u{200b}.b",
            "https://a.b/\u{2063}",
            "https://a.b/\u{feff}",
            "",
        ] {
            assert!(!openable(no), "{no}");
        }
    }
}
