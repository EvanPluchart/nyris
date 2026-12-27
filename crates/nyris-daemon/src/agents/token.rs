//! Identité des terminaux pour les hooks d'agents (J6a, spec §5.3) : un jeton de 128 bits par shell
//! lancé (`NYRIS_AGENT_TOKEN`), dont le démon ne garde que l'empreinte SHA-256 (`terminals.agent_token_hash`)
//! ; variables `NYRIS_*` posées dans chaque terminal et retirées des processus lancés hors terminal.

use std::path::PathBuf;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use nyris_runtime::agents::IDENTITY_VARS;

/// `key` nomme une variable de Nyris (`NYRIS_*`) ; sans casse sous Windows, où l'environnement l'ignore.
fn is_nyris(key: &str) -> bool {
    let prefix = key.get(..6).unwrap_or_default();
    if cfg!(windows) {
        prefix.eq_ignore_ascii_case("NYRIS_")
    } else {
        prefix == "NYRIS_"
    }
}

/// Nouveau jeton : 16 octets aléatoires et leur forme hexadécimale (minuscules).
pub(crate) fn new_token() -> ([u8; 16], String) {
    let mut token = [0u8; 16];
    getrandom::fill(&mut token).expect("aléa du système");
    (token, hex(&token))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Empreinte SHA-256 du jeton.
pub(crate) fn hash(token: &[u8]) -> [u8; 32] {
    Sha256::digest(token).into()
}

/// `got` est le jeton dont `stored` est l'empreinte (comparaison à temps constant).
#[allow(dead_code)] // Appelant : tâche 8 (retiré alors).
pub(crate) fn check(stored: &[u8; 32], got: &[u8]) -> bool {
    nyris_runtime::token::matches(stored, &hash(got))
}

/// `nyris` livré avec le démon (à côté de son exécutable), `None` s'il manque (journalisé une fois) :
/// `NYRIS_HOOK` est alors posé vide, et les hooks restent inertes.
pub(crate) fn hook_binary() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let bin = exe.with_file_name(format!("nyris{}", std::env::consts::EXE_SUFFIX));
            let bin = dunce::canonicalize(&bin).unwrap_or(bin);
            if bin.is_file() {
                Some(bin)
            } else {
                tracing::warn!(path = %bin.display(), "nyris absent à côté du démon : hooks d'agents inertes");
                None
            }
        })
        .clone()
}

/// Variables d'identité du terminal `terminal_id` (`K=V`), à poser après toutes les autres (le pty-host
/// garde la dernière valeur de chaque clé : celles héritées du démon sont ainsi remplacées), et
/// l'empreinte du jeton neuf, à ranger avant le `Spawn`.
/// `NYRIS_WORKSPACE_ID` seulement quand le terminal a un espace ; `NYRIS_HOOK` vide si `nyris` manque.
pub(crate) fn terminal_env(
    terminal_id: &str,
    workspace_id: Option<&str>,
) -> (Vec<String>, [u8; 32]) {
    let (token, token_hex) = new_token();
    let hook = hook_binary()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut env = vec![
        format!("NYRIS_TERMINAL_ID={terminal_id}"),
        format!("NYRIS_AGENT_TOKEN={token_hex}"),
        format!("NYRIS_HOOK={hook}"),
    ];
    if let Some(ws) = workspace_id {
        env.push(format!("NYRIS_WORKSPACE_ID={ws}"));
    }
    (env, hash(&token))
}

/// `kv` (`K=V`) est une variable d'identité : retirée de l'environnement hérité d'un terminal.
pub(crate) fn is_identity(kv: &str) -> bool {
    kv.split_once('=').is_some_and(|(k, _)| {
        IDENTITY_VARS
            .iter()
            .any(|v| *v == k || (cfg!(windows) && v.eq_ignore_ascii_case(k)))
    })
}

/// Retire de `cmd` chaque variable `NYRIS_*` de l'environnement du démon : un démon lancé depuis un
/// terminal Nyris les transmettrait, et les hooks de ses enfants parleraient au nom de ce terminal.
pub(crate) fn scrub_nyris_env(cmd: &mut std::process::Command) {
    for (key, _) in std::env::vars_os() {
        if is_nyris(&key.to_string_lossy()) {
            cmd.env_remove(key);
        }
    }
}

/// [`scrub_nyris_env`] pour une commande de tokio.
pub(crate) fn scrub_nyris_env_tokio(cmd: &mut tokio::process::Command) {
    for (key, _) in std::env::vars_os() {
        if is_nyris(&key.to_string_lossy()) {
            cmd.env_remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_128_bits_hex() {
        let (a, hex_a) = new_token();
        let (b, _) = new_token();
        assert_ne!(a, b);
        assert_eq!(hex_a.len(), 32);
        assert!(
            hex_a
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(hex(&a), hex_a);
    }

    #[test]
    fn check_rejects_other_token() {
        let (a, _) = new_token();
        let (b, _) = new_token();
        let stored = hash(&a);
        assert!(check(&stored, &a));
        assert!(!check(&stored, &b));
        assert!(!check(&stored, &[]));
    }

    /// Les processus lancés hors terminal (git du démon) perdent toute `NYRIS_*` du démon :
    /// `NYRIS_LOGIN_ENV`, posée par `.cargo/config.toml`, sert de témoin.
    #[test]
    fn daemon_children_env() {
        assert!(std::env::var_os("NYRIS_LOGIN_ENV").is_some());
        let git = crate::projects::git::command(
            std::path::Path::new("/"),
            &["status"],
            &[],
            crate::projects::git::Mode::Read,
        );
        let removed: Vec<_> = git
            .as_std()
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_owned())
            .collect();
        assert!(
            removed.iter().any(|k| k == "NYRIS_LOGIN_ENV"),
            "{removed:?}"
        );
        let mut std_cmd = std::process::Command::new("true");
        scrub_nyris_env(&mut std_cmd);
        assert!(
            std_cmd
                .get_envs()
                .any(|(k, v)| k == "NYRIS_LOGIN_ENV" && v.is_none())
        );
    }

    #[test]
    fn terminal_env_sets_identity() {
        assert_eq!(terminal_env("t", None).0.len(), 3);
        assert!(is_identity("NYRIS_HOOK=") && !is_identity("NYRIS_HOME=/x"));
        let (env, hash_) = terminal_env("t", Some("w"));
        assert_eq!(env.len(), 4);
        assert_eq!(env[0], "NYRIS_TERMINAL_ID=t");
        assert_eq!(env[3], "NYRIS_WORKSPACE_ID=w");
        let token = env[1].strip_prefix("NYRIS_AGENT_TOKEN=").unwrap();
        let bytes: Vec<u8> = (0..16)
            .map(|i| u8::from_str_radix(&token[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        assert!(check(&hash_, &bytes));
    }
}
