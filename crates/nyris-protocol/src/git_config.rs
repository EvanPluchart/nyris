//! Classement des clés de configuration git, partagé par le démon (relevé de confiance) et l'app
//! (boîte d'approbation) : une seule liste, pas de copie qui dérive.

/// Section (minuscules), sous-section (telle quelle) et nom (minuscules) d'une clé :
/// `url.https://h/.insteadOf` → (`url`, `https://h/`, `insteadof`).
pub fn parts(key: &str) -> (String, Option<&str>, String) {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let (sub, name) = match rest.rsplit_once('.') {
        Some((sub, name)) => (Some(sub), name),
        None => (None, rest),
    };
    (section.to_ascii_lowercase(), sub, name.to_ascii_lowercase())
}

/// Clé qui règle le transport réseau de git : `http.*` (dont `http.<url>.*`), `remote.<n>.proxy*`,
/// `url.<base>.*` (`insteadOf`, `pushInsteadOf`), `remotes.<groupe>`.
pub fn is_transport(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    match section.as_str() {
        "http" | "remotes" => true,
        "remote" => sub.is_some() && name.starts_with("proxy"),
        "url" => sub.is_some(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_keys() {
        for key in [
            "http.proxy",
            "http.sslVerify",
            "HTTP.https://h.example/.proxy",
            "http.https://h.example/.extraHeader",
            "url.https://h.example/.insteadOf",
            "url.git@h.example:.pushInsteadOf",
            "URL.x.InsteadOf",
            "remote.origin.proxy",
            "remote.origin.proxyAuthMethod",
            "remote.a.b.proxy",
            "remotes.default",
            "remotes.all",
        ] {
            assert!(is_transport(key), "{key}");
        }
        for key in [
            "url.insteadOf",
            "remote.proxy",
            "remote.origin.url",
            "remote.origin.pushurl",
            "core.editor",
            "core.sshCommand",
            "",
        ] {
            assert!(!is_transport(key), "{key}");
        }
    }

    #[test]
    fn parts_keep_the_subsection() {
        assert_eq!(
            parts("url.https://H/.InsteadOf"),
            ("url".into(), Some("https://H/"), "insteadof".into())
        );
        assert_eq!(parts("remotes.all"), ("remotes".into(), None, "all".into()));
    }
}
