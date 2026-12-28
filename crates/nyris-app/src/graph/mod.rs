//! Vue `graph` (spec J5 §5.11) : le graphe des commits d'un espace, une entité par feuille, tenue par
//! `TabArea`. Les lignes viennent du démon par pages (`GitGraphRows`) autour de ce qui est visible ;
//! une ligne pas encore lue se peint en squelette, jamais un écran vide.

pub(crate) mod actions;
pub(crate) mod cache;
pub(crate) mod detail;
pub(crate) mod drag;
pub(crate) mod labels;
pub(crate) mod menu;
pub(crate) mod paint;
pub(crate) mod toolbar;

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, DragMoveEvent, EmptyView, Entity, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement, Render, Role,
    ScrollEvent, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, Task, UniformListScrollHandle, Window, canvas, div, prelude::*, px, uniform_list,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{ContextMenuExt as _, ShowContextMenu};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_runtime::layout::{self, Node};
use nyris_runtime::tabs::{Tab, tab_id_for};
use nyris_ui::zoom::{scaled, ui_zoom};
use serde_json::{Map, Value};

use crate::daemon_link::{Link, LinkEvent};
use crate::shell::Shell;
use crate::source_control::list::{
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
};
use crate::source_control::{error_text, toast};
use crate::space_doc::SpaceDoc;
use cache::{PAGE, RowCache};
use paint::{LANE_W, MAX_LANES, Painter, ROW_H, is_here, row_shapes};

/// Le graphe ouvert est rouvert (bail du démon renouvelé) à ce rythme tant que la vue vit.
const LEASE_RENEW: Duration = Duration::from_secs(60);
/// Lecture des PR refusée : relue après ce délai (une fois, jamais à chaque image).
pub(crate) const REVIEWS_RETRY: Duration = Duration::from_secs(30);
/// Pause sans déplacement avant d'écrire la ligne choisie dans la feuille.
const SELECT_WRITE: Duration = Duration::from_millis(300);
/// Lignes de squelette montrées avant les premières infos.
const SKELETON_ROWS: usize = 12;
/// Colonnes à 100 % : marge, écart, auteur, date, sha, étiquettes au plus.
const PAD: f32 = 8.;
const GAP: f32 = 8.;
const AUTHOR_W: f32 = 140.;
const DATE_W: f32 = 96.;
const SHA_W: f32 = 64.;
const LABELS_MAX_W: f32 = 280.;
/// Hauteur de la pastille de PR d'une étiquette.
pub(crate) const PR_BADGE_H: f32 = 14.;
// Menu de la ligne choisie au clavier (Maj-F10, touche menu), celui du clic droit.
gpui::actions!(graph, [GraphRowMenu]);

/// Texte de l'état d'un démon sans les méthodes du graphe.
pub(crate) const OLD_DAEMON: &str = "Démon trop ancien : graphe indisponible";
/// Espace sans dépôt.
pub(crate) const NOT_GIT: &str = "Pas un dépôt git";
/// Document de l'espace pas encore chargé (ou démon absent) : rien d'ouvert, l'utilisateur le sait.
pub(crate) const NOT_READY: &str = "Espace en cours d'ouverture : réessayez dans un instant";

/// Un onglet de graphe pour l'espace montré par `shell` (⌘⇧H, palette, menu Affichage).
pub(crate) fn open_graph(shell: &Shell, _: &mut Window, cx: &mut App) {
    open_graph_for(&shell.current_space(cx), cx);
}

/// Un onglet de graphe pour `space` dans le document de cet espace, activé ; un graphe de cet espace y
/// est déjà : il est activé à la place. Espace dossier (ou aucun) : « Pas un dépôt git ».
pub(crate) fn open_graph_for(space: &str, cx: &mut App) {
    let not_ready = |cx: &mut App| toast(Notification::info(NOT_READY), NOT_READY, cx);
    let Some(link) = Link::global(cx) else {
        return not_ready(cx);
    };
    let git = {
        let projects = link.read(cx).projects.read(cx);
        let ws = projects
            .snapshot()
            .and_then(|s| s.workspaces.iter().find(|w| w.id == space));
        ws.is_some_and(|w| w.kind != "folder" && !w.checkout_id.is_empty())
    };
    if space.is_empty() || !git {
        return toast(Notification::info(NOT_GIT), NOT_GIT, cx);
    }
    let name = layout::workspace_layout(space);
    // Document absent ou pas encore chargé : dit, rien d'ouvert.
    let Some(doc) = (link.read(cx).docs())
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, d)| d.clone())
        .filter(|d| d.read(cx).doc.is_some())
    else {
        return not_ready(cx);
    };
    let space = space.to_owned();
    doc.update(cx, |sd, cx| {
        let Some(d) = &sd.doc else {
            return;
        };
        let same = d.tabs.iter().find_map(|t| {
            t.tree.leaf_ids().into_iter().find(|l| {
                t.tree.view_kind(l) == Some("graph")
                    && t.tree
                        .view_extra(l)
                        .and_then(|e| e.get("workspace")?.as_str())
                        == Some(space.as_str())
            })
        });
        if let Some(leaf) = same.map(str::to_owned) {
            return sd.activate_pane(&leaf, cx);
        }
        if !d.can_add_tab() {
            let text = "200 onglets au plus";
            return toast(Notification::warning(text), text, cx);
        }
        // Fin aléatoire d'un UUIDv7 : ses 12 premiers chiffres sont l'horodatage.
        let uuid = uuid::Uuid::now_v7().simple().to_string();
        let leaf = format!("v-{}", &uuid[20..]);
        let mut extra = Map::new();
        extra.insert("workspace".into(), Value::String(space.clone()));
        extra.insert("filter".into(), Value::Object(Map::new()));
        let node = Node::View {
            view: "graph".into(),
            id: leaf.clone(),
            active: true,
            extra,
        };
        sd.update(cx, |d| {
            d.insert_tab(Tab::new(tab_id_for(&leaf), node), true);
            true
        });
    });
}

/// Filtre écrit dans la feuille (`filter`) ; clé absente ou mal formée : sa valeur par défaut.
fn filter_from(extra: &Map<String, Value>) -> v1::GraphFilter {
    let f = extra.get("filter").and_then(Value::as_object);
    let flag = |k: &str| f.and_then(|f| f.get(k)?.as_bool()).unwrap_or_default();
    let list = |k: &str| -> Vec<String> {
        (f.and_then(|f| f.get(k)?.as_array()).into_iter().flatten())
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    v1::GraphFilter {
        remotes: flag("remotes"),
        tags: flag("tags"),
        first_parent: flag("first_parent"),
        date_order: flag("date_order"),
        branches: list("branches"),
        authors: list("authors"),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    s.len()
        .is_multiple_of(2)
        .then(|| {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
                .collect()
        })
        .flatten()
}

/// « il y a 3 h » de l'instant `t` (secondes Unix) vu à `now`.
pub(crate) fn relative(now: i64, t: i64) -> String {
    match now.saturating_sub(t).max(0) {
        s if s < 60 => "à l'instant".into(),
        s if s < 3_600 => format!("il y a {} min", s / 60),
        s if s < 86_400 => format!("il y a {} h", s / 3_600),
        s if s < 30 * 86_400 => format!("il y a {} j", s / 86_400),
        s if s < 365 * 86_400 => format!("il y a {} mois", s / (30 * 86_400)),
        s => match s / (365 * 86_400) {
            1 => "il y a 1 an".into(),
            n => format!("il y a {n} ans"),
        },
    }
}

/// « 2026-12-26 15:45 » de l'instant `t` (secondes Unix), en heure locale décalée de `offset` secondes
/// (`nyris_runtime::clock::utc_offset`, comme le recul des Ports) ; décalage inconnu : « … UTC ».
fn absolute(t: i64, offset: Option<i64>) -> String {
    let (y, m, d, h, min) = civil(t + offset.unwrap_or(0));
    let utc = if offset.is_some() { "" } else { " UTC" };
    format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}{utc}")
}

/// Année, mois, jour, heure et minute de l'instant `local` (secondes Unix déjà décalées à l'heure
/// voulue).
pub(crate) fn civil(local: i64) -> (i64, i64, i64, i64, i64) {
    let (days, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // Jours civils depuis 1970-01-01 (algorithme de H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, secs / 3_600, secs % 3_600 / 60)
}

/// `absolute` en heure locale du système.
fn local(t: i64) -> String {
    absolute(t, nyris_runtime::clock::utc_offset(t))
}

/// Ce que la vue montre faute de lignes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    /// Infos pas encore reçues : squelette.
    Loading,
    Ready,
    /// `unknown_method` : démon d'avant le graphe.
    OldDaemon,
    /// Refus à l'ouverture : son texte, « Réessayer ».
    Failed(String),
}

/// Bouton d'un état sans lignes : identifiant (et sélecteur), libellé, geste.
type NoticeButton = (
    &'static str,
    &'static str,
    Box<dyn Fn(&mut Window, &mut App)>,
);

/// Poignée de la largeur de la colonne du graphe.
struct ResizeGraph;

pub(crate) struct GraphView {
    leaf: String,
    doc: Entity<SpaceDoc>,
    /// Espace du document qui porte la feuille (`workspace`).
    pub(crate) space: String,
    filter: v1::GraphFilter,
    pub(crate) info: Option<v1::GraphInfo>,
    pub(crate) cache: RowCache,
    scroll: UniformListScrollHandle,
    /// Sha de la ligne choisie, écrit dans la feuille (`selected`).
    pub(crate) selected: Option<Vec<u8>>,
    /// Indice de la ligne choisie (la ligne peut ne pas être encore lue).
    cursor: Option<usize>,
    pub(crate) visible: Range<usize>,
    /// Sha de la ligne du haut à la dernière image où elle était lue (ancre d'un échange).
    top: Option<Vec<u8>>,
    pub(crate) state: State,
    /// Ouverture en vol ; `again` : une autre demandée pendant.
    opening: bool,
    again: bool,
    pub(crate) focus: FocusHandle,
    /// Barre d'outils : recherche, filtres.
    pub(crate) bar: toolbar::Bar,
    /// Volet du détail du commit choisi.
    pub(crate) detail: detail::Detail,
    /// Décalage horizontal (px à 100 %) de la colonne du graphe au-delà de `MAX_LANES` couloirs.
    lane_offset: f32,
    /// Largeur choisie de la colonne du graphe (px à 100 %).
    graph_w: Option<f32>,
    /// Réouverture refusée alors que des lignes sont là (graphe expiré, bail non renouvelé) : son
    /// texte, dit au-dessus d'elles avec « Réessayer ».
    pub(crate) reopen_error: Option<String>,
    /// Espace de la dernière action lancée depuis cette vue : ⌘Z y annule (sinon dans `space`).
    pub(crate) last_space: Option<String>,
    /// Nœud de la ligne choisie : Maj-F10 y ouvre le menu, sous elle.
    row_focus: FocusHandle,
    /// Liste des fichiers du détail : un arrêt de Tab, ↑/↓ et Entrée (`GraphFiles`).
    pub(crate) files_focus: FocusHandle,
    /// Point de l'appui sur une étiquette de branche : l'origine de son glisser.
    pressed: crate::tab_drag::Pressed,
    /// Menu ouvert par un dépôt de branche, et le rang du dernier.
    pub(crate) drop: Option<drag::DropMenu>,
    drop_seq: u64,
    /// PR ouvertes du dépôt (cache du démon) : pastilles des branches de tête, « Ouvrir la PR ».
    pub(crate) reviews: labels::Reviews,
    /// Hébergeur dont `reviews` a été lu (projet, fournisseur, hôte, dépôt, distant).
    reviews_of: Option<[String; 5]>,
    /// `GitChanged{review}` de l'emplacement, ou reconnexion : relire au prochain rendu.
    reviews_stale: bool,
    _reviews: Task<()>,
    /// Lignes bâties par la liste (tests : seules les visibles le sont).
    #[cfg(test)]
    pub(crate) built: usize,
    /// Écritures de `selected` faites dans la feuille (tests).
    #[cfg(test)]
    pub(crate) writes: usize,
    /// Écriture de `selected` en attente (`write_selected`).
    write: Task<()>,
    _lease: Task<()>,
    _subs: Vec<Subscription>,
}

impl GraphView {
    pub(crate) fn new(
        leaf: String,
        extra: &Map<String, Value>,
        doc: Entity<SpaceDoc>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subs = vec![cx.observe(&doc, |v, doc, cx| {
            if v.state == State::Loading && doc.read(cx).conn.is_some() {
                v.open(cx);
            }
        })];
        if let Some(link) = Link::global(cx) {
            subs.push(cx.subscribe(&link, |v, _, e: &LinkEvent, cx| v.link_event(e, cx)));
        }
        let lease = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LEASE_RENEW).await;
                if this.update(cx, |v, cx| v.open(cx)).is_err() {
                    break;
                }
            }
        });
        let mut view = GraphView {
            leaf,
            doc,
            space: (extra.get("workspace").and_then(Value::as_str))
                .unwrap_or_default()
                .to_owned(),
            filter: filter_from(extra),
            info: None,
            cache: RowCache::default(),
            scroll: UniformListScrollHandle::new(),
            selected: extra
                .get("selected")
                .and_then(Value::as_str)
                .and_then(unhex),
            cursor: None,
            visible: 0..0,
            top: None,
            state: State::Loading,
            opening: false,
            again: false,
            focus: cx.focus_handle(),
            bar: toolbar::Bar::new(window, cx),
            detail: detail::Detail::default(),
            lane_offset: 0.,
            graph_w: None,
            reopen_error: None,
            last_space: None,
            row_focus: cx.focus_handle(),
            files_focus: cx.focus_handle().tab_stop(true),
            pressed: Default::default(),
            drop: None,
            drop_seq: 0,
            reviews: Default::default(),
            reviews_of: None,
            reviews_stale: false,
            _reviews: Task::ready(()),
            #[cfg(test)]
            built: 0,
            #[cfg(test)]
            writes: 0,
            write: Task::ready(()),
            _lease: lease,
            _subs: subs,
        };
        view.open(cx);
        view
    }

    /// `GitGraphOpen` (infos à jour, bail renouvelé) ; une autre en vol : refaite après elle.
    fn open(&mut self, cx: &mut Context<Self>) {
        if self.opening {
            self.again = true;
            return;
        }
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return;
        };
        self.opening = true;
        let req = v1::GitGraphOpen {
            workspace_id: self.space.clone(),
            filter: Some(self.filter.clone()),
        };
        let task = crate::sidebar::call(cx, async move { conn.git_graph_open(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| v.opened(got, cx)).ok();
        })
        .detach();
    }

    fn opened(&mut self, got: Result<v1::GraphInfo, ClientError>, cx: &mut Context<Self>) {
        self.opening = false;
        match got {
            Ok(info) => {
                let same = (self.info.as_ref()).is_some_and(|i| i.graph_id == info.graph_id);
                // Autre graphe (filtre) ou génération plus récente : indices d'avant caducs.
                let swapped =
                    (self.info.as_ref()).is_none_or(|i| !same || info.generation > i.generation);
                if !same || info.generation > self.cache.generation() {
                    self.cache.renew(info.generation);
                }
                self.info = Some(info);
                self.state = State::Ready;
                self.reopen_error = None;
                if swapped {
                    self.cursor = None;
                    self.bar.forget();
                    self.anchor(cx);
                }
            }
            Err(ClientError::Daemon(e)) if e.code == "unknown_method" => {
                self.state = State::OldDaemon;
            }
            // Lignes déjà là : gardées, le refus dit au-dessus d'elles.
            Err(e) if self.info.is_some() => self.reopen_error = Some(error_text(&e)),
            Err(e) => self.state = State::Failed(error_text(&e)),
        }
        if std::mem::take(&mut self.again) {
            self.open(cx);
        }
        cx.notify();
    }

    fn link_event(&mut self, e: &LinkEvent, cx: &mut Context<Self>) {
        match e {
            LinkEvent::Event(v1::Event {
                kind: Some(v1::event::Kind::GitChanged(c)),
                ..
            }) if c.kinds.iter().any(|k| k == "graph")
                && self.checkout(cx).is_some_and(|id| id == c.checkout_id) =>
            {
                self.open(cx)
            }
            // PR de l'emplacement changées (cadence, action) : relues au prochain rendu.
            LinkEvent::Event(v1::Event {
                kind: Some(v1::event::Kind::GitChanged(c)),
                ..
            }) if c.kinds.iter().any(|k| k == "review")
                && self.checkout(cx).is_some_and(|id| id == c.checkout_id) =>
            {
                self.reviews_stale = true;
                cx.notify();
            }
            LinkEvent::Connected { .. } => {
                self.reviews_stale = true;
                self.cache.unblock(None);
                // Lecture du détail restée sans démon : refaite.
                if self.detail.sha.is_some() {
                    self.read_detail_later(cx);
                }
                // Toujours rouvert (idempotent) : un démon relancé ne connaît plus `graph_id`.
                self.open(cx);
                cx.notify();
            }
            _ => {}
        }
    }

    /// PR ouvertes du dépôt, lues dans le cache du démon (`ForgeStatus { cached }` : ni détection ni
    /// réseau) quand l'hébergeur du projet change dans l'instantané, ou marquées à relire ; jamais par
    /// ligne. Démon sans `forge.v1`, aucun hébergeur ou emplacement à approuver : aucune.
    fn follow_reviews(&mut self, cx: &mut Context<Self>) {
        let forge = crate::review::forge_of(&self.space, cx)
            .filter(|(_, f)| f.state != "git_trust_required" && crate::review::supported(cx));
        let of = forge
            .as_ref()
            .map(|(p, f)| [&p[..], &f.provider, &f.host, &f.repo, &f.remote].map(str::to_owned));
        if of == self.reviews_of && !self.reviews_stale {
            return;
        }
        let Some((project, forge)) = forge else {
            self.reviews_of = None;
            self.reviews = Default::default();
            self._reviews = Task::ready(());
            return;
        };
        let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
            return;
        };
        self.reviews_of = of;
        self.reviews_stale = false;
        let task = crate::sidebar::call(cx, async move { conn.open_reviews(&project).await });
        let remote = forge.remote;
        self._reviews = cx.spawn(async move |this, cx| {
            // Refus (démon relancé…) : les pastilles d'avant restent ; relues après `REVIEWS_RETRY`.
            let Ok(open) = task.await else {
                cx.background_executor().timer(REVIEWS_RETRY).await;
                this.update(cx, |v, cx| {
                    v.reviews_stale = true;
                    cx.notify();
                })
                .ok();
                return;
            };
            this.update(cx, |v, cx| {
                v.reviews = labels::Reviews { remote, open };
                cx.notify();
            })
            .ok();
        });
    }

    /// Emplacement de l'espace de la vue, d'après le dernier instantané.
    fn checkout(&self, cx: &App) -> Option<String> {
        let link = Link::global(cx)?;
        let projects = link.read(cx).projects.read(cx);
        let snap = projects.snapshot()?;
        let ws = snap.workspaces.iter().find(|w| w.id == self.space)?;
        Some(ws.checkout_id.clone())
    }

    /// Page de `from` en échec : elle le dit, redemandée après un délai (ou un geste), jamais à
    /// chaque image.
    fn back_off(&mut self, from: u32, cx: &mut Context<Self>) {
        let delay = self.cache.fail(from);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |v, cx| {
                v.cache.unblock(Some(from));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// « Réessayer » d'une réouverture refusée : rouverte, les pages redemandées sans attendre.
    pub(crate) fn reopen_now(&mut self, cx: &mut Context<Self>) {
        self.reopen_error = None;
        self.cache.unblock(None);
        self.open(cx);
        cx.notify();
    }

    /// Lignes `visible` montrées : les pages manquantes autour demandées.
    fn fetch(&mut self, visible: Range<usize>, cx: &mut Context<Self>) {
        self.visible = visible.clone();
        // Cache d'une génération plus récente que les infos : le haut d'avant reste l'ancre.
        let current = (self.info.as_ref()).is_some_and(|i| i.generation == self.cache.generation());
        if let Some(r) = self.cache.get(visible.start as u32).filter(|_| current) {
            self.top = Some(r.sha.clone());
        }
        let (Some(info), Some(conn)) = (&self.info, self.doc.read(cx).conn.clone()) else {
            return;
        };
        for from in self.cache.wanted(visible, info.ready) {
            let (conn, id) = (conn.clone(), info.graph_id.clone());
            let task =
                crate::sidebar::call(
                    cx,
                    async move { conn.git_graph_rows(&id, from, PAGE).await },
                );
            cx.spawn(async move |this, cx| {
                let got = task.await;
                this.update(cx, |v, cx| v.paged(from, got, cx)).ok();
            })
            .detach();
        }
    }

    fn paged(
        &mut self,
        from: u32,
        got: Result<v1::GraphRows, ClientError>,
        cx: &mut Context<Self>,
    ) {
        let page = match got {
            Ok(page) => page,
            // Graphe expiré chez le démon : rouvert (un nouveau graphe oublie l'échec) ; la page attend
            // comme une autre, pour qu'une réouverture refusée ne boucle pas.
            Err(ClientError::Daemon(e)) if e.code == "not_found" => {
                self.back_off(from, cx);
                return self.open(cx);
            }
            Err(_) => return self.back_off(from, cx),
        };
        let Some(info) = self.info.as_mut().filter(|i| i.graph_id == page.graph_id) else {
            return self.cache.settle(from);
        };
        if page.generation == info.generation && page.ready >= info.ready {
            (info.ready, info.complete) = (page.ready, page.complete);
        }
        // Table des références (ou génération) plus récente que la nôtre : infos relues d'abord.
        let newer = page.generation > info.generation;
        let stale = page.refs_len as usize > info.refs.len() || newer;
        self.cache.insert(page);
        if newer {
            // Génération plus récente arrivée avant ses infos : l'indice choisi est celui d'avant ;
            // la ligne se retrouve par son sha (`current`), puis par l'ancrage d'`opened`.
            self.cursor = None;
        } else {
            self.sync_selected(cx);
        }
        if stale {
            self.open(cx);
        }
        cx.notify();
    }

    /// Ligne choisie arrivée dans le cache : son sha noté.
    fn sync_selected(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.cursor else {
            return;
        };
        let sha = self.cache.get(ix as u32).map(|r| r.sha.clone());
        if sha.is_some() && sha != self.selected {
            self.selected = sha;
            self.write_selected(cx);
        }
        // Aussi quand le sha est celui restauré de la feuille : le volet ne l'a pas encore lu.
        self.follow_detail(cx);
    }

    /// `selected` écrit dans la feuille après `SELECT_WRITE` sans autre choix : une touche
    /// maintenue n'écrit qu'une fois.
    fn write_selected(&mut self, cx: &mut Context<Self>) {
        self.write = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELECT_WRITE).await;
            this.update(cx, |v, cx| v.flush_selected(cx)).ok();
        });
    }

    /// `selected` (sha en hexadécimal) écrit dans la feuille.
    fn flush_selected(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.writes += 1;
        }
        let (leaf, sha) = (self.leaf.clone(), self.selected.as_deref().map(hex));
        self.doc.update(cx, |sd, cx| {
            sd.update(cx, |d| {
                let Some(tab) = d.tab_of(&leaf).map(str::to_owned) else {
                    return false;
                };
                let Some(t) = d.tab_mut(&tab) else {
                    return false;
                };
                let Some(mut extra) = t.tree.view_extra(&leaf).cloned() else {
                    return false;
                };
                match sha {
                    Some(sha) => extra.insert("selected".into(), Value::String(sha)),
                    None => extra.remove("selected"),
                };
                t.tree.set_view_extra(&leaf, extra)
            });
        });
    }

    /// Ligne `ix` choisie (bornée), amenée dans la vue.
    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(ix) = self.choose(ix, cx) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    /// Ligne `ix` choisie, bornée aux lignes prêtes : son indice, sans défilement.
    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<usize> {
        let ready = self.info.as_ref().map(|i| i.ready as usize)?;
        if ready == 0 {
            return None;
        }
        let ix = ix.min(ready - 1);
        self.cursor = Some(ix);
        self.sync_selected(cx);
        cx.notify();
        Some(ix)
    }

    /// Indice de la ligne choisie : le curseur, sinon celui du sha restauré s'il est lu.
    fn current(&self) -> Option<usize> {
        self.cursor.or_else(|| {
            let sha = self.selected.as_ref()?;
            self.cache.index_of(sha).map(|i| i as usize)
        })
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let ix = match self.current() {
            Some(ix) => ix.saturating_add_signed(delta),
            None => self.visible.start,
        };
        self.select(ix, cx);
    }

    fn page_len(&self) -> isize {
        self.visible.len().max(1) as isize
    }

    /// Entrées du menu de la ligne choisie (vide : aucune ligne lue choisie).
    pub(crate) fn menu_entries(&self, cx: &App) -> Vec<actions::Entry> {
        let Some(r) = self.current().and_then(|ix| self.cache.get(ix as u32)) else {
            return Vec::new();
        };
        let table = self.info.as_ref().map_or(&[][..], |i| &i.refs[..]);
        let refs: Vec<&v1::GraphRef> = (r.refs.iter())
            .filter_map(|&i| table.get(i as usize))
            .collect();
        actions::row_menu(
            &hex(&r.sha),
            &refs,
            &menu::exec_ctx(&self.space, cx),
            &self.reviews,
        )
    }

    /// Couloirs de la colonne du graphe (au moins un).
    fn lanes(&self) -> u32 {
        self.info.as_ref().map_or(1, |i| i.lanes.max(1))
    }

    /// Largeur de la colonne du graphe à 100 %.
    fn graph_width(&self) -> f32 {
        let lanes = self.lanes().min(MAX_LANES) as f32 * LANE_W;
        self.graph_w.unwrap_or(lanes)
    }

    fn render_row(&mut self, ix: usize, focused: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let theme = cx.theme();
        let z = ui_zoom(cx);
        let (fg, muted, bg) = (theme.foreground, theme.muted_foreground, theme.background);
        let chosen = self.current() == Some(ix);
        let focused = chosen && focused;
        let select_bg = if focused {
            theme.list_active
        } else {
            theme.accent
        };
        // Une option de la liste : lue par son libellé (posé plus bas), choisie, et suivie par le lecteur
        // d'écran tant que la vue garde le focus (jamais quand c'est la ligne qui l'a : Maj-F10).
        let row = h_flex()
            .id(("graph-row", ix))
            .role(Role::ListBoxOption)
            .aria_selected(chosen)
            .when(focused, |r| r.aria_active_descendant())
            .debug_selector(move || format!("graph-row-{ix}"))
            .h(scaled(ROW_H, cx))
            .w_full()
            .flex_none()
            .px(scaled(PAD, cx))
            .gap(scaled(GAP, cx))
            .text_xs()
            .when(chosen, |r| r.bg(select_bg))
            .on_click(cx.listener(move |v, _, window, cx| {
                window.focus(&v.focus, cx);
                v.select(ix, cx);
            }))
            // Clic droit : la ligne choisie d'abord, le menu de la liste la lit.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, _, window, cx| {
                    window.focus(&v.focus, cx);
                    v.choose(ix, cx);
                }),
            );
        let width = scaled(self.graph_width(), cx);
        let column = div()
            .id(("graph-col", ix))
            .debug_selector(move || format!("graph-col-{ix}"))
            .flex_none()
            .w(width)
            .h_full()
            .relative();
        let note = |selector: &'static str, text: &'static str| {
            div()
                .debug_selector(move || format!("{selector}-{ix}"))
                .text_color(theme.muted_foreground)
                .child(text)
        };
        if self.cache.get(ix as u32).is_none() && self.cache.is_cut(ix as u32) {
            const CUT: &str = "Tronqué : page de plus de 4 Mio";
            return row
                .aria_label(CUT)
                .child(column)
                .child(note("graph-cut", CUT))
                .into_any_element();
        }
        if self.cache.get(ix as u32).is_none() && self.cache.failed(ix as u32) {
            // Un clic redemande la page sans attendre.
            const FAILED: &str = "Lecture impossible, nouvel essai bientôt";
            return row
                .aria_label(FAILED)
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.cache.unblock(Some(ix as u32));
                    cx.notify();
                }))
                .child(column)
                .child(note("graph-failed", FAILED))
                .into_any_element();
        }
        let Some(r) = self.cache.get(ix as u32) else {
            // Squelette : colonne vide, barre sur le sujet.
            return row
                .aria_label("Chargement du commit")
                .child(column)
                .child(
                    div()
                        .debug_selector(move || format!("graph-skeleton-{ix}"))
                        .h(scaled(8., cx))
                        .w(scaled(220., cx))
                        .rounded_sm()
                        .bg(theme.muted),
                )
                .into_any_element();
        };
        let info = self.info.as_ref();
        let table = info.map_or(&[][..], |i| &i.refs[..]);
        let tokens = nyris_ui::tokens(cx);
        let painter = Painter {
            shapes: row_shapes(r),
            offset: if self.lanes() > MAX_LANES {
                self.lane_offset
            } else {
                0.
            },
            z,
            lanes: tokens.graph_lanes,
            head: is_here(r, table, &self.space).then_some(tokens.graph_head),
            bg,
        };
        let column = column
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                let max = v.lanes().saturating_sub(MAX_LANES) as f32 * LANE_W;
                let dx = f32::from(e.delta.pixel_delta(px(ROW_H)).x) / ui_zoom(cx);
                if max > 0. && dx != 0. {
                    v.lane_offset = (v.lane_offset - dx).clamp(0., max);
                    cx.notify();
                }
            }))
            .child(canvas(|_, _, _| {}, move |b, (), w, cx| painter.paint(b, w, cx)).size_full())
            .child(
                div()
                    .id(("graph-resize", ix))
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(scaled(4., cx))
                    .cursor_col_resize()
                    .on_drag(ResizeGraph, |_, _, _, cx| cx.new(|_| EmptyView)),
            );
        let (shown, hidden) =
            labels::labels(&r.refs, table, &self.space, &self.reviews, labels::MAX);
        // Lu avec la ligne : « PR #412 » de chaque étiquette montrée.
        let prs: Vec<String> = (shown.iter())
            .filter_map(|l| l.review.as_ref())
            .map(|p| {
                format!(
                    "{} {}",
                    crate::review::kind(&p.provider),
                    crate::review::number(p)
                )
            })
            .collect();
        // Cible d'un dépôt sur la ligne : sa première branche locale (montrée ou repliée).
        let first_local = (r.refs.iter())
            .filter_map(|&i| table.get(i as usize))
            .find(|g| g.kind() == v1::GraphRefKind::Local)
            .map(|g| g.name.clone());
        let row_sha = r.sha.clone();
        let wash = theme.drop_target;
        let chips = h_flex()
            .flex_none()
            .max_w(scaled(LABELS_MAX_W, cx))
            .overflow_hidden()
            .gap(scaled(4., cx))
            .children(shown.into_iter().enumerate().map(|(k, l)| {
                let chip = div()
                    .id(("graph-label", k))
                    .debug_selector(move || format!("graph-label-{ix}-{k}"))
                    .flex_none()
                    .px(scaled(4., cx))
                    .rounded_sm()
                    .border_1()
                    .border_color(theme.border)
                    .text_color(fg)
                    .when(l.bold, |d| d.font_weight(FontWeight::BOLD))
                    .child(format!("{} {}", l.icon, l.text))
                    .when_some(l.review.as_ref(), |chip, p| {
                        chip.flex()
                            .items_center()
                            .gap(scaled(4., cx))
                            .child(pr_badge(ix, k, p, cx))
                    });
                let Some(full) = l.branch else {
                    return chip;
                };
                // Branche locale : glissable, et cible d'un dépôt (lavis neutre ; le trait ambre est
                // celui de la ligne).
                let pressed = self.pressed.clone();
                let dragged = drag::DraggedBranch {
                    full: full.clone(),
                    sha: row_sha.clone(),
                    origin: pressed.clone(),
                };
                let (own, onto) = (row_sha.clone(), row_sha.clone());
                chip.capture_any_mouse_down(move |e, _, _| {
                    if e.button == MouseButton::Left {
                        crate::tab_drag::press_pane(&pressed, e.position);
                    }
                })
                .on_drag(dragged, |d, _, _, cx| drag::preview(d, cx))
                .drag_over::<drag::DraggedBranch>(move |style, d, window, _| {
                    if d.sha != own && d.started(window.mouse_position()) {
                        style.bg(wash)
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(
                    move |v, d: &drag::DraggedBranch, window, cx| {
                        v.dropped(d, onto.clone(), Some(full.clone()), window, cx)
                    },
                ))
            }))
            .when(hidden > 0, |c| {
                c.child(div().text_color(muted).child(format!("+{hidden}")))
            });
        let now = crate::source_control::banners::now_ms() / 1000;
        let mut spoken = labels::row_label(r, table, now);
        if !prs.is_empty() {
            spoken = format!("{spoken}, {}", prs.join(", "));
        }
        let tip: SharedString = local(r.time).into();
        let sha = hex(&r.sha);
        // Trait de dépôt ambre sous la ligne visée, jamais sous la sienne.
        let (ring, line) = (theme.ring, scaled(2., cx));
        let own = row_sha.clone();
        let row = row
            .aria_label(spoken)
            .drag_over::<drag::DraggedBranch>(move |style, d, window, _| {
                if d.sha != own && d.started(window.mouse_position()) {
                    style.border_b(line).border_color(ring)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |v, d: &drag::DraggedBranch, window, cx| {
                v.dropped(d, row_sha.clone(), first_local.clone(), window, cx)
            }))
            .child(column)
            .child(chips)
            .child(
                div()
                    .debug_selector(move || format!("graph-subject-{ix}"))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(fg)
                    .child(r.subject.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .w(scaled(AUTHOR_W, cx))
                    .truncate()
                    .text_color(muted)
                    .child(r.author.clone()),
            )
            .child(
                div()
                    .id(("graph-date", ix))
                    .flex_none()
                    .w(scaled(DATE_W, cx))
                    .truncate()
                    .text_color(muted)
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .child(relative(now, r.time)),
            )
            .child(
                div()
                    .flex_none()
                    .w(scaled(SHA_W, cx))
                    .font_family("monospace")
                    .text_color(muted)
                    .child(sha[..sha.len().min(7)].to_owned()),
            );
        if chosen {
            // Nœud de répartition de la ligne choisie : Maj-F10 y ouvre le menu, sous elle.
            row.track_focus(&self.row_focus)
                .context_menu(menu::builder(cx.entity().downgrade()))
                .into_any_element()
        } else {
            row.into_any_element()
        }
    }

    /// Texte centré, avec un bouton.
    fn notice(
        &self,
        text: String,
        button: Option<NoticeButton>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(scaled(12., cx))
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().debug_selector(|| "graph-notice".into()).child(text))
            .children(button.map(|(id, label, run)| {
                Button::new(id)
                    .label(label)
                    .debug_selector(move || id.into())
                    .on_click(move |_, window, cx| run(window, cx))
            }))
            .into_any_element()
    }
}

/// Pastille « #412 » (« !45 ») de la PR `p` sur l'étiquette `k` de la ligne `ix` : neutre (l'ambre reste au
/// focus), son titre d'hébergeur échappé et coupé en infobulle.
fn pr_badge(ix: usize, k: usize, p: &v1::ReviewSummary, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let tip: SharedString = format!(
        "{} {} — {}",
        crate::review::number(p),
        crate::review::one_line(&p.title, 120),
        crate::review::state_word(&p.state)
    )
    .into();
    let sel = format!("graph-pr-{ix}-{k}");
    h_flex()
        .id(SharedString::from(sel.clone()))
        .debug_selector(move || sel)
        .flex_none()
        .h(scaled(PR_BADGE_H, cx))
        .px(scaled(3., cx))
        .rounded_sm()
        .bg(theme.muted)
        .text_color(theme.muted_foreground)
        .child(crate::review::number(p))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_reviews(cx);
        // Sa place (`ViewSlot`) prend le focus à l'activation de l'onglet : la liste le reprend, pour
        // que ses touches (contexte `Graph`) l'atteignent ; ⌘W de la place reste sur le chemin.
        let slot_focused = window
            .focused(cx)
            .is_some_and(|f| f != self.focus && f.contains(&self.focus, window));
        if slot_focused {
            cx.defer_in(window, |v, window, cx| window.focus(&v.focus, cx));
        }
        let weak = cx.entity().downgrade();
        let retry = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |v, cx| {
                v.state = State::Loading;
                v.open(cx);
            })
            .ok();
        };
        let body = match (&self.state, &self.info) {
            (State::OldDaemon, _) => self.notice(
                OLD_DAEMON.into(),
                Some((
                    "graph-restart-daemon",
                    "Redémarrer le démon",
                    Box::new(|_, cx| {
                        if let Some(link) = Link::global(cx) {
                            link.update(cx, |l, cx| l.restart_daemon(cx));
                        }
                    }),
                )),
                cx,
            ),
            (_, Some(info)) if info.ready == 0 && info.complete => match info.error.clone() {
                Some(e) => self.notice(
                    error_text(&ClientError::Daemon(e)),
                    Some(("graph-retry", "Réessayer", Box::new(retry))),
                    cx,
                ),
                None => self.notice("Aucun commit".into(), None, cx),
            },
            (State::Failed(text), None) => self.notice(
                text.clone(),
                Some(("graph-retry", "Réessayer", Box::new(retry))),
                cx,
            ),
            (_, info) => {
                // Flux pas encore à sa première ligne : squelette, jamais un écran vide.
                let count = match info {
                    Some(i) if i.ready > 0 => i.ready as usize,
                    _ => SKELETON_ROWS,
                };
                let list = uniform_list(
                    "graph-rows",
                    count,
                    cx.processor(|v, range: Range<usize>, window, cx| {
                        v.fetch(range.clone(), cx);
                        let focused = v.focus.is_focused(window);
                        (range.map(|ix| v.render_row(ix, focused, cx))).collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full();
                // La liste lue « Graphe git, N commits » ; la colonne des couloirs, peinte, sans rôle.
                let spoken = match info {
                    Some(i) => format!(
                        "Graphe git, {} commit{}",
                        toolbar::grouped(i.ready),
                        if i.ready == 1 { "" } else { "s" }
                    ),
                    None => "Graphe git, chargement".into(),
                };
                div()
                    .id("graph-listbox")
                    .role(Role::ListBox)
                    .aria_label(spoken)
                    .size_full()
                    .child(list)
                    .context_menu(menu::builder(cx.entity().downgrade()))
                    .into_any_element()
            }
        };
        let z = ui_zoom(cx);
        let toolbar = self.render_toolbar(cx);
        let authors = self.render_authors(cx);
        let banners = self.render_banners(cx);
        // Nœud du focus de la vue (un élément focalisé sans rôle n'a pas de nœud) : la ligne choisie y
        // est le descendant actif.
        v_flex()
            .id("graph")
            .role(Role::Group)
            .aria_label("Graphe git")
            .key_context("Graph")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .on_action(cx.listener(|v, _: &toolbar::GraphFind, window, cx| {
                let input = v.bar.input.clone();
                window.focus(&input.focus_handle(cx), cx);
                input.update(cx, |s, cx| s.select_all(window, cx));
            }))
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step(1, cx)))
            // ⌘Z : dans l'espace de la dernière action lancée d'ici, sinon dans celui du graphe.
            .on_action(cx.listener(|v, _: &crate::commands::GitUndo, window, cx| {
                let space = v.last_space.clone().unwrap_or_else(|| v.space.clone());
                crate::source_control::undo(&space, window, cx);
            }))
            .on_action(cx.listener(|v, _: &GraphRowMenu, window, cx| {
                if v.current().is_none() {
                } else if v.row_focus.is_rendered(window) {
                    v.row_focus.dispatch_action(&ShowContextMenu, window, cx);
                } else {
                    window.dispatch_action(Box::new(ShowContextMenu), cx);
                }
            }))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step(-1, cx)))
            .on_action(cx.listener(|v, _: &SelectPageDown, _, cx| v.step(v.page_len(), cx)))
            .on_action(cx.listener(|v, _: &SelectPageUp, _, cx| v.step(-v.page_len(), cx)))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.select(0, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.select(usize::MAX, cx)))
            .on_drag_move(
                cx.listener(move |v, e: &DragMoveEvent<ResizeGraph>, _, cx| {
                    let x = f32::from(e.event.position.x - e.bounds.left()) / z - PAD;
                    v.graph_w = Some(x.clamp(LANE_W, MAX_LANES as f32 * LANE_W * 2.));
                    cx.notify();
                }),
            )
            .child(toolbar)
            .children(authors)
            .children(banners)
            .child(self.render_split(body, cx))
            .children(self.render_drop())
    }
}

#[cfg(test)]
mod tests;
