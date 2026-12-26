//! Glisser-déposer du graphe (spec J5 §5.11) : une branche locale glissée sur une ligne ou une étiquette
//! ouvre au pointeur un menu « Fusionner », « Rebaser », « Annuler », avec l'aperçu de la fusion. Rien ne
//! s'exécute sans un choix, et un choix passe par le plan des actions (`menu::run`).

use gpui::{
    App, AppContext as _, Context, DismissEvent, Entity, Focusable as _, InteractiveElement as _,
    ParentElement as _, Pixels, Point, Styled as _, Subscription, Window, anchored, deferred, div,
    px,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use super::actions::{Act, GraphAction, short, shown};
use super::{GraphView, hex, menu};
use crate::source_control::error_text;
use crate::tab_drag::{Pressed, started};

/// Branche locale glissée depuis son étiquette : nom complet, sha de la ligne vue. `origin` : le point
/// de l'appui, partagé avec la vue (gpui fige la charge au rendu, avant l'appui). Jamais de
/// charge externe : le glisser ne sort pas de la fenêtre.
#[derive(Clone)]
pub(crate) struct DraggedBranch {
    pub full: String,
    pub sha: Vec<u8>,
    pub origin: Pressed,
}

impl DraggedBranch {
    /// Le glisser a franchi `DRAG_START` à `position`.
    pub(crate) fn started(&self, position: Point<Pixels>) -> bool {
        started(self.origin.get().1, position)
    }
}

/// Choix du menu d'un dépôt : son libellé.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DropChoice {
    Merge(String),
    Rebase(String),
    Cancel,
}

impl DropChoice {
    pub(crate) fn label(&self) -> &str {
        match self {
            DropChoice::Merge(l) | DropChoice::Rebase(l) => l,
            DropChoice::Cancel => "Annuler",
        }
    }
}

/// Menu du dépôt de la branche `a` sur la branche `b` de la ligne `onto_sha`, ou sur cette ligne sans
/// branche locale (`None`) : rebaser seulement. Noms déjà échappés.
pub(crate) fn drop_menu(a: &str, b: Option<&str>, onto_sha: &str) -> Vec<DropChoice> {
    match b {
        Some(b) => vec![
            DropChoice::Merge(format!("Fusionner {a} dans {b}")),
            DropChoice::Rebase(format!("Rebaser {a} sur {b}")),
            DropChoice::Cancel,
        ],
        None => vec![
            DropChoice::Rebase(format!("Rebaser {a} sur {}", short(onto_sha))),
            DropChoice::Cancel,
        ],
    }
}

/// Ligne d'aperçu tant que le démon calcule.
pub(crate) const COMPUTING: &str = "Calcul de l'aperçu…";

/// Ligne d'aperçu d'une réponse à `GitMergePreview`.
pub(crate) fn preview_text(got: &Result<v1::MergePreview, ClientError>) -> String {
    match got {
        Ok(p) if p.clean => "Sans conflit".into(),
        Ok(p) => match (p.conflicted.len(), p.truncated) {
            (n, true) => format!("Plus de {n} fichiers en conflit probable"),
            (0, false) => "Conflit probable".into(),
            (1, false) => "1 fichier en conflit probable".into(),
            (n, false) => format!("{n} fichiers en conflit probable"),
        },
        // `merge_preview_unavailable` compris : un seul texte par code, celui de `error_text`.
        Err(e) => error_text(e),
    }
}

/// Menu ouvert par un dépôt : au point `at`, son aperçu ; `seq` écarte la réponse d'un dépôt d'avant.
pub(crate) struct DropMenu {
    pub(crate) menu: Entity<PopupMenu>,
    at: Point<Pixels>,
    pub(crate) preview: String,
    seq: u64,
    /// Libellés des choix (tests).
    #[cfg(test)]
    pub(crate) choices: Vec<String>,
    _dismiss: Subscription,
}

impl GraphView {
    /// `d` lâchée sur la ligne `onto` (sha vu), dont la première branche locale est `b` (ou l'étiquette
    /// `b` visée). Sous `DRAG_START` : un clic sur sa ligne. Sur sa propre ligne : rien. Sinon le menu,
    /// au pointeur.
    pub(crate) fn dropped(
        &mut self,
        d: &DraggedBranch,
        onto: Vec<u8>,
        b: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !d.started(window.mouse_position()) {
            if let Some(ix) = self.cache.index_of(&d.sha) {
                window.focus(&self.focus, cx);
                self.select(ix as usize, cx);
            }
            return;
        }
        if onto == d.sha {
            return;
        }
        let (a, sha) = (d.full.clone(), hex(&d.sha));
        let onto = hex(&onto);
        let choices = drop_menu(&shown(&a), b.as_deref().map(shown).as_deref(), &onto);
        let act = |c: &DropChoice| match (c, &b) {
            (DropChoice::Merge(_), Some(b)) => Some(GraphAction::MergeInto {
                source: sha.clone(),
                target_branch: b.clone(),
            }),
            (DropChoice::Rebase(_), _) => Some(GraphAction::RebaseOnto {
                branch: a.clone(),
                onto: onto.clone(),
            }),
            _ => None,
        };
        let weak = cx.entity().downgrade();
        let focus = self.focus.clone();
        let items: Vec<(String, Option<GraphAction>)> = (choices.iter())
            .map(|c| (c.label().to_owned(), act(c)))
            .collect();
        #[cfg(test)]
        let labels = items.iter().map(|(l, _)| l.clone()).collect();
        let line = weak.clone();
        let menu = PopupMenu::build(window, cx, move |mut m, _, _| {
            m = m.action_context(focus).item(
                PopupMenuItem::element(move |_, cx| {
                    let text = (line.upgrade())
                        .and_then(|v| v.read(cx).drop.as_ref().map(|d| d.preview.clone()))
                        .unwrap_or_default();
                    div()
                        .debug_selector(|| "graph-drop-preview".into())
                        .text_color(cx.theme().muted_foreground)
                        .child(text)
                })
                .disabled(true),
            );
            for (label, action) in items {
                let view = weak.clone();
                m = m.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    if let Some(a) = action.clone() {
                        menu::run(view.clone(), Act::Do(a), window, cx);
                    }
                }));
            }
            m
        });
        let dismiss = cx.subscribe_in(&menu, window, |v, _, _: &DismissEvent, _, cx| {
            v.drop = None;
            cx.notify();
        });
        window.focus(&menu.focus_handle(cx), cx);
        self.drop_seq += 1;
        let seq = self.drop_seq;
        self.drop = Some(DropMenu {
            menu,
            at: window.mouse_position(),
            preview: COMPUTING.into(),
            seq,
            #[cfg(test)]
            choices: labels,
            _dismiss: dismiss,
        });
        cx.notify();
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return self.previewed(seq, "Aperçu indisponible".into(), cx);
        };
        let req = v1::GitMergePreview {
            workspace_id: self.space.clone(),
            ours: onto,
            theirs: sha,
        };
        let task = crate::sidebar::call(cx, async move { conn.git_merge_preview(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| v.previewed(seq, preview_text(&got), cx))
                .ok();
        })
        .detach();
    }

    /// Aperçu `text` du dépôt `seq`, s'il est encore ouvert.
    fn previewed(&mut self, seq: u64, text: String, cx: &mut Context<Self>) {
        if let Some(d) = self.drop.as_mut().filter(|d| d.seq == seq) {
            d.preview = text;
            cx.notify();
        }
    }

    /// Menu du dépôt, posé au pointeur par-dessus tout.
    pub(crate) fn render_drop(&self) -> Option<impl gpui::IntoElement> {
        let d = self.drop.as_ref()?;
        let place = anchored().position(d.at).snap_to_window_with_margin(px(8.));
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(deferred(place.child(d.menu.clone()))),
        )
    }
}

/// Aperçu sous la souris d'une branche glissée : vide jusqu'à `DRAG_START` (celui des onglets).
pub(crate) fn preview(d: &DraggedBranch, cx: &mut App) -> Entity<crate::tab_drag::Preview> {
    let (title, pressed) = (shown(&d.full).into(), d.origin.clone());
    cx.new(|_| crate::tab_drag::Preview { title, pressed })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0";

    fn labels(choices: &[DropChoice]) -> Vec<&str> {
        choices.iter().map(DropChoice::label).collect()
    }

    /// Sur une branche : fusionner, rebaser, annuler ; sur une ligne sans branche locale : rebaser sur
    /// le sha abrégé, annuler.
    #[test]
    fn drop_menu_choices() {
        assert_eq!(
            labels(&drop_menu("feat", Some("main"), SHA)),
            [
                "Fusionner feat dans main",
                "Rebaser feat sur main",
                "Annuler"
            ]
        );
        assert_eq!(drop_menu("feat", Some("main"), SHA)[2], DropChoice::Cancel);
        assert_eq!(
            labels(&drop_menu("feat", None, SHA)),
            ["Rebaser feat sur a1b2c3d", "Annuler"]
        );
    }

    /// Lignes d'aperçu : sans conflit, N fichiers (singulier, tronqué), indisponible (non approuvé,
    /// délai) ; un autre refus : le texte français de J5a.
    #[test]
    fn preview_lines() {
        let ok = |clean, n: usize, truncated| {
            preview_text(&Ok(v1::MergePreview {
                clean,
                conflicted: (0..n).map(|i| format!("f{i}")).collect(),
                truncated,
            }))
        };
        assert_eq!(ok(true, 0, false), "Sans conflit");
        assert_eq!(ok(false, 3, false), "3 fichiers en conflit probable");
        assert_eq!(ok(false, 1, false), "1 fichier en conflit probable");
        assert_eq!(
            ok(false, 5000, true),
            "Plus de 5000 fichiers en conflit probable"
        );
        let refused = |code: &str, message: &str| {
            preview_text(&Err(ClientError::Daemon(v1::Error {
                code: code.into(),
                message: message.into(),
            })))
        };
        assert_eq!(
            refused(
                "merge_preview_unavailable",
                "Preview unavailable: local configuration not approved"
            ),
            "Aperçu indisponible : configuration locale non approuvée"
        );
        assert_eq!(
            refused(
                "merge_preview_unavailable",
                "Preview unavailable: timed out"
            ),
            "Aperçu indisponible"
        );
        // Un seul texte par code : le toast d'une autre vue dit la même chose que la ligne d'aperçu.
        for message in [
            "Preview unavailable: timed out",
            "Preview unavailable: local configuration not approved",
        ] {
            let e = ClientError::Daemon(v1::Error {
                code: "merge_preview_unavailable".into(),
                message: message.into(),
            });
            assert_eq!(
                error_text(&e),
                refused("merge_preview_unavailable", message)
            );
        }
        let other = ClientError::Daemon(v1::Error {
            code: "git_config_unknown".into(),
            message: String::new(),
        });
        assert_eq!(refused("git_config_unknown", ""), error_text(&other));
    }
}
