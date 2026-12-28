//! Onglet « Conversation » de la page de PR : description en Markdown (« Modifier »), commentaires, fils
//! (périmés marqués, « Répondre », « Résoudre » / « Rouvrir », « Envoyer au terminal »), relecteurs,
//! « Prête pour la revue », « Approuver », « Demander des changements », fusion et fermeture.
//!
//! Texte de l'hébergeur : caractères cachés échappés avant le rendu ; Markdown sans HTML brut et sans
//! image chargée (l'image devient son texte alternatif, et la source d'image du rendu ne charge rien) ;
//! un lien ne s'ouvre qu'après une confirmation qui montre son adresse entière. Chaque action porte la
//! tête lue (`expected_head`) ; les destructrices se confirment (« Annuler » d'abord) ; tête changée :
//! la page relit, puis redemande.

use std::collections::{HashMap, HashSet};

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::text::{MarkdownExtensions, TextView};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use nyris_protocol::v1;
use nyris_protocol::v1::ReviewActionKind as K;
use nyris_ui::zoom::scaled;

use super::page::{ReviewPage, note, pr_space};
use super::{error_text, mentions, one_line};
use crate::diff::notes::BODY_MAX;
use crate::source_control::{confirm, toast};
use crate::terminal::hyperlink::{confirm_link, display};

/// Caractères d'un corps rendus en Markdown au plus ; au-delà, coupé (borne le coût du rendu).
const MD_MAX: usize = 16 * 1024;
/// Corps coupé par le démon (64 Kio, frontière UTF-8) : au-delà de cette longueur, il ne se modifie pas
/// ici.
const BODY_CUT: usize = 64 * 1024 - 4;
/// Commentaires montrés d'abord, puis par « Afficher plus ».
const SHOWN_STEP: usize = 30;
/// Nouvelle tête ou nouvelle base lue, son diff pas encore montré.
pub(crate) const HEAD_MOVED: &str = "La PR a changé (tête ou base) : ouvrez « Fichiers » pour voir son diff avant d'approuver ou de fusionner";
/// Rebase demandé, la tête relue est encore l'ancienne.
const REBASING: &str = "Rebase en cours chez GitLab : la page se met à jour quand il aboutit";
/// La même, « Fichiers » montré : le diff affiché est celui d'avant.
pub(crate) const FILES_MOVED: &str = "La PR a changé (tête ou base) : ce diff est l'ancien, rouvrez l'onglet « Fichiers » pour voir le nouveau";
/// Diff jamais ouvert : rien ne s'approuve ni ne se fusionne.
const DIFF_UNSEEN: &str =
    "Ouvrez « Fichiers » pour voir le diff avant de donner votre avis, de fusionner ou de rebaser";
/// Base de la PR non vérifiable ici : ni diff, ni avis, ni fusion depuis Nyris.
pub(crate) const BASE_UNVERIFIED: &str = "Base de la PR non vérifiée sur cette machine (branche de base refusée, \
     ou récupérée sans la base de la PR) : ni diff, ni avis, ni fusion ici. Rafraîchissez une fois la \
     branche de base à jour";
/// Titre envoyé au plus (limite de GitHub), en caractères.
const TITLE_MAX: usize = 256;

/// Source Markdown sûre : caractères cachés échappés ; chaque image (`![alt](url)`, `![alt][ref]`)
/// remplacée par « [image : alt] » ; au-delà de `MD_MAX` caractères, coupée (vrai).
pub(crate) fn safe_markdown(src: &str) -> (String, bool) {
    let (escaped, _) = crate::sidebar::trust::escape_hidden_keeping_french_spaces(src);
    let cut = escaped.chars().count() > MD_MAX;
    let mut text: String = escaped.chars().take(MD_MAX).collect();
    let Ok(tree) = markdown::to_mdast(&text, &markdown::ParseOptions::gfm()) else {
        return (plain(&text), cut);
    };
    let mut images = Vec::new();
    let mut stack = vec![&tree];
    while let Some(node) = stack.pop() {
        let alt = match node {
            markdown::mdast::Node::Image(i) => Some(&i.alt),
            markdown::mdast::Node::ImageReference(i) => Some(&i.alt),
            _ => None,
        };
        match (alt, node.position()) {
            (Some(alt), Some(at)) => images.push((at.start.offset..at.end.offset, alt.clone())),
            _ => stack.extend(node.children().into_iter().flatten()),
        }
    }
    images.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    for (range, alt) in images {
        if text.get(range.clone()).is_some() {
            text.replace_range(range, &format!("\\[image : {}\\]", plain(&alt)));
        }
    }
    (text, cut)
}

/// Texte sans balisage Markdown : chaque ponctuation ASCII échappée.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Textes Markdown de la PR lue, préparés une fois par lecture.
#[derive(Default)]
pub(crate) struct Prepared {
    pub(crate) body: (SharedString, bool),
    pub(crate) comments: Vec<SharedString>,
    pub(crate) threads: Vec<Vec<SharedString>>,
}

impl Prepared {
    pub(crate) fn of(r: &v1::Review) -> Self {
        let md = |s: &str| SharedString::from(safe_markdown(s).0);
        Prepared {
            body: {
                let (text, cut) = safe_markdown(&r.body);
                (text.into(), cut)
            },
            comments: r.comments.iter().map(|c| md(&c.body)).collect(),
            threads: r
                .threads
                .iter()
                .map(|t| t.comments.iter().map(|c| md(&c.body)).collect())
                .collect(),
        }
    }
}

/// Vue Markdown d'un texte de l'hébergeur déjà préparé (`safe_markdown`) : sans HTML, sans image chargée,
/// liens `http(s)` seulement, ouverts après confirmation.
fn markdown_view(id: impl Into<gpui::ElementId>, text: &SharedString) -> TextView {
    TextView::markdown(id, text.clone())
        .markdown_extensions(MarkdownExtensions::default().raw_html(false))
        .image_source(|_| {
            gpui::ImageSource::Resource(gpui::Resource::Embedded("nyris/no-remote-image".into()))
        })
        .link(|link, _| {
            let web =
                url::Url::parse(&link.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
            web.then(|| link.clone())
        })
        .on_link_click(|url, _, window, cx| confirm_link(url, window, cx))
}

/// Une action à confirmer : la requête (tête posée au moment de demander), le titre, le bouton.
#[derive(Clone)]
pub(crate) struct Ask {
    pub(crate) req: v1::ReviewAction,
    pub(crate) title: String,
    pub(crate) ok: &'static str,
}

/// `@` en cours dans un champ : le champ, la place du `@`, le texte tapé.
struct Mention {
    input: Entity<TextareaState>,
    at: usize,
    typed: String,
}

/// Saisies et état de l'onglet.
pub(crate) struct Convo {
    pub(crate) comment: Entity<TextareaState>,
    reviewer: Entity<InputState>,
    /// « Modifier » : titre, description, et leurs valeurs de départ.
    edit: Option<(Entity<InputState>, Entity<TextareaState>, String, String)>,
    pub(crate) replies: HashMap<String, Entity<TextareaState>>,
    /// Méthode de fusion choisie.
    pub(crate) method: String,
    shown: usize,
    /// Fils montrés, puis par « Afficher plus ».
    pub(crate) threads_shown: usize,
    /// Relecteur ajouté : le champ se vide au prochain rendu.
    clear_reviewer: bool,
    /// Tête changée pendant une action : redemandée après la relecture (`bool` : relue).
    retry: Option<(Ask, bool)>,
    mention: Option<Mention>,
    /// Commentaire publié : le champ se vide au prochain rendu.
    clear: bool,
    /// Actions parties, pas encore répondues : (sorte, fil). La même ne repart pas (publiée deux fois,
    /// sans retrait possible).
    sending: HashSet<(i32, String)>,
    /// Tête sur laquelle un rebase a été demandé : GitLab le fait plus tard (202), la relecture voit encore
    /// cette tête.
    rebasing: Option<String>,
    _subs: Vec<Subscription>,
}

impl Convo {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ReviewPage>) -> Self {
        let comment = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 12)
                .placeholder("Commenter… (@ pour mentionner)")
        });
        let reviewer = cx.new(|cx| InputState::new(window, cx).placeholder("Identifiant"));
        let subs = vec![watch(&comment, window, cx)];
        Convo {
            comment,
            reviewer,
            edit: None,
            replies: HashMap::new(),
            method: String::new(),
            shown: SHOWN_STEP,
            threads_shown: SHOWN_STEP,
            clear_reviewer: false,
            retry: None,
            mention: None,
            clear: false,
            sending: HashSet::new(),
            rebasing: None,
            _subs: subs,
        }
    }

    /// PR relue : méthode gardée si encore permise ; une action en attente se redemande.
    pub(crate) fn loaded(&mut self, r: &v1::Review) {
        if !r.merge_methods.contains(&self.method) {
            self.method = r.merge_methods.first().cloned().unwrap_or_default();
        }
        if let Some((_, fresh)) = &mut self.retry {
            *fresh = true;
        }
    }

    /// L'action à redemander, une fois la page relue.
    pub(crate) fn retry_ready(
        &mut self,
        review: &Option<Result<v1::Review, String>>,
    ) -> Option<Ask> {
        let ready = matches!(review, Some(Ok(_))) && self.retry.as_ref().is_some_and(|r| r.1);
        ready.then(|| self.retry.take().map(|r| r.0)).flatten()
    }
}

/// Le champ `input` suivi pour les mentions `@`.
fn watch(
    input: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut Context<ReviewPage>,
) -> Subscription {
    cx.subscribe_in(input, window, |p, input, e: &InputEvent, _, cx| {
        if matches!(e, InputEvent::Change) {
            let s = input.read(cx);
            let (text, caret) = (s.value().to_string(), s.cursor());
            p.convo.mention = mentions::query(&text, caret).map(|(at, typed)| Mention {
                input: input.clone(),
                at,
                typed,
            });
            cx.notify();
        }
    })
}

impl ReviewPage {
    /// La requête de `kind` sur cette PR, liée à la tête et à la branche de base lues.
    fn req(&self, kind: K) -> v1::ReviewAction {
        let (head, base) = match &self.review {
            Some(Ok(r)) => (r.head_sha.clone(), r.base.clone()),
            _ => Default::default(),
        };
        v1::ReviewAction {
            project_id: self.leaf.project.clone(),
            number: self.leaf.number,
            kind: kind.into(),
            expected_head: head,
            expected_base: base,
            ..Default::default()
        }
    }

    /// Confirmation de `ask` (tête relue au moment de demander), puis envoi.
    pub(crate) fn ask(&mut self, mut ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.req(K::Unspecified);
        (ask.req.expected_head, ask.req.expected_base) = (now.expected_head, now.expected_base);
        let head: String = ask.req.expected_head.chars().take(7).collect();
        let this = cx.entity().downgrade();
        let again = ask.clone();
        confirm(
            window,
            cx,
            ask.title.clone(),
            format!("Sur la tête {head}, celle affichée."),
            ask.ok,
            move |_, cx| {
                let again = again.clone();
                this.update(cx, |p, cx| p.send(again.req.clone(), Some(again), cx))
                    .ok();
            },
        );
    }

    /// Envoie `req` ; faite : la page relit ; « head moved » : relue, puis `again` redemandée.
    pub(crate) fn send(
        &mut self,
        req: v1::ReviewAction,
        again: Option<Ask>,
        cx: &mut Context<Self>,
    ) {
        if req.body.chars().count() > BODY_MAX {
            let text = "65 536 caractères au plus : rien envoyé";
            return toast(Notification::warning(text), text, cx);
        }
        if req.title.chars().count() > TITLE_MAX {
            let text = "256 caractères au plus pour le titre : rien envoyé";
            return toast(Notification::warning(text), text, cx);
        }
        if gated(req.kind()) && !self.approvable(cx) {
            return toast(Notification::warning(DIFF_UNSEEN), DIFF_UNSEEN, cx);
        }
        let Some(conn) = crate::daemon_link::Link::global(cx).and_then(|l| l.read(cx).connection())
        else {
            return crate::terminal::view::offline_hint(cx);
        };
        let (kind, thread) = (req.kind(), req.thread_id.clone());
        let key = (req.kind, thread.clone());
        if !self.convo.sending.insert(key.clone()) {
            return;
        }
        let task = crate::sidebar::call(cx, async move { conn.review_action(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |p, cx| {
                p.convo.sending.remove(&key);
                match got {
                    Ok(()) => {
                        p.sent(kind, &thread, cx);
                        let text = done_text(kind);
                        toast(Notification::success(text), text, cx);
                    }
                    Err(e) => {
                        let moved = matches!(&e, nyris_runtime::client::ClientError::Daemon(d)
                            if d.code == "forge_head_moved");
                        // La nouvelle tête n'est pas vue : une action de la porte ne peut que se refuser.
                        if moved && !gated(kind) {
                            p.convo.retry = again.map(|a| (a, false));
                        }
                        let text = error_text(&e);
                        toast(Notification::error(text.clone()), &text, cx);
                    }
                }
                p.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Action faite : les saisies qu'elle a envoyées se vident.
    fn sent(&mut self, kind: K, thread: &str, cx: &mut Context<Self>) {
        match kind {
            // Vidée au prochain rendu (il a la fenêtre) ; jamais avant le succès : un échec garde le texte.
            K::Comment | K::RequestChanges => self.convo.clear = true,
            K::Reviewers => self.convo.clear_reviewer = true,
            K::Reply => drop(self.convo.replies.remove(thread)),
            K::Edit => self.convo.edit = None,
            K::Rebase => {
                self.convo.rebasing = match &self.review {
                    Some(Ok(r)) => Some(r.head_sha.clone()),
                    _ => None,
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn typed(input: &Entity<TextareaState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }

    /// Bouton de l'onglet, à sélecteur.
    fn button(id: impl Into<String>, label: &'static str) -> Button {
        let id: String = id.into();
        Button::new(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .label(label)
            .xsmall()
    }

    pub(crate) fn conversation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if std::mem::take(&mut self.convo.clear) {
            self.convo
                .comment
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        if std::mem::take(&mut self.convo.clear_reviewer) {
            self.convo
                .reviewer
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        let r = match &self.review {
            None => return note("review-page-reading", "Lecture…", cx).into_any_element(),
            Some(Err(text)) => {
                return div()
                    .id("review-page-error")
                    .debug_selector(|| "review-page-error".into())
                    .py(scaled(8., cx))
                    .text_color(cx.theme().danger)
                    .child(text.clone())
                    .into_any_element();
            }
            Some(Ok(r)) => r.clone(),
        };
        let space = pr_space(&self.leaf.project, self.leaf.number, cx);
        let writable = space.is_some();
        let mut col = v_flex()
            .id("review-conversation")
            .debug_selector(|| "review-conversation".into())
            .py(scaled(8., cx))
            .gap(scaled(10., cx));
        if !writable {
            col = col.child(note(
                "review-read-only",
                "Lecture seule : aucun espace de ce projet n'est sur cette PR",
                cx,
            ));
        }
        let open = r.summary.as_ref().is_some_and(super::is_open);
        if writable && open && r.base_unverified {
            col = col.child(note("review-base-unverified", BASE_UNVERIFIED, cx));
        } else if writable && open && !self.approvable(cx) && !self.moved(cx) {
            col = col.child(note("review-diff-unseen", DIFF_UNSEEN, cx));
        }
        col = col.child(self.description(&r, writable, cx));
        if writable {
            col = col.child(self.state_actions(&r, cx));
            col = col.child(self.merge_box(&r, cx));
        }
        col = col.child(self.reviewers(&r, writable, cx));
        col = col.child(self.comments(&r, cx));
        col = col.child(self.threads(&r, writable, space.map(|w| w.id), window, cx));
        if writable {
            col = col.child(self.comment_box(&r, cx));
        }
        col.into_any_element()
    }

    fn section(title: impl Into<SharedString>, cx: &App) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(title.into())
    }

    fn description(
        &mut self,
        r: &v1::Review,
        writable: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut col = v_flex()
            .gap(scaled(4., cx))
            .child(Self::section("Description", cx));
        let body_cut = r.body.len() >= BODY_CUT;
        if let Some((title, body, _, _)) = &self.convo.edit {
            col = col
                .child(Input::new(title).xsmall().aria_label("Titre de la PR"))
                .child(if body_cut {
                    self.cut_body(cx).into_any_element()
                } else {
                    Textarea::new(body)
                        .aria_label("Description de la PR")
                        .into_any_element()
                })
                .child(
                    h_flex()
                        .gap(scaled(6., cx))
                        .child(
                            Self::button("review-edit-save", "Enregistrer")
                                .primary()
                                .on_click(cx.listener(|p, _, _, cx| p.save_edit(cx))),
                        )
                        .child(
                            Self::button("review-edit-cancel", "Annuler")
                                .ghost()
                                .on_click(cx.listener(|p, _, _, cx| {
                                    p.convo.edit = None;
                                    cx.notify();
                                })),
                        ),
                );
            return col.into_any_element();
        }
        let (body, cut) = &self.prepared.body;
        col = col.child(if body.is_empty() {
            div()
                .text_color(cx.theme().muted_foreground)
                .child("Aucune description")
                .into_any_element()
        } else {
            markdown_view("review-body-md", body).into_any_element()
        });
        if *cut {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Description coupée ici : la suite est sur l'hébergeur"),
            );
        }
        if writable {
            col = col.child(
                Self::button("review-edit", "Modifier")
                    .ghost()
                    .on_click(cx.listener(|p, _, window, cx| p.start_edit(window, cx))),
            );
        }
        col.into_any_element()
    }

    /// Description coupée par le démon : elle ne se modifie pas ici (le titre, si).
    fn cut_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let url = self.summary(cx).map(|s| s.url).unwrap_or_default();
        let host = self.leaf.host.clone();
        v_flex()
            .gap(scaled(4., cx))
            .child(
                div()
                    .id("review-edit-cut")
                    .debug_selector(|| "review-edit-cut".into())
                    .text_color(cx.theme().warning)
                    .child("Description trop longue pour être modifiée ici : modifiez-la sur l'hébergeur"),
            )
            .child(
                Self::button("review-edit-on-host", "Modifier sur l'hébergeur")
                    .ghost()
                    .on_click(move |_, _, cx| {
                        super::open_url(&url, &host, cx);
                    }),
            )
    }

    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(r)) = &self.review else { return };
        let title0 = r
            .summary
            .as_ref()
            .map(|s| s.title.clone())
            .unwrap_or_default();
        let body0 = r.body.clone();
        let (t, b) = (title0.clone(), body0.clone());
        let title = cx.new(|cx| InputState::new(window, cx).default_value(t));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 20)
                .default_value(b)
        });
        self.convo.edit = Some((title, body, title0, body0));
        cx.notify();
    }

    /// « Enregistrer » : `EDIT` des seuls champs changés (`edit_fields`) ; une description coupée n'est
    /// jamais renvoyée.
    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some((title, body, title0, body0)) = &self.convo.edit else {
            return;
        };
        let title = title.read(cx).value().to_string();
        let body = Self::typed(body, cx);
        let mut req = self.req(K::Edit);
        if title != *title0 {
            req.edit_fields.push("title".into());
            req.title = title;
        }
        if body != *body0 && body0.len() < BODY_CUT {
            req.edit_fields.push("body".into());
            req.body = body;
        }
        if req.edit_fields.is_empty() {
            self.convo.edit = None;
            return cx.notify();
        }
        self.send(req, None, cx);
    }

    fn state_actions(&self, r: &v1::Review, cx: &mut Context<Self>) -> impl IntoElement {
        let state = r
            .summary
            .as_ref()
            .map_or("", |s| s.state.as_str())
            .to_owned();
        let label = self.leaf.label();
        let open = r.summary.as_ref().is_some_and(super::is_open);
        let unseen = !self.approvable(cx);
        h_flex()
            .gap(scaled(6., cx))
            .flex_wrap()
            .when(state == "draft", |row| {
                row.child(
                    Self::button("review-ready", "Prête pour la revue").on_click(cx.listener(
                        |p, _, _, cx| {
                            let req = p.req(K::Ready);
                            p.send(req, None, cx)
                        },
                    )),
                )
            })
            .when(open, |row| {
                let close = Ask {
                    req: self.req(K::Close),
                    title: format!("Fermer {label} sans la fusionner ?"),
                    ok: "Fermer",
                };
                row.child(
                    Self::button("review-approve", "Approuver")
                        .disabled(unseen)
                        .on_click(cx.listener(|p, _, _, cx| {
                            let req = p.req(K::Approve);
                            p.send(req, None, cx)
                        })),
                )
                .child(
                    Self::button("review-request-changes", "Demander des changements")
                        .disabled(unseen)
                        .on_click(cx.listener(|p, _, window, cx| p.request_changes(window, cx))),
                )
                .child(Self::button("review-close", "Fermer").ghost().on_click(
                    cx.listener(move |p, _, window, cx| p.ask(close.clone(), window, cx)),
                ))
            })
            .when(state == "closed", |row| {
                row.child(
                    Self::button("review-reopen", "Rouvrir").on_click(cx.listener(
                        |p, _, _, cx| {
                            let req = p.req(K::Reopen);
                            p.send(req, None, cx)
                        },
                    )),
                )
            })
    }

    /// « Demander des changements » : le texte du champ « Commenter » (exigé), confirmé.
    fn request_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = Self::typed(&self.convo.comment, cx);
        if body.trim().is_empty() {
            let text = "Écrivez d'abord les changements demandés dans « Commenter »";
            return toast(Notification::warning(text), text, cx);
        }
        let mut req = self.req(K::RequestChanges);
        req.body = body;
        let title = format!("Demander des changements sur {} ?", self.leaf.label());
        self.ask(
            Ask {
                req,
                title,
                ok: "Demander des changements",
            },
            window,
            cx,
        );
    }

    /// Fusion : méthodes permises par le dépôt, « Fusionner », « Fusion automatique », et sur GitLab
    /// « Rebaser la branche » quand la MR le demande ; rien sans le droit de fusionner.
    fn merge_box(&self, r: &v1::Review, cx: &mut Context<Self>) -> gpui::AnyElement {
        let state = r.summary.as_ref().map_or("", |s| s.state.as_str());
        // Brouillon : l'hébergeur refuse la fusion (« Prête pour la revue » d'abord).
        if !r.can_merge || state != "open" || r.merge_methods.is_empty() {
            return div().into_any_element();
        }
        let base = one_line(&r.base, 60);
        let label = self.leaf.label();
        let unseen = !self.approvable(cx);
        let mut methods = h_flex().gap(scaled(4., cx));
        for m in &r.merge_methods {
            let name = match m.as_str() {
                "merge" => "Fusionner",
                "squash" => "Squash et fusionner",
                "rebase" => "Rebaser et fusionner",
                _ => continue,
            };
            let m2 = m.clone();
            methods = methods.child(
                Self::button(format!("review-method-{m}"), name)
                    .ghost()
                    .selected(self.convo.method == *m)
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.convo.method = m2.clone();
                        cx.notify();
                    })),
            );
        }
        let mut merge = self.req(K::Merge);
        merge.merge_method = self.convo.method.clone();
        let mut auto = self.req(K::AutoMerge);
        auto.merge_method = self.convo.method.clone();
        // La méthode est dite : squash et rebase réécrivent l'historique.
        let verb = match self.convo.method.as_str() {
            "squash" => "Squash et fusionner",
            "rebase" => "Rebaser et fusionner",
            _ => "Fusionner",
        };
        let merge = Ask {
            req: merge,
            title: format!("{verb} {label} dans {base} ?"),
            ok: "Fusionner",
        };
        let auto = Ask {
            req: auto,
            title: format!("{verb} {label} dans {base} quand ses vérifications passent ?"),
            ok: "Fusion automatique",
        };
        let rebasing = self.convo.rebasing.as_deref() == Some(r.head_sha.as_str());
        let rebase = Ask {
            req: self.req(K::Rebase),
            title: format!("Rebaser la branche de {label} sur {base} ?"),
            ok: "Rebaser",
        };
        v_flex()
            .id("review-merge-box")
            .gap(scaled(4., cx))
            .child(Self::section("Fusion", cx))
            .child(methods)
            .when(!r.mergeable, |c| {
                c.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Fusion impossible pour l'instant (conflits ou vérifications)"),
                )
            })
            .child(
                h_flex()
                    .gap(scaled(6., cx))
                    .child(
                        Self::button("review-merge", "Fusionner…")
                            .disabled(unseen)
                            .on_click(cx.listener(move |p, _, window, cx| {
                                p.ask(merge.clone(), window, cx)
                            })),
                    )
                    .when(!r.auto_merge, |row| {
                        row.child(
                            Self::button("review-auto-merge", "Fusion automatique…")
                                .ghost()
                                .disabled(unseen)
                                .on_click(cx.listener(move |p, _, window, cx| {
                                    p.ask(auto.clone(), window, cx)
                                })),
                        )
                    })
                    .when(r.auto_merge, |row| {
                        row.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Fusion automatique demandée"),
                        )
                    })
                    .when(r.needs_rebase && rebasing, |row| {
                        row.child(
                            div()
                                .id("review-rebasing")
                                .debug_selector(|| "review-rebasing".into())
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(REBASING),
                        )
                    })
                    .when(r.needs_rebase && !rebasing, |row| {
                        row.child(
                            Self::button("review-rebase", "Rebaser la branche…")
                                .ghost()
                                .disabled(unseen)
                                .on_click(cx.listener(move |p, _, window, cx| {
                                    p.ask(rebase.clone(), window, cx)
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn reviewers(
        &self,
        r: &v1::Review,
        writable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut col = v_flex()
            .gap(scaled(4., cx))
            .child(Self::section("Relecteurs", cx));
        if r.reviewers.is_empty() {
            col = col.child(div().text_color(cx.theme().muted_foreground).child("Aucun"));
        }
        for rv in &r.reviewers {
            let state = match rv.state.as_str() {
                "approved" => "a approuvé",
                "changes_requested" => "demande des changements",
                "commented" => "a commenté",
                "requested" | "pending" => "attendu",
                "dismissed" => "avis écarté",
                _ => "",
            };
            let login = rv.login.clone();
            col = col.child(
                h_flex()
                    .gap(scaled(6., cx))
                    .child(one_line(&rv.login, 40))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(state),
                    )
                    .when(writable, |row| {
                        row.child(
                            Self::button(format!("review-reviewer-remove-{}", rv.login), "Retirer")
                                .ghost()
                                .on_click(cx.listener(move |p, _, _, cx| {
                                    let mut req = p.req(K::Reviewers);
                                    req.remove_reviewers = vec![login.clone()];
                                    p.send(req, None, cx)
                                })),
                        )
                    }),
            );
        }
        if writable {
            col =
                col.child(
                    h_flex()
                        .gap(scaled(6., cx))
                        .child(
                            div().w(scaled(180., cx)).child(
                                Input::new(&self.convo.reviewer)
                                    .xsmall()
                                    .aria_label("Relecteur à ajouter"),
                            ),
                        )
                        .child(Self::button("review-reviewer-add", "Ajouter").on_click(
                            cx.listener(|p, _, _, cx| {
                                let login = p.convo.reviewer.read(cx).value().trim().to_owned();
                                if login.is_empty() {
                                    return;
                                }
                                let mut req = p.req(K::Reviewers);
                                req.add_reviewers = vec![login];
                                p.send(req, None, cx)
                            }),
                        )),
                );
        }
        col
    }

    fn comments(&self, r: &v1::Review, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = v_flex().gap(scaled(6., cx)).child(Self::section(
            format!("Commentaires ({})", r.comments.len()),
            cx,
        ));
        for (i, c) in r.comments.iter().enumerate().take(self.convo.shown) {
            let Some(body) = self.prepared.comments.get(i) else {
                break;
            };
            col = col.child(
                v_flex()
                    .id(SharedString::from(format!("review-comment-{i}")))
                    .debug_selector(move || format!("review-comment-{i}"))
                    .role(gpui::Role::Comment)
                    .aria_label(format!("Commentaire de {}", one_line(&c.author, 40)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(one_line(&c.author, 40)),
                    )
                    .child(markdown_view(
                        SharedString::from(format!("review-comment-md-{i}")),
                        body,
                    )),
            );
        }
        if r.comments.len() > self.convo.shown {
            col = col.child(
                Self::button("review-comments-more", "Afficher plus")
                    .ghost()
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.convo.shown += SHOWN_STEP;
                        cx.notify();
                    })),
            );
        }
        col
    }

    fn threads(
        &mut self,
        r: &v1::Review,
        writable: bool,
        space: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut col = v_flex()
            .gap(scaled(8., cx))
            .child(Self::section(format!("Fils ({})", r.threads.len()), cx));
        for (i, t) in r.threads.iter().enumerate().take(self.convo.threads_shown) {
            let place = match (t.path.is_empty(), t.line) {
                (true, _) => "Conversation".to_owned(),
                (false, 0) => one_line(&t.path, 80),
                (false, l) => format!("{}:{l}", one_line(&t.path, 80)),
            };
            let mut card = v_flex()
                .id(SharedString::from(format!("review-thread-card-{i}")))
                .debug_selector(move || format!("review-thread-card-{i}"))
                .p(scaled(8., cx))
                .gap(scaled(4., cx))
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    h_flex()
                        .gap(scaled(6., cx))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(place)
                        .when(t.outdated, |h| h.child("Périmé"))
                        .when(t.resolved, |h| h.child("Résolu")),
                );
            for (j, c) in t.comments.iter().enumerate() {
                let Some(body) = self.prepared.threads.get(i).and_then(|b| b.get(j)) else {
                    break;
                };
                card = card
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(one_line(&c.author, 40)),
                    )
                    .child(markdown_view(
                        SharedString::from(format!("review-thread-md-{i}-{j}")),
                        body,
                    ));
            }
            let id = t.id.clone();
            if let Some(reply) = self.convo.replies.get(&id).cloned() {
                let rid = id.clone();
                card = card
                    .child(Textarea::new(&reply).aria_label("Réponse"))
                    .child(
                        Self::button(format!("review-reply-send-{i}"), "Envoyer").on_click(
                            cx.listener(move |p, _, _, cx| {
                                let Some(input) = p.convo.replies.get(&rid).cloned() else {
                                    return;
                                };
                                let body = Self::typed(&input, cx);
                                if body.trim().is_empty() {
                                    return;
                                }
                                let mut req = p.req(K::Reply);
                                req.thread_id = rid.clone();
                                req.body = body;
                                p.send(req, None, cx)
                            }),
                        ),
                    );
            }
            let text = thread_text(t);
            let (resolve, rid2, sid) = (t.resolved, id.clone(), space.clone());
            card = card.child(
                h_flex()
                    .gap(scaled(6., cx))
                    .when(writable && !t.id.is_empty(), |row| {
                        let rid = id.clone();
                        row.child(
                            Self::button(format!("review-reply-{i}"), "Répondre")
                                .ghost()
                                .on_click(cx.listener(move |p, _, window, cx| {
                                    let input = cx
                                        .new(|cx| TextareaState::new(window, cx).auto_grow(2, 10));
                                    let sub = watch(&input, window, cx);
                                    p.convo._subs.push(sub);
                                    input.read(cx).focus_handle(cx).focus(window, cx);
                                    p.convo.replies.insert(rid.clone(), input);
                                    cx.notify();
                                })),
                        )
                        .map(|row| {
                            let kind = if resolve {
                                K::UnresolveThread
                            } else {
                                K::ResolveThread
                            };
                            let label = if resolve { "Rouvrir" } else { "Résoudre" };
                            row.child(
                                Self::button(format!("review-resolve-{i}"), label)
                                    .ghost()
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        let mut req = p.req(kind);
                                        req.thread_id = rid2.clone();
                                        p.send(req, None, cx)
                                    })),
                            )
                        })
                    })
                    .when_some(sid, |row, sid| {
                        row.child(
                            Self::button(format!("review-thread-send-{i}"), "Envoyer au terminal")
                                .ghost()
                                .on_click(move |_, window, cx| {
                                    send_thread(&sid, &text, window, cx)
                                }),
                        )
                    }),
            );
            col = col.child(card);
        }
        if r.threads.len() > self.convo.threads_shown {
            col = col.child(
                Self::button("review-threads-more", "Afficher plus de fils")
                    .ghost()
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.convo.threads_shown += SHOWN_STEP;
                        cx.notify();
                    })),
            );
        }
        let _ = window;
        col
    }

    fn comment_box(&self, r: &v1::Review, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(scaled(4., cx))
            .child(Self::section("Commenter", cx))
            .child(Textarea::new(&self.convo.comment).aria_label("Commentaire"))
            .children(self.mention_list(r, cx))
            .child(
                Self::button("review-comment-send", "Commenter")
                    .primary()
                    .on_click(cx.listener(|p, _, _, cx| {
                        let body = Self::typed(&p.convo.comment, cx);
                        if body.trim().is_empty() {
                            return;
                        }
                        let mut req = p.req(K::Comment);
                        req.body = body;
                        p.send(req, None, cx)
                    })),
            )
    }

    /// Personnes proposées pour le `@` en cours : un clic (ou Entrée sur la ligne focalisée) remplace
    /// `@texte` par `@login `.
    fn mention_list(&self, r: &v1::Review, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let m = self.convo.mention.as_ref()?;
        let found = mentions::filter(&mentions::options(r), &m.typed);
        if found.is_empty() {
            return None;
        }
        let mut list = v_flex()
            .id("review-mentions")
            .debug_selector(|| "review-mentions".into())
            .role(gpui::Role::ListBox)
            .aria_label("Mentions")
            .p(scaled(4., cx))
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover);
        for (i, login) in found.into_iter().enumerate() {
            let shown = display(&login);
            list = list.child(
                Self::button(format!("review-mention-{i}"), "")
                    .label(shown)
                    .ghost()
                    .on_click(cx.listener(move |p, _, window, cx| p.pick(&login, window, cx))),
            );
        }
        Some(list)
    }

    fn pick(&mut self, login: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.convo.mention.take() else {
            return;
        };
        let end = m.at + 1 + m.typed.len();
        let text = format!("@{login} ");
        m.input.update(cx, |s, cx| {
            s.set_selected_range(m.at..end, cx);
            s.replace(text, window, cx);
        });
        cx.notify();
    }
}

/// Texte d'un fil pour un agent : lieu, auteurs et corps.
fn thread_text(t: &v1::ReviewThread) -> String {
    let mut text = match (t.path.is_empty(), t.line) {
        (true, _) => "Fil de la conversation".to_owned(),
        (false, 0) => format!("File: {}", t.path),
        (false, l) => format!("File: {}\nLine: {l}", t.path),
    };
    for c in &t.comments {
        text.push_str(&format!("\n\n{}:\n{}", c.author, c.body));
    }
    text
}

/// « Envoyer au terminal » d'un fil : dans le cadre non fiable (`wrap_untrusted`), puis `send_text`,
/// toujours après l'aperçu du texte exact : les auteurs des commentaires ne dépendent pas du fork.
fn send_thread(space: &str, text: &str, window: &mut Window, cx: &mut App) {
    let text = nyris_runtime::review::wrap_untrusted(text);
    let sent = |title: &str, cx: &mut App| {
        let done = format!("Fil envoyé à « {title} »");
        toast(Notification::success(done.clone()), &done, cx);
    };
    let (space, shown) = (space.to_owned(), text.clone());
    let send = move |window: &mut Window, cx: &mut App| {
        crate::diff::send::send_text(&space, text.clone(), sent, window, cx)
    };
    super::panel::preview(shown, send, window, cx);
}

/// Sortes liées au diff vu (`approvable`) et à la base vue (`expected_base`) : avis, fusion, rebase.
fn gated(kind: K) -> bool {
    matches!(
        kind,
        K::Approve | K::RequestChanges | K::Merge | K::AutoMerge | K::Rebase
    )
}

fn done_text(kind: K) -> &'static str {
    match kind {
        K::Comment => "Commentaire publié",
        K::Reply => "Réponse publiée",
        K::ResolveThread => "Fil résolu",
        K::UnresolveThread => "Fil rouvert",
        K::Edit => "PR modifiée",
        K::Reviewers => "Relecteurs changés",
        K::Ready => "PR prête pour la revue",
        K::Approve => "PR approuvée",
        K::RequestChanges => "Changements demandés",
        K::Merge => "Fusion demandée",
        K::AutoMerge => "Fusion automatique demandée",
        K::Close => "PR fermée",
        K::Reopen => "PR rouverte",
        K::Rebase => "Rebase demandé : GitLab le fait sous peu",
        _ => "Fait",
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;

    use super::*;
    use crate::daemon_link::tests::until;
    use crate::review::page::tests::{
        LEAF, click, files_loaded, loaded, page_fake, painted, review,
    };
    use crate::review::panel::tests::HEAD;

    /// Image (en ligne, par référence, dans un lien) → « [image : alt] », aucune URL d'image laissée ;
    /// HTML brut sans effet (désactivé au rendu) ; caractères cachés échappés ; corps énorme coupé.
    #[test]
    fn markdown_images_not_fetched() {
        let src = "Voir ![logo **x**](https://evil.example/a.png) et ![ref][r] \
                   [![lien](https://evil.example/b.png)](https://ok.example)\n\n[r]: https://evil.example/c.png\n\n\u{202e}fin";
        let (out, cut) = safe_markdown(src);
        assert!(!cut);
        assert!(out.contains("\\[image : logo x\\]"), "{out}");
        assert!(out.contains("\\[image : ref\\]"), "{out}");
        assert!(out.contains("\\[image : lien\\]"), "{out}");
        assert!(out.contains("\\u{202e}fin"), "{out}");
        let tree = markdown::to_mdast(&out, &markdown::ParseOptions::gfm()).unwrap();
        let mut stack = vec![&tree];
        while let Some(n) = stack.pop() {
            assert!(
                !matches!(
                    n,
                    markdown::mdast::Node::Image(_) | markdown::mdast::Node::ImageReference(_)
                ),
                "image restée : {n:?}"
            );
            stack.extend(n.children().into_iter().flatten());
        }
        let (long, cut) = safe_markdown(&"a".repeat(MD_MAX + 10));
        assert!(cut);
        assert_eq!(long.len(), MD_MAX);
    }

    fn actions(p: &crate::review::page::tests::P) -> Vec<v1::ReviewAction> {
        p.fake.sent(|m| match m {
            Method::ReviewAction(a) => Some(a.clone()),
            _ => None,
        })
    }

    /// « Fusionner… » : confirmé (« Fusionner #412 dans main ? »), Entrée sur la confirmation ne fusionne
    /// pas (le focus n'est pas sur le bouton destructeur) ; « Fusionner » envoie la méthode choisie et la
    /// tête lue.
    #[gpui::test]
    fn merge_sends_expected_head(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        click(cx, &p, "review-tab-conversation");
        click(cx, &p, "review-method-squash");
        click(cx, &p, "review-merge");
        let asked = crate::source_control::tests::confirms();
        assert_eq!(
            asked.last().unwrap().0,
            "Squash et fusionner #412 dans main ?"
        );
        let mut vcx = crate::windows::tests::frame(cx, p.win.1);
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(actions(&p).is_empty(), "Entrée ne fusionne pas");
        // Le banc ne donne pas le focus clavier au dialogue : Entrée n'y fait rien (le focus initial sur
        // « Annuler » est démontré dans `source_control::confirm`).
        if !painted(cx, &p, "scm-confirm-ok") {
            click(cx, &p, "review-merge");
        }
        click(cx, &p, "scm-confirm-ok");
        until(cx, "fusion envoyée", |_| !actions(&p).is_empty());
        let a = actions(&p).remove(0);
        assert_eq!(a.kind(), K::Merge);
        assert_eq!(
            (
                a.project_id.as_str(),
                a.number,
                a.merge_method.as_str(),
                a.expected_head.as_str()
            ),
            ("p-lab", 412, "squash", HEAD)
        );
        assert_eq!(a.expected_base, "main");
    }

    /// Sans diff ouvert, rien ne s'approuve ni ne se fusionne : la page dit d'ouvrir « Fichiers ».
    #[gpui::test]
    fn approve_needs_the_diff(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let _ = loaded(cx, &p);
        assert!(painted(cx, &p, "review-diff-unseen"));
        click(cx, &p, "review-approve");
        cx.run_until_parked();
        assert!(actions(&p).is_empty());
    }

    /// Demander des changements et rebaser suivent la même porte qu'approuver : sans diff ouvert, rien
    /// n'est envoyé, et « Rebaser la branche… » ne demande rien.
    #[gpui::test]
    fn request_changes_and_rebase_need_the_diff(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.needs_rebase = true;
        let p = page_fake(cx, LEAF, r);
        let page = loaded(cx, &p);
        click(cx, &p, "review-tab-conversation");
        let before = crate::source_control::tests::confirms().len();
        click(cx, &p, "review-rebase");
        assert_eq!(crate::source_control::tests::confirms().len(), before);
        page.update(cx, |pg, cx| {
            for kind in [K::RequestChanges, K::Rebase] {
                let mut req = pg.req(kind);
                req.body = "à revoir".into();
                pg.send(req, None, cx);
            }
        });
        cx.run_until_parked();
        assert!(actions(&p).is_empty(), "{:?}", actions(&p));
    }

    /// Rebase GitLab demandé : asynchrone (202), la relecture voit encore l'ancienne tête ; la page dit
    /// « Rebase en cours » au lieu de reproposer « Rebaser la branche… » sur cette tête.
    #[gpui::test]
    fn rebase_in_progress_shown(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.needs_rebase = true;
        let p = page_fake(cx, LEAF, r);
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        click(cx, &p, "review-tab-conversation");
        click(cx, &p, "review-rebase");
        click(cx, &p, "scm-confirm-ok");
        crate::daemon_link::tests::until(cx, "rebase envoyé", |_| !actions(&p).is_empty());
        cx.run_until_parked();
        assert!(painted(cx, &p, "review-rebasing"));
        assert!(!painted(cx, &p, "review-rebase"));
    }

    /// Base non vérifiable (`base_unverified`) : la page le dit au lieu de renvoyer à « Fichiers », et
    /// « Fichiers » ne promet pas de récupération.
    #[gpui::test]
    fn unverified_base_explained(cx: &mut TestAppContext) {
        let mut r = review(false);
        (r.head_ref, r.base_ref, r.base_ref_sha) = Default::default();
        r.base_unverified = true;
        let p = page_fake(cx, LEAF, r);
        let _ = loaded(cx, &p);
        assert!(painted(cx, &p, "review-base-unverified"));
        assert!(!painted(cx, &p, "review-diff-unseen"));
        click(cx, &p, "review-tab-files");
        assert!(painted(cx, &p, "review-base-unverified"));
    }

    /// Une réponse (ou un commentaire) en cours d'envoi ne part pas deux fois : le deuxième clic ne fait
    /// rien tant que le premier n'a pas répondu ; une autre action passe.
    #[gpui::test]
    fn no_double_send(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        page.update(cx, |pg, cx| {
            let mut reply = pg.req(K::Reply);
            (reply.thread_id, reply.body) = ("t1".into(), "ma réponse".into());
            let mut comment = pg.req(K::Comment);
            comment.body = "mon commentaire".into();
            pg.send(reply.clone(), None, cx);
            pg.send(reply, None, cx);
            pg.send(comment, None, cx);
        });
        until(cx, "envoyés", |_| actions(&p).len() >= 2);
        cx.run_until_parked();
        // Les deux envois partent chacun dans sa tâche : leur ordre d'arrivée au faux n'est pas garanti.
        let kinds: Vec<K> = actions(&p).iter().map(|a| a.kind()).collect();
        let count = |k: K| kinds.iter().filter(|&&x| x == k).count();
        assert_eq!(
            (kinds.len(), count(K::Reply), count(K::Comment)),
            (2, 1, 1),
            "{kinds:?}"
        );
    }

    /// « head moved » : la page relit puis redemande une action hors de la porte « diff vu » (fermer) ;
    /// jamais une action de la porte (approuver), que la nouvelle tête, pas encore vue, refuserait.
    #[gpui::test]
    fn head_moved_reasks_only_ungated(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        let _ = files_loaded(cx, &p, &page);
        click(cx, &p, "review-tab-conversation");
        let moved = || crate::source_control::tests::refused("forge_head_moved", "head moved");
        for (kind, title) in [
            (K::Approve, "Approuver #412 ?"),
            (K::Close, "Fermer #412 sans la fusionner ?"),
        ] {
            crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
            let reads = page.read_with(cx, |pg, _| pg.reads);
            (p.fake.replies.lock().unwrap())
                .entry("ReviewAction".into())
                .or_default()
                .push_back(moved());
            page.update(cx, |pg, cx| {
                let ask = Ask {
                    req: pg.req(kind),
                    title: title.into(),
                    ok: "OK",
                };
                pg.send(ask.req.clone(), Some(ask), cx);
            });
            until(cx, "relue", |cx| {
                painted(cx, &p, "review-page");
                page.read_with(cx, |pg, _| pg.reads > reads)
            });
            painted(cx, &p, "review-page");
            cx.run_until_parked();
            painted(cx, &p, "review-page");
            let asked: Vec<String> = crate::source_control::tests::confirms()
                .into_iter()
                .map(|c| c.0)
                .collect();
            match kind {
                K::Close => assert_eq!(asked, [title], "redemandée"),
                _ => assert!(asked.is_empty(), "{asked:?}"),
            }
        }
    }

    /// Réponse refusée : son texte reste dans le champ, jamais perdu.
    #[gpui::test]
    fn failed_reply_keeps_text(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let page = loaded(cx, &p);
        click(cx, &p, "review-reply-0");
        let input = page.read_with(cx, |pg, _| pg.convo.replies.get("t1").cloned().unwrap());
        let mut vcx = crate::windows::tests::frame(cx, p.win.1);
        vcx.update(|w, cx| input.update(cx, |s, cx| s.set_value("ma réponse", w, cx)));
        p.fake
            .replies
            .lock()
            .unwrap()
            .entry("ReviewAction".into())
            .or_default()
            .push_back(crate::source_control::tests::refused(
                "forge_offline",
                "offline",
            ));
        click(cx, &p, "review-reply-send-0");
        until(cx, "refus", |_| !actions(&p).is_empty());
        cx.run_until_parked();
        let kept = page.read_with(cx, |pg, cx| {
            pg.convo
                .replies
                .get("t1")
                .map(|i| i.read(cx).value().to_string())
        });
        assert_eq!(kept.as_deref(), Some("ma réponse"));
    }

    /// Plus de 30 fils, aucun commentaire : « Afficher plus » des fils montre les suivants ; un fil sans
    /// identifiant n'offre pas « Répondre ».
    #[gpui::test]
    fn threads_past_thirty_reachable(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.comments.clear();
        let one = r.threads[0].clone();
        r.threads = (0..35)
            .map(|i| v1::ReviewThread {
                id: if i == 34 {
                    String::new()
                } else {
                    format!("t{i}")
                },
                ..one.clone()
            })
            .collect();
        let p = page_fake(cx, LEAF, r);
        let _ = loaded(cx, &p);
        let page = crate::review::page::tests::page(cx, &p);
        // Fenêtre assez haute pour que le bouton, sous 30 fils, soit à l'écran.
        let vcx = crate::windows::tests::frame(cx, p.win.1);
        vcx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(9000.)));
        vcx.run_until_parked();
        let shown = |cx: &mut TestAppContext| page.read_with(cx, |pg, _| pg.convo.threads_shown);
        assert_eq!(shown(cx), 30);
        click(cx, &p, "review-threads-more");
        assert_eq!(shown(cx), 60);
        assert!(painted(cx, &p, "review-thread-card-34"));
        assert!(!painted(cx, &p, "review-reply-34"));
    }

    /// Brouillon : aucune fusion offerte (l'hébergeur la refuse).
    #[gpui::test]
    fn no_merge_on_draft(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.summary.as_mut().unwrap().state = "draft".into();
        let p = page_fake(cx, LEAF, r);
        let _ = loaded(cx, &p);
        assert!(painted(cx, &p, "review-ready"));
        assert!(!painted(cx, &p, "review-merge"));
    }

    /// Fil d'une PR qui n'est pas d'un fork : ses commentaires restent écrits par d'autres, donc l'aperçu
    /// du texte exact d'abord, rien tapé avant « Envoyer ».
    #[gpui::test]
    fn thread_send_always_previews(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let _ = loaded(cx, &p);
        click(cx, &p, "review-thread-send-0");
        until(cx, "aperçu", |cx| painted(cx, &p, "review-preview-send"));
        let typed = p.fake.sent(|m| match m {
            Method::TerminalInput(i) => Some(i.data.clone()),
            _ => None,
        });
        assert!(typed.is_empty(), "rien avant « Envoyer »");
        assert!(!crate::review::panel::PREVIEW_NOTE.contains("fork"));
    }

    /// Lien d'un texte de l'hébergeur : la confirmation montre l'hôte analysé (punycode), en titre, puis
    /// le reste ; un lien à identifiant est refusé, sans « Ouvrir ».
    #[gpui::test]
    fn link_confirm_shows_parsed_host(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let mut vcx = crate::windows::tests::frame(cx, p.win.1);
        vcx.update(|w, cx| confirm_link("https://\u{0430}pple.com/a?b=1", w, cx));
        vcx.update(|w, cx| confirm_link("https://github.com@evil.example/x", w, cx));
        vcx.update(|w, cx| confirm_link("https://u:p@github.com/x", w, cx));
        vcx.run_until_parked();
        let asked = crate::source_control::tests::confirms();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0].0, "Ouvrir un lien vers https://xn--pple-43d.com ?");
        assert_eq!(asked[0].1, "/a?b=1");
        let toasts = crate::source_control::tests::toasts();
        assert_eq!(
            toasts
                .iter()
                .filter(|t| t.starts_with("Lien refusé"))
                .count(),
            2,
            "{toasts:?}"
        );
        // Le toast d'un refus : une ligne bornée, identifiant masqué.
        let long = format!("https://u:secret@github.com/{}", "a".repeat(4000));
        vcx.update(|w, cx| confirm_link(&long, w, cx));
        let toasts = crate::source_control::tests::toasts();
        let last = toasts.last().unwrap();
        assert!(last.chars().count() <= 140, "{}", last.chars().count());
        assert!(!last.contains("secret"), "{last}");
    }

    /// Méthodes offertes : celles du dépôt seulement ; sans droit de fusionner, aucune.
    #[gpui::test]
    fn merge_methods_follow_repo(cx: &mut TestAppContext) {
        let p = page_fake(cx, LEAF, review(false));
        let _ = loaded(cx, &p);
        assert!(painted(cx, &p, "review-method-merge"));
        assert!(painted(cx, &p, "review-method-squash"));
        assert!(!painted(cx, &p, "review-method-rebase"));
    }

    /// Sans droit de fusionner : ni méthodes ni « Fusionner ».
    #[gpui::test]
    fn no_merge_without_right(cx: &mut TestAppContext) {
        let mut r = review(false);
        r.can_merge = false;
        let p = page_fake(cx, LEAF, r);
        let _ = loaded(cx, &p);
        assert!(painted(cx, &p, "review-conversation"));
        assert!(!painted(cx, &p, "review-merge"));
        assert!(!painted(cx, &p, "review-method-merge"));
    }
}
