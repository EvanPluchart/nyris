//! Version de git exigée par J5 (spec §5.2) : lue une fois au démarrage du démon.

use nyris_protocol::v1;

use crate::projects::err;

/// Plus ancienne version de git que J5 accepte.
pub(crate) const MIN_GIT: (u32, u32, u32) = (2, 38, 0);

/// git connaît `GIT_NO_LAZY_FETCH` : correctifs de sécurité de mai 2024, rétroportés dans 2.39.4, 2.40.2,
/// 2.41.1, 2.42.2, 2.43.4 et 2.44.1 (2.44.0 ne l'a pas). Sans lui, un clone partiel récupère à la demande.
pub(crate) fn honours_no_lazy_fetch(v: (u32, u32, u32)) -> bool {
    let (major, minor, patch) = v;
    match (major, minor) {
        (2, 39) => patch >= 4,
        (2, 40) => patch >= 2,
        (2, 41) => patch >= 1,
        (2, 42) => patch >= 2,
        (2, 43) => patch >= 4,
        (2, 44) => patch >= 1,
        _ => v >= (2, 45, 0),
    }
}

/// `git version 2.39.5 (Apple Git-154)`, `git version 2.45.1.windows.1` → `(2, 39, 5)`, `(2, 45, 1)`.
pub(crate) fn parse_version(out: &str) -> Option<(u32, u32, u32)> {
    let word = out.trim().strip_prefix("git version ")?.split(' ').next()?;
    let mut parts = word.split('.').map(|p| {
        let digits = p.bytes().take_while(u8::is_ascii_digit).count();
        p[..digits].parse::<u32>().ok()
    });
    let major = parts.next()??;
    let minor = parts.next()??;
    Some((major, minor, parts.next().flatten().unwrap_or(0)))
}

/// Refus de toute requête J5 sous `MIN_GIT` ; `None` : git introuvable ou muet.
pub(crate) fn require_git(found: Option<(u32, u32, u32)>) -> Result<(), v1::Error> {
    match found {
        None => Err(err("git_missing", "git --version gave no version")),
        Some(v) if v < MIN_GIT => {
            let (a, b, c) = v;
            Err(err(
                "git_too_old",
                format!("Git 2.38 or newer required (found: {a}.{b}.{c})"),
            ))
        }
        Some(_) => Ok(()),
    }
}

/// `git --version` du `PATH` du démon, une fois (au démarrage) ; un avertissement si `GIT_NO_LAZY_FETCH` y
/// est ignoré.
pub(crate) fn detect() -> Option<(u32, u32, u32)> {
    let mut git = std::process::Command::new("git");
    crate::agents::token::scrub_nyris_env(&mut git);
    let out = git
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    let found = parse_version(&String::from_utf8_lossy(&out.stdout));
    match found {
        Some(v) if !honours_no_lazy_fetch(v) => {
            tracing::warn!(?v, "this git ignores GIT_NO_LAZY_FETCH");
        }
        None => tracing::warn!("git --version unreadable: J5 requests refused"),
        Some(_) => {}
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        let v = |s: &str| parse_version(s);
        assert_eq!(v("git version 2.39.5 (Apple Git-154)\n"), Some((2, 39, 5)));
        assert_eq!(v("git version 2.45.1.windows.1"), Some((2, 45, 1)));
        assert_eq!(v("git version 2.40.0.rc1"), Some((2, 40, 0)));
        assert_eq!(v("git version 2.41"), Some((2, 41, 0)));
        assert_eq!(v("version 2.41.0"), None);
        assert_eq!(v(""), None);
        assert!(require_git(v("git version 2.38.0")).is_ok());
        assert!(require_git(Some((3, 0, 0))).is_ok());
        let old = require_git(v("git version 2.37.9")).unwrap_err();
        assert_eq!(old.code, "git_too_old");
        assert!(old.message.contains("found: 2.37.9"), "{}", old.message);
        assert_eq!(require_git(None).unwrap_err().code, "git_missing");
        // Correctifs de sécurité de mai 2024, rétroportés.
        for (v, want) in [
            ((2, 38, 5), false),
            ((2, 39, 3), false),
            ((2, 39, 4), true),
            ((2, 39, 5), true),
            ((2, 40, 1), false),
            ((2, 40, 2), true),
            ((2, 41, 0), false),
            ((2, 41, 1), true),
            ((2, 42, 1), false),
            ((2, 42, 2), true),
            ((2, 43, 3), false),
            ((2, 43, 4), true),
            ((2, 44, 0), false),
            ((2, 44, 1), true),
            ((2, 45, 0), true),
            ((3, 0, 0), true),
        ] {
            assert_eq!(honours_no_lazy_fetch(v), want, "{v:?}");
        }
    }
}
