use gpui::{TestAppContext, VisualTestContext, px};
use nyris_protocol::v1::request::Method;
use nyris_protocol::v1::response;

use super::*;
use crate::daemon_link::tests::{Fake, until};
use crate::diff::tests::{D, click, diff_fake_setup, painted, shown};
use crate::source_control::tests::{confirms, refused, toasts};

const LEAF: &str =
    r#"{"view":"conflict","id":"v-1","active":true,"workspace":"lab","path":"src/app.rs"}"#;

/// Deux blocs : le premier diff3 (base « 1 »), le second sans base.
const RESULT: &str = "fn a() {\n<<<<<<< HEAD\n    3\n||||||| base\n    1\n=======\n    5\n>>>>>>> feature/x\n}\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> feature/x\n";

pub(crate) fn uu() -> v1::Conflict {
    v1::Conflict {
        path: "src/app.rs".into(),
        kind: "UU".into(),
        base: b"fn a() {\n    1\n}\n".to_vec(),
        current: b"fn a() {\n    3\n}\nx\n".to_vec(),
        incoming: b"fn a() {\n    5\n}\ny\n".to_vec(),
        result: RESULT.as_bytes().to_vec(),
        has_base: true,
        has_current: true,
        has_incoming: true,
        has_result: true,
        read_hash: "h0".into(),
        current_label: "HEAD · main".into(),
        incoming_label: "feature/x".into(),
        utf8: true,
        ..Default::default()
    }
}

pub(crate) fn got(c: v1::Conflict) -> response::Result {
    response::Result::Conflict(c)
}

fn hashed(hash: &str) -> response::Result {
    got(v1::Conflict {
        path: "src/app.rs".into(),
        read_hash: hash.into(),
        has_result: true,
        ..Default::default()
    })
}

/// Fenêtre sur `lab`, la feuille de conflit restaurée ; `GitConflictGet` rend `c`.
fn opened(cx: &mut TestAppContext, c: v1::Conflict) -> (D, Entity<ConflictTab>) {
    opened_with(cx, c, |_| {})
}

fn opened_with(
    cx: &mut TestAppContext,
    c: v1::Conflict,
    setup: impl FnOnce(&Fake),
) -> (D, Entity<ConflictTab>) {
    let d = diff_fake_setup(cx, LEAF, |fake| {
        fake.reply("GitConflictGet", got(c));
        setup(fake);
    });
    let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    until(cx, "vue de conflit", |cx| {
        area.read_with(cx, |a, _| a.leaf_views.contains_key("v-1"))
    });
    let t = area
        .read_with(cx, |a, _| a.leaf_views["v-1"].clone())
        .downcast::<ConflictTab>()
        .unwrap();
    until(cx, "conflit lu", |cx| {
        t.read_with(cx, |t, _| t.conflict.is_some() || t.note.is_some())
    });
    painted(cx, &d);
    (d, t)
}

fn resolves(fake: &Fake) -> Vec<v1::GitConflictResolve> {
    fake.sent(|m| match m {
        Method::GitConflictResolve(r) => Some(r.clone()),
        _ => None,
    })
}

fn text(cx: &mut TestAppContext, t: &Entity<ConflictTab>) -> String {
    t.read_with(cx, |t, cx| t.text(cx))
}

fn edit(cx: &mut TestAppContext, d: &D, t: &Entity<ConflictTab>, value: &str) {
    let mut vcx = painted(cx, d);
    let result = t.read_with(&vcx, |t, _| t.result.clone());
    // Comme une frappe : la saisie émet `Change`.
    vcx.update(|w, cx| {
        result.update(cx, |s, cx| s.set_value(value, w, cx));
        t.update(cx, |t, cx| t.changed(cx));
    });
}

fn act(cx: &mut TestAppContext, d: &D, t: &Entity<ConflictTab>, action: impl gpui::Action) {
    let mut vcx: VisualTestContext = painted(cx, d);
    vcx.update(|w, cx| t.read(cx).focus_target(cx).focus(w, cx));
    vcx.dispatch_action(action);
    vcx.run_until_parked();
}

fn gone(cx: &mut TestAppContext, d: &D) -> bool {
    painted(cx, d);
    let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    area.read_with(cx, |a, _| !a.leaf_views.contains_key("v-1"))
}

/// Feuille restaurée : trois volets, libellés par rôle, « conflit 1/2 » ; jamais « Le supprimer »
/// sur un UU.
#[gpui::test]
fn conflict_view_restored(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    for pane in ["current", "incoming", "result"] {
        assert!(shown(cx, &d, &format!("conflict-{pane}-v-1")), "{pane}");
    }
    assert_eq!(
        t.read_with(cx, |t, _| t.titles()),
        [
            "Actuel (HEAD · main)".to_owned(),
            "Entrant (feature/x)".to_owned(),
            "Résultat (src/app.rs) — conflit 1/2".to_owned(),
        ]
    );
    assert_eq!(text(cx, &t), RESULT);
    assert!(!shown(cx, &d, "conflict-delete-v-1"));
    let current = t.read_with(cx, |t, cx| t.current.read(cx).value().to_string());
    assert_eq!(current, "fn a() {\n    3\n}\nx\n");
}

/// Boutons de bloc : « Les deux » sur le premier bloc, puis « Base » désactivé sur le second (sans
/// diff3), « Entrant » le résout.
#[gpui::test]
fn hunk_buttons_splice_parts(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    click(cx, &d, "conflict-take-both-v-1");
    let both = model::apply_take(RESULT, 0, Take::Both).unwrap();
    assert_eq!(text(cx, &t), both);
    assert_eq!(t.read_with(cx, |t, _| (t.ix, t.count)), (0, 1));
    click(cx, &d, "conflict-take-base-v-1");
    assert_eq!(text(cx, &t), both, "Base désactivé sans base");
    click(cx, &d, "conflict-take-incoming-v-1");
    assert_eq!(text(cx, &t), "fn a() {\n    3\n    5\n}\ny\n");
    assert!(t.read_with(cx, |t, cx| t.unsaved(cx)));
}

/// T10 tour 1 : garder un bloc passe par une modification annulable de l'éditeur ; ⌘Z (`Undo`)
/// rend le résultat d'avant, avec ses deux blocs (`set_value` vidait l'historique).
#[gpui::test]
fn take_is_undoable(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    click(cx, &d, "conflict-take-both-v-1");
    let both = model::apply_take(RESULT, 0, Take::Both).unwrap();
    assert_eq!(text(cx, &t), both);
    act(cx, &d, &t, gpui_kit::component::input::Undo);
    assert_eq!(text(cx, &t), RESULT);
    assert_eq!(t.read_with(cx, |t, _| t.count), 2);
    assert!(!t.read_with(cx, |t, cx| t.unsaved(cx)));
}

/// F7 : bloc suivant, volets du haut alignés sur sa partie (`anchor_line`), focus au résultat.
#[gpui::test]
fn step_aligns_top_panes(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    act(cx, &d, &t, DiffNextHunk);
    assert_eq!(t.read_with(cx, |t, _| t.ix), 1);
    let rows = t.read_with(cx, |t, cx| {
        (
            t.current.read(cx).cursor_position().line,
            t.incoming.read(cx).cursor_position().line,
            t.result.read(cx).cursor_position().line,
        )
    });
    assert_eq!(rows, (3, 3, 9));
    let mut vcx = painted(cx, &d);
    assert!(vcx.update(|w, cx| t.read(cx).focus_target(cx).is_focused(w)));
    act(cx, &d, &t, DiffPrevHunk);
    assert_eq!(t.read_with(cx, |t, _| t.ix), 0);
}

/// ⌘S (Ctrl-S ailleurs) et Maj-F7 par leurs frappes dans la vue de conflit : le résultat est
/// enregistré, le bloc précédent atteint.
#[gpui::test]
fn save_and_prev_hunk_keys(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    d.fake.reply("GitConflictResolve", hashed("h1"));
    act(cx, &d, &t, DiffNextHunk);
    assert_eq!(t.read_with(cx, |t, _| t.ix), 1);
    let mut vcx = painted(cx, &d);
    vcx.simulate_keystrokes("shift-f7");
    assert_eq!(t.read_with(&vcx, |t, _| t.ix), 0, "Maj-F7");
    edit(cx, &d, &t, "fn a() {}\n");
    let mut vcx = painted(cx, &d);
    vcx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    });
    until(cx, "enregistré", |cx| {
        t.read_with(cx, |t, _| t.read_hash == "h1" && !t.saving)
    });
    assert_eq!(resolves(&d.fake).len(), 1, "⌘S");
}

/// Deux ⌘S : le second porte l'empreinte rendue par le premier ; aucun geste git, aucun « Annuler ».
#[gpui::test]
fn save_then_save_again(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    d.fake.reply("GitConflictResolve", hashed("h1"));
    d.fake.reply("GitConflictResolve", hashed("h2"));
    edit(cx, &d, &t, "fn a() {}\n");
    act(cx, &d, &t, ConflictSave);
    until(cx, "enregistré", |cx| {
        t.read_with(cx, |t, _| t.read_hash == "h1" && !t.saving)
    });
    assert!(!t.read_with(cx, |t, cx| t.unsaved(cx)));
    act(cx, &d, &t, ConflictSave);
    until(cx, "réenregistré", |cx| {
        t.read_with(cx, |t, _| t.read_hash == "h2")
    });
    let sent = resolves(&d.fake);
    let hashes: Vec<&str> = sent.iter().map(|r| r.read_hash.as_str()).collect();
    assert_eq!(hashes, ["h0", "h1"]);
    assert!(
        sent.iter()
            .all(|r| !r.mark_resolved && !r.delete && r.take == 0)
    );
    assert_eq!(sent[0].content.as_deref(), Some(&b"fn a() {}\n"[..]));
    assert!(!toasts().iter().any(|t| t.starts_with("Annuler")));
    assert!(!gone(cx, &d));
}

/// « Marquer résolu » refusé pour marqueurs : dialogue, « Marquer quand même » renvoie avec
/// `allow_markers` ; résolu : onglet fermé, avis.
#[gpui::test]
fn mark_resolved_markers_dialog_then_force(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    d.fake.reply(
        "GitConflictResolve",
        refused("conflicts", "conflict markers left in src/app.rs"),
    );
    d.fake.reply("GitConflictResolve", hashed("h1"));
    click(cx, &d, "conflict-mark-v-1");
    until(cx, "dialogue", |_| {
        confirms()
            .iter()
            .any(|(title, _)| title == "Des marqueurs de conflit restent dans src/app.rs.")
    });
    assert_eq!(text(cx, &t), RESULT, "rien de perdu");
    click(cx, &d, "scm-confirm-ok");
    until(cx, "forcé", |_| resolves(&d.fake).len() == 2);
    let forced = &resolves(&d.fake)[1];
    assert!(forced.mark_resolved && forced.allow_markers);
    assert_eq!(forced.content.as_deref(), Some(RESULT.as_bytes()));
    until(cx, "avis", |_| {
        toasts().contains(&"src/app.rs résolu".to_owned())
    });
    until(cx, "onglet fermé", |cx| gone(cx, &d));
}

/// `conflict_stale` : dialogue « Le fichier a changé… », « Recharger » relit (modifications perdues).
#[gpui::test]
fn stale_dialog_reload(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    edit(cx, &d, &t, "local\n");
    d.fake.reply(
        "GitConflictResolve",
        refused("conflict_stale", "file changed on disk since it was read"),
    );
    act(cx, &d, &t, ConflictSave);
    until(cx, "dialogue", |_| {
        confirms()
            .iter()
            .any(|(title, _)| title == "Le fichier a changé sur le disque depuis son ouverture.")
    });
    assert_eq!(text(cx, &t), "local\n", "rien avant « Recharger »");
    let mut fresh = uu();
    fresh.result = b"disque\n".to_vec();
    fresh.read_hash = "h9".into();
    d.fake.reply("GitConflictGet", got(fresh));
    click(cx, &d, "scm-confirm-ok");
    until(cx, "relu", |cx| text(cx, &t) == "disque\n");
    assert_eq!(t.read_with(cx, |t, _| t.read_hash.clone()), "h9");
}

/// Refus après écriture (« the file was written ») : l'empreinte est relue, le texte gardé, la vue
/// n'est plus modifiée ; refus avant écriture : rien ne change.
#[gpui::test]
fn written_error_rereads_hash(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    edit(cx, &d, &t, "écrit\n");
    d.fake.reply(
        "GitConflictResolve",
        refused(
            "git_trust_required",
            "this repository's configuration changed: approve it again; the file was written: reload it",
        ),
    );
    // Le disque porte bien ce qui vient d'être écrit : l'empreinte est adoptée.
    let mut disk = uu();
    disk.result = "écrit\n".into();
    disk.read_hash = "h5".into();
    d.fake.reply("GitConflictGet", got(disk));
    click(cx, &d, "conflict-mark-v-1");
    until(cx, "empreinte relue", |cx| {
        t.read_with(cx, |t, _| t.read_hash == "h5")
    });
    assert!(!t.read_with(cx, |t, _| t.stale));
    assert_eq!(text(cx, &t), "écrit\n");
    assert!(!t.read_with(cx, |t, cx| t.unsaved(cx)));
    assert!(!gone(cx, &d));

    edit(cx, &d, &t, "encore\n");
    d.fake
        .reply("GitConflictResolve", refused("io", "disk full"));
    let asked = d.fake.asked("GitConflictGet");
    act(cx, &d, &t, ConflictSave);
    until(cx, "refus", |_| resolves(&d.fake).len() == 2);
    painted(cx, &d);
    assert_eq!(
        d.fake.asked("GitConflictGet"),
        asked,
        "pas écrit : rien relu"
    );
    assert!(t.read_with(cx, |t, cx| t.unsaved(cx)));
}

/// T10 tour 2, I1 : après un refus « écrit », un tiers (un agent) a réécrit le fichier avant la
/// relecture : son empreinte n'est pas adoptée (la garde `conflict_stale` reste armée), le bandeau
/// « Recharger » le dit, et le ⌘S suivant porte toujours l'ancienne empreinte.
#[gpui::test]
fn foreign_write_after_written_error_is_not_adopted(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    edit(cx, &d, &t, "écrit\n");
    d.fake.reply(
        "GitConflictResolve",
        refused(
            "git_trust_required",
            "this repository's configuration changed: approve it again; the file was written: reload it",
        ),
    );
    let mut foreign = uu();
    foreign.result = "agent\n".into();
    foreign.read_hash = "h7".into();
    d.fake.reply("GitConflictGet", got(foreign));
    click(cx, &d, "conflict-mark-v-1");
    until(cx, "écriture d'un tiers vue", |cx| {
        t.read_with(cx, |t, _| t.stale)
    });
    assert_eq!(t.read_with(cx, |t, _| t.read_hash.clone()), "h0");
    assert_eq!(text(cx, &t), "écrit\n", "le texte d'ici reste");
    assert!(shown(cx, &d, "conflict-reload-v-1"));
    d.fake.reply(
        "GitConflictResolve",
        refused("conflict_stale", "file changed on disk since it was read"),
    );
    act(cx, &d, &t, ConflictSave);
    until(cx, "refus", |_| resolves(&d.fake).len() == 2);
    assert_eq!(resolves(&d.fake)[1].read_hash, "h0");
}

/// T10 tour 2, I2 : une espace insécable ou fine (U+00A0, U+202F : texte français) ne rend pas le
/// résultat illisible ; il reste éditable, sans « Ouvrir dans l'éditeur du système ».
#[gpui::test]
fn french_spaces_keep_the_result_editable(cx: &mut TestAppContext) {
    let raw = "prix\u{a0}: 3\u{202f}€\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> f\n";
    let mut c = uu();
    c.result = raw.as_bytes().to_vec();
    let (d, t) = opened(cx, c);
    assert_eq!(t.read_with(cx, |t, _| t.hidden), 0);
    assert_eq!(text(cx, &t), raw);
    assert_eq!(
        t.read_with(cx, |t, cx| t.result.read(cx).value().to_string()),
        raw,
        "montrée telle quelle"
    );
    assert!(!shown(cx, &d, "conflict-open-system-v-1"));
}

/// T10 tour 2, I2 : tout autre caractère caché garde le résultat en lecture seule, mais la vue offre
/// « Ouvrir dans l'éditeur du système » (`safe_target`).
#[gpui::test]
fn hidden_result_offers_the_system_editor(cx: &mut TestAppContext) {
    let mut c = uu();
    c.result = "a\u{202e}b\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> f\n".into();
    let (d, t) = opened(cx, c);
    assert_eq!(t.read_with(cx, |t, _| t.hidden), 1);
    assert!(shown(cx, &d, "conflict-open-system-v-1"));
}

/// T10 tour 2, I2 : résultat trop gros (`too_large`) : « Fermer » et « Ouvrir dans l'éditeur du
/// système ».
#[gpui::test]
fn too_large_offers_the_system_editor(cx: &mut TestAppContext) {
    let d = diff_fake_setup(cx, LEAF, |fake| {
        fake.reply("GitConflictGet", refused("too_large", "result too large"));
    });
    let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    until(cx, "vue de conflit", |cx| {
        area.read_with(cx, |a, _| a.leaf_views.contains_key("v-1"))
    });
    let t = area
        .read_with(cx, |a, _| a.leaf_views["v-1"].clone())
        .downcast::<ConflictTab>()
        .unwrap();
    until(cx, "refus", |cx| {
        t.read_with(cx, |t, _| t.note.is_some() && !t.reading)
    });
    assert!(shown(cx, &d, "conflict-close-v-1"));
    assert!(shown(cx, &d, "conflict-open-system-v-1"));
}

/// Supprimé côté entrant (UD) : « Garder le fichier » (`mark_resolved`, sans contenu) ou « Le
/// supprimer » (`delete`).
#[gpui::test]
fn ud_keep_or_delete(cx: &mut TestAppContext) {
    let mut c = uu();
    c.kind = "UD".into();
    c.has_incoming = false;
    let (d, _t) = opened(cx, c);
    assert!(!shown(cx, &d, "conflict-result-v-1"));
    d.fake.reply("GitConflictResolve", refused("io", "x"));
    d.fake.reply("GitConflictResolve", hashed(""));
    click(cx, &d, "conflict-keep-file-v-1");
    until(cx, "gardé", |_| resolves(&d.fake).len() == 1);
    let keep = &resolves(&d.fake)[0];
    assert!(keep.mark_resolved && keep.content.is_none() && !keep.delete);
    click(cx, &d, "conflict-delete-v-1");
    until(cx, "supprimé", |_| resolves(&d.fake).len() == 2);
    assert!(resolves(&d.fake)[1].delete);
    until(cx, "onglet fermé", |cx| gone(cx, &d));
}

/// Binaire (lien symbolique compris) : seulement garder un côté, libellés par rôle ; aucun volet.
#[gpui::test]
fn binary_take(cx: &mut TestAppContext) {
    let mut c = uu();
    c.binary = true;
    c.single_pane = true;
    let (d, _t) = opened(cx, c);
    assert!(!shown(cx, &d, "conflict-result-v-1"));
    assert!(!shown(cx, &d, "conflict-mark-v-1"));
    d.fake.reply("GitConflictResolve", hashed("h1"));
    click(cx, &d, "conflict-keep-incoming-v-1");
    until(cx, "gardé", |_| resolves(&d.fake).len() == 1);
    assert_eq!(resolves(&d.fake)[0].take(), v1::ConflictSide::Incoming);
    until(cx, "onglet fermé", |cx| gone(cx, &d));
}

/// Un seul volet : le résultat éditable s'il est en UTF-8.
#[gpui::test]
fn single_pane_over_budget(cx: &mut TestAppContext) {
    let mut c = uu();
    c.single_pane = true;
    c.current.clear();
    c.incoming.clear();
    let (d, t) = opened(cx, c);
    assert!(shown(cx, &d, "conflict-result-v-1"));
    assert!(!shown(cx, &d, "conflict-current-v-1"));
    assert_eq!(text(cx, &t), RESULT);
}

/// Un seul volet, pas en UTF-8 : un message, « Ouvrir dans l'éditeur du système » et « Marquer
/// résolu » (sans contenu : le fichier du disque).
#[gpui::test]
fn single_pane_not_utf8(cx: &mut TestAppContext) {
    let mut c = uu();
    c.single_pane = true;
    c.utf8 = false;
    let (d, _t) = opened(cx, c);
    assert!(!shown(cx, &d, "conflict-result-v-1"));
    assert!(shown(cx, &d, "conflict-open-system-v-1"));
    d.fake.reply("GitConflictResolve", hashed("h1"));
    click(cx, &d, "conflict-mark-v-1");
    until(cx, "marqué", |_| resolves(&d.fake).len() == 1);
    let mark = &resolves(&d.fake)[0];
    assert!(mark.mark_resolved && mark.content.is_none());
}

/// Résultat qui porte un caractère caché : montré échappé, en lecture seule ; un bloc gardé et ⌘S
/// écrivent les octets d'origine.
#[gpui::test]
fn hidden_result_saved_raw(cx: &mut TestAppContext) {
    let raw = "a\u{202e}b\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> f\n";
    let mut c = uu();
    c.result = format!("\u{feff}{raw}").into_bytes();
    let (d, t) = opened(cx, c);
    let shown_text = t.read_with(cx, |t, cx| t.result.read(cx).value().to_string());
    assert!(shown_text.starts_with("a\\u{202e}b\n"), "{shown_text:?}");
    assert!(shown(cx, &d, "conflict-result-v-1"));
    click(cx, &d, "conflict-take-current-v-1");
    d.fake.reply("GitConflictResolve", hashed("h1"));
    act(cx, &d, &t, ConflictSave);
    until(cx, "enregistré", |_| resolves(&d.fake).len() == 1);
    let content = resolves(&d.fake)[0].content.clone().unwrap();
    assert_eq!(content, "\u{feff}a\u{202e}b\nx\n".as_bytes());
}

/// « Envoyer au terminal » : les blocs au format `format_conflict`, collés encadrés.
#[gpui::test]
fn send_conflict_to_terminal(cx: &mut TestAppContext) {
    let (d, _t) = opened_with(cx, uu(), |fake| {
        let snapshot = v1::TerminalSnapshot {
            cols: 80,
            rows: 24,
            modes: nyris_protocol::term::modes::BRACKETED_PASTE,
            ..Default::default()
        };
        fake.attach.lock().unwrap().insert("l1".into(), snapshot);
    });
    click(cx, &d, "conflict-send-v-1");
    let inputs = |fake: &Fake| {
        fake.sent(|m| match m {
            Method::TerminalInput(i) => Some(i.data.clone()),
            _ => None,
        })
    };
    until(cx, "envoyé", |_| inputs(&d.fake).len() == 1);
    let lines: Vec<&str> = RESULT.split_inclusive('\n').collect();
    let blocks = [
        (2, 8, lines[1..8].concat()),
        (10, 14, lines[9..14].concat()),
    ];
    let refs: Vec<(u32, u32, &str)> = blocks
        .iter()
        .map(|(a, b, t)| (*a, *b, t.as_str()))
        .collect();
    let want = nyris_runtime::review::format_conflict("src/app.rs", &refs);
    assert_eq!(
        inputs(&d.fake)[0],
        crate::terminal::clipboard::paste_bytes(&want, true)
    );
}

/// En-têtes de volet et barres à l'échelle de l'interface.
#[gpui::test]
fn conflict_panes_scale_with_zoom(cx: &mut TestAppContext) {
    let (d, _t) = opened(cx, uu());
    let height = |cx: &mut TestAppContext, what: &'static str| {
        painted(cx, &d).debug_bounds(what).expect(what).size.height
    };
    for what in ["conflict-head-current-v-1", "conflict-head-result-v-1"] {
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(1.0, cx));
        assert_eq!(height(cx, what), px(BAR_HEIGHT), "{what}");
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(height(cx, what), px(2. * BAR_HEIGHT), "{what}");
    }
}

/// Fermer une vue modifiée : « Fermer sans enregistrer ? » ; confirmé, elle se ferme.
#[gpui::test]
fn close_unsaved_confirms(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    edit(cx, &d, &t, "à moi\n");
    let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    let mut vcx = painted(cx, &d);
    vcx.update(|w, cx| area.update(cx, |a, cx| a.close_view("v-1", w, cx)));
    vcx.run_until_parked();
    assert!(
        confirms()
            .iter()
            .any(|(title, _)| title == "Fermer sans enregistrer ?")
    );
    assert!(!gone(cx, &d));
    click(cx, &d, "scm-confirm-ok");
    until(cx, "fermée", |cx| gone(cx, &d));
}

fn git_changed(cx: &mut TestAppContext, d: &D) {
    let event = v1::Event {
        kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
            workspace_id: "lab".into(),
            kinds: vec!["status".into()],
            ..Default::default()
        })),
    };
    d.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
    cx.executor().advance_clock(DEBOUNCE);
    cx.run_until_parked();
}

/// `GitChanged` : relu ; même empreinte, rien ; changée sans modification ici, adoptée ; avec,
/// bandeau « Recharger », texte gardé.
#[gpui::test]
fn git_changed_syncs(cx: &mut TestAppContext) {
    let (d, t) = opened(cx, uu());
    d.fake.reply("GitConflictGet", got(uu()));
    git_changed(cx, &d);
    until(cx, "relu", |_| d.fake.asked("GitConflictGet") == 2);
    let mut other = uu();
    other.result = b"autre\n".to_vec();
    other.read_hash = "h7".into();
    d.fake.reply("GitConflictGet", got(other.clone()));
    git_changed(cx, &d);
    until(cx, "adopté", |cx| text(cx, &t) == "autre\n");
    edit(cx, &d, &t, "à moi\n");
    other.read_hash = "h8".into();
    d.fake.reply("GitConflictGet", got(other));
    git_changed(cx, &d);
    until(cx, "bandeau", |cx| t.read_with(cx, |t, _| t.stale));
    assert_eq!(text(cx, &t), "à moi\n");
    assert!(shown(cx, &d, "conflict-reload-v-1"));
}

/// Plus en conflit (résolu ailleurs) : un message et « Fermer », jamais un écran vide.
#[gpui::test]
fn not_in_conflict_says_so(cx: &mut TestAppContext) {
    let d = diff_fake_setup(cx, LEAF, |fake| {
        fake.reply(
            "GitConflictGet",
            refused("invalid_argument", "not in conflict"),
        );
    });
    let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    until(cx, "vue de conflit", |cx| {
        area.read_with(cx, |a, _| a.leaf_views.contains_key("v-1"))
    });
    let t = area
        .read_with(cx, |a, _| a.leaf_views["v-1"].clone())
        .downcast::<ConflictTab>()
        .unwrap();
    until(cx, "refus", |cx| {
        t.read_with(cx, |t, _| t.note.is_some() && !t.reading)
    });
    assert_eq!(
        t.read_with(cx, |t, _| t.note.clone()).as_deref(),
        Some("Ce fichier n'est plus en conflit")
    );
    click(cx, &d, "conflict-close-v-1");
    until(cx, "fermée", |cx| gone(cx, &d));
}

/// Les trois volets sont des régions nommées « Actuel : HEAD · main » ; les boutons de bloc disent
/// leur geste et la position du bloc (« Garder l'entrant pour le conflit 2 »).
#[gpui::test]
fn panes_named(cx: &mut TestAppContext) {
    use crate::diff::tests::{a11y_nodes, aria};
    let (d, t) = opened(cx, uu());
    let nodes = a11y_nodes(cx, &d);
    let regions = aria(&nodes, Some("Region"), "label");
    for want in [
        "Actuel : HEAD · main",
        "Entrant : feature/x",
        "Résultat : src/app.rs",
    ] {
        assert!(regions.iter().any(|r| r == want), "{want} : {regions:?}");
    }
    let buttons = aria(&nodes, Some("Button"), "label");
    for want in [
        "Garder l'actuel pour le conflit 1",
        "Garder l'entrant pour le conflit 1",
        "Garder les deux pour le conflit 1",
        "Garder la base pour le conflit 1",
    ] {
        assert!(buttons.iter().any(|b| b == want), "{want} : {buttons:?}");
    }
    act(cx, &d, &t, crate::diff::DiffNextHunk);
    let buttons = aria(&a11y_nodes(cx, &d), Some("Button"), "label");
    assert!(
        buttons
            .iter()
            .any(|b| b == "Garder l'entrant pour le conflit 2"),
        "{buttons:?}"
    );
}
