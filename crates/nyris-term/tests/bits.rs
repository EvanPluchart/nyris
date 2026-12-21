//! Les constantes de rendu partagées (`nyris_protocol::term`) valent les bits d'alacritty.

use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use nyris_protocol::term::{flags, modes};

#[test]
fn flag_bits_match_alacritty() {
    let pairs = [
        (flags::BOLD, Flags::BOLD),
        (flags::DIM, Flags::DIM),
        (flags::ITALIC, Flags::ITALIC),
        (flags::UNDERLINE, Flags::UNDERLINE),
        (flags::DOUBLE_UNDERLINE, Flags::DOUBLE_UNDERLINE),
        (flags::UNDERCURL, Flags::UNDERCURL),
        (flags::DOTTED_UNDERLINE, Flags::DOTTED_UNDERLINE),
        (flags::DASHED_UNDERLINE, Flags::DASHED_UNDERLINE),
        (flags::INVERSE, Flags::INVERSE),
        (flags::HIDDEN, Flags::HIDDEN),
        (flags::STRIKEOUT, Flags::STRIKEOUT),
    ];
    for (ours, theirs) in pairs {
        assert_eq!(ours, u32::from(theirs.bits()), "{theirs:?}");
    }
}

#[test]
fn mode_bits_match_alacritty() {
    let pairs = [
        (modes::SHOW_CURSOR, TermMode::SHOW_CURSOR),
        (modes::APP_CURSOR, TermMode::APP_CURSOR),
        (modes::APP_KEYPAD, TermMode::APP_KEYPAD),
        (modes::MOUSE_REPORT_CLICK, TermMode::MOUSE_REPORT_CLICK),
        (modes::MOUSE_DRAG, TermMode::MOUSE_DRAG),
        (modes::MOUSE_MOTION, TermMode::MOUSE_MOTION),
        (modes::FOCUS_IN_OUT, TermMode::FOCUS_IN_OUT),
        (modes::UTF8_MOUSE, TermMode::UTF8_MOUSE),
        (modes::SGR_MOUSE, TermMode::SGR_MOUSE),
        (modes::ALTERNATE_SCROLL, TermMode::ALTERNATE_SCROLL),
        (modes::BRACKETED_PASTE, TermMode::BRACKETED_PASTE),
        (modes::ALT_SCREEN, TermMode::ALT_SCREEN),
        (modes::LINE_WRAP, TermMode::LINE_WRAP),
        (
            modes::DISAMBIGUATE_ESC_CODES,
            TermMode::DISAMBIGUATE_ESC_CODES,
        ),
        (modes::REPORT_EVENT_TYPES, TermMode::REPORT_EVENT_TYPES),
        (
            modes::REPORT_ALTERNATE_KEYS,
            TermMode::REPORT_ALTERNATE_KEYS,
        ),
        (
            modes::REPORT_ALL_KEYS_AS_ESC,
            TermMode::REPORT_ALL_KEYS_AS_ESC,
        ),
        (
            modes::REPORT_ASSOCIATED_TEXT,
            TermMode::REPORT_ASSOCIATED_TEXT,
        ),
    ];
    for (ours, theirs) in pairs {
        assert_eq!(ours, theirs.bits(), "{theirs:?}");
    }
}
