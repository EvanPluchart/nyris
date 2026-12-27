//! Citation d'un mot pour le shell de l'OS du client : chemins collés (`clipboard::quote_paths`),
//! commande `git diff` copiée (`diff::model`), `issueCommand` (démon). Règles d'Orca
//! (`shell-path-quoting.ts`, MIT), écrites pour Nyris (J2c1), plus le refus des caractères cachés
//! (ruling J5b T11 tour 1).

use crate::hidden::format_char;

/// `word` cité pour un shell POSIX (`windows` faux) ou pour cmd et PowerShell. Un mot de
/// `A-Za-z0-9_./@:-` (et `\` sous Windows) part nu : Claude Code ou Codex y reconnaissent une image.
/// Sinon apostrophes (`'` → `'\''`), ou guillemets doubles sous Windows.
///
/// `None` pour un mot qu'aucune citation ne protège dans tous les shells : un caractère caché
/// (contrôle, format, direction : le texte montré mentirait sur celui qui s'exécute) ; sous Unix, `\`
/// (fish le lit entre apostrophes) ; sous Windows, ce que PowerShell (`$`, `` ` ``, guillemets
/// typographiques lus comme `"`) ou cmd (`%`, `!`, `^`) développent entre guillemets, et `"`. Sous
/// Windows, un mot qui commence par `@` est cité (PowerShell y lit une dispersion).
pub fn quote_word(word: &str, windows: bool) -> Option<String> {
    if word.chars().any(format_char) {
        return None;
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./@:-".contains(c) || windows && c == '\\';
    let splat = windows && word.starts_with('@');
    if !word.is_empty() && !splat && word.chars().all(plain) {
        Some(word.to_owned())
    } else if windows {
        const UNSAFE: [char; 9] = [
            '$', '`', '%', '!', '^', '"', '\u{201C}', '\u{201D}', '\u{201E}',
        ];
        (!word.contains(UNSAFE)).then(|| format!("\"{word}\""))
    } else {
        (!word.contains('\\')).then(|| format!("'{}'", word.replace('\'', r"'\''")))
    }
}

/// URL d'un objet de l'hébergeur `host` gardée pour `{{artifact_url}}` : `https://<host>/…`, 2 048 octets
/// au plus, rien d'autre que `A-Za-z0-9._/:-` (ruling T11 tour 1). Elle part donc nue, sûre où que le
/// modèle la mette (nue, entre apostrophes sous sh, entre guillemets sous cmd ou PowerShell) ; `?`, `&`,
/// `#`, `%`, une apostrophe ou une espace : refusée, jamais citée.
pub fn artifact_url_ok(url: &str, host: &str) -> bool {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-._/:".contains(c);
    url.len() <= 2048
        && url.chars().all(safe)
        && url
            .strip_prefix("https://")
            .and_then(|rest| rest.split('/').next())
            .is_some_and(|authority| !host.is_empty() && authority.eq_ignore_ascii_case(host))
}

/// `issueCommand` développé : `{{artifact_url}}` (validée par `artifact_url_ok`) et `{{issue}}` (entier)
/// remplacés, chacun cité par `quote_word`. Rien du titre ni du corps de l'issue n'y entre. `None` : URL
/// refusée alors que la commande s'en sert, ou mot que rien ne cite. Le démon (qui l'écrit au terminal) et
/// l'app (qui la montre avant) calculent le même texte.
pub fn issue_command(
    template: &str,
    artifact_url: &str,
    host: &str,
    issue: u32,
    windows: bool,
) -> Option<String> {
    let mut out = template.to_owned();
    if out.contains("{{artifact_url}}") {
        if !artifact_url_ok(artifact_url, host) {
            return None;
        }
        out = out.replace("{{artifact_url}}", &quote_word(artifact_url, windows)?);
    }
    Some(out.replace("{{issue}}", &quote_word(&issue.to_string(), windows)?))
}

#[cfg(test)]
mod tests {
    use super::{issue_command, quote_word};

    #[test]
    fn issue_command_substitutes_quoted() {
        let url = "https://github.com/o/r/issues/7";
        assert_eq!(
            issue_command(
                "claude {{artifact_url}} #{{issue}}",
                url,
                "github.com",
                7,
                false
            )
            .as_deref(),
            Some("claude https://github.com/o/r/issues/7 #7")
        );
        // Rien d'autre que `A-Za-z0-9._/:-` : `?`, `&`, `#`, `=`, `%` refusés, quel que soit l'endroit où le
        // modèle met l'URL (entre apostrophes sous sh, entre guillemets sous cmd : `&` en sortirait).
        for bad in [
            "https://github.com/o/r/issues/7?a=b&c",
            "https://github.com/o/r/issues/7#x",
            "https://github.com/o/r/issues/7%27",
            "https://github.com/o/r/issues/7&calc",
        ] {
            for (template, windows) in [
                ("claude '{{artifact_url}}'", false),
                ("echo \"Lien : {{artifact_url}}\"", true),
                ("x {{artifact_url}}", false),
            ] {
                assert_eq!(
                    issue_command(template, bad, "github.com", 7, windows),
                    None,
                    "{bad} {template}"
                );
            }
        }
        // Une URL gardée part nue : sûre nue, entre apostrophes et entre guillemets (`:` n'est lu ni
        // par sh ni par cmd).
        assert_eq!(
            issue_command("claude '{{artifact_url}}'", url, "github.com", 7, false).as_deref(),
            Some("claude 'https://github.com/o/r/issues/7'")
        );
        assert_eq!(
            issue_command(
                "echo \"Lien : {{artifact_url}}\"",
                "https://gitlab.com/g/p/-/merge_requests/3",
                "gitlab.com",
                3,
                true
            )
            .as_deref(),
            Some("echo \"Lien : https://gitlab.com/g/p/-/merge_requests/3\"")
        );
        // L'URL refusée vient du validateur (`'`), pas de la citation, qui saurait la citer.
        let quote = "https://github.com/o/r/issues/7'$(id)'";
        assert!(quote_word(quote, false).is_some());
        assert_eq!(
            issue_command("x {{artifact_url}}", quote, "github.com", 7, false),
            None
        );
        assert_eq!(
            issue_command("x {{artifact_url}}", url, "evil.com", 7, false),
            None
        );
        assert_eq!(
            issue_command(
                "x {{artifact_url}}",
                "http://github.com/o/r/issues/7",
                "github.com",
                7,
                false
            ),
            None
        );
        // Sans `{{artifact_url}}`, une URL refusée ne gêne pas.
        assert_eq!(
            issue_command("gh issue view {{issue}}", quote, "github.com", 9, true).as_deref(),
            Some("gh issue view 9")
        );
    }

    #[test]
    fn quote_word_cases() {
        let sh = |w| quote_word(w, false);
        let win = |w| quote_word(w, true);
        // Nu : un mot sûr partout.
        assert_eq!(sh("412").as_deref(), Some("412"));
        assert_eq!(
            sh("https://github.com/o/r/issues/7").as_deref(),
            Some("https://github.com/o/r/issues/7")
        );
        // Cité.
        assert_eq!(sh("a b").as_deref(), Some("'a b'"));
        assert_eq!(sh("it's").as_deref(), Some(r"'it'\''s'"));
        assert_eq!(sh("").as_deref(), Some("''"));
        assert_eq!(win("a b").as_deref(), Some("\"a b\""));
        assert_eq!(win(r"C:\x").as_deref(), Some(r"C:\x"));
        assert_eq!(win("@x").as_deref(), Some("\"@x\""));
        // Refusé : aucune citation sûre.
        assert_eq!(sh(r"a\b"), None);
        assert_eq!(win("a$b"), None);
        assert_eq!(win("a%b%"), None);
        assert_eq!(win("a\u{201C}b"), None);
        assert_eq!(sh("a\nb"), None);
        assert_eq!(win("a\x1bb"), None);
        // Caractères cachés : le texte montré mentirait.
        assert_eq!(sh("a\u{202e}b"), None);
        assert_eq!(win("a\u{200b}b"), None);
    }
}
