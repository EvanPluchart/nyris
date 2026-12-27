//! Commandes « Hébergeurs » de la palette et des menus (J5d, spec J5 §5.19) : la PR de l'espace de la
//! fenêtre, par les mêmes chemins que le panneau « Revue » (dialogue de création, page, relance liée à la
//! tête lue et confirmée, envoi des échecs) ; jamais un appel au démon sans eux.

use gpui::{App, Context, Window};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;

use super::{OLD_DAEMON, error_text, forge_of, kind, number, old_daemon, open_url, supported};
use crate::daemon_link::Link;
use crate::shell::Shell;
use crate::source_control::toast;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cmd {
    Create,
    Open,
    Browser,
    Refresh,
    Rerun,
    SendFailures,
    Hosts,
}

fn info(text: &str, cx: &mut App) {
    toast(Notification::info(text.to_owned()), text, cx);
}

/// `cmd` sur l'espace de la fenêtre de `shell`.
pub(crate) fn run(shell: &Shell, cmd: Cmd, window: &mut Window, cx: &mut Context<Shell>) {
    if old_daemon(cx) {
        return info(OLD_DAEMON, cx);
    }
    if !supported(cx) {
        return crate::terminal::view::offline_hint(cx);
    }
    let space = shell.current_space(cx);
    if cmd == Cmd::Hosts {
        let project = forge_of(&space, cx).map(|(p, _)| p).unwrap_or_default();
        return super::hosts::open(&project, &space, window, cx);
    }
    if space.is_empty() {
        return info("Ouvrez un espace pour voir sa revue", cx);
    }
    let Some((project, forge)) = forge_of(&space, cx) else {
        return info(super::panel::NO_FORGE, cx);
    };
    if forge.state == "git_trust_required" {
        return crate::source_control::trust_dialog::open(&space, None, window, cx);
    }
    if cmd == Cmd::Refresh {
        return refresh(&space, &project, cx);
    }
    let review = super::workspace_of(&space, cx)
        .and_then(|w| w.review)
        .filter(|r| matches!(r.state.as_str(), "open" | "draft"));
    let noun = super::create::noun(&forge.provider);
    let Some(pr) = review else {
        return match cmd {
            Cmd::Create => super::create::open(&space, &project, &forge, window, cx),
            _ => info(
                &format!("Aucune {noun} ouverte pour la branche de cet espace"),
                cx,
            ),
        };
    };
    match cmd {
        Cmd::Create => info(
            &format!(
                "{} {} déjà ouverte pour cette branche",
                kind(&pr.provider),
                number(&pr)
            ),
            cx,
        ),
        Cmd::Open => super::page::open_page(&space, &project, &forge, pr.number, &pr.title, cx),
        Cmd::Browser => {
            if !open_url(&pr.url, &forge.host, cx) {
                let text = format!(
                    "Adresse de la {} hors de l'hébergeur du projet : non ouverte",
                    kind(&pr.provider)
                );
                info(&text, cx);
            }
        }
        Cmd::Rerun | Cmd::SendFailures => failures(cmd, space, project, pr, window, cx),
        Cmd::Hosts | Cmd::Refresh => {}
    }
}

/// « Rafraîchir la revue » : `ForgeRefresh` de l'espace (le démon relit l'hébergeur et le dit par
/// `GitChanged`, qui fait relire le panneau) ; refus : un toast.
pub(crate) fn refresh(space: &str, project: &str, cx: &mut App) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let req = v1::ForgeRefresh {
        workspace_id: space.to_owned(),
        project_id: project.to_owned(),
    };
    let task = crate::sidebar::call(cx, async move { conn.forge_refresh(req).await });
    cx.spawn(async move |cx| {
        if let Err(e) = task.await {
            cx.update(|cx| {
                let text = error_text(&e);
                toast(Notification::error(text.clone()), &text, cx);
            });
        }
    })
    .detach();
}

/// Vérifications de la PR lues (`ChecksGet`), puis : relance des échecs confirmée et liée à la tête lue
/// (`Checks.head_sha`), ou envoi de leurs journaux au terminal de l'espace.
fn failures(
    cmd: Cmd,
    space: String,
    project: String,
    pr: v1::ReviewSummary,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let req = v1::ChecksGet {
        project_id: project.clone(),
        number: pr.number,
        ..Default::default()
    };
    let task = crate::sidebar::call(cx, async move { conn.checks_get(req).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
                Ok(checks) => failures_read(cmd, &space, &project, &pr, checks, window, cx),
            })
            .ok();
        })
        .detach();
}

fn failures_read(
    cmd: Cmd,
    space: &str,
    project: &str,
    pr: &v1::ReviewSummary,
    checks: v1::Checks,
    window: &mut Window,
    cx: &mut App,
) {
    let label = number(pr);
    let failed: Vec<&v1::Check> = (checks.checks.iter())
        .filter(|c| super::panel::failed(&c.state))
        .collect();
    if cmd == Cmd::SendFailures {
        if failed.is_empty() {
            return info(&format!("Aucune vérification en échec sur {label}"), cx);
        }
        let sent = failed
            .iter()
            .map(|c| (c.name.clone(), c.id.clone()))
            .collect();
        return crate::diff::send::send_failures(space, &label, sent, window, cx);
    }
    let n = failed.iter().filter(|c| !c.id.is_empty()).count();
    if n == 0 {
        return info(
            &format!("Aucune vérification en échec à relancer sur {label}"),
            cx,
        );
    }
    let head: String = checks.head_sha.chars().take(7).collect();
    let s = if n > 1 { "s" } else { "" };
    let title = format!("Relancer {n} vérification{s} en échec de {label} ?");
    let description = format!("Sur le commit {head} ; une tête changée depuis refuse la relance.");
    let (project, number) = (project.to_owned(), pr.number);
    crate::source_control::confirm(window, cx, title, description, "Relancer", move |_, cx| {
        super::panel::rerun(&project, number, &checks, std::rc::Rc::new(|_| {}), cx)
    });
}

#[cfg(test)]
mod tests {
    use gpui::{Action, TestAppContext};
    use nyris_protocol::v1;
    use nyris_protocol::v1::request::Method;

    use nyris_protocol::v1::response;

    use crate::review::panel::tests::{HEAD, check, click, opened, review_fake};
    use crate::source_control::tests::{clear_toasts, confirms, toasts};
    use crate::windows::tests::Win;

    fn dispatch(cx: &mut TestAppContext, win: &Win, action: Box<dyn Action>) {
        cx.update(|cx| {
            win.1
                .update(cx, |_, w, cx| w.dispatch_action(action, cx))
                .unwrap()
        });
        cx.run_until_parked();
    }

    fn actions(fake: &crate::daemon_link::tests::Fake) -> Vec<v1::ReviewAction> {
        fake.sent(|m| match m {
            Method::ReviewAction(a) => Some(a.clone()),
            _ => None,
        })
    }

    /// « Relancer les vérifications en échec » (palette) : vérifications lues, confirmation (« Annuler »
    /// par défaut) qui dit leur nombre, la PR et la tête ; « Relancer » envoie la relance liée à la tête lue.
    #[gpui::test]
    fn rerun_confirms_then_binds_the_head(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        let before = confirms().len();
        clear_toasts();
        // Réponse à la lecture de la commande (celle du panneau est servie).
        let checks = v1::Checks {
            checks: vec![
                check("10", "build", "success", ""),
                check("11", "test", "failure", ""),
            ],
            head_sha: HEAD.into(),
            truncated: false,
        };
        fake.reply("ChecksGet", response::Result::Checks(checks));
        dispatch(cx, &win, Box::new(crate::commands::RerunFailedChecks));
        crate::daemon_link::tests::until(cx, "confirmation", |_| {
            confirms().len() > before || !toasts().is_empty()
        });
        let asked = confirms();
        assert_eq!(asked.len(), before + 1, "une confirmation : {:?}", toasts());
        let (title, description) = asked.last().unwrap();
        assert_eq!(title, "Relancer 1 vérification en échec de #412 ?");
        assert!(description.contains(&HEAD[..7]), "{description}");
        assert!(actions(&fake).is_empty(), "rien avant la confirmation");
        click(cx, &win, "scm-confirm-ok");
        let sent = actions(&fake);
        assert_eq!(sent.len(), 1);
        assert_eq!(
            (sent[0].expected_head.as_str(), sent[0].check_ids.clone()),
            (HEAD, vec!["11".to_owned()])
        );
    }

    /// « Créer la PR » sur une PR ouverte : déjà ouverte, aucun dialogue.
    #[gpui::test]
    fn create_with_an_open_pr(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        clear_toasts();
        dispatch(cx, &win, Box::new(crate::commands::CreateReview));
        assert_eq!(toasts(), ["PR #412 déjà ouverte pour cette branche"]);
        assert_eq!(fake.asked("ReviewCreate"), 0);
    }

    use crate::review::panel::tests::{painted, summary};
    use crate::source_control::tests::set_snapshot;

    /// PR de `lab` posée à `review`.
    fn lab_review(fake: &crate::daemon_link::tests::Fake, review: v1::ReviewSummary) {
        set_snapshot(fake, |snap| {
            let lab = snap.workspaces.iter_mut().find(|w| w.id == "lab").unwrap();
            lab.review = Some(review);
        });
    }

    /// « Ouvrir la PR dans le navigateur » : l'adresse de la PR, sur l'hôte du projet.
    #[gpui::test]
    fn browser_opens_the_pr(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        dispatch(cx, &win, Box::new(crate::commands::OpenReviewInBrowser));
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/o/r/pull/412")
        );
    }

    /// Une adresse hors de l'hôte du projet est refusée et le dit, « MR » pour une MR GitLab.
    #[gpui::test]
    fn browser_refuses_a_foreign_host(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        lab_review(
            &fake,
            v1::ReviewSummary {
                provider: "gitlab".into(),
                url: "https://evil.example/o/r/-/merge_requests/412".into(),
                ..summary(false)
            },
        );
        let win = opened(cx, &fake);
        clear_toasts();
        dispatch(cx, &win, Box::new(crate::commands::OpenReviewInBrowser));
        assert_eq!(
            toasts(),
            ["Adresse de la MR hors de l'hébergeur du projet : non ouverte"]
        );
        assert_eq!(cx.opened_url(), None);
    }

    /// « Envoyer les échecs au terminal » (palette) sur la PR d'un fork : l'aperçu d'abord, rien de tapé.
    #[gpui::test]
    fn send_failures_from_palette_previews_a_fork(cx: &mut TestAppContext) {
        let fake = review_fake(cx, true);
        let log = v1::CheckLog {
            check_id: "11".into(),
            text: "assertion échouée".into(),
            truncated: false,
        };
        fake.reply("CheckLogGet", response::Result::CheckLog(log));
        let win = opened(cx, &fake);
        let checks = v1::Checks {
            checks: vec![check("11", "test", "failure", "")],
            head_sha: HEAD.into(),
            truncated: false,
        };
        fake.reply("ChecksGet", response::Result::Checks(checks));
        dispatch(cx, &win, Box::new(crate::commands::SendFailuresToTerminal));
        clear_toasts();
        crate::daemon_link::tests::until(cx, "aperçu", |cx| {
            painted(cx, &win, "review-preview-send") || !toasts().is_empty()
        });
        assert!(toasts().is_empty(), "{:?}", toasts());
        assert_eq!(fake.asked("TerminalInput"), 0, "rien avant « Envoyer »");
    }

    /// « Rafraîchir la revue » : un `ForgeRefresh` de l'espace ; « État des hébergeurs » : le dialogue,
    /// qui lit `ForgeStatus` du projet.
    #[gpui::test]
    fn refresh_and_hosts_commands(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        dispatch(cx, &win, Box::new(crate::commands::ForgeRefresh));
        let refreshes = || {
            fake.sent(|m| match m {
                Method::ForgeRefresh(r) => Some(r.workspace_id.clone()),
                _ => None,
            })
        };
        crate::daemon_link::tests::until(cx, "ForgeRefresh", |_| !refreshes().is_empty());
        assert_eq!(refreshes(), ["lab"]);
        let before = fake.asked("ForgeStatus");
        dispatch(cx, &win, Box::new(crate::commands::ShowForgeStatus));
        assert!(fake.asked("ForgeStatus") > before);
        use gpui_kit::component::WindowExt as _;
        let dialog = cx.update(|cx| win.1.update(cx, |_, w, cx| w.has_active_dialog(cx)));
        assert!(dialog.unwrap(), "dialogue « Hébergeurs »");
    }

    /// « Ouvrir Revue » sur une bande qui masquait « Revue » : remise dans la bande, ouverte.
    #[gpui::test]
    fn show_review_unhides_the_panel(cx: &mut TestAppContext) {
        use crate::right_bar::{BandPrefs, Panel, shown_panels};
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        cx.update(|cx| {
            let state = cx.global_mut::<crate::menus::AppSettings>();
            let hidden = serde_json::json!({"order": [], "hidden": ["review"]});
            state.settings.set_root_value("right_bar", hidden);
        });
        assert!(!cx.update(|cx| shown_panels(cx)).contains(&Panel::Review));
        dispatch(cx, &win, Box::new(crate::commands::ShowReview));
        let prefs =
            cx.update(|cx| BandPrefs::read(&cx.global::<crate::menus::AppSettings>().settings));
        assert!(prefs.hidden.is_empty(), "{prefs:?}");
        let bar = win.2.read_with(cx, |s, _| s.right_bar.clone()).unwrap();
        let shown = bar.read_with(cx, |b, cx| (b.open, b.current(cx)));
        assert_eq!(shown, (true, Panel::Review));
    }

    /// Menus : « Affichage › Revue » ouvre le panneau, « Git › Créer la PR » (macOS) passe par la commande.
    #[gpui::test]
    fn forge_menu_items_dispatch(cx: &mut TestAppContext) {
        use gpui::OwnedMenuItem;
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        let menus = cx.update(|cx| cx.get_menus()).expect("barre de menus");
        let item = |menu: &str, label: &str| {
            let m = menus.iter().find(|m| m.name == menu)?;
            m.items.iter().find_map(|i| match i {
                OwnedMenuItem::Action { name, action, .. } if name == label => {
                    Some(action.boxed_clone())
                }
                _ => None,
            })
        };
        let review = item("Affichage", "Revue").expect("Affichage › Revue");
        assert_eq!(review.name(), "nyris::ShowReview");
        if cfg!(target_os = "macos") {
            let create = item("Git", "Créer la PR").expect("Git › Créer la PR");
            clear_toasts();
            dispatch(cx, &win, create);
            assert_eq!(toasts(), ["PR #412 déjà ouverte pour cette branche"]);
        }
    }

    /// Espace sans PR : « Ouvrir la PR » et « Relancer… » le disent, rien d'envoyé.
    #[gpui::test]
    fn commands_without_a_pr(cx: &mut TestAppContext) {
        let fake = crate::review::tests::forge_fake(cx, "ok", "ok");
        let win = opened(cx, &fake);
        clear_toasts();
        let before = confirms().len();
        dispatch(cx, &win, Box::new(crate::commands::OpenReview));
        dispatch(cx, &win, Box::new(crate::commands::RerunFailedChecks));
        let none = "Aucune PR ouverte pour la branche de cet espace";
        assert_eq!(toasts(), [none, none]);
        assert_eq!(confirms().len(), before);
        assert!(actions(&fake).is_empty());
        assert_eq!(fake.asked("ChecksGet"), 0);
    }
}
