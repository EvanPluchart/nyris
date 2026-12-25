//! Recherche dans le terminal : barre en haut à droite du panneau (champ, casse, regex, état), une
//! requête au démon en vol par vue, correspondances peintes par l'élément. Libellés et couleurs
//! d'Orca (`TerminalSearch.tsx`, `terminal-search-options.ts`, MIT).
//!
//! Requête envoyée 100 ms après la dernière frappe ; relancée aussitôt sur une nouvelle époque, et
//! au plus toutes les 300 ms sur de la sortie neuve, tant que la barre est ouverte (chaque recherche
//! coûte jusqu'à 25 ms au démon). « Suivant » remonte vers les plus anciennes : la première est la
//! plus proche de l'invite (« 1/17 »).

use std::ops::Range;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Task, Window, div,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Copy, Escape, Input, InputEvent, InputState, Paste, SelectAll};
use gpui_kit::component::{ActiveTheme as _, IconName, Selectable as _, Sizable as _, h_flex};
use nyris_protocol::v1;

use super::header::HEADER_HEIGHT;
use super::link::{Outbound, SearchQuery};
use super::model::FrameEffect;
use super::theme::Rgb;
use super::view::{TerminalEvent, TerminalView};
use crate::commands::{
    TerminalCopy, TerminalFindNext, TerminalFindPrevious, TerminalPaste, TerminalSelectAll,
};

const TYPING_DEBOUNCE: Duration = Duration::from_millis(100);
const OUTPUT_RERUN: Duration = Duration::from_millis(300);
/// Largeur à 100 % (peinte au zoom de l'interface : champ et boutons sont en rem).
const BAR_WIDTH: f32 = 340.;
/// Couleurs d'Orca : correspondance, active (fond et bord).
pub const MATCH_BG: Rgb = [0x5c, 0x4a, 0x00];
pub const ACTIVE_BG: Rgb = [0xc4, 0x58, 0x0e];
pub const ACTIVE_BORDER: Rgb = [0xff, 0xcf, 0x6b];

pub struct SearchBar {
    input: Entity<InputState>,
    /// Texte du champ à la dernière modification (le champ signale aussi des changements sans
    /// effet, Entrée par exemple).
    query: SharedString,
    open: bool,
    case_sensitive: bool,
    regex: bool,
    /// Correspondances de la dernière réponse placée (époque du modèle), croissantes.
    matches: Vec<v1::SearchMatch>,
    active: Option<usize>,
    truncated: bool,
    partial: bool,
    /// Une réponse (ou une erreur) est arrivée depuis que le champ n'est plus vide.
    answered: bool,
    /// Motif refusé, démon sans recherche ou muet : affiché jusqu'à la réponse suivante (frappe,
    /// sortie).
    error: Option<String>,
    /// Requête et bascules : change à chaque modification (champ vidé compris).
    generation: u64,
    /// Génération de la requête au démon en vol (une au plus : les réponses arrivent dans
    /// l'ordre) ; une réponse d'une autre génération est périmée.
    in_flight: Option<u64>,
    /// Une recherche est due (frappe, bascule, sortie, époque) ; partira à la réponse en vol.
    wanted: bool,
    /// Requête changée : sa réponse choisit la plus récente et l'amène à l'écran.
    fresh: bool,
    debounce: Option<Task<()>>,
    rerun: Option<Task<()>>,
    _input: Subscription,
}

impl SearchBar {
    fn new(window: &mut Window, cx: &mut Context<TerminalView>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Rechercher dans le terminal"));
        let sub = cx.subscribe_in(&input, window, |v, _, event, _, cx| match event {
            InputEvent::Change => v.search_changed(cx),
            // Clic dans le champ d'un panneau inactif : il devient actif (⌘F, palette le visent).
            InputEvent::Focus => cx.emit(TerminalEvent::Focused),
            // Entrée : suivante (plus ancienne) ; Maj-Entrée : précédente.
            InputEvent::PressEnter { shift, .. } => v.find_step(!shift, cx),
            _ => {}
        });
        SearchBar {
            input,
            query: SharedString::default(),
            open: false,
            case_sensitive: false,
            regex: false,
            matches: Vec::new(),
            active: None,
            truncated: false,
            partial: false,
            answered: false,
            error: None,
            generation: 0,
            in_flight: None,
            wanted: false,
            fresh: false,
            debounce: None,
            rerun: None,
            _input: sub,
        }
    }

    fn clear(&mut self) {
        self.matches.clear();
        self.active = None;
        self.answered = false;
        self.error = None;
    }

    /// « 3/17 », « 3/1000+ », « Aucun résultat », suivis de « résultats partiels » si le démon n'a
    /// pas tout lu ; l'erreur sinon. `None` avant la première réponse.
    pub(super) fn status(&self) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(e.clone());
        }
        if !self.answered {
            return None;
        }
        let n = self.matches.len();
        let count = match self.active {
            Some(i) if n > 0 => {
                let plus = if self.truncated { "+" } else { "" };
                format!("{}/{n}{plus}", n - i)
            }
            _ => "Aucun résultat".into(),
        };
        Some(if self.partial {
            format!("{count} (résultats partiels)")
        } else {
            count
        })
    }
}

impl TerminalView {
    /// Ouvre la barre (ou y revient), champ focalisé et son texte sélectionné ; le mode marque
    /// s'arrête (ses touches iraient au champ).
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marking = None;
        let bar = self
            .search
            .get_or_insert_with(|| SearchBar::new(window, cx));
        let reopened = !bar.open;
        bar.open = true;
        bar.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        if reopened {
            bar.fresh = true;
            self.request_search();
        }
        cx.notify();
    }

    /// Ferme la barre et rend le focus au terminal (avant : le champ quitte l'arbre). La requête
    /// et les bascules restent pour la prochaine ouverture.
    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle().clone().focus(window, cx);
        if let Some(bar) = &mut self.search {
            bar.open = false;
            bar.clear();
            bar.wanted = false;
            bar.debounce = None;
            bar.rerun = None;
        }
        cx.notify();
    }

    /// Correspondance suivante (`older` : vers le haut) ou précédente, en boucle ; la vue la montre.
    pub fn find_step(&mut self, older: bool, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut().filter(|b| b.open) else {
            return;
        };
        let n = bar.matches.len();
        let Some(i) = bar.active.filter(|_| n > 0) else {
            return;
        };
        let i = if older { (i + n - 1) % n } else { (i + 1) % n };
        bar.active = Some(i);
        let line = bar.matches[i].start_line;
        self.reveal(line, cx);
    }

    /// Ligne absolue amenée à l'écran, par le chemin de chargement du modèle.
    fn reveal(&mut self, line: u64, cx: &mut Context<Self>) {
        if let Some(fetch) = self.model.scroll_to_line(line) {
            self.out(Outbound::Scrollback(fetch));
        }
        cx.notify();
    }

    fn search_changed(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        let query = bar.input.read(cx).value();
        if query == bar.query {
            return;
        }
        bar.query = query;
        bar.generation += 1;
        bar.fresh = true;
        bar.error = None;
        if bar.query.is_empty() {
            bar.clear();
            bar.wanted = false;
            bar.debounce = None;
            cx.notify();
            return;
        }
        bar.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_DEBOUNCE).await;
            this.update(cx, |v, _| v.request_search()).ok();
        }));
    }

    fn toggle_search(&mut self, regex: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        if regex {
            bar.regex = !bar.regex;
        } else {
            bar.case_sensitive = !bar.case_sensitive;
        }
        bar.generation += 1;
        bar.fresh = true;
        bar.error = None;
        self.request_search();
        self.focus_search_field(window, cx);
        cx.notify();
    }

    /// Les boutons de la barre prennent le focus au clic : il revient au champ (Échap, Entrée).
    fn focus_search_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &self.search {
            bar.input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// Page de synchronisation en échec : la recherche due ne partira pas, la barre le dit.
    pub(super) fn search_sync_failed(&mut self, cx: &mut Context<Self>) {
        if self.model.synced() {
            return;
        }
        if let Some(bar) = self.search.as_mut().filter(|b| b.open && b.wanted) {
            bar.wanted = false;
            bar.error = Some("Recherche impossible : le démon ne répond pas".into());
            cx.notify();
        }
    }

    fn request_search(&mut self) {
        if let Some(bar) = &mut self.search {
            bar.wanted = true;
        }
        self.pump_search();
    }

    /// Envoie la recherche due, sauf si une est en vol (elle partira à sa réponse). Modèle pas
    /// encore synchronisé (instantané seul) : ses compteurs d'abord, la recherche à leur arrivée.
    pub(super) fn pump_search(&mut self) {
        let linked = self.is_linked();
        let Some(bar) = self
            .search
            .as_mut()
            .filter(|b| b.open && b.wanted && b.in_flight.is_none() && linked)
        else {
            return;
        };
        let query = bar.query.to_string();
        if query.is_empty() {
            bar.wanted = false;
            return;
        }
        if !self.model.synced() {
            if let Some(fetch) = self.model.sync_request() {
                self.out(Outbound::Scrollback(fetch));
            }
            return;
        }
        bar.wanted = false;
        bar.in_flight = Some(bar.generation);
        let q = SearchQuery {
            query,
            regex: bar.regex,
            case_sensitive: bar.case_sensitive,
        };
        self.out(Outbound::Search(q));
    }

    /// Réponse du démon, puis la recherche due s'il y en a une (relance de la sortie).
    pub(super) fn search_result(
        &mut self,
        result: Result<v1::SearchResult, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        let Some(sent) = bar.in_flight.take() else {
            return;
        };
        if bar.open && sent == bar.generation {
            self.apply_search(result, cx);
        }
        self.pump_search();
    }

    /// Réponse de la requête affichée. Jetée si elle est d'une autre époque (l'image de remise à
    /// zéro relance) : ses lignes ne sont plus les nôtres.
    fn apply_search(&mut self, result: Result<v1::SearchResult, String>, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        let found = match result {
            Err(e) => {
                bar.clear();
                bar.error = Some(e);
                bar.answered = true;
                cx.notify();
                return;
            }
            Ok(found) if found.epoch != self.model.epoch() => return,
            Ok(found) => found,
        };
        // Même correspondance active qu'avant (sortie neuve), sinon la plus proche de l'invite,
        // amenée à l'écran si elle remplace l'active disparue.
        let kept = bar
            .active
            .and_then(|i| bar.matches.get(i))
            .filter(|_| !bar.fresh)
            .map(|m| found.matches.iter().position(|f| f == m));
        let lost = kept == Some(None);
        bar.active = kept.flatten().or(found.matches.len().checked_sub(1));
        bar.matches = found.matches;
        bar.truncated = found.truncated;
        bar.partial = found.partial;
        bar.answered = true;
        bar.error = None;
        let reveal = (std::mem::take(&mut bar.fresh) || lost)
            .then(|| bar.active.map(|i| bar.matches[i].start_line))
            .flatten();
        if let Some(line) = reveal {
            self.reveal(line, cx);
        }
        cx.notify();
    }

    /// Image appliquée : nouvelle époque, correspondances jetées et recherche relancée ; sortie
    /// neuve, relancée 300 ms après (une fois par période), erreur affichée comprise : le démon
    /// peut répondre de nouveau, et un motif refusé l'est vite.
    pub(super) fn search_after_frame(&mut self, effect: &FrameEffect, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut().filter(|b| b.open) else {
            return;
        };
        if effect.history_reset {
            bar.clear();
            bar.rerun = None;
            self.request_search();
            return;
        }
        if bar.rerun.is_some() || (effect.scrolled == 0 && effect.changed_rows.is_empty()) {
            return;
        }
        bar.rerun = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OUTPUT_RERUN).await;
            this.update(cx, |v, _| {
                if let Some(bar) = &mut v.search {
                    bar.rerun = None;
                }
                v.request_search();
            })
            .ok();
        }));
    }

    /// Nouveau lien (ou aucun) : la requête en vol est perdue avec l'ancien ; la recherche repart.
    pub(super) fn search_relinked(&mut self) {
        if let Some(bar) = self.search.as_mut().filter(|b| b.in_flight.is_some()) {
            bar.in_flight = None;
            bar.wanted = true;
        }
        self.pump_search();
    }

    /// Texte du champ, barre ouverte.
    #[cfg(test)]
    pub(crate) fn search_text(&self, cx: &gpui::App) -> Option<String> {
        let bar = self.search.as_ref().filter(|b| b.open)?;
        Some(bar.input.read(cx).value().to_string())
    }

    /// Colonnes surlignées de chaque ligne affichée (`visible` premières), et si c'est l'active.
    /// Fin exclusive ; une correspondance sur plusieurs rangées est coupée par rangée.
    pub(super) fn search_columns(&self, visible: usize) -> Vec<Vec<(Range<u16>, bool)>> {
        let mut rows = vec![Vec::new(); visible];
        let Some(bar) = self.search.as_ref().filter(|b| b.open) else {
            return rows;
        };
        let m = &self.model;
        let top = i128::from(m.lines_pushed()) - m.display_offset as i128;
        let cols = m.cols;
        // ponytail: parcours de toutes les correspondances (1000 au plus) à chaque image ; une
        // recherche dichotomique sur `start_line` si cela se voit.
        for (i, found) in bar.matches.iter().enumerate() {
            let active = bar.active == Some(i);
            let (first, last) = (i128::from(found.start_line), i128::from(found.end_line));
            for line in first.max(top)..=last.min(top + visible as i128 - 1) {
                let start = if line == first {
                    u16::try_from(found.start_col).unwrap_or(u16::MAX)
                } else {
                    0
                };
                let end = if line == last {
                    u16::try_from(found.end_col).unwrap_or(u16::MAX)
                } else {
                    cols
                };
                let end = end.min(cols);
                if start < end {
                    rows[(line - top) as usize].push((start..end, active));
                }
            }
        }
        rows
    }

    /// Barre ouverte, en haut à droite, par-dessus la grille : elle bloque la souris (pas de
    /// sélection ni de rapport au programme sous elle, pas de focus pris par le terminal).
    pub(super) fn search_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let bar = self.search.as_ref().filter(|b| b.open)?;
        let theme = cx.theme();
        let status = bar.status().map(|s| {
            div()
                .debug_selector(|| "search-status".into())
                .flex_shrink_0()
                .text_xs()
                .text_color(if bar.error.is_some() {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(s)
        });
        let toggle = |id: &'static str, label: &'static str, a11y: &'static str, on: bool| {
            Button::new(id)
                .label(label)
                .accessibility_label(a11y)
                .ghost()
                .xsmall()
                .selected(on)
                .toggled(on)
        };
        let step = |id: &'static str, icon: IconName, a11y: &'static str| {
            Button::new(id)
                .debug_selector(move || id.into())
                .icon(icon)
                .accessibility_label(a11y)
                .ghost()
                .xsmall()
        };
        Some(
            h_flex()
                .debug_selector(|| "search-bar".into())
                .key_context("TerminalSearch")
                .occlude()
                .absolute()
                // Sous l'en-tête du panneau, s'il est là.
                .top(nyris_ui::zoom::scaled(
                    if self.header_shown() {
                        HEADER_HEIGHT + 4.
                    } else {
                        4.
                    },
                    cx,
                ))
                .right_1()
                .w(nyris_ui::zoom::scaled(BAR_WIDTH, cx))
                .gap_1()
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .on_action(cx.listener(|v, _: &Escape, window, cx| v.close_search(window, cx)))
                .on_action(cx.listener(|v, _: &TerminalFindNext, _, cx| v.find_step(true, cx)))
                .on_action(cx.listener(|v, _: &TerminalFindPrevious, _, cx| v.find_step(false, cx)))
                // Raccourcis du terminal (Ctrl+Maj+V, Maj+Inser…) : au champ, jamais au shell.
                .on_action(|_: &TerminalPaste, window, cx| {
                    window.dispatch_action(Box::new(Paste), cx)
                })
                .on_action(|_: &TerminalCopy, window, cx| {
                    window.dispatch_action(Box::new(Copy), cx)
                })
                .on_action(|_: &TerminalSelectAll, window, cx| {
                    window.dispatch_action(Box::new(SelectAll), cx)
                })
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&bar.input)
                            .small()
                            .aria_label("Rechercher dans le terminal"),
                    ),
                )
                .children(status)
                .child(
                    toggle(
                        "search-case",
                        "Aa",
                        "Respecter la casse",
                        bar.case_sensitive,
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.toggle_search(false, w, cx))),
                )
                .child(
                    toggle("search-regex", ".*", "Expression régulière", bar.regex)
                        .on_click(cx.listener(|v, _, w, cx| v.toggle_search(true, w, cx))),
                )
                .child(
                    step(
                        "search-previous",
                        IconName::ChevronDown,
                        "Résultat précédent",
                    )
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.find_step(false, cx);
                        v.focus_search_field(w, cx);
                    })),
                )
                .child(
                    step("search-next", IconName::ChevronUp, "Résultat suivant").on_click(
                        cx.listener(|v, _, w, cx| {
                            v.find_step(true, cx);
                            v.focus_search_field(w, cx);
                        }),
                    ),
                )
                .child(
                    step("search-close", IconName::Close, "Fermer la recherche")
                        .on_click(cx.listener(|v, _, w, cx| v.close_search(w, cx))),
                ),
        )
    }
}
