//! Masquage des identifiants dans ce que git écrit (stderr, messages d'erreur) : rien de ce qui sort du démon
//! vers un journal ou un client ne porte un mot de passe ou un jeton.

use std::sync::LazyLock;

use regex::Regex;

use super::clone::local;

/// `text` sans les identifiants ni les paramètres de `url`, ni ceux d'une autre adresse (réécrite par
/// `insteadOf`), ni les jetons des forges et les en-têtes d'authentification (`token_spans`). Motifs et secrets sont cherchés dans `text` tel quel, puis leur union masquée d'un coup :
/// l'un ne peut pas cacher l'autre.
pub(crate) fn redact(text: &str, url: Option<&str>) -> String {
    // Le groupe `s` est masqué.
    static RULES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        let re = |pattern| Regex::new(pattern).expect("motif constant");
        [
            // Un nom seul peut être un jeton.
            re(r#"https?://(?<s>[^\s'"]*)@"#),
            // `nom:secret@`, avec ou sans schéma ; pas `git@hôte:`.
            re(r#"(?<s>[^\s'"/:]+:[^\s'"/][^\s'"]*)@"#),
            re(r#"https?://[^\s'"?]*\?(?<s>[^\s'"]*)"#),
        ]
    });
    let mut spans: Vec<(usize, usize)> = RULES
        .iter()
        .flat_map(|rule| rule.captures_iter(text))
        .filter_map(|c| c.name("s").map(|s| (s.start(), s.end())))
        .collect();
    token_spans(text, &mut spans);
    if let Some(url) = url {
        let mut find = |needle: &str, after: &str| {
            let found = text
                .match_indices(needle)
                .map(|(at, _)| (at, at + needle.len()));
            let found = found.filter(|&(_, end)| text[end..].starts_with(after));
            spans.extend(found);
        };
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let credentials = rest.rsplit_once('@').filter(|_| !local(url));
        // Paramètres et fragment de l'adresse donnée, même là où un motif s'arrête trop tôt (`'` dans le mot de
        // passe). Comptés aussi depuis le début : un `@` dans les paramètres trompe `rsplit_once` ; trop masquer
        // ne coûte rien.
        if !local(url) {
            let address = credentials.map_or(rest, |(_, address)| address);
            for (part, mark) in [address, rest]
                .into_iter()
                .flat_map(|part| [(part, '?'), (part, '#')])
            {
                if let Some((_, tail)) = part.split_once(mark).filter(|(_, tail)| !tail.is_empty())
                {
                    find(tail, "");
                }
            }
        }
        if let Some((userinfo, _)) = credentials {
            let (user, password) = match userinfo.split_once(':') {
                Some((user, password)) => (user, Some(password)),
                None => (userinfo, None),
            };
            let http = url.starts_with("http");
            // Tel que donné, devant `@` : un secret mal encodé peut porter ce qui borne les motifs.
            if password.is_some() || http {
                find(userinfo, "@");
                if let Some(password) = password {
                    find(password, "@");
                }
            }
            // Répétés seuls, tels quels ou décodés : le mot de passe, et le nom d'une adresse http(s) (un jeton,
            // même suivi d'un mot de passe factice). ponytail: moins de 4 octets n'est pas masqué seul, cela
            // effacerait n'importe quelles lettres du message.
            let secrets = [password, http.then_some(user)].into_iter().flatten();
            for secret in secrets.flat_map(|secret| [secret.to_owned(), percent_decode(secret)]) {
                if secret.len() >= 4 {
                    find(&secret, "");
                }
            }
        }
    }
    spans.retain(|(start, end)| start < end);
    spans.sort_unstable();
    let mut union: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        match union.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => union.push((start, end)),
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in union {
        out.push_str(&text[at..start]);
        out.push_str("***");
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// `%XX` décodés ; le reste tel quel.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        // `from_str_radix` accepterait un `+` en tête.
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) if bytes[at] == b'%' => {
                out.push(byte);
                at += 3;
            }
            _ => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Jetons des forges (`gh[pousr]_…`, `github_pat_…`, `glpat-…` et les autres préfixes de GitLab, 20 caractères au moins) et secrets des
/// en-têtes `Bearer`, `Authorization:` et `PRIVATE-TOKEN:` (noms sans casse), ajoutés à `spans`.
fn token_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    // Fin de la suite d'octets `ok` qui commence à `from` ; ASCII seulement, donc toujours entre deux caractères.
    let run = |from: usize, ok: &dyn Fn(u8) -> bool| {
        from + bytes[from..].iter().take_while(|&&b| ok(b)).count()
    };
    let alnum = |b: u8| b.is_ascii_alphanumeric();
    let word = |b: u8| alnum(b) || b == b'_';
    let dashed = |b: u8| word(b) || b == b'-';
    let tokens: [(&str, &dyn Fn(u8) -> bool); 14] = [
        ("ghp_", &alnum),
        ("gho_", &alnum),
        ("ghu_", &alnum),
        ("ghs_", &alnum),
        ("ghr_", &alnum),
        ("github_pat_", &word),
        ("glpat-", &dashed),
        ("gloas-", &dashed),
        ("gldt-", &dashed),
        ("glrt-", &dashed),
        ("glcbt-", &dashed),
        ("glptt-", &dashed),
        ("glft-", &dashed),
        ("glsoat-", &dashed),
    ];
    for (prefix, ok) in tokens {
        for (at, _) in text.match_indices(prefix) {
            let end = run(at + prefix.len(), ok);
            if end - at - prefix.len() >= 20 {
                spans.push((at, end));
            }
        }
    }
    // Minuscules ASCII : mêmes positions que `text`.
    let lower = text.to_ascii_lowercase();
    let secret = |b: u8| !b.is_ascii_whitespace();
    for (label, words) in [
        ("bearer ", 1),
        ("authorization: ", 2),
        ("private-token: ", 1),
    ] {
        for (at, _) in lower.match_indices(label) {
            let start = at + label.len();
            let mut end = run(start, &secret);
            if words == 2 && bytes.get(end) == Some(&b' ') && run(end + 1, &secret) > end + 1 {
                end = run(end + 1, &secret);
            }
            spans.push((start, end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("p%40w%2Fx%+1%4%zz%"), "p@w/x%+1%4%zz%");
        assert_eq!(percent_decode("%C3%A9"), "é");
    }

    #[test]
    fn redacts_credentials() {
        let none = "https://h/r";
        for (url, text, want) in [
            (
                "https://user:s3cret@h/r",
                "fatal: unable to access 'https://user:s3cret@h/r/': 403",
                "fatal: unable to access 'https://***@h/r/': 403",
            ),
            (
                "https://TOKEN@h/r",
                "could not read Password for 'https://TOKEN@h': no",
                "could not read Password for 'https://***@h': no",
            ),
            // Répété seul par le serveur.
            (
                "https://user:s3cret@h/r",
                "remote: mot de passe s3cret refusé",
                "remote: mot de passe *** refusé",
            ),
            // Encodé dans l'URL, répété décodé.
            (
                "https://user:p%40ssw0rd@h/r",
                "remote: p@ssw0rd refusé",
                "remote: *** refusé",
            ),
            // Jeton donné comme nom seul, répété seul.
            (
                "https://ghp_T0KEN@h/r",
                "remote: jeton ghp_T0KEN révoqué",
                "remote: jeton *** révoqué",
            ),
            // Mot de passe qui est un mot des motifs : masqué après eux, il ne les empêche pas de jouer.
            (
                "https://u:https@h/r?token=x",
                "'https://u:https@h/r?token=x/'",
                "'***://***@h/r?***'",
            ),
            // `'` dans le mot de passe : le motif des paramètres s'arrête avant eux.
            (
                "https://u:p/a'ss@h/r?access_token=X",
                "fatal: unable to access 'https://u:p/a'ss@h/r?access_token=X/': 403",
                "fatal: unable to access 'https://***@h/r?***/': 403",
            ),
            // `@` dans le fragment ou les paramètres : pris à tort pour la fin des identifiants.
            (
                "https://h/r#a@SECRET",
                "fatal: unable to access 'https://h/r#a@SECRET/': 403",
                "fatal: unable to access 'https://***/': 403",
            ),
            (
                "https://u:p@h/r?email=o'x@corp.com&access_token=SECRET",
                "fatal: unable to access 'https://u:p@h/r?email=o'x@corp.com&access_token=SECRET/': 403",
                "fatal: unable to access 'https://***/': 403",
            ),
            // Jeton en nom, avec un mot de passe factice ou vide.
            (
                "https://ghp_T0KEN:x-oauth-basic@h/r",
                "remote: ghp_T0KEN refusé, 'https://ghp_T0KEN:x-oauth-basic@h/r/'",
                "remote: *** refusé, 'https://***@h/r/'",
            ),
            (
                "https://ghp_T0KEN:@h/r",
                "remote: ghp_T0KEN refusé, 'https://ghp_T0KEN:@h/r/'",
                "remote: *** refusé, 'https://***@h/r/'",
            ),
            // `:` et `@` dans le mot de passe, répété seul : un motif n'en masque pas qu'une partie.
            (
                "https://u:pa:ss@w0rd@h/r",
                "remote: pa:ss@w0rd refusé",
                "remote: *** refusé",
            ),
            // Git ajoute un `/` à l'URL.
            (
                "http://h/r?access_token=X",
                "unable to access 'http://h/r?access_token=X/': no",
                "unable to access 'http://h/r?***': no",
            ),
            // Mal encodé, coupé par git ou par `ssh`.
            (
                "https://u:p a'ss@h/r",
                "'https://u:p a'ss@h/r'",
                "'https://***@h/r'",
            ),
            (
                "u:p/w@h/r",
                "fatal: 'p/w@h/r' does not appear",
                "fatal: '***@h/r' does not appear",
            ),
            (
                "ssh://u:p%40w@h/r",
                "u:p@w@h: Permission denied",
                "***@h: Permission denied",
            ),
            // Ajoutés par la configuration (`insteadOf`).
            (
                none,
                "a https://T@h/r?k=v\nssh://u:p@h/r b",
                "a https://***@h/r?***\nssh://***@h/r b",
            ),
            (
                "git@h:o/r",
                "git@h: Permission denied (publickey).",
                "git@h: Permission denied (publickey).",
            ),
            (
                "file:///a@b/r",
                "fatal: '/a@b/r' does not exist",
                "fatal: '/a@b/r' does not exist",
            ),
        ] {
            assert_eq!(redact(text, Some(url)), want, "{url}");
        }
    }

    #[test]
    fn redacts_forge_tokens() {
        let ghp = format!("ghp_{}", "a1B2".repeat(9));
        let text = format!(
            "remote: {ghp} refusé\n\
             jeton github_pat_11ABCDEFG0123456789_abcdefXYZ, glpat-abcDEF_123-456789xyzW.\n\
             > Authorization: token xyz\n\
             > authorization: Basic dXNlcjpwYXNz\n\
             curl -H 'Bearer abc' -H PRIVATE-TOKEN: q\n\
             un mot ghp_court gardé, bearer"
        );
        let got = redact(&text, None);
        for secret in [
            ghp.as_str(),
            "github_pat_",
            "glpat-",
            "xyz",
            "dXNlcjpwYXNz",
            "abc'",
            " q",
        ] {
            assert!(!got.contains(secret), "{secret} dans {got}");
        }
        assert_eq!(
            got,
            "remote: *** refusé\n\
             jeton ***, ***.\n\
             > Authorization: ***\n\
             > authorization: ***\n\
             curl -H 'Bearer *** -H PRIVATE-TOKEN: ***\n\
             un mot ghp_court gardé, bearer"
        );
    }

    /// Les autres jetons de GitLab (déploiement, exécuteur, OAuth d'application…) aussi.
    #[test]
    fn redacts_gitlab_token_prefixes() {
        for prefix in [
            "gloas-", "gldt-", "glrt-", "glcbt-", "glptt-", "glft-", "glsoat-",
        ] {
            let token = format!("{prefix}abcDEF_123-456789xyzW");
            let got = redact(&format!("jeton {token} ici"), None);
            assert_eq!(got, "jeton *** ici", "{prefix}");
        }
    }
}
