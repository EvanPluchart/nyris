//! Détail du commit choisi (spec J5 §5.11) : volet sous la liste, ou à sa droite quand la vue est
//! large, relu à chaque choix (après une courte pause). Tout texte venu du dépôt (message, noms,
//! adresses, chemins) est du texte brut, échappé par `display` : ni Markdown, ni lien, ni ouverture.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClipboardItem, Context, DragMoveEvent, ElementId, EmptyView,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Role, ScrollStrategy,
    Size, StatefulInteractiveElement as _, Styled as _, Task, UniformListScrollHandle, canvas, div,
    prelude::*, px, uniform_list,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_ui::zoom::{scaled, ui_zoom};

use super::toolbar::grouped;
use super::{GraphView, hex, local, relative};
use crate::source_control::list::{OpenEntry, SelectNext, SelectPrev};
use crate::source_control::{error_text, toast};
use crate::terminal::hyperlink::display;

/// Pause sans autre choix avant de lire le détail.
pub(crate) const DETAIL_DEBOUNCE: Duration = Duration::from_millis(100);
/// Largeur de la vue (à 100 %) à partir de laquelle le volet passe à droite.
const WIDE: f32 = 1_200.;
/// Place minimale (à 100 %) de chaque côté de la poignée.
const MIN_SIDE: f32 = 180.;
/// Taille du volet par défaut (à 100 %) : hauteur sous la liste, largeur à droite.
const PANE_BELOW: f32 = 300.;
const PANE_RIGHT: f32 = 480.;
/// Épaisseur de la poignée.
const HANDLE: f32 = 4.;
/// Hauteur au plus de l'en-tête et du message ; au-delà, ils défilent et les fichiers gardent leur place.
const META_MAX: f32 = 200.;
/// Hauteur d'une ligne de fichier.
const FILE_H: f32 = 20.;
const ABSENT: &str = "Ce commit n'est pas dans le graphe affiché";
const HINT: &str = "Choisissez un commit pour voir son détail";

/// Poignée de la taille du volet.
struct ResizeDetail;

/// Ce que le volet suit et montre.
pub(crate) struct Detail {
    /// Sha suivi : celui qui est lu ou montré, jamais un autre.
    pub(crate) sha: Option<Vec<u8>>,
    /// Dernier détail lu ; gardé pendant la lecture du suivant.
    pub(crate) shown: Option<v1::CommitDetail>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    /// Pause avant la lecture (remplacée à chaque choix).
    pause: Task<()>,
    /// Taille choisie du volet à 100 %, selon qu'il est sous la liste ou à droite.
    size: [Option<f32>; 2],
    /// Taille de la liste et du volet, relevée à la dernière image.
    pub(crate) area: Size<Pixels>,
    /// Fichier choisi au clavier dans la liste du détail (remis à 0 à chaque autre commit).
    pub(crate) file: usize,
    files_scroll: UniformListScrollHandle,
}

impl Default for Detail {
    fn default() -> Self {
        Detail {
            sha: None,
            shown: None,
            error: None,
            loading: false,
            pause: Task::ready(()),
            size: [None; 2],
            area: Size::default(),
            file: 0,
            files_scroll: UniformListScrollHandle::new(),
        }
    }
}

impl Detail {
    /// Vrai si la zone a changé de taille.
    fn measured(&mut self, area: Size<Pixels>) -> bool {
        std::mem::replace(&mut self.area, area) != area
    }
}

/// Texte de la signature (lettre de `%G?`) ; `N` : rien. Lettre vide ou inconnue : l'emplacement n'est
/// pas approuvé, aucune vérification n'a eu lieu, jamais « Signé ».
pub(crate) fn signature_text(letter: &str) -> Option<&'static str> {
    match letter {
        "G" => Some("Signé"),
        // Valide, mais la clé n'a pas la confiance de git : elle ne se lit pas comme `G`.
        "U" => Some("Signé, clé non approuvée"),
        "B" | "R" => Some("Signature invalide"),
        "X" | "Y" => Some("Signature expirée"),
        "E" => Some("Signé, clé inconnue"),
        "N" => None,
        _ => Some("Signature non vérifiée"),
    }
}

/// Message tel que montré : lignes gardées, tabulations en espaces, tout le reste échappé.
pub(crate) fn message_text(message: &str) -> String {
    let lines: Vec<String> = (message.split('\n'))
        .map(|l| display(&l.strip_suffix('\r').unwrap_or(l).replace('\t', "    ")))
        .collect();
    lines.join("\n")
}

/// « Ann <ann@x.org> », échappé.
pub(crate) fn person_line(name: &str, email: &str) -> String {
    match (name.is_empty(), email.is_empty()) {
        (true, true) => String::new(),
        (_, true) => display(name),
        (true, _) => format!("<{}>", display(email)),
        _ => format!("{} <{}>", display(name), display(email)),
    }
}

/// « src/a.rs », ou « ancien → nouveau » pour un renommage.
pub(crate) fn file_label(f: &v1::CommitDetailFile) -> String {
    match f.old_path.as_str() {
        "" => display(&f.path),
        old => format!("{} → {}", display(old), display(&f.path)),
    }
}

/// « +12 −3 », ou « binaire ».
pub(crate) fn file_counts(f: &v1::CommitDetailFile) -> String {
    match f.binary {
        true => "binaire".into(),
        false => format!("+{} −{}", f.added, f.deleted),
    }
}

/// « 3 fichiers » ; « 5 000+ fichiers » quand la liste est coupée.
pub(crate) fn files_title(n: usize, truncated: bool) -> String {
    let n = u32::try_from(n).unwrap_or(u32::MAX);
    match (n, truncated) {
        (0, false) => "Aucun fichier modifié".into(),
        (1, false) => "1 fichier".into(),
        (n, false) => format!("{} fichiers", grouped(n)),
        (n, true) => format!("{}+ fichiers", grouped(n)),
    }
}

/// « 2026-12-26 15:45 (il y a 3 h) », en heure locale.
fn time_text(now: i64, t: i64) -> String {
    format!("{} ({})", local(t), relative(now, t))
}

/// Parents montrés en boutons, au plus ; les autres dits.
pub(crate) const PARENTS_SHOWN: usize = 16;

/// Ce qui suit les boutons des parents : `count` reçus (`truncated` : le démon en a coupé).
pub(crate) fn parents_more(count: usize, truncated: bool) -> Option<String> {
    let rest = count.saturating_sub(PARENTS_SHOWN);
    let more = if truncated { "plus de " } else { "" };
    match (rest, truncated) {
        (0, false) => None,
        (0, true) => Some("… et d'autres parents".into()),
        (1, false) => Some("… et 1 autre".into()),
        (n, _) => Some(format!("… et {more}{n} autres")),
    }
}

/// Diff de `sha` (`COMMIT`, contre son premier parent) dans `space` : le fichier `file`, ancien nom
/// compris ; `None` : tout le commit (« Voir le diff » d'un stash).
pub(crate) fn commit_diff(
    space: &str,
    sha: &str,
    file: Option<&v1::CommitDetailFile>,
) -> crate::diff::model::DiffSpec {
    let mut spec = crate::diff::model::DiffSpec::file(
        space,
        v1::DiffSourceKind::DiffSourceCommit,
        file.map_or("", |f| f.path.as_str()),
    );
    spec.source.a = sha.to_owned();
    spec.path = file.map(|f| f.path.clone());
    spec.old_path = file.map(|f| f.old_path.clone()).filter(|o| !o.is_empty());
    spec
}

/// Taille du volet (px réels) : au plus `total - min`, au moins `min` (trop étroit pour deux minimums :
/// le volet garde le sien).
pub(crate) fn clamp_pane(wanted: f32, total: f32, min: f32) -> f32 {
    wanted.min(total - min).max(min)
}

impl GraphView {
    /// Le volet suit `selected` : un autre sha est lu après `DETAIL_DEBOUNCE` sans autre choix. Sans effet
    /// tant que le sha suivi est déjà celui-là.
    pub(crate) fn follow_detail(&mut self, cx: &mut Context<Self>) {
        if self.detail.sha == self.selected {
            return;
        }
        self.detail.sha = self.selected.clone();
        self.detail.error = None;
        self.read_detail_later(cx);
    }

    /// Détail du sha suivi relu après la pause ; aucun sha : le volet se vide.
    pub(crate) fn read_detail_later(&mut self, cx: &mut Context<Self>) {
        let Some(sha) = self.detail.sha.clone() else {
            self.detail.shown = None;
            self.detail.loading = false;
            self.detail.pause = Task::ready(());
            return cx.notify();
        };
        self.detail.loading = true;
        self.detail.pause = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DETAIL_DEBOUNCE).await;
            this.update(cx, |v, cx| v.read_detail(sha, cx)).ok();
        });
        cx.notify();
    }

    /// `GitCommitGet` du sha ; hors ligne, la lecture attend la reconnexion (`Connected`).
    fn read_detail(&mut self, sha: Vec<u8>, cx: &mut Context<Self>) {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return;
        };
        let req = v1::GitCommitGet {
            workspace_id: self.space.clone(),
            sha: hex(&sha),
        };
        let task = crate::sidebar::call(cx, async move { conn.git_commit_get(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| v.detailed(&sha, got, cx)).ok();
        })
        .detach();
    }

    fn detailed(
        &mut self,
        sha: &[u8],
        got: Result<v1::CommitDetail, ClientError>,
        cx: &mut Context<Self>,
    ) {
        // Choix changé depuis la demande : sa réponse ne compte plus.
        if self.detail.sha.as_deref() != Some(sha) {
            return;
        }
        self.detail.loading = false;
        match got {
            Ok(d) => {
                if self.detail.shown.as_ref().is_none_or(|s| s.sha != d.sha) {
                    self.detail.file = 0;
                }
                (self.detail.shown, self.detail.error) = (Some(d), None);
            }
            Err(e) => self.detail.error = Some(error_text(&e)),
        }
        cx.notify();
    }

    /// Diff du fichier `ix` du détail montré, en onglet (J5b).
    fn open_file_diff(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(d) = &self.detail.shown else {
            return;
        };
        let spec = commit_diff(&self.space, &d.sha, d.files.get(ix));
        crate::diff::open_diff(spec, cx);
    }

    /// ↑/↓ dans la liste des fichiers du détail : le fichier voisin, borné, gardé visible.
    fn step_file(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.detail.shown.as_ref().map_or(0, |d| d.files.len());
        if n == 0 {
            return;
        }
        let ix = self.detail.file.saturating_add_signed(delta).min(n - 1);
        self.detail.file = ix;
        self.detail
            .files_scroll
            .scroll_to_item(ix, ScrollStrategy::Top);
        cx.notify();
    }

    /// Un parent cliqué : retrouvé par `SHA` dans le graphe, puis choisi et centré ; absent (filtre), dit.
    pub(crate) fn select_sha(&mut self, sha: String, cx: &mut Context<Self>) {
        let (Some(info), Some(conn)) = (&self.info, self.doc.read(cx).conn.clone()) else {
            return;
        };
        let (graph, generation) = (info.graph_id.clone(), info.generation);
        let req = v1::GitGraphSearch {
            graph_id: graph.clone(),
            query: sha,
            kind: v1::GraphSearchKind::Sha as i32,
        };
        let task = crate::sidebar::call(cx, async move { conn.git_graph_search(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| v.sha_found(&graph, generation, got, cx))
                .ok();
        })
        .detach();
    }

    fn sha_found(
        &mut self,
        graph: &str,
        generation: u64,
        got: Result<v1::GraphMatches, ClientError>,
        cx: &mut Context<Self>,
    ) {
        let m = match got {
            Ok(m) => m,
            Err(e) => {
                let text = error_text(&e);
                return toast(Notification::warning(text.clone()), &text, cx);
            }
        };
        if (self.info.as_ref()).is_none_or(|i| i.graph_id != graph || i.generation != generation) {
            return;
        }
        match m.rows.first().map(|&ix| ix as usize) {
            Some(ix) => {
                self.choose(ix, cx);
                self.scroll
                    .scroll_to_item_strict(ix, ScrollStrategy::Center);
            }
            None => toast(Notification::info(ABSENT), ABSENT, cx),
        }
    }

    /// La liste et le volet du détail, côte à côte (vue de `scaled(1 200 px)` ou plus) ou l'un sous l'autre,
    /// séparés par une poignée ; chaque côté garde `scaled(180 px)` au moins.
    pub(crate) fn render_split(&self, list: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let z = ui_zoom(cx);
        let area = self.detail.area;
        let right = area.width >= scaled(WIDE, cx);
        let total = f32::from(if right { area.width } else { area.height });
        let wanted = self.detail.size[usize::from(right)].unwrap_or(if right {
            PANE_RIGHT
        } else {
            PANE_BELOW
        }) * z;
        // Avant la première mesure, la taille voulue telle quelle.
        let extent = match total > 0. {
            true => clamp_pane(wanted, total - HANDLE * z, MIN_SIDE * z),
            false => wanted,
        };
        let weak = cx.entity().downgrade();
        let border = cx.theme().border;
        let handle = div()
            .id("graph-detail-resize")
            .debug_selector(|| "graph-detail-resize".into())
            .flex_none()
            .border_color(border)
            .when(right, |h| {
                (h.w(scaled(HANDLE, cx)).h_full().border_l_1()).cursor_col_resize()
            })
            .when(!right, |h| {
                (h.h(scaled(HANDLE, cx)).w_full().border_t_1()).cursor_row_resize()
            })
            .on_drag(ResizeDetail, |_, _, _, cx| cx.new(|_| EmptyView));
        // Région nommée par le commit suivi (sha court), sinon « Détail du commit ».
        let spoken = match &self.detail.sha {
            Some(sha) => format!("Détail du commit {}", &hex(sha)[..7.min(2 * sha.len())]),
            None => "Détail du commit".into(),
        };
        let pane = div()
            .id("graph-detail")
            .role(Role::Region)
            .aria_label(spoken)
            .debug_selector(|| "graph-detail".into())
            .flex_none()
            .overflow_hidden()
            .bg(cx.theme().background)
            .when(right, |p| p.w(px(extent)).h_full())
            .when(!right, |p| p.h(px(extent)).w_full())
            .child(self.render_pane(cx));
        let list = div()
            .id("graph-list")
            .debug_selector(|| "graph-list".into())
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(right, |l| l.h_full())
            .when(!right, |l| l.w_full())
            .child(list);
        let measure = canvas(
            move |bounds, _, cx: &mut App| {
                weak.update(cx, |v, cx| {
                    if v.detail.measured(bounds.size) {
                        cx.notify();
                    }
                })
                .ok();
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let split = if right { h_flex() } else { v_flex() };
        split
            .id("graph-split")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_drag_move(
                cx.listener(move |v, e: &DragMoveEvent<ResizeDetail>, _, cx| {
                    // Du pointeur au bord éloigné : la taille du volet.
                    let (to_edge, total) = match right {
                        true => (e.bounds.right() - e.event.position.x, e.bounds.size.width),
                        false => (e.bounds.bottom() - e.event.position.y, e.bounds.size.height),
                    };
                    let z = ui_zoom(cx);
                    let room = f32::from(total) - HANDLE * z;
                    let size = clamp_pane(f32::from(to_edge), room, MIN_SIDE * z);
                    v.detail.size[usize::from(right)] = Some(size / z);
                    cx.notify();
                }),
            )
            .child(measure)
            .child(list)
            .child(handle)
            .child(pane)
            .into_any_element()
    }

    /// Dans le volet : le commit, son erreur (« Réessayer »), « Lecture… » ou, sans choix, un mot.
    fn render_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let word = |id: &'static str, text: &'static str| {
            div()
                .debug_selector(move || id.into())
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(muted)
                .child(text)
                .into_any_element()
        };
        if let Some(text) = self.detail.error.clone() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(scaled(8., cx))
                .text_xs()
                .text_color(muted)
                .child(
                    div()
                        .debug_selector(|| "graph-detail-error".into())
                        .child(text),
                )
                .child(
                    Button::new("graph-detail-retry")
                        .label("Réessayer")
                        .xsmall()
                        .debug_selector(|| "graph-detail-retry".into())
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.detail.error = None;
                            v.detail.loading = true;
                            if let Some(sha) = v.detail.sha.clone() {
                                v.read_detail(sha, cx);
                            }
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        match &self.detail.shown {
            Some(d) => self.render_commit(d, cx),
            None if self.detail.loading => word("graph-detail-loading", "Lecture du commit…"),
            None => word("graph-detail-hint", HINT),
        }
    }

    fn render_commit(&self, d: &v1::CommitDetail, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (fg, muted, danger) = (theme.foreground, theme.muted_foreground, theme.danger);
        let now = crate::source_control::banners::now_ms() / 1000;
        let row = |cx: &mut Context<Self>| h_flex().flex_wrap().gap_x(scaled(8., cx)).items_start();
        let label = |text: &'static str, cx: &mut Context<Self>| {
            div()
                .flex_none()
                .w(scaled(72., cx))
                .text_color(muted)
                .child(text)
        };
        let person =
            |who: &'static str, name: &str, email: &str, t: i64, cx: &mut Context<Self>| {
                row(cx)
                    .child(label(who, cx))
                    .child(div().text_color(fg).child(person_line(name, email)))
                    .child(div().text_color(muted).child(time_text(now, t)))
            };
        let copy = d.sha.clone();
        let sha_row = row(cx)
            .child(label("Commit", cx))
            .child(
                div()
                    .debug_selector(|| "graph-detail-sha".into())
                    .min_w_0()
                    .font_family("monospace")
                    .text_color(fg)
                    .child(display(&d.sha)),
            )
            .child(
                Button::new("graph-detail-copy")
                    .label("Copier")
                    .accessibility_label("Copier le sha")
                    .xsmall()
                    .ghost()
                    .debug_selector(|| "graph-detail-copy".into())
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                    }),
            );
        let mut parents = row(cx).child(label("Parents", cx));
        // Une pieuvre (jusqu'à 512 parents) : 16 boutons, rebâtis à chaque image, puis le compte.
        for (i, p) in d.parents.iter().take(PARENTS_SHOWN).enumerate() {
            let target = p.clone();
            let short: String = p.chars().take(7).collect();
            parents = parents.child(
                Button::new(("graph-detail-parent", i))
                    .label(display(&short))
                    .accessibility_label(format!("Aller au parent {}", display(&short)))
                    .xsmall()
                    .ghost()
                    .debug_selector(move || format!("graph-detail-parent-{i}"))
                    .on_click(cx.listener(move |v, _, _, cx| v.select_sha(target.clone(), cx))),
            );
        }
        if d.parents.is_empty() {
            parents = parents.child(div().text_color(muted).child("aucun (commit racine)"));
        }
        if let Some(more) = parents_more(d.parents.len(), d.parents_truncated) {
            parents = parents.child(
                div()
                    .debug_selector(|| "graph-detail-parents-more".into())
                    .text_color(muted)
                    .child(more),
            );
        }
        let signature = signature_text(&d.signature).map(|text| {
            let tone = match d.signature.as_str() {
                "B" | "R" | "X" | "Y" => danger,
                "G" => fg,
                _ => muted,
            };
            row(cx).child(label("Signature", cx)).child(
                div()
                    .debug_selector(|| "graph-detail-signature".into())
                    .text_color(tone)
                    .child(text),
            )
        });
        let meta = v_flex()
            .id("graph-detail-meta")
            .min_h_0()
            .max_h(scaled(META_MAX, cx))
            .overflow_y_scroll()
            .gap(scaled(4., cx))
            .child(sha_row)
            .child(parents)
            .child(person(
                "Auteur",
                &d.author_name,
                &d.author_email,
                d.author_time,
                cx,
            ))
            .child(person(
                "Committeur",
                &d.committer_name,
                &d.committer_email,
                d.committer_time,
                cx,
            ))
            .children(signature)
            .child(
                div()
                    .debug_selector(|| "graph-detail-message".into())
                    .w_full()
                    .pt(scaled(4., cx))
                    .text_color(fg)
                    .child(message_text(&d.message)),
            );
        let files = d.files.len();
        // Une liste par commit : le défilement repart du haut.
        let list_id = ElementId::Name(format!("graph-files-{}", d.sha).into());
        let list = uniform_list(
            list_id,
            files,
            cx.processor(move |v, range: Range<usize>, window, cx| {
                let Some(d) = &v.detail.shown else {
                    return Vec::new();
                };
                let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
                let focused = v.files_focus.is_focused(window);
                let active = cx.theme().list_active;
                (range.filter_map(|ix| d.files.get(ix).map(|f| (ix, f))))
                    .map(|(ix, f)| {
                        let letter = f
                            .status
                            .chars()
                            .next()
                            .map_or("?".into(), |c| c.to_string());
                        h_flex()
                            .id(("graph-detail-file", ix))
                            .debug_selector(move || format!("graph-detail-file-{ix}"))
                            .role(Role::ListBoxOption)
                            .aria_label(format!("Ouvrir le diff de {}", file_label(f)))
                            .aria_selected(ix == v.detail.file)
                            .when(focused && ix == v.detail.file, |r| {
                                r.aria_active_descendant().bg(active)
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |v, _, window, cx| {
                                window.focus(&v.files_focus, cx);
                                v.detail.file = ix;
                                v.open_file_diff(ix, cx);
                            }))
                            .h(scaled(FILE_H, cx))
                            .w_full()
                            .flex_none()
                            .gap(scaled(8., cx))
                            .child(
                                div()
                                    .flex_none()
                                    .w(scaled(14., cx))
                                    .font_family("monospace")
                                    .text_color(muted)
                                    .child(display(&letter)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(fg)
                                    .child(file_label(f)),
                            )
                            .child(div().flex_none().text_color(muted).child(file_counts(f)))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.detail.files_scroll)
        .size_full();
        // Liste des fichiers : un arrêt de Tab (anneau ambre au clavier), ↑/↓ et Entrée (`GraphFiles`).
        let (ring, transparent) = (cx.theme().ring, cx.theme().transparent);
        let list = div()
            .id("graph-detail-files")
            .debug_selector(|| "graph-detail-files".into())
            .key_context("GraphFiles")
            .track_focus(&self.files_focus)
            .role(Role::ListBox)
            .aria_label("Fichiers du commit")
            .size_full()
            .border_1()
            .border_color(transparent)
            .focus_visible(move |s| s.border_color(ring))
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step_file(1, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step_file(-1, cx)))
            .on_action(cx.listener(|v, _: &OpenEntry, _, cx| {
                let ix = v.detail.file;
                v.open_file_diff(ix, cx);
            }))
            .child(list);
        v_flex()
            .size_full()
            .p(scaled(8., cx))
            .gap(scaled(4., cx))
            .text_xs()
            .child(meta)
            .child(
                div()
                    .flex_none()
                    .pt(scaled(4., cx))
                    .text_color(muted)
                    .child(files_title(files, d.files_truncated)),
            )
            .child(div().flex_1().min_h(scaled(FILE_H * 2., cx)).child(list))
            .children(d.files_truncated.then(|| {
                div()
                    .debug_selector(|| "graph-detail-files-more".into())
                    .flex_none()
                    .text_color(muted)
                    .child("… et d'autres fichiers")
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_texts() {
        for (letter, want) in [
            ("G", Some("Signé")),
            // Valide, mais d'une clé dont git ne connaît pas la confiance : jamais comme `G`.
            ("U", Some("Signé, clé non approuvée")),
            ("B", Some("Signature invalide")),
            ("R", Some("Signature invalide")),
            ("X", Some("Signature expirée")),
            ("Y", Some("Signature expirée")),
            ("E", Some("Signé, clé inconnue")),
            ("N", None),
            // Emplacement non approuvé : aucune vérification (ruling), jamais « Signé ».
            ("", Some("Signature non vérifiée")),
            ("?", Some("Signature non vérifiée")),
        ] {
            assert_eq!(signature_text(letter), want, "{letter:?}");
        }
    }

    /// Message d'un dépôt étranger : texte brut, lignes gardées, tout caractère caché échappé.
    #[test]
    fn message_is_plain_escaped_text() {
        let hostile = "Titre\u{202e}gpj.exe\r\n\n\tcorps [lien](https://evil.example)\n\u{1b}]8;;https://x.example\u{7}clic\u{1b}]8;;\u{7}";
        let shown = message_text(hostile);
        let lines: Vec<&str> = shown.split('\n').collect();
        assert_eq!(lines.len(), 4, "{shown:?}");
        assert_eq!(lines[0], "Titre\\u{202e}gpj.exe");
        assert_eq!(lines[1], "");
        assert_eq!(lines[2], "    corps [lien](https://evil.example)");
        assert_eq!(
            lines[3],
            "\\u{1b}]8;;https://x.example\\u{7}clic\\u{1b}]8;;\\u{7}"
        );
        assert!(!shown.chars().any(|c| c.is_control() && c != '\n'));
    }

    #[test]
    fn person_and_file_labels_escape() {
        assert_eq!(person_line("Ann", "ann@x.org"), "Ann <ann@x.org>");
        assert_eq!(
            person_line("A\u{202e}nn\n", "a\u{200b}@x.org"),
            "A\\u{202e}nn\\u{a} <a\\u{200b}@x.org>"
        );
        assert_eq!(person_line("", ""), "");
        let file = |path: &str, old: &str| v1::CommitDetailFile {
            path: path.into(),
            old_path: old.into(),
            ..Default::default()
        };
        assert_eq!(file_label(&file("src/a.rs", "")), "src/a.rs");
        assert_eq!(
            file_label(&file("new\u{202e}.rs", "old\n.rs")),
            "old\\u{a}.rs → new\\u{202e}.rs"
        );
    }

    #[test]
    fn counts_and_titles_in_french() {
        let f = |added, deleted, binary| v1::CommitDetailFile {
            added,
            deleted,
            binary,
            ..Default::default()
        };
        assert_eq!(file_counts(&f(12, 3, false)), "+12 −3");
        assert_eq!(file_counts(&f(0, 0, true)), "binaire");
        assert_eq!(files_title(0, false), "Aucun fichier modifié");
        assert_eq!(files_title(1, false), "1 fichier");
        assert_eq!(files_title(3, false), "3 fichiers");
        assert_eq!(files_title(5_000, true), "5 000+ fichiers");
    }

    /// Chaque côté garde `min` ; trop étroit pour deux minimums : le volet garde le sien.
    #[test]
    fn pane_keeps_both_sides() {
        assert_eq!(clamp_pane(300., 1_000., 180.), 300.);
        assert_eq!(clamp_pane(50., 1_000., 180.), 180.);
        assert_eq!(clamp_pane(990., 1_000., 180.), 820.);
        assert_eq!(clamp_pane(300., 300., 180.), 180.);
    }
}
