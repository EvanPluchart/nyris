//! Shell des terminaux (spec §5.3, §5.7 point 5) : shell de connexion de l'utilisateur, son
//! environnement, et l'intégration au shell, désactivable (`terminal.shell_integration` dans
//! `settings.json`, vrai par défaut). Le shell par défaut se règle : `terminal.shell` et
//! `terminal.shell_args`, et sous Windows `terminal.windows_shell` et `terminal.wsl_distro`.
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

use nyris_protocol::v1;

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

/// Shell de connexion de l'utilisateur, sans les réglages : celui de l'utilisateur en shell de
/// connexion (`$SHELL -l`, comme Terminal.app), `/bin/sh -l` sans `$SHELL` utilisable ; sous Windows,
/// PowerShell (`windows_shell`).
pub(crate) fn default_shell() -> Vec<String> {
    if cfg!(windows) {
        return windows_shell(None, None, pwsh_in_path(), no_profile());
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| Path::new(s).is_absolute() && Path::new(s).is_file())
        .unwrap_or_else(|| "/bin/sh".into());
    vec![shell, "-l".into()]
}

/// `pwsh.exe` (PowerShell 7) dans une entrée absolue du `PATH` du démon, comme le pty-host le
/// chercherait.
fn pwsh_in_path() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|d| d.is_absolute() && d.join("pwsh.exe").is_file())
    })
}

/// `NYRIS_SHELL_NO_PROFILE` posé (tests : `.cargo/config.toml`) : PowerShell sans le profil de
/// l'utilisateur.
fn no_profile() -> bool {
    std::env::var_os("NYRIS_SHELL_NO_PROFILE").is_some_and(|v| !v.is_empty())
}

/// Shell Windows de `terminal.windows_shell` : `"cmd"` (`cmd.exe`), `"wsl"` (`wsl.exe`, et
/// `-d <distro>` si `terminal.wsl_distro` est réglé), sinon PowerShell (`"powershell"`, le défaut) :
/// `pwsh.exe` (7) s'il est là, sinon `powershell.exe` (Windows PowerShell 5), dans l'ordre d'Orca
/// (`src/main/providers/shell-launch/windows/powershell-executable.ts`, Copyright (c) 2026 Lovecast
/// Inc., MIT ; ses autres sources, dossiers d'installation et App Paths, ne sont pas reprises),
/// `-NoProfile` si `no_profile`.
fn windows_shell(
    choice: Option<&str>,
    distro: Option<&str>,
    pwsh: bool,
    no_profile: bool,
) -> Vec<String> {
    match choice {
        Some("cmd") => vec!["cmd.exe".into()],
        Some("wsl") => {
            let mut argv = vec!["wsl.exe".to_owned()];
            if let Some(distro) = distro.filter(|d| !d.is_empty()) {
                argv.extend(["-d".into(), distro.into()]);
            }
            argv
        }
        _ => {
            let shell = if pwsh { "pwsh.exe" } else { "powershell.exe" };
            let mut argv = vec![shell.to_owned()];
            if no_profile {
                argv.push("-NoProfile".into());
            }
            argv
        }
    }
}

/// Shell par défaut d'un terminal créé maintenant.
struct Chosen {
    argv: Vec<String>,
    /// Arguments de `terminal.shell_args` : l'intégration qui réécrit l'argv (bash, PowerShell)
    /// s'abstient.
    user_args: bool,
    /// Shell réglé (`terminal.shell`, sinon `terminal.windows_shell`) mais introuvable.
    missing: Option<String>,
    /// Autres lignes de l'avis (script que le pty-host ne lance pas, réglage invalide ignoré).
    notes: Vec<String>,
}

/// `terminal.shell` (nom cherché dans le `PATH` de `env`, l'environnement du terminal, ou chemin
/// absolu), passé par son chemin résolu, suivi de `terminal.shell_args` (tableau de chaînes), sinon de
/// `-l` (Unix, shell de connexion comme le défaut). Absent ou introuvable : `default_shell` ; sous
/// Windows (`windows`, paramètre pour que les tests couvrent la branche partout),
/// `terminal.windows_shell`, et PowerShell si ce choix est introuvable ; un script `.cmd`/`.bat` réglé
/// devant un pty-host qui ne les lance pas (`batch_ok` faux) : le même repli, avec un avis. Réglages
/// lus une fois ; ceux qui sont invalides sont nommés dans l'avis (`invalid_note`).
fn choose(settings: &Path, env: &[String], windows: bool, batch_ok: bool) -> Chosen {
    let terminal = terminal_settings(settings).unwrap_or_default();
    let mut chosen = pick(&terminal, env, windows, batch_ok);
    chosen.notes.extend(invalid_note(&terminal, windows));
    chosen
}

/// Clés de `terminal` lues par le démon seul (l'app ne les connaît pas, aucun toast) et réglées à
/// une valeur qu'il ignore : une ligne d'avis qui les nomme. `null` vaut absent.
// ponytail: avis dans chaque terminal créé tant que le réglage reste faux ; la validation à la
// saisie vient avec la fenêtre de réglages (J14).
fn invalid_note(
    terminal: &serde_json::Map<String, serde_json::Value>,
    windows: bool,
) -> Option<String> {
    use serde_json::Value;
    let bad = |key: &str, ok: fn(&Value) -> bool| {
        terminal.get(key).is_some_and(|v| !v.is_null() && !ok(v))
    };
    let mut keys = Vec::new();
    if windows
        && bad("windows_shell", |v| {
            matches!(v.as_str(), Some("" | "powershell" | "cmd" | "wsl"))
        })
    {
        keys.push("`terminal.windows_shell`");
    }
    if bad("shell_args", |v| {
        v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
    }) {
        keys.push("`terminal.shell_args`");
    }
    if bad("max_terminals", Value::is_number) {
        keys.push("`terminal.max_terminals`");
    }
    (!keys.is_empty()).then(|| format!("réglage invalide, ignoré : {}", keys.join(", ")))
}

/// Script `.cmd`/`.bat`, comme le pty-host le juge (`is_windows_batch_file` : Win32 ignore les
/// espaces et points finaux).
fn is_batch(path: &Path) -> bool {
    let name = path.to_string_lossy();
    let name = name
        .trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '.')
        .to_ascii_lowercase();
    name.ends_with(".cmd") || name.ends_with(".bat")
}

/// Script `.cmd`/`.bat` demandé en `argv` à un pty-host d'avant `pty.batch.v1`, qui ne sait pas le lancer
/// (chemin mal cité) : refusé. `windows` : paramètre pour les tests.
pub(super) fn refuse_batch(
    argv: &[String],
    windows: bool,
    batch_ok: bool,
) -> Result<(), v1::Error> {
    let batch = argv.first().is_some_and(|file| is_batch(Path::new(file)));
    if !windows || batch_ok || !batch {
        return Ok(());
    }
    Err(super::error(
        "unsupported",
        "the running pty-host is too old to run .cmd/.bat scripts; close its terminals to replace it",
    ))
}

fn pick(
    terminal: &serde_json::Map<String, serde_json::Value>,
    env: &[String],
    windows: bool,
    batch_ok: bool,
) -> Chosen {
    let text = |key: &str| {
        terminal
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
    };
    let (path, pathext) = (env_var(env, "PATH"), env_var(env, "PATHEXT"));
    let found = |name: &str| find_executable(name, path, pathext);
    let fallback = |mut missing: Option<String>| {
        let argv = if windows {
            // `pwsh.exe` cherché dans le `PATH` du terminal, comme le pty-host le lancera.
            let pwsh = found("pwsh.exe").is_some();
            let powershell = windows_shell(None, None, pwsh, no_profile());
            let argv = windows_shell(
                text("windows_shell"),
                text("wsl_distro"),
                pwsh,
                no_profile(),
            );
            // PowerShell, le défaut, n'a pas de repli.
            if argv != powershell && found(&argv[0]).is_none() {
                missing.get_or_insert_with(|| argv[0].clone());
                powershell
            } else {
                argv
            }
        } else {
            default_shell()
        };
        Chosen {
            argv,
            user_args: false,
            missing,
            notes: Vec::new(),
        }
    };
    let args = terminal.get("shell_args");
    let Some(name) = text("shell") else {
        if args.is_some() {
            tracing::warn!("terminal.shell_args ignoré : terminal.shell n'est pas réglé");
        }
        return fallback(None);
    };
    let Some(exe) = found(name) else {
        return fallback(Some(name.to_owned()));
    };
    if windows && !batch_ok && is_batch(&exe) {
        let mut chosen = fallback(None);
        chosen.notes.push(format!(
            "shell `{name}` non lancé : le pty-host en cours, plus ancien, ne lance pas les scripts \
             .cmd / .bat (il sera remplacé quand il n'aura plus de terminal) ; shell par défaut lancé"
        ));
        return chosen;
    }
    let args: Option<Vec<String>> = match args {
        Some(serde_json::Value::Array(args)) => {
            args.iter().map(|a| a.as_str().map(str::to_owned)).collect()
        }
        _ => None,
    };
    if args.is_none() && terminal.get("shell_args").is_some() {
        tracing::warn!("terminal.shell_args ignoré : tableau de chaînes attendu");
    }
    let user_args = args.is_some();
    let args = args.unwrap_or_else(|| if windows { vec![] } else { vec!["-l".into()] });
    let argv = std::iter::once(exe.to_string_lossy().into_owned())
        .chain(args)
        .collect();
    Chosen {
        argv,
        user_args,
        missing: None,
        notes: Vec::new(),
    }
}

/// Dernière valeur de `key` dans `env` (« clé=valeur » ; clé sans casse sous Windows).
fn env_var<'a>(env: &'a [String], key: &str) -> Option<&'a str> {
    env.iter().rev().find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        let same = if cfg!(windows) {
            k.eq_ignore_ascii_case(key)
        } else {
            k == key
        };
        same.then_some(v)
    })
}

/// `name` comme le pty-host le trouverait : chemin absolu, ou nom simple cherché dans les entrées
/// absolues de `path` ; sous Windows, sans extension, avec celles de `pathext`. Jamais le dossier
/// courant, une entrée relative de `PATH` ni un nom relatif à séparateur.
pub(crate) fn find_executable(
    name: &str,
    path: Option<&str>,
    pathext: Option<&str>,
) -> Option<PathBuf> {
    let exts = if cfg!(windows) {
        pathext_list(pathext)
    } else {
        Vec::new()
    };
    let find = |base: PathBuf| {
        if (exts.is_empty() || base.extension().is_some()) && base.is_file() {
            return Some(base);
        }
        exts.iter()
            .map(|ext| {
                let mut with_ext = base.clone().into_os_string();
                with_ext.push(ext);
                PathBuf::from(with_ext)
            })
            .find(|p| p.is_file())
    };
    if Path::new(name).is_absolute() {
        return find(name.into());
    }
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    std::env::split_paths(path?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| find(dir.join(name)))
}

/// Extensions bien formées de `pathext`, sinon `.COM;.EXE;.BAT;.CMD`, comme le pty-host
/// (`sanitize_pathext_entries`).
// ponytail: copie de la résolution du pty-host (binaire à part) ; la déplacer dans `nyris-runtime`
// si une troisième copie apparaît.
pub(crate) fn pathext_list(pathext: Option<&str>) -> Vec<&str> {
    let exts: Vec<&str> = pathext
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|e| e.len() >= 2 && e.starts_with('.'))
        .collect();
    if exts.is_empty() {
        return vec![".COM", ".EXE", ".BAT", ".CMD"];
    }
    exts
}

/// Ligne écrite dans le flux d'un terminal dont le shell réglé (`terminal.shell` ou
/// `terminal.windows_shell`) est introuvable. Le nom vient des
/// réglages : ses caractères de contrôle (séquences d'échappement) deviennent `?`.
pub(crate) fn missing_notice(name: &str) -> String {
    notice_line(&format!(
        "shell `{name}` introuvable, shell par défaut lancé"
    ))
}

/// Ligne d'avis atténuée ; ses caractères de contrôle (venus des réglages) deviennent `?`.
fn notice_line(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    format!("\x1b[2m{text}\x1b[0m\r\n")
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
            let mut sysctl = std::process::Command::new("/usr/sbin/sysctl");
            crate::agents::token::scrub_nyris_env(&mut sysctl);
            let out = sysctl.args(["-n", "kern.tty.ptmx_max"]).output().ok()?;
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
    terminal_settings(settings)?.remove(key)
}

fn terminal_settings(settings: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    settings_object(settings, "terminal")
}

/// Objet `key` de `settings.json`, lu en une fois.
pub(crate) fn settings_object(
    settings: &Path,
    key: &str,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let text = std::fs::read_to_string(settings).ok()?;
    // Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    match value.get_mut(key)?.take() {
        serde_json::Value::Object(map) => Some(map),
        _ => None,
    }
}

/// Commande et environnement complet d'un terminal, et l'avis à écrire dans son flux si le shell réglé
/// est introuvable. `argv` vide : shell par défaut (`chosen_shell`, réglages de `settings` lus
/// maintenant), enveloppé par `integration` si elle est donnée. L'environnement part de celui du shell
/// de connexion (`login_env`, une fois résolu ; celui du démon, qui porte celui de son premier client,
/// tant qu'il ne l'est pas ou s'il a échoué), puis `env` de la requête ; le pty-host garde la dernière
/// valeur de chaque clé.
pub(crate) fn command(
    argv: Vec<String>,
    env: Vec<String>,
    login_env: Option<&[(String, String)]>,
    integration: Option<&Integration>,
    settings: &Path,
    batch_ok: bool,
) -> (Vec<String>, Vec<String>, Option<String>) {
    let base: Vec<String> = match login_env {
        Some(login_env) => login_env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
        None => std::env::vars_os()
            .filter_map(|(k, v)| Some(format!("{}={}", k.to_str()?, v.to_str()?)))
            .collect(),
    };
    // Identité d'un terminal Nyris héritée (démon lancé depuis l'un d'eux) : jamais transmise, le
    // terminal reçoit la sienne en dernier (`agents::token::terminal_env`).
    let mut env: Vec<String> = base
        .into_iter()
        .filter(|kv| !crate::agents::token::is_identity(kv))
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
    if !argv.is_empty() {
        return (argv, env, None);
    }
    // Le shell réglé compte comme shell par défaut : il reçoit l'intégration.
    let chosen = choose(settings, &env, cfg!(windows), batch_ok);
    let argv = match integration {
        Some(integration) => integration.apply(chosen.argv, &mut env, chosen.user_args),
        None => chosen.argv,
    };
    let notice: String = chosen
        .missing
        .as_deref()
        .map(missing_notice)
        .into_iter()
        .chain(chosen.notes.iter().map(|n| notice_line(n)))
        .collect();
    (argv, env, (!notice.is_empty()).then_some(notice))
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

    /// Enveloppe le shell par défaut `argv` selon son nom ; un shell inconnu (`sh`, `cmd`, `wsl`…)
    /// reste tel quel. `user_args` (`terminal.shell_args`) : bash et PowerShell, dont l'argv serait
    /// réécrit, restent tels quels aussi. bash veut ses options longues avant les courtes
    /// (`bash --rcfile f -i --noprofile` : « invalid option », le terminal meurt), ignore `--rcfile`
    /// en shell de connexion, et prend un argument non option pour un script ; PowerShell veut
    /// `-Command` en dernier et le confondrait avec un `-c` ou un `-File` de l'utilisateur. zsh et
    /// fish ne touchent qu'à l'environnement : intégrés quels que soient les arguments.
    fn apply(&self, argv: Vec<String>, env: &mut Vec<String>, user_args: bool) -> Vec<String> {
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
            "bash" if !user_args => {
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
            "pwsh" | "powershell" if !user_args => {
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

    #[test]
    fn old_host_refuses_batch_argv() {
        let refused = |argv: &[&str], windows, batch_ok| {
            let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
            refuse_batch(&argv, windows, batch_ok).is_err()
        };
        let runner = [r"C:\a & b\nyris\setup-runner.CMD"];
        assert!(refused(&runner, true, false));
        assert!(!refused(&runner, true, true) && !refused(&runner, false, false));
        assert!(!refused(&["bash", "x.cmd"], true, false) && !refused(&[], true, false));
    }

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
        integration.apply(vec!["/usr/bin/fish".into()], &mut env, false);
        let ours = integration.path("fish");
        assert_eq!(
            lookup(&env, "XDG_DATA_DIRS"),
            Some(format!("{ours}:/a:/b").as_str())
        );
    }

    /// `settings.json` de `dir` avec l'objet `terminal` donné.
    fn settings_with(dir: &Path, terminal: serde_json::Value) -> PathBuf {
        let path = dir.join("settings.json");
        let text = serde_json::json!({ "terminal": terminal }).to_string();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Exécutable factice `name` dans `dir` (`.EXE` sous Windows : trouvé par le `PATHEXT` par
    /// défaut, en capitales, et rendu sous cette graphie).
    fn fake_exe(dir: &Path, name: &str) -> String {
        std::fs::create_dir_all(dir).unwrap();
        let file = if cfg!(windows) {
            format!("{name}.EXE")
        } else {
            name.to_owned()
        };
        let path = dir.join(file);
        std::fs::write(&path, b"").unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Shell réglé pour `env`, sur cet OS, devant un pty-host qui lance les scripts.
    fn chosen_shell(settings: &Path, env: &[String]) -> Chosen {
        choose(settings, env, cfg!(windows), true)
    }

    /// Shell par défaut sans aucun réglage, pour l'environnement `env`.
    fn unset(env: &[String]) -> Vec<String> {
        choose(
            Path::new("/nyris/absent/settings.json"),
            env,
            cfg!(windows),
            true,
        )
        .argv
    }

    fn path_env(dir: &Path) -> Vec<String> {
        vec![format!("PATH={}", dir.display())]
    }

    /// Arguments du shell réglé sans `terminal.shell_args` : shell de connexion comme le défaut.
    fn login_args() -> Vec<String> {
        if cfg!(windows) {
            vec![]
        } else {
            vec!["-l".into()]
        }
    }

    /// `terminal.shell`, nom cherché dans le `PATH` de l'environnement du terminal ou chemin absolu,
    /// remplace le shell par défaut ; absent, vide ou invalide, le défaut reste. Jamais un nom
    /// relatif à séparateur ni une entrée relative de `PATH`.
    #[test]
    fn shell_setting_overrides_default() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let exe = fake_exe(&bin, "monshell");
        let mut want = vec![exe.clone()];
        want.extend(login_args());

        let settings = settings_with(dir.path(), serde_json::json!({ "shell": "monshell" }));
        let chosen = chosen_shell(&settings, &path_env(&bin));
        assert_eq!(chosen.argv, want);
        assert!(!chosen.user_args && chosen.missing.is_none());

        let settings = settings_with(dir.path(), serde_json::json!({ "shell": exe }));
        assert_eq!(chosen_shell(&settings, &[]).argv, want);

        for terminal in [
            serde_json::json!({}),
            serde_json::json!({ "shell": "" }),
            serde_json::json!({ "shell": 7 }),
        ] {
            let settings = settings_with(dir.path(), terminal.clone());
            let chosen = chosen_shell(&settings, &path_env(&bin));
            assert_eq!(chosen.argv, unset(&path_env(&bin)), "{terminal}");
            assert!(chosen.missing.is_none(), "{terminal}");
        }

        let settings = settings_with(dir.path(), serde_json::json!({ "shell": "bin/monshell" }));
        let relative = vec![format!("PATH={}", dir.path().display())];
        assert!(chosen_shell(&settings, &relative).missing.is_some());
        let settings = settings_with(dir.path(), serde_json::json!({ "shell": "monshell" }));
        assert!(
            chosen_shell(&settings, &["PATH=bin".into()])
                .missing
                .is_some()
        );
    }

    /// `terminal.shell_args` remplace les arguments par défaut (tableau de chaînes, même vide) ;
    /// invalide, il est ignoré. Le shell réglé compte comme shell par défaut pour l'intégration, mais
    /// bash et PowerShell, dont elle réécrit l'argv, partent sans elle quand l'utilisateur donne ses
    /// arguments.
    #[test]
    fn shell_args_passed() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let exe = fake_exe(&bin, "monshell");
        let env = path_env(&bin);
        let with_args = |args: serde_json::Value| {
            let terminal = serde_json::json!({ "shell": "monshell", "shell_args": args });
            chosen_shell(&settings_with(dir.path(), terminal), &env)
        };
        let chosen = with_args(serde_json::json!(["-c", "echo salut"]));
        assert_eq!(chosen.argv, [exe.as_str(), "-c", "echo salut"]);
        assert!(chosen.user_args);
        let chosen = with_args(serde_json::json!([]));
        assert_eq!(chosen.argv, [exe.as_str()]);
        assert!(chosen.user_args);
        for invalid in [serde_json::json!(["-c", 1]), serde_json::json!("-c")] {
            let chosen = with_args(invalid.clone());
            let mut want = vec![exe.clone()];
            want.extend(login_args());
            assert_eq!(chosen.argv, want, "{invalid}");
            assert!(!chosen.user_args, "{invalid}");
        }

        let integration = Integration::install(&dir.path().join("integration")).unwrap();
        let bash = fake_exe(&bin, "bash");
        let login = [("PATH".to_owned(), bin.to_string_lossy().into_owned())];
        let run = |terminal: serde_json::Value, argv: Vec<String>| {
            let settings = settings_with(dir.path(), terminal);
            command(
                argv,
                vec![],
                Some(&login),
                Some(&integration),
                &settings,
                true,
            )
        };
        let (argv, _, notice) = run(serde_json::json!({ "shell": "bash" }), vec![]);
        assert_eq!(argv[0], bash);
        assert!(argv.iter().any(|a| a == "--rcfile"), "{argv:?}");
        assert!(notice.is_none());
        let terminal =
            serde_json::json!({ "shell": "bash", "shell_args": ["--noprofile", "-O", "extglob"] });
        let (argv, _, _) = run(terminal, vec![]);
        assert_eq!(argv, [bash.as_str(), "--noprofile", "-O", "extglob"]);
        // Commande de la requête : ni réglage ni intégration.
        let terminal = serde_json::json!({ "shell": "absent-de-nyris" });
        let (argv, _, notice) = run(terminal, vec!["sh".into()]);
        assert_eq!(argv, ["sh"]);
        assert!(notice.is_none());
    }

    /// `terminal.windows_shell` : PowerShell par défaut (7 s'il est là, sinon 5), `cmd`, ou `wsl`
    /// avec `-d <terminal.wsl_distro>` s'il est réglé.
    #[test]
    fn windows_shell_choice_builds_argv() {
        assert_eq!(windows_shell(None, None, true, false), ["pwsh.exe"]);
        assert_eq!(windows_shell(None, None, false, false), ["powershell.exe"]);
        assert_eq!(
            windows_shell(Some("powershell"), None, false, true),
            ["powershell.exe", "-NoProfile"]
        );
        assert_eq!(
            windows_shell(Some("inconnu"), None, true, false),
            ["pwsh.exe"]
        );
        assert_eq!(
            windows_shell(Some("cmd"), Some("Ubuntu"), true, true),
            ["cmd.exe"]
        );
        assert_eq!(windows_shell(Some("wsl"), None, true, true), ["wsl.exe"]);
        assert_eq!(
            windows_shell(Some("wsl"), Some(""), true, true),
            ["wsl.exe"]
        );
        assert_eq!(
            windows_shell(Some("wsl"), Some("Ubuntu-24.04"), true, true),
            ["wsl.exe", "-d", "Ubuntu-24.04"]
        );
    }

    /// Choix Windows introuvable (`wsl.exe` absent, `cmd.exe` absent) : PowerShell, le défaut, et
    /// l'avis ; présent, il est lancé. Le `PATH` est celui du terminal, comme pour `pwsh.exe`. La
    /// branche Windows de `choose` tourne sur toutes les plateformes.
    #[test]
    fn missing_windows_shell_falls_back_with_notice() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("pwsh.exe"), b"").unwrap();
        let env = path_env(&bin);
        let powershell = windows_shell(None, None, true, no_profile());
        let with = |terminal: serde_json::Value| {
            choose(&settings_with(dir.path(), terminal), &env, true, true)
        };

        for (choice, exe) in [("wsl", "wsl.exe"), ("cmd", "cmd.exe")] {
            let chosen =
                with(serde_json::json!({ "windows_shell": choice, "wsl_distro": "Debian" }));
            assert_eq!(chosen.argv, powershell, "{choice}");
            assert_eq!(chosen.missing.as_deref(), Some(exe), "{choice}");
        }
        std::fs::write(bin.join("wsl.exe"), b"").unwrap();
        let chosen = with(serde_json::json!({ "windows_shell": "wsl", "wsl_distro": "Debian" }));
        assert_eq!(chosen.argv, ["wsl.exe", "-d", "Debian"]);
        assert!(chosen.missing.is_none());
        // PowerShell lui-même n'a pas de repli : jamais d'avis.
        let chosen = with(serde_json::json!({ "windows_shell": "powershell" }));
        assert_eq!(chosen.argv, powershell);
        assert!(chosen.missing.is_none());
        let chosen = choose(
            &settings_with(dir.path(), serde_json::json!({})),
            &[],
            true,
            true,
        );
        assert_eq!(chosen.argv, windows_shell(None, None, false, no_profile()));
        assert!(chosen.missing.is_none());
        // `terminal.shell` introuvable puis choix introuvable : l'avis nomme le shell réglé.
        let chosen =
            with(serde_json::json!({ "shell": "absent-de-nyris", "windows_shell": "cmd" }));
        assert_eq!(chosen.argv, powershell);
        assert_eq!(chosen.missing.as_deref(), Some("absent-de-nyris"));
    }

    /// `terminal.shell` en script `.cmd` sous Windows : lancé devant un pty-host qui annonce
    /// `pty.batch.v1` ; devant un plus ancien, shell par défaut et un avis qui le nomme, jamais un
    /// `spawn_failed`. Hors Windows, aucun hôte n'annonce la capacité et rien n'est barré. La branche
    /// Windows de `choose` tourne sur toutes les plateformes.
    #[test]
    fn batch_shell_needs_capable_host() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("pwsh.exe"), b"").unwrap();
        let script = bin.join("outil.cmd");
        std::fs::write(&script, b"").unwrap();
        let script = script.to_string_lossy().into_owned();
        let env = path_env(&bin);
        let settings = settings_with(dir.path(), serde_json::json!({ "shell": "outil.cmd" }));

        let chosen = choose(&settings, &env, true, true);
        assert_eq!(chosen.argv, [script.as_str()]);
        assert!(chosen.notes.is_empty(), "{:?}", chosen.notes);

        let chosen = choose(&settings, &env, true, false);
        assert_eq!(chosen.argv, windows_shell(None, None, true, no_profile()));
        assert!(chosen.missing.is_none());
        assert!(!chosen.user_args);
        assert_eq!(chosen.notes.len(), 1, "{:?}", chosen.notes);
        assert!(
            chosen.notes[0].contains("`outil.cmd`"),
            "{:?}",
            chosen.notes
        );

        let chosen = choose(&settings, &env, false, false);
        assert_eq!(chosen.argv[0], script);
        assert!(chosen.notes.is_empty(), "{:?}", chosen.notes);
    }

    /// Réglage lu par le démon seul, réglé mais invalide (mauvais type, choix inconnu) : ignoré
    /// comme avant, et nommé dans l'avis du terminal (l'app ne connaît pas ces clés). `null` vaut
    /// absent. `windows_shell` n'est jugé que sous Windows, où il sert.
    #[test]
    fn invalid_settings_named_in_notice() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fake_exe(&bin, "monshell");
        let env = path_env(&bin);
        let with = |terminal: serde_json::Value, windows: bool| {
            choose(&settings_with(dir.path(), terminal), &env, windows, true)
        };
        for (terminal, key, windows) in [
            (
                serde_json::json!({ "windows_shell": "fish" }),
                "windows_shell",
                true,
            ),
            (
                serde_json::json!({ "windows_shell": 1 }),
                "windows_shell",
                true,
            ),
            (
                serde_json::json!({ "shell_args": "-l" }),
                "shell_args",
                false,
            ),
            (
                serde_json::json!({ "shell": "monshell", "shell_args": ["-c", 1] }),
                "shell_args",
                false,
            ),
            (
                serde_json::json!({ "max_terminals": "8" }),
                "max_terminals",
                false,
            ),
        ] {
            let chosen = with(terminal.clone(), windows);
            assert_eq!(chosen.notes.len(), 1, "{terminal} : {:?}", chosen.notes);
            assert!(
                chosen.notes[0].contains(&format!("`terminal.{key}`")),
                "{terminal} : {:?}",
                chosen.notes
            );
        }
        for (terminal, windows) in [
            (serde_json::json!({ "windows_shell": "cmd" }), true),
            (serde_json::json!({ "windows_shell": "wsl" }), true),
            (serde_json::json!({ "windows_shell": "powershell" }), true),
            (serde_json::json!({ "windows_shell": "" }), true),
            (serde_json::json!({ "windows_shell": "fish" }), false),
            (
                serde_json::json!({ "shell_args": null, "max_terminals": null }),
                false,
            ),
            (serde_json::json!({ "max_terminals": 2.5 }), false),
            (
                serde_json::json!({ "shell": "monshell", "shell_args": [] }),
                false,
            ),
            (serde_json::json!({ "shell": 7 }), false),
        ] {
            let chosen = with(terminal.clone(), windows);
            assert!(chosen.notes.is_empty(), "{terminal} : {:?}", chosen.notes);
        }
        // L'avis du terminal : une ligne atténuée de plus, après celle du shell introuvable.
        let terminal = serde_json::json!({ "shell": "absent-de-nyris", "max_terminals": "8" });
        let settings = settings_with(dir.path(), terminal);
        let (_, _, notice) = command(vec![], vec![], Some(&[]), None, &settings, true);
        let notice = notice.unwrap();
        assert!(
            notice.starts_with(&missing_notice("absent-de-nyris")),
            "{notice:?}"
        );
        assert!(notice.contains("`terminal.max_terminals`"), "{notice:?}");
        assert_eq!(notice.matches("\r\n").count(), 2, "{notice:?}");
    }

    /// Extensions de `PATHEXT` bien formées, sinon celles par défaut, comme le pty-host
    /// (`sanitize_pathext_entries`).
    #[test]
    fn pathext_defaults_when_empty() {
        let default = [".COM", ".EXE", ".BAT", ".CMD"];
        assert_eq!(pathext_list(None), default);
        assert_eq!(pathext_list(Some(";; .;BAT")), default);
        assert_eq!(pathext_list(Some(".exe; .Cmd ;")), [".exe", ".Cmd"]);
    }

    /// `terminal.shell` introuvable : shell par défaut, et l'avis à écrire dans le flux. Le nom vient
    /// des réglages : ses caractères de contrôle n'atteignent jamais l'émulateur.
    #[test]
    fn missing_shell_falls_back_with_notice() {
        let dir = tempfile::tempdir().unwrap();
        let terminal = serde_json::json!({ "shell": "absent-de-nyris", "shell_args": ["-x"] });
        let settings = settings_with(dir.path(), terminal);
        let chosen = chosen_shell(&settings, &path_env(dir.path()));
        assert_eq!(chosen.argv, unset(&path_env(dir.path())));
        assert!(!chosen.user_args);
        assert_eq!(chosen.missing.as_deref(), Some("absent-de-nyris"));
        let (argv, _, notice) = command(vec![], vec![], Some(&[]), None, &settings, true);
        assert_eq!(argv, unset(&[]));
        assert_eq!(
            notice.as_deref(),
            Some("\x1b[2mshell `absent-de-nyris` introuvable, shell par défaut lancé\x1b[0m\r\n")
        );
        assert_eq!(
            missing_notice("a\x1b]0;x\x07b\nc"),
            "\x1b[2mshell `a?]0;x?b?c` introuvable, shell par défaut lancé\x1b[0m\r\n"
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
