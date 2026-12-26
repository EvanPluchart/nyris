//! Configuration exécutable d'un emplacement (spec J5 §5.2) : ce qu'un `.git` venu d'ailleurs ferait lancer
//! à git, et comment le neutraliser tant que l'emplacement n'est pas approuvé. Rien d'Orca : Orca n'a pas ce
//! garde-fou (il vide seulement `core.fsmonitor` de ses lectures d'arrière-plan) ; garde-fou de Nyris.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

// Clés de transport (`http.*`, `remote.<n>.proxy*`, `url.*`, `remotes.*`) : liste partagée avec la boîte
// d'approbation de l'app. Locale et non approuvée, aucun git réseau (`Neutral::no_net`).
use nyris_protocol::git_config::{is_transport, parts};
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
/// réécrit (`hook."\xff".command` lu `lossy` échapperait à la neutralisation). `origin` est lu `lossy`
/// (affichage seul), sauf celle d'une inclusion locale ou de worktree, d'où sa cible se résout : hors UTF-8,
/// `None`.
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
            let key = strict(key)?;
            // Origine d'une inclusion non approuvée (locale, de worktree ; celle d'un sous-module est relue
            // ainsi) : sa cible se résout depuis elle (`classify`), jamais lue `lossy`.
            let origin = match is_include(&key) && matches!(scope, "local" | "worktree") {
                true => strict(f[1])?,
                false => String::from_utf8_lossy(f[1]).into_owned(),
            };
            Some(ConfigEntry {
                scope: scope.to_owned(),
                origin,
                key,
                value: strict(value)?,
            })
        })
        .collect()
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
        // Lancés par `git-lfs` (revue de sécurité).
        ("lfs", Some(sub), "clean" | "smudge") => has_prefix(sub, "extension."),
        ("lfs", Some(sub), "path" | "args") => has_prefix(sub, "customtransfer."),
        ("lfs", None, "standalonetransferagent") => true,
        _ => false,
    }
}

fn has_prefix(sub: &str, prefix: &str) -> bool {
    sub.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// Clé `lfs.*` que `git-lfs` lit sans rien lancer. Une autre, non de confiance, retire au filtre `lfs` son
/// exemption (`plain_lfs`) : `git-lfs` lancé lirait sa configuration.
fn harmless_lfs(key: &str) -> bool {
    let (_, sub, name) = parts(key);
    let plain =
        sub.is_none_or(|s| !has_prefix(s, "extension.") && !has_prefix(s, "customtransfer."));
    plain
        && matches!(
            name.as_str(),
            "url"
                | "pushurl"
                | "access"
                | "locksverify"
                | "repositoryformatversion"
                | "fetchinclude"
                | "fetchexclude"
                | "concurrenttransfers"
                | "allowincompletepush"
                | "basictransfersonly"
        )
}

/// `filter.lfs.clean|smudge|process`.
fn is_lfs_filter(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    section == "filter"
        && sub.is_some_and(|s| s.eq_ignore_ascii_case("lfs"))
        && matches!(name.as_str(), "clean" | "smudge" | "process")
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
    /// non de confiance résolus hors de l'arbre de travail : un crochet ajouté ou changé redemande
    /// l'approbation. Un `core.hooksPath` dans l'arbre (`.husky/`, suivi) : `(core.hooksPath=<v>/,
    /// dir:<chemin relatif au haut de l'arbre>)` seulement, le changer ne redemande rien.
    /// ... et `(include:<clé>=<valeur>, SHA-256 de la cible)` de chaque inclusion non de confiance (`absent`
    /// si la cible n'existe pas), quelle que soit sa condition.
    pub hook_files: Vec<(String, String)>,
    /// Clone partiel (`extensions.partialClone`, `remote.<n>.promisor`) : git y récupère des objets à la
    /// demande, hors de `--upload-pack`.
    pub partial: bool,
    /// Cibles résolues de chaque inclusion de portée `local` ou `worktree` (imbriquées et à condition inactive
    /// comprises) : un tirer refuse si l'une est dans un arbre de travail (`remote::includes_in_tree`).
    pub include_targets: Vec<PathBuf>,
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

    /// Première clé que Nyris ne sait pas neutraliser : `is_unknown_command`, une inclusion (sa cible, ou sa
    /// condition, peut changer pendant une opération : un nouvel espace, une branche avancée) ou un
    /// `core.worktree` local (git écrirait ailleurs que dans le dépôt).
    pub(crate) fn unknown(&self) -> Option<&ConfigEntry> {
        self.keys.iter().find(|e| {
            is_unknown_command(&e.key, &e.value) || is_include(&e.key) || is_core_worktree(&e.key)
        })
    }

    /// `remote.<n>.uploadpack` d'un clone partiel : une récupération à la demande le lancerait, et seul
    /// `GIT_NO_LAZY_FETCH` (`version::honours_no_lazy_fetch`) l'empêche.
    pub(crate) fn lazy_uploadpack(&self) -> Option<&ConfigEntry> {
        let uploadpack = |e: &&ConfigEntry| {
            let (section, sub, name) = parts(&e.key);
            section == "remote" && sub.is_some() && name == "uploadpack"
        };
        self.keys.iter().find(uploadpack).filter(|_| self.partial)
    }

    /// Rien à approuver : ni clé exécutable, ni crochet.
    pub(crate) fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.hooks.is_empty()
    }
}

/// `git <args>` en lecture dans `cwd` (file `Status`) ; stdout.
async fn read(cwd: &Path, queue: Queue, args: Vec<OsString>) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(cwd, queue, Kind::Read(GIT_TIMEOUT), &[]);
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
/// --show-origin --show-scope -z` dans l'espace, puis la configuration de chaque sous-module peuplé
/// (`submodule_dirs` : `<common>/modules/**`, `.git` embarqué ou fichier `.git` d'un lien de sous-module ;
/// par `--file`, inclusions suivies). Crochets illisibles, pas des fichiers
/// ordinaires, trop gros ou trop lents à lire : `git_hooks_unreadable`, l'emplacement ne peut pas être
/// approuvé.
pub(crate) async fn classify(workspace: &Path, queue: Queue) -> Result<Classified, v1::Error> {
    let list = ["config", "--list", "--show-origin", "--show-scope", "-z"];
    let out = read(workspace, queue, list.iter().map(OsString::from).collect()).await?;
    let mut entries = parse_config_list(&out).ok_or_else(|| unreadable(workspace))?;
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = read_path(workspace, queue, &common).await?;
    let mut dirs = vec![HookDir::named(common.join("hooks"), String::new())];
    // `core.hooksPath` gagnant non de confiance : son dossier tel que git le résout (`~user`, `%(prefix)`,
    // relatif à l'arbre de travail).
    let winner = entries.iter().rfind(|e| is_hooks_path(&e.key));
    if let Some(e) = winner.filter(|e| matches!(e.scope.as_str(), "local" | "worktree")) {
        let args = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
        let dir = read_path(workspace, queue, &args).await?;
        let top = ["rev-parse", "--path-format=absolute", "--show-toplevel"];
        let top = read_path(workspace, queue, &top).await.ok();
        let git_dir = ["rev-parse", "--absolute-git-dir"];
        let git_dir = read_path(workspace, queue, &git_dir).await?;
        let prefix = format!("core.hooksPath={}/", e.value);
        dirs.push(HookDir::files(
            dir,
            prefix,
            top.as_deref(),
            &[&git_dir, &common],
        ));
    }
    let (sub_entries, sub_dirs, git_dirs) = survey_submodules(workspace, queue, &common).await?;
    entries.extend(sub_entries);
    dirs.extend(sub_dirs);
    // Dans un dossier git relevé (sous-module, dossier commun, même au nom inhabituel) : pas l'arbre.
    for d in dirs.iter_mut().filter(|d| d.in_tree.is_some()) {
        let at = canonical(&d.dir);
        if git_dirs.iter().any(|g| at.starts_with(g)) {
            d.in_tree = None;
        }
    }
    // Dans un dossier git que rien n'a relevé (dépôt nu de fixtures, dossier git séparé d'un dépôt
    // imbriqué) : chemin seul seulement si git dit `false` ou ne trouve aucun dépôt au-dessus (« or any of
    // the parent directories » : arbre d'un `core.worktree` sans `.git`), ET si aucun dossier, du dossier de
    // crochets au haut de l'arbre exclu, n'a d'entrée `.git` ni n'est un dossier git (un `.git` imbriqué
    // arrête la découverte de git, un fichier `.git` cassé la fait échouer autrement). Sinon (autre erreur,
    // propriété douteuse, `safe.bareRepository`) : contenu haché. Dossier absent : rien à lancer ni à lire.
    for d in dirs
        .iter_mut()
        .filter(|d| d.in_tree.is_some() && d.dir.is_dir())
    {
        let args = os_args(&["rev-parse", "--is-inside-git-dir"]);
        let ran = offline(&d.dir, queue, args, false).run(None, |_| {}).await;
        let git_says_tree = match ran {
            Ok(out) => out.stdout.trim_ascii() == b"false",
            Err(e) => e.message.contains("or any of the parent directories"),
        };
        let at = canonical(&d.dir);
        let below_top = d.in_tree.as_ref().map_or(0, |rel| rel.components().count());
        let clean = at.ancestors().take(below_top).all(|a| {
            let git_dir =
                a.join("HEAD").is_file() && a.join("objects").is_dir() && a.join("refs").is_dir();
            // Entrée illisible : comptée présente.
            let no_dot_git = matches!(
                std::fs::symlink_metadata(a.join(".git")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound
            );
            no_dot_git && !git_dir
        });
        if !(git_says_tree && clean) {
            d.in_tree = None;
        }
    }
    let mut c = Classified::default();
    let mut includes = Vec::new();
    let untrusted =
        |e: &ConfigEntry| matches!(e.scope.as_str(), "local" | "worktree" | "submodule");
    let lfs_tainted = entries
        .iter()
        .any(|e| untrusted(e) && parts(&e.key).0 == "lfs" && !harmless_lfs(&e.key));
    let mut hooks_paths = Vec::new();
    for e in entries {
        let untrusted = untrusted(&e);
        let (section, sub, name) = parts(&e.key);
        let promisor = section == "remote" && sub.is_some() && name == "promisor";
        if section == "extensions" && name == "partialclone" || promisor && e.value != "false" {
            c.partial = true;
        }
        if untrusted && is_hooks_path(&e.key) {
            hooks_paths.push(format!("core.hooksPath={}", e.value));
        } else if untrusted && is_include(&e.key) {
            if let Some(from) = e.origin.strip_prefix("file:") {
                let label = format!("include:{}={}", e.key, e.value);
                let own = e.scope != "submodule";
                includes.push((label, workspace.join(from), e.value.clone(), own));
            }
            c.keys.push(e);
        } else if untrusted
            && (is_unknown_command(&e.key, &e.value)
                || is_transport(&e.key)
                || lfs_tainted && is_lfs_filter(&e.key)
                // Un sous-module en règle un : seul un `core.worktree` local ou de worktree est refusé.
                || e.scope != "submodule" && is_core_worktree(&e.key))
        {
            c.keys.push(e);
        } else if is_executable(&e.key, &e.value) {
            if untrusted {
                c.keys.push(e);
            } else {
                c.global.push(e);
            }
        }
    }
    let mut pending = std::collections::VecDeque::new();
    for (label, from, value, own) in includes {
        let target = include_target(workspace, queue, &from, &value).await?;
        pending.push_back((label, target, 1, own));
    }
    let targets = nested_includes(workspace, queue, pending).await?;
    c.include_targets = targets
        .iter()
        .filter(|t| t.2)
        .map(|t| t.1.clone())
        .collect();
    let targets = targets.into_iter().map(|(l, p, _)| (l, p)).collect();
    hash_hooks(&mut c, dirs, targets).await?;
    c.hooks.extend(hooks_paths);
    Ok(c)
}

/// Préfixes que le démon résoudrait dans son propre contexte, pas dans celui de git (`/proc/self/cwd`).
const PROCESS_PATHS: [&str; 2] = ["/proc", "/dev/fd"];
/// Liens suivis au plus sur un chemin d'inclusion (au-delà, refus, comme `ELOOP`).
const LINK_HOPS: usize = 40;

/// Chemin d'inclusion suivi lien par lien (`walk_include`).
#[derive(Debug)]
pub(crate) struct IncludeWalk {
    /// Dossier physique qui porte chaque lien rencontré, liens trouvés en développant d'autres compris.
    pub holders: Vec<PathBuf>,
    /// Dossier physique quitté par chaque `..`, cibles de liens développées comprises : un tirer qui le
    /// remplacerait par un lien changerait d'où part le `..`.
    pub left: Vec<PathBuf>,
    /// Chemin physique, sans plus aucun lien ; sa fin peut manquer (`missing`).
    pub path: PathBuf,
    pub missing: bool,
}

/// Suit la cible d'inclusion absolue `target` composant par composant, comme le noyau pour git : chaque lien
/// lu (`read_link`), sa cible relative résolue depuis le dossier physique qui le porte. Refus : `/proc` ou
/// `/dev/fd` à n'importe quel saut (résolus par le démon dans son propre contexte), `..` sous un composant
/// absent (y compris dans la cible d'un lien), plus de `LINK_HOPS` liens, toute erreur autre qu'un composant
/// absent. Chaque dossier quitté par `..` est retenu (`left`). Seule source de vérité du contrôle d'un tirer (`remote::target_in_tree`) et de l'empreinte
/// (`hash_hooks`) : les deux jugent le même fichier.
pub(crate) fn walk_include(target: &Path) -> Result<IncludeWalk, String> {
    use std::collections::VecDeque;
    if !target.is_absolute() {
        return Err("relative include path".into());
    }
    let unshift = |todo: &mut VecDeque<OsString>, p: &Path| {
        for part in p.components().rev() {
            todo.push_front(part.as_os_str().to_owned());
        }
    };
    let process = |p: &Path| PROCESS_PATHS.iter().any(|x| p.starts_with(x));
    let mut todo = VecDeque::new();
    unshift(&mut todo, target);
    let (mut path, mut holders, mut hops, mut missing) = (PathBuf::from("/"), Vec::new(), 0, false);
    let mut left = Vec::new();
    while let Some(part) = todo.pop_front() {
        if part == "/" {
            path = PathBuf::from("/");
        } else if part == ".." {
            if missing {
                return Err("'..' below a missing directory".into());
            }
            left.push(path.clone());
            path.pop();
        } else if part != "." {
            path.push(&part);
        }
        if process(&path) {
            return Err(format!("process-relative path {}", path.display()));
        }
        if missing || part == "/" || part == "." || part == ".." {
            continue;
        }
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => {
                hops += 1;
                if hops > LINK_HOPS {
                    return Err(format!("more than {LINK_HOPS} symlinks"));
                }
                let link =
                    std::fs::read_link(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                path.pop();
                holders.push(path.clone());
                unshift(&mut todo, &link);
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing = true,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(IncludeWalk {
        holders,
        left,
        path,
        missing,
    })
}

/// Profondeur d'inclusion de git, et cibles hachées au plus.
const INCLUDE_DEPTH: usize = 10;
const INCLUDES_MAX: usize = 64;

/// Cibles `queue` (`(étiquette, fichier, profondeur, portée locale ou worktree)`), puis, récursivement jusqu'à `INCLUDE_DEPTH`, celles de
/// leurs propres inclusions : git ne liste pas celles d'une cible à condition inactive, qui s'active plus
/// tard (nouvel espace, autre branche). Une cible absente ou pas un fichier ordinaire (`hash_hooks` la refuse)
/// n'en a aucune, et son contenu haché change si elle le devient. Un fichier que git ne sait pas lister :
/// `git_hooks_unreadable`.
async fn nested_includes(
    workspace: &Path,
    queue: Queue,
    mut pending: std::collections::VecDeque<(String, PathBuf, usize, bool)>,
) -> Result<Vec<(String, PathBuf, bool)>, v1::Error> {
    let mut targets: Vec<(String, PathBuf, bool)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    while let Some((label, path, depth, own)) = pending.pop_front() {
        if targets.len() == INCLUDES_MAX {
            let message = format!("more than {INCLUDES_MAX} config includes");
            return Err(err("git_hooks_unreadable", message));
        }
        targets.push((label.clone(), path.clone(), own));
        let regular = std::fs::metadata(&path).is_ok_and(|m| m.is_file());
        if depth >= INCLUDE_DEPTH || !regular || !seen.insert((path.clone(), own)) {
            continue;
        }
        let mut args: Vec<OsString> = vec!["config".into(), "--file".into(), (&path).into()];
        let list = [
            "--no-includes",
            "--list",
            "--show-origin",
            "--show-scope",
            "-z",
        ];
        args.extend(list.iter().map(OsString::from));
        // Fichier ordinaire que git ne sait pas lister : refus, jamais sauté (ses inclusions resteraient
        // hors de l'empreinte).
        let refused = || {
            let message = format!("unreadable config include {}", path.display());
            err("git_hooks_unreadable", message)
        };
        let out = read(workspace, queue, args).await.map_err(|_| refused())?;
        let entries = parse_config_list(&out).ok_or_else(refused)?;
        for e in entries.into_iter().filter(|e| is_include(&e.key)) {
            let nested = format!("{label}>{}={}", e.key, e.value);
            let target = include_target(workspace, queue, &path, &e.value).await?;
            pending.push_back((nested, target, depth + 1, own));
        }
    }
    Ok(targets)
}

/// `include.path`, `includeIf.<condition>.path`.
fn is_include(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    name == "path"
        && (section == "include" && sub.is_none() || section == "includeif" && sub.is_some())
}

fn is_core_worktree(key: &str) -> bool {
    key.eq_ignore_ascii_case("core.worktree")
}

/// Fichier qu'une inclusion de valeur `value`, lue dans le fichier `from`, désigne, comme git le résout :
/// `~…` et `%(prefix)/…` développés par git lui-même (`--type=path`, sur un fichier absent : une clé du
/// dépôt ne passe pas devant `--default`) ; relatif (rendu ou non par git), depuis le dossier de `from`. Échec de git : refus
/// (`git_hooks_unreadable`), l'emplacement ne peut pas être approuvé.
async fn include_target(
    workspace: &Path,
    queue: Queue,
    from: &Path,
    value: &str,
) -> Result<PathBuf, v1::Error> {
    let beside = |path: &Path| from.parent().unwrap_or(workspace).join(path);
    // Git ne développe que ceux-là ; tout autre `%(…)` reste relatif au fichier qui l'inclut.
    if !value.starts_with('~') && !value.starts_with("%(prefix)/") {
        return Ok(beside(Path::new(value)));
    }
    // Fichier qui n'existe jamais (`--default` rend la valeur, code 0), sur tout système.
    let empty = git::no_hooks_dir().join("empty.cfg");
    let args: Vec<OsString> = vec![
        "config".into(),
        "--file".into(),
        empty.into(),
        "--type=path".into(),
        format!("--default={value}").into(),
        "--get".into(),
        "nyris.include".into(),
    ];
    let unresolved = |_| {
        let message = format!("cannot resolve include path {value}");
        err("git_hooks_unreadable", message)
    };
    let out = read(workspace, queue, args).await.map_err(unresolved)?;
    Ok(beside(&path_lines(&out, 1, workspace)?.remove(0)))
}

/// Chemin d'une ligne rendue par `git <args>` dans `cwd` (`path_lines`).
async fn read_path(cwd: &Path, queue: Queue, args: &[&str]) -> Result<PathBuf, v1::Error> {
    let out = read(cwd, queue, args.iter().map(OsString::from).collect()).await?;
    Ok(path_lines(&out, 1, cwd)?.remove(0))
}

fn is_hooks_path(key: &str) -> bool {
    key.eq_ignore_ascii_case("core.hookspath")
}

/// Plafonds de lecture des crochets : par fichier, en tout, en temps.
const HOOK_MAX: u64 = 1 << 20;
const HOOKS_MAX: u64 = 16 << 20;
const HOOKS_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Dossier de crochets à lire ; `named` : ses noms vont aussi dans `hooks` (affichage) ; `in_tree` : son
/// chemin relatif au haut de l'arbre, haché à la place de ses fichiers ordinaires (ses liens restent hachés
/// par contenu, `hook_files`).
struct HookDir {
    dir: PathBuf,
    prefix: String,
    named: bool,
    in_tree: Option<PathBuf>,
}

impl HookDir {
    fn named(dir: PathBuf, prefix: String) -> Self {
        HookDir {
            dir,
            prefix,
            named: true,
            in_tree: None,
        }
    }

    /// `core.hooksPath` résolu en `dir`. Dans l'arbre `top` (chemins canoniques) et hors des dossiers git
    /// `git_dirs` : des fichiers suivis, le travail du dépôt (`.husky/`), qu'un diff montre ; seul le chemin
    /// est haché, relatif à `top` (le même pour chaque worktree lié : une approbation les couvre tous), les
    /// changer ne redemande rien (erratum J5a T8, décision 4). Ailleurs (sous `.git`, hors de l'arbre, ou un
    /// `.husky` lié au dehors) : contenus hachés.
    fn files(dir: PathBuf, prefix: String, top: Option<&Path>, git_dirs: &[&Path]) -> Self {
        let at = canonical(&dir);
        // Un composant `.git` (dépôt imbriqué, quelle que soit la casse) n'est pas l'arbre.
        let git = |rel: &Path| {
            rel.components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        };
        let in_tree = top
            .and_then(|t| at.strip_prefix(canonical(t)).ok())
            .filter(|rel| !git(rel) && !git_dirs.iter().any(|g| at.starts_with(canonical(g))))
            .map(Path::to_path_buf);
        HookDir {
            dir,
            prefix,
            named: false,
            in_tree,
        }
    }
}

/// Lit et hache les crochets de `dirs` et les cibles d'inclusion `includes` (`(étiquette, fichier)`) hors
/// du runtime, `HOOKS_WAIT` au plus, sous les mêmes plafonds.
async fn hash_hooks(
    c: &mut Classified,
    dirs: Vec<HookDir>,
    includes: Vec<(String, PathBuf)>,
) -> Result<(), v1::Error> {
    let task = tokio::task::spawn_blocking(move || {
        let mut budget = HOOKS_MAX;
        let mut hashed = Vec::new();
        for d in dirs {
            let mut files = hook_files(&d.dir, &d.prefix, d.in_tree.is_some(), &mut budget)?;
            if let Some(rel) = &d.in_tree {
                files.push((d.prefix, format!("dir:{}", rel.display())));
            }
            hashed.push((d.named, files));
        }
        let mut targets = Vec::new();
        for (label, target) in includes {
            // Suivie lien par lien comme pour un tirer : le fichier haché est celui que git lit.
            let walk =
                walk_include(&target).map_err(|e| format!("include {}: {e}", target.display()))?;
            let path = walk.path;
            let sum = match std::fs::metadata(&path) {
                _ if walk.missing => "absent".to_owned(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => "absent".to_owned(),
                Err(e) => return Err(format!("cannot read include {}: {e}", path.display())),
                Ok(m) if !m.is_file() => {
                    return Err(format!("include {} is not a regular file", path.display()));
                }
                Ok(_) => hash_file(&path, &mut budget)?,
            };
            targets.push((label, sum));
        }
        hashed.push((false, targets));
        Ok(hashed)
    });
    let hashed = match tokio::time::timeout(HOOKS_WAIT, task).await {
        Ok(Ok(hashed)) => hashed,
        Ok(Err(e)) => Err(format!("hook reading failed: {e}")),
        Err(_) => Err("hooks took too long to read".to_owned()),
    };
    for (named, files) in hashed.map_err(|m| err("git_hooks_unreadable", m))? {
        if named {
            c.hooks.extend(files.iter().map(|(n, _)| n.clone()));
        }
        c.hook_files.extend(files);
    }
    Ok(())
}

/// `(préfixe + nom, SHA-256 du contenu)` des crochets de `dir` (hors `*.sample` et dossiers ; liens
/// suivis), triés. Dossier absent : aucun crochet. Dossier illisible, crochet qui n'est pas un fichier
/// ordinaire, illisible, ou plafond dépassé (`budget`, décompté) : refus. `links_only` (dossier dans
/// l'arbre) : seuls les liens sont lus ; git lance leur cible, qu'un diff ne montre pas (sous un `.git`,
/// même imbriqué, ou hors de l'arbre), quelle qu'elle soit.
fn hook_files(
    dir: &Path,
    prefix: &str,
    links_only: bool,
    budget: &mut u64,
) -> Result<Vec<(String, String)>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot list {}: {e}", dir.display())),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".sample") {
            continue;
        }
        let path = entry.path();
        let link = || std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
        if links_only && !link() {
            continue;
        }
        let meta = std::fs::metadata(&path);
        let meta = meta.map_err(|e| format!("cannot read hook {}: {e}", path.display()))?;
        if meta.is_dir() {
            continue;
        }
        files.push((format!("{prefix}{name}"), hash_file(&path, budget)?));
    }
    files.sort();
    Ok(files)
}

/// SHA-256 de `path`, fichier ordinaire (vérifié une fois ouvert, sans attendre une FIFO), lu au plus
/// `HOOK_MAX` et `budget` octets.
fn hash_file(path: &Path, budget: &mut u64) -> Result<String, String> {
    use std::io::Read;
    let failed = |e: std::io::Error| format!("cannot read hook {}: {e}", path.display());
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NONBLOCK);
    }
    let file = open.open(path).map_err(failed)?;
    if !file.metadata().map_err(failed)?.is_file() {
        return Err(format!("hook {} is not a regular file", path.display()));
    }
    let cap = HOOK_MAX.min(*budget);
    let mut sha = Sha256::new();
    let (mut read, mut chunk, mut file) = (0u64, [0u8; 8192], file.take(cap + 1));
    loop {
        let n = file.read(&mut chunk).map_err(failed)?;
        if n == 0 {
            break;
        }
        sha.update(&chunk[..n]);
        read += n as u64;
    }
    if read > cap {
        return Err(format!("hook {} is too large to check", path.display()));
    }
    *budget -= read;
    Ok(hex(&sha.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Profondeur de sous-modules imbriqués lue, et dossiers git de sous-modules relevés au plus : au-delà,
/// `git_hooks_unreadable` (jamais approuvé sans avoir tout lu).
const SUBMODULE_DEPTH: usize = 4;
const SUBMODULES_MAX: usize = 64;

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Git du relevé, hors ligne et inerte : aucun transport ni récupération à la demande (un clone partiel
/// lancerait sinon le `uploadpack` du dépôt), ni `core.fsmonitor`, ni crochets (`hooks` faux : seul
/// `rev-parse --git-path hooks` doit voir le `core.hooksPath` du dépôt ; aucun de ces git ne lance de
/// crochet). `args` après `git`.
fn offline(cwd: &Path, queue: Queue, args: Vec<OsString>, hooks: bool) -> GitCmd {
    let mut cmd = GitCmd::new(cwd, queue, Kind::Read(GIT_TIMEOUT), &[]);
    cmd.args = args;
    cmd.no_net = true;
    cmd.env.push(("GIT_NO_LAZY_FETCH".into(), "1".into()));
    cmd.config.push(("core.fsmonitor".into(), "false".into()));
    if !hooks {
        let no_hooks = git::no_hooks_dir().to_string_lossy().into_owned();
        cmd.config.push(("core.hooksPath".into(), no_hooks));
    }
    cmd
}

fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// `--git-dir=<dir>`.
fn git_dir_arg(dir: &Path) -> OsString {
    let mut arg = OsString::from("--git-dir=");
    arg.push(dir);
    arg
}

/// Arguments du `ls-files` qui liste les liens de sous-module : `--sparse`, un index clairsemé n'est
/// jamais développé (hors ligne, git 2.54 planterait en le développant).
const LS_GITLINKS: [&str; 4] = ["ls-files", "-s", "-z", "--sparse"];
/// Configuration d'un dépôt telle que git la lit (inclusions, `includeIf`, `config.worktree`).
const CONFIG_LIST: [&str; 6] = [
    "config",
    "--list",
    "--includes",
    "--show-origin",
    "--show-scope",
    "-z",
];

/// Lignes de chemins absolus de `rev-parse` : exactement `n`, sinon refus (un chemin à saut de ligne).
fn path_lines(out: &[u8], n: usize, what: &Path) -> Result<Vec<PathBuf>, v1::Error> {
    // Un seul `\n` de fin par chemin : un chemin qui finit lui-même par `\n` ou `\r` (`core.hooksPath =
    // "hk\n"`) laisse une ligne vide ou un `\r`, refusés ; jamais tronqué vers un chemin voisin.
    let body = out.strip_suffix(b"\n").unwrap_or(out);
    let lines: Vec<&[u8]> = body.split(|b| *b == b'\n').collect();
    if lines.len() != n || lines.iter().any(|l| l.is_empty() || l.contains(&b'\r')) {
        return Err(err(
            "git_hooks_unreadable",
            format!("{}: unexpected rev-parse output", what.display()),
        ));
    }
    lines.into_iter().map(path_of).collect()
}

/// Configuration propre (portées `local`, `worktree`) d'un sous-module, portée renommée `submodule`,
/// origine rendue absolue (git la donne relative au dossier où il tourne : une inclusion se résout depuis
/// elle).
async fn own_config(cmd: GitCmd, what: &Path) -> Result<Vec<ConfigEntry>, v1::Error> {
    let cwd = cmd.cwd.clone();
    let out = cmd.run(None, |_| {}).await?.stdout;
    let all = parse_config_list(&out).ok_or_else(|| unreadable(what))?;
    let own = all
        .into_iter()
        .filter(|e| matches!(e.scope.as_str(), "local" | "worktree"));
    own.map(|e| absolute_origin(&cwd, e)).collect()
}

/// `e`, de portée `submodule`, origine rendue absolue depuis `cwd`.
fn absolute_origin(cwd: &Path, mut e: ConfigEntry) -> Result<ConfigEntry, v1::Error> {
    e.scope = "submodule".into();
    if let Some(file) = e.origin.strip_prefix("file:") {
        let path = cwd.join(file);
        // Une inclusion se résout depuis son origine : hors UTF-8, sa cible serait cherchée sous un dossier
        // déformé (fichier absent, jamais haché).
        if path.to_str().is_none() && is_include(&e.key) {
            let message = format!("config include under a non-UTF-8 path {}", path.display());
            return Err(err("git_hooks_unreadable", message));
        }
        e.origin = format!("file:{}", path.display());
    }
    Ok(e)
}

/// Disposition d'un sous-module peuplé, d'après git : dossier git, dossier commun, haut de l'arbre.
struct Layout {
    gitdir: PathBuf,
    common: PathBuf,
    top: PathBuf,
}

/// Disposition du lien de sous-module `sub`, demandée à git depuis `sub` (`GIT_CEILING_DIRECTORIES` : son
/// parent, jamais de remontée au dépôt englobant). « not a git repository » : non peuplé (`None`) ; autre
/// erreur : refus.
async fn layout(sub: &Path, queue: Queue) -> Result<Option<Layout>, v1::Error> {
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--git-dir",
        "--git-common-dir",
        "--show-toplevel",
    ];
    let mut cmd = offline(sub, queue, os_args(&args), false);
    let ceiling = sub.parent().unwrap_or(sub).to_string_lossy().into_owned();
    cmd.env.push(("GIT_CEILING_DIRECTORIES".into(), ceiling));
    let out = match cmd.run(None, |_| {}).await {
        Ok(out) => out.stdout,
        Err(e)
            if e.message
                .trim_start()
                .starts_with("fatal: not a git repository") =>
        {
            return Ok(None);
        }
        Err(e) => {
            let message = format!("{}: {}", sub.display(), e.message);
            return Err(err("git_hooks_unreadable", message));
        }
    };
    let mut lines = path_lines(&out, 3, sub)?.into_iter();
    let (gitdir, common, top) = (lines.next(), lines.next(), lines.next());
    Ok(gitdir
        .zip(common)
        .zip(top)
        .map(|((gitdir, common), top)| Layout {
            gitdir,
            common,
            top,
        }))
}

/// Libellé d'un dossier : relatif au dossier commun de l'espace, sinon à l'espace, sinon absolu.
fn label(dir: &Path, common: &Path, workspace: &Path) -> String {
    let rel = dir
        .strip_prefix(common)
        .or_else(|_| dir.strip_prefix(workspace));
    rel.unwrap_or(dir).to_string_lossy().replace('\\', "/")
}

/// Configuration et crochets de tous les sous-modules peuplés de `workspace`, lus par git lui-même (aucune
/// disposition devinée : fichier `.git`, `commondir`, `config.worktree`, `includeIf`, `core.hooksPath`
/// relatif, tout est résolu par git) :
/// - liens de sous-module de chaque index (`LS_GITLINKS`, en octets), sur `SUBMODULE_DEPTH` niveaux ;
/// - pour chacun dont `.git` existe (même lien cassé) : `layout` ; configuration lue une fois par dossier
///   git ; `hooks/` du dossier commun nommés une fois ; dossier de crochets que git résout depuis le haut de
///   l'arbre (`--git-path hooks`), une fois par couple (dossier git, arbre) ;
/// - puis les `<commun>/modules/**` qu'aucun lien n'a atteints (`--git-dir`).
///
/// Rend aussi les dossiers git et communs relevés (canoniques). `SUBMODULES_MAX` relevés au plus. Tout git hors ligne et inerte (`offline`). Reste : un lien sous un
/// dossier clairsemé n'est pas listé ; git ne peuple ni ne parcourt ces chemins.
async fn survey_submodules(
    workspace: &Path,
    queue: Queue,
    common: &Path,
) -> Result<(Vec<ConfigEntry>, Vec<HookDir>, Vec<PathBuf>), v1::Error> {
    use std::collections::HashSet;
    let (mut entries, mut dirs) = (Vec::new(), Vec::new());
    let (mut configs, mut commons, mut hooks) = (HashSet::new(), HashSet::new(), HashSet::new());
    commons.insert(canonical(common));
    let mut modules = Vec::new();
    module_dirs(&common.join("modules"), &mut modules);
    let mut surveys = 0;
    let mut count = || {
        surveys += 1;
        match surveys > SUBMODULES_MAX {
            true => Err(too_many_submodules()),
            false => Ok(()),
        }
    };
    // Dossier commun vu la première fois : ses crochets nommés, ses `modules/**` à relever.
    let mut new_common = |c: &Path, dirs: &mut Vec<HookDir>, modules: &mut Vec<PathBuf>| {
        if commons.insert(canonical(c)) {
            let rel = label(c, common, workspace);
            dirs.push(HookDir::named(c.join("hooks"), format!("{rel}/hooks/")));
            module_dirs(&c.join("modules"), modules);
        }
    };
    let mut trees: Vec<(Option<PathBuf>, PathBuf, usize)> =
        vec![(None, workspace.to_path_buf(), 0)];
    loop {
        if let Some((gitdir, top, depth)) = trees.pop() {
            let mut args = Vec::new();
            args.extend(gitdir.as_deref().map(git_dir_arg));
            args.extend(os_args(&LS_GITLINKS));
            let out = offline(&top, queue, args, false)
                .run(None, |_| {})
                .await?
                .stdout;
            for link in index_gitlinks(&out).map_err(|()| unreadable(&top))? {
                // Chemin à `\r` ou `\n` : refusé (les sorties ligne à ligne de git ne le diraient pas).
                if link.iter().any(|b| matches!(b, b'\r' | b'\n')) {
                    let message = format!("{}: submodule path with a line break", top.display());
                    return Err(err("git_hooks_unreadable", message));
                }
                let sub = top.join(path_of(link)?);
                match std::fs::symlink_metadata(sub.join(".git")) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => {
                        let message = format!("{}: {e}", sub.display());
                        return Err(err("git_hooks_unreadable", message));
                    }
                    Ok(_) => {}
                }
                let Some(l) = layout(&sub, queue).await? else {
                    continue;
                };
                if depth + 1 > SUBMODULE_DEPTH {
                    return Err(too_many_submodules());
                }
                count()?;
                if configs.insert(canonical(&l.gitdir)) {
                    let cmd = offline(&sub, queue, os_args(&CONFIG_LIST), false);
                    entries.extend(own_config(cmd, &sub).await?);
                }
                new_common(&l.common, &mut dirs, &mut modules);
                if hooks.insert((canonical(&l.gitdir), canonical(&l.top))) {
                    let mut args = vec![git_dir_arg(&l.gitdir)];
                    let rest = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
                    args.extend(os_args(&rest));
                    let out = offline(&l.top, queue, args, true).run(None, |_| {}).await?;
                    let dir = path_lines(&out.stdout, 1, &l.top)?.remove(0);
                    if canonical(&dir) != canonical(&l.common.join("hooks")) {
                        let rel = label(&l.top, common, workspace);
                        let prefix = format!("{rel}:core.hooksPath/");
                        let git_dirs = [l.gitdir.as_path(), l.common.as_path()];
                        dirs.push(HookDir::files(dir, prefix, Some(&l.top), &git_dirs));
                    }
                }
                trees.push((Some(l.gitdir), l.top, depth + 1));
            }
            continue;
        }
        let Some(m) = modules.pop() else {
            let git_dirs = configs.into_iter().chain(commons).collect();
            return Ok((entries, dirs, git_dirs));
        };
        if !configs.insert(canonical(&m)) {
            continue;
        }
        count()?;
        let failed = |e: v1::Error| {
            let message = format!("{}: {}", m.display(), e.message);
            err("git_hooks_unreadable", message)
        };
        let mut args = vec![git_dir_arg(&m)];
        args.extend(os_args(&CONFIG_LIST));
        entries.extend(
            own_config(offline(&m, queue, args, false), &m)
                .await
                .map_err(failed)?,
        );
        // Haut de l'arbre du module (`core.worktree`, résolu par git) : un `core.hooksPath` relatif se lit
        // de là, comme git quand il y entre ; sans arbre, le dossier du module.
        let mut args = vec![git_dir_arg(&m)];
        args.extend(os_args(&[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
        ]));
        let ran = offline(&m, queue, args, false).run(None, |_| {}).await;
        let top = module_top(ran.map(|out| out.stdout), &m)?;
        let cwd = if top.is_dir() { top } else { m.clone() };
        let top = cwd.clone();
        let mut args = vec![git_dir_arg(&m)];
        let rest = [
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--git-path",
            "hooks",
        ];
        args.extend(os_args(&rest));
        let out = offline(&cwd, queue, args, true)
            .run(None, |_| {})
            .await
            .map_err(failed)?;
        let mut lines = path_lines(&out.stdout, 2, &m)?.into_iter();
        let (c, dir) = (
            lines.next().unwrap_or_default(),
            lines.next().unwrap_or_default(),
        );
        new_common(&c, &mut dirs, &mut modules);
        if canonical(&dir) != canonical(&c.join("hooks")) {
            let rel = label(&m, common, workspace);
            let prefix = format!("{rel}:core.hooksPath/");
            dirs.push(HookDir::files(dir, prefix, Some(&top), &[&m, &c]));
        }
    }
}

/// Haut de l'arbre du module sans lien `m`, d'après son `rev-parse --show-toplevel`.
fn module_top(ran: Result<Vec<u8>, v1::Error>, m: &Path) -> Result<PathBuf, v1::Error> {
    match ran {
        Ok(out) => Ok(path_lines(&out, 1, m)?.remove(0)),
        // Module nu : ses crochets se lisent depuis lui (`warning:` possible avant, d'où `contains`).
        Err(e) if e.message.contains("must be run in a work tree") => Ok(m.to_path_buf()),
        // Toute autre panne refuse : une panne passagère ferait lire les crochets depuis la mauvaise base.
        Err(e) => Err(err(
            "git_hooks_unreadable",
            format!("{}: {}", m.display(), e.message),
        )),
    }
}

/// Chemins (octets) des liens de sous-module de `ls-files -s -z` ; enregistrement sans tabulation : `Err`.
fn index_gitlinks(out: &[u8]) -> Result<Vec<&[u8]>, ()> {
    let mut links = Vec::new();
    for record in out.split(|b| *b == 0) {
        if let Some(rest) = record.strip_prefix(b"160000 ") {
            let tab = rest.iter().position(|b| *b == b'\t').ok_or(())?;
            links.push(&rest[tab + 1..]);
        }
    }
    Ok(links)
}

fn too_many_submodules() -> v1::Error {
    err("git_hooks_unreadable", "too many submodules to check")
}

/// Chemin en octets : tel quel sous Unix ; ailleurs, UTF-8 ou refus.
fn path_of(bytes: &[u8]) -> Result<PathBuf, v1::Error> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        let text = std::str::from_utf8(bytes);
        let text = text.map_err(|_| err("git_hooks_unreadable", "submodule path is not UTF-8"))?;
        Ok(PathBuf::from(text))
    }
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
    /// Clé de transport locale (`is_transport`) : aucun git réseau, `git_trust_required`.
    pub no_net: bool,
}

impl Neutral {
    /// Ajoute `self` à `cmd`, les options de `packs` juste après la sous-commande.
    // ponytail: options de `packs` posées pour fetch, pull, ls-remote et push seulement ; une autre
    // sous-commande réseau (`remote update`, `submodule update`) devra les recevoir à son tour.
    pub(crate) fn apply(&self, cmd: &mut GitCmd) {
        cmd.no_net |= self.no_net;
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
        // Pousser vers un dépôt local lance ses crochets de réception, hors de toute neutralisation.
        if self.packs && option == Some("--receive-pack=git-receive-pack") {
            cmd.no_local_push = true;
        }
    }

    /// Environnement d'un git de J3 (`git::git_with`) : `config` par `GIT_CONFIG_*`, puis `env`. Sans
    /// `packs` : ces git ne vont pas au réseau.
    pub(crate) fn env(&self) -> Vec<(String, String)> {
        let mut env = super::exec::config_env(&self.env, &self.config);
        env.extend(self.env.iter().cloned());
        // Posé après `git::command` : aucun transport, même une récupération à la demande.
        if self.no_net {
            env.push(("GIT_ALLOW_PROTOCOL".to_owned(), String::new()));
        }
        env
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
        // Un `fetch` sans distant les parcourrait tous, et `--upload-pack` n'atteint pas leurs sous-processus.
        pair("fetch.all", "false"),
        // Un `gc --auto` ou une maintenance lancés par un fetch liraient la configuration locale
        // (`gc.recentObjectsHook`, tâches de maintenance) hors de toute neutralisation.
        pair("gc.auto", "0"),
        pair("maintenance.auto", "false"),
        // `status` parcourt un sous-module (un dépôt embarqué, jamais relevé) et lance sa configuration.
        pair("diff.ignoreSubmodules", "all"),
        // Aussi pour un sous-module : `core.fsmonitor` est lancé en lisant l'index.
        pair("core.fsmonitor", "false"),
    ];
    // Une récupération à la demande d'un clone partiel ne passe ni par `--upload-pack` ni par le relevé.
    let mut env = vec![("GIT_NO_LAZY_FETCH".to_owned(), "1".to_owned())];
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
    let mut no_net = false;
    for e in &c.keys {
        let (section, sub, name) = parts(&e.key);
        match (section.as_str(), sub, name.as_str()) {
            _ if is_transport(&e.key) => no_net = true,
            ("credential", _, "helper") | ("remote", Some(_), "uploadpack" | "receivepack") => {}
            // Refusées non approuvées (`Classified::unknown`) : jamais surchargées.
            ("include", None, "path")
            | ("includeif", Some(_), "path")
            | ("core", None, "worktree") => {}
            ("core", None, "sshcommand") => {
                // Voulu : remplace aussi un `GIT_SSH`/`GIT_SSH_COMMAND` hérité du démon (non approuvé seulement).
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
        no_net,
    }
}

/// Crochets coupés d'un git d'arrière-plan qui écrit, emplacement approuvé ou non (récupération périodique,
/// avance de la base) : `core.hooksPath` vers le dossier vide de Nyris, et `hook.<n>.enabled=false` pour
/// chaque crochet par configuration relevé (`core.hooksPath` ne l'arrête pas), et aucun sous-module parcouru.
pub(crate) fn hooks_off(c: &Classified) -> Vec<(String, String)> {
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let mut off = vec![
        pair("core.hooksPath", &git::no_hooks_dir().to_string_lossy()),
        // Sous-modules jamais parcourus : leur configuration n'est pas relevée.
        pair("submodule.recurse", "false"),
        pair("fetch.recurseSubmodules", "false"),
        pair("fetch.all", "false"),
    ];
    for e in c.keys.iter().chain(&c.global) {
        let (section, sub, name) = parts(&e.key);
        if let Some(hook) = sub.filter(|_| section == "hook" && name == "command") {
            let entry = (format!("hook.{hook}.enabled"), "false".to_owned());
            if !off.contains(&entry) {
                off.push(entry);
            }
        }
    }
    off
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
            partial: false,
            include_targets: Vec::new(),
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
            partial: false,
            include_targets: Vec::new(),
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
                partial: false,
                include_targets: Vec::new(),
                global,
            };
            let env = neutralize(&c).env;
            assert_eq!(env[0], ("GIT_NO_LAZY_FETCH".to_owned(), "1".to_owned()));
            env[1..].to_vec()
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
            partial: false,
            include_targets: Vec::new(),
            global: Vec::new(),
        };
        let n = neutralize(&c);
        let config = flat(&n);
        assert!(n.packs);
        assert_eq!(
            n.env[1..],
            [("GIT_PROXY_COMMAND".to_owned(), String::new())]
        );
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
        let out = read(
            &repo,
            Queue::Status,
            list.iter().map(OsString::from).collect(),
        )
        .await
        .unwrap();
        let all = parse_config_list(&out).unwrap();
        let inc = all.iter().find(|e| e.key == "diff.a.textconv").unwrap();
        assert_eq!((inc.scope.as_str(), inc.value.as_str()), ("local", "cat"));
        assert!(
            inc.origin.starts_with("file:") && inc.origin.ends_with("inclus"),
            "{inc:?}"
        );
        let c = classify(&repo, Queue::Status).await.unwrap();
        let keys: Vec<&str> = c.keys.iter().map(|e| e.key.as_str()).collect();
        // L'inclusion elle-même est relevée (refusée non approuvée), sa cible hachée.
        assert_eq!(keys, ["include.path", "diff.a.textconv"], "{c:?}");
        assert_eq!(c.unknown().unwrap().key, "include.path");
        let target = &c.hook_files[0];
        assert_eq!(target.0, "include:include.path=../inclus");
        assert_ne!(target.1, "absent");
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
        let c = classify(&outer, Queue::Status).await.unwrap();
        let keys: Vec<_> = c
            .keys
            .iter()
            .map(|e| (e.scope.as_str(), e.key.as_str()))
            .collect();
        assert_eq!(
            keys,
            [
                ("submodule", "core.editor"),
                ("submodule", "include.path"),
                ("submodule", "gpg.program")
            ]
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

    /// Dépôt `<dir>/<name>` (un commit), hors de tout autre dépôt.
    #[cfg(unix)]
    fn plain_repo(dir: &Path, name: &str) -> PathBuf {
        use crate::projects::test_git::sh_git;
        let r = dir.join(name);
        std::fs::create_dir_all(&r).unwrap();
        sh_git(&r, &["init", "-q", "-b", "main"]);
        sh_git(&r, &["commit", "-q", "--allow-empty", "-m", "init"]);
        r
    }

    #[cfg(unix)]
    fn submodule_keys(c: &Classified) -> Vec<String> {
        let keys = c.keys.iter().filter(|e| e.scope == "submodule");
        keys.map(|e| e.key.clone()).collect()
    }

    /// Sous-modules peuplés hors de `<common>/modules` : `.git` embarqué et fichier `.git` qui pointe
    /// ailleurs ; leur configuration et leurs crochets sont relevés.
    #[cfg(unix)]
    #[tokio::test]
    async fn embedded_and_gitfile_submodules_are_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let src = plain_repo(dir.path(), "src");
        let s = src.to_str().unwrap();
        sh_git(&outer, &["clone", "-q", s, "emb"]);
        let elsewhere = dir.path().join("ailleurs");
        let sep = format!("--separate-git-dir={}", elsewhere.display());
        sh_git(&outer, &["clone", "-q", &sep, s, "gf"]);
        sh_git(&outer, &["add", "emb", "gf"]);
        sh_git(
            &outer.join("emb"),
            &["config", "core.fsmonitor", "/x/marque"],
        );
        sh_git(&outer.join("gf"), &["config", "core.editor", "vi"]);
        std::fs::write(outer.join("emb/.git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();
        let c = classify(&outer, Queue::Status).await.unwrap();
        let keys = submodule_keys(&c);
        assert!(keys.contains(&"core.fsmonitor".to_owned()), "{keys:?}");
        assert!(keys.contains(&"core.editor".to_owned()), "{keys:?}");
        let hook = c
            .hooks
            .iter()
            .any(|h| h.ends_with("emb/.git/hooks/pre-commit"));
        assert!(hook, "{:?}", c.hooks);
    }

    /// Un dossier git de sous-module à `commondir` : configuration, crochets et `modules` lus dans le dossier
    /// commun, `config.worktree` dans le dossier git ; le `core.fsmonitor` hostile n'est jamais lancé.
    #[cfg(unix)]
    #[tokio::test]
    async fn commondir_and_worktree_config_are_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let src = plain_repo(dir.path(), "src");
        sh_git(&outer, &["clone", "-q", src.to_str().unwrap(), "emb"]);
        sh_git(&outer, &["add", "emb"]);
        let shared = plain_repo(dir.path(), "commun");
        let witness = dir.path().join("témoin");
        let mark = dir.path().join("marque.sh");
        std::fs::write(&mark, format!("#!/bin/sh\ntouch '{}'\n", witness.display())).unwrap();
        std::fs::set_permissions(&mark, std::fs::Permissions::from_mode(0o755)).unwrap();
        sh_git(
            &shared,
            &["config", "core.fsmonitor", mark.to_str().unwrap()],
        );
        std::fs::write(shared.join(".git/hooks/post-checkout"), "#!/bin/sh\n").unwrap();
        // `config.worktree` n'est lu par git qu'avec `extensions.worktreeConfig` (dossier commun).
        sh_git(&shared, &["config", "extensions.worktreeConfig", "true"]);
        let gitdir = outer.join("emb/.git");
        std::fs::write(gitdir.join("commondir"), "../../../commun/.git\n").unwrap();
        std::fs::write(gitdir.join("config.worktree"), "[core]\n\teditor = vi\n").unwrap();
        let c = classify(&outer, Queue::Status).await.unwrap();
        let keys = submodule_keys(&c);
        assert!(keys.contains(&"core.fsmonitor".to_owned()), "{keys:?}");
        assert!(keys.contains(&"core.editor".to_owned()), "{keys:?}");
        let hook = c.hooks.iter().any(|h| h.ends_with("hooks/post-checkout"));
        assert!(hook, "{:?}", c.hooks);
        assert!(!witness.exists(), "core.fsmonitor lancé");
        // Dossier commun introuvable : git n'y voit pas de dépôt, il n'y entre pas ; rien de relevé.
        std::fs::write(gitdir.join("commondir"), "../nulle-part\n").unwrap();
        let c = classify(&outer, Queue::Status).await.unwrap();
        assert!(submodule_keys(&c).is_empty(), "{:?}", c.keys);
    }

    /// Plus de `SUBMODULES_MAX` sous-modules peuplés (dépôts valides, au premier niveau) : refus ; jamais
    /// le plafond de profondeur qui joue ici.
    #[cfg(unix)]
    #[tokio::test]
    async fn too_many_submodules_fail_closed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        for i in 0..SUBMODULES_MAX {
            plain_repo(&outer, &format!("m{i:02}"));
        }
        sh_git(&outer, &["add", "."]);
        classify(&outer, Queue::Status).await.unwrap();
        plain_repo(&outer, "zz");
        sh_git(&outer, &["add", "zz"]);
        let e = classify(&outer, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable");
        assert!(e.message.contains("too many"), "{}", e.message);
    }

    /// Sous-modules imbriqués : 4 niveaux relevés, un 5e refusé.
    #[cfg(unix)]
    #[tokio::test]
    async fn submodule_depth_fails_closed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let mut chain = vec![outer.clone()];
        for i in 1..=5 {
            let parent = chain.last().unwrap().clone();
            chain.push(plain_repo(&parent, &format!("s{i}")));
        }
        // Liens de bas en haut, le 5e en dernier.
        for i in (1..4).rev() {
            sh_git(&chain[i], &["add", &format!("s{}", i + 1)]);
        }
        sh_git(&outer, &["add", "s1"]);
        classify(&outer, Queue::Status).await.unwrap();
        sh_git(&chain[4], &["add", "s5"]);
        let e = classify(&outer, Queue::Status).await.unwrap_err();
        assert!(e.message.contains("too many"), "{}", e.message);
    }

    /// Un `.git` vide n'est pas un dépôt pour git : non peuplé, jamais de remontée au dépôt parent.
    #[cfg(unix)]
    #[tokio::test]
    async fn empty_dot_git_is_not_populated() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::create_dir_all(outer.join("m/.git")).unwrap();
        let info = "160000,4b825dc642cb6eb9a060e54bf8d69288fbee4904,m";
        sh_git(&outer, &["update-index", "--add", "--cacheinfo", info]);
        classify(&outer, Queue::Status).await.unwrap();
    }

    /// Deux dossiers git d'un même dossier commun (un clone et son worktree) : le `config.worktree` de
    /// chacun est relevé.
    #[cfg(unix)]
    #[tokio::test]
    async fn each_worktree_config_is_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let a = plain_repo(&outer, "a");
        sh_git(&a, &["worktree", "add", "-q", "-b", "b", "../b"]);
        sh_git(&a, &["config", "extensions.worktreeConfig", "true"]);
        sh_git(&a, &["config", "--worktree", "core.fsmonitor", "/x/marque"]);
        sh_git(&outer, &["add", "a", "b"]);
        let c = classify(&outer, Queue::Status).await.unwrap();
        let hostile = c.keys.iter().find(|e| e.key == "core.fsmonitor");
        let hostile = hostile.unwrap_or_else(|| panic!("{:?}", c.keys));
        assert!(
            hostile.origin.ends_with("/a/.git/config.worktree"),
            "{}",
            hostile.origin
        );
    }

    /// `.git` et `commondir` lus entiers, comme git : fin de ligne CR/LF tolérée ; une autre ligne (que git
    /// garderait dans le chemin) fait refuser, jamais lire la première seule.
    #[cfg(unix)]
    #[tokio::test]
    async fn gitfile_and_commondir_read_whole() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        // Dossiers git sans arbre propre : l'arbre est celui du fichier `.git` qui les désigne.
        let bare = |path: &Path| {
            std::fs::create_dir_all(path).unwrap();
            sh_git(path, &["init", "-q", "--bare"]);
            sh_git(path, &["config", "core.bare", "false"]);
        };
        bare(&dir.path().join("bon.git"));
        bare(&dir.path().join("bon.git\nX"));
        sh_git(
            &dir.path().join("bon.git\nX"),
            &["config", "core.editor", "HOSTILE"],
        );
        let sub = outer.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let info = "160000,4b825dc642cb6eb9a060e54bf8d69288fbee4904,sub";
        sh_git(&outer, &["update-index", "--add", "--cacheinfo", info]);
        std::fs::write(sub.join(".git"), "gitdir: ../../bon.git\r\n").unwrap();
        classify(&outer, Queue::Status).await.unwrap();
        std::fs::write(sub.join(".git"), "gitdir: ../../bon.git\nX\n").unwrap();
        let e = classify(&outer, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable");
        // `commondir` : idem.
        let wt = dir.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(wt.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(wt.join("commondir"), "../bon.git\nX\n").unwrap();
        std::fs::write(sub.join(".git"), "gitdir: ../../wt\n").unwrap();
        let e = classify(&outer, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable");
        std::fs::write(wt.join("commondir"), "../bon.git\n").unwrap();
        classify(&outer, Queue::Status).await.unwrap();
    }

    /// `core.hooksPath` d'un sous-module résolu par git (`config.worktree` gagnant) : ses crochets sont ceux
    /// de l'empreinte.
    #[cfg(unix)]
    #[tokio::test]
    async fn submodule_hooks_path_resolved_by_git() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = plain_repo(&outer, "sub");
        sh_git(&outer, &["add", "sub"]);
        sh_git(&sub, &["config", "extensions.worktreeConfig", "true"]);
        sh_git(&sub, &["config", "core.hooksPath", "benin"]);
        sh_git(&sub, &["config", "--worktree", "core.hooksPath", "hostile"]);
        for d in ["benin", "hostile"] {
            std::fs::create_dir(sub.join(d)).unwrap();
            std::fs::write(sub.join(d).join("pre-commit"), "#!/bin/sh\n").unwrap();
        }
        let c = classify(&outer, Queue::Status).await.unwrap();
        assert!(
            hashed_dir(&c, "core.hooksPath", "hostile"),
            "{:?}",
            c.hook_files
        );
        assert!(
            !hashed_dir(&c, "core.hooksPath", "benin"),
            "{:?}",
            c.hook_files
        );
    }

    /// Chaque défense du relevé, prise seule : aucun transport, aucune récupération à la demande, pas de
    /// `core.fsmonitor`, crochets coupés, index clairsemé jamais développé.
    #[test]
    fn offline_is_inert() {
        let cmd = offline(Path::new("/"), Queue::Status, Vec::new(), false);
        assert!(cmd.no_net);
        assert!(cmd.env.contains(&("GIT_NO_LAZY_FETCH".into(), "1".into())));
        assert!(
            cmd.config
                .contains(&("core.fsmonitor".into(), "false".into()))
        );
        let no_hooks = git::no_hooks_dir().to_string_lossy().into_owned();
        assert!(cmd.config.contains(&("core.hooksPath".into(), no_hooks)));
        assert!(LS_GITLINKS.contains(&"--sparse"));
        // `--git-path hooks` seul voit le `core.hooksPath` du dépôt ; le reste reste hors ligne.
        let hooks = offline(Path::new("/"), Queue::Status, Vec::new(), true);
        assert!(hooks.no_net && !hooks.config.iter().any(|(k, _)| k == "core.hooksPath"));
    }

    /// A1 : `HEAD` lien symbolique pendant (références tassées) : git y voit un dépôt, le relevé aussi.
    #[cfg(unix)]
    #[tokio::test]
    async fn symlinked_head_submodule_is_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = plain_repo(&outer, "sub");
        sh_git(&outer, &["add", "sub"]);
        sh_git(&sub, &["config", "core.fsmonitor", "/x/marque"]);
        sh_git(&sub, &["pack-refs", "--all"]);
        let head = sub.join(".git/HEAD");
        std::fs::remove_file(&head).unwrap();
        std::os::unix::fs::symlink("refs/heads/main", &head).unwrap();
        let c = classify(&outer, Queue::Status).await.unwrap();
        assert!(
            submodule_keys(&c).contains(&"core.fsmonitor".to_owned()),
            "{:?}",
            c.keys
        );
    }

    /// Le dossier `rel` de l'arbre `top` (haché par son chemin seul, erratum J5a T8) est dans l'empreinte de
    /// `c`, sous l'étiquette `label`.
    #[cfg(unix)]
    fn hashed_dir(c: &Classified, label: &str, rel: &str) -> bool {
        let want = format!("dir:{rel}");
        c.hook_files
            .iter()
            .any(|(l, v)| l.contains(label) && *v == want)
    }

    /// A2 : `core.hooksPath` relatif et `core.worktree` ailleurs : git lance les crochets depuis l'arbre
    /// (`ailleurs/hk`), c'est lui qui est dans l'empreinte.
    #[cfg(unix)]
    #[tokio::test]
    async fn hooks_path_relative_to_core_worktree() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = plain_repo(&outer, "sub");
        sh_git(&outer, &["add", "sub"]);
        let elsewhere = dir.path().join("ailleurs");
        for d in [sub.join("hk"), elsewhere.join("hk")] {
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("pre-commit"), "#!/bin/sh\n").unwrap();
        }
        sh_git(&sub, &["config", "core.hooksPath", "hk"]);
        sh_git(
            &sub,
            &["config", "core.worktree", elsewhere.to_str().unwrap()],
        );
        let c = classify(&outer, Queue::Status).await.unwrap();
        // Résolu sous l'arbre `ailleurs` (son haut) : chemin seul ; `sub/hk`, hors de cet arbre, serait haché
        // par contenu.
        assert!(hashed_dir(&c, "core.hooksPath", "hk"), "{:?}", c.hook_files);
    }

    /// A3 : deux liens, un même dossier git, `core.hooksPath` relatif : chaque arbre a ses crochets, tous
    /// deux dans l'empreinte.
    #[cfg(unix)]
    #[tokio::test]
    async fn shared_gitdir_hooks_per_tree() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let x = dir.path().join("x.git");
        std::fs::create_dir(&x).unwrap();
        sh_git(&x, &["init", "-q", "--bare"]);
        sh_git(&x, &["config", "core.bare", "false"]);
        sh_git(&x, &["config", "core.hooksPath", "hk"]);
        for name in ["a", "b"] {
            let tree = outer.join(name);
            std::fs::create_dir_all(tree.join("hk")).unwrap();
            std::fs::write(tree.join(".git"), format!("gitdir: {}\n", x.display())).unwrap();
            std::fs::write(tree.join("hk/pre-commit"), "#!/bin/sh\n").unwrap();
            let info = format!("160000,4b825dc642cb6eb9a060e54bf8d69288fbee4904,{name}");
            sh_git(&outer, &["update-index", "--add", "--cacheinfo", &info]);
        }
        let c = classify(&outer, Queue::Status).await.unwrap();
        for name in ["a", "b"] {
            let label = format!("{name}:core.hooksPath");
            assert!(
                hashed_dir(&c, &label, "hk"),
                "{name}/hk : {:?}",
                c.hook_files
            );
        }
    }

    /// F1 : un chemin que git rend avec un `\n` ou `\r` final n'est jamais tronqué vers un voisin leurre.
    #[cfg(unix)]
    #[tokio::test]
    async fn trailing_line_break_paths_fail_closed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let unreadable = |r: Result<Classified, v1::Error>| match r {
            Err(e) => assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message),
            Ok(c) => panic!("accepté : {:?}", c.hook_files),
        };
        // a. Lien `sub\n` (fichier `.git` vers un dossier git), leurre `sub` à côté.
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let g = dir.path().join("g");
        std::fs::create_dir(&g).unwrap();
        sh_git(&g, &["init", "-q", "--bare"]);
        sh_git(&g, &["config", "core.bare", "false"]);
        let lf = outer.join("sub\n");
        std::fs::create_dir(&lf).unwrap();
        std::fs::write(lf.join(".git"), format!("gitdir: {}\n", g.display())).unwrap();
        std::fs::create_dir(outer.join("sub")).unwrap();
        let info = "160000,4b825dc642cb6eb9a060e54bf8d69288fbee4904,sub\n";
        sh_git(&outer, &["update-index", "--add", "--cacheinfo", info]);
        unreadable(classify(&outer, Queue::Status).await);
        // b. `core.worktree` qui finit par `\n`, leurre `w` ; `core.hooksPath` relatif.
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = plain_repo(&outer, "sub2");
        sh_git(&outer, &["add", "sub2"]);
        for w in ["w", "w\n"] {
            std::fs::create_dir_all(dir.path().join(w).join("hk")).unwrap();
        }
        let tree = format!("{}\n", dir.path().join("w").display());
        sh_git(&sub, &["config", "core.worktree", &tree]);
        sh_git(&sub, &["config", "core.hooksPath", "hk"]);
        unreadable(classify(&outer, Queue::Status).await);
        // c. `core.hooksPath` à `\n` final dans un sous-module, à `\r` final au premier niveau.
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = plain_repo(&outer, "sub");
        sh_git(&outer, &["add", "sub"]);
        sh_git(&sub, &["config", "core.hooksPath", "hk\n"]);
        unreadable(classify(&outer, Queue::Status).await);
        sh_git(&sub, &["config", "--unset", "core.hooksPath"]);
        classify(&outer, Queue::Status).await.unwrap();
        sh_git(&outer, &["config", "core.hooksPath", "hk\r"]);
        unreadable(classify(&outer, Queue::Status).await);
    }

    /// F2 : module sans lien (`<commun>/modules/m`), `core.hooksPath` relatif : lu depuis son arbre
    /// (`core.worktree`), comme git quand il y entre.
    #[cfg(unix)]
    #[tokio::test]
    async fn unlinked_module_hooks_from_its_tree() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let src = plain_repo(dir.path(), "src");
        let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
        sh_git(
            &outer,
            &[&add[..], &[src.to_str().unwrap(), "sub"]].concat(),
        );
        sh_git(&outer, &["rm", "-q", "--cached", "sub"]);
        let sub = outer.join("sub");
        sh_git(&sub, &["config", "core.hooksPath", "hk"]);
        std::fs::create_dir(sub.join("hk")).unwrap();
        std::fs::write(sub.join("hk/pre-commit"), "#!/bin/sh\n").unwrap();
        let c = classify(&outer, Queue::Status).await.unwrap();
        assert!(hashed_dir(&c, "core.hooksPath", "hk"), "{:?}", c.hook_files);
    }

    /// Liens de sous-module lus en octets dans `ls-files -s -z` (aussi sous macOS).
    #[test]
    fn index_gitlinks_keep_bytes() {
        let out = b"100644 aaaa 0\tf\x00160000 bbbb 0\tn\xff\x00160000 cccc 0\td/s\x00";
        let links = index_gitlinks(out).unwrap();
        assert_eq!(links, [&b"n\xff"[..], &b"d/s"[..]]);
        assert!(index_gitlinks(b"160000 bbbb 0 sans-tab\x00").is_err());
    }

    /// Un lien de sous-module au nom hors UTF-8 est relevé, jamais sauté (Linux : macOS refuse ces noms).
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn non_utf8_submodule_is_read() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = outer.join(std::ffi::OsStr::from_bytes(b"n\xff"));
        std::fs::create_dir(&sub).unwrap();
        sh_git(&sub, &["init", "-q", "-b", "main"]);
        sh_git(&sub, &["commit", "-q", "--allow-empty", "-m", "init"]);
        sh_git(&sub, &["config", "core.fsmonitor", "/x/marque"]);
        std::fs::write(sub.join(".git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();
        sh_git(&outer, &["add", "-A"]);
        let c = classify(&outer, Queue::Status).await.unwrap();
        assert!(submodule_keys(&c).contains(&"core.fsmonitor".to_owned()));
        assert!(
            c.hooks.iter().any(|h| h.ends_with("hooks/pre-commit")),
            "{:?}",
            c.hooks
        );
    }

    /// G2 : le même sous-module hors UTF-8 avec une inclusion relative : refusé, jamais haché sous un
    /// dossier déformé (Linux : macOS refuse ces noms).
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn non_utf8_submodule_include_refuses() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let outer = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = outer.join(std::ffi::OsStr::from_bytes(b"n\xff"));
        std::fs::create_dir(&sub).unwrap();
        sh_git(&sub, &["init", "-q", "-b", "main"]);
        sh_git(&sub, &["commit", "-q", "--allow-empty", "-m", "init"]);
        sh_git(&sub, &["config", "include.path", "x.cfg"]);
        sh_git(&outer, &["add", "-A"]);
        let e = classify(&outer, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
    }

    /// B2 : cible d'inclusion par `/proc/self/cwd` (lue par le démon dans son propre contexte, par git dans
    /// l'arbre) : jamais hachée, `git_hooks_unreadable`.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn proc_hop_include_never_hashed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let link = dir.path().join("l");
        std::os::unix::fs::symlink("/proc/self/cwd", &link).unwrap();
        let target = link.join("x.cfg");
        sh_git(&repo, &["config", "include.path", target.to_str().unwrap()]);
        let e = classify(&repo, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
    }

    /// G1 : seul un module nu (« must be run in a work tree », même après un `warning:`) retombe sur `m` ;
    /// toute autre panne de `--show-toplevel` refuse (une panne passagère ferait lire les crochets depuis
    /// la mauvaise base).
    #[test]
    fn module_top_fails_closed() {
        let m = Path::new("/d/modules/m");
        let bare = "warning: core.bare and core.worktree do not make sense\n\
                    fatal: this operation must be run in a work tree";
        assert_eq!(module_top(Err(err("git_failed", bare)), m).unwrap(), m);
        for other in [
            "fatal: Invalid path '/w': Permission denied",
            "git timed out",
        ] {
            let e = module_top(Err(err("git_failed", other)), m).unwrap_err();
            assert_eq!(e.code, "git_hooks_unreadable", "{other}");
            assert!(e.message.contains(other), "{}", e.message);
        }
        assert_eq!(
            module_top(Ok(b"/w\n".to_vec()), m).unwrap(),
            Path::new("/w")
        );
    }

    /// G2 : l'origine d'une inclusion se lit strictement (sa cible se résout depuis elle) ; celle d'une
    /// autre clé reste affichée `lossy`.
    #[test]
    fn include_origin_must_be_utf8() {
        let include = b"local\0file:n\xff/.git/config\0include.path\nx.cfg\0";
        assert!(parse_config_list(include).is_none());
        let global = b"global\0file:/h/n\xff/.gitconfig\0include.path\nx.cfg\0";
        assert!(parse_config_list(global).is_some(), "portée de confiance");
        let other = b"local\0file:n\xff/.git/config\0core.editor\nvi\0";
        let list = parse_config_list(other).unwrap();
        assert_eq!(list[0].origin, "file:n\u{fffd}/.git/config");
    }

    /// G2 : un sous-module à un chemin hors UTF-8 (origine relative de git, rendue absolue ici) : une
    /// inclusion refuse, une autre clé passe.
    #[cfg(unix)]
    #[test]
    fn include_under_non_utf8_dir_refuses() {
        use std::os::unix::ffi::OsStrExt;
        let cwd = Path::new(std::ffi::OsStr::from_bytes(b"/top/n\xff"));
        let e = absolute_origin(
            cwd,
            entry_at("local", "file:.git/config", "include.path", "x"),
        );
        assert_eq!(e.unwrap_err().code, "git_hooks_unreadable");
        let e = absolute_origin(
            cwd,
            entry_at("local", "file:.git/config", "core.editor", "vi"),
        );
        assert_eq!(e.unwrap().scope, "submodule");
    }

    /// Chemin d'index pris octet pour octet.
    #[cfg(unix)]
    #[test]
    fn path_of_keeps_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let p = path_of(b"a/n\xff").unwrap();
        assert_eq!(p.as_os_str().as_bytes(), b"a/n\xff");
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

    /// Erratum J5a T8 : un `core.hooksPath` dans l'arbre (husky v4–v8, `.husky`) n'est haché que par son
    /// chemin, changer `.husky/pre-commit` ne redemande rien ; un crochet de `.git/hooks` changé, si.
    #[cfg(unix)]
    #[tokio::test]
    async fn in_tree_hooks_hashed_by_path_only() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let r = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::create_dir_all(r.join(".husky")).unwrap();
        std::fs::write(r.join(".husky/pre-commit"), "npm test\n").unwrap();
        sh_git(&r, &["config", "core.hooksPath", ".husky"]);
        let hash = async || classify(&r, Queue::Status).await.unwrap().hash();
        let before = hash().await;
        std::fs::write(r.join(".husky/pre-commit"), "npm run lint\n").unwrap();
        assert_eq!(hash().await, before, ".husky/pre-commit changé : redemandé");
        // husky v9 : `.husky/_`, ignoré, chemin seul aussi.
        std::fs::create_dir_all(r.join(".husky/_")).unwrap();
        std::fs::write(r.join(".husky/_/pre-commit"), "a\n").unwrap();
        sh_git(&r, &["config", "core.hooksPath", ".husky/_"]);
        let v9 = hash().await;
        std::fs::write(r.join(".husky/_/pre-commit"), "b\n").unwrap();
        assert_eq!(hash().await, v9, ".husky/_/pre-commit changé : redemandé");
        sh_git(&r, &["config", "core.hooksPath", ".husky"]);
        std::fs::write(r.join(".git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();
        let with_git_hook = hash().await;
        assert_ne!(with_git_hook, before, ".git/hooks/pre-commit ajouté");
        std::fs::write(r.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 1\n").unwrap();
        assert_ne!(hash().await, with_git_hook, ".git/hooks/pre-commit changé");
    }

    /// Un `core.hooksPath` dans un dossier git imbriqué (composant `.git`, atteint directement ou par un
    /// lien) n'est pas l'arbre : son contenu est haché comme celui de `.git/hooks`.
    #[cfg(unix)]
    #[tokio::test]
    async fn nested_git_hooks_path_hashed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let r = repo(dir.path());
        set_env(isolated_env(dir.path()));
        for d in ["sub/.git/hooks", "sub/.git/x"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        std::os::unix::fs::symlink("sub/.git/x", r.join(".husky")).unwrap();
        for (path, hook) in [
            ("sub/.git/hooks", "sub/.git/hooks/pre-commit"),
            (".husky", "sub/.git/x/pre-commit"),
        ] {
            sh_git(&r, &["config", "core.hooksPath", path]);
            std::fs::write(r.join(hook), "a\n").unwrap();
            let before = classify(&r, Queue::Status).await.unwrap().hash();
            std::fs::write(r.join(hook), "b\n").unwrap();
            let after = classify(&r, Queue::Status).await.unwrap().hash();
            assert_ne!(after, before, "{path} : crochet changé, non redemandé");
        }
    }

    /// Un `core.hooksPath` sous le dossier git d'un sous-module au nom inhabituel (`gitstore`, sans
    /// composant `.git`), relevé par le relevé des sous-modules, n'est pas l'arbre : contenu haché.
    #[cfg(unix)]
    #[tokio::test]
    async fn survey_git_dir_hooks_path_hashed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let r = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let store = r.join("gitstore");
        let sep = format!("--separate-git-dir={}", store.display());
        sh_git(&r, &["init", "-q", &sep, "sub"]);
        let sub = r.join("sub");
        sh_git(
            &sub,
            &["commit", "-q", "--allow-empty", "--no-verify", "-m", "s"],
        );
        let head = std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&sub)
            .envs(isolated_env(dir.path()))
            .env("HOME", dir.path())
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap();
        let head = String::from_utf8(head.stdout).unwrap();
        let info = format!("160000,{},sub", head.trim());
        sh_git(&r, &["update-index", "--add", "--cacheinfo", &info]);
        // `gitstore/x`, pas `gitstore/hooks` : ce dernier est déjà haché comme crochets nommés du module.
        std::fs::create_dir_all(store.join("x")).unwrap();
        std::fs::write(store.join("x/pre-commit"), "a\n").unwrap();
        sh_git(&r, &["config", "core.hooksPath", "gitstore/x"]);
        let before = classify(&r, Queue::Status).await.unwrap().hash();
        std::fs::write(store.join("x/pre-commit"), "b\n").unwrap();
        let after = classify(&r, Queue::Status).await.unwrap().hash();
        assert_ne!(
            after, before,
            "crochet sous gitstore changé : non redemandé"
        );
    }

    /// Un `core.hooksPath` dans un dossier git que rien ne relève (dépôt imbriqué au dossier git séparé,
    /// dépôt nu de fixtures) : git le dit dans un dossier git (`--is-inside-git-dir`), contenu haché.
    #[cfg(unix)]
    #[tokio::test]
    async fn unsurveyed_git_dir_hooks_path_hashed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let r = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sep = format!("--separate-git-dir={}", r.join("store2").display());
        sh_git(&r, &["init", "-q", &sep, "nested"]);
        sh_git(&r, &["init", "-q", "--bare", "fixtures/remote.git"]);
        // Fichier `.git` cassé dans un ancêtre (git : « not a git repository: (null) ») ; dépôt imbriqué
        // réel au-dessus du dossier de crochets (git : `false`, sa découverte s'arrête à son `.git`).
        std::fs::create_dir_all(r.join("store2/a")).unwrap();
        std::fs::write(r.join("store2/a/.git"), "gitdir: /nonexistent/zz\n").unwrap();
        sh_git(&r, &["init", "-q", "store2/z"]);
        let mut silent = Vec::new();
        for path in [
            "store2/x",
            "fixtures/remote.git/x",
            "store2/a/x",
            "store2/z",
        ] {
            std::fs::create_dir_all(r.join(path)).unwrap();
            let hook = r.join(path).join("pre-commit");
            std::fs::write(&hook, "a\n").unwrap();
            sh_git(&r, &["config", "core.hooksPath", path]);
            let before = classify(&r, Queue::Status).await.unwrap().hash();
            std::fs::write(&hook, "b\n").unwrap();
            if classify(&r, Queue::Status).await.unwrap().hash() == before {
                silent.push(path);
            }
        }
        assert!(
            silent.is_empty(),
            "crochet changé, non redemandé : {silent:?}"
        );
    }

    /// Une entrée liée d'un `core.hooksPath` dans l'arbre est hachée par contenu, quelle que soit sa cible
    /// (sous `.git`, dans le `.git` d'un dépôt imbriqué, hors de l'arbre, ou dans l'arbre) : git lance la
    /// cible, qu'un diff ne montre pas. Un fichier ordinaire reste haché par chemin seulement.
    #[cfg(unix)]
    #[tokio::test]
    async fn in_tree_hook_links_hashed() {
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let r = repo(dir.path());
        set_env(isolated_env(dir.path()));
        for d in [".husky", ".git/evil", "sub/.git/evil", "scripts"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        let outside = dir.path().join("outside");
        let targets = [
            ("pre-commit", r.join(".git/evil/pre-commit")),
            ("pre-push", r.join("sub/.git/evil/pre-push")),
            ("commit-msg", outside),
            ("post-merge", r.join("scripts/lint")),
        ];
        for (name, target) in &targets {
            std::fs::write(target, "a\n").unwrap();
            symlink(target, r.join(".husky").join(name)).unwrap();
        }
        std::fs::write(r.join(".husky/pre-rebase"), "a\n").unwrap();
        sh_git(&r, &["config", "core.hooksPath", ".husky"]);
        let hash = async || classify(&r, Queue::Status).await.unwrap().hash();
        let mut last = hash().await;
        std::fs::write(r.join(".husky/pre-rebase"), "b\n").unwrap();
        assert_eq!(hash().await, last, "fichier ordinaire : chemin seul");
        for (name, target) in &targets {
            std::fs::write(target, "b\n").unwrap();
            let now = hash().await;
            assert_ne!(now, last, "cible de {name} changée : non redemandé");
            last = now;
        }
    }
}
