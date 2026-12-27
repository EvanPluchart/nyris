//! Page de PR (vue `review`, spec J5 §5.14) : feuille `{"view": "review", "project", "provider", "host",
//! "repo", "number", "pr_title"}`, trois onglets internes, « Conversation » (`conversation`),
//! « Vérifications » (le panneau « Revue » en grand) et « Fichiers » (un `DiffTab` combiné, source `RANGE`
//! symétrique `base_ref...head_ref`, dans l'espace principal du projet ; fils en annotations).
//!
//! Lue par `project_id` + `number`, jamais par un espace : celui-ci peut changer de PR. Une ouverture par
//! geste (« Ouvrir la page ») la lit ; un onglet restauré au lancement n'en est pas un : rien n'est lu (ni
//! récupéré) avant « Charger la PR ». Les actions ne s'offrent que si un espace du projet porte cette PR :
//! le démon refuse les autres.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;
use serde_json::{Map, Value, json};

use super::conversation::{Convo, FILES_MOVED, HEAD_MOVED, Prepared};
use super::{error_text, one_line, open_url, state_glyph, state_word};
use crate::daemon_link::{Link, LinkEvent};
use crate::diff::DiffTab;
use crate::diff::model::DiffSpec;
use crate::diff::notes::PrLink;
use crate::source_control::toast;
use crate::space_doc::SpaceDoc;

/// `pr_title` gardé dans la feuille au plus (caractères).
const TITLE_MAX: usize = 256;
/// Hors ligne : rien de lu.
const OFFLINE: &str = "Hors ligne : la PR sera lue à la reconnexion";

/// Ce que nomme la feuille d'une page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaf {
    pub(crate) project: String,
    pub(crate) provider: String,
    pub(crate) host: String,
    pub(crate) repo: String,
    pub(crate) number: u32,
    pub(crate) pr_title: String,
}

impl Leaf {
    /// « #412 » (GitHub) ou « !45 » (GitLab).
    pub(crate) fn label(&self) -> String {
        let sign = if self.provider == "gitlab" { '!' } else { '#' };
        format!("{sign}{}", self.number)
    }
}

/// La feuille lue dans ses clés ; `None` sans numéro.
pub(crate) fn leaf_of(extra: &Map<String, Value>) -> Option<Leaf> {
    let text = |k: &str| {
        extra
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let number = extra.get("number")?.as_u64()?;
    let number = u32::try_from(number).ok().filter(|n| *n > 0)?;
    Some(Leaf {
        project: text("project"),
        provider: text("provider"),
        host: text("host"),
        repo: text("repo"),
        number,
        pr_title: text("pr_title"),
    })
}

/// Titre de l'onglet : « #412 Titre » (« !45 Titre »), titre échappé et coupé à 80 caractères ; « #412 »
/// sans titre.
pub(crate) fn title(extra: &Map<String, Value>) -> Option<String> {
    let leaf = leaf_of(extra)?;
    Some(match leaf.pr_title.trim().is_empty() {
        true => leaf.label(),
        false => format!("{} {}", leaf.label(), one_line(&leaf.pr_title, 80)),
    })
}

fn capped_title(title: &str) -> String {
    title.chars().take(TITLE_MAX).collect()
}

/// Ouvertures par geste en attente de leur page : (projet, numéro).
#[derive(Default)]
struct Gestures(HashSet<(String, u32)>);

impl gpui::Global for Gestures {}

/// « Ouvrir la page » : la page de la PR `number` du projet `project` (hébergeur `forge`) dans le
/// document de l'espace `space`, lue (geste) ; une page déjà ouverte pour elle est activée et relue.
pub(crate) fn open_page(
    space: &str,
    project: &str,
    forge: &v1::ForgeRef,
    number: u32,
    pr_title: &str,
    cx: &mut App,
) {
    cx.default_global::<Gestures>()
        .0
        .insert((project.to_owned(), number));
    let mut extra = Map::new();
    extra.insert("project".into(), json!(project));
    extra.insert("provider".into(), json!(forge.provider));
    extra.insert("host".into(), json!(forge.host));
    extra.insert("repo".into(), json!(forge.repo));
    extra.insert("number".into(), json!(number));
    extra.insert("pr_title".into(), json!(capped_title(pr_title)));
    let same = |e: &Map<String, Value>| {
        leaf_of(e).is_some_and(|l| l.project == project && l.number == number)
    };
    if crate::diff::open_view(space, "review", extra, same, cx) == crate::diff::Opened::Full {
        let text = "200 onglets au plus";
        toast(Notification::warning(text), text, cx);
    }
}

/// Hébergeur du projet `project` dans l'instantané.
pub(crate) fn project_forge(project: &str, cx: &App) -> Option<v1::ForgeRef> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let snap = projects.snapshot()?;
    snap.projects
        .iter()
        .find(|p| p.id == project)?
        .forge
        .clone()
}

/// Espaces vivants du projet `project`.
/// `checkout` est un emplacement du projet `project` (instantané de la liaison).
fn holds_checkout(project: &str, checkout: &str, cx: &App) -> bool {
    let Some(link) = Link::global(cx) else {
        return false;
    };
    let projects = link.read(cx).projects.read(cx);
    projects.snapshot().is_some_and(|s| {
        (s.projects.iter()).any(|p| p.id == project && p.checkouts.iter().any(|c| c.id == checkout))
    })
}

fn spaces_of(project: &str, cx: &App) -> Vec<v1::Workspace> {
    let Some(link) = Link::global(cx) else {
        return Vec::new();
    };
    let projects = link.read(cx).projects.read(cx);
    let Some(snap) = projects.snapshot() else {
        return Vec::new();
    };
    snap.workspaces
        .iter()
        .filter(|w| w.project_id == project && w.gone_at.is_none())
        .cloned()
        .collect()
}

/// L'espace du projet dont la PR est `number` : celui des actions et des envois au terminal ; aucun :
/// page en lecture seule.
pub(crate) fn pr_space(project: &str, number: u32, cx: &App) -> Option<v1::Workspace> {
    spaces_of(project, cx)
        .into_iter()
        .find(|w| w.review.as_ref().is_some_and(|r| r.number == number))
}

/// Espace principal du projet (à défaut, le premier) : celui du diff de l'onglet « Fichiers ».
fn main_space(project: &str, cx: &App) -> Option<String> {
    let spaces = spaces_of(project, cx);
    let main = spaces.iter().find(|w| w.kind == "main").or(spaces.first());
    main.map(|w| w.id.clone())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PageTab {
    Conversation,
    Checks,
    Files,
}

impl PageTab {
    const ALL: [(PageTab, &'static str, &'static str); 3] = [
        (PageTab::Conversation, "conversation", "Conversation"),
        (PageTab::Checks, "checks", "Vérifications"),
        (PageTab::Files, "files", "Fichiers"),
    ];
}

pub(crate) struct ReviewPage {
    leaf_id: String,
    pub(crate) leaf: Leaf,
    doc: Entity<SpaceDoc>,
    pub(crate) tab: PageTab,
    /// Lue au moins une fois sur un geste : les événements peuvent la relire.
    pub(crate) loaded: bool,
    pub(crate) review: Option<Result<v1::Review, String>>,
    pub(crate) checks: Option<Result<v1::Checks, String>>,
    /// Textes Markdown préparés à la lecture, jamais à chaque image.
    pub(crate) prepared: Prepared,
    /// Onglet « Fichiers » : le diff, et ce qu'il montre (espace, sha de base, sha de tête).
    pub(crate) files: Option<((String, String, String), Entity<DiffTab>)>,
    _files_sub: Option<Subscription>,
    /// Tête, et (branche, sha vérifié) de la base, de la dernière lecture réussie : une lecture en échec
    /// ne les efface jamais.
    last_head: Option<String>,
    last_base: Option<(String, String)>,
    /// Tête ou base changée depuis une lecture précédente : la page le dit.
    moved: bool,
    /// (branche de base, sha de base, sha de tête) dont l'utilisateur a ouvert « Fichiers » (geste) : une
    /// PR reciblée vers une autre branche au même sha n'est pas celle vue.
    seen: Option<(String, String, String)>,
    pub(crate) convo: Convo,
    pub(crate) focus: FocusHandle,
    stale: bool,
    pub(crate) reads: usize,
    _read: Task<()>,
    _subs: Vec<Subscription>,
}

impl ReviewPage {
    pub(crate) fn new(
        leaf_id: String,
        extra: &Map<String, Value>,
        doc: Entity<SpaceDoc>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let leaf = leaf_of(extra).unwrap_or(Leaf {
            project: String::new(),
            provider: String::new(),
            host: String::new(),
            repo: String::new(),
            number: 0,
            pr_title: String::new(),
        });
        let subs = Link::global(cx)
            .map(|link| cx.subscribe(&link, Self::link_event))
            .into_iter()
            .collect();
        ReviewPage {
            leaf_id,
            leaf,
            doc,
            tab: PageTab::Conversation,
            loaded: false,
            review: None,
            checks: None,
            prepared: Prepared::default(),
            files: None,
            _files_sub: None,
            last_head: None,
            last_base: None,
            moved: false,
            seen: None,
            convo: Convo::new(window, cx),
            focus: cx.focus_handle(),
            stale: false,
            reads: 0,
            _read: Task::ready(()),
            _subs: subs,
        }
    }

    pub(crate) fn focus_target(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Le dépôt de la feuille est encore celui du projet (fournisseur, hôte, dépôt).
    fn same_repo(&self, cx: &App) -> Option<v1::ForgeRef> {
        let forge = project_forge(&self.leaf.project, cx)?;
        let l = &self.leaf;
        (forge.provider == l.provider
            && forge.host.eq_ignore_ascii_case(&l.host)
            && forge.repo.eq_ignore_ascii_case(&l.repo))
        .then_some(forge)
    }

    fn link_event(&mut self, _: Entity<Link>, e: &LinkEvent, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let changed = match e {
            LinkEvent::Connected { .. } => true,
            // Un `GitChanged` sans espace vient d'un emplacement (références de la PR, PR ouvertes du
            // dépôt) : seulement un emplacement de ce projet.
            LinkEvent::Event(v1::Event {
                kind: Some(v1::event::Kind::GitChanged(c)),
            }) => {
                let project = &self.leaf.project;
                c.kinds.iter().any(|k| k == "review" || k == "checks")
                    && match c.workspace_id.is_empty() {
                        true => holds_checkout(project, &c.checkout_id, cx),
                        false => spaces_of(project, cx)
                            .iter()
                            .any(|w| w.id == c.workspace_id),
                    }
            }
            _ => false,
        };
        if changed {
            self.stale = true;
            cx.notify();
        }
    }

    /// Relit la PR et ses vérifications sur un geste.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    /// Relit la PR et ses vérifications ; `refresh` : sur un événement, en lecture de fond (plancher du
    /// budget), et un refus garde la PR lue.
    fn read(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.stale = false;
        self.loaded = true;
        self.reads += 1;
        let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
            self.review.get_or_insert(Err(OFFLINE.into()));
            return cx.notify();
        };
        let (project, number) = (self.leaf.project.clone(), self.leaf.number);
        let get = v1::ReviewGet {
            workspace_id: String::new(),
            project_id: project.clone(),
            number,
            refresh,
        };
        let checks = v1::ChecksGet {
            project_id: project,
            number,
            refresh,
        };
        let task = crate::sidebar::call(cx, async move {
            let review = conn.review_get(get).await;
            let checks = conn.checks_get(checks).await;
            Ok::<_, nyris_runtime::client::ClientError>((review, checks))
        });
        self._read = cx.spawn(async move |this, cx| {
            let Ok((review, checks)) = task.await else {
                return;
            };
            this.update(cx, |p, cx| {
                p.take(review.map_err(|e| error_text(&e)), checks, refresh, cx)
            })
            .ok();
        });
        cx.notify();
    }

    fn take(
        &mut self,
        review: Result<v1::Review, String>,
        checks: Result<v1::Checks, nyris_runtime::client::ClientError>,
        refresh: bool,
        cx: &mut Context<Self>,
    ) {
        if let Ok(r) = &review {
            let head_moved = self.last_head.as_ref().is_some_and(|h| *h != r.head_sha);
            let base_moved = self.last_base.as_ref().is_some_and(|(b, sha)| {
                *b != r.base
                    || (!sha.is_empty() && !r.base_ref_sha.is_empty() && *sha != r.base_ref_sha)
            });
            // Ce que dit la dernière lecture : une relecture sans changement l'éteint (la page renvoie
            // alors à « Fichiers » tant que le diff n'est pas vu).
            self.moved = head_moved || base_moved;
            self.last_head = Some(r.head_sha.clone());
            let sha = match (&self.last_base, r.base_ref_sha.is_empty()) {
                (Some((_, old)), true) => old.clone(),
                _ => r.base_ref_sha.clone(),
            };
            self.last_base = Some((r.base.clone(), sha));
            let title = r.summary.as_ref().map_or("", |s| s.title.as_str());
            self.set_title(title, cx);
            self.prepared = Prepared::of(r);
            self.convo.loaded(r);
        }
        super::settle(&mut self.review, review, refresh);
        super::settle(
            &mut self.checks,
            checks.map_err(|e| error_text(&e)),
            refresh,
        );
        self.ensure_files(false, cx);
        cx.notify();
    }

    /// `pr_title` de la feuille mis au titre rendu (borné) ; jamais `title`, celui de l'utilisateur.
    fn set_title(&mut self, title: &str, cx: &mut Context<Self>) {
        let title = capped_title(title);
        if title.is_empty() || title == self.leaf.pr_title {
            return;
        }
        self.leaf.pr_title = title.clone();
        let leaf = self.leaf_id.clone();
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
                extra.insert("pr_title".into(), json!(title));
                t.tree.set_view_extra(&leaf, extra)
            });
        });
    }

    pub(crate) fn select(&mut self, tab: PageTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.ensure_files(true, cx);
        if let (PageTab::Files, Some(Ok(r))) = (tab, &self.review)
            && !r.base_ref_sha.is_empty()
            && !r.head_sha.is_empty()
        {
            self.seen = Some((r.base.clone(), r.base_ref_sha.clone(), r.head_sha.clone()));
        }
        cx.notify();
    }

    /// Onglet « Fichiers » montré, PR lue avec ses références : le diff `base_ref_sha...head_sha`, par
    /// shas immuables, dans l'espace principal du projet (refait si l'un d'eux change). Le lien du diff
    /// garde la tête de son diff (`PrLink.head`), jamais une tête relue depuis ; fils à jour. Hors d'un
    /// geste (`gesture` faux : une relecture), un diff ouvert n'est pas remplacé (un brouillon de
    /// commentaire de ligne y vit) : la page dit de rouvrir l'onglet.
    fn ensure_files(&mut self, gesture: bool, cx: &mut Context<Self>) {
        if self.tab != PageTab::Files {
            return;
        }
        let Some(Ok(r)) = &self.review else { return };
        // `head_ref` posé : la référence locale est à `head_sha` (le démon l'a vérifié).
        if r.head_ref.is_empty() || r.base_ref_sha.is_empty() || r.head_sha.is_empty() {
            return;
        }
        let Some(space) = main_space(&self.leaf.project, cx) else {
            return;
        };
        let key = (space.clone(), r.base_ref_sha.clone(), r.head_sha.clone());
        let replace = match &self.files {
            None => true,
            Some((k, _)) => gesture && *k != key,
        };
        if replace {
            let mut spec = DiffSpec::file(&space, v1::DiffSourceKind::DiffSourceRange, "");
            spec.path = None;
            spec.source.a = r.base_ref_sha.clone();
            spec.source.b = r.head_sha.clone();
            spec.source.symmetric = true;
            let extra = crate::diff::model::spec_to_extra(&spec);
            // Feuille propre au diff intégré : ses réglages ne s'écrivent pas dans celle de la page.
            let leaf = format!("{}-files", self.leaf_id);
            let doc = self.doc.clone();
            let diff = cx.new(|cx| DiffTab::new(leaf, &extra, doc, cx));
            // Diff chargé : « Approuver » et « Fusionner » se réévaluent (`approvable`).
            self._files_sub = Some(cx.observe(&diff, |_, _, cx| cx.notify()));
            self.files = Some((key, diff));
        }
        let Some(Ok(r)) = &self.review else { return };
        let head = self
            .files
            .as_ref()
            .map(|(k, _)| k.2.clone())
            .unwrap_or_default();
        let link = self.pr_link(r, head, cx);
        if let Some((_, diff)) = &self.files {
            diff.update(cx, |t, cx| {
                t.pr = Some(link);
                cx.notify();
            });
        }
    }

    /// Lien du diff montré : `head`, la tête de ce diff.
    fn pr_link(&self, r: &v1::Review, head: String, cx: &mut Context<Self>) -> PrLink {
        let this = cx.entity().downgrade();
        PrLink {
            project: self.leaf.project.clone(),
            number: self.leaf.number,
            head,
            threads: r.threads.clone(),
            writable: pr_space(&self.leaf.project, self.leaf.number, cx).is_some(),
            posted: Rc::new(move |cx| {
                this.update(cx, |p, cx| p.reload(cx)).ok();
            }),
        }
    }

    /// « Rafraîchir » : `ForgeRefresh` du projet, puis relue.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) {
            let req = v1::ForgeRefresh {
                workspace_id: String::new(),
                project_id: self.leaf.project.clone(),
            };
            crate::sidebar::call(cx, async move { conn.forge_refresh(req).await }).detach();
        }
        self.reload(cx);
    }

    /// « Approuver », « Fusionner » et « Fusion automatique » permis : base vérifiée par le démon
    /// (`base_ref_sha`), et l'utilisateur a ouvert « Fichiers » (geste) sur cette branche de base et ces
    /// shas de base et de tête, leur diff
    /// chargé. Un diff remplacé sous ses yeux ne compte pas ; sans base vérifiée, rien.
    pub(crate) fn approvable(&self, cx: &App) -> bool {
        let Some(Ok(r)) = &self.review else {
            return false;
        };
        let now = (r.base.clone(), r.base_ref_sha.clone(), r.head_sha.clone());
        !now.1.is_empty()
            && !now.2.is_empty()
            && self.seen.as_ref() == Some(&now)
            && self.files.as_ref().is_some_and(|((_, base, head), diff)| {
                (base, head) == (&now.1, &now.2) && diff.read(cx).combined.is_some()
            })
    }

    /// Tête ou base changée à la dernière lecture (réussie), son diff pas encore ouvert.
    pub(crate) fn moved(&self, cx: &App) -> bool {
        self.moved && matches!(self.review, Some(Ok(_))) && !self.approvable(cx)
    }

    /// Résumé montré : celui de la PR lue, sinon celui de la cadence (espace sur cette PR).
    pub(crate) fn summary(&self, cx: &App) -> Option<v1::ReviewSummary> {
        if let Some(Ok(r)) = &self.review {
            return r.summary.clone();
        }
        pr_space(&self.leaf.project, self.leaf.number, cx).and_then(|w| w.review)
    }
}

/// Ligne de texte discret, à sélecteur.
pub(crate) fn note(
    id: &'static str,
    text: impl Into<SharedString>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .py(scaled(8., cx))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for ReviewPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = (self.leaf.project.clone(), self.leaf.number);
        let gesture = cx
            .try_global::<Gestures>()
            .is_some_and(|g| g.0.contains(&key));
        let forge = self.same_repo(cx);
        if gesture && forge.is_some() {
            cx.default_global::<Gestures>().0.remove(&key);
            self.reload(cx);
        } else if self.stale && forge.is_some() {
            self.read(true, cx);
        }
        if let Some(ask) = self.convo.retry_ready(&self.review) {
            cx.defer_in(window, move |p, window, cx| p.ask(ask, window, cx));
        }
        let root = v_flex()
            .id("review-page")
            .debug_selector(|| "review-page".into())
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .px(scaled(12., cx))
            .text_sm();
        let root = root.child(self.header(cx));
        let Some(forge) = forge else {
            return root.child(note(
                "review-page-moved",
                "Ce projet ne pointe plus vers ce dépôt : la page ne peut pas être lue",
                cx,
            ));
        };
        if forge.state == "git_trust_required" {
            let space = main_space(&self.leaf.project, cx).unwrap_or_default();
            return root
                .child(note(
                    "review-page-trust",
                    "Ce dépôt lance des commandes : approuvez-le d'abord pour voir ses PR",
                    cx,
                ))
                .child(
                    Button::new("review-page-trust-open")
                        .debug_selector(|| "review-page-trust-open".into())
                        .label("Voir")
                        .xsmall()
                        .on_click(move |_, window, cx| {
                            crate::source_control::trust_dialog::open(&space, None, window, cx)
                        }),
                );
        }
        if !self.loaded {
            return root.child(
                v_flex()
                    .gap(scaled(6., cx))
                    .child(note(
                        "review-page-idle",
                        "Page restaurée : rien n'est lu avant votre demande",
                        cx,
                    ))
                    .child(
                        Button::new("review-load")
                            .debug_selector(|| "review-load".into())
                            .label("Charger la PR")
                            .primary()
                            .xsmall()
                            .on_click(cx.listener(|p, _, _, cx| p.reload(cx))),
                    ),
            );
        }
        let tabs = self.tabs(cx);
        let moved = self.moved(cx).then(|| {
            div()
                .id("review-head-moved")
                .debug_selector(|| "review-head-moved".into())
                .py(scaled(4., cx))
                .text_sm()
                .text_color(cx.theme().warning)
                .child(match self.tab {
                    PageTab::Files => FILES_MOVED,
                    _ => HEAD_MOVED,
                })
        });
        let body = match self.tab {
            PageTab::Conversation => self.conversation(window, cx),
            PageTab::Checks => self.checks_tab(cx),
            PageTab::Files => self.files_tab(cx),
        };
        root.child(tabs).children(moved).child(
            div()
                .id("review-page-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
    }
}

impl ReviewPage {
    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = self.summary(cx);
        let title = match summary.as_ref().filter(|s| !s.title.is_empty()) {
            Some(s) => format!("{} {}", self.leaf.label(), one_line(&s.title, 120)),
            None if self.leaf.pr_title.is_empty() => self.leaf.label(),
            None => format!(
                "{} {}",
                self.leaf.label(),
                one_line(&self.leaf.pr_title, 120)
            ),
        };
        let review = match &self.review {
            Some(Ok(r)) => Some(r),
            _ => None,
        };
        let state = summary
            .as_ref()
            .map(|s| format!("{} {}", state_glyph(&s.state), state_word(&s.state)));
        let branches =
            review.map(|r| format!("{} ← {}", one_line(&r.base, 40), one_line(&r.head, 40)));
        let url = summary.as_ref().map(|s| s.url.clone()).unwrap_or_default();
        let host = self.leaf.host.clone();
        v_flex()
            .pt(scaled(8., cx))
            .gap(scaled(4., cx))
            .child(
                div()
                    .id("review-page-title")
                    .debug_selector(|| "review-page-title".into())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                h_flex()
                    .gap(scaled(8., cx))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .children(state)
                    .children(branches)
                    .when(review.is_some_and(|r| r.truncated), |row| {
                        row.child("Listes coupées : la suite est sur l'hébergeur")
                    }),
            )
            .child(
                h_flex()
                    .gap(scaled(6., cx))
                    .when(!url.is_empty(), |row| {
                        row.child(
                            Button::new("review-page-browser")
                                .debug_selector(|| "review-page-browser".into())
                                .label("Ouvrir dans le navigateur")
                                .xsmall()
                                .on_click(move |_, _, cx| {
                                    if !open_url(&url, &host, cx) {
                                        let text =
                                            "Adresse hors de l'hébergeur du projet : rien ouvert";
                                        toast(Notification::warning(text), text, cx);
                                    }
                                }),
                        )
                    })
                    .when(self.loaded, |row| {
                        row.child(
                            Button::new("review-page-refresh")
                                .debug_selector(|| "review-page-refresh".into())
                                .label("Rafraîchir")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(|p, _, _, cx| p.refresh(cx))),
                        )
                    }),
            )
    }

    fn tabs(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let mut row = h_flex()
            .id("review-page-tabs")
            .role(gpui::Role::TabList)
            .aria_label("Onglets de la PR")
            .py(scaled(6., cx))
            .gap(scaled(4., cx))
            .border_b_1()
            .border_color(cx.theme().border);
        for (tab, key, label) in PageTab::ALL {
            let sel = format!("review-tab-{key}");
            row = row.child(
                Button::new(SharedString::from(sel.clone()))
                    .debug_selector(move || sel.clone())
                    .label(label)
                    .ghost()
                    .xsmall()
                    .selected(self.tab == tab)
                    .on_click(cx.listener(move |p, _, _, cx| p.select(tab, cx))),
            );
        }
        row.into_any_element()
    }

    fn checks_tab(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(summary) = self.summary(cx) else {
            return note("review-page-reading", "Lecture…", cx).into_any_element();
        };
        let space = pr_space(&self.leaf.project, self.leaf.number, cx).map(|w| w.id);
        let this = cx.entity().downgrade();
        let done: super::panel::Done = Rc::new(move |cx| {
            this.update(cx, |p, cx| p.reload(cx)).ok();
        });
        super::panel::checks_list(
            &self.leaf.project,
            space.as_deref(),
            self.checks.as_ref(),
            &summary,
            done,
            cx,
        )
        .into_any_element()
    }

    fn files_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let text = match &self.review {
            None => "Lecture…",
            Some(Err(_)) => "PR illisible : voir « Conversation »",
            Some(Ok(r)) if r.base_unverified => {
                return note(
                    "review-base-unverified",
                    super::conversation::BASE_UNVERIFIED,
                    cx,
                )
                .into_any_element();
            }
            Some(Ok(r)) if r.head_ref.is_empty() || r.base_ref_sha.is_empty() => {
                "Récupération des références de la PR…"
            }
            Some(Ok(_)) if main_space(&self.leaf.project, cx).is_none() => {
                "Aucun espace de ce projet pour montrer le diff"
            }
            Some(Ok(_)) => match &self.files {
                Some((_, diff)) => {
                    return div()
                        .id("review-page-files")
                        .debug_selector(|| "review-page-files".into())
                        .size_full()
                        .min_h(scaled(320., cx))
                        .child(diff.clone())
                        .into_any_element();
                }
                None => "Lecture…",
            },
        };
        note("review-page-files-note", text, cx).into_any_element()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, in_space, until};
    use crate::review::panel::tests::{HEAD, summary};
    use crate::review::tests::{FORGE_CAPS, set_forges};
    use crate::source_control::tests::set_snapshot;
    use crate::windows::tests::{Win, first, frame, launched, show, tabs_json};

    pub(crate) const LEAF: &str = r#"{"view":"review","id":"v-r","active":true,"project":"p-lab","provider":"github","host":"github.com","repo":"o/r","number":412,"pr_title":"Ajoute la détection"}"#;
    pub(crate) const BASE_REF: &str = "refs/nyris/pull/origin/412/base";
    pub(crate) const HEAD_REF: &str = "refs/nyris/pull/origin/412/head";

    /// Base résolue de `BASE_REF`, et une tête poussée après la première lecture.
    pub(crate) const BASE_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    pub(crate) const NEW_HEAD: &str = "cccccccccccccccccccccccccccccccccccccccc";

    pub(crate) struct P {
        pub(crate) fake: Fake,
        pub(crate) win: Win,
        /// Ce que rend `ReviewGet` (modifiable entre deux lectures).
        pub(crate) review: std::sync::Arc<std::sync::Mutex<v1::Review>>,
    }

    /// La PR #412 lue : corps, un commentaire, deux fils (l'un périmé), méthodes `merge` et `squash`,
    /// références récupérées.
    pub(crate) fn review(fork: bool) -> v1::Review {
        let comment = |author: &str, body: &str| v1::ReviewComment {
            id: format!("c-{author}"),
            author: author.into(),
            body: body.into(),
            ..Default::default()
        };
        v1::Review {
            summary: Some(summary(fork)),
            body: "Corps **gras** ![logo](https://evil.example/x.png)".into(),
            base: "main".into(),
            head: "feat".into(),
            head_sha: HEAD.into(),
            base_ref: BASE_REF.into(),
            base_ref_sha: BASE_SHA.into(),
            head_ref: HEAD_REF.into(),
            comments: vec![comment("bob", "Bien vu")],
            threads: vec![
                v1::ReviewThread {
                    id: "t1".into(),
                    path: "src/app.rs".into(),
                    line: 2,
                    side: "RIGHT".into(),
                    comments: vec![comment("ana", "remarque 1")],
                    ..Default::default()
                },
                v1::ReviewThread {
                    id: "t2".into(),
                    path: "src/app.rs".into(),
                    line: 9,
                    side: "RIGHT".into(),
                    outdated: true,
                    comments: vec![comment("ana", "vieille remarque")],
                    ..Default::default()
                },
            ],
            merge_methods: vec!["merge".into(), "squash".into()],
            mergeable: true,
            can_merge: true,
            author: "octo".into(),
            participants: vec!["ana".into(), "bob".into()],
            ..Default::default()
        }
    }

    /// Fenêtre sur `lab` (PR #412 en cours), document : terminal `l1` et la feuille `leaf` (active) ;
    /// `ReviewGet` rend `review` à chaque lecture.
    pub(crate) fn page_fake(cx: &mut TestAppContext, leaf: &str, review: v1::Review) -> P {
        page_fake_in(cx, leaf, review, true)
    }

    /// `page_fake` ; `on_pr` faux : aucun espace du projet sur la PR (page en lecture seule).
    pub(crate) fn page_fake_in(
        cx: &mut TestAppContext,
        leaf: &str,
        review: v1::Review,
        on_pr: bool,
    ) -> P {
        crate::source_control::TOASTS.with(|t| t.borrow_mut().clear());
        crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-v-r","tree":{leaf}}}],"active":"t-v-r"}}"#
        );
        let lab: &'static str = Box::leak(lab.into_boxed_str());
        let api: &'static str = Box::leak(tabs_json(&["a1"]).into_boxed_str());
        let fake = Fake::with(
            cx,
            &FORGE_CAPS,
            &[("ws:lab", lab), ("ws:api", api)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        set_forges(&fake, "ok", "ok");
        crate::diff::tests::trusted_lab(&fake, false);
        set_snapshot(&fake, |snap| {
            for w in &mut snap.workspaces {
                if w.id == "lab" && on_pr {
                    w.review = Some(summary(false));
                }
            }
        });
        let checks = v1::Checks {
            checks: vec![crate::review::panel::tests::check(
                "11", "test", "failure", "",
            )],
            head_sha: HEAD.into(),
            truncated: false,
        };
        // Diff de la PR : `src/app.rs`, renommé depuis `src/old.rs`, patch à deux blocs.
        let summary = v1::DiffSummary {
            files: vec![v1::DiffFileEntry {
                path: "src/app.rs".into(),
                old_path: "src/old.rs".into(),
                status: "R".into(),
                additions: 2,
                deletions: 1,
                ..Default::default()
            }],
            total: 1,
            ..Default::default()
        };
        let shared = std::sync::Arc::new(std::sync::Mutex::new(review));
        let answer = shared.clone();
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::ReviewGet(_) => Some(response::Result::Review(Box::new(
                answer.lock().unwrap().clone(),
            ))),
            Method::ChecksGet(_) => Some(response::Result::Checks(checks.clone())),
            Method::GitDiffList(_) => Some(response::Result::DiffSummary(summary.clone())),
            Method::GitDiffFile(_) => {
                Some(response::Result::DiffPatch(crate::diff::tests::text_patch()))
            }
            _ => None,
        }));
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        P {
            fake,
            win,
            review: shared,
        }
    }

    pub(crate) fn page(cx: &mut TestAppContext, p: &P) -> Entity<ReviewPage> {
        let area = p.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "page bâtie", |cx| {
            area.read_with(cx, |a, _| a.leaf_views.contains_key("v-r"))
        });
        area.read_with(cx, |a, _| a.leaf_views["v-r"].clone())
            .downcast::<ReviewPage>()
            .unwrap()
    }

    pub(crate) fn painted(cx: &mut TestAppContext, p: &P, selector: &str) -> bool {
        let mut vcx: VisualTestContext = frame(cx, p.win.1);
        vcx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .is_some()
    }

    pub(crate) fn click(cx: &mut TestAppContext, p: &P, selector: &str) {
        let mut vcx: VisualTestContext = frame(cx, p.win.1);
        let at = vcx
            .debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .unwrap_or_else(|| panic!("{selector}"))
            .center();
        vcx.simulate_click(at, Modifiers::none());
        vcx.run_until_parked();
    }

    /// Page chargée par un clic sur « Charger la PR ».
    pub(crate) fn loaded(cx: &mut TestAppContext, p: &P) -> Entity<ReviewPage> {
        let page = page(cx, p);
        until(cx, "bouton peint", |cx| painted(cx, p, "review-load"));
        click(cx, p, "review-load");
        until(cx, "PR lue", |cx| {
            page.read_with(cx, |pg, _| matches!(pg.review, Some(Ok(_))))
        });
        page
    }

    /// Onglet restauré : titre « #412 … » tiré de la feuille, rien de lu avant « Charger la PR » (ni
    /// `ReviewGet` ni récupération) ; ensuite une lecture par projet et numéro, et les trois onglets.
    #[gpui::test]
    fn review_view_restored(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = page(cx, &p);
        until(cx, "titre peint", |cx| painted(cx, &p, "review-page-title"));
        let area = p.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        assert_eq!(
            area.read_with(cx, |a, cx| a.tab_title("t-v-r", cx)),
            "#412 Ajoute la détection"
        );
        assert!(painted(cx, &p, "review-load"));
        assert_eq!(p.fake.asked("ReviewGet"), 0, "restaurée : rien de lu");
        click(cx, &p, "review-load");
        until(cx, "PR lue", |cx| {
            page.read_with(cx, |pg, _| matches!(pg.review, Some(Ok(_))))
        });
        let got = p.fake.sent(|m| match m {
            Method::ReviewGet(r) => Some((r.workspace_id.clone(), r.project_id.clone(), r.number)),
            _ => None,
        });
        assert_eq!(got, [(String::new(), "p-lab".to_owned(), 412)]);
        for sel in [
            "review-tab-conversation",
            "review-tab-checks",
            "review-tab-files",
        ] {
            assert!(painted(cx, &p, sel), "{sel}");
        }
        click(cx, &p, "review-tab-checks");
        assert!(painted(cx, &p, "review-check-0"));
    }

    /// « Ouvrir la page » du panneau « Revue » : la feuille `review` de la PR, lue aussitôt (geste).
    #[gpui::test]
    fn open_page_from_panel_loads(cx: &mut TestAppContext) {
        let fake = crate::review::panel::tests::review_fake(cx, false);
        let win = crate::review::panel::tests::opened(cx, &fake);
        until(cx, "titre peint", |cx| {
            crate::review::panel::tests::painted(cx, &win, "review-open-page")
        });
        crate::review::panel::tests::click(cx, &win, "review-open-page");
        until(cx, "page lue", |_| {
            fake.sent(|m| match m {
                Method::ReviewGet(r) if r.workspace_id.is_empty() => Some(r.number),
                _ => None,
            }) == [412]
        });
    }

    /// Marges de la page au zoom de l'interface : 12 px à 100 %, 24 px à 200 %.
    #[gpui::test]
    fn review_page_scales_with_zoom(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let _ = loaded(cx, &p);
        let inset = |cx: &mut TestAppContext| {
            let mut vcx = frame(cx, p.win.1);
            let page = vcx.debug_bounds("review-page").unwrap();
            let title = vcx.debug_bounds("review-page-title").unwrap();
            title.origin.x - page.origin.x
        };
        assert_eq!(inset(cx), px(12.));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(inset(cx), px(24.));
    }

    /// « Fichiers » : diff combiné `RANGE` symétrique de la PR par shas immuables (base résolue
    /// `base_ref_sha`, tête `head_sha`), jamais par noms de référence, dans l'espace principal du projet.
    #[gpui::test]
    fn files_tab_uses_nyris_refs(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let _ = loaded(cx, &p);
        click(cx, &p, "review-tab-files");
        until(cx, "liste demandée", |_| p.fake.asked("GitDiffList") >= 1);
        let got = p.fake.sent(|m| match m {
            Method::GitDiffList(l) => l.source.clone(),
            _ => None,
        });
        let s = &got[0];
        assert_eq!(s.kind(), v1::DiffSourceKind::DiffSourceRange);
        assert_eq!(
            (s.a.as_str(), s.b.as_str(), s.symmetric),
            (BASE_SHA, HEAD, true)
        );
        let main = cx.update(|cx| main_space("p-lab", cx)).unwrap();
        assert_eq!(s.workspace_id, main);
    }

    /// Nouvelle tête après la lecture du diff : l'ancien diff garde sa tête (`PrLink.head`), la page le
    /// dit, « Approuver » et « Fusionner » n'envoient rien ; le diff de la nouvelle tête chargé, ils
    /// repartent, liés à elle.
    #[gpui::test]
    fn head_change_holds_approve_until_diff(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let first = files_loaded(cx, &p, &page);
        let head_of = |cx: &mut TestAppContext, d: &Entity<DiffTab>| {
            d.read_with(cx, |t, _| t.pr.as_ref().map(|l| l.head.clone()))
        };
        assert_eq!(head_of(cx, &first).as_deref(), Some(HEAD));
        p.review.lock().unwrap().head_sha = NEW_HEAD.into();
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "relue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.head_sha == NEW_HEAD),
            )
        });
        assert_eq!(head_of(cx, &first).as_deref(), Some(HEAD), "ancien diff");
        click(cx, &p, "review-tab-conversation");
        assert!(painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-approve");
        click(cx, &p, "review-merge");
        cx.run_until_parked();
        let sent = |p: &P| {
            p.fake.sent(|m| match m {
                Method::ReviewAction(a) => Some(a.clone()),
                _ => None,
            })
        };
        assert!(
            sent(&p).is_empty(),
            "rien avant le diff de la nouvelle tête"
        );
        assert!(crate::source_control::tests::confirms().is_empty());
        click(cx, &p, "review-tab-files");
        let second = page.read_with(cx, |pg, _| pg.files.clone().unwrap().1);
        until(cx, "diff neuf chargé", |cx| {
            second.read_with(cx, |t, _| t.state.is_some())
        });
        assert_eq!(head_of(cx, &second).as_deref(), Some(NEW_HEAD));
        let lists = p.fake.sent(|m| match m {
            Method::GitDiffList(l) => l.source.clone().map(|s| s.b),
            _ => None,
        });
        assert_eq!(lists.last().map(String::as_str), Some(NEW_HEAD));
        click(cx, &p, "review-tab-conversation");
        assert!(!painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-approve");
        until(cx, "approbation envoyée", |_| !sent(&p).is_empty());
        assert_eq!(sent(&p)[0].expected_head, NEW_HEAD);
    }

    /// La bannière « La PR a changé » suit la dernière lecture : rien au-dessus d'une lecture en échec ; une
    /// relecture sans nouveau changement l'éteint, la page renvoie alors à « Fichiers ».
    #[gpui::test]
    fn moved_follows_last_read(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        p.review.lock().unwrap().head_sha = NEW_HEAD.into();
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "B lue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.head_sha == NEW_HEAD),
            )
        });
        click(cx, &p, "review-tab-conversation");
        assert!(painted(cx, &p, "review-head-moved"));
        (p.fake.replies.lock().unwrap())
            .entry("ReviewGet".into())
            .or_default()
            .push_back(crate::source_control::tests::refused(
                "forge_offline",
                "offline",
            ));
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "lecture en échec", |cx| {
            page.read_with(cx, |pg, _| matches!(pg.review, Some(Err(_))))
        });
        assert!(
            !painted(cx, &p, "review-head-moved"),
            "au-dessus d'une erreur"
        );
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "relue", |cx| {
            page.read_with(cx, |pg, _| matches!(pg.review, Some(Ok(_))))
        });
        assert!(!painted(cx, &p, "review-head-moved"));
        assert!(painted(cx, &p, "review-diff-unseen"));
    }

    /// Tête changée pendant que « Fichiers » est montré : le diff ouvert reste (un brouillon de
    /// commentaire de ligne n'est pas perdu) et la page dit de rouvrir l'onglet ; rouvert, le nouveau diff.
    #[gpui::test]
    fn files_kept_until_reopened(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let first = files_loaded(cx, &p, &page);
        p.review.lock().unwrap().head_sha = NEW_HEAD.into();
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "relue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.head_sha == NEW_HEAD),
            )
        });
        let shown = |cx: &mut TestAppContext| {
            page.read_with(cx, |pg, _| pg.files.as_ref().unwrap().1.entity_id())
        };
        assert_eq!(shown(cx), first.entity_id(), "diff ouvert gardé");
        assert!(painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-tab-files");
        assert_ne!(shown(cx), first.entity_id(), "rouvert : le nouveau diff");
    }

    /// Actions de la PR envoyées au faux démon.
    pub(crate) fn sent_actions(p: &P) -> Vec<v1::ReviewAction> {
        p.fake.sent(|m| match m {
            Method::ReviewAction(a) => Some(a.clone()),
            _ => None,
        })
    }

    /// Lecture A, lecture en échec, lecture B : la tête a bougé (l'échec n'efface pas la dernière tête
    /// lue) ; « Approuver » et « Fusionner » attendent le diff de B.
    #[gpui::test]
    fn error_between_reads_still_moves(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        p.fake
            .replies
            .lock()
            .unwrap()
            .entry("ReviewGet".into())
            .or_default()
            .push_back(crate::source_control::tests::refused(
                "forge_offline",
                "offline",
            ));
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "lecture en échec", |cx| {
            page.read_with(cx, |pg, _| matches!(pg.review, Some(Err(_))))
        });
        p.review.lock().unwrap().head_sha = NEW_HEAD.into();
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "B lue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.head_sha == NEW_HEAD),
            )
        });
        click(cx, &p, "review-tab-conversation");
        assert!(painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-approve");
        cx.run_until_parked();
        assert!(sent_actions(&p).is_empty());
    }

    /// PR reciblée (autre branche de base, autre base vérifiée) : « Fusionner » n'envoie rien tant que le
    /// diff de la nouvelle base n'est pas ouvert ; ensuite la fusion porte la base vue (`expected_base`).
    #[gpui::test]
    fn retargeted_base_holds_merge(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        {
            let mut r = p.review.lock().unwrap();
            r.base = "dev".into();
            r.base_ref_sha = NEW_HEAD.into();
        }
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "relue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.base == "dev"),
            )
        });
        click(cx, &p, "review-tab-conversation");
        assert!(painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-merge");
        assert!(crate::source_control::tests::confirms().is_empty());
        let second = {
            click(cx, &p, "review-tab-files");
            page.read_with(cx, |pg, _| pg.files.clone().unwrap().1)
        };
        until(cx, "diff neuf", |cx| {
            second.read_with(cx, |t, _| t.state.is_some())
        });
        let lists = p.fake.sent(|m| match m {
            Method::GitDiffList(l) => l.source.clone().map(|s| s.a),
            _ => None,
        });
        assert_eq!(lists.last().map(String::as_str), Some(NEW_HEAD));
        click(cx, &p, "review-tab-conversation");
        click(cx, &p, "review-merge");
        click(cx, &p, "scm-confirm-ok");
        until(cx, "fusion envoyée", |_| !sent_actions(&p).is_empty());
        assert_eq!(sent_actions(&p)[0].expected_base, "dev");
    }

    /// PR reciblée vers une autre branche au même sha (base et tête inchangées) : la page le dit,
    /// « Approuver » n'envoie rien tant que « Fichiers » n'est pas rouvert ; ensuite l'approbation porte la
    /// nouvelle branche (`expected_base`).
    #[gpui::test]
    fn retarget_same_sha_holds_approve(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        p.review.lock().unwrap().base = "dev".into();
        page.update(cx, |pg, cx| pg.reload(cx));
        until(cx, "relue", |cx| {
            page.read_with(
                cx,
                |pg, _| matches!(&pg.review, Some(Ok(r)) if r.base == "dev"),
            )
        });
        click(cx, &p, "review-tab-conversation");
        assert!(painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-approve");
        cx.run_until_parked();
        assert!(
            sent_actions(&p).is_empty(),
            "rien avant « Fichiers » rouvert"
        );
        click(cx, &p, "review-tab-files");
        click(cx, &p, "review-tab-conversation");
        assert!(!painted(cx, &p, "review-head-moved"));
        click(cx, &p, "review-approve");
        until(cx, "approbation envoyée", |_| !sent_actions(&p).is_empty());
        assert_eq!(sent_actions(&p)[0].expected_base, "dev");
    }

    /// Aucun espace du projet sur la PR : ni « Relancer les échecs » ni « Envoyer les échecs », qui
    /// seraient toujours refusés.
    #[gpui::test]
    fn no_rerun_without_workspace(cx: &mut TestAppContext) {
        let p = page_fake_in(cx, LEAF, review(false), false);
        let _ = loaded(cx, &p);
        click(cx, &p, "review-tab-checks");
        until(cx, "vérifications", |cx| painted(cx, &p, "review-checks"));
        assert!(!painted(cx, &p, "review-rerun"));
        assert!(!painted(cx, &p, "review-send-failures"));
    }

    /// L'onglet « Fichiers » ouvert, son diff chargé.
    pub(crate) fn files_loaded(
        cx: &mut TestAppContext,
        p: &P,
        page: &Entity<ReviewPage>,
    ) -> Entity<DiffTab> {
        click(cx, p, "review-tab-files");
        until(cx, "diff bâti", |cx| {
            page.read_with(cx, |pg, _| pg.files.is_some())
        });
        let diff = page.read_with(cx, |pg, _| pg.files.clone().unwrap().1);
        until(cx, "fichier chargé", |cx| {
            painted(cx, p, "review-page-files");
            diff.read_with(cx, |t, _| t.state.is_some())
        });
        diff
    }

    /// Fils en annotations : sous leur ligne (`RIGHT` 2) ; périmé ou ligne hors du diff : en tête de
    /// fichier, jamais perdu.
    #[gpui::test]
    fn outdated_threads_at_file_level(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.threads.push(v1::ReviewThread {
            id: "t3".into(),
            path: "src/app.rs".into(),
            line: 50,
            side: "RIGHT".into(),
            ..Default::default()
        });
        let p = page_fake(cx, LEAF, r);
        let page = loaded(cx, &p);
        let diff = files_loaded(cx, &p, &page);
        let places = diff.read_with(cx, |t, cx| t.thread_places(cx));
        assert_eq!(
            places,
            [
                ("thread-t1".to_owned(), Some(2)),
                ("thread-t2".to_owned(), None),
                ("thread-t3".to_owned(), None),
            ]
        );
        assert!(painted(cx, &p, "diff-thread-t2-v-r-files"));
    }

    /// Dans le diff de la PR, la saisie a « Note locale » et « Commenter sur la PR » ; ce dernier envoie
    /// `LINE_COMMENT` sur la tête vue, ligne de contexte avec ses deux numéros, ancien nom du fichier.
    #[gpui::test]
    fn line_comment_from_diff(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let diff = files_loaded(cx, &p, &page);
        let mut vcx = frame(cx, p.win.1);
        vcx.update(|w, cx| {
            diff.update(cx, |t, cx| {
                let range = gpui_kit::component::diff::DiffLineRange::new(
                    "src/app.rs",
                    gpui_kit::component::diff::DiffSide::Modified,
                    10,
                    10,
                );
                t.compose(&range, w, cx)
            })
        });
        vcx.run_until_parked();
        vcx.simulate_input("à revoir");
        assert!(painted(cx, &p, "diff-note-save-v-r-files"), "Note locale");
        click(cx, &p, "diff-note-pr-v-r-files");
        let sent = || {
            p.fake.sent(|m| match m {
                Method::ReviewAction(a) => Some(a.clone()),
                _ => None,
            })
        };
        until(cx, "commentaire envoyé", |_| !sent().is_empty());
        let a = sent().remove(0);
        assert_eq!(a.kind(), v1::ReviewActionKind::LineComment);
        assert_eq!(
            (
                a.project_id.as_str(),
                a.number,
                a.path.as_str(),
                a.line,
                a.side.as_str(),
                a.old_line,
                a.old_path.as_str(),
                a.expected_head.as_str(),
                a.body.as_str(),
            ),
            (
                "p-lab",
                412,
                "src/app.rs",
                10,
                "RIGHT",
                10,
                "src/old.rs",
                HEAD,
                "à revoir"
            )
        );
    }

    /// `GitChanged{review}` sans espace : d'un emplacement d'un autre projet, rien de relu ; d'un
    /// emplacement du projet, relue en lecture de fond (`refresh`), le chargement étant un geste. Lecture
    /// de fond refusée (plancher du budget) : la PR lue reste à l'écran.
    #[gpui::test]
    fn event_reload_scoped_and_background(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let link = p.win.2.read_with(cx, |s, _| s.link.clone());
        let emit = |cx: &mut TestAppContext, checkout: &str| {
            let event = v1::Event {
                kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                    kinds: vec!["review".into()],
                    checkout_id: checkout.into(),
                    ..Default::default()
                })),
            };
            link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
            painted(cx, &p, "review-page");
            cx.run_until_parked();
        };
        emit(cx, "c-api");
        assert_eq!(page.read_with(cx, |pg, _| pg.reads), 1, "autre projet");
        p.fake
            .replies
            .lock()
            .unwrap()
            .entry("ReviewGet".into())
            .or_default()
            .push_back(crate::source_control::tests::refused(
                "forge_rate_limited",
                "core budget kept for user actions",
            ));
        emit(cx, "c-lab");
        until(cx, "relue", |cx| {
            painted(cx, &p, "review-page");
            page.read_with(cx, |pg, _| pg.reads == 2) && p.fake.asked("ChecksGet") == 2
        });
        cx.run_until_parked();
        let refresh = p.fake.sent(|m| match m {
            Method::ReviewGet(r) => Some(r.refresh),
            _ => None,
        });
        assert_eq!(refresh, [false, true]);
        assert!(page.read_with(cx, |pg, _| matches!(pg.review, Some(Ok(_)))));
    }

    /// Références pas encore récupérées : « Récupération… », aucun diff ; `GitChanged{review}` sans espace
    /// (lecture par projet) relit la page.
    #[gpui::test]
    fn files_wait_for_refs(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.head_ref.clear();
        let p = page_fake(cx, LEAF, r);
        let page = loaded(cx, &p);
        click(cx, &p, "review-tab-files");
        assert!(painted(cx, &p, "review-page-files-note"));
        assert_eq!(p.fake.asked("GitDiffList"), 0);
        let link = p.win.2.read_with(cx, |s, _| s.link.clone());
        let event = v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                kinds: vec!["review".into()],
                checkout_id: "c-lab".into(),
                ..Default::default()
            })),
        };
        link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        until(cx, "relue", |cx| {
            painted(cx, &p, "review-page");
            page.read_with(cx, |pg, _| pg.reads == 2)
        });
    }
}
