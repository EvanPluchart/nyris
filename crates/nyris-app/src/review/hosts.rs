//! Dialogue « Hébergeurs » (spec J5 §5.13), ouvert d'un clic sur l'élément « Hébergeur » de la barre
//! d'état : `ForgeStatus` du projet (le démon le traite comme un geste : envoyé seulement sur ce
//! clic), puis `gh` et `glab` (présent ou non, version, hôtes connectés, compte, budget et remise).
//! « Se connecter à GitHub » ou « à GitLab » ouvre un onglet de terminal neuf dans l'espace de la
//! fenêtre, qui lance `gh auth login` ou `glab auth login` : Nyris ne voit jamais le jeton.
//!
//! Comptes, versions et hôtes viennent de la CLI : échappés et coupés (`one_line`).

use std::collections::HashMap;

use gpui::{
    App, AppContext as _, Context, Global, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Task, Window, div, prelude::*,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::{ago, now_ms, one_line, provider_name};
use crate::daemon_link::Link;

/// Budget restant (en %) de chaque hôte et sa remise (ms), lus par le dernier `ForgeStatus` : l'élément
/// de la barre d'état le montre au lieu du seul palier de `ForgeRef.budget`, jusqu'à la remise.
#[derive(Default)]
struct Budgets(HashMap<String, (u32, i64)>);

impl Global for Budgets {}

/// Budget restant de `host` (%), s'il a été lu et que sa remise n'est pas passée.
pub(crate) fn budget_percent(host: &str, cx: &App) -> Option<u32> {
    let (percent, reset) = *cx
        .try_global::<Budgets>()?
        .0
        .get(&host.to_ascii_lowercase())?;
    (now_ms() < reset).then_some(percent)
}

/// Commande de connexion à `host` pour `provider` : `gh auth login --hostname=<hôte>` (argv, jamais
/// un shell) ; hôte à la forme d'un nom d'hôte (et port), sinon aucune.
pub(crate) fn login_argv(provider: &str, host: &str) -> Option<Vec<String>> {
    let cli = match provider {
        "github" => "gh",
        "gitlab" => "glab",
        _ => return None,
    };
    let ok = !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['-', '.'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    ok.then(|| {
        [cli, "auth", "login", &format!("--hostname={host}")]
            .map(str::to_owned)
            .to_vec()
    })
}

/// Contenu du dialogue : le projet, l'espace de la fenêtre (onglet de connexion) et la réponse.
pub(crate) struct Hosts {
    space: String,
    state: Option<Result<v1::ForgeState, String>>,
    _read: Task<()>,
}

/// Ouvre « Hébergeurs » pour `project` (espace de la fenêtre : `space`) et envoie son `ForgeStatus`.
pub(crate) fn open(project: &str, space: &str, window: &mut Window, cx: &mut App) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let project = project.to_owned();
    let view = cx.new(|cx| {
        let asked = project.clone();
        let task = crate::sidebar::call(cx, async move { conn.forge_status(&asked).await });
        Hosts {
            space: space.to_owned(),
            state: None,
            _read: cx.spawn(async move |this, cx| {
                let got = task.await;
                this.update(cx, |h: &mut Hosts, cx| h.take(got, cx)).ok();
            }),
        }
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title("Hébergeurs")
            .keyboard(true)
            .w(scaled(480., cx))
            .child(view.clone())
            .footer(
                DialogFooter::new().child(
                    Button::new("hosts-close")
                        .label("Fermer")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

impl Hosts {
    fn take(
        &mut self,
        got: Result<v1::ForgeState, nyris_runtime::client::ClientError>,
        cx: &mut Context<Self>,
    ) {
        self.state = Some(match got {
            Ok(state) => {
                let budgets = &mut cx.default_global::<Budgets>().0;
                for h in state.hosts.iter().filter(|h| h.core_limit > 0) {
                    let percent =
                        (u64::from(h.core_remaining) * 100 / u64::from(h.core_limit)) as u32;
                    budgets.insert(h.host.to_ascii_lowercase(), (percent, h.reset_at));
                }
                cx.refresh_windows();
                Ok(state)
            }
            Err(e) => Err(super::error_text(&e)),
        });
        cx.notify();
    }
}

/// Lignes d'un hôte : CLI, compte, budget et remise (`reset_at`, `breaker_until` : ms), seaux GraphQL et
/// recherche (0 : inconnu, tu).
fn host_lines(h: &v1::ForgeHost, now: i64) -> Vec<String> {
    let cli = if h.provider == "gitlab" { "glab" } else { "gh" };
    let mut lines = vec![match (h.cli_present, h.cli_version.is_empty()) {
        (false, _) => format!("{cli} introuvable : installez-le"),
        (true, true) => cli.to_owned(),
        (true, false) => format!("{cli} {}", one_line(&h.cli_version, 40)),
    }];
    lines.push(match h.account.as_str() {
        "" => "Non connecté".to_owned(),
        account => format!("Compte : {}", one_line(account, 60)),
    });
    if h.core_limit > 0 {
        let mut budget = format!("Budget : {} / {}", h.core_remaining, h.core_limit);
        if h.reset_at > 0 {
            let left = (h.reset_at - now).max(0);
            budget.push_str(&format!(
                ", remis {}",
                ago(0, left).replace("il y a", "dans")
            ));
        }
        lines.push(budget);
    }
    let buckets: Vec<String> = [
        ("GraphQL", h.graphql_remaining),
        ("Recherche", h.search_remaining),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(name, n)| format!("{name} : {n} restants"))
    .collect();
    if !buckets.is_empty() {
        lines.push(buckets.join(" · "));
    }
    if h.breaker_until > now {
        lines.push("Quota épuisé : en pause".to_owned());
    }
    lines
}

impl Render for Hosts {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let body = v_flex()
            .id("hosts")
            .debug_selector(|| "hosts".into())
            .role(Role::List)
            .aria_label("Hébergeurs")
            .gap(scaled(10., cx))
            .text_sm();
        let state = match &self.state {
            None => return body.child(div().text_color(muted).child("Lecture…")),
            Some(Err(text)) => {
                return body.child(div().text_color(theme.danger).child(text.clone()));
            }
            Some(Ok(state)) => state,
        };
        if state.hosts.is_empty() {
            return body.child(div().text_color(muted).child("Aucun hôte connu"));
        }
        let mut body = body;
        for (i, h) in state.hosts.iter().enumerate() {
            let name = provider_name(&h.provider).unwrap_or("Hébergeur");
            let title = format!("{name} · {}", one_line(&h.host, 60));
            let login = h
                .cli_present
                .then(|| login_argv(&h.provider, &h.host))
                .flatten()
                .map(|argv| {
                    let (space, sel) = (self.space.clone(), format!("hosts-login-{i}"));
                    Button::new(SharedString::from(sel.clone()))
                        .debug_selector(move || sel)
                        .label(format!("Se connecter à {name}"))
                        .xsmall()
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            login(&space, argv.clone(), window, cx);
                        })
                });
            body = body.child(
                v_flex()
                    .id(SharedString::from(format!("hosts-row-{i}")))
                    .role(Role::ListItem)
                    .aria_label(title.clone())
                    .gap(scaled(2., cx))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(scaled(8., cx))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .children(login),
                    )
                    .children(
                        host_lines(h, now_ms())
                            .into_iter()
                            .map(|l| div().text_xs().text_color(muted).child(l)),
                    ),
            );
        }
        body
    }
}

/// `argv` dans un onglet neuf de l'espace `space` de cette fenêtre ; sans espace montré : un avis.
pub(crate) fn login(space: &str, argv: Vec<String>, window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let area = Link::global(cx).and_then(|l| {
        let shells = l.read(cx).shells();
        let (_, _, shell) = shells.into_iter().find(|(_, h, _)| *h == handle)?;
        let shell = shell.read(cx);
        shell
            .workspace
            .clone()
            .filter(|_| shell.current_space(cx) == space)
    });
    match area {
        Some(area) => area.update(cx, |a, cx| a.run_in_new_tab(argv, cx)),
        None => {
            let text = "Ouvrez un espace dans cette fenêtre pour vous connecter";
            crate::source_control::toast(
                gpui_kit::component::notification::Notification::warning(text),
                text,
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::until;
    use crate::windows::tests::{first, frame, launched, show};

    #[test]
    fn login_argv_checked() {
        assert_eq!(
            login_argv("github", "github.com").unwrap(),
            ["gh", "auth", "login", "--hostname=github.com"]
        );
        assert_eq!(login_argv("gitlab", "git.acme.io:8443").unwrap()[0], "glab");
        for bad in ["", "-x", "a b", "a;b", "a\u{202e}b", "h/x"] {
            assert_eq!(login_argv("github", bad), None, "{bad:?}");
        }
        assert_eq!(login_argv("bitbucket", "x.org"), None);
    }

    /// Budget : remise et disjoncteur en ms (comme le démon) ; seaux `graphql` et `search` montrés.
    #[test]
    fn host_lines_budget() {
        let now = 1_000_000_000_000;
        let h = v1::ForgeHost {
            provider: "github".into(),
            cli_present: true,
            core_remaining: 40,
            core_limit: 5000,
            graphql_remaining: 4000,
            search_remaining: 25,
            reset_at: now + 150 * 60 * 1000,
            breaker_until: now - 1,
            ..Default::default()
        };
        let lines = host_lines(&h, now);
        assert!(
            lines.contains(&"Budget : 40 / 5000, remis dans 2 h".to_owned()),
            "{lines:?}"
        );
        assert!(
            lines.contains(&"GraphQL : 4000 restants · Recherche : 25 restants".to_owned()),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|l| l.contains("Quota épuisé")),
            "{lines:?}"
        );
        let tripped = v1::ForgeHost {
            breaker_until: now + 60_000,
            ..h
        };
        assert!(
            host_lines(&tripped, now)
                .iter()
                .any(|l| l.contains("Quota épuisé"))
        );
    }

    /// Le pourcentage de la barre d'état oublié après la remise du budget (il ne dit plus rien).
    #[gpui::test]
    fn budget_percent_forgotten_after_reset(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let now = now_ms();
            let b = &mut cx.default_global::<Budgets>().0;
            b.insert("github.com".into(), (12, now + 60_000));
            b.insert("gitlab.com".into(), (12, now - 1));
            assert_eq!(budget_percent("GitHub.com", cx), Some(12));
            assert_eq!(budget_percent("gitlab.com", cx), None);
        });
    }

    /// Clic sur l'élément « Hébergeur » : un `ForgeStatus` du projet, le dialogue ; « Se connecter à
    /// GitHub » : un onglet neuf dont le terminal lance `gh auth login`.
    #[gpui::test]
    fn login_opens_terminal_tab(cx: &mut TestAppContext) {
        let fake = crate::review::tests::forge_fake(cx, "unauthenticated", "ok");
        fake.reply(
            "ForgeStatus",
            response::Result::ForgeState(v1::ForgeState {
                hosts: vec![v1::ForgeHost {
                    provider: "github".into(),
                    host: "github.com".into(),
                    state: "unauthenticated".into(),
                    cli_present: true,
                    cli_version: "2.62.0".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
        );
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        assert_eq!(fake.asked("ForgeStatus"), 0, "jamais sans clic");
        let mut vcx = frame(cx, win.1);
        let at = vcx
            .debug_bounds("status-forge")
            .expect("élément peint")
            .center();
        vcx.simulate_click(at, Modifiers::none());
        until(cx, "état lu", |_| fake.asked("ForgeStatus") == 1);
        let asked = fake.sent(|m| match m {
            Method::ForgeStatus(s) => Some(s.project_id.clone()),
            _ => None,
        });
        assert_eq!(asked, ["p-lab"]);
        let mut vcx = frame(cx, win.1);
        let at = vcx.debug_bounds("hosts-login-0").expect("bouton").center();
        vcx.simulate_click(at, Modifiers::none());
        let argv = || {
            fake.sent(|m| match m {
                Method::TerminalCreate(c) => Some(c.argv.clone()),
                _ => None,
            })
        };
        // Les autres terminaux créés (onglets de l'espace) lancent le shell : argv vide.
        let commands =
            || -> Vec<Vec<String>> { argv().into_iter().filter(|a| !a.is_empty()).collect() };
        until(cx, "onglet de connexion", |_| !commands().is_empty());
        assert_eq!(
            commands(),
            [["gh", "auth", "login", "--hostname=github.com"]]
        );
    }
}
