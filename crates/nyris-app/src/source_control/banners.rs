//! Bandeaux du panneau « Modifications » (spec J5 §5.6) : opération en cours (continuer, passer,
//! abandonner), dépôt non approuvé, états vides (aucun changement, pas un dépôt git, trop de
//! changements, git trop ancien) ; et le repli des conflits de J5a (ouvrir, marquer résolu, garder un
//! côté), en attendant la vue à 3 volets de J5b.

use gpui::{AnyElement, App, div, prelude::*};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_ui::zoom::scaled;

use super::{note, operation_step};
use crate::terminal::hyperlink::display;

/// État vide d'un dépôt propre.
pub(crate) const CLEAN: &str = "Aucun changement";
/// Espace dossier : rien d'autre, pas de bouton (décision 24).
pub(crate) const NOT_REPO: &str = "Pas un dépôt git";
pub(crate) const TOO_OLD: &str = "Git trop ancien";
/// Lien de « Installer git ».
pub(crate) const GIT_DOWNLOAD: &str = "https://git-scm.com/downloads";

/// « Dernière récupération : il y a 12 min » ; `fetched_at` en ms, 0 : « jamais ».
pub(crate) fn fetched_text(fetched_at: i64, now: i64) -> String {
    let ago = match (now - fetched_at).max(0) / 1000 {
        _ if fetched_at <= 0 => "jamais".to_owned(),
        s if s < 60 => "à l'instant".to_owned(),
        s if s < 3600 => format!("il y a {} min", s / 60),
        s if s < 86_400 => format!("il y a {} h", s / 3600),
        s => format!("il y a {} j", s / 86_400),
    };
    format!("Dernière récupération : {ago}")
}

/// Maintenant, en ms depuis l'époque Unix.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// « Trop de changements (N) ».
pub(crate) fn too_many(total: u32) -> String {
    format!("Trop de changements ({total})")
}

/// « Rebase en cours (3/7) — 2 conflits ». `am` (hors des quatre de la spec) : « Application de
/// patchs en cours ».
pub(crate) fn operation_text(op: &v1::GitOperationState, conflicts: usize) -> String {
    let name = match op.kind.as_str() {
        "merge" => "Fusion en cours",
        "rebase" => "Rebase en cours",
        "cherry_pick" => "Cherry-pick en cours",
        "revert" => "Revert en cours",
        "am" => "Application de patchs en cours",
        _ => "Opération git en cours",
    };
    let mut text = name.to_owned();
    if op.total > 0 {
        text.push_str(&format!(" ({}/{})", op.step, op.total));
    }
    match conflicts {
        0 => {}
        1 => text.push_str(" — 1 conflit"),
        n => text.push_str(&format!(" — {n} conflits")),
    }
    text
}

/// « Passer » : rebase et cherry-pick seulement.
pub(crate) fn can_skip(kind: &str) -> bool {
    matches!(kind, "rebase" | "cherry_pick")
}

/// Configuration exécutable relevée et pas approuvée.
pub(crate) fn untrusted(trust: &v1::GitTrust) -> bool {
    !trust.approved && !(trust.hooks.is_empty() && trust.keys.is_empty())
}

/// « Marqueurs de conflit restants dans <fichier> » : refus de « Marquer résolu » (le démon dit
/// `conflict markers left in <f>`).
pub(crate) fn markers_left(e: &ClientError) -> Option<String> {
    let ClientError::Daemon(d) = e else {
        return None;
    };
    let file = d
        .message
        .strip_prefix("conflict markers left in ")
        .filter(|_| d.code == "conflicts")?;
    Some(format!(
        "Marqueurs de conflit restants dans {}",
        display(file)
    ))
}

/// Bandeau d'un panneau : fond discret, bordure, texte puis boutons.
fn banner(id: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    v_flex()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .mx(scaled(8., cx))
        .my(scaled(4., cx))
        .px(scaled(8., cx))
        .py(scaled(6., cx))
        .gap(scaled(4., cx))
        .rounded(scaled(4., cx))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .text_sm()
}

/// « Git trop ancien », ce que le démon a trouvé, et « Installer git ».
pub(crate) fn too_old(detail: String, cx: &App) -> AnyElement {
    v_flex()
        .child(note("scm-too-old", TOO_OLD, cx))
        .child(note("scm-too-old-detail", detail, cx))
        .child(
            div().px(scaled(12., cx)).child(
                Button::new("scm-install-git")
                    .label("Installer git")
                    .small()
                    .debug_selector(|| "scm-install-git".into())
                    .on_click(|_, _, cx| cx.open_url(GIT_DOWNLOAD)),
            ),
        )
        .into_any_element()
}

/// « Dépôt non approuvé » — « Ce dépôt lance des commandes », [Voir] [Approuver] : les deux ouvrent
/// la boîte, sans geste à relancer.
pub(crate) fn untrusted_banner(space: &str, cx: &App) -> impl IntoElement + use<> {
    let button = |id: &'static str, label: &'static str| {
        let space = space.to_owned();
        Button::new(id)
            .label(label)
            .xsmall()
            .debug_selector(move || id.into())
            .on_click(move |_, window, cx| super::trust_dialog::open(&space, None, window, cx))
    };
    banner("scm-untrusted", cx)
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Dépôt non approuvé"),
        )
        .child(div().child("Ce dépôt lance des commandes"))
        .child(
            h_flex()
                .gap(scaled(4., cx))
                .child(button("scm-untrusted-view", "Voir").ghost())
                .child(button("scm-untrusted-approve", "Approuver")),
        )
}

/// « Rebase en cours (3/7) — 2 conflits » avec Continuer, Passer (rebase, cherry-pick), Abandonner ;
/// plus aucun conflit : Continuer mis en avant (plein, les autres discrets).
pub(crate) fn operation_banner(
    space: &str,
    op: &v1::GitOperationState,
    conflicts: usize,
    busy: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let button = |id: &'static str, label: &'static str, kind: v1::GitRefKind| {
        let space = space.to_owned();
        Button::new(id)
            .label(label)
            .xsmall()
            .disabled(busy)
            .debug_selector(move || id.into())
            .on_click(move |_, window, cx| operation_step(&space, kind, window, cx))
    };
    let resume = button("scm-op-continue", "Continuer", v1::GitRefKind::Continue);
    let resume = if conflicts == 0 {
        resume
    } else {
        resume.ghost()
    };
    banner("scm-op-banner", cx)
        .child(div().child(operation_text(op, conflicts)))
        .child(
            h_flex()
                .gap(scaled(4., cx))
                .child(resume)
                .when(can_skip(&op.kind), |el| {
                    el.child(button("scm-op-skip", "Passer", v1::GitRefKind::Skip).ghost())
                })
                .child(button("scm-op-abort", "Abandonner", v1::GitRefKind::Abort).ghost()),
        )
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::super::tests::{
        click, confirms, entry, git_fake, opened, painted, refused, select, set_snapshot,
        set_status, toasts,
    };
    use super::*;
    use crate::daemon_link::tests::until;
    use crate::windows::tests::frame;

    fn op(kind: &str, step: u32, total: u32) -> v1::GitOperationState {
        v1::GitOperationState {
            kind: kind.into(),
            step,
            total,
            current_label: "main".into(),
            incoming_label: "feature".into(),
        }
    }

    fn conflict(path: &str) -> v1::GitEntry {
        v1::GitEntry {
            conflict: "UU".into(),
            ..entry(path, "U", "U")
        }
    }

    fn ref_ops(fake: &crate::daemon_link::tests::Fake) -> Vec<i32> {
        fake.sent(|m| match m {
            Method::GitRefOp(r) => Some(r.kind),
            _ => None,
        })
    }

    /// Textes exacts ; une fusion n'a pas « Passer » ; le dernier conflit résolu, Continuer est mis en
    /// avant ; Abandonner envoie `GitRefOp { ABORT }`.
    #[gpui::test]
    fn operation_banner_texts(cx: &mut TestAppContext) {
        assert_eq!(
            operation_text(&op("rebase", 3, 7), 2),
            "Rebase en cours (3/7) — 2 conflits"
        );
        assert_eq!(
            operation_text(&op("merge", 0, 0), 1),
            "Fusion en cours — 1 conflit"
        );
        assert_eq!(
            operation_text(&op("cherry_pick", 0, 0), 0),
            "Cherry-pick en cours"
        );
        assert_eq!(
            operation_text(&op("revert", 1, 2), 0),
            "Revert en cours (1/2)"
        );
        assert!(can_skip("rebase") && can_skip("cherry_pick"));
        assert!(!can_skip("merge") && !can_skip("revert"));

        let fake = git_fake(cx);
        let mut status = set_status(&fake, vec![conflict("a.md")]);
        status.operation = Some(op("merge", 0, 0));
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-op-banner").is_some());
        assert!(vcx.debug_bounds("scm-op-continue").is_some());
        assert!(
            vcx.debug_bounds("scm-op-skip").is_none(),
            "fusion : pas de Passer"
        );
        click(&mut vcx, "scm-op-abort");
        // Destructif : confirmé, et dit sans annulation (spec J5 §5.12, aucune ligne au journal).
        let (title, text) = confirms().pop().expect("confirmation");
        assert_eq!(title, "Abandonner l'opération en cours ?");
        assert!(text.ends_with("sans annulation"), "{text}");
        assert!(ref_ops(&fake).is_empty(), "rien avant la confirmation");
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "abandon", |_| {
            ref_ops(&fake) == [v1::GitRefKind::Abort as i32]
        });
    }

    /// Ligne de conflit : « Ouvrir » (bouton) ouvre la vue de conflit ; Alt-Entrée passe un type inerte
    /// à l'éditeur du système ; « Marquer résolu » refusé (marqueurs) : un toast qui nomme le fichier ;
    /// « Garder l'entrant » : `GitStage { take: INCOMING }`, libellé complet (côté et fichier) dans
    /// AccessKit, atteint au clavier.
    #[gpui::test]
    fn open_opens_conflict_view(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lab");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.md"), "<<<<<<< ours\n").unwrap();
        std::fs::write(root.join("b.rs"), "<<<<<<< ours\n").unwrap();
        let fake = git_fake(cx);
        set_snapshot(&fake, |snap| {
            let lab = snap.workspaces.iter_mut().find(|w| w.id == "lab").unwrap();
            lab.path = root.to_string_lossy().into_owned();
        });
        let mut status = set_status(&fake, vec![conflict("a.md"), conflict("b.rs")]);
        status.operation = Some(op("merge", 0, 0));
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let _ = painted(cx, &o);
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-open:conflicts:a.md");
        until(cx, "vue de conflit", |cx| {
            conflict_views(cx, &o) == ["a.md".to_owned()]
        });

        // Alt-Entrée : l'éditeur de texte du système (`open -t`, jamais lancé), source comprise ;
        // ailleurs que sur macOS, montré.
        super::super::list::LAUNCHED.with(|l| l.borrow_mut().clear());
        let mut vcx = frame(cx, o.win.1);
        select(&mut vcx, &o, "conflicts:b.rs");
        vcx.dispatch_action(super::super::list::OpenInSystemEditor);
        let want = root.join("b.rs").canonicalize().unwrap();
        if cfg!(target_os = "macos") {
            let launched = super::super::list::LAUNCHED.with(|l| l.borrow_mut().pop());
            let want = want.to_string_lossy().into_owned();
            assert_eq!(
                launched,
                Some(vec!["/usr/bin/open".into(), "-t".into(), want])
            );
            assert_eq!(vcx.opened_path(), None, "jamais l'ouvreur par défaut");
        } else {
            let revealed = crate::terminal::hyperlink::tests::REVEALED.with(|r| r.take());
            assert_eq!(revealed, Some(want), "b.rs (source) montré");
        }
        assert_eq!(conflict_views(cx, &o), ["a.md".to_owned()]);

        fake.reply(
            "GitStage",
            refused("conflicts", "conflict markers left in a.md"),
        );
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-toggle:conflicts:a.md");
        until(cx, "toast", |_| {
            toasts().contains(&"Marqueurs de conflit restants dans a.md".to_owned())
        });
        let error = cx
            .update(|cx| super::super::model_of("lab", cx).and_then(|m| m.read(cx).error.clone()));
        assert_eq!(error, None, "un toast, pas la ligne d'erreur");

        let takes = |fake: &crate::daemon_link::tests::Fake| {
            fake.sent(|m| match m {
                Method::GitStage(s) if s.take != 0 => Some((s.paths.clone(), s.take)),
                _ => None,
            })
        };
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-take-incoming:conflicts:a.md");
        until(cx, "entrant", |_| takes(&fake).len() == 1);
        assert_eq!(
            takes(&fake)[0],
            (vec!["a.md".to_owned()], v1::ConflictSide::Incoming as i32)
        );

        // Clavier : Tab depuis la liste jusqu'à « Garder l'actuel », Entrée.
        let mut vcx = painted(cx, &o);
        vcx.simulate_accessibility_activation();
        let panel = o.panel.clone();
        vcx.update(|window, cx| panel.update(cx, |p, cx| window.focus(&p.list_focus, cx)));
        let current = "Garder l'actuel (main) pour a.md";
        let mut reached = false;
        for _ in 0..60 {
            vcx.simulate_keystrokes("tab");
            let mut f = frame(cx, o.win.1);
            let (nodes, focus) = a11y_tree(&mut f);
            let label = focus
                .and_then(|k| nodes.get(&k).cloned())
                .and_then(|n| n["aria"]["label"].as_str().map(str::to_owned));
            if label.as_deref() == Some(current) {
                reached = true;
                // Appui puis relâche : le clic clavier natif d'un bouton vient au relâchement.
                let enter = gpui::Keystroke::parse("enter").unwrap();
                f.simulate_event(gpui::KeyDownEvent {
                    keystroke: enter.clone(),
                    is_held: false,
                    prefer_character_input: false,
                });
                f.simulate_event(gpui::KeyUpEvent { keystroke: enter });
                break;
            }
        }
        assert!(reached, "« {current} » atteint au clavier");
        until(cx, "actuel", |_| takes(&fake).len() == 2);
        assert_eq!(takes(&fake)[1].1, v1::ConflictSide::Current as i32);

        // Espace sur le bouton qui a le focus : son clic, pas « indexer » de la ligne.
        let mut f = frame(cx, o.win.1);
        let space = gpui::Keystroke::parse("space").unwrap();
        f.simulate_event(gpui::KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        f.simulate_event(gpui::KeyUpEvent { keystroke: space });
        until(cx, "actuel, espace", |_| takes(&fake).len() == 3);
        assert_eq!(takes(&fake)[2].1, v1::ConflictSide::Current as i32);
        assert_eq!(
            fake.sent(|m| match m {
                Method::GitStage(s) if s.take == 0 => Some(()),
                _ => None,
            })
            .len(),
            1,
            "le seul GitStage sans côté : « Marquer résolu » ; ni Espace ni Entrée n'indexent la ligne"
        );
    }

    /// Les quatre états vides : textes exacts ; un espace dossier dit « Pas un dépôt git » sans
    /// bouton ; un dépôt propre dit sa dernière récupération.
    /// Feuilles `conflict` du document de `lab` : leurs chemins.
    fn conflict_views(
        cx: &mut TestAppContext,
        o: &crate::source_control::tests::Opened,
    ) -> Vec<String> {
        let doc = o.link.read_with(cx, |l, _| {
            l.docs()
                .find(|(n, _)| n.as_ref() == "ws:lab")
                .map(|(_, d)| d.clone())
        });
        let Some(doc) = doc else {
            return Vec::new();
        };
        doc.read_with(cx, |d, _| {
            let Some(d) = d.doc.as_ref() else {
                return Vec::new();
            };
            d.tabs
                .iter()
                .flat_map(|t| {
                    t.tree
                        .leaf_ids()
                        .into_iter()
                        .filter(|l| t.tree.view_kind(l) == Some("conflict"))
                        .filter_map(|l| {
                            t.tree
                                .view_extra(l)?
                                .get("path")?
                                .as_str()
                                .map(str::to_owned)
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        })
    }

    /// Entrée sur une ligne de conflit : sa vue de conflit (une seule, réactivée ensuite).
    #[gpui::test]
    fn enter_on_conflict_opens_view(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let mut status = set_status(&fake, vec![conflict("b.rs")]);
        status.operation = Some(op("merge", 0, 0));
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let _ = painted(cx, &o);
        for _ in 0..2 {
            let mut vcx = frame(cx, o.win.1);
            select(&mut vcx, &o, "conflicts:b.rs");
            vcx.simulate_keystrokes("enter");
            until(cx, "vue de conflit", |cx| {
                conflict_views(cx, &o) == ["b.rs".to_owned()]
            });
        }
    }

    #[gpui::test]
    fn empty_states(cx: &mut TestAppContext) {
        let now = 1_000_000_000_000;
        assert_eq!(CLEAN, "Aucun changement");
        assert_eq!(fetched_text(0, now), "Dernière récupération : jamais");
        assert_eq!(
            fetched_text(now - 12 * 60_000, now),
            "Dernière récupération : il y a 12 min"
        );
        assert_eq!(
            fetched_text(now - 20_000, now),
            "Dernière récupération : à l'instant"
        );
        assert_eq!(
            fetched_text(now - 3 * 3_600_000, now),
            "Dernière récupération : il y a 3 h"
        );
        assert_eq!(
            fetched_text(now - 2 * 86_400_000, now),
            "Dernière récupération : il y a 2 j"
        );
        assert_eq!(NOT_REPO, "Pas un dépôt git");
        assert_eq!(too_many(1234), "Trop de changements (1234)");
        assert_eq!(TOO_OLD, "Git trop ancien");

        let fake = git_fake(cx);
        let mut status = set_status(&fake, Vec::new());
        status.truncated = true;
        status.total = 1234;
        status.entries = vec![entry("a.rs", ".", "M")];
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-truncated").is_some());
        set_status(&fake, Vec::new());
        cx.update(|cx| super::super::reread("lab", cx));
        cx.run_until_parked();
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-clean").is_some());
        assert!(vcx.debug_bounds("scm-fetched").is_some());
        // L'espace devient un dossier : la note seule, sans « Réessayer ».
        set_snapshot(&fake, |snap| {
            let lab = snap.workspaces.iter_mut().find(|w| w.id == "lab").unwrap();
            lab.kind = "folder".into();
        });
        let projects = o.link.read_with(cx, |l, _| l.projects.clone());
        let snap = fake.snapshot.lock().unwrap().clone().unwrap();
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        cx.run_until_parked();
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-not-repo").is_some());
        assert!(vcx.debug_bounds("scm-retry").is_none());
        let _ = response::Result::Ok(v1::Empty {});
    }

    /// Le premier `GitWatch` rend `git_too_old` : un toast (une fois), et le panneau dit « Git trop
    /// ancien » avec « Installer git », qui ouvre la page de git.
    #[gpui::test]
    fn git_too_old_toast_and_state(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, Vec::new());
        let old = || refused("git_too_old", "Git 2.38 or newer required (found: 2.37.1)");
        for _ in 0..3 {
            fake.reply("GitWatch", old());
        }
        let o = opened(cx, &fake);
        let toast = "Git 2.38 ou plus récent requis (trouvé : 2.37.1)";
        until(cx, "toast", |_| toasts().iter().any(|t| t == toast));
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-too-old").is_some());
        click(&mut vcx, "scm-install-git");
        assert_eq!(vcx.opened_url().as_deref(), Some(GIT_DOWNLOAD));
        assert_eq!(
            toasts().iter().filter(|t| *t == toast).count(),
            1,
            "une fois par connexion"
        );
    }
}
