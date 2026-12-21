//! Instantané → protobuf → restauration, comparé cellule par cellule au `Term` d'origine.
//!
//! Le corpus est généré ici, en segments complets (séquence d'échappement ou texte) : les coupes tombent
//! entre deux segments, car l'état de l'analyseur `vte` (séquence entamée) n'est pas dans le `Term`.

use std::time::Instant;

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::MIN_COLUMNS;
use alacritty_terminal::term::cell::Cell;
use nyris_protocol::term::logical_lines;
use nyris_term::{Emulator, EmulatorOptions, ReplyPalette, Snapshot, SnapshotError};

const COLS: u16 = 80;
const ROWS: u16 = 24;
const HIST: usize = 1000;

const PROMPT: &str = "\x1b[1;32muser@host\x1b[0m:\x1b[34m~/proj\x1b[0m$ ";

/// Invite et sortie colorée (256 couleurs, couleur vraie, soulignement coloré), `é`, `日本`, emoji, accent
/// combinant, caractère large à cheval sur le bord droit, effacement avec fond, requêtes DA et DSR ;
/// bien plus de lignes que l'écran.
fn shell(lines: usize) -> Vec<String> {
    let mut s = vec!["\x1b]0;zsh\x07".to_string()];
    for i in 0..lines {
        s.push(PROMPT.into());
        s.push(format!("ls -la {i}"));
        s.push("\r\n".into());
        s.push("\x1b[38;5;208mcafé\x1b[0m 日本 🎉 e\u{301} ".into());
        s.push("\x1b[48;2;10;20;30mtruecolor\x1b[0m ".into());
        s.push("\x1b[4:3m\x1b[58;2;255;0;0mundercurl\x1b[59m\x1b[24m".into());
        s.push(format!(" line {i}\r\n"));
        if i % 7 == 0 {
            s.push("x".repeat(COLS as usize - 1));
            s.push("日本 wrapped tail\r\n".into());
            s.push("\x1b[41m".into());
            s.push("\x1b[K".into());
            s.push("\x1b[0m\r\n".into());
        }
        if i % 11 == 0 {
            s.push("\x1b[c".into());
            s.push("\x1b[6n".into());
        }
    }
    s.push("\x1b7".into()); // DECSC dans le primaire
    s.push(PROMPT.into());
    s.push("vim notes.md".into());
    s
}

/// Écran alternatif à la vim : titre poussé, modes, région, tabulations, G1 en tracé de lignes, DECSC.
fn alt_enter() -> Vec<String> {
    [
        "\x1b[?1049h",
        "\x1b[22;0;0t",
        "\x1b]0;vim notes.md\x07",
        "\x1b[?1h",
        "\x1b=",
        "\x1b[?2004h",
        "\x1b[?1006h",
        "\x1b[?1002h",
        "\x1b[2 q",
        "\x1b[H",
        "\x1b[2J",
        "\x1b[1;1H",
        "\x1b[44;37m NORMAL  notes.md ",
        "\x1b[K",
        "\x1b[0m",
        "\x1b[3;3H",
        "\x1b[1;31mbold red\x1b[0m ",
        "\x1b[7;3H",
        "日本 é\u{301}",
        "\x1b[2;20r",
        "\x1b[3g",
        "\x1b[1;5H",
        "\x1bH",
        "\x1b[1;13H",
        "\x1bH",
        "\x1b)0",
        "\x0e",
        "\x1b[5;10H",
        "\x1b[33;41m",
        "lqqk",
        "\x1b7",
        "\x1b[12;8H",
    ]
    .map(String::from)
    .to_vec()
}

fn alt_draw() -> Vec<String> {
    let mut s: Vec<String> = ["xqqx", "\x0f", " after-SI", "\x1b[13;1H", "a\tb\tc\td"]
        .map(String::from)
        .to_vec();
    for r in 2..20 {
        s.push(format!("\x1b[{r};1H"));
        s.push(format!("\x1b[34m~\x1b[0m line {r}"));
    }
    s.extend(
        [
            "\x1b[20;1H",
            "\n",
            "\n",
            "\n",
            "scrolled-in-region",
            "\x1b8",
            "R",
            "\x1b[23;0;0t",
        ]
        .map(String::from),
    );
    s
}

fn alt_exit() -> Vec<String> {
    let mut s: Vec<String> = [
        "\x1b[r",
        "\x1b[?1002l",
        "\x1b[?1006l",
        "\x1b[?2004l",
        "\x1b[?1l",
        "\x1b>",
        "\x1b[?1049l",
        "\x1b8",
        "\r\n",
    ]
    .map(String::from)
    .to_vec();
    for i in 0..30 {
        s.push(format!("\x1b[35mback in shell {i}\x1b[0m é日\r\n"));
    }
    s
}

/// Tabulations posées, région `5;20`, SO/SI, titres empilés (dont un poussé avant tout titre), modes divers.
fn tabs_region_charset_titles() -> Vec<String> {
    let mut s: Vec<String> = [
        "\x1b[22t", // pousse « pas de titre »
        "\x1b]0;one\x07",
        "\x1b[22;0t",
        "\x1b]2;two\x07",
        "\x1b[3g",
        "\x1b[1;5H",
        "\x1bH",
        "\x1b[1;13H",
        "\x1bH",
        "\x1b[1;30H",
        "\x1bH",
        "\x1b[2;1H",
        "a\tb\tc\td\r\n",
        "\x1b[5;20r",
        "\x1b[20;1H",
    ]
    .map(String::from)
    .to_vec();
    for i in 0..8 {
        s.push(format!("in region {i}\n"));
    }
    s.extend(
        [
            "\x1b)0",
            "\x0e",
            "lqqk",
            "\x0f",
            " ascii ",
            "\x1b(0",
            "tqu",
            "\x1b(B",
            "\x0e",
            "\x1b[5 q",
            "\x1b[?2004h",
            "\x1b[?1000h",
            "\x1b[?1006h",
            "\x1b=",
            "\x1b[4h",
            "ins",
            "\x1b[4l",
            "\x1b[23t",
            "\x0f",
            "\x1b[100;200r", // région hors de l'écran : alacritty la ramène à `rows..rows`, vide
            "x\n\n",
            "y\r\n",
            "\x1b[r",
            "\x1b[?25l",
        ]
        .map(String::from),
    );
    for i in 0..40 {
        s.push(format!("\x1b[3{}mafter {i}\x1b[0m\ttab\r\n", i % 8));
    }
    s
}

fn corpus() -> Vec<(&'static str, Vec<String>)> {
    let mut alt = shell(12);
    alt.extend(alt_enter());
    alt.extend(alt_draw());
    alt.extend(alt_exit());
    vec![
        ("shell", shell(60)),
        ("alt", alt),
        ("tabs_region_charset_titles", tabs_region_charset_titles()),
    ]
}

fn feed(emu: &mut Emulator, segments: &[String]) {
    for seg in segments {
        emu.feed(seg.as_bytes());
    }
}

fn through_bytes(snapshot: &Snapshot) -> Snapshot {
    let decoded = Snapshot::decode(&snapshot.encode()).expect("décodage");
    assert_eq!(&decoded, snapshot, "protobuf aller-retour");
    decoded
}

/// Égalité de cellule : caractère, couleurs, drapeaux (largeur comprise), accents, couleur de soulignement.
fn same_cell(a: &Cell, b: &Cell) -> bool {
    let zw = |c: &Cell| c.zerowidth().unwrap_or(&[]).to_vec();
    (a.c, a.fg, a.bg, a.flags, zw(a), a.underline_color())
        == (b.c, b.fg, b.bg, b.flags, zw(b), b.underline_color())
}

fn diff_grid(name: &str, a: &Grid<Cell>, b: &Grid<Cell>, out: &mut Vec<String>) {
    if a.history_size() != b.history_size() {
        out.push(format!(
            "{name}: historique {} contre {}",
            a.history_size(),
            b.history_size()
        ));
        return;
    }
    if (a.columns(), a.screen_lines()) != (b.columns(), b.screen_lines()) {
        out.push(format!("{name}: dimensions"));
        return;
    }
    let mut n = 0;
    for l in -(a.history_size() as i32)..a.screen_lines() as i32 {
        for c in 0..a.columns() {
            let (x, y) = (&a[Line(l)][Column(c)], &b[Line(l)][Column(c)]);
            if !same_cell(x, y) {
                if n < 3 {
                    out.push(format!("{name} ({l},{c}): {x:?} contre {y:?}"));
                }
                n += 1;
            }
        }
    }
    if n > 0 {
        out.push(format!("{name}: {n} cellules différentes"));
    }
    if a.cursor != b.cursor {
        out.push(format!(
            "{name}: curseur {:?} contre {:?}",
            a.cursor, b.cursor
        ));
    }
    if a.saved_cursor != b.saved_cursor {
        out.push(format!(
            "{name}: curseur sauvegardé {:?} contre {:?}",
            a.saved_cursor, b.saved_cursor
        ));
    }
}

/// Oracle : le `Term` lui-même, lu par les accesseurs du correctif (les deux grilles et l'état privé).
fn diff(a: &Emulator, b: &Emulator) -> Vec<String> {
    let (x, y) = (a.term(), b.term());
    let mut o = vec![];
    diff_grid("active", x.grid(), y.grid(), &mut o);
    diff_grid("inactive", x.inactive_grid(), y.inactive_grid(), &mut o);
    if x.mode() != y.mode() {
        o.push(format!("modes {:?} contre {:?}", x.mode(), y.mode()));
    }
    if x.cursor_style_set() != y.cursor_style_set() {
        o.push(format!(
            "forme posée par le programme {} contre {}",
            x.cursor_style_set(),
            y.cursor_style_set()
        ));
    }
    if x.cursor_style() != y.cursor_style() {
        o.push(format!(
            "forme du curseur {:?} contre {:?}",
            x.cursor_style(),
            y.cursor_style()
        ));
    }
    if x.tab_stops() != y.tab_stops() {
        o.push("tabulations".into());
    }
    if x.scroll_region() != y.scroll_region() {
        o.push(format!(
            "région {:?} contre {:?}",
            x.scroll_region(),
            y.scroll_region()
        ));
    }
    if x.active_charset() != y.active_charset() {
        o.push(format!(
            "jeu actif {:?} contre {:?}",
            x.active_charset(),
            y.active_charset()
        ));
    }
    if x.keyboard_mode_stacks() != y.keyboard_mode_stacks() {
        o.push(format!(
            "piles kitty {:?} contre {:?}",
            x.keyboard_mode_stacks(),
            y.keyboard_mode_stacks()
        ));
    }
    if x.title() != y.title() || x.title_stack() != y.title_stack() {
        o.push(format!(
            "titres {:?} {:?} contre {:?} {:?}",
            x.title(),
            x.title_stack(),
            y.title(),
            y.title_stack()
        ));
    }
    o
}

fn assert_same(a: &Emulator, b: &Emulator, ctx: &str) {
    let d = diff(a, b);
    assert!(d.is_empty(), "{ctx}:\n  {}", d.join("\n  "));
}

/// Coupe, instantané, protobuf, restauration, puis la suite du flux sur l'original et la copie.
fn check_cut(segments: &[String], cut: usize, ctx: &str) {
    let mut orig = Emulator::new(COLS, ROWS, HIST);
    feed(&mut orig, &segments[..cut]);
    let mut copy = Emulator::restore(&through_bytes(&orig.snapshot()), HIST);
    assert_same(&orig, &copy, &format!("{ctx}, juste après la restauration"));
    orig.take_replies();
    for seg in &segments[cut..] {
        orig.feed(seg.as_bytes());
        copy.feed(seg.as_bytes());
        assert_eq!(
            orig.take_replies(),
            copy.take_replies(),
            "{ctx}: réponses sur {seg:?}"
        );
    }
    assert_same(&orig, &copy, &format!("{ctx}, fin du flux"));
}

#[test]
fn roundtrip_at_every_cut() {
    for (name, segments) in corpus() {
        let n = segments.len();
        let step = (n / 40).max(1);
        let mut cuts: Vec<usize> = (0..=n).step_by(step).chain([n]).collect();
        // Toutes les coupes en plein écran alternatif.
        let mut emu = Emulator::new(COLS, ROWS, HIST);
        for (i, seg) in segments.iter().enumerate() {
            emu.feed(seg.as_bytes());
            if emu.alt_screen() {
                cuts.push(i + 1);
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        if name == "alt" {
            assert!(cuts.len() > 60, "coupes en alt : {}", cuts.len());
        }
        for cut in cuts {
            check_cut(
                &segments,
                cut,
                &format!("{name} coupé au segment {cut}/{n}"),
            );
        }
    }
}

/// Un redimensionnement en écran alternatif déplace le curseur du primaire sans son curseur sauvegardé :
/// les deux doivent revenir à l'identique.
#[test]
fn roundtrip_after_resize_in_alt() {
    let mut pre = shell(30);
    pre.push(" --long-argument".repeat(3)); // curseur en colonne 78 : repassé à la ligne en 70 colonnes
    pre.extend(alt_enter());
    for (cols, rows) in [(70, 20), (100, 30)] {
        let mut orig = Emulator::new(COLS, ROWS, HIST);
        feed(&mut orig, &pre);
        orig.resize(cols, rows);
        if cols == 70 {
            let primary = orig.term().inactive_grid();
            assert_ne!(
                primary.cursor, primary.saved_cursor,
                "le cas visé doit se produire"
            );
        }
        let mut copy = Emulator::restore(&through_bytes(&orig.snapshot()), HIST);
        assert_same(&orig, &copy, "après la restauration");
        let rest: Vec<String> = alt_draw().into_iter().chain(alt_exit()).collect();
        feed(&mut orig, &rest);
        feed(&mut copy, &rest);
        assert_same(
            &orig,
            &copy,
            &format!("{cols}x{rows}, après la sortie de l'alt"),
        );
    }
}

#[test]
fn restore_sends_no_replies() {
    let mut orig = Emulator::new(COLS, ROWS, HIST);
    orig.feed(b"\x1b[c\x1b[>c\x1b[5n\x1b[6n\x1b]10;?\x07\x1b]11;?\x07\x1b[14t\x1b[18t");
    assert!(!orig.take_replies().is_empty());
    let mut copy = Emulator::restore(&orig.snapshot(), HIST);
    assert_eq!(copy.take_replies(), b"");
}

#[test]
fn replies_to_da_and_dsr() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"\x1b[c");
    assert_eq!(emu.take_replies(), b"\x1b[?6c");
    emu.feed(b"\x1b[5n");
    assert_eq!(emu.take_replies(), b"\x1b[0n");
    emu.feed(b"\x1b[3;7H\x1b[6n");
    assert_eq!(emu.take_replies(), b"\x1b[3;7R");
    // Ordre conservé : une requête de couleur suivie de DA (sentinelle des applications).
    emu.feed(b"\x1b]11;?\x07\x1b[c");
    assert_eq!(
        emu.take_replies(),
        b"\x1b]11;rgb:2828/2c2c/3434\x07\x1b[?6c"
    );
    assert_eq!(emu.take_replies(), b"");
}

#[test]
fn osc11_uses_reply_palette() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    // One Dark et cellule de 8×17 px tant qu'aucun client n'est attaché.
    emu.feed(b"\x1b]10;?\x07\x1b]11;?\x1b\\");
    assert_eq!(
        emu.take_replies(),
        b"\x1b]10;rgb:abab/b2b2/bfbf\x07\x1b]11;rgb:2828/2c2c/3434\x1b\\"
    );
    emu.feed(b"\x1b[14t");
    assert_eq!(emu.take_replies(), b"\x1b[4;408;640t");

    emu.set_reply_palette(ReplyPalette {
        foreground: [0, 0, 0],
        background: [0xff, 0xfe, 0xfd],
    });
    emu.set_cell_size(10, 20);
    emu.feed(b"\x1b]11;?\x07\x1b]10;?\x07\x1b[14t");
    assert_eq!(
        emu.take_replies(),
        b"\x1b]11;rgb:ffff/fefe/fdfd\x07\x1b]10;rgb:0000/0000/0000\x07\x1b[4;480;800t"
    );

    // Une couleur posée par l'application l'emporte sur la palette.
    emu.feed(b"\x1b]11;rgb:12/34/56\x07\x1b]11;?\x07");
    assert_eq!(emu.take_replies(), b"\x1b]11;rgb:1212/3434/5656\x07");
}

#[test]
fn snapshot_size_budget() {
    let (cols, rows, hist) = (120, 40, 5000);
    let mut emu = Emulator::new(cols, rows, hist);
    for i in 0..(hist + rows as usize) {
        emu.feed(format!("{PROMPT}{:.<22}\r\n", format!("line {i}")).as_bytes());
    }
    assert_eq!(emu.term().grid().history_size(), hist);

    let t = Instant::now();
    let snapshot = emu.snapshot();
    let t_snapshot = t.elapsed();
    let t = Instant::now();
    let bytes = snapshot.encode();
    let t_encode = t.elapsed();
    let t = Instant::now();
    let decoded = Snapshot::decode(&bytes).unwrap();
    let t_decode = t.elapsed();
    let t = Instant::now();
    let copy = Emulator::restore(&decoded, hist);
    let t_restore = t.elapsed();
    eprintln!(
        "instantané 120x40 + {hist} lignes : {} octets ; snapshot {t_snapshot:?}, encode {t_encode:?}, \
         decode {t_decode:?}, restore {t_restore:?}",
        bytes.len()
    );
    assert!(bytes.len() < 1024 * 1024, "{} octets", bytes.len());
    assert_same(&emu, &copy, "120x40");

    let chunks = snapshot.chunks(64 * 1024);
    assert!(chunks.iter().all(|c| c.len() <= 64 * 1024));
    assert_eq!(chunks.concat(), bytes);
}

#[test]
fn rows_api() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"\x1b]2;hello\x07\x1b[31mred\x1b[0m plain\r\n");
    for i in 0..30 {
        emu.feed(format!("row {i}\r\n").as_bytes());
    }
    assert_eq!(emu.title(), Some("hello"));
    assert!(!emu.alt_screen());
    let visible = emu.visible_rows();
    assert_eq!(visible.len(), ROWS as usize);
    let text = |row: &nyris_term::Row| row.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    assert_eq!(text(&visible[ROWS as usize - 2]), "row 29");
    // Historique : index 0 = la ligne juste au-dessus de l'écran.
    let history = emu.scrollback_rows(0..100);
    assert_eq!(history.len(), 31 + 1 - ROWS as usize);
    assert_eq!(text(&history[0]), "row 6");
    let first = history.last().unwrap();
    assert_eq!(first.runs[0].text, "red");
    assert_eq!(first.runs[1].text, " plain");
    assert!(emu.scrollback_rows(500..600).is_empty());
}

#[test]
fn frame_accessors() {
    let mut emu = Emulator::new(COLS, ROWS, nyris_term::DEFAULT_SCROLLBACK);
    assert_eq!(nyris_term::DEFAULT_SCROLLBACK, 5000);
    assert_eq!(emu.size(), (COLS, ROWS));
    emu.feed(b"ab[3;5H[6 q[?1h");
    assert!(emu.take_bell());
    assert!(!emu.take_bell());
    let cursor = emu.cursor();
    assert_eq!((cursor.line, cursor.col), (2, 4));
    // Barre (2), sans clignotement, posée par le programme ; mode curseur application (APP_CURSOR = 1 << 1).
    assert_eq!(emu.cursor_style(), (2, false, true));
    assert_ne!(emu.modes() & 1 << 1, 0);
    assert_eq!(emu.history_size(), 0);
    for i in 0..30 {
        emu.feed(format!("{i}\r\n").as_bytes());
    }
    assert_eq!(emu.history_size(), 30 + 3 - ROWS as usize);
}

#[test]
fn decode_rejects_only_garbage_and_clamps_the_rest() {
    let invalid = |s: &Snapshot| {
        matches!(
            Snapshot::decode(&s.encode()),
            Err(SnapshotError::Invalid(_))
        )
    };
    assert!(matches!(
        Snapshot::decode(b"\xff\xff\xff"),
        Err(SnapshotError::Decode(_))
    ));
    let good = Emulator::new(COLS, ROWS, HIST).snapshot();
    for (cols, rows) in [
        (0, ROWS),
        (MIN_COLUMNS as u16 - 1, ROWS),
        (1001, ROWS),
        (COLS, 0),
        (COLS, 1001),
    ] {
        assert!(
            invalid(&Snapshot {
                cols,
                rows,
                ..good.clone()
            }),
            "{cols}x{rows}"
        );
    }

    let mut bad = good.clone();
    bad.primary.cursor.line = 500;
    bad.alt.saved_cursor.col = 500;
    bad.tabs.push(COLS);
    bad.scroll_region = (10, 5);
    bad.charset = 9;
    bad.cursor_shape = 9;
    let fixed = Snapshot::decode(&bad.encode()).expect("ramené dans la grille");
    assert_eq!(
        (fixed.primary.cursor.line, fixed.alt.saved_cursor.col),
        (ROWS as u32 - 1, COLS as u32 - 1)
    );
    assert_eq!(fixed.tabs, good.tabs);
    assert_eq!(fixed.scroll_region, (0, ROWS));
    assert_eq!((fixed.charset, fixed.cursor_shape), (3, 4));
    Emulator::restore(&fixed, HIST);
}

/// `\e[100;200r` vient d'une sortie quelconque : l'instantané doit rester décodable et exact.
#[test]
fn hostile_scroll_region_roundtrips() {
    let mut segments = shell(3);
    segments.extend(["\x1b[100;200r", "a\n\n\n", "b\r\n", "\x1b[3;5r", "c\n\n"].map(String::from));
    for cut in 0..=segments.len() {
        check_cut(&segments, cut, &format!("coupé au segment {cut}"));
    }
}

/// Dimensions hors bornes (0, 1 colonne, 65535) : ni panique, ni instantané indécodable.
#[test]
fn extreme_sizes_are_clamped() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    feed(&mut emu, &shell(5));
    for (cols, rows) in [(1, 1), (0, 0), (2, 3), (65535, 65535), (1, 50)] {
        emu.resize(cols, rows);
        emu.feed("日本🎉 e\u{301} wide 日\r\n".as_bytes());
        let copy = Emulator::restore(&through_bytes(&emu.snapshot()), HIST);
        assert_same(&emu, &copy, &format!("{cols}x{rows}"));
    }
    // Titre démesuré, poussé sur la pile : tronqué à 1 Kio sur une frontière de caractère.
    emu.feed(format!("\x1b]2;{}\x07\x1b[22t", "é".repeat(5000)).as_bytes());
    let snapshot = through_bytes(&emu.snapshot());
    let title = snapshot.title.as_deref().unwrap();
    assert!(
        title.len() <= 1024 && title.chars().all(|c| c == 'é'),
        "{}",
        title.len()
    );
    assert_eq!(snapshot.title_stack.last().unwrap().as_deref(), Some(title));
    Emulator::restore(&snapshot, HIST);

    let huge = Emulator::new(65535, 65535, 0);
    assert_eq!(
        (huge.term().columns(), huge.term().screen_lines()),
        (1000, 1000)
    );
    Snapshot::decode(&huge.snapshot().encode()).expect("décodable");
}

/// Générateur déterministe (xorshift64*), sans dépendance.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Octets aléatoires riches en séquences (mises à jour synchronisées comprises) : chaque état atteint
/// est amené à un point sûr, passe par instantané, protobuf et restauration, sans erreur ni panique, et
/// redonne le même `Term`. La suite du flux et des redimensionnements, sur l'original et sur la copie,
/// garde les deux identiques : c'est ce que rejoue le démon (point de reprise puis journal).
#[test]
fn random_bytes_always_roundtrip() {
    const PIECES: &[&str] = &[
        "\x1b[",
        "\x1b[?",
        ";",
        "0",
        "1",
        "2",
        "5",
        "9",
        "12",
        "47",
        "200",
        "999",
        "H",
        "J",
        "K",
        "m",
        "r",
        "t",
        "q",
        " q",
        "h",
        "l",
        "A",
        "B",
        "C",
        "D",
        "G",
        "L",
        "M",
        "P",
        "S",
        "T",
        "X",
        "@",
        "g",
        "n",
        "c",
        "Z",
        "\x1b7",
        "\x1b8",
        "\x1bH",
        "\x1bM",
        "\x1bD",
        "\x1bE",
        "\x1bc",
        "\x0e",
        "\x0f",
        "\x1b)0",
        "\x1b(0",
        "\x1b(B",
        "\x1b]0;",
        "\x1b]2;",
        "\x1b]10;?",
        "\x1b]11;?",
        "\x07",
        "\x1b\\",
        "\n",
        "\r",
        "\t",
        "\x08",
        "日",
        "🎉",
        "e\u{301}",
        "\u{200b}",
        "x",
        "y",
        " ",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1b[?47h",
        "\x1b[?1047l",
        "\x1b[22t",
        "\x1b[23t",
        "\x1b[22;0t",
        "\x1b[?6h",
        "\x1b[?6l",
        "\x1b[4h",
        "\x1b[?7l",
        "\x1b[?7h",
        "\x1b[20h",
        "\x1b[58:5:3m",
        "\x1b[4:3m",
        "\x1b[38;2;1;2;3m",
        "\x1b[48;5;100m",
        "\x1b[?2026h",
        "\x1b[?2026l",
    ];
    let random = |rng: &mut Rng| {
        let mut bytes = Vec::new();
        for _ in 0..rng.below(120) {
            if rng.below(20) == 0 {
                bytes.push(rng.next() as u8);
            } else {
                bytes.extend_from_slice(PIECES[rng.below(PIECES.len())].as_bytes());
            }
        }
        bytes
    };
    let size = |rng: &mut Rng| (1 + rng.below(30) as u16, 1 + rng.below(12) as u16);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut forced = 0;
    for case in 0..3000 {
        let mut emu = Emulator::new(20, 8, 50);
        for _ in 0..1 + rng.below(4) {
            emu.feed(&random(&mut rng));
            if rng.below(4) == 0 {
                let (cols, rows) = size(&mut rng);
                emu.resize(cols, rows);
            }
        }
        if !emu.at_safe_point() {
            forced += 1;
            emu.force_safe_point();
        }
        assert!(emu.at_safe_point(), "cas {case} : point sûr forcé");
        let bytes = emu.snapshot().encode();
        let decoded = Snapshot::decode(&bytes).unwrap_or_else(|e| panic!("cas {case} : {e}"));
        let mut copy = Emulator::restore(&decoded, 50);
        assert_same(&emu, &copy, &format!("cas {case}"));
        emu.take_replies();
        for _ in 0..1 + rng.below(3) {
            let bytes = random(&mut rng);
            emu.feed(&bytes);
            copy.feed(&bytes);
            assert_eq!(
                emu.take_replies(),
                copy.take_replies(),
                "cas {case} : réponses"
            );
            if rng.below(3) == 0 {
                let (cols, rows) = size(&mut rng);
                emu.resize(cols, rows);
                copy.resize(cols, rows);
            }
        }
        emu.force_safe_point();
        copy.force_safe_point();
        assert_same(&emu, &copy, &format!("cas {case}, après la suite"));
    }
    // Les deux chemins sont pris : point sûr naturel et point sûr forcé.
    assert!((100..2900).contains(&forced), "{forced} points sûrs forcés");
}

/// Mise à jour synchronisée jamais terminée : les octets restent retenus (pas de point sûr) jusqu'à
/// `flush_sync`, qui les applique ; une séquence entamée n'est pas un point sûr.
#[test]
fn safe_points() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    assert!(emu.at_safe_point());
    let before = std::time::Instant::now();
    emu.feed(b"\x1b[?2026hretenu");
    assert!(!emu.at_safe_point());
    let deadline = emu.sync_deadline().unwrap();
    assert!(
        deadline >= before + nyris_term::SYNC_TIMEOUT,
        "1 s après `?2026h`"
    );
    let row = |emu: &Emulator| {
        emu.visible_rows()[0]
            .runs
            .iter()
            .map(|r| r.text.clone())
            .collect::<String>()
    };
    assert_eq!(row(&emu).trim_end(), "");
    emu.flush_sync();
    assert!(emu.at_safe_point());
    assert_eq!(emu.sync_deadline(), None);
    assert_eq!(row(&emu).trim_end(), "retenu");
    for partial in [&b"\x1b["[..], b"\x1b]0;titre", b"\xe6\x97", b"\x1bP1"] {
        emu.feed(partial);
        assert!(!emu.at_safe_point(), "{partial:?}");
        emu.force_safe_point();
        assert!(emu.at_safe_point(), "{partial:?}");
    }
}

/// Titres hostiles : 10 000 empilements de titres de 100 Kio. La mémoire des titres reste bornée
/// (64 entrées d'au plus 1 Kio, titre vivant compris), et l'instantané fait l'aller-retour.
#[test]
fn title_memory_is_bounded() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    let big = "t".repeat(100 * 1024);
    for i in 0..10_000 {
        // Un titre neuf de 100 Kio tous les 100 empilements : 10 Mo à analyser au lieu de 1 Go.
        if i % 100 == 0 {
            emu.feed(format!("\x1b]2;{i}{big}\x07").as_bytes());
        }
        emu.feed(b"\x1b[22t");
    }
    let term = emu.term();
    let stack = term.title_stack();
    let stacked: usize = stack.iter().flatten().map(String::len).sum();
    assert!(stack.len() <= 64, "{}", stack.len());
    assert!(stacked <= 64 * 1024, "{stacked}");
    assert!(term.title().is_some_and(|t| t.len() <= 1024));

    let copy = Emulator::restore(&through_bytes(&emu.snapshot()), HIST);
    assert_same(&emu, &copy, "titres bornés");

    // Un instantané forgé (pile et titres démesurés) est borné au décodage.
    let mut forged = emu.snapshot();
    forged.title = Some(big.clone());
    forged.title_stack = (0..200).map(|i| Some(format!("{i}{big}"))).collect();
    let decoded = Snapshot::decode(&forged.encode()).expect("décodage");
    assert_eq!(decoded.title_stack.len(), 64);
    assert!(
        decoded.title_stack[63]
            .as_deref()
            .unwrap()
            .starts_with("199")
    );
    assert!(decoded.title.as_deref().is_some_and(|t| t.len() <= 1024));
    assert!(
        decoded
            .title_stack
            .iter()
            .flatten()
            .all(|t| t.len() <= 1024)
    );
}

/// Couleurs posées par l'application (OSC 4, OSC 11) : dans l'instantané, réappliquées à la restauration ;
/// un index hors palette (point de reprise forgé) est écarté au décodage.
#[test]
fn color_overrides_survive_roundtrip() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"\x1b]4;1;rgb:12/34/56\x07\x1b]11;rgb:00/00/00\x07");
    let expected = vec![(1, [0x12, 0x34, 0x56]), (257, [0, 0, 0])];
    assert_eq!(emu.color_overrides(), expected);
    let snapshot = through_bytes(&emu.snapshot());
    assert_eq!(snapshot.colors, expected);
    let copy = Emulator::restore(&snapshot, HIST);
    assert_eq!(copy.color_overrides(), expected);
    assert_same(&emu, &copy, "couleurs");

    let mut forged = emu.snapshot();
    forged.colors.push((269, [1, 2, 3]));
    forged.colors.push((u16::MAX, [1, 2, 3]));
    let decoded = Snapshot::decode(&forged.encode()).expect("décodage");
    assert_eq!(decoded.colors, expected);
    Emulator::restore(&decoded, HIST);
}

/// Un bloc fixe demandé par le programme (DECSCUSR 2) se distingue du défaut et survit à la
/// restauration ; DECSCUSR 0 rend le défaut. Un instantané sans le bit (antérieur) mais avec une forme
/// autre que le défaut la garde posée.
#[test]
fn program_cursor_style_survives_roundtrip() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    assert_eq!(emu.cursor_style(), (0, false, false));
    emu.feed(b"\x1b[2 q");
    assert_eq!(emu.cursor_style(), (0, false, true));
    let snapshot = through_bytes(&emu.snapshot());
    assert!(snapshot.cursor_style_set);
    let copy = Emulator::restore(&snapshot, HIST);
    assert_eq!(copy.cursor_style(), (0, false, true));
    assert_same(&emu, &copy, "bloc fixe posé");

    emu.feed(b"\x1b[0 q");
    assert_eq!(emu.cursor_style(), (0, false, false));
    let copy = Emulator::restore(&through_bytes(&emu.snapshot()), HIST);
    assert_eq!(copy.cursor_style(), (0, false, false));

    let mut legacy = emu.snapshot();
    legacy.cursor_shape = 2;
    let decoded = Snapshot::decode(&legacy.encode()).expect("décodage");
    assert!(decoded.cursor_style_set);
    assert_eq!(
        Emulator::restore(&decoded, HIST).cursor_style(),
        (2, false, true)
    );
}

/// La limite d'historique voyage avec l'instantané, 0 compris (aucun historique).
#[test]
fn scrollback_limit_in_snapshot() {
    for limit in [HIST, 0] {
        let emu = Emulator::new(COLS, ROWS, limit);
        let snapshot = through_bytes(&emu.snapshot());
        assert_eq!(snapshot.scrollback_limit, limit as u32);
    }
}

/// Lignes entrées dans l'historique, comptées même quand il est plein ; aucune sans historique.
#[test]
fn lines_pushed_counts_past_a_full_history() {
    let mut emu = Emulator::new(COLS, ROWS, 10);
    emu.feed("x\r\n".repeat(100).as_bytes());
    assert_eq!(emu.history_size(), 10);
    assert_eq!(emu.lines_pushed(), 100 + 1 - u64::from(ROWS));
    let mut none = Emulator::new(COLS, ROWS, 0);
    none.feed("x\r\n".repeat(100).as_bytes());
    assert_eq!(none.lines_pushed(), 0);
}

/// Liens OSC 8 : portés par les lignes de l'instantané (une cible par lien, désignée par ses suites),
/// rendus aux cellules à la restauration, à l'écran comme dans l'historique ; une espace liée en fin
/// de ligne est gardée ; une cible de plus de 2048 octets est ignorée.
#[test]
fn hyperlink_survives_roundtrip() {
    let long = format!("https://a.b/{}", "x".repeat(2048));
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"avant \x1b]8;;https://a.b/c\x1b\\lien\x1b]8;;\x1b\\ apr\xc3\xa8s ");
    emu.feed(b"\x1b]8;id=x;file:///tmp/f\x07\x1b[31mrouge\x1b[0m \x1b]8;;\x07\r\n");
    emu.feed(format!("\x1b]8;;{long}\x1b\\trop long\x1b]8;;\x1b\\\r\n").as_bytes());
    let uri = |emu: &Emulator, line: i32, col: usize| {
        emu.term().grid()[Line(line)][Column(col)]
            .hyperlink()
            .map(|h| h.uri().to_owned())
    };
    assert_eq!(uri(&emu, 0, 6).as_deref(), Some("https://a.b/c"));

    let snapshot = through_bytes(&emu.snapshot());
    let row = &snapshot.primary.rows[0];
    assert_eq!(row.links, ["https://a.b/c", "file:///tmp/f"]);
    let links: Vec<_> = nyris_protocol::term::cells(row)
        .iter()
        .map(|c| c.link)
        .collect();
    let mut expected = vec![None; 6];
    expected.extend([Some("https://a.b/c"); 4]);
    expected.extend([None; 7]);
    expected.extend([Some("file:///tmp/f"); 6]);
    assert_eq!(links, expected);
    assert!(snapshot.primary.rows[1].links.is_empty());

    let copy = Emulator::restore(&snapshot, HIST);
    assert_same(&emu, &copy, "liens");
    for line in 0..2 {
        for col in 0..COLS as usize {
            let want = uri(&emu, line, col).filter(|u| u.len() <= 2048);
            assert_eq!(uri(&copy, line, col), want, "({line}, {col})");
        }
    }
    // Les cellules d'un même lien partagent une cible, comme après `ESC ] 8`.
    let cell = |l: i32, c: usize| copy.term().grid()[Line(l)][Column(c)].hyperlink();
    assert_eq!(cell(0, 6), cell(0, 9));
    // Volontaire : seules les cibles (URI) survivent, pas les id OSC 8 (`id=x` ici). La restauration
    // en fabrique de neufs ; le protocole ne porte pas d'id.
    let orig = emu.term().grid()[Line(0)][Column(17)].hyperlink().unwrap();
    let restored = cell(0, 17).unwrap();
    assert_eq!((orig.id(), restored.uri()), ("x", orig.uri()));
    assert_ne!(restored.id(), orig.id());

    // Dans l'historique : la ligne y passe, le lien reste.
    for _ in 0..ROWS {
        emu.feed(b"\r\n");
    }
    let snapshot = through_bytes(&emu.snapshot());
    let old = snapshot
        .primary
        .scrollback
        .iter()
        .find(|r| !r.links.is_empty())
        .expect("ligne liée dans l'historique");
    assert_eq!(old.links, ["https://a.b/c", "file:///tmp/f"]);
    let copy = Emulator::restore(&snapshot, HIST);
    let history = copy.scrollback_rows(0..100);
    assert!(history.iter().any(|r| r.links == old.links));
}

/// Protocole clavier kitty : les piles des modes (écran courant, autre écran) voyagent avec
/// l'instantané ; la copie répond à `\e[?u` comme l'original.
#[test]
fn kitty_flags_survive_restore() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"\x1b[>1u");
    emu.feed(b"\x1b[?u");
    assert_eq!(emu.take_replies(), b"\x1b[?1u");
    let mut copy = Emulator::restore(&through_bytes(&emu.snapshot()), HIST);
    assert_same(&emu, &copy, "mode kitty");
    copy.feed(b"\x1b[?u");
    assert_eq!(copy.take_replies(), b"\x1b[?1u");

    // Écran alternatif : sa pile à lui, celle du primaire rendue à la sortie.
    emu.feed(b"\x1b[?1049h\x1b[>11u\x1b[>3u");
    let mut copy = Emulator::restore(&through_bytes(&emu.snapshot()), HIST);
    assert_same(&emu, &copy, "mode kitty dans l'écran alternatif");
    for e in [&mut emu, &mut copy] {
        e.feed(b"\x1b[<u\x1b[?u\x1b[?1049l\x1b[?u");
        assert_eq!(e.take_replies(), b"\x1b[?11u\x1b[?1u");
    }

    // `CSI = flags u` change le mode sans toucher la pile (alacritty) : le mode suit quand même.
    let mut set = Emulator::new(COLS, ROWS, HIST);
    set.feed(b"\x1b[=9u");
    assert_same(
        &set,
        &Emulator::restore(&through_bytes(&set.snapshot()), HIST),
        "mode posé par CSI = u",
    );

    // Piles forgées : bornées à 4096 entrées (les plus récentes), bits inconnus écartés.
    let mut forged = emu.snapshot();
    forged.keyboard_modes = (0..5000)
        .map(|i| if i == 4999 { 0xff } else { 1 })
        .collect();
    let decoded = Snapshot::decode(&forged.encode()).expect("décodage");
    assert_eq!(decoded.keyboard_modes.len(), 4096);
    assert_eq!(decoded.keyboard_modes.last(), Some(&0x1f));
    Emulator::restore(&decoded, HIST);
}

/// Pile des modes kitty pleine : le plus ancien mode sort, pas un titre (bogue amont), et une pile
/// des titres vide ne fait pas paniquer.
#[test]
fn push_keyboard_mode_overflow_keeps_titles() {
    for titles in [0, 1] {
        let mut emu = Emulator::new(COLS, ROWS, HIST);
        for _ in 0..titles {
            emu.feed(b"\x1b]2;titre\x07\x1b[22t");
        }
        emu.feed(&b"\x1b[>1u".repeat(4097));
        let term = emu.term();
        assert_eq!(term.title_stack().len(), titles);
        assert_eq!(term.keyboard_mode_stacks().0.len(), 4096);
    }
}

/// OSC au-delà de 160 Kio (correctif `nyris-patch` de `vte`) : ignoré jusqu'à son terminateur (BEL, ST,
/// CAN, SUB, ou un ESC nu, dont la suite est lue comme une séquence), même coupé en plusieurs lectures ;
/// l'analyseur repart propre. Un OSC 52 de 128 Kio de base64 passe.
#[test]
fn oversized_osc_is_dropped_and_parser_recovers() {
    let text = |row: &nyris_term::Row| row.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    let oversized = |emu: &mut Emulator| {
        emu.feed(b"\x1b]2;");
        for _ in 0..4 {
            emu.feed(&[b'x'; 64 * 1024]);
        }
    };
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(b"\x1b]2;avant\x07");

    // BEL, puis du texte.
    oversized(&mut emu);
    emu.feed(b"\x07suite");
    assert_eq!(emu.title(), Some("avant"));
    assert!(emu.at_safe_point());
    assert_eq!(text(&emu.visible_rows()[0]).trim_end(), "suite");

    // ST (ESC \\), CAN, SUB.
    for end in [&b"\x1b\\"[..], b"\x18", b"\x1a"] {
        oversized(&mut emu);
        emu.feed(end);
        assert_eq!(emu.title(), Some("avant"), "terminateur {end:?}");
        assert!(emu.at_safe_point(), "terminateur {end:?}");
    }

    // ESC nu : la séquence trop longue est ignorée, l'ESC ouvre la suivante (CUP ligne 3).
    oversized(&mut emu);
    emu.feed(b"\x1b[3;1Hesc");
    assert_eq!(emu.title(), Some("avant"));
    assert_eq!(text(&emu.visible_rows()[2]).trim_end(), "esc");

    // 128 Kio de base64 (« AAAA » décode en trois octets nuls) : sous la borne, reçu.
    let mut osc52 = b"\x1b]52;c;".to_vec();
    osc52.extend([b'A'; 128 * 1024]);
    osc52.push(0x07);
    emu.feed(&osc52);
    assert_eq!(emu.take_clipboard().map(|c| c.len()), Some(96 * 1024));
    emu.feed(b"\x1b]2;apres\x07");
    assert_eq!(emu.title(), Some("apres"));
    assert!(emu.at_safe_point());
}

/// Émulateur de 80 colonnes, `\r\n` en fin de ligne pleine recollé ou non (ConPTY).
fn conpty(join: bool) -> Emulator {
    let opts = EmulatorOptions {
        join_crlf_at_margin: join,
        ..EmulatorOptions::default()
    };
    Emulator::with_options(COLS, ROWS, &opts)
}

/// Lignes logiques de l'écran, sans les lignes vides du bas.
fn screen_lines(emu: &Emulator) -> Vec<String> {
    let mut lines = logical_lines(&emu.visible_rows(), COLS.into());
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// ConPTY coupe une ligne longue par `\r\n` à la marge : la rangée est repliée, la ligne logique entière.
/// En bas de l'écran aussi (le `\n` y fait défiler) : le repli reste sur la rangée partie en historique.
#[test]
fn conpty_crlf_at_margin_joins_line() {
    let mut emu = conpty(true);
    emu.feed(format!("{}\r\nb", "a".repeat(80)).as_bytes());
    assert_eq!(screen_lines(&emu), [format!("{}b", "a".repeat(80))]);

    let mut emu = conpty(true);
    emu.feed(&b"\r\n".repeat(ROWS as usize - 1));
    emu.feed(format!("{}\r\nb", "c".repeat(80)).as_bytes());
    assert!(emu.visible_rows()[ROWS as usize - 2].wrapped);
    assert_eq!(
        screen_lines(&emu).last().unwrap(),
        &format!("{}b", "c".repeat(80))
    );
}

/// Sans l'option (Unix) : `\r\n` reste une coupure dure, même à la marge.
#[test]
fn crlf_join_off_by_default() {
    let mut emu = Emulator::new(COLS, ROWS, HIST);
    emu.feed(format!("{}\r\nb", "a".repeat(80)).as_bytes());
    assert_eq!(screen_lines(&emu), ["a".repeat(80), "b".into()]);
}

/// Avec l'option, seule une ligne pleine au retour à la ligne en attente est recollée : ligne courte,
/// `\r` seul suivi d'un texte, `\r` puis autre chose qu'un `\n`, ou retour automatique coupé (DECAWM).
#[test]
fn crlf_before_margin_stays_hard() {
    let mut emu = conpty(true);
    emu.feed(format!("{}\r\nb", "a".repeat(79)).as_bytes());
    assert_eq!(screen_lines(&emu), ["a".repeat(79), "b".into()]);

    // `\r`, texte, puis `\n` : le `\r` n'est plus suivi du saut de ligne.
    let mut emu = conpty(true);
    emu.feed(format!("{}\rx\r\nb", "a".repeat(80)).as_bytes());
    assert_eq!(
        screen_lines(&emu),
        [format!("x{}", "a".repeat(79)), "b".into()]
    );

    // `\r`, curseur déplacé sur une autre ligne, puis `\n`.
    let mut emu = conpty(true);
    emu.feed(format!("{}\r\x1b[3;1H\nb", "a".repeat(80)).as_bytes());
    assert!(!emu.visible_rows()[0].wrapped);

    let mut emu = conpty(true);
    emu.feed(format!("\x1b[?7l{}\r\nb", "a".repeat(80)).as_bytes());
    assert_eq!(screen_lines(&emu), ["a".repeat(80), "b".into()]);
}
