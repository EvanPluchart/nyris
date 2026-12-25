//! Configuration exécutable d'un emplacement (spec J5 §5.2) : ce qu'un `.git` venu d'ailleurs ferait lancer
//! à git, et comment le neutraliser tant que l'emplacement n'est pas approuvé. Rien d'Orca : Orca n'a pas ce
//! garde-fou (il vide seulement `core.fsmonitor` de ses lectures d'arrière-plan) ; garde-fou de Nyris.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::admission::Queue;
use super::exec::{GitCmd, Kind, SSH_COMMAND};
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT};
use sha2::{Digest, Sha256};

/// Une ligne de `git config --list --show-origin --show-scope -z`. `scope` : `system`, `global`, `local`,
/// `worktree`, `command`, ou `submodule` (configuration d'un sous-module, relevée à part). Section et nom
/// de `key` en minuscules (git les rend ainsi), sous-section telle quelle.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConfigEntry {
    pub scope: String,
    pub origin: String,
    pub key: String,
    pub value: String,
}

/// `scope\0origin\0key\nvalue\0`… (une clé sans `=` n'a pas de `\n`). `None` : sortie qui n'a pas
/// exactement cette forme, ou clé ou valeur hors UTF-8 ; le relevé est alors refusé, jamais lu à moitié ni
/// réécrit (`hook."\xff".command` lu `lossy` échapperait à la neutralisation). `origin`, pour l'affichage
/// seul, est lu `lossy`.
pub(crate) fn parse_config_list(z: &[u8]) -> Option<Vec<ConfigEntry>> {
    if z.is_empty() {
        return Some(Vec::new());
    }
    let fields: Vec<&[u8]> = z.strip_suffix(b"\0")?.split(|&b| b == 0).collect();
    if !fields.len().is_multiple_of(3) {
        return None;
    }
    let strict = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
    fields
        .chunks(3)
        .map(|f| {
            let scope = std::str::from_utf8(f[0]).ok()?;
            matches!(
                scope,
                "system" | "global" | "local" | "worktree" | "command"
            )
            .then_some(())?;
            let (key, value) = match f[2].iter().position(|&b| b == b'\n') {
                Some(i) => (&f[2][..i], &f[2][i + 1..]),
                None => (f[2], &b""[..]),
            };
            (!key.is_empty()).then_some(())?;
            Some(ConfigEntry {
                scope: scope.to_owned(),
                origin: String::from_utf8_lossy(f[1]).into_owned(),
                key: strict(key)?,
                value: strict(value)?,
            })
        })
        .collect()
}

/// `(section, sous-section, nom)` de `key`, section et nom en minuscules. La sous-section peut contenir des
/// points (`credential.https://h.com.helper`) : le nom est après le dernier.
fn parts(key: &str) -> (String, Option<&str>, String) {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let (sub, name) = match rest.rsplit_once('.') {
        Some((sub, name)) => (Some(sub), name),
        None => (None, rest),
    };
    (section.to_ascii_lowercase(), sub, name.to_ascii_lowercase())
}

/// Booléen pour git (`core.fsmonitor` vaut alors le démon intégré, sinon une commande). Prudent : un
/// entier à suffixe (`1k`), booléen pour git, est pris pour une commande, ce qui ne fait que la couper.
fn is_bool(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    matches!(
        v.as_str(),
        "" | "true" | "false" | "yes" | "no" | "on" | "off"
    ) || v.parse::<i64>().is_ok()
}

/// Ce que `git lfs install --local` pose (`git-lfs clean -- %f`, `git-lfs filter-process`…). Un filtre
/// passe par le shell : `git-lfs x; autre` lancerait `autre`, d'où les seuls caractères permis.
fn plain_lfs(value: &str) -> bool {
    value.starts_with("git-lfs ")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -%_".contains(&b))
}

/// La clé lance une commande (spec §5.2, liste de lecture puis d'écriture et de réseau).
pub(crate) fn is_executable(key: &str, value: &str) -> bool {
    let (section, sub, name) = parts(key);
    match (section.as_str(), sub, name.as_str()) {
        ("core", None, "fsmonitor") => !is_bool(value),
        ("filter", Some(driver), "clean" | "smudge" | "process") => {
            !(driver.eq_ignore_ascii_case("lfs") && plain_lfs(value))
        }
        ("diff", Some(_), "textconv" | "command")
        | ("diff", None, "external")
        | (
            "core",
            None,
            "alternaterefscommand" | "sshcommand" | "gitproxy" | "askpass" | "editor",
        )
        | ("credential", _, "helper")
        | ("gpg", _, "program")
        // Hors de la liste de la spec, même famille que `gpg.<f>.program` : lancé par un commit signé.
        | ("gpg", Some(_), "defaultkeycommand")
        | ("sequence", None, "editor")
        | ("merge", Some(_), "driver")
        | ("remote", Some(_), "uploadpack" | "receivepack")
        // Hors de la liste de la spec (revue de sécurité) : crochets par configuration (git 2.46 et plus),
        // commande lue par `gc` et `repack`.
        | ("hook", Some(_), "command")
        | ("gc", None, "recentobjectshook") => true,
        ("submodule", Some(_), "update") => value.starts_with('!'),
        _ => false,
    }
}

/// Derniers mots d'un nom de clé qui lance probablement une commande.
const COMMAND_SUFFIXES: [&str; 6] = ["command", "cmd", "hook", "program", "helper", "driver"];

/// Clé locale qui a l'air de lancer une commande sans être dans `is_executable` ni connue sans danger :
/// Nyris ne sait pas la neutraliser, et refuse tout git d'un emplacement non approuvé qui la porte.
pub(crate) fn is_unknown_command(key: &str, value: &str) -> bool {
    let (section, _, name) = parts(key);
    // Lu seulement en configuration protégée (spec §5.2), jamais en portée locale.
    let safe = section == "uploadpack" && name == "packobjectshook";
    !safe && !is_executable(key, value) && COMMAND_SUFFIXES.iter().any(|s| name.ends_with(s))
}

/// Relevé d'un emplacement.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Classified {
    /// Clés exécutables (ou à commande inconnue, `is_unknown_command`) de portée `local`, `worktree`
    /// (inclusions comprises) ou `submodule`.
    pub keys: Vec<ConfigEntry>,
    /// Crochets de `<common>/hooks` (et de chaque sous-module, `modules/<x>/hooks/<nom>`) hors `*.sample`,
    /// puis `core.hooksPath=<v>` de portée locale, worktree ou sous-module : pour l'affichage.
    pub hooks: Vec<String>,
    /// `(crochet, SHA-256 de son contenu)` de chaque fichier de ces dossiers, et de ceux des `core.hooksPath`
    /// non de confiance résolus : un crochet ajouté ou changé redemande l'approbation.
    pub hook_files: Vec<(String, String)>,
    /// Clés exécutables de confiance (`system`, `global`, et `command` : l'environnement du démon), dans
    /// l'ordre de git.
    pub global: Vec<ConfigEntry>,
}

impl Classified {
    /// SHA-256, en hexadécimal, de `keys` (couples triés), `hooks` et `hook_files` (triés), chaque champ
    /// préfixé de sa longueur (u64 grand-boutiste) : aucun contenu ne se fait passer pour deux champs. Ni
    /// l'ordre, ni les clés de confiance n'y entrent.
    pub(crate) fn hash(&self) -> String {
        let mut keys: Vec<[&str; 2]> = self.keys.iter().map(|e| [&*e.key, &*e.value]).collect();
        let mut hooks: Vec<[&str; 1]> = self.hooks.iter().map(|h| [&**h]).collect();
        let mut files: Vec<[&str; 2]> = self.hook_files.iter().map(|(n, d)| [&**n, &**d]).collect();
        keys.sort();
        hooks.sort();
        files.sort();
        let mut buf = Vec::new();
        let mut put = |b: &[u8]| {
            buf.extend((b.len() as u64).to_be_bytes());
            buf.extend(b);
        };
        let sections: [(&str, Vec<&[&str]>); 3] = [
            ("keys", keys.iter().map(|k| &k[..]).collect()),
            ("hooks", hooks.iter().map(|h| &h[..]).collect()),
            ("hook_files", files.iter().map(|f| &f[..]).collect()),
        ];
        for (name, rows) in sections {
            put(name.as_bytes());
            put(rows.len().to_string().as_bytes());
            for field in rows.into_iter().flatten() {
                put(field.as_bytes());
            }
        }
        hex(&Sha256::digest(&buf))
    }

    /// Première clé que Nyris ne sait pas neutraliser (`is_unknown_command`).
    pub(crate) fn unknown(&self) -> Option<&ConfigEntry> {
        self.keys
            .iter()
            .find(|e| is_unknown_command(&e.key, &e.value))
    }

    /// Rien à approuver : ni clé exécutable, ni crochet.
    pub(crate) fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.hooks.is_empty()
    }
}

/// `git <args>` en lecture dans `cwd` (file `Status`) ; stdout.
async fn read(cwd: &Path, args: Vec<OsString>) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(cwd, Queue::Status, Kind::Read(GIT_TIMEOUT), &[]);
    cmd.args = args;
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

fn unreadable(what: &Path) -> v1::Error {
    err(
        "git_failed",
        format!("unreadable git config list in {}", what.display()),
    )
}

/// Relève la configuration exécutable et les crochets de l'espace `workspace` : `git config --list
/// --show-origin --show-scope -z` dans l'espace, puis la configuration de chaque sous-module
/// (`<common>/modules/**/config`, par `--file`, inclusions suivies).
pub(crate) async fn classify(workspace: &Path) -> Result<Classified, v1::Error> {
    let list = ["config", "--list", "--show-origin", "--show-scope", "-z"];
    let out = read(workspace, list.iter().map(OsString::from).collect()).await?;
    let mut entries = parse_config_list(&out).ok_or_else(|| unreadable(workspace))?;
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = read(workspace, common.iter().map(OsString::from).collect()).await?;
    let common = String::from_utf8(common).map_err(|_| unreadable(workspace))?;
    let common = git::line(common)?;
    let mut c = Classified::default();
    c.add_hooks(&common.join("hooks"), "");
    let mut modules = Vec::new();
    module_dirs(&common.join("modules"), &mut modules);
    for dir in modules {
        let config = dir.join("config");
        let mut args: Vec<OsString> = vec!["config".into(), "--file".into(), config.into()];
        let rest = [
            "--includes",
            "--list",
            "--show-origin",
            "--show-scope",
            "-z",
        ];
        args.extend(rest.iter().map(OsString::from));
        let out = read(workspace, args).await?;
        let mut sub = parse_config_list(&out).ok_or_else(|| unreadable(&dir))?;
        // `--file` rend la portée `command` : ici, la configuration locale d'un sous-module.
        for e in &mut sub {
            e.scope = "submodule".into();
        }
        let rel = dir.strip_prefix(&common).unwrap_or(&dir);
        let rel = rel.to_string_lossy().replace('\\', "/");
        c.add_hooks(&dir.join("hooks"), &format!("{rel}/hooks/"));
        // `core.hooksPath` relatif : depuis l'arbre du sous-module (`core.worktree`, relatif à son dossier git).
        let tree = sub
            .iter()
            .rfind(|e| e.key.eq_ignore_ascii_case("core.worktree"));
        let tree = tree.map_or_else(|| dir.clone(), |e| dir.join(&e.value));
        for e in sub.iter().filter(|e| is_hooks_path(&e.key)) {
            c.add_files(
                &hooks_dir(&e.value, &tree),
                &format!("{rel}:core.hooksPath={}/", e.value),
            );
        }
        entries.extend(sub);
    }
    let mut hooks_paths = Vec::new();
    for e in entries {
        let untrusted = matches!(e.scope.as_str(), "local" | "worktree" | "submodule");
        if untrusted && is_hooks_path(&e.key) {
            if e.scope != "submodule" {
                // Relatif : depuis l'arbre de travail, où git lance les crochets.
                let dir = hooks_dir(&e.value, workspace);
                c.add_files(&dir, &format!("core.hooksPath={}/", e.value));
            }
            hooks_paths.push(format!("core.hooksPath={}", e.value));
        } else if untrusted && is_unknown_command(&e.key, &e.value) {
            c.keys.push(e);
        } else if is_executable(&e.key, &e.value) {
            if untrusted {
                c.keys.push(e);
            } else {
                c.global.push(e);
            }
        }
    }
    c.hooks.extend(hooks_paths);
    Ok(c)
}

impl Classified {
    /// Crochets de `dir` : noms (`hooks`) et contenus (`hook_files`).
    fn add_hooks(&mut self, dir: &Path, prefix: &str) {
        let files = hook_files(dir, prefix);
        self.hooks.extend(files.iter().map(|(n, _)| n.clone()));
        self.hook_files.extend(files);
    }

    /// Contenus seuls (`hook_files`) : le dossier d'un `core.hooksPath`, affiché par sa valeur.
    fn add_files(&mut self, dir: &Path, prefix: &str) {
        self.hook_files.extend(hook_files(dir, prefix));
    }
}

fn is_hooks_path(key: &str) -> bool {
    key.eq_ignore_ascii_case("core.hookspath")
}

/// Dossier d'un `core.hooksPath` : `~/` depuis `HOME`, relatif depuis `base`.
fn hooks_dir(value: &str, base: &Path) -> PathBuf {
    match (value.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => base.join(value),
    }
}

/// `(préfixe + nom, SHA-256 du contenu)` des crochets de `dir` (fichiers hors `*.sample`, liens suivis pour
/// le contenu), triés. Un fichier illisible a l'empreinte `unreadable`.
fn hook_files(dir: &Path, prefix: &str) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().ends_with(".sample"))
        .map(|e| {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            let sum = std::fs::read(e.path())
                .map_or_else(|_| "unreadable".to_owned(), |b| hex(&Sha256::digest(&b)));
            (name, sum)
        })
        .collect();
    files.sort();
    files
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Dossiers git des sous-modules sous `dir` (`<common>/modules`) : un dossier qui a `HEAD` et `config` en
/// est un, et ses propres sous-modules sont sous son `modules/` ; sinon, un nom de sous-module à `/`. Liens
/// jamais suivis.
fn module_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    subdirs.sort();
    for sub in subdirs {
        if sub.join("HEAD").is_file() && sub.join("config").is_file() {
            module_dirs(&sub.join("modules"), out);
            out.push(sub);
        } else {
            module_dirs(&sub, out);
        }
    }
}

/// Ce qu'un git d'un emplacement non approuvé reçoit en plus : `config` (`GitCmd.config`, par
/// `GIT_CONFIG_KEY_<n>`), `env`, et `packs`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Neutral {
    pub config: Vec<(String, String)>,
    pub env: Vec<(String, String)>,
    /// `--upload-pack=git-upload-pack` (fetch, pull, ls-remote) et `--receive-pack=git-receive-pack`
    /// (push) : `-c remote.<n>.uploadpack=` ne passe pas devant la valeur locale (git garde la première).
    pub packs: bool,
}

impl Neutral {
    /// Ajoute `self` à `cmd`, les options de `packs` juste après la sous-commande.
    // ponytail: options de `packs` posées pour fetch, pull, ls-remote et push seulement ; une autre
    // sous-commande réseau (`remote update`, `submodule update`) devra les recevoir à son tour.
    pub(crate) fn apply(&self, cmd: &mut GitCmd) {
        cmd.config.extend(self.config.iter().cloned());
        cmd.env.extend(self.env.iter().cloned());
        let option = match cmd.args.first().and_then(|a| a.to_str()) {
            _ if !self.packs => None,
            Some("fetch" | "pull" | "ls-remote") => Some("--upload-pack=git-upload-pack"),
            Some("push") => Some("--receive-pack=git-receive-pack"),
            _ => None,
        };
        if let Some(option) = option {
            cmd.args.insert(1, option.into());
        }
    }
}

/// Neutralisation d'un emplacement non approuvé (pure), sans casser la configuration de confiance :
/// - toujours : crochets coupés (`core.hooksPath` vers un dossier vide de Nyris), sous-modules jamais
///   parcourus (leur `uploadpack` ne reçoit pas `--upload-pack`), ni `gc --auto` ni maintenance, et `packs` ;
/// - `credential.helper`, `credential.<url>.helper` : un seul `credential.helper=` (il vide la liste pour
///   toute URL), puis chaque aide de confiance, générale ou par URL, dans son ordre. Un
///   `credential.<url>.helper=` vide aussi les aides générales : jamais après elles ;
/// - `core.sshCommand` : `GIT_SSH_COMMAND` à la dernière valeur de confiance, sinon `SSH_COMMAND` ;
/// - `core.gitProxy` : `GIT_PROXY_COMMAND` vide (`-c` ne passe pas devant la valeur locale) ;
/// - `core.fsmonitor` commande : `core.fsmonitor=false` ;
/// - filtre `x` : `clean`, `smudge`, `process` vides, `required=false` ;
/// - `remote.<n>.uploadpack|receivepack` : par `packs` ;
/// - crochet `hook.<n>.command` : `hook.<n>.enabled=false`, commande vide ;
/// - les autres : `<clé>=` (une clé `is_unknown_command` fait refuser l'emplacement, `scm::read_location`).
pub(crate) fn neutralize(c: &Classified) -> Neutral {
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let mut config = vec![
        pair("core.hooksPath", &git::no_hooks_dir().to_string_lossy()),
        pair("submodule.recurse", "false"),
        pair("fetch.recurseSubmodules", "false"),
        pair("push.recurseSubmodules", "no"),
        // Un `gc --auto` ou une maintenance lancés par un fetch liraient la configuration locale
        // (`gc.recentObjectsHook`, tâches de maintenance) hors de toute neutralisation.
        pair("gc.auto", "0"),
        pair("maintenance.auto", "false"),
    ];
    let mut env = Vec::new();
    let kind = |e: &ConfigEntry| {
        let (section, _, name) = parts(&e.key);
        format!("{section}.{name}")
    };
    if c.keys.iter().any(|e| kind(e) == "credential.helper") {
        config.push(pair("credential.helper", ""));
        let trusted = c.global.iter().filter(|e| kind(e) == "credential.helper");
        config.extend(trusted.map(|e| (e.key.clone(), e.value.clone())));
    }
    let add = |config: &mut Vec<(String, String)>, key: String, value: &str| {
        let entry = (key, value.to_owned());
        if !config.contains(&entry) {
            config.push(entry);
        }
    };
    let mut env_once = |var: &str, value: String| {
        if !env.iter().any(|(k, _)| k == var) {
            env.push((var.to_owned(), value));
        }
    };
    for e in &c.keys {
        let (section, sub, name) = parts(&e.key);
        match (section.as_str(), sub, name.as_str()) {
            ("credential", _, "helper") | ("remote", Some(_), "uploadpack" | "receivepack") => {}
            ("core", None, "sshcommand") => {
                let trusted = c.global.iter().rfind(|g| kind(g) == "core.sshcommand");
                let ssh = trusted.map_or_else(|| SSH_COMMAND.to_owned(), |g| g.value.clone());
                env_once("GIT_SSH_COMMAND", ssh);
            }
            ("core", None, "gitproxy") => env_once("GIT_PROXY_COMMAND", String::new()),
            ("core", None, "fsmonitor") => add(&mut config, "core.fsmonitor".into(), "false"),
            ("filter", Some(driver), _) => {
                for (name, value) in [
                    ("clean", ""),
                    ("smudge", ""),
                    ("process", ""),
                    ("required", "false"),
                ] {
                    add(&mut config, format!("filter.{driver}.{name}"), value);
                }
            }
            // `core.hooksPath` ne coupe pas un crochet par configuration (vérifié).
            ("hook", Some(hook), _) => {
                add(&mut config, format!("hook.{hook}.enabled"), "false");
                add(&mut config, format!("hook.{hook}.command"), "");
            }
            _ => add(&mut config, e.key.clone(), ""),
        }
    }
    Neutral {
        config,
        env,
        packs: true,
    }
}

/// `core.sshCommand` est réglé, de confiance ou non (`base_env`).
// ponytail: sans appelant hors des tests jusqu'à la tâche 4 (statut, récupération d'arrière-plan).
#[allow(dead_code)]
pub(crate) fn ssh_configured(c: &Classified) -> bool {
    c.keys.iter().chain(&c.global).any(|e| {
        let (section, _, name) = parts(&e.key);
        section == "core" && name == "sshcommand"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(scope: &str, key: &str, value: &str) -> ConfigEntry {
        ConfigEntry {
            scope: scope.into(),
            origin: "file:x".into(),
            key: key.into(),
            value: value.into(),
        }
    }

    #[test]
    fn classifies_scopes_and_origins() {
        let z = b"global\0file:/h/.gitconfig\0credential.helper\nosxkeychain\0\
local\0file:.git/config\0core.sshcommand\nevil\0\
local\0file:.git/../inclus\0diff.a.textconv\ncat\0\
local\0file:.git/config\0y.flag\0";
        let list = parse_config_list(z).unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(
            list[0],
            entry_at(
                "global",
                "file:/h/.gitconfig",
                "credential.helper",
                "osxkeychain"
            )
        );
        assert_eq!(list[2].origin, "file:.git/../inclus");
        assert_eq!(
            (list[3].key.as_str(), list[3].value.as_str()),
            ("y.flag", "")
        );
        // Mal formé : refusé entier.
        for bad in [
            &b"local\0x\0k\nv"[..],
            b"local\0x\0",
            b"autre\0x\0k\nv\0",
            b"local\0x\0\0",
        ] {
            assert!(parse_config_list(bad).is_none(), "{bad:?}");
        }
        assert_eq!(parse_config_list(b""), Some(Vec::new()));

        let exec = is_executable;
        assert!(!exec("filter.lfs.clean", "git-lfs clean -- %f"));
        assert!(!exec("filter.lfs.process", "git-lfs filter-process"));
        assert!(exec("filter.lfs.clean", "git-lfs clean; touch x"));
        assert!(exec("filter.x.smudge", "git-lfs smudge -- %f"));
        assert!(!exec("filter.x.required", "true"));
        assert!(!exec("core.fsmonitor", "true"));
        assert!(!exec("core.fsmonitor", ""));
        assert!(exec("core.fsmonitor", "./x"));
        assert!(exec("submodule.a.update", "!sh"));
        assert!(!exec("submodule.a.update", "rebase"));
        assert!(exec("credential.https://h.com.helper", "x"));
        assert!(exec("remote.a.b.uploadpack", "x"));
        assert!(exec("remote.o.receivepack", "x"));
        assert!(exec("core.sshcommand", "x"));
        assert!(!exec("core.hooksPath", "x"));
        assert!(exec("diff.external", "x") && exec("diff.a.command", "x"));
        assert!(exec("gpg.ssh.program", "x") && exec("gpg.program", "x"));
        assert!(!exec("remote.o.url", "x") && !exec("diff.a.binary", "true"));
        assert!(exec("hook.lint.command", "x") && exec("gc.recentObjectsHook", "x"));
        assert!(!exec("hook.lint.event", "pre-commit"));
        // Inconnues à commande : refusées non approuvées ; connues ou sans danger : non.
        for key in [
            "trailer.x.cmd",
            "difftool.t.cmd",
            "sendemail.tocmd",
            "x.y.helper",
            "a.driver",
        ] {
            assert!(is_unknown_command(key, "x"), "{key}");
        }
        for key in [
            "hook.x.command",
            "uploadpack.packObjectsHook",
            "core.hooksPath",
            "user.name",
        ] {
            assert!(!is_unknown_command(key, "x"), "{key}");
        }
    }

    fn entry_at(scope: &str, origin: &str, key: &str, value: &str) -> ConfigEntry {
        ConfigEntry {
            origin: origin.into(),
            ..entry(scope, key, value)
        }
    }

    /// `clé=valeur` de chaque surcharge, pour comparer.
    fn flat(n: &Neutral) -> Vec<String> {
        n.config.iter().map(|(k, v)| format!("{k}={v}")).collect()
    }

    #[test]
    fn neutralize_keeps_global_helpers() {
        let c = Classified {
            keys: vec![entry("local", "credential.helper", "evil")],
            hooks: Vec::new(),
            hook_files: Vec::new(),
            global: vec![
                entry("system", "credential.helper", "manager"),
                entry("global", "credential.helper", "osxkeychain"),
            ],
        };
        let helpers = |n: &Neutral| -> Vec<String> {
            flat(n)
                .into_iter()
                .filter(|p| p.starts_with("credential."))
                .collect()
        };
        let n = neutralize(&c);
        assert_eq!(
            helpers(&n),
            [
                "credential.helper=",
                "credential.helper=manager",
                "credential.helper=osxkeychain"
            ]
        );
        // Aide locale par URL : la même remise à zéro générale, puis les aides de confiance par URL
        // aussi, dans leur ordre.
        let c = Classified {
            keys: vec![entry("local", "credential.https://h.com.helper", "evil")],
            hooks: Vec::new(),
            hook_files: Vec::new(),
            global: vec![
                entry("global", "credential.helper", "osxkeychain"),
                entry("global", "credential.https://github.com.helper", ""),
                entry(
                    "global",
                    "credential.https://github.com.helper",
                    "!gh auth git-credential",
                ),
            ],
        };
        assert_eq!(
            helpers(&neutralize(&c)),
            [
                "credential.helper=",
                "credential.helper=osxkeychain",
                "credential.https://github.com.helper=",
                "credential.https://github.com.helper=!gh auth git-credential",
            ]
        );

        let ssh = |global: Vec<ConfigEntry>| {
            let c = Classified {
                keys: vec![entry("local", "core.sshcommand", "evil")],
                hooks: Vec::new(),
                hook_files: Vec::new(),
                global,
            };
            neutralize(&c).env
        };
        let global = vec![entry("global", "core.sshcommand", "ssh -i k")];
        assert_eq!(
            ssh(global),
            [("GIT_SSH_COMMAND".to_owned(), "ssh -i k".to_owned())]
        );
        let none = ssh(Vec::new());
        assert_eq!(none[0].0, "GIT_SSH_COMMAND");
        assert!(
            none[0].1.starts_with("ssh -o BatchMode=yes"),
            "{}",
            none[0].1
        );

        let c = Classified {
            keys: vec![
                entry("local", "core.fsmonitor", "./x"),
                entry("worktree", "filter.Crypt.smudge", "x"),
                entry("submodule", "diff.a.textconv", "cat"),
                entry("local", "diff.a.textconv", "cat"),
                entry("local", "core.gitproxy", "p"),
                entry("local", "remote.o.uploadpack", "x"),
                entry("local", "hook.lint.command", "x"),
                entry("local", "gc.recentobjectshook", "x"),
            ],
            hooks: vec!["pre-commit".into()],
            hook_files: Vec::new(),
            global: Vec::new(),
        };
        let n = neutralize(&c);
        let config = flat(&n);
        assert!(n.packs);
        assert_eq!(n.env, [("GIT_PROXY_COMMAND".to_owned(), String::new())]);
        for pair in [
            "core.fsmonitor=false",
            "filter.Crypt.clean=",
            "filter.Crypt.smudge=",
            "filter.Crypt.process=",
            "filter.Crypt.required=false",
            "fetch.recurseSubmodules=false",
            "hook.lint.enabled=false",
            "hook.lint.command=",
            "gc.recentobjectshook=",
            "gc.auto=0",
            "maintenance.auto=false",
        ] {
            assert!(config.contains(&pair.to_owned()), "{pair} : {config:?}");
        }
        assert_eq!(
            config.iter().filter(|p| *p == "diff.a.textconv=").count(),
            1
        );
        assert!(config[0].starts_with("core.hooksPath="));
        assert!(
            !config
                .iter()
                .any(|p| p.contains("uploadpack") || p.contains("gitproxy"))
        );
        // Une clé à `=` reste entière, valeur à part.
        let eq = Classified {
            keys: vec![entry("local", "filter.a=b.clean", "x")],
            ..Default::default()
        };
        let pair = ("filter.a=b.clean".to_owned(), String::new());
        assert!(neutralize(&eq).config.contains(&pair));
        assert!(ssh_configured(&Classified {
            global: vec![entry("global", "core.sshcommand", "x")],
            ..Default::default()
        }));
        assert!(!ssh_configured(&c));
    }

    /// Sortie du vrai git : une inclusion relative (`../inclus`, dans le worktree) donne des entrées de
    /// portée `local` à l'origine de ce fichier ; `classify` les range dans `keys`.
    #[tokio::test]
    async fn parse_real_config_list() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(repo.join("inclus"), "[diff \"a\"]\n\ttextconv = cat\n").unwrap();
        sh_git(&repo, &["config", "include.path", "../inclus"]);
        sh_git(
            &repo,
            &["config", "--global", "credential.helper", "osxkeychain"],
        );
        let list = ["config", "--list", "--show-origin", "--show-scope", "-z"];
        let out = read(&repo, list.iter().map(OsString::from).collect())
            .await
            .unwrap();
        let all = parse_config_list(&out).unwrap();
        let inc = all.iter().find(|e| e.key == "diff.a.textconv").unwrap();
        assert_eq!((inc.scope.as_str(), inc.value.as_str()), ("local", "cat"));
        assert!(
            inc.origin.starts_with("file:") && inc.origin.ends_with("inclus"),
            "{inc:?}"
        );
        let c = classify(&repo).await.unwrap();
        assert_eq!(c.keys.len(), 1, "{c:?}");
        assert_eq!(c.keys[0].key, "diff.a.textconv");
        assert_eq!(c.global[0].value, "osxkeychain");
        assert!(c.hooks.is_empty(), "{:?}", c.hooks);
    }

    /// La configuration et les crochets d'un sous-module (`<common>/modules/<x>`) sont relevés, portée
    /// `submodule`, inclusions comprises.
    #[cfg(unix)]
    #[tokio::test]
    async fn submodule_config_is_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let src = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let outer = dir.path().join("outer");
        std::fs::create_dir(&outer).unwrap();
        sh_git(&outer, &["init", "-q", "-b", "main"]);
        let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
        sh_git(
            &outer,
            &[&add[..], &[src.to_str().unwrap(), "a/sub"]].concat(),
        );
        let sub = outer.join("a").join("sub");
        sh_git(&sub, &["config", "core.editor", "vi"]);
        std::fs::write(dir.path().join("sous.cfg"), "[gpg]\n\tprogram = g\n").unwrap();
        let included = dir.path().join("sous.cfg");
        sh_git(
            &sub,
            &["config", "include.path", included.to_str().unwrap()],
        );
        let hooks = outer.join(".git/modules/a/sub/hooks");
        std::fs::write(hooks.join("post-checkout"), "#!/bin/sh\n").unwrap();
        sh_git(&sub, &["config", "core.hooksPath", ".husky"]);
        let c = classify(&outer).await.unwrap();
        let keys: Vec<_> = c
            .keys
            .iter()
            .map(|e| (e.scope.as_str(), e.key.as_str()))
            .collect();
        assert_eq!(
            keys,
            [("submodule", "core.editor"), ("submodule", "gpg.program")]
        );
        assert!(
            c.hooks
                .contains(&"modules/a/sub/hooks/post-checkout".to_owned()),
            "{:?}",
            c.hooks
        );
        assert_eq!(c.hooks.last().unwrap(), "core.hooksPath=.husky");
        assert!(!c.hooks.iter().any(|h| h.ends_with(".sample")));
    }

    #[test]
    fn hash_covers_hooks() {
        let keys = vec![
            entry("local", "diff.a.textconv", "cat"),
            entry("local", "core.editor", "vi"),
        ];
        let a = Classified {
            keys: keys.clone(),
            ..Default::default()
        };
        let mut b = Classified {
            keys: keys.into_iter().rev().collect(),
            global: vec![entry("global", "credential.helper", "x")],
            ..Default::default()
        };
        assert_eq!(a.hash(), b.hash(), "ni l'ordre, ni le global");
        assert!(Classified::default().is_empty());
        b.hooks = vec!["core.hooksPath=.husky".into()];
        assert!(!b.is_empty());
        assert_ne!(a.hash(), b.hash(), "valeur de core.hooksPath");
        let mut c = a.clone();
        c.hook_files = vec![("pre-commit".into(), "1".into())];
        assert_ne!(a.hash(), c.hash(), "crochet ajouté");
        let mut d = c.clone();
        d.hook_files[0].1 = "2".into();
        assert_ne!(c.hash(), d.hash(), "contenu changé");
        b.keys[0].value = "vim".into();
        b.hooks.clear();
        assert_ne!(a.hash(), b.hash());
        // Longueurs en tête : ni une valeur à `\n` ou NUL, ni un nom à `=`, ne se font passer pour deux champs.
        let one = Classified {
            keys: vec![entry("local", "core.editor", "a\0diff.a.textconv=b")],
            ..Default::default()
        };
        let two = Classified {
            keys: vec![
                entry("local", "core.editor", "a"),
                entry("local", "diff.a.textconv", "b"),
            ],
            ..Default::default()
        };
        let three = Classified {
            hook_files: vec![("a".into(), "bc".into())],
            ..Default::default()
        };
        let four = Classified {
            hook_files: vec![("ab".into(), "c".into())],
            ..Default::default()
        };
        assert_ne!(three.hash(), four.hash());
        assert_ne!(one.hash(), two.hash());
    }
}
