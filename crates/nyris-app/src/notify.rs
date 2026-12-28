//! Notifications système des agents (J6c, spec §5.8) : agent fini, agent qui a besoin de vous,
//! vérifications en échec de la PR d'un espace (J5d), sonnerie et OSC 9 / 777 (coupés par défaut).
//! Muettes (gpui 0.3.0 n'a pas de son) ; supprimées quand la fenêtre a le focus et que le terminal est
//! montré ; aucune dans un espace en sourdine ; étiquette = identifiant du terminal (une nouvelle
//! remplace l'ancienne) ; clic = fenêtre au premier plan, espace et onglet montrés. Seules les
//! transitions vues après la première relecture notifient : ni rafale au lancement, ni à la reconnexion.
//!
//! Défauts repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/shared/notifications/notification-settings-defaults.ts` (`enabled`, `agentTaskComplete`,
//! `agentNeedsInput`, `terminalBell: false`, `suppressWhenFocused`, `dockUnreadBadge: false`). Valeurs
//! seulement, code écrit pour Nyris.

use std::collections::HashMap;
use std::path::Path;

use gpui::{
    App, AppContext as _, Context, Entity, Global, SharedString, Subscription, SystemNotification,
};
use nyris_protocol::v1;
use nyris_runtime::agents::clean_notice;
use serde_json::Value;

use crate::agent_badge::AgentStates;
use crate::attention::model;
use crate::daemon_link::{Link, LinkEvent};

/// Plus long texte d'une notification, en caractères.
const TEXT_MAX: usize = 256;
/// Toast d'un binaire lancé hors d'un paquet (macOS) : gpui n'y envoie aucune notification.
pub(crate) const OUTSIDE_BUNDLE: &str = "Notifications système : lancez Nyris.app";

/// Réglages des notifications (`notifications.*` de `settings.json`, sinon l'import d'Orca, sinon les
/// défauts d'Orca).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Prefs {
    pub enabled: bool,
    pub agent_done: bool,
    pub agent_needs_you: bool,
    pub checks_failed: bool,
    pub terminal_bell: bool,
    pub suppress_when_focused: bool,
    pub dock_badge: bool,
}

impl Prefs {
    /// `table` : la valeur `notifications` de `settings.json`. Une clé non booléenne garde la valeur
    /// suivante (import, défaut), avec un avertissement.
    pub(crate) fn read(
        table: Option<&Value>,
        imported: &v1::NotificationDefaults,
    ) -> (Prefs, Vec<String>) {
        let mut warnings = Vec::new();
        let table = match table {
            None => None,
            Some(Value::Object(t)) => Some(t),
            Some(_) => {
                warnings.push("notifications : objet attendu, réglages par défaut".to_owned());
                None
            }
        };
        let mut get = |key: &str, imported: Option<bool>, default: bool| {
            match table.and_then(|t| t.get(key)) {
                Some(Value::Bool(b)) => return *b,
                Some(_) => warnings.push(format!("notifications.{key} : booléen attendu")),
                None => {}
            }
            imported.unwrap_or(default)
        };
        let prefs = Prefs {
            enabled: get("enabled", imported.enabled, true),
            agent_done: get("agent_done", imported.agent_done, true),
            agent_needs_you: get("agent_needs_you", imported.agent_needs_you, true),
            checks_failed: get("checks_failed", None, true),
            terminal_bell: get("terminal_bell", imported.terminal_bell, false),
            suppress_when_focused: get(
                "suppress_when_focused",
                imported.suppress_when_focused,
                true,
            ),
            dock_badge: get("dock_badge", imported.dock_badge, false),
        };
        (prefs, warnings)
    }

    /// Réglages en cours : `settings.json` de l'app et l'import lu au démon.
    pub(crate) fn current(cx: &App) -> Prefs {
        let table = cx
            .try_global::<crate::menus::AppSettings>()
            .and_then(|s| s.settings.root_value("notifications").cloned());
        let imported = AgentStates::global(cx)
            .map(|m| m.read(cx).attention().imported)
            .unwrap_or_default();
        Prefs::read(table.as_ref(), &imported).0
    }
}

/// Avertissements des réglages de notification (`settings::show_warnings`).
pub(crate) fn warnings(settings: &crate::settings::Settings) -> Vec<String> {
    Prefs::read(
        settings.root_value("notifications"),
        &v1::NotificationDefaults::default(),
    )
    .1
}

/// Ce qui a changé pour un terminal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    Done,
    Failed,
    Needs(v1::BlockKind),
    /// OSC 9 / 777 d'un terminal sans agent.
    Notice(String),
}

/// Catégories de réglage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    AgentDone,
    AgentNeeds,
    Checks,
    Bell,
}

impl Change {
    fn category(&self) -> Category {
        match self {
            Change::Done | Change::Failed => Category::AgentDone,
            Change::Needs(_) => Category::AgentNeeds,
            Change::Notice(_) => Category::Bell,
        }
    }
}

/// Transitions de `prev` à `next` : entrée en `DONE` non vu, en `ERROR`, en `BLOCKED` (ou changement de
/// motif), `notice` nouveau et non vide ; un terminal absent de `prev` vient d'`IDLE`.
pub(crate) fn changes(
    prev: &HashMap<String, v1::AgentState>,
    next: &HashMap<String, v1::AgentState>,
) -> Vec<(String, Change)> {
    use v1::AgentStatus as S;
    let mut out: Vec<(String, Change)> = Vec::new();
    for (id, n) in next {
        let p = prev.get(id);
        let was = |s: S| p.is_some_and(|p| p.status() == s);
        if model::is_agent(n) {
            match n.status() {
                S::Done if !n.seen && !was(S::Done) => out.push((id.clone(), Change::Done)),
                S::Error if !was(S::Error) => out.push((id.clone(), Change::Failed)),
                S::Blocked if !was(S::Blocked) || p.is_some_and(|p| p.kind != n.kind) => {
                    out.push((id.clone(), Change::Needs(n.kind())))
                }
                _ => {}
            }
        }
        // OSC 9 / 777 d'un terminal sans agent seulement (celui d'un agent va dans sa ligne d'état).
        if !model::is_agent(n) && !n.notice.is_empty() && p.is_none_or(|p| p.notice != n.notice) {
            out.push((id.clone(), Change::Notice(n.notice.clone())));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn cleaned(s: &str) -> String {
    clean_notice(s, TEXT_MAX)
}

/// Titre et corps de la notification d'un agent. `<titre>` : `title` (titre de la session), sinon
/// l'espace ; corps : `line` non vide, sinon l'espace.
pub(crate) fn agent_text(
    name: &str,
    change: &Change,
    title: &str,
    space: &str,
    line: &str,
) -> (String, String) {
    let what = if title.is_empty() { space } else { title };
    let body = if line.is_empty() { space } else { line };
    let head = match change {
        Change::Done => format!("{name} a fini — {what}"),
        Change::Failed => format!("{name} : tour en échec — {what}"),
        Change::Needs(v1::BlockKind::Question) => format!("{name} attend votre réponse — {what}"),
        Change::Needs(v1::BlockKind::Auth) => format!("{name} attend une connexion — {what}"),
        Change::Needs(_) => format!("{name} attend votre permission — {what}"),
        Change::Notice(text) => return (cleaned(what), cleaned(text)),
    };
    (cleaned(&head), cleaned(body))
}

/// « Sonnerie — <titre> », corps : l'espace.
pub(crate) fn bell_text(title: &str, space: &str) -> (String, String) {
    (cleaned(&format!("Sonnerie — {title}")), cleaned(space))
}

/// « Vérifications en échec — <espace> », « PR #<n> <titre> ».
pub(crate) fn checks_text(space: &str, number: u32, pr_title: &str) -> (String, String) {
    (
        cleaned(&format!("Vérifications en échec — {space}")),
        cleaned(&format!("PR #{number} {pr_title}")),
    )
}

/// La notification part-elle ? `watched` : l'app a le focus et le terminal est montré (ignoré si
/// `suppress_when_focused` est faux).
pub(crate) fn allowed(p: &Prefs, category: Category, muted: bool, watched: bool) -> bool {
    let on = match category {
        Category::AgentDone => p.agent_done,
        Category::AgentNeeds => p.agent_needs_you,
        Category::Checks => p.checks_failed,
        Category::Bell => p.terminal_bell,
    };
    p.enabled && on && !muted && !(watched && p.suppress_when_focused)
}

/// `exe` est dans un paquet : `…/X.app/Contents/MacOS/<exe>`.
pub(crate) fn in_app_bundle(exe: &Path) -> bool {
    let Some(macos) = exe.parent() else {
        return false;
    };
    let contents = macos.parent();
    macos.file_name().is_some_and(|n| n == "MacOS")
        && contents.is_some_and(|c| c.file_name().is_some_and(|n| n == "Contents"))
        && contents
            .and_then(Path::parent)
            .and_then(Path::extension)
            .is_some_and(|e| e == "app")
}

/// Envoi des notifications ; le seul de l'app (global).
pub(crate) struct Notifier {
    /// États à la dernière relecture ; `None` : base pas encore posée.
    prev: Option<HashMap<String, v1::AgentState>>,
    /// Vérifications de la PR de chaque espace, au dernier instantané ; `None` : base pas posée.
    checks: Option<HashMap<String, String>>,
    /// Lancée hors d'un paquet sous macOS : rien n'est envoyé (gpui n'en envoie aucune).
    outside_bundle: bool,
    toast_shown: bool,
    /// Annonces « a besoin de vous » de la région vivante (accessibilité, même en sourdine).
    announcer: crate::attention::Announcer,
    /// Dernier libellé posé au badge du Dock (J6c, tâche 7) ; `None` : jamais posé.
    badge: Option<Option<String>>,
    _subs: Vec<Subscription>,
}

struct NotifierHandle(Entity<Notifier>);

impl Global for NotifierHandle {}

impl Notifier {
    /// Le `Notifier` de l'app, qui suit les états des agents, les projets et les événements de la
    /// liaison ; le clic d'une notification est branché ici.
    pub(crate) fn install(link: &Entity<Link>, cx: &mut App) -> Entity<Notifier> {
        if let Some(n) = cx.try_global::<NotifierHandle>() {
            return n.0.clone();
        }
        let outside_bundle = cfg!(target_os = "macos")
            && !std::env::current_exe().is_ok_and(|exe| in_app_bundle(&exe));
        let agents = AgentStates::install(cx);
        let projects = link.read(cx).projects.clone();
        let link = link.clone();
        let notifier = cx.new(|cx: &mut Context<Notifier>| {
            let subs = vec![
                cx.observe(&agents, |n: &mut Notifier, agents, cx| {
                    n.agents_changed(&agents, cx)
                }),
                cx.observe(&projects, |n: &mut Notifier, projects, cx| {
                    let snap = projects.read(cx).snapshot().cloned();
                    if let Some(snap) = snap {
                        n.snapshot_changed(&snap, cx);
                    }
                }),
                cx.subscribe(&link, |n: &mut Notifier, _, e: &LinkEvent, cx| {
                    if let LinkEvent::Event(v1::Event {
                        kind: Some(v1::event::Kind::TerminalBell(bell)),
                    }) = e
                    {
                        n.bell(&bell.terminal_id, cx);
                    }
                }),
            ];
            Notifier {
                prev: None,
                checks: None,
                outside_bundle,
                toast_shown: false,
                badge: None,
                announcer: Default::default(),
                _subs: subs,
            }
        });
        cx.set_global(NotifierHandle(notifier.clone()));
        // Le rappel vient de la plateforme, hors d'une mise à jour : le travail passe par une tâche,
        // dont la mise à jour applique aussi les effets différés (fenêtre, espace, onglet).
        cx.on_system_notification_response(|response, cx| {
            let tag = response.tag.to_string();
            cx.spawn(async move |cx| {
                cx.update(|cx| {
                    match tag.strip_prefix("checks:") {
                        Some(space) => crate::attention::reveal_space(space, cx),
                        None => crate::attention::reveal_terminal(&tag, cx),
                    };
                    cx.activate(true);
                })
            })
            .detach();
        });
        notifier
    }

    /// Hors paquet simulé (tests).
    #[cfg(test)]
    pub(crate) fn set_outside_bundle(&mut self, outside: bool) {
        self.outside_bundle = outside;
    }

    /// Envoie une notification (ou, hors paquet, montre une fois le toast).
    fn post(&mut self, tag: String, (title, body): (String, String), cx: &mut Context<Self>) {
        if self.outside_bundle {
            if !std::mem::replace(&mut self.toast_shown, true) {
                crate::menus::show_toast(
                    gpui_kit::component::notification::Notification::info(OUTSIDE_BUNDLE),
                    cx,
                );
            }
            return;
        }
        cx.show_system_notification(SystemNotification {
            tag: SharedString::from(tag),
            title: title.into(),
            body: body.into(),
            actions: Vec::new(),
        });
    }

    /// Espace `ws` en sourdine.
    fn muted(ws: &str, cx: &App) -> bool {
        Link::global(cx)
            .and_then(|l| {
                let snap = l.read(cx).projects.read(cx).snapshot()?;
                Some(snap.workspaces.iter().any(|w| w.id == ws && w.muted))
            })
            .unwrap_or(false)
    }

    /// Nom affiché de l'espace `ws` (« Hors projet » hors espace).
    fn space_label(ws: &str, cx: &App) -> String {
        Link::global(cx)
            .and_then(|l| {
                let snap = l.read(cx).projects.read(cx).snapshot()?;
                snap.workspaces
                    .iter()
                    .find(|w| w.id == ws)
                    .map(crate::sidebar::plan::label)
            })
            .unwrap_or_else(|| "Hors projet".to_owned())
    }

    /// L'app a le focus et le terminal est montré par la fenêtre active.
    fn watched(terminal: &str, cx: &App) -> bool {
        crate::attention::visible_now(cx).contains(terminal)
    }

    /// Badge du Dock : le nombre de terminaux qui ont besoin de vous hors sourdine, posé seulement s'il
    /// change ; réglage coupé : effacé une fois.
    fn sync_badge(&mut self, cx: &mut Context<Self>) {
        let label = if Prefs::current(cx).dock_badge {
            let muted: std::collections::HashSet<String> = Link::global(cx)
                .and_then(|l| {
                    let snap = l.read(cx).projects.read(cx).snapshot()?;
                    Some(
                        snap.workspaces
                            .iter()
                            .filter(|w| w.muted)
                            .map(|w| w.id.clone())
                            .collect(),
                    )
                })
                .unwrap_or_default();
            AgentStates::global(cx).and_then(|m| {
                crate::dock::badge_label(crate::dock::badge_count(m.read(cx), &muted))
            })
        } else {
            None
        };
        if self.badge.as_ref() != Some(&label) {
            crate::dock::set_badge(label.as_deref());
            self.badge = Some(label);
        }
    }

    fn agents_changed(&mut self, agents: &Entity<AgentStates>, cx: &mut Context<Self>) {
        self.sync_badge(cx);
        let (next, synced) = {
            let m = agents.read(cx);
            (m.states().clone(), m.synced())
        };
        if !synced {
            // Déconnecté : la prochaine première relecture repose la base.
            self.prev = None;
            return;
        }
        let Some(prev) = self.prev.replace(next.clone()) else {
            return;
        };
        let prefs = Prefs::current(cx);
        for (terminal, change) in changes(&prev, &next) {
            let Some(state) = next.get(&terminal) else {
                continue;
            };
            let space = agents.read(cx).space_of(&terminal).map(str::to_owned);
            let ws = space.clone().unwrap_or_default();
            // Accessibilité d'abord : annoncée même en sourdine (ce n'est pas une notification).
            if matches!(change, Change::Done | Change::Needs(_))
                && self.announcer.due(&terminal, std::time::Instant::now())
                && let Some(badge) = crate::agent_badge::badge(state, nyris_ui::tokens(cx))
            {
                let text =
                    crate::attention::announce_text(&badge.label, &Self::space_label(&ws, cx));
                let n = cx
                    .try_global::<crate::attention::Announcement>()
                    .and_then(|a| a.0.as_ref().map(|(n, _)| n + 1))
                    .unwrap_or(1);
                cx.set_global(crate::attention::Announcement(Some((n, text.into()))));
                cx.refresh_windows();
            }
            let muted = Self::muted(&ws, cx);
            let watched = Self::watched(&terminal, cx);
            if !allowed(&prefs, change.category(), muted, watched) {
                continue;
            }
            let label = Self::space_label(&ws, cx);
            let name =
                nyris_runtime::agents::find(&state.agent).map_or(state.agent.as_str(), |d| d.name);
            let text = agent_text(name, &change, &state.title, &label, &state.line);
            self.post(terminal, text, cx);
        }
    }

    fn snapshot_changed(&mut self, snap: &v1::ProjectSnapshot, cx: &mut Context<Self>) {
        self.sync_badge(cx);
        let next: HashMap<String, String> = snap
            .workspaces
            .iter()
            // Servies du cache (`stale`) comprises : la base les retient, et la relecture fraîche qui
            // confirme le même échec ne notifie pas.
            .filter_map(|w| Some((w.id.clone(), w.review.as_ref()?.checks.clone())))
            .collect();
        let Some(prev) = self.checks.replace(next.clone()) else {
            return;
        };
        let prefs = Prefs::current(cx);
        let mut failed: Vec<&String> = next
            .iter()
            .filter(|(ws, c)| {
                let fresh = snap
                    .workspaces
                    .iter()
                    .any(|w| w.id == **ws && w.review.as_ref().is_some_and(|r| !r.stale));
                fresh && *c == "failure" && prev.get(*ws).is_none_or(|p| p != "failure")
            })
            .map(|(ws, _)| ws)
            .collect();
        failed.sort();
        for ws in failed {
            let Some(w) = snap.workspaces.iter().find(|w| w.id == *ws) else {
                continue;
            };
            if !allowed(&prefs, Category::Checks, w.muted, false) {
                continue;
            }
            let r = w.review.clone().unwrap_or_default();
            let label = crate::sidebar::plan::label(w);
            self.post(
                format!("checks:{ws}"),
                checks_text(&label, r.number, &r.title),
                cx,
            );
        }
    }

    fn bell(&mut self, terminal: &str, cx: &mut Context<Self>) {
        self.bell_in(terminal, true, cx);
    }

    /// Sonnerie de `terminal` ; espace inconnu (terminal sans agent) : `TerminalList` relu une fois
    /// (`retry`), puis rien s'il reste inconnu (ni sourdine ni clic sûrs).
    fn bell_in(&mut self, terminal: &str, retry: bool, cx: &mut Context<Self>) {
        let prefs = Prefs::current(cx);
        if !allowed(&prefs, Category::Bell, false, false) {
            return;
        }
        let Some(model) = AgentStates::global(cx) else {
            return;
        };
        let Some(ws) = model.read(cx).space_of(terminal).map(str::to_owned) else {
            let Some(conn) = model.read(cx).conn().filter(|_| retry) else {
                return;
            };
            let list =
                crate::gpui_tokio::Tokio::spawn(cx, async move { conn.terminal_list().await });
            let terminal = terminal.to_owned();
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(list)) = list.await {
                    cx.update(|cx| model.update(cx, |m, _| m.set_spaces(list)));
                    this.update(cx, |n, cx| n.bell_in(&terminal, false, cx))
                        .ok();
                }
            })
            .detach();
            return;
        };
        let muted = Self::muted(&ws, cx);
        if !allowed(&prefs, Category::Bell, muted, Self::watched(terminal, cx)) {
            return;
        }
        let label = Self::space_label(&ws, cx);
        self.post(terminal.to_owned(), bell_text(&label, &label), cx);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui::{SystemNotificationResponse, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::{self, request::Method, response};

    use super::*;
    use crate::attention::model::tests::st;
    use crate::daemon_link::tests::{Fake, J5, in_space, until};
    use crate::windows::tests::{Win, first, launched, show};

    #[test]
    fn prefs_precedence() {
        let imported = v1::NotificationDefaults {
            agent_done: Some(true),
            dock_badge: Some(true),
            ..Default::default()
        };
        let ours = serde_json::json!({"agent_done": false, "terminal_bell": "oui"});
        let (p, w) = Prefs::read(Some(&ours), &imported);
        assert!(!p.agent_done, "settings.json au-dessus de l'import");
        assert!(p.dock_badge, "import seul");
        assert!(!p.terminal_bell, "non booléen : défaut");
        assert_eq!(w, ["notifications.terminal_bell : booléen attendu"]);
        let (p, w) = Prefs::read(None, &v1::NotificationDefaults::default());
        assert!(w.is_empty());
        assert_eq!(
            p,
            Prefs {
                enabled: true,
                agent_done: true,
                agent_needs_you: true,
                checks_failed: true,
                terminal_bell: false,
                suppress_when_focused: true,
                dock_badge: false,
            }
        );
    }

    #[test]
    fn changes_cases() {
        use v1::AgentStatus as S;
        let map = |s: v1::AgentState| HashMap::from([("t".to_owned(), s)]);
        let blocked = |k: v1::BlockKind| v1::AgentState {
            kind: k as i32,
            ..st(S::Blocked, false)
        };
        assert_eq!(
            changes(&map(st(S::Working, false)), &map(st(S::Done, false))),
            [("t".to_owned(), Change::Done)]
        );
        assert!(changes(&map(st(S::Done, false)), &map(st(S::Done, false))).is_empty());
        assert_eq!(
            changes(
                &map(blocked(v1::BlockKind::Permission)),
                &map(blocked(v1::BlockKind::Question))
            ),
            [("t".to_owned(), Change::Needs(v1::BlockKind::Question))]
        );
        assert_eq!(
            changes(&HashMap::new(), &map(st(S::Error, false))),
            [("t".to_owned(), Change::Failed)]
        );
        let notice = v1::AgentState {
            notice: "construit".into(),
            ..Default::default()
        };
        assert_eq!(
            changes(&HashMap::new(), &map(notice)),
            [("t".to_owned(), Change::Notice("construit".into()))]
        );
    }

    #[test]
    fn texts_exact() {
        assert_eq!(
            agent_text("Claude", &Change::Done, "Corriger le login", "api", ""),
            ("Claude a fini — Corriger le login".into(), "api".into())
        );
        assert_eq!(
            agent_text(
                "Claude",
                &Change::Needs(v1::BlockKind::Permission),
                "",
                "api",
                "Claude needs your permission to use Bash"
            ),
            (
                "Claude attend votre permission — api".into(),
                "Claude needs your permission to use Bash".into()
            )
        );
        let (title, _) = agent_text("Claude", &Change::Done, "a\u{202e}b\u{9b}c", "api", "");
        assert_eq!(title, "Claude a fini — abc");
        let (_, body) = agent_text("Claude", &Change::Done, "", "api", &"x".repeat(300));
        assert_eq!(body.chars().count(), 256);
        assert_eq!(
            checks_text("api", 412, "Hôtes"),
            (
                "Vérifications en échec — api".into(),
                "PR #412 Hôtes".into()
            )
        );
        assert_eq!(bell_text("api", "api").0, "Sonnerie — api");
    }

    #[test]
    fn allowed_matrix() {
        let p = Prefs::read(None, &v1::NotificationDefaults::default()).0;
        assert!(allowed(&p, Category::AgentDone, false, false));
        assert!(!allowed(&p, Category::AgentDone, true, false), "sourdine");
        assert!(!allowed(&p, Category::AgentNeeds, false, true), "regardé");
        assert!(
            !allowed(&p, Category::Bell, false, false),
            "sonnerie coupée"
        );
        assert!(allowed(&p, Category::Checks, false, false));
        let loose = Prefs {
            suppress_when_focused: false,
            ..p
        };
        assert!(allowed(&loose, Category::AgentNeeds, false, true));
        let off = Prefs {
            enabled: false,
            ..p
        };
        assert!(!allowed(&off, Category::AgentDone, false, false));
    }

    #[test]
    fn bundle_detection() {
        assert!(in_app_bundle(Path::new(
            "/x/Nyris.app/Contents/MacOS/nyris-app"
        )));
        assert!(!in_app_bundle(Path::new("target/debug/nyris-app")));
        assert!(!in_app_bundle(Path::new(
            "/x/Nyris/Contents/MacOS/nyris-app"
        )));
    }

    /// `w2` montre l'onglet `t-x` (terminal `x`), `w10` celui de `y`.
    const W2: &str =
        r#"{"v":2,"tabs":[{"id":"t-x","tree":{"terminal":"x","active":true}}],"active":"t-x"}"#;

    type States = Arc<Mutex<Vec<v1::TerminalAgent>>>;

    struct H<'a> {
        cx: &'a mut TestAppContext,
        win: Win,
        fake: Fake,
        states: States,
    }

    fn agent(id: &str, s: v1::AgentState) -> v1::TerminalAgent {
        v1::TerminalAgent {
            terminal_id: id.into(),
            state: Some(s),
        }
    }

    /// App lancée sur un faux démon `agent.v1` (`x` dans `w2`, `y` dans `w10`), `w2` montré, notifier
    /// installé (dans un paquet simulé), identité posée.
    fn harness(cx: &mut TestAppContext, initial: Vec<v1::TerminalAgent>) -> H<'_> {
        let caps: Vec<&str> = J5
            .iter()
            .copied()
            .chain([nyris_protocol::CAP_AGENT])
            .collect();
        let fake = Fake::with(
            cx,
            &caps,
            &[("ws:w2", W2)],
            vec![in_space("x", "w2"), in_space("y", "w10")],
        );
        let states: States = Arc::new(Mutex::new(initial));
        let served = states.clone();
        *fake.answer.lock().unwrap() = Some(Box::new(move |m: &Method| match m {
            Method::AgentStatesGet(_) => Some(response::Result::AgentReply(v1::AgentReply {
                kind: Some(v1::agent_reply::Kind::States(v1::AgentStates {
                    items: served.lock().unwrap().clone(),
                })),
            })),
            _ => None,
        }));
        cx.update(|cx| cx.set_app_identity("dev.nyris.app", "Nyris"));
        let link = launched(cx, &fake);
        let n = cx.update(|cx| Notifier::install(&link, cx));
        n.update(cx, |n, _| n.set_outside_bundle(false));
        let win = first(cx, &link);
        show(cx, &win, "w2");
        until(cx, "états lus", |cx| {
            cx.update(|cx| AgentStates::global(cx).unwrap().read(cx).synced())
        });
        H {
            cx,
            win,
            fake,
            states,
        }
    }

    impl H<'_> {
        /// Nouveaux états, `AgentChanged` reçu et relu.
        fn set(&mut self, items: Vec<v1::TerminalAgent>) {
            *self.states.lock().unwrap() = items.clone();
            let model = self.cx.update(|cx| AgentStates::global(cx).unwrap());
            let changed = v1::Event {
                kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged::default())),
            };
            model.update(self.cx, |m, cx| m.on_event(&changed, cx));
            let want: HashMap<String, v1::AgentState> = items
                .into_iter()
                .filter_map(|t| Some((t.terminal_id, t.state?)))
                .collect();
            until(self.cx, "relu", |cx| {
                model.read_with(cx, |m, _| *m.states() == want)
            });
            self.cx.run_until_parked();
        }

        fn background(&mut self) {
            VisualTestContext::from_window(self.win.1, self.cx).deactivate_window();
            self.cx.run_until_parked();
        }

        fn shown(&self) -> Vec<SystemNotification> {
            self.cx.shown_system_notifications()
        }
    }

    fn claude(status: v1::AgentStatus) -> v1::AgentState {
        st(status, false)
    }

    /// Démon avec un agent déjà `done` et une PR en échec servie du cache : rien au lancement.
    #[gpui::test]
    fn no_notification_on_first_sync(cx: &mut TestAppContext) {
        let h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Done))]);
        let projects =
            h.cx.update(|cx| Link::global(cx).unwrap().read(cx).projects.clone());
        projects.update(h.cx, |m, cx| {
            let mut snap = m.snapshot().cloned().unwrap();
            for w in &mut snap.workspaces {
                w.review = Some(v1::ReviewSummary {
                    number: 1,
                    checks: "failure".into(),
                    stale: true,
                    ..Default::default()
                });
            }
            m.set_snapshot(snap, cx)
        });
        h.cx.run_until_parked();
        assert!(h.shown().is_empty());
        // La relecture fraîche confirme l'échec : toujours rien.
        projects.update(h.cx, |m, cx| {
            let mut snap = m.snapshot().cloned().unwrap();
            for w in &mut snap.workspaces {
                if let Some(r) = w.review.as_mut() {
                    r.stale = false;
                }
            }
            m.set_snapshot(snap, cx)
        });
        h.cx.run_until_parked();
        assert!(h.shown().is_empty());
    }

    /// Reconnexion sans aucun état à la coupure : la première relecture repose la base, sans rafale.
    #[gpui::test]
    fn reconnect_does_not_burst(cx: &mut TestAppContext) {
        let mut h = harness(cx, Vec::new());
        h.background();
        let model = h.cx.update(|cx| AgentStates::global(cx).unwrap());
        let conn = h.fake.conn.clone();
        model.update(h.cx, |m, cx| m.disconnected(cx));
        *h.states.lock().unwrap() = vec![agent("y", claude(v1::AgentStatus::Done))];
        model.update(h.cx, |m, cx| m.connected(conn, cx));
        until(h.cx, "relu", |cx| model.read_with(cx, |m, _| m.synced()));
        h.cx.run_until_parked();
        assert!(h.shown().is_empty());
    }

    /// Fenêtre au second plan : `working` → `done` dans `w10` → une notification, étiquette = terminal ;
    /// le clic montre `w10`.
    #[gpui::test]
    fn done_in_background_notifies(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        h.background();
        h.set(vec![agent("y", claude(v1::AgentStatus::Done))]);
        let shown = h.shown();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].tag.as_ref(), "y");
        assert!(
            shown[0].title.starts_with("Claude a fini — "),
            "{}",
            shown[0].title
        );
        h.cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: "y".into(),
            action_id: None,
        });
        let win = h.win.clone();
        until(h.cx, "w10 montré", |cx| {
            win.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref() == Some("w10")
        });
    }

    /// Fenêtre au premier plan, terminal montré : aucune notification.
    #[gpui::test]
    fn visible_done_is_seen_not_notified(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("x", claude(v1::AgentStatus::Working))]);
        h.cx.update(|cx| {
            h.win.1.update(cx, |_, w, _| w.activate_window()).unwrap();
        });
        h.set(vec![agent("x", claude(v1::AgentStatus::Done))]);
        assert!(h.shown().is_empty());
        until(h.cx, "vu envoyé", |_| {
            h.fake
                .sent(|m| matches!(m, Method::AgentSeen(_)).then_some(()))
                .len()
                == 1
        });
    }

    /// `blocked` → `working` → `blocked` : une seule notification dans le centre (même étiquette).
    #[gpui::test]
    fn same_terminal_replaces_notification(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        h.background();
        for s in [
            v1::AgentStatus::Blocked,
            v1::AgentStatus::Working,
            v1::AgentStatus::Blocked,
        ] {
            h.set(vec![agent("y", claude(s))]);
        }
        assert_eq!(h.shown().len(), 2);
        assert_eq!(h.cx.delivered_system_notifications().len(), 1);
    }

    /// Espace en sourdine : point de carte gardé (état présent), aucune notification.
    #[gpui::test]
    fn muted_space_keeps_dots_without_notification(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        let projects =
            h.cx.update(|cx| Link::global(cx).unwrap().read(cx).projects.clone());
        projects.update(h.cx, |m, cx| {
            let mut snap = m.snapshot().cloned().unwrap();
            for w in &mut snap.workspaces {
                w.muted = w.id == "w10";
            }
            m.set_snapshot(snap, cx)
        });
        h.background();
        h.set(vec![agent("y", claude(v1::AgentStatus::Done))]);
        assert!(h.shown().is_empty());
        let counts = h.cx.update(|cx| {
            crate::attention::space_counts(AgentStates::global(cx).unwrap().read(cx), "w10")
        });
        assert_eq!(counts.0[3], 1, "point « fini » gardé");
    }

    /// Vérifications passées en échec (non `stale`) : une notification `checks:<espace>`, une seule.
    #[gpui::test]
    fn checks_failure_notifies_once(cx: &mut TestAppContext) {
        let h = harness(cx, Vec::new());
        let projects =
            h.cx.update(|cx| Link::global(cx).unwrap().read(cx).projects.clone());
        let set = |checks: &str, h: &mut H<'_>| {
            projects.update(h.cx, |m, cx| {
                let mut snap = m.snapshot().cloned().unwrap();
                for w in &mut snap.workspaces {
                    if w.id == "w10" {
                        w.review = Some(v1::ReviewSummary {
                            number: 412,
                            title: "Hôtes".into(),
                            checks: checks.into(),
                            ..Default::default()
                        });
                    }
                }
                m.set_snapshot(snap, cx)
            });
            h.cx.run_until_parked();
        };
        let mut h = h;
        set("pending", &mut h);
        set("failure", &mut h);
        set("failure", &mut h);
        let shown = h.shown();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].tag.as_ref(), "checks:w10");
        assert_eq!(shown[0].body.as_ref(), "PR #412 Hôtes");
    }

    /// Badge coupé (défaut) : `set_badge(None)` une seule fois, malgré les changements d'état.
    #[gpui::test]
    fn badge_cleared_when_pref_off(cx: &mut TestAppContext) {
        crate::dock::SET.with(|c| c.borrow_mut().clear());
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        h.set(vec![agent("y", claude(v1::AgentStatus::Blocked))]);
        h.set(vec![agent("y", claude(v1::AgentStatus::Working))]);
        let calls = crate::dock::SET.with(|c| c.borrow().clone());
        assert_eq!(calls, [None]);
    }

    /// Entrée en « a besoin de vous » : annoncée dans la région vivante (même fenêtre active, sans
    /// notification) ; un second `blocked` dans la minute ne l'est pas.
    #[gpui::test]
    fn needs_you_announced(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        h.set(vec![agent("y", claude(v1::AgentStatus::Blocked))]);
        let text = |h: &mut H<'_>| {
            h.cx.update(|cx| {
                cx.try_global::<crate::attention::Announcement>()
                    .and_then(|a| a.0.clone().map(|(_, t)| t))
            })
        };
        let first = text(&mut h).expect("annonce");
        assert!(
            first.starts_with("Claude attend votre permission, espace "),
            "{first}"
        );
        h.cx.update(|cx| cx.set_global(crate::attention::Announcement(None)));
        h.set(vec![agent("y", claude(v1::AgentStatus::Working))]);
        h.set(vec![agent("y", claude(v1::AgentStatus::Blocked))]);
        assert_eq!(text(&mut h), None, "une fois par minute");
    }

    /// Sonnerie : coupée par défaut.
    #[gpui::test]
    fn bell_off_by_default(cx: &mut TestAppContext) {
        let mut h = harness(cx, Vec::new());
        h.background();
        let n = h.cx.update(|cx| cx.global::<NotifierHandle>().0.clone());
        n.update(h.cx, |n, cx| n.bell("y", cx));
        assert!(h.shown().is_empty());
    }

    /// Sonnerie activée, terminal sans agent (espace relu par `TerminalList`) : une notification.
    #[gpui::test]
    fn bell_on_notifies_terminal_without_agent(cx: &mut TestAppContext) {
        let mut h = harness(cx, Vec::new());
        h.cx.update(|cx| {
            let mut s = cx.global::<crate::menus::AppSettings>().settings.clone();
            s.set_root_value("notifications", serde_json::json!({"terminal_bell": true}));
            cx.global_mut::<crate::menus::AppSettings>().settings = s;
        });
        h.background();
        let n = h.cx.update(|cx| cx.global::<NotifierHandle>().0.clone());
        n.update(h.cx, |n, cx| n.bell("y", cx));
        until(h.cx, "sonnerie notifiée", |cx| {
            !cx.shown_system_notifications().is_empty()
        });
        let shown = h.shown();
        assert_eq!(shown[0].tag.as_ref(), "y");
        assert!(
            shown[0].title.starts_with("Sonnerie — "),
            "{}",
            shown[0].title
        );
    }

    /// Hors paquet : dix fins, aucune notification, un seul toast.
    #[gpui::test]
    fn outside_bundle_toast_once(cx: &mut TestAppContext) {
        let mut h = harness(cx, vec![agent("y", claude(v1::AgentStatus::Working))]);
        let n = h.cx.update(|cx| cx.global::<NotifierHandle>().0.clone());
        n.update(h.cx, |n, _| n.set_outside_bundle(true));
        h.background();
        for _ in 0..10 {
            h.set(vec![agent("y", claude(v1::AgentStatus::Done))]);
            h.set(vec![agent("y", claude(v1::AgentStatus::Working))]);
        }
        assert!(h.shown().is_empty());
        assert!(n.read_with(h.cx, |n, _| n.toast_shown));
    }
}

/// `scripts/macos-dev-app.sh` sur quatre faux exécutables, sans cargo (macOS seulement).
#[cfg(all(test, target_os = "macos"))]
mod bundle_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    #[test]
    fn dev_app_bundle_layout() {
        let bins = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        for bin in ["nyris-app", "nyris-daemon", "nyris-pty-host", "nyris"] {
            let p = bins.path().join(bin);
            std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/macos-dev-app.sh"
        );
        let status = Command::new("sh")
            .arg(script)
            .arg("--bin-dir")
            .arg(bins.path())
            .arg("--out")
            .arg(out.path())
            .status()
            .unwrap();
        assert!(status.success());
        let app = out.path().join("Nyris.app");
        let id = Command::new("plutil")
            .args(["-extract", "CFBundleIdentifier", "raw"])
            .arg(app.join("Contents/Info.plist"))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&id.stdout).trim(), "dev.nyris.app");
        for bin in ["nyris-app", "nyris-daemon", "nyris-pty-host", "nyris"] {
            assert!(app.join("Contents/MacOS").join(bin).is_file(), "{bin}");
        }
        let verify = Command::new("codesign")
            .args(["--verify"])
            .arg(&app)
            .status()
            .unwrap();
        assert!(verify.success());
    }
}
