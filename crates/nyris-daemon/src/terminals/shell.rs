//! Shell des terminaux (spec §5.3, §5.7 point 5) : shell de connexion de l'utilisateur, son
//! environnement, et l'intégration au shell, désactivable (`terminal.shell_integration` dans
//! `settings.json`, vrai par défaut).
//!
//! L'intégration enveloppe le shell par défaut sans jamais écrire dans les fichiers de l'utilisateur,
//! qui sont toujours lus d'abord ; elle ajoute les repères OSC 133 et OSC 7 que le démon intercepte
//! (`osc`). zsh : `ZDOTDIR` vers nos fichiers, qui chargent ceux de l'utilisateur (`$NYRIS_USER_ZDOTDIR`
//! ou `$HOME`) puis lui rendent son `ZDOTDIR` ; bash : `--rcfile`, qui rejoue les fichiers que bash
//! aurait lus ; fish : `XDG_DATA_DIRS` vers un `vendor_conf.d` ; PowerShell : `-NoExit -Command`, après
//! son profil. Modèle d'Orca (Copyright (c) 2026 Lovecast Inc., MIT, voir `THIRD_PARTY_NOTICES.md`) :
//! `ZDOTDIR` chaîné, `--rcfile`, `XDG_DATA_DIRS` rendu par le snippet fish.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Scripts d'intégration, écrits sous `data_dir/shell-integration` (dossiers 0700, fichiers 0600).
const FILES: &[(&str, &str)] = &[
    (
        "zsh/.zshenv",
        include_str!("../../shell-integration/zsh/.zshenv"),
    ),
    (
        "zsh/.zprofile",
        include_str!("../../shell-integration/zsh/.zprofile"),
    ),
    (
        "zsh/.zshrc",
        include_str!("../../shell-integration/zsh/.zshrc"),
    ),
    (
        "bash/rcfile.bash",
        include_str!("../../shell-integration/bash/rcfile.bash"),
    ),
    (
        "fish/fish/vendor_conf.d/nyris.fish",
        include_str!("../../shell-integration/fish/nyris.fish"),
    ),
    (
        "pwsh/nyris.ps1",
        include_str!("../../shell-integration/pwsh/nyris.ps1"),
    ),
];

/// Défauts XDG, que fish prend aussi quand `XDG_DATA_DIRS` est absent.
const XDG_DATA_DIRS_DEFAULT: &str = "/usr/local/share:/usr/share";

/// Shell par défaut : celui de l'utilisateur en shell de connexion (`$SHELL -l`, comme Terminal.app),
/// `/bin/sh -l` sans `$SHELL` utilisable ; sous Windows, `pwsh.exe` s'il est dans le `PATH`, sinon
/// `powershell.exe`, sans le profil de l'utilisateur si `NYRIS_SHELL_NO_PROFILE` est posé (tests :
/// `.cargo/config.toml`).
pub(crate) fn default_shell() -> Vec<String> {
    if cfg!(windows) {
        let pwsh = std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("pwsh.exe").is_file()));
        let shell = if pwsh { "pwsh.exe" } else { "powershell.exe" };
        let mut argv = vec![shell.to_owned()];
        if std::env::var_os("NYRIS_SHELL_NO_PROFILE").is_some_and(|v| !v.is_empty()) {
            argv.push("-NoProfile".into());
        }
        return argv;
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| Path::new(s).is_absolute() && Path::new(s).is_file())
        .unwrap_or_else(|| "/bin/sh".into());
    vec![shell, "-l".into()]
}

/// `terminal.shell_integration` de `settings.json` (objet `terminal`, clé `shell_integration`) ; vrai si
/// le fichier, la clé ou sa valeur manque ou est invalide. Le démon ne l'écrit jamais.
pub(crate) fn integration_enabled(settings: &Path) -> bool {
    terminal_setting(settings, "shell_integration")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// `terminal.scrollback` de `settings.json` : lignes d'historique, bornées à `0..=100_000` (0 : aucun) ;
/// `DEFAULT_SCROLLBACK` si le fichier, la clé ou sa valeur (entier attendu) manque ou est invalide.
pub(crate) fn scrollback(settings: &Path) -> usize {
    terminal_setting(settings, "scrollback")
        .and_then(|v| v.as_i64())
        .map_or(nyris_term::DEFAULT_SCROLLBACK, |n| {
            n.clamp(0, 100_000) as usize
        })
}

/// Réglages d'un émulateur créé ou restauré maintenant : `terminal.scrollback`, et
/// `terminal.allow_osc52` (écritures OSC 52 dans le presse-papiers ; vrai si le fichier, la clé ou
/// sa valeur manque ou est invalide).
pub(crate) fn emulator_options(settings: &Path) -> nyris_term::EmulatorOptions {
    nyris_term::EmulatorOptions {
        scrollback: scrollback(settings),
        allow_osc52: terminal_setting(settings, "allow_osc52")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
    }
}

/// Plafond des terminaux sans réglage ni limite du système lisible : 256 (Orca,
/// `src/main/daemon/admission/host-terminal-ledger.ts:24`, `DEFAULT_MAX_HOST_TERMINALS`, Copyright (c)
/// 2026 Lovecast Inc., MIT).
const DEFAULT_MAX_TERMINALS: usize = 256;
/// Plafond le plus haut, réglé ou déduit du système (Orca, `MAX_CONFIGURED_TERMINALS`).
const MAX_TERMINALS: usize = 4096;

/// Terminaux non sortis au plus : `terminal.max_terminals` de `settings.json` s'il est réglé (nombre,
/// tronqué et borné à `1..=4096`), sinon la moitié de la limite de PTY du système (4096 au plus), sinon 256.
pub(crate) fn terminal_limit(settings: &Path) -> usize {
    // Tout nombre JSON (entier hors `i64`, flottant) : conversion saturante, puis bornée.
    let configured = terminal_setting(settings, "max_terminals")
        .and_then(|v| v.as_f64())
        .map(|n| n as i64);
    limit_from(configured, system_pty_limit())
}

/// Règle d'Orca (`src/main/daemon/admission/host-terminal-policy.ts:127-131`) : la moitié de la limite
/// du système laisse l'autre aux autres terminaux de la machine.
fn limit_from(configured: Option<i64>, system: Option<usize>) -> usize {
    match (configured, system) {
        (Some(n), _) => n.clamp(1, MAX_TERMINALS as i64) as usize,
        (None, Some(sys)) => sys.div_ceil(2).min(MAX_TERMINALS),
        (None, None) => DEFAULT_MAX_TERMINALS,
    }
}

/// Limite de PTY du système, lue une fois : `sysctl -n kern.tty.ptmx_max` (macOS) ou
/// `/proc/sys/kernel/pty/max` (Linux), comme Orca (`src/main/daemon/admission/system-pty-limit.ts:44,54`).
fn system_pty_limit() -> Option<usize> {
    static LIMIT: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        let text = if cfg!(target_os = "macos") {
            let out = std::process::Command::new("/usr/sbin/sysctl")
                .args(["-n", "kern.tty.ptmx_max"])
                .output()
                .ok()?;
            String::from_utf8(out.stdout).ok()?
        } else if cfg!(target_os = "linux") {
            std::fs::read_to_string("/proc/sys/kernel/pty/max").ok()?
        } else {
            return None;
        };
        text.trim().parse().ok().filter(|&n| n > 0)
    })
}

/// Sous-clé `key` de l'objet `terminal` de `settings.json`.
fn terminal_setting(settings: &Path, key: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(settings).ok()?;
    // Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    value
        .get_mut("terminal")?
        .get_mut(key)
        .map(serde_json::Value::take)
}

/// Commande et environnement complet d'un terminal. `argv` vide : shell par défaut, enveloppé par
/// `integration` si elle est donnée. L'environnement part de celui du shell de connexion (`login_env`,
/// une fois résolu ; celui du démon, qui porte celui de son premier client, tant qu'il ne l'est pas ou
/// s'il a échoué), puis `env` de la requête ; le pty-host garde la dernière valeur de chaque clé.
pub(crate) fn command(
    argv: Vec<String>,
    env: Vec<String>,
    login_env: Option<&[(String, String)]>,
    integration: Option<&Integration>,
) -> (Vec<String>, Vec<String>) {
    let default = argv.is_empty();
    let argv = if default { default_shell() } else { argv };
    let base: Vec<String> = match login_env {
        Some(login_env) => login_env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
        None => std::env::vars_os()
            .filter_map(|(k, v)| Some(format!("{}={}", k.to_str()?, v.to_str()?)))
            .collect(),
    };
    let mut env: Vec<String> = base
        .into_iter()
        .chain(env)
        .chain(
            [
                "TERM=xterm-256color",
                "COLORTERM=truecolor",
                "TERM_PROGRAM=Nyris",
            ]
            .map(String::from),
        )
        .collect();
    let argv = match integration.filter(|_| default) {
        Some(integration) => integration.apply(argv, &mut env),
        None => argv,
    };
    (argv, env)
}

/// Dernière valeur non vide de `key` dans `env` (« clé=valeur »).
fn lookup<'a>(env: &'a [String], key: &str) -> Option<&'a str> {
    env.iter()
        .rev()
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
        .filter(|v| !v.is_empty())
}

/// Scripts d'intégration écrits sur le disque.
#[derive(Clone)]
pub(crate) struct Integration {
    root: PathBuf,
}

impl Integration {
    /// Écrit les scripts sous `root`, ou les réécrit si leur contenu a changé (nouvelle version du
    /// démon) : fichier temporaire voisin puis `rename`, un shell qui démarre ne lit jamais un script à
    /// moitié écrit.
    pub fn install(root: &Path) -> io::Result<Integration> {
        crate::private::dir(root)?;
        for (name, content) in FILES {
            let path = root.join(name);
            if let Some(parent) = path.parent() {
                crate::private::dir(parent)?;
            }
            if std::fs::read(&path).is_ok_and(|old| old == content.as_bytes()) {
                crate::private::tighten(&path, 0o600)?;
                continue;
            }
            let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
            let written = crate::private::open(
                &tmp,
                OpenOptions::new().write(true).create(true).truncate(true),
            )
            .and_then(|mut file| file.write_all(content.as_bytes()))
            .and_then(|()| std::fs::rename(&tmp, &path));
            if written.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            written?;
        }
        Ok(Integration {
            root: root.to_path_buf(),
        })
    }

    fn path(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    /// Enveloppe le shell par défaut `argv` selon son nom ; un shell inconnu (`sh`…) reste tel quel.
    fn apply(&self, argv: Vec<String>, env: &mut Vec<String>) -> Vec<String> {
        let name = Path::new(&argv[0])
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match name.as_str() {
            "zsh" => {
                let ours = self.path("zsh");
                // Un démon lancé depuis un terminal Nyris hérite de notre `ZDOTDIR` : jamais pris pour
                // celui de l'utilisateur (nos fichiers se chargeraient eux-mêmes).
                let user = [lookup(env, "ZDOTDIR"), lookup(env, "NYRIS_USER_ZDOTDIR")]
                    .into_iter()
                    .flatten()
                    .find(|dir| Path::new(dir) != Path::new(&ours))
                    .unwrap_or_default()
                    .to_owned();
                env.push(format!("NYRIS_USER_ZDOTDIR={user}"));
                env.push(format!("ZDOTDIR={ours}"));
                argv
            }
            "bash" => {
                // `--rcfile` est ignoré par un bash de connexion : le script rejoue lui-même les
                // fichiers de connexion.
                let login = argv[1..].iter().any(|a| {
                    a == "--login"
                        || (a.starts_with('-') && !a.starts_with("--") && a.contains('l'))
                });
                env.push(format!("NYRIS_BASH_LOGIN={}", if login { "1" } else { "" }));
                vec![
                    argv[0].clone(),
                    "--rcfile".into(),
                    self.path("bash/rcfile.bash"),
                    "-i".into(),
                ]
            }
            "fish" => {
                let data = self.path("fish");
                // `:` sépare les dossiers : un chemin qui en contient ne peut pas y entrer.
                if !data.contains(':') {
                    let prefix = match lookup(env, "XDG_DATA_DIRS") {
                        Some(_) => data,
                        None => format!("{data}:{XDG_DATA_DIRS_DEFAULT}"),
                    };
                    let dirs = match lookup(env, "XDG_DATA_DIRS") {
                        Some(dirs) => format!("{prefix}:{dirs}"),
                        None => prefix.clone(),
                    };
                    env.push(format!("XDG_DATA_DIRS={dirs}"));
                    env.push(format!("NYRIS_FISH_XDG_PREFIX={prefix}"));
                }
                argv
            }
            "pwsh" | "powershell" => {
                // Bloc de script lu depuis le fichier et exécuté dans la portée de la session : la
                // stratégie d'exécution (souvent `Restricted`) ne bloque que les fichiers `.ps1` lancés.
                let script = self.path("pwsh/nyris.ps1").replace('\'', "''");
                let command = format!(
                    ". ([scriptblock]::Create((Get-Content -Raw -LiteralPath '{script}')))"
                );
                let mut argv = argv;
                argv.extend(["-NoExit".into(), "-Command".into(), command]);
                argv
            }
            _ => argv,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les scripts sont privés, et réécrits quand leur contenu change.
    #[test]
    fn install_writes_private_files_and_rewrites_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shell-integration");
        Integration::install(&root).unwrap();
        let zshenv = root.join("zsh/.zshenv");
        std::fs::write(&zshenv, "ancien").unwrap();
        Integration::install(&root).unwrap();
        assert_eq!(std::fs::read_to_string(&zshenv).unwrap(), FILES[0].1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&root), 0o700);
            assert_eq!(mode(&root.join("zsh")), 0o700);
            assert_eq!(mode(&zshenv), 0o600);
        }
        let names = std::fs::read_dir(root.join("zsh")).unwrap().count();
        assert_eq!(names, 3, "aucun fichier temporaire laissé");
    }

    /// fish : notre dossier passe devant `XDG_DATA_DIRS` venu de l'environnement (de connexion
    /// compris), sans le remplacer. Unix seulement : un chemin Windows (`C:\…`) contient le
    /// séparateur `:`, et l'intégration fish y est alors sautée.
    #[cfg(unix)]
    #[test]
    fn fish_data_dirs_are_prefixed() {
        let dir = tempfile::tempdir().unwrap();
        let integration = Integration::install(dir.path()).unwrap();
        let mut env = vec!["XDG_DATA_DIRS=/a:/b".to_owned()];
        integration.apply(vec!["/usr/bin/fish".into()], &mut env);
        let ours = integration.path("fish");
        assert_eq!(
            lookup(&env, "XDG_DATA_DIRS"),
            Some(format!("{ours}:/a:/b").as_str())
        );
    }

    #[test]
    fn integration_setting_defaults_to_true() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert!(integration_enabled(&path));
        for (text, want) in [
            (r#"{"terminal":{"shell_integration":false}}"#, false),
            (
                "\u{feff}{\"terminal\":{\"shell_integration\":false}}",
                false,
            ),
            (r#"{"terminal":{"shell_integration":true}}"#, true),
            (r#"{"terminal":{"shell_integration":"non"}}"#, true),
            (r#"{"theme":"dark"}"#, true),
            ("{", true),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(integration_enabled(&path), want, "{text}");
        }
    }

    #[test]
    fn terminal_limit_from_system_or_default() {
        // Réglage : borné à 1..=4096, prioritaire sur la limite du système.
        assert_eq!(limit_from(Some(2), Some(511)), 2);
        assert_eq!(limit_from(Some(0), None), 1);
        assert_eq!(limit_from(Some(-3), None), 1);
        assert_eq!(limit_from(Some(10_000), None), 4096);
        // Sans réglage : moitié de la limite du système (arrondie au-dessus), 4096 au plus.
        assert_eq!(limit_from(None, Some(511)), 256);
        assert_eq!(limit_from(None, Some(1)), 1);
        assert_eq!(limit_from(None, Some(100_000)), 4096);
        // Ni l'un ni l'autre : 256.
        assert_eq!(limit_from(None, None), 256);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"terminal":{"max_terminals":7}}"#).unwrap();
        assert_eq!(terminal_limit(&path), 7);
        // Tout nombre JSON est un réglage, borné : jamais de repli sur la limite du système.
        for (text, want) in [
            (
                r#"{"terminal":{"max_terminals":18446744073709551615}}"#,
                4096,
            ),
            (r#"{"terminal":{"max_terminals":1e30}}"#, 4096),
            (r#"{"terminal":{"max_terminals":-1e30}}"#, 1),
            (r#"{"terminal":{"max_terminals":2.0}}"#, 2),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(terminal_limit(&path), want, "{text}");
        }
        std::fs::write(&path, r#"{"terminal":{"max_terminals":"7"}}"#).unwrap();
        assert_eq!(terminal_limit(&path), limit_from(None, system_pty_limit()));
    }

    #[test]
    fn scrollback_setting_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(scrollback(&path), 5000);
        for (text, want) in [
            (r#"{"terminal":{"scrollback":100}}"#, 100),
            (r#"{"terminal":{"scrollback":0}}"#, 0),
            (r#"{"terminal":{"scrollback":100000}}"#, 100_000),
            (r#"{"terminal":{"scrollback":100001}}"#, 100_000),
            (r#"{"terminal":{"scrollback":-1}}"#, 0),
            (r#"{"terminal":{"scrollback":12.5}}"#, 5000),
            (r#"{"terminal":{"scrollback":"9"}}"#, 5000),
            ("\u{feff}{\"terminal\":{\"scrollback\":42}}", 42),
            ("{", 5000),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(scrollback(&path), want, "{text}");
        }
    }
}
