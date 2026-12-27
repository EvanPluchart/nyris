//! Program Status Protocol, OSC 7501 (J6a, spec §5.4) : un programme rapporte son état (`idle`,
//! `working`, `done`, `blocked`, `error`) ; à la sonde `OSC 7501 ; ?`, le terminal dit qu'il le comprend.
//!
//! Grammaire, bornes et réponse à la sonde reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »,
//! commit `aa011193`) : `src/shared/program-status/protocol.ts` (`parseProgramStatusBody`, limites,
//! `PROGRAM_STATUS_QUERY_REPLY`) et `query-responder.ts` (réponse avant DA1, jamais au rejeu). Notifications
//! OSC 9 et 777 : texte nettoyé (`clean_notice`).

use nyris_protocol::v1;

/// Réponse exacte à la sonde (`ESC ] 7501 ; ? … ESC \`).
pub(crate) const PROBE_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

/// Corps (entre `OSC 7501;` et ST) au plus, en octets : la séquence entière tient en 4 096.
const MAX_BODY: usize = 4087;
const MAX_KEY: usize = 16;
const MAX_MSG_ENCODED: usize = 2732;
const MAX_MSG_DECODED: usize = 2048;
const MAX_TITLE_ENCODED: usize = 256;
const MAX_TITLE_DECODED: usize = 192;
const MAX_ID: usize = 128;
const MAX_ID_DEPTH: usize = 8;
const MAX_APP: usize = 32;

const STATES: [&str; 5] = ["idle", "working", "done", "blocked", "error"];
const KINDS: [&str; 3] = ["permission", "question", "auth"];

/// Un rapport 7501. `id` `None` : l'enregistrement racine (le programme lui-même) ; `state` peut valoir
/// `clear`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StatusReport {
    pub id: Option<String>,
    pub state: String,
    pub kind: Option<String>,
    pub progress: Option<u8>,
    pub app: Option<String>,
    pub msg: Option<String>,
}

/// Ce que porte un OSC 7501.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Message {
    Query,
    Report(StatusReport),
}

fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.bytes().all(|b| b.is_ascii_lowercase())
}

fn value_ok(v: &str) -> bool {
    v.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b))
}

fn segment_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

fn id_ok(id: &str) -> bool {
    id.len() <= MAX_ID && id.split('/').count() <= MAX_ID_DEPTH && id.split('/').all(segment_ok)
}

fn app_ok(a: &str) -> bool {
    !a.is_empty()
        && a.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

/// Contrôle C0, DEL ou C1.
fn is_control(c: char) -> bool {
    matches!(c as u32, 0..=0x1f | 0x7f..=0x9f)
}

/// Base64 (sans ou avec bourrage), `max` octets décodés au plus, UTF-8 sans contrôle ; `None` : le
/// rapport est jeté entier.
fn decode_text(encoded: &str, max: usize) -> Option<String> {
    let unpadded = encoded.trim_end_matches('=');
    if encoded.len() - unpadded.len() > 2 || unpadded.len() % 4 == 1 {
        return None;
    }
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::with_capacity(unpadded.len() * 3 / 4);
    for b in unpadded.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    if out.len() > max {
        return None;
    }
    let text = String::from_utf8(out).ok()?;
    (!text.chars().any(is_control)).then_some(text)
}

/// Corps d'un OSC 7501 ; `None` : à ignorer (pas d'état, identifiant invalide, limite dépassée).
pub(crate) fn parse_body(body: &[u8]) -> Option<Message> {
    if body.len() > MAX_BODY {
        return None;
    }
    let body = std::str::from_utf8(body).ok()?;
    if body.trim() == "?" {
        return Some(Message::Query);
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut msg = None;
    for pair in body.split(':') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        // Une borne dépassée annule le rapport, même si une répétition suit.
        if key.len() > MAX_KEY
            || (key == "app" && value.len() > MAX_APP)
            || (key == "msg" && value.len() > MAX_MSG_ENCODED)
            || (key == "title" && value.len() > MAX_TITLE_ENCODED)
            || (key == "id" && !id_ok(value))
        {
            return None;
        }
        // Paire mal formée : sautée, le reste du rapport vaut.
        if !key_ok(key) || !value_ok(value) {
            continue;
        }
        match key {
            "msg" => msg = Some(decode_text(value, MAX_MSG_DECODED)?),
            "title" => drop(decode_text(value, MAX_TITLE_DECODED)?),
            _ => {
                pairs.retain(|(k, _)| k != key);
                pairs.push((key.to_owned(), value.to_owned()));
            }
        }
    }
    let get = |k: &str| {
        pairs
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let state = get("state")?;
    if state != "clear" && !STATES.contains(&state) {
        return None;
    }
    let live = state == "working" || state == "blocked";
    let progress = get("progress")
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .map(|p| p.trim_start_matches('0'))
        .filter(|p| p.len() <= 3)
        .and_then(|p| {
            if p.is_empty() {
                Some(0)
            } else {
                p.parse::<u16>().ok()
            }
        })
        .filter(|&p| p <= 100 && live)
        .map(|p| p as u8);
    Some(Message::Report(StatusReport {
        id: get("id").map(str::to_owned),
        state: state.to_owned(),
        kind: get("kind")
            .filter(|k| state == "blocked" && KINDS.contains(k))
            .map(str::to_owned),
        progress,
        app: get("app").filter(|a| app_ok(a)).map(str::to_owned),
        msg: msg.filter(|m| !m.is_empty()),
    }))
}

/// État et motif d'un rapport racine ; `None` pour `clear` (l'état venu d'OSC 7501 s'efface).
pub(crate) fn report_to_state(r: &StatusReport) -> Option<(v1::AgentStatus, v1::BlockKind)> {
    use v1::{AgentStatus as S, BlockKind as K};
    let status = match r.state.as_str() {
        "idle" => S::Idle,
        "working" => S::Working,
        "done" => S::Done,
        "blocked" => S::Blocked,
        "error" => S::Error,
        _ => return None,
    };
    let kind = match (status, r.kind.as_deref()) {
        (S::Blocked, Some("permission")) => K::Permission,
        (S::Blocked, Some("question")) => K::Question,
        (S::Blocked, Some("auth")) => K::Auth,
        _ => K::None,
    };
    Some((status, kind))
}

/// Texte d'une notification (OSC 9, 777, `msg` de 7501, message de hook) : sans contrôles C0 ni C1 ni
/// caractères de direction (`U+061C`, `U+200E`–`U+200F`, `U+202A`–`U+202E`, `U+2066`–`U+2069`), `max`
/// caractères au plus.
pub(crate) fn clean_notice(s: &str, max: usize) -> String {
    s.chars()
        .filter(|&c| {
            !is_control(c)
                && !matches!(c as u32, 0x061c | 0x200e..=0x200f | 0x202a..=0x202e | 0x2066..=0x2069)
        })
        .take(max)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(s: &str) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let bytes = s.as_bytes();
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.len();
            let v = chunk.iter().fold(0u32, |a, &b| (a << 8) | u32::from(b)) << (8 * (3 - n));
            for i in 0..=n {
                out.push(A[((v >> (18 - 6 * i)) & 63) as usize] as char);
            }
            out.extend(std::iter::repeat_n('=', 3 - n));
        }
        out
    }

    fn report(body: &str) -> Option<StatusReport> {
        match parse_body(body.as_bytes())? {
            Message::Report(r) => Some(r),
            Message::Query => None,
        }
    }

    /// Cas d'Orca (`protocol.test.ts`).
    #[test]
    fn status_grammar_and_bounds() {
        assert_eq!(parse_body(b"?"), Some(Message::Query));
        assert_eq!(parse_body(b" ? "), Some(Message::Query));
        let r = report(&format!(
            "state=blocked:kind=permission:app=terraform:msg={}",
            b64("Apply 3 changes?")
        ))
        .unwrap();
        assert_eq!(r.state, "blocked");
        assert_eq!(r.kind.as_deref(), Some("permission"));
        assert_eq!(r.app.as_deref(), Some("terraform"));
        assert_eq!(r.msg.as_deref(), Some("Apply 3 changes?"));
        // Base64 sans bourrage, UTF-8.
        let enc = b64("é ok").trim_end_matches('=').to_owned();
        assert_eq!(
            report(&format!("state=done:msg={enc}"))
                .unwrap()
                .msg
                .as_deref(),
            Some("é ok")
        );
        assert_eq!(report("app=x"), None);
        assert_eq!(report("state=paused"), None);
        assert_eq!(report("state=working:id=a//b"), None);
        assert_eq!(report(&format!("state=working:{}=v", "k".repeat(17))), None);
        assert_eq!(report(&format!("state=clear:app={}", "a".repeat(33))), None);
        // Corps de 4 087 octets au plus.
        let at_cap = format!("state=idle:x={}", "a".repeat(MAX_BODY - 13));
        assert_eq!(at_cap.len(), MAX_BODY);
        assert!(report(&at_cap).is_some());
        assert_eq!(report(&format!("{at_cap}a")), None);
        // Contrôle dans le texte décodé, base64 invalide : rapport jeté.
        assert_eq!(
            report(&format!("state=done:msg={}", b64("deux\nlignes"))),
            None
        );
        assert_eq!(report(&format!("state=done:msg={}", b64("\u{85}"))), None);
        assert_eq!(report("state=done:msg=abcde"), None);
        // Hors de la grammaire des valeurs : paire sautée.
        assert_eq!(report("state=done:msg=@@@@").unwrap().msg, None);
        assert_eq!(
            report(&format!("state=done:msg={}", b64(&"m".repeat(2048))))
                .unwrap()
                .msg
                .unwrap()
                .len(),
            2048
        );
        assert_eq!(
            report(&format!("state=done:msg={}", b64(&"m".repeat(2049)))),
            None
        );
        // Motif seulement sur blocked, progression seulement sur working et blocked.
        let w = report("state=working:kind=permission:progress=0050").unwrap();
        assert_eq!((w.kind, w.progress), (None, Some(50)));
        assert_eq!(report("state=working:progress=101").unwrap().progress, None);
        assert_eq!(report("state=done:progress=50").unwrap().progress, None);
        assert_eq!(report("state=blocked:kind=unknown").unwrap().kind, None);
        // Espaces rognés, dernière répétition gagnante.
        let r = report(" state = idle :junk:K=v:app=a:app=b:x=has space").unwrap();
        assert_eq!((r.state.as_str(), r.app.as_deref()), ("idle", Some("b")));
        assert_eq!(
            report("state=clear:id=build/test").unwrap().id.as_deref(),
            Some("build/test")
        );
    }

    #[test]
    fn report_states() {
        use v1::{AgentStatus as S, BlockKind as K};
        let r = report("state=blocked:kind=question").unwrap();
        assert_eq!(report_to_state(&r), Some((S::Blocked, K::Question)));
        assert_eq!(
            report_to_state(&report("state=working").unwrap()),
            Some((S::Working, K::None))
        );
        assert_eq!(report_to_state(&report("state=clear").unwrap()), None);
    }

    #[test]
    fn clean_notice_strips_c1_and_bidi() {
        let s = "a\u{1b}b\u{9b}c\u{202e}d\u{2066}e\u{200f}f\u{61c}g\u{7f}h";
        assert_eq!(clean_notice(s, 256), "abcdefgh");
        assert_eq!(clean_notice(&"é".repeat(300), 256).chars().count(), 256);
    }

    #[test]
    fn probe_reply_is_exact() {
        assert_eq!(
            PROBE_REPLY,
            b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"
        );
    }
}
