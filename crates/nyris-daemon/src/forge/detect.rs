//! Détection de l'hébergeur d'un dépôt : URL du distant lue en hôte et chemin, hôte classé GitHub ou GitLab,
//! listes des hôtes connus de `gh` et `glab`, alias SSH.
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : hôtes publics (`public-forge-host.ts`), GitLab
//! d'abord (`forge-provider-detection.ts`), hôte inconnu gardé 5 min et sonde en échec qui recule de 15 s à
//! 5 min (`gitlab-known-host-probe.ts`).
//!
//! L'URL d'un distant est écrite par le dépôt : bornée, hôte et chemin validés (jamais une option, jamais un
//! caractère de contrôle ou caché), identifiants retirés, jamais journalisée. Les sorties de `gh auth status`
//! et `glab auth status` ne gardent que hôte, compte, actif et état : aucun jeton.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::exec::{Cli, host_ok, repo_ok};

/// URL de distant lue au plus.
const URL_MAX: usize = 2048;
/// Hôte inconnu des deux CLI : pas de nouvelle sonde avant.
pub(crate) const UNKNOWN_TTL: Duration = Duration::from_secs(5 * 60);
/// Recul d'une sonde en échec : 15 s, doublé jusqu'à 5 min.
const BACKOFF_FIRST: Duration = Duration::from_secs(15);
const BACKOFF_MAX: Duration = Duration::from_secs(5 * 60);
/// Alias SSH résolu : gardé.
pub(crate) const ALIAS_TTL: Duration = Duration::from_secs(60);
/// Version d'un CLI : gardée.
pub(crate) const VERSION_TTL: Duration = Duration::from_secs(10 * 60);
/// Entrées gardées au plus (hôtes inconnus, alias), et comptes lus au plus par sonde.
const ENTRIES_MAX: usize = 128;

/// `(hôte, chemin)` de l'URL d'un distant : HTTPS (port gardé : c'est celui du web), `ssh://` (port retiré :
/// c'est celui de SSH), `[utilisateur@]hôte:chemin` ; `.git` et `/` finaux retirés, sous-groupes gardés.
/// Hôte en minuscules. `None` : autre forme, URL trop longue ou hors ASCII visible, hôte ou chemin refusé.
pub(crate) fn parse_remote(url: &str) -> Option<(String, String)> {
    if url.len() > URL_MAX || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let (host, path, ssh) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let ssh = match scheme.to_ascii_lowercase().as_str() {
                "https" | "http" => false,
                "ssh" | "git+ssh" | "ssh+git" => true,
                _ => return None,
            };
            let (authority, path) = rest.split_once('/')?;
            // git et curl coupent l'autorité à `?`, `#` ou `\\` : `evil.com#@github.com` vise evil.com. Git
            // la décode avant de se connecter : `%2F` (ou `%40`) y cacherait un autre hôte que celui lu ici.
            // Seul l'identifiant https peut en porter (`jean%40corp.com@hôte`) : l'hôte suit le dernier `@`.
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            let encoded = if ssh { authority } else { host };
            if authority.contains(['?', '#', '\\', '[', ']'])
                || encoded.contains('%')
                || (ssh && !user_ok(authority))
            {
                return None;
            }
            // Port par défaut de HTTPS : retiré (github.com:443 est github.com).
            let host = host.strip_suffix(":443").filter(|_| !ssh).unwrap_or(host);
            (host, path, ssh)
        }
        None => {
            // Forme scp : `hôte:chemin`, sans `/` avant le premier `:`.
            let (authority, path) = url.split_once(':')?;
            // Une lettre seule est un lecteur Windows (`C:/…`), un chemin local pour git.
            if authority.contains(['/', '\\', '%', '[', ']'])
                || authority.len() == 1
                || !user_ok(authority)
            {
                return None;
            }
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            (host, path.trim_start_matches('/'), true)
        }
    };
    let host = if ssh {
        match host.rsplit_once(':') {
            Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
            _ => host,
        }
    } else {
        host
    };
    let host = host.to_ascii_lowercase();
    // Sous SSH, un port (`:22`) n'a rien à faire là : déjà retiré ; un `:` restant est refusé.
    if !host_ok(&host) || (ssh && host.contains(':')) {
        return None;
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    repo_ok(Cli::Glab, path).then(|| (host, path.to_owned()))
}

/// Utilisateur d'une autorité SSH (`ssh://`, scp), s'il y en a un : `[A-Za-z0-9._-]+`, un seul `@`. ssh
/// coupe l'autorité autrement que `rsplit_once('@')` (`a@evil@github.com`, crochets) : liste blanche.
fn user_ok(authority: &str) -> bool {
    match authority.split_once('@') {
        None => true,
        Some((user, host)) => {
            !user.is_empty()
                && !host.contains('@')
                && user
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        }
    }
}

/// Forme SSH (`ssh://`, scp) : l'hôte peut être un alias de la configuration SSH.
pub(crate) fn is_ssh(url: &str) -> bool {
    match url.split_once("://") {
        Some((scheme, _)) => matches!(
            scheme.to_ascii_lowercase().as_str(),
            "ssh" | "git+ssh" | "ssh+git"
        ),
        None => true,
    }
}

/// Distant retenu, `(nom, URL)` : `chosen` s'il existe, sinon `origin`, sinon le seul.
pub(crate) fn pick_remote(
    remotes: &[(String, String)],
    chosen: Option<&str>,
) -> Option<(String, String)> {
    let named = |name: &str| remotes.iter().find(|(n, _)| n == name);
    chosen
        .and_then(named)
        .or_else(|| named("origin"))
        .or_else(|| (remotes.len() == 1).then(|| &remotes[0]))
        .cloned()
}

/// Hébergeur d'un hôte sans sonde : gitlab.com ; github.com, ghe.com, `*.ghe.com`.
pub(crate) fn public_provider(host: &str) -> Option<&'static str> {
    provider(host, &[], &[])
}

/// Hébergeur de `host` : **GitLab d'abord** (gitlab.com ou hôte connu de `glab` : ses sous-groupes ne passent
/// pas pour un dépôt GitHub), puis GitHub (github.com, `*.ghe.com`, ou hôte connu de `gh`).
pub(crate) fn provider(
    host: &str,
    gitlab_hosts: &[String],
    github_hosts: &[String],
) -> Option<&'static str> {
    let host = host.to_ascii_lowercase();
    let known = |list: &[String]| list.iter().any(|h| h.eq_ignore_ascii_case(&host));
    if host == "gitlab.com" || known(gitlab_hosts) {
        Some("gitlab")
    } else if host == "github.com"
        || host == "ghe.com"
        || host.ends_with(".ghe.com")
        || known(github_hosts)
    {
        Some("github")
    } else {
        None
    }
}

/// Compte d'un hôte lu dans `auth status`. `state` : `ok`, `unauthenticated` ou `offline`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Account {
    pub host: String,
    pub login: String,
    pub active: bool,
    pub state: &'static str,
}

/// État d'un compte d'après le JSON : `success` → `ok`, `timeout` → `offline`, `error` (réseau, réponse
/// inattendue) → `error`, autre → `unauthenticated`.
fn state_of(state: &str) -> &'static str {
    match state {
        "success" => "ok",
        "timeout" => "offline",
        "error" => "error",
        _ => "unauthenticated",
    }
}

/// Compte lu d'une entrée : hôte validé (sinon rien), compte validé (sinon vide). Rien d'autre n'est gardé.
fn account(host: &str, login: &str, active: bool, state: &str) -> Option<Account> {
    let host = host.to_ascii_lowercase();
    host_ok(&host).then(|| Account {
        host,
        login: if super::exec::login_ok(login) {
            login.to_owned()
        } else {
            String::new()
        },
        active,
        state: state_of(state),
    })
}

/// `gh auth status --no-refresh --json hosts` : `{"hosts": {"<hôte>": [{state, active, host, login, …}]}}`.
/// `None` : JSON illisible.
pub(crate) fn parse_gh_hosts(json: &[u8]) -> Option<Vec<Account>> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let hosts = v.get("hosts")?.as_object()?;
    let s = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let accounts = hosts
        .iter()
        .flat_map(|(host, entries)| {
            let entries = entries.as_array().map(Vec::as_slice).unwrap_or_default();
            entries.iter().filter_map(move |e| {
                let active = e.get("active").and_then(Value::as_bool).unwrap_or(false);
                account(host, &s(e, "login"), active, &s(e, "state"))
            })
        })
        .take(ENTRIES_MAX)
        .collect();
    Some(accounts)
}

/// `glab auth status --all -F json` : une liste d'entrées `{host, state, user, …}`, seule ou sous `hosts`
/// (un seul compte par hôte : actif). `None` : JSON illisible.
pub(crate) fn parse_glab_hosts(json: &[u8]) -> Option<Vec<Account>> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let entries = v.as_array().or_else(|| v.get("hosts")?.as_array())?;
    let s = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let accounts = entries
        .iter()
        .filter_map(|e| account(&s(e, "host"), &s(e, "user"), true, &s(e, "state")))
        .take(ENTRIES_MAX)
        .collect();
    Some(accounts)
}

/// Liste d'un CLI : comptes de la dernière sonde réussie, recul après un échec.
#[derive(Debug, Default)]
struct List {
    accounts: Option<Vec<Account>>,
    /// Dernière sonde réussie.
    fetched: Option<Instant>,
    retry_at: Option<Instant>,
    backoff: Duration,
}

/// Hôtes connus de `gh` et `glab`, hôtes inconnus, alias SSH résolus et versions des CLI (dans `Forge`).
#[derive(Debug, Default)]
pub(crate) struct Hosts {
    lists: [List; 2],
    /// Hôte absent des listes : gardé jusqu'à.
    unknown: HashMap<String, Instant>,
    /// Alias → (nom d'hôte, résolu à).
    aliases: HashMap<String, (String, Instant)>,
    /// Version de chaque CLI, lue à.
    versions: [Option<(String, Instant)>; 2],
}

fn at(cli: Cli) -> usize {
    match cli {
        Cli::Gh => 0,
        Cli::Glab => 1,
    }
}

/// CLI d'un hébergeur.
pub(crate) fn cli_of(provider: &str) -> Cli {
    if provider == "gitlab" {
        Cli::Glab
    } else {
        Cli::Gh
    }
}

impl Hosts {
    /// Sondes (`auth status`) à lancer pour classer `host` et dire son état : aucune sans `allowed`
    /// (emplacement non approuvé, arrière-plan), ni pour un CLI qui recule. Sinon, celle d'un CLI jamais lu,
    /// ou d'un CLI dont la liste ignore `host` quand `host` n'est plus gardé inconnu. Un hôte public ne
    /// sonde que son CLI.
    pub(crate) fn probes(&self, host: &str, allowed: bool, now: Instant) -> Vec<Cli> {
        if !allowed {
            return Vec::new();
        }
        let public = public_provider(host);
        let kept_unknown = self.unknown.get(host).is_some_and(|until| now < *until);
        let listed = |cli: Cli| {
            let accounts = self.lists[at(cli)].accounts.as_deref().unwrap_or_default();
            accounts.iter().any(|a| a.host == host)
        };
        let nowhere = !listed(Cli::Glab) && !listed(Cli::Gh);
        [Cli::Glab, Cli::Gh]
            .into_iter()
            .filter(|&cli| public.is_none_or(|p| cli_of(p) == cli))
            .filter(|&cli| {
                let list = &self.lists[at(cli)];
                if list.retry_at.is_some_and(|t| now < t) {
                    return false;
                }
                // « Inconnu de ce CLI » vaut comme une liste lue : relu seulement quand l'hôte n'est connu
                // de personne (et plus gardé inconnu), ou quand cette liste a `UNKNOWN_TTL`.
                let old = list
                    .fetched
                    .is_none_or(|f| now.duration_since(f) >= UNKNOWN_TTL);
                match &list.accounts {
                    None => true,
                    Some(_) if listed(cli) => false,
                    Some(_) => (nowhere && !kept_unknown) || old,
                }
            })
            .collect()
    }

    /// Résultat d'une sonde : la liste (remplace l'ancienne), ou un échec (recul doublé, ancienne liste
    /// gardée).
    pub(crate) fn probed(&mut self, cli: Cli, accounts: Option<Vec<Account>>, now: Instant) {
        let list = &mut self.lists[at(cli)];
        match accounts {
            Some(a) => {
                *list = List {
                    accounts: Some(a),
                    fetched: Some(now),
                    ..List::default()
                }
            }
            None => {
                list.backoff = (list.backoff * 2).clamp(BACKOFF_FIRST, BACKOFF_MAX);
                list.retry_at = Some(now + list.backoff);
            }
        }
    }

    /// Liste de `cli` à relire pour `ForgeStatus` sans projet : jamais lue, ou lue il y a `UNKNOWN_TTL` ou
    /// plus ; jamais pendant un recul.
    pub(crate) fn stale(&self, cli: Cli, now: Instant) -> bool {
        let list = &self.lists[at(cli)];
        !list.retry_at.is_some_and(|t| now < t)
            && list
                .fetched
                .is_none_or(|f| now.duration_since(f) >= UNKNOWN_TTL)
    }

    /// Hébergeur de `host` d'après les listes lues ; absent de toutes, il est gardé inconnu 5 min.
    pub(crate) fn classify(&mut self, host: &str, now: Instant) -> Option<&'static str> {
        let hosts = |cli: Cli| -> Vec<String> {
            let accounts = self.lists[at(cli)].accounts.as_deref().unwrap_or_default();
            accounts.iter().map(|a| a.host.clone()).collect()
        };
        let (gitlab, github) = (hosts(Cli::Glab), hosts(Cli::Gh));
        let listed = gitlab.iter().chain(&github).any(|h| h == host);
        // Gardé inconnu seulement d'après des listes fraîches (un `auth login` a pu suivre).
        let fresh = self.lists.iter().all(|l| {
            l.fetched
                .is_some_and(|f| now.duration_since(f) < UNKNOWN_TTL)
        });
        if !listed && fresh {
            if self.unknown.len() >= ENTRIES_MAX {
                self.unknown.retain(|_, until| now < *until);
            }
            if self.unknown.len() < ENTRIES_MAX && !self.unknown.contains_key(host) {
                self.unknown.insert(host.to_owned(), now + UNKNOWN_TTL);
            }
        }
        provider(host, &gitlab, &github)
    }

    /// Compte de `host` pour `cli` : l'actif, sinon le premier. `None` : liste jamais lue ; `Some(None)` :
    /// lue, sans compte pour cet hôte.
    pub(crate) fn account(&self, cli: Cli, host: &str) -> Option<Option<&Account>> {
        let accounts = self.lists[at(cli)].accounts.as_ref()?;
        let of_host = || accounts.iter().filter(|a| a.host == host);
        Some(of_host().find(|a| a.active).or_else(|| of_host().next()))
    }

    /// Comptes lus de `cli` (vide : jamais lus).
    pub(crate) fn accounts(&self, cli: Cli) -> &[Account] {
        self.lists[at(cli)].accounts.as_deref().unwrap_or_default()
    }

    /// Nom d'hôte de l'alias : le dernier résolu, s'il date de moins de `ALIAS_TTL` ou si `stale_ok`
    /// (arrière-plan : jamais de `ssh`, le dernier connu vaut).
    pub(crate) fn alias(&self, alias: &str, stale_ok: bool, now: Instant) -> Option<&str> {
        let (host, at) = self.aliases.get(alias)?;
        (stale_ok || now.duration_since(*at) < ALIAS_TTL).then_some(host.as_str())
    }

    pub(crate) fn resolved(&mut self, alias: &str, host: String, now: Instant) {
        if self.aliases.len() >= ENTRIES_MAX && !self.aliases.contains_key(alias) {
            self.aliases.clear();
        }
        self.aliases.insert(alias.to_owned(), (host, now));
    }

    /// Version de `cli` lue il y a moins de `VERSION_TTL`.
    pub(crate) fn version(&self, cli: Cli, now: Instant) -> Option<&str> {
        let (v, at) = self.versions[at(cli)].as_ref()?;
        (now.duration_since(*at) < VERSION_TTL).then_some(v.as_str())
    }

    pub(crate) fn set_version(&mut self, cli: Cli, version: String, now: Instant) {
        self.versions[at(cli)] = Some((version, now));
    }
}

/// Version dans la première ligne de `gh --version` / `glab --version` (`gh version 2.83.0 (…)`,
/// `glab 1.55.0 (…)`) : le premier mot qui commence par un chiffre, `v` initial retiré, validé.
pub(crate) fn parse_version(out: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(&out[..out.len().min(4096)]);
    let line = text.lines().next()?;
    let word = line
        .split_whitespace()
        .map(|w| w.strip_prefix('v').unwrap_or(w))
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))?;
    let ok = word.len() <= 32
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'));
    ok.then(|| word.to_owned())
}

/// Ligne `hostname` de `ssh -G` : validée comme un hôte (sans port), en minuscules.
pub(crate) fn parse_ssh_hostname(out: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(&out[..out.len().min(64 * 1024)]);
    let host = text
        .lines()
        .find_map(|l| l.strip_prefix("hostname "))?
        .trim()
        .to_ascii_lowercase();
    (host_ok(&host) && !host.contains(':')).then_some(host)
}

/// Délai de `ssh -G` : il ne fait que lire la configuration ; un `Match exec` qui ne finit pas est abandonné.
const SSH_WAIT: Duration = Duration::from_secs(5);

/// Nom d'hôte de l'alias SSH `alias` : `ssh -G -o BatchMode=yes -- <alias>` (le `ssh` du `PATH`, jamais un
/// `core.sshCommand`), dossier courant `cwd` (neutre), stdin fermé. `alias` est revalidé : jamais une option.
/// À n'appeler que pour un emplacement approuvé, depuis une requête : `ssh -G` évalue `Match exec`.
pub(crate) async fn ssh_hostname(ssh: &Path, alias: &str, cwd: &Path) -> Option<String> {
    if !host_ok(alias) || alias.contains(':') || alias.starts_with('-') {
        return None;
    }
    let mut cmd = tokio::process::Command::new(ssh);
    // `Match exec` lance des commandes : jamais l'identité d'un terminal Nyris (`NYRIS_*`).
    crate::agents::token::scrub_nyris_env_tokio(&mut cmd);
    cmd.args(["-G", "-o", "BatchMode=yes", "--", alias])
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(SSH_WAIT, cmd.output())
        .await
        .ok()?
        .ok()?;
    out.status
        .success()
        .then(|| parse_ssh_hostname(&out.stdout))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(url: &str) -> Option<(String, String)> {
        parse_remote(url)
    }

    fn pair(host: &str, path: &str) -> Option<(String, String)> {
        Some((host.into(), path.into()))
    }

    #[test]
    fn parse_remote_cases() {
        assert_eq!(
            parsed("https://github.com/o/r.git"),
            pair("github.com", "o/r")
        );
        assert_eq!(parsed("https://github.com/o/r/"), pair("github.com", "o/r"));
        assert_eq!(
            parsed("https://jean:ghp_secret@GitHub.com/o/r"),
            pair("github.com", "o/r"),
            "identifiants retirés, hôte en minuscules"
        );
        assert_eq!(
            parsed("https://ghe.example.com:8443/o/r"),
            pair("ghe.example.com:8443", "o/r"),
            "port du web gardé"
        );
        assert_eq!(parsed("git@github.com:o/r.git"), pair("github.com", "o/r"));
        assert_eq!(parsed("github.com:o/r"), pair("github.com", "o/r"));
        assert_eq!(
            parsed("ssh://git@gitlab.example.com:2222/g/r.git"),
            pair("gitlab.example.com", "g/r"),
            "port SSH retiré"
        );
        assert_eq!(
            parsed("git+ssh://git@gitlab.com/group/sub/proj.git"),
            pair("gitlab.com", "group/sub/proj")
        );
        assert_eq!(
            parsed("https://gitlab.com/group/sub/proj"),
            pair("gitlab.com", "group/sub/proj")
        );
        assert_eq!(parsed("git@work-gh:o/r"), pair("work-gh", "o/r"));
        // `%` permis dans l'identifiant https (identifiant courriel) : l'hôte, après le dernier `@`, reste
        // vérifié.
        for url in [
            "https://jean%40corp.com@github.com/o/r",
            "https://evil.example%2F@github.com/o/r",
        ] {
            assert_eq!(parsed(url), pair("github.com", "o/r"), "{url}");
        }
    }

    /// URL écrite par le dépôt : rien qui ressemble à une option, aucun caractère de contrôle ou caché, ni
    /// d'URL démesurée ; chemins `.`, `..`, à un segment ou d'un autre protocole refusés.
    #[test]
    fn hostile_remotes_refused() {
        let long = format!("https://github.com/o/{}", "r".repeat(URL_MAX));
        for url in [
            "ssh://-Fx/o/r",
            "ssh://-oProxyCommand=x/o/r",
            "-oProxyCommand=touch:o/r",
            "git@-Fevil:o/r",
            "https://-x.com/o/r",
            "https://github.com/o/r\n--x",
            "https://github.com/o/r\u{0}",
            "https://git\u{202e}hub.com/o/r",
            "https://githüb.com/o/r",
            "https://github.com /o/r",
            "https://github.com/o",
            "https://github.com/o/..",
            "https://github.com/-o/r",
            "ssh://host:22x/o/r",
            "file:///tmp/o/r",
            "/tmp/repo",
            "./o/r",
            "ext::sh -c touch% /tmp/x",
            // git décode l'autorité avant de se connecter : `%2F` y cache un autre hôte.
            "ssh://git@evil.example%2Fx@github.com/o/r",
            "git@evil.example@github.com:o/r",
            "https://git%68ub.com/o/r",
            "https://u%40x@git%68ub.com/o/r",
            "ssh://git%40x@github.com/o/r",
            "git%40x@github.com:o/r",
            // ssh lit les crochets autrement que `rsplit_once('@')`.
            "ssh://[evil.example]@github.com/o/r",
            "[evil.example]@github.com:o/r",
            "ssh://[git@evil.example]github.com/o/r",
            &long,
        ] {
            assert_eq!(parse_remote(url), None, "{url:?}");
        }
    }

    #[test]
    fn pick_remote_order() {
        let r = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|n| ((*n).to_owned(), format!("u-{n}")))
                .collect()
        };
        let name = |remotes: &[(String, String)], chosen| pick_remote(remotes, chosen).map(|p| p.0);
        assert_eq!(
            name(&r(&["up", "origin"]), Some("up")).as_deref(),
            Some("up")
        );
        assert_eq!(
            name(&r(&["up", "origin"]), Some("absent")).as_deref(),
            Some("origin")
        );
        assert_eq!(name(&r(&["up", "origin"]), None).as_deref(), Some("origin"));
        assert_eq!(name(&r(&["seul"]), None).as_deref(), Some("seul"));
        assert_eq!(name(&r(&["a", "b"]), None), None);
        assert_eq!(name(&r(&[]), None), None);
    }

    /// Un hôte connu des deux CLI est GitLab.
    #[test]
    fn gitlab_before_github() {
        let both = ["git.corp".to_owned()];
        assert_eq!(provider("git.corp", &both, &both), Some("gitlab"));
        assert_eq!(provider("git.corp", &[], &both), Some("github"));
        assert_eq!(provider("git.corp", &[], &[]), None);
        assert_eq!(provider("gitlab.com", &[], &[]), Some("gitlab"));
        assert_eq!(provider("github.com", &[], &[]), Some("github"));
    }

    #[test]
    fn ghe_dot_com() {
        for host in ["acme.ghe.com", "ghe.com", "ACME.GHE.COM"] {
            assert_eq!(public_provider(host), Some("github"), "{host}");
        }
        for host in ["evilghe.com", "ghe.com.evil.io", "ghe.example.com"] {
            assert_eq!(public_provider(host), None, "{host}");
        }
    }

    fn acct(host: &str, login: &str) -> Account {
        Account {
            host: host.into(),
            login: login.into(),
            active: true,
            state: "ok",
        }
    }

    fn almost(t0: Instant) -> Instant {
        t0 + UNKNOWN_TTL - Duration::from_secs(1)
    }

    /// Hôte absent des deux listes : gardé inconnu 5 min, sans nouvelle sonde ; ensuite, une nouvelle sonde.
    /// Jamais de sonde sans `allowed` (emplacement non approuvé, arrière-plan).
    #[test]
    fn unknown_host_cached_5min() {
        let t0 = Instant::now();
        let mut h = Hosts::default();
        assert!(h.probes("git.corp", false, t0).is_empty(), "non approuvé");
        assert_eq!(h.probes("git.corp", true, t0), [Cli::Glab, Cli::Gh]);
        assert!(h.stale(Cli::Gh, t0));
        h.probed(Cli::Glab, Some(vec![acct("gitlab.com", "moi")]), t0);
        h.probed(Cli::Gh, Some(vec![]), t0);
        assert!(!h.stale(Cli::Gh, almost(t0)) && h.stale(Cli::Gh, t0 + UNKNOWN_TTL));
        assert_eq!(h.classify("git.corp", t0), None);
        assert!(h.probes("git.corp", true, almost(t0)).is_empty());
        assert_eq!(
            h.probes("git.corp", true, t0 + UNKNOWN_TTL),
            [Cli::Glab, Cli::Gh]
        );
        // Hôte public : seulement son CLI, déjà lu et connu : rien.
        assert!(h.probes("gitlab.com", true, t0).is_empty());
        assert_eq!(h.classify("gitlab.com", t0), Some("gitlab"));
        // Connu ensuite de `gh` : GitHub.
        h.probed(Cli::Gh, Some(vec![acct("git.corp", "octo")]), t0);
        assert_eq!(h.classify("git.corp", t0), Some("github"));
        assert_eq!(
            h.account(Cli::Gh, "git.corp").unwrap().unwrap().login,
            "octo"
        );
        assert_eq!(h.account(Cli::Glab, "git.corp"), Some(None));
    }

    /// Hôte connu d'un seul CLI : l'autre n'est pas resondé à chaque requête (« inconnu de ce CLI » gardé
    /// comme une liste lue), seulement quand sa liste a `UNKNOWN_TTL`.
    #[test]
    fn listed_by_one_cli_not_reprobed() {
        let t0 = Instant::now();
        let mut h = Hosts::default();
        h.probed(Cli::Gh, Some(vec![acct("ghe.corp", "octo")]), t0);
        h.probed(Cli::Glab, Some(vec![acct("gitlab.com", "moi")]), t0);
        assert_eq!(h.classify("ghe.corp", t0), Some("github"));
        for now in [t0, t0 + Duration::from_secs(1), almost(t0)] {
            assert!(h.probes("ghe.corp", true, now).is_empty(), "{now:?}");
        }
        assert_eq!(h.probes("ghe.corp", true, t0 + UNKNOWN_TTL), [Cli::Glab]);
    }

    /// L'arrière-plan ne garde un hôte inconnu que d'après des listes fraîches : des listes de plus de
    /// `UNKNOWN_TTL` ne disent rien d'un `auth login` fait depuis.
    #[test]
    fn unknown_needs_fresh_lists() {
        let t0 = Instant::now();
        let mut h = Hosts::default();
        h.probed(Cli::Gh, Some(vec![]), t0);
        h.probed(Cli::Glab, Some(vec![]), t0);
        let later = t0 + Duration::from_secs(3600);
        assert_eq!(h.classify("new.corp", later), None);
        assert_eq!(
            h.probes("new.corp", true, later + Duration::from_secs(1)),
            [Cli::Glab, Cli::Gh]
        );
    }

    /// Cas limites : lecteur Windows (`C:/…`) refusé ; port 443 de HTTPS retiré (hôte public reconnu) ;
    /// autorité coupée par `?`, `#` ou `\` refusée (git et curl la coupent là).
    #[test]
    fn remote_edge_cases() {
        for url in [
            "C:/Users/x/repo",
            "c:\\Users\\x\\repo",
            "https://evil.com#@github.com/o/r",
            "https://evil.com?@github.com/o/r",
            "https://evil.com\\@github.com/o/r",
        ] {
            assert_eq!(parse_remote(url), None, "{url:?}");
        }
        assert_eq!(
            parsed("https://github.com:443/o/r"),
            pair("github.com", "o/r")
        );
        assert_eq!(
            public_provider(&parsed("https://github.com:443/o/r").unwrap().0),
            Some("github")
        );
    }

    /// Sonde en échec : recul de 15 s, doublé jusqu'à 5 min ; la liste d'avant reste.
    #[test]
    fn failed_probe_backs_off() {
        let t0 = Instant::now();
        let mut h = Hosts::default();
        let mut now = t0;
        for wait in [15, 30, 60, 120, 240, 300, 300] {
            h.probed(Cli::Gh, None, now);
            assert!(!h.stale(Cli::Gh, now), "recul");
            let wait = Duration::from_secs(wait);
            assert!(
                h.probes("github.com", true, now + wait - Duration::from_secs(1))
                    .is_empty()
            );
            assert_eq!(h.probes("github.com", true, now + wait), [Cli::Gh]);
            now += wait;
        }
        h.probed(Cli::Gh, Some(vec![acct("github.com", "octo")]), now);
        h.probed(Cli::Gh, None, now);
        assert_eq!(h.accounts(Cli::Gh).len(), 1, "liste d'avant gardée");
        h.probed(Cli::Gh, Some(vec![]), now);
        h.probed(Cli::Gh, None, now);
        assert!(
            h.probes("github.com", true, now + Duration::from_secs(14))
                .is_empty()
        );
    }

    /// Seuls hôte, compte, actif et état sont gardés : aucun jeton, aucune portée.
    #[test]
    fn auth_status_keeps_no_token() {
        let gh = br#"{"hosts":{"github.com":[
            {"state":"success","active":false,"host":"github.com","login":"vieux","token":"gho_SECRET",
             "scopes":"repo","tokenSource":"keyring","gitProtocol":"https"},
            {"state":"success","active":true,"host":"github.com","login":"octo","token":"gho_SECRET"}],
          "ghe.corp":[{"state":"timeout","active":true,"host":"ghe.corp","login":"-x"}],
          "-evil":[{"state":"success","active":true,"login":"a"}]}}"#;
        let got = parse_gh_hosts(gh).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(format!("{got:?}").matches("SECRET").count(), 0);
        let mut h = Hosts::default();
        let now = Instant::now();
        h.probed(Cli::Gh, Some(got), now);
        assert_eq!(
            h.account(Cli::Gh, "github.com").unwrap().unwrap().login,
            "octo"
        );
        let ghe = h.account(Cli::Gh, "ghe.corp").unwrap().unwrap();
        assert_eq!((ghe.login.as_str(), ghe.state), ("", "offline"));
        assert_eq!(parse_gh_hosts(br#"{"hosts":{}}"#), Some(vec![]));
        assert_eq!(parse_gh_hosts(b"not json"), None);

        let glab =
            br#"[{"host":"gitlab.corp","state":"success","user":"moi","token_source":"keyring",
            "api_endpoint":"https://gitlab.corp/api/v4","token":"glpat-SECRET"},
            {"host":"gitlab.com","state":"error","error":"401"},
            {"host":"gitlab.org","state":"failed"}]"#;
        let got = parse_glab_hosts(glab).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], acct("gitlab.corp", "moi"));
        assert_eq!(
            got[1].state, "error",
            "erreur autre qu'un délai : ni ok ni non connecté"
        );
        assert_eq!(got[2].state, "unauthenticated");
        assert!(!format!("{got:?}").contains("SECRET"));
        let wrapped = br#"{"hosts":[{"host":"gitlab.corp","state":"success","user":"moi"}]}"#;
        assert_eq!(parse_glab_hosts(wrapped).unwrap().len(), 1);
    }

    #[test]
    fn versions_and_ssh_output() {
        assert_eq!(
            parse_version(b"gh version 2.83.0 (2025-01-01)\nhttps://x\n").as_deref(),
            Some("2.83.0")
        );
        assert_eq!(
            parse_version(b"glab 1.55.0 (abc)\n").as_deref(),
            Some("1.55.0")
        );
        assert_eq!(
            parse_version(b"glab version v1.40.0\n").as_deref(),
            Some("1.40.0")
        );
        assert_eq!(parse_version(b"gh version \x1b[31m2\n"), None);
        assert_eq!(parse_version(b""), None);
        let out = b"user git\nhostname GitHub.com\nport 22\n";
        assert_eq!(parse_ssh_hostname(out).as_deref(), Some("github.com"));
        assert_eq!(parse_ssh_hostname(b"hostname -oEvil\n"), None);
        assert_eq!(parse_ssh_hostname(b"hostname a b\n"), None);
        assert_eq!(parse_ssh_hostname(b"user git\n"), None);
    }

    /// Un alias en forme d'option n'atteint jamais `ssh` : refusé avant tout lancement (le programme n'existe
    /// pas : un lancement rendrait de toute façon `None`, d'où le témoin `ssh` réel ci-dessous).
    #[cfg(unix)]
    #[tokio::test]
    async fn ssh_alias_option_never_runs() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let witness = tmp.path().join("lancé");
        let env = tmp.path().join("env");
        let ssh = tmp.path().join("ssh");
        std::fs::write(
            &ssh,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\nenv >> '{}'\necho hostname github.com\n",
                witness.display(),
                env.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        for alias in ["-Fx", "-oProxyCommand=x", "a b", "x:1", ""] {
            assert_eq!(
                ssh_hostname(&ssh, alias, tmp.path()).await,
                None,
                "{alias:?}"
            );
        }
        assert!(!witness.exists(), "ssh lancé");
        assert_eq!(
            ssh_hostname(&ssh, "work-gh", tmp.path()).await.as_deref(),
            Some("github.com")
        );
        assert_eq!(
            std::fs::read_to_string(&witness).unwrap().trim(),
            "-G -o BatchMode=yes -- work-gh"
        );
        // `NYRIS_LOGIN_ENV` (posée par `.cargo/config.toml`) sert de témoin : aucune `NYRIS_*` ne passe.
        assert!(std::env::var_os("NYRIS_LOGIN_ENV").is_some());
        let env = std::fs::read_to_string(&env).unwrap();
        assert!(!env.lines().any(|l| l.starts_with("NYRIS_")), "{env}");
    }
}
