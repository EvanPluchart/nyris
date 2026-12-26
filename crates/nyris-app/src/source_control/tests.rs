//! Panneau « Modifications » : textes, veille, opérations, annulation (faux démon qui note les
//! requêtes) ; harnais partagé avec les tests de `list` et `commit_box`.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use nyris_protocol::v1;
use nyris_protocol::v1::request::Method;
use nyris_protocol::v1::response;

use super::*;
use crate::daemon_link::tests::{Fake, J5, in_space, until};
use crate::windows::tests::{Win, first, frame, launched, new_win, show, tabs_json};

/// Démon J5 qui sait aussi annuler une opération et approuver (`CAP_WORKTREE`).
pub(crate) const CAPS: [&str; 6] = [
    J5[0],
    J5[1],
    J5[2],
    J5[3],
    J5[4],
    nyris_protocol::CAP_WORKTREE,
];

/// Faux démon : espaces `lab` et `api` de `plan::fixture()`.
pub(crate) fn git_fake(cx: &mut TestAppContext) -> Fake {
    let (lab, api) = (tabs_json(&["l1"]), tabs_json(&["a1"]));
    Fake::with(
        cx,
        &CAPS,
        &[("ws:lab", &lab), ("ws:api", &api)],
        vec![in_space("l1", "lab"), in_space("a1", "api")],
    )
}

pub(crate) fn entry(path: &str, x: &str, y: &str) -> v1::GitEntry {
    v1::GitEntry {
        path: path.into(),
        x: x.into(),
        y: y.into(),
        ..Default::default()
    }
}

/// Statut de `lab` fait de `entries`, posé chez le faux démon.
pub(crate) fn set_status(fake: &Fake, entries: Vec<v1::GitEntry>) -> v1::GitStatus {
    let status = v1::GitStatus {
        workspace_id: "lab".into(),
        branch: "main".into(),
        revision: 1,
        total: entries.len() as u32,
        entries,
        ..Default::default()
    };
    let mut statuses = fake.statuses.lock().unwrap();
    statuses.insert("lab".into(), status.clone());
    status
}

pub(crate) struct Opened {
    pub link: Entity<Link>,
    pub win: Win,
    pub panel: Entity<ScPanel>,
}

fn right(cx: &mut TestAppContext, win: &Win) -> Entity<crate::right_bar::RightBar> {
    win.2
        .read_with(cx, |s, _| s.right_bar.clone())
        .expect("barre de droite")
}

/// Ouvre ou ferme la barre de droite de `win`.
pub(crate) fn toggle(cx: &mut TestAppContext, win: &Win) {
    right(cx, win).update(cx, |b, cx| b.toggle(cx));
    cx.run_until_parked();
}

/// Fenêtre lancée sur `lab`, barre de droite ouverte sur « Modifications », statut lu.
pub(crate) fn opened(cx: &mut TestAppContext, fake: &Fake) -> Opened {
    TOASTS.with(|t| t.borrow_mut().clear());
    CONFIRMS.with(|c| c.borrow_mut().clear());
    let link = launched(cx, fake);
    let win = first(cx, &link);
    show(cx, &win, "lab");
    toggle(cx, &win);
    until(cx, "statut lu", |cx| {
        cx.update(|cx| model_of("lab", cx).is_some_and(|m| m.read(cx).status.is_some()))
    });
    let panel = right(cx, &win).read_with(cx, |b, _| b.changes.clone());
    Opened { link, win, panel }
}

/// Image peinte, fenêtre active.
pub(crate) fn painted(cx: &mut TestAppContext, o: &Opened) -> VisualTestContext {
    let mut vcx = frame(cx, o.win.1);
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    frame(cx, o.win.1)
}

/// Ligne `key` choisie, liste focalisée.
pub(crate) fn select(vcx: &mut VisualTestContext, o: &Opened, key: &str) {
    let key = key.to_owned();
    let panel = o.panel.clone();
    vcx.update(|window, cx| {
        panel.update(cx, |p, cx| {
            p.selected = Some(key);
            window.focus(&p.list_focus, cx);
            cx.notify();
        })
    });
    vcx.run_until_parked();
}

/// Toast arrivé à sa place (son entrée dure 400 ms), puis son bouton `selector` cliqué.
pub(crate) fn click_toast(cx: &mut TestAppContext, o: &Opened, selector: &'static str) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    let mut vcx = frame(cx, o.win.1);
    click(&mut vcx, selector);
}

pub(crate) fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let b = vcx.debug_bounds(selector).expect(selector);
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
}

pub(crate) fn toasts() -> Vec<String> {
    TOASTS.with(|t| t.borrow().clone())
}

pub(crate) fn confirms() -> Vec<(String, String)> {
    CONFIRMS.with(|c| c.borrow().clone())
}

pub(crate) fn refused(code: &str, message: &str) -> response::Result {
    response::Result::Error(v1::Error {
        code: code.into(),
        message: message.into(),
    })
}

/// `OperationDone` de `op_id` passé aux projets de la liaison (comme `Link::pumped`).
pub(crate) fn done(
    cx: &mut TestAppContext,
    link: &Entity<Link>,
    op_id: &str,
    error: Option<v1::Error>,
) {
    let outcome = match error {
        Some(e) => v1::operation_done::Outcome::Error(e),
        None => v1::operation_done::Outcome::Result(v1::OperationResult::default()),
    };
    let event = v1::Event {
        kind: Some(v1::event::Kind::OperationDone(v1::OperationDone {
            op_id: op_id.into(),
            outcome: Some(outcome),
        })),
    };
    let projects = link.read_with(cx, |l, _| l.projects.clone());
    projects.update(cx, |m, cx| {
        m.on_event(&event, cx);
    });
    cx.run_until_parked();
}

fn daemon_refusal(code: &str, message: &str) -> ClientError {
    ClientError::Daemon(v1::Error {
        code: code.into(),
        message: message.into(),
    })
}

#[test]
fn error_texts_are_french() {
    let text = |c: &str, m: &str| error_text(&daemon_refusal(c, m));
    for (code, message, french) in [
        ("not_a_git_repository", "x", "Pas un dépôt git"),
        ("conflict", "x", "Changé ailleurs entre-temps : réessayez"),
        (
            "git_too_old",
            "Git 2.38 or newer required (found: 2.37.1)",
            "Git 2.38 ou plus récent requis (trouvé : 2.37.1)",
        ),
        (
            "git_trust_required",
            "approve first",
            "Ce dépôt lance des commandes : approuvez-le d'abord",
        ),
        (
            "protocol_blocked",
            "x",
            "Transport refusé par Nyris (seuls https, http, ssh, git et file sont permis)",
        ),
        ("nothing_to_undo", "x", "Rien à annuler"),
        (
            "undo_stale",
            "x",
            "L'historique a bougé depuis : commit fait dans le terminal ?",
        ),
        (
            "conflicts",
            "merge in progress",
            "Conflits à résoudre d'abord",
        ),
        (
            "conflicts",
            "abort the operation in progress first",
            "Abandonnez d'abord l'opération en cours",
        ),
        ("dirty_worktree", "x", "Modifications locales non validées"),
        (
            "rejected_non_fast_forward",
            "x",
            "Le distant a des commits que vous n'avez pas",
        ),
        (
            "hook_failed",
            "pre-commit: secret",
            "Un crochet git a refusé le commit",
        ),
        (
            "signing_failed",
            "gpg: no key",
            "Signature du commit impossible",
        ),
        (
            "dubious_ownership",
            "owned by someone else",
            "Git refuse ce dépôt (propriétaire différent) : owned by someone else",
        ),
    ] {
        assert_eq!(text(code, message), french, "{code} / {message}");
    }
    // Seul `git_failed` montre la sortie de git, identifiants masqués.
    assert_eq!(
        text("git_failed", "fatal: https://u:pw@h/r"),
        "git a échoué : fatal: https://***@h/r"
    );
}

#[test]
fn shared_codes_use_panel_text() {
    let text = |c: &str, m: &str| error_text(&daemon_refusal(c, m));
    let sidebar = |c: &str, m: &str| crate::sidebar::error_text(&daemon_refusal(c, m));
    for (code, french) in [
        ("unknown_method", "Démon trop ancien : git indisponible"),
        ("unsupported", "Pas encore pris en charge par ce démon"),
        ("too_large", "Trop volumineux"),
        ("not_a_git_repository", "Pas un dépôt git"),
    ] {
        assert_eq!(text(code, "english"), french, "{code}");
        assert_ne!(text(code, "english"), sidebar(code, "english"), "{code}");
    }
    assert_ne!(text("conflict", "x"), text("conflicts", "x"));
    // Le refus local de `Connection::require` (démon sans `git.v1`).
    assert_eq!(
        crate::daemon_link::NO_GIT,
        "Démon trop ancien : git indisponible"
    );
}

#[test]
fn discard_texts() {
    assert_eq!(
        discard_text(1),
        "1 fichier, changements perdus — on peut annuler"
    );
    assert_eq!(
        discard_text(3),
        "3 fichiers, changements perdus — on peut annuler"
    );
    assert_eq!(size_text(2_469_606_195), "2,3 Go");
    assert_eq!(size_text(104_857_600), "100 Mo");
    assert_eq!(size_text(512), "512 o");
    let big = daemon_refusal("too_large", "2469606195 bytes of untracked files");
    assert_eq!(
        permanent_text(&big).as_deref(),
        Some("2,3 Go de fichiers non suivis : suppression définitive, sans annulation")
    );
    let snap = daemon_refusal("snapshot_too_large", "x");
    assert!(permanent_text(&snap).unwrap().contains("définitive"));
    assert_eq!(permanent_text(&daemon_refusal("io", "x")), None);
}

/// Confirmation d'approbation : une valeur à saut de ligne et U+202E reste sur une ligne,
/// échappée ; une valeur masquée le dit.
#[test]
fn trust_lines_escape_and_stay_on_one_line() {
    let trust = v1::GitTrust {
        hooks: vec!["pre-commit\n\u{200b}post".into()],
        keys: vec![
            v1::GitTrustKey {
                key: "core.fsmonitor".into(),
                value: "ok\n\u{202e}live = evil".into(),
                ..Default::default()
            },
            v1::GitTrustKey {
                key: "http.proxy".into(),
                value: "https://u:pw@h".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let lines = trust_lines(&trust);
    assert_eq!(lines.len(), 3);
    assert!(
        lines
            .iter()
            .all(|l| !l.contains('\n') && !l.contains('\u{202e}'))
    );
    assert_eq!(lines[0], "Crochet : pre-commit\\u{a}\\u{200b}post");
    assert_eq!(lines[1], "core.fsmonitor = ok\\u{a}\\u{202e}live = evil");
    assert_eq!(
        lines[2],
        "http.proxy = https://***@h (identifiants masqués)"
    );
}

/// 200 espaces devant « ; curl evil » : `␠×200`, la suite reste en vue.
#[test]
fn trust_lines_shrink_space_runs() {
    let trust = v1::GitTrust {
        keys: vec![v1::GitTrustKey {
            key: "core.pager".into(),
            value: format!("less{}; curl evil", " ".repeat(200)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = trust_lines(&trust).remove(0);
    assert_eq!(line, "core.pager = less␠×200; curl evil");
    assert!(line.chars().count() < 40, "{line}");
    assert_eq!(spaces_shown("a  b   c"), "a  b␠×3c");
}

fn watches(fake: &Fake) -> Vec<Vec<String>> {
    fake.sent(|m| match m {
        Method::GitWatch(w) => Some(w.workspace_ids.clone()),
        _ => None,
    })
}

/// Chaque connexion reçoit un `GitWatch`, même vide (aucun panneau ouvert).
#[gpui::test]
fn watch_sent_on_connect_even_empty(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    let link = launched(cx, &fake);
    first(cx, &link);
    until(cx, "GitWatch", |_| !watches(&fake).is_empty());
    assert_eq!(watches(&fake)[0], Vec::<String>::new());
}

/// Deux fenêtres complètes : le `GitWatch` porte les espaces de celles dont le panneau est ouvert,
/// et suit leur ouverture et leur fermeture.
#[gpui::test]
fn watch_follows_open_panels(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    let link = launched(cx, &fake);
    let a = first(cx, &link);
    show(cx, &a, "lab");
    let b = new_win(cx, &link);
    show(cx, &b, "api");
    let last = |fake: &Fake| watches(fake).last().cloned();
    toggle(cx, &a);
    until(cx, "lab suivi", |_| last(&fake) == Some(vec!["lab".into()]));
    toggle(cx, &b);
    until(cx, "les deux", |_| {
        last(&fake) == Some(vec!["api".into(), "lab".into()])
    });
    toggle(cx, &a);
    toggle(cx, &b);
    until(cx, "aucun", |_| last(&fake) == Some(Vec::new()));
}

/// ⌘Z (ici, l'appel) : le plan, ses deux étapes et « déjà poussé », confirmé ; puis l'annulation
/// (`dry_run` faux) ; des fichiers non remis, un toast.
#[gpui::test]
fn undo_confirms_with_plan(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    set_status(&fake, Vec::new());
    let o = opened(cx, &fake);
    fake.reply(
        "GitUndo",
        response::Result::UndoPlan(v1::UndoPlan {
            label: "Commit « x »".into(),
            steps: vec!["HEAD remis sur abc123".into(), "Index rendu".into()],
            already_pushed: true,
            ..Default::default()
        }),
    );
    fake.reply(
        "GitUndo",
        response::Result::UndoPlan(v1::UndoPlan {
            refused_paths: vec!["a.rs".into(), "b.rs".into()],
            done: true,
            ..Default::default()
        }),
    );
    let mut vcx = painted(cx, &o);
    vcx.update(|window, cx| undo("lab", window, cx));
    until(&mut vcx, "confirmation", |_| !confirms().is_empty());
    let (title, text) = confirms().remove(0);
    assert_eq!(title, "Annuler : Commit « x »");
    assert!(text.contains("HEAD remis sur abc123") && text.contains("Index rendu"));
    assert!(text.contains("déjà poussé"), "{text}");
    let mut vcx = frame(cx, o.win.1);
    click(&mut vcx, "scm-confirm-ok");
    let runs = |fake: &Fake| {
        fake.sent(|m| match m {
            Method::GitUndo(u) => Some(u.dry_run),
            _ => None,
        })
    };
    until(cx, "annulation", |_| runs(&fake) == [true, false]);
    until(cx, "toast", |_| {
        toasts().contains(&"Non remis, modifiés depuis : a.rs, b.rs".to_owned())
    });
}

fn remote_ops(fake: &Fake) -> Vec<(i32, bool)> {
    fake.sent(|m| match m {
        Method::GitRemoteOp(r) => Some((r.kind, r.autostash)),
        _ => None,
    })
}

/// Tirer refusé (`dirty_worktree`) : toast « Remiser et tirer », qui retire avec `autostash`.
#[gpui::test]
fn pull_dirty_offers_autostash(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    set_status(&fake, Vec::new());
    let o = opened(cx, &fake);
    fake.reply("GitRemoteOp", refused("dirty_worktree", "local changes"));
    let mut vcx = painted(cx, &o);
    click(&mut vcx, "scm-pull");
    until(cx, "toast", |_| {
        toasts().iter().any(|t| t.ends_with("[Remiser et tirer]"))
    });
    click_toast(cx, &o, "stash-and-pull");
    let pull = v1::GitRemoteKind::Pull as i32;
    until(cx, "retiré", |_| {
        remote_ops(&fake) == [(pull, false), (pull, true)]
    });
}

/// Pousser refusé (`rejected_non_fast_forward`) : toast « Tirer puis pousser » ; le tirer fait, le
/// pousser suit.
#[gpui::test]
fn push_rejected_offers_pull_then_push(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    set_status(&fake, Vec::new());
    let o = opened(cx, &fake);
    fake.reply(
        "GitRemoteOp",
        refused("rejected_non_fast_forward", "fetch first"),
    );
    let mut vcx = painted(cx, &o);
    click(&mut vcx, "scm-push");
    until(cx, "toast", |_| {
        toasts().iter().any(|t| t.ends_with("[Tirer puis pousser]"))
    });
    click_toast(cx, &o, "pull-then-push");
    let (push, pull) = (
        v1::GitRemoteKind::Push as i32,
        v1::GitRemoteKind::Pull as i32,
    );
    until(cx, "tirer", |_| remote_ops(&fake).len() == 2);
    assert_eq!(remote_ops(&fake)[1], (pull, false));
    done(cx, &o.link, "op-1", None);
    until(cx, "pousser", |_| {
        remote_ops(&fake) == [(push, false), (pull, false), (push, false)]
    });
}

/// L'issue d'une validation arrivée avant sa réponse (`OperationStarted`) est réclamée par
/// `claim`, son erreur montrée dans le panneau, une seule fois.
#[gpui::test]
fn op_result_claimed_once(cx: &mut TestAppContext) {
    let fake = git_fake(cx);
    set_status(&fake, vec![entry("a.rs", "M", ".")]);
    let o = opened(cx, &fake);
    let mut vcx = painted(cx, &o);
    let message = o.panel.read_with(&vcx, |p, _| p.message.clone());
    vcx.update(|window, cx| message.update(cx, |s, cx| s.set_value("Corrige x", window, cx)));
    let mut vcx = frame(cx, o.win.1);
    fake.held.lock().unwrap().insert("GitCommit".into());
    click(&mut vcx, "scm-commit");
    until(cx, "validation envoyée", |_| fake.asked("GitCommit") == 1);
    let hook = v1::Error {
        code: "hook_failed".into(),
        message: "pre-commit".into(),
    };
    done(cx, &o.link, "op-1", Some(hook.clone()));
    fake.held.lock().unwrap().clear();
    let error = |cx: &mut TestAppContext| {
        cx.update(|cx| model_of("lab", cx).and_then(|m| m.read(cx).error.clone()))
    };
    until(cx, "erreur montrée", |cx| error(cx).is_some());
    assert_eq!(
        error(cx).as_deref(),
        Some("Un crochet git a refusé le commit")
    );
    // Réclamée une fois : la même issue, revenue, ne fait plus rien.
    let m = cx.update(|cx| model_of("lab", cx)).unwrap();
    m.update(cx, |m, _| m.error = None);
    done(cx, &o.link, "op-1", Some(hook));
    assert_eq!(error(cx), None);
    assert!(
        !toasts().iter().any(|t| t.starts_with("Annuler :")),
        "échec : rien à annuler"
    );
}
