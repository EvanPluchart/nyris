//! Dossiers partagés et fichiers copiés (`.worktreeinclude`) dans un nouvel espace.
//!
//! Règles d'Orca (MIT, commit `aa011193`, `src/main/ipc/worktrees/linked-paths/worktree-symlinks.ts` et
//! `src/main/git/worktrees/content-paths/worktree-include-file.ts`), code écrit pour Nyris.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::config;
use super::git::{self, Mode};

/// Plafond de ce que `copy_includes` copie : octets et entrées (fichiers, dossiers, liens).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget {
    pub bytes: u64,
    pub entries: u64,
}

pub(crate) const BUDGET: Budget = Budget {
    bytes: 2 << 30,
    entries: 50_000,
};

/// `p` en chemin relatif sûr, séparé par `/`. Refusés : absolu, `..`, `.`, vide, `.git` ; `:` où que ce soit
/// (lecteur, flux NTFS, magie de pathspec) ; et partout, pour les mêmes noms sous Windows, un segment qui finit
/// par `.` ou une espace (Win32 les ôte) ou un nom court `git~N`.
pub(crate) fn safe_relative(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    let p = p.strip_prefix("./").unwrap_or(&p).trim_end_matches('/');
    let bad = |s: &str| {
        let b = s.as_bytes();
        // En octets : `s[..4]` couperait un caractère (`abcé`) et paniquerait.
        let short = b.len() > 4
            && b[..4].eq_ignore_ascii_case(b"git~")
            && b[4..].iter().all(u8::is_ascii_digit);
        matches!(s, "" | "." | "..")
            || s.eq_ignore_ascii_case(".git")
            || s.ends_with(['.', ' '])
            || short
    };
    // Absolu (`/`, `//serveur` venu de `\\`) : un segment vide en tête.
    (!p.contains(':') && !p.split('/').any(bad)).then(|| p.to_owned())
}

/// Les 100 premiers chemins sûrs de `list`, sans doublon.
pub(crate) fn shared_dirs(list: &[String]) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for d in list.iter().filter_map(|d| safe_relative(d)) {
        if dirs.len() == 100 {
            break;
        }
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// Dossiers partagés que déclare le fichier du checkout principal `repo` ; illisible ou invalide : aucun.
pub(crate) fn declared(repo: &Path) -> Vec<String> {
    let file = config::read(repo).and_then(Result::ok).unwrap_or_default();
    shared_dirs(&file.shared_directories)
}

/// Clé d'`extra_json` où la création retient ses dossiers partagés : l'import d'Orca range là les clés
/// qu'il ne consomme pas, et Orca n'a pas celle-ci.
const LINKS_KEY: &str = "nyrisSharedLinks";

/// `extra_json` d'un espace créé avec les dossiers partagés `dirs`.
pub(crate) fn links_json(dirs: &[String]) -> String {
    serde_json::json!({ LINKS_KEY: dirs }).to_string()
}

/// Dossiers partagés retenus par `extra_json`, chacun relu par `safe_relative` (la colonne vient aussi
/// d'Orca).
pub(crate) fn remembered(extra_json: &str) -> Vec<String> {
    let extra: serde_json::Value = serde_json::from_str(extra_json).unwrap_or_default();
    let list = extra[LINKS_KEY]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    list.iter()
        .filter_map(|d| d.as_str().and_then(safe_relative))
        .collect()
}

/// `rel` ignoré par git dans `primary`. Suivi, inconnu, ou au-delà d'un lien (git refuse) : non.
// ponytail: un git par chemin, 100 dossiers et 1000 entrées au plus ; `--stdin` si c'est trop lent.
async fn ignored(primary: &Path, rel: &str) -> bool {
    let operands = [OsStr::new(rel)];
    // `check-ignore` refuse la magie `literal` (`--literal-pathspecs` : erreur 128) et ne développe ni `*`
    // ni `?` ; seul `:` en tête ferait d'un chemin une pathspec, et `safe_relative` le refuse.
    git::git(primary, &["check-ignore", "-q"], &operands, Mode::Read)
        .await
        .is_ok()
}

/// `rel` (séparé par `/`) sous `root`, joint segment par segment : aucun `/` mêlé aux `\` de Windows.
/// Hors de `root` (un segment `C:x` remplace tout le chemin sous Windows) : `None`, seconde garde après
/// `safe_relative`.
fn under(root: &Path, rel: &str) -> Option<PathBuf> {
    let path = rel
        .split('/')
        .fold(root.to_path_buf(), |p, part| p.join(part));
    path.starts_with(root).then_some(path)
}

/// `rel` sous `root` passe par un lien : écrire là irait ailleurs (dans le checkout principal, peut-être).
fn through_link(root: &Path, rel: &str) -> bool {
    let mut at = root.to_path_buf();
    let parents = rel.split('/').collect::<Vec<_>>();
    parents[..parents.len() - 1].iter().any(|part| {
        at.push(part);
        at.symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
    })
}

fn push(warnings: &mut Vec<String>, code: &str) {
    if !warnings.iter().any(|w| w == code) {
        warnings.push(code.into());
    }
}

/// Lie dans `worktree` chaque dossier `dirs` du checkout principal `primary` : source existante et ignorée
/// par git, cible absente. Rend les avertissements.
pub(crate) async fn link_shared(primary: &Path, worktree: &Path, dirs: &[String]) -> Vec<String> {
    let mut warnings = Vec::new();
    for rel in dirs {
        let (Some(source), Some(target)) = (under(primary, rel), under(worktree, rel)) else {
            continue;
        };
        // Absente : normal dans un clone neuf.
        if !source.is_dir() {
            continue;
        }
        // Lien dans le checkout principal (le dossier lui-même ou un parent) : il mènerait hors du dépôt.
        let source_link = source
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        if source_link || through_link(primary, rel) {
            tracing::warn!(
                rel,
                "dossier partagé lié ailleurs dans le checkout principal : pas de lien"
            );
            push(&mut warnings, "shared_dir_link_failed");
            continue;
        }
        if !ignored(primary, rel).await {
            tracing::warn!(rel, "dossier partagé suivi par git : pas de lien");
            push(&mut warnings, "shared_dir_not_ignored");
            continue;
        }
        if target.symlink_metadata().is_ok() {
            continue;
        }
        let made = if through_link(worktree, rel) {
            Err(std::io::Error::other("path goes through a link"))
        } else {
            std::fs::create_dir_all(target.parent().unwrap_or(worktree))
                .and_then(|()| link_dir(&source, &target))
        };
        if let Err(e) = made {
            tracing::warn!(rel, "dossier partagé non lié : {e}");
            push(&mut warnings, "shared_dir_link_failed");
        }
    }
    warnings
}

#[cfg(unix)]
pub(crate) fn link_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

/// Lien symbolique (droit de développeur), sinon jonction.
#[cfg(windows)]
pub(crate) fn link_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(source, target).or_else(|_| junction(source, target))
}

/// Jonction par `mklink /J` : std n'en crée pas, et `cmd` est la seule commande hors git permise (C20) ;
/// `DeviceIoControl` demanderait `windows-sys` au démon.
#[cfg(windows)]
fn junction(source: &Path, target: &Path) -> std::io::Result<()> {
    let (s, t) = (source.to_string_lossy(), target.to_string_lossy());
    // `cmd` relit la ligne : un de ces caractères dans un chemin du dépôt y glisserait une commande.
    if [&s, &t]
        .iter()
        .any(|p| p.contains(['&', '|', '<', '>', '^', '%', '"', '!']))
    {
        return Err(std::io::Error::other("path unsafe for mklink"));
    }
    // Celui du système, pas un `cmd.exe` posé à côté du démon ; `/d` : sans la commande `AutoRun`.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let cmd = Path::new(&system).join("System32").join("cmd.exe");
    let mut mklink = std::process::Command::new(cmd);
    crate::agents::token::scrub_nyris_env(&mut mklink);
    let status = mklink
        .args(["/d", "/c", "mklink", "/J"])
        .args([target, source])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("mklink /J: {status}")))
    }
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// Le lien au chemin `rel` de `worktree`, seul juge de « ce lien est le nôtre » : `None` s'il n'y en a pas ;
/// `Some(true)` s'il mène au dossier `rel` du checkout principal `primary` ; `Some(false)` s'il mène
/// ailleurs ou s'il est atteint à travers un autre lien.
pub(crate) fn our_link(primary: &Path, worktree: &Path, rel: &str) -> Option<bool> {
    let (source, target) = (under(primary, rel)?, under(worktree, rel)?);
    if !is_link(&target) {
        return None;
    }
    if through_link(worktree, rel) {
        return Some(false);
    }
    // Même cible écrite autrement (`\\?\` de Windows, casse) : les deux chemins résolus.
    let to = std::fs::read_link(&target);
    let resolved = |p: &Path| dunce::canonicalize(p).ok();
    Some(to.is_ok_and(|to| {
        to == source || resolved(&to).is_some_and(|to| Some(to) == resolved(&source))
    }))
}

/// Retire de `worktree` les liens `dirs` qui sont les nôtres (`our_link`), sans jamais suivre : un vrai
/// dossier, ou un lien qui mène ailleurs, reste (`links_left` le dira). Rend ceux retirés.
pub(crate) fn unlink_shared(primary: &Path, worktree: &Path, dirs: &[String]) -> Vec<String> {
    let mut unlinked = Vec::new();
    for rel in dirs {
        match our_link(primary, worktree, rel) {
            None => continue,
            Some(false) => {
                tracing::warn!(rel, "lien partagé qui mène ailleurs : laissé");
                continue;
            }
            Some(true) => {}
        }
        let Some(target) = under(worktree, rel) else {
            continue;
        };
        // Sous Windows, un lien de dossier ou une jonction part par `remove_dir`, qui ne suit pas.
        match std::fs::remove_file(&target).or_else(|_| std::fs::remove_dir(&target)) {
            Ok(()) => unlinked.push(rel.clone()),
            Err(e) => tracing::warn!(rel, "lien partagé non retiré : {e}"),
        }
    }
    unlinked
}

/// Un lien reste au chemin d'un des `dirs` dans `worktree`.
pub(crate) fn links_left(worktree: &Path, dirs: &[String]) -> bool {
    dirs.iter()
        .filter_map(|rel| under(worktree, rel))
        .any(|p| is_link(&p))
}

const INCLUDE_FILE: &str = ".worktreeinclude";
const INCLUDE_MAX_BYTES: u64 = 256 * 1024;
const INCLUDE_MAX_ENTRIES: usize = 1000;

/// Chemins de `.worktreeinclude` : un chemin littéral par ligne, `#` commentaire ; motifs (`!`, `*`, `?`)
/// et chemins non sûrs sautés ; 1000 au plus, sans doublon.
pub(crate) fn include_entries(text: &str) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.contains(['!', '*', '?']) {
            continue;
        }
        let Some(entry) = safe_relative(line) else {
            continue;
        };
        if entries.len() == INCLUDE_MAX_ENTRIES {
            break;
        }
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    entries
}

/// Octets et entrées sous `path`, liens non suivis ; s'arrête dès que `limit` est dépassé.
fn measure(path: &Path, limit: Budget) -> std::io::Result<Budget> {
    let mut used = Budget {
        bytes: 0,
        entries: 0,
    };
    let mut todo = vec![path.to_path_buf()];
    while let Some(p) = todo.pop() {
        let meta = p.symlink_metadata()?;
        used.entries += 1;
        if meta.is_dir() {
            for e in std::fs::read_dir(&p)? {
                todo.push(e?.path());
                // Un dossier immense : arrêté sans tout lister.
                if used.entries + todo.len() as u64 > limit.entries {
                    return Ok(Budget {
                        entries: limit.entries + 1,
                        ..used
                    });
                }
            }
        } else if meta.is_file() {
            used.bytes += meta.len();
        }
        if used.bytes > limit.bytes || used.entries > limit.entries {
            break;
        }
    }
    Ok(used)
}

/// Dossier créé privé (`0o700` sous Unix) : ses droits viennent une fois son contenu écrit.
fn private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(path);
    #[cfg(not(unix))]
    std::fs::create_dir(path)
}

/// Donne au dossier `target` les droits du dossier `source`, plus l'écriture pour son propriétaire : en lecture
/// seule, l'annulation ou la suppression ne pourrait plus le vider (Unix ; sous Windows, il garde ceux qu'il
/// hérite).
fn same_mode(source: &Path, target: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = source.metadata()?.permissions().mode() | 0o200;
        std::fs::set_permissions(target, std::fs::Permissions::from_mode(mode))?;
    }
    let _ = (source, target);
    Ok(())
}

/// Copie `source` en `target`, liens recopiés tels quels, sans rien écraser ; un fichier ou un lien hors de
/// `keep` (chemins sous `source`) est sauté. Rend la main entre deux entrées : annulée, la copie s'arrête là
/// (jamais en tâche de fond, pour que l'annulation la trouve finie).
// ponytail: un gros fichier bloque un fil du runtime le temps de sa copie (clone APFS : instantané).
async fn copy_tree(source: &Path, target: &Path, keep: &HashSet<PathBuf>) -> std::io::Result<()> {
    // `false` : droits du dossier à poser, une fois traité tout ce qui a été empilé au-dessus.
    let mut todo = vec![(source.to_path_buf(), target.to_path_buf(), true)];
    while let Some((s, t, copy)) = todo.pop() {
        if !copy {
            same_mode(&s, &t)?;
            continue;
        }
        tokio::task::yield_now().await;
        if t.symlink_metadata().is_ok() {
            continue;
        }
        let kind = s.symlink_metadata()?.file_type();
        if !kind.is_dir() && !keep.contains(&s) {
            continue;
        }
        if kind.is_dir() {
            private_dir(&t)?;
            todo.push((s.clone(), t.clone(), false));
            for e in std::fs::read_dir(&s)? {
                let e = e?;
                todo.push((e.path(), t.join(e.file_name()), true));
            }
        } else if kind.is_symlink() {
            copy_link(&s, &t)?;
        } else if kind.is_file() {
            // `copy` clone sous APFS (`fclonefileat`).
            std::fs::copy(&s, &t)?;
        }
    }
    Ok(())
}

/// Crée les parents absents de `rel` sous `worktree`, privés, puis leur donne les droits de leurs pendants
/// du checkout principal une fois `fill` fait.
async fn with_parents(
    primary: &Path,
    worktree: &Path,
    rel: &str,
    fill: impl std::future::Future<Output = std::io::Result<()>>,
) -> std::io::Result<()> {
    let parts: Vec<&str> = rel.split('/').collect();
    let mut made = Vec::new();
    for n in 1..parts.len() {
        let sub = parts[..n].join("/");
        let (Some(s), Some(t)) = (under(primary, &sub), under(worktree, &sub)) else {
            return Err(std::io::Error::other("path outside the worktree"));
        };
        if t.symlink_metadata().is_err() {
            private_dir(&t)?;
            made.push((s, t));
        }
    }
    let filled = fill.await;
    for (s, t) in made.iter().rev() {
        same_mode(s, t)?;
    }
    filled
}

#[cfg(unix)]
fn copy_link(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(source)?, target)
}

#[cfg(windows)]
fn copy_link(source: &Path, target: &Path) -> std::io::Result<()> {
    let to = std::fs::read_link(source)?;
    if source.metadata().is_ok_and(|m| m.is_dir()) {
        std::os::windows::fs::symlink_dir(to, target)
    } else {
        std::os::windows::fs::symlink_file(to, target)
    }
}

/// Fichiers et liens sous `source` (lui-même s'il n'est pas un dossier), liens jamais suivis, chacun avec son
/// chemin dans le dépôt (`rel/…`, séparé par `/`).
fn leaves(source: &Path, rel: &str) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let mut todo = vec![(source.to_path_buf(), rel.to_owned())];
    while let Some((path, rel)) = todo.pop() {
        if !path.symlink_metadata()?.is_dir() {
            found.push((rel, path));
            continue;
        }
        for e in std::fs::read_dir(&path)? {
            let e = e?;
            // Nom non UTF-8 : écrit autrement pour git, jamais vu ignoré, donc jamais copié.
            let name = e.file_name().to_string_lossy().into_owned();
            todo.push((e.path(), format!("{rel}/{name}")));
        }
    }
    Ok(found)
}

/// Ceux des chemins `rels` que git ignore dans `worktree`, en un seul `check-ignore --stdin -z`. Chacun
/// commence par une entrée passée par `safe_relative` : jamais de `:` en tête, donc jamais de pathspec. Échec
/// de git : `Err`, rien ne sera copié (`include_copy_failed`, pas « non ignoré »).
async fn ignored_in(worktree: &Path, rels: &[&str]) -> std::io::Result<HashSet<String>> {
    let input: Vec<u8> = rels
        .iter()
        .flat_map(|r| [r.as_bytes(), b"\0"])
        .flatten()
        .copied()
        .collect();
    let args = ["check-ignore", "--stdin", "-z"];
    let out = git::git_stdin(worktree, &args, input)
        .await
        .map_err(|e| std::io::Error::other(format!("check-ignore: {}", e.message)))?;
    // 1 : rien d'ignoré.
    if !matches!(out.status.code(), Some(0 | 1)) {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let message = format!("check-ignore: {}", stderr.trim());
        return Err(std::io::Error::other(message));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Copie l'entrée `rel` (`source` → `target`), fichier par fichier ce que la branche du nouvel espace
/// ignore : elle a sa propre `.gitignore`, et ce qu'elle n'ignore pas (un `!secrets/config.env` sous
/// `secrets/*`) y serait commité au prochain `git add -A`. Demandé avant d'écrire. Rend vrai si un fichier
/// a été sauté pour cela.
async fn copy_entry(
    primary: &Path,
    worktree: &Path,
    rel: &str,
    source: &Path,
    target: &Path,
) -> std::io::Result<bool> {
    let leaves = leaves(source, rel)?;
    let rels: Vec<&str> = leaves.iter().map(|(r, _)| r.as_str()).collect();
    let ignored = ignored_in(worktree, &rels).await?;
    let (keep, skipped): (Vec<_>, Vec<_>) =
        leaves.into_iter().partition(|(r, _)| ignored.contains(r));
    for (r, _) in &skipped {
        tracing::warn!(rel = %r, "non ignoré par la branche du nouvel espace : non copié");
    }
    if !keep.is_empty() {
        let keep: HashSet<PathBuf> = keep.into_iter().map(|(_, p)| p).collect();
        with_parents(primary, worktree, rel, copy_tree(source, target, &keep)).await?;
    }
    Ok(!skipped.is_empty())
}

/// Copie dans `worktree` les entrées de `.worktreeinclude` du checkout principal `primary` : existantes,
/// ignorées par git là, cible absente ; de chacune, les seuls fichiers que la branche du nouvel espace
/// ignore (`include_not_ignored` sinon). Une entrée qui ne tient plus dans `budget` arrête tout avant
/// d'être entamée. Rend les avertissements ; rien n'est bloquant.
pub(crate) async fn copy_includes(primary: &Path, worktree: &Path, budget: Budget) -> Vec<String> {
    let mut warnings = Vec::new();
    let file = primary.join(INCLUDE_FILE);
    let small = file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= INCLUDE_MAX_BYTES);
    let Some(text) = small.then(|| std::fs::read_to_string(&file).ok()).flatten() else {
        return warnings;
    };
    let mut left = budget;
    for rel in include_entries(&text) {
        let (Some(source), Some(target)) = (under(primary, &rel), under(worktree, &rel)) else {
            continue;
        };
        if source.symlink_metadata().is_err() || target.symlink_metadata().is_ok() {
            continue;
        }
        // Parent lien dans le checkout principal : la source serait hors du dépôt. L'entrée elle-même peut
        // être un lien : recopié tel quel, jamais suivi.
        if through_link(primary, &rel) {
            tracing::warn!(
                rel,
                "entrée sous un lien du checkout principal : non copiée"
            );
            push(&mut warnings, "include_copy_failed");
            continue;
        }
        if !ignored(primary, &rel).await {
            continue;
        }
        let copied = match measure(&source, left) {
            Ok(need) if need.bytes > left.bytes || need.entries > left.entries => {
                tracing::warn!(rel, "copie arrêtée : budget dépassé");
                push(&mut warnings, "include_budget_exceeded");
                break;
            }
            Ok(need) => {
                left.bytes -= need.bytes;
                left.entries -= need.entries;
                if through_link(worktree, &rel) {
                    Err(std::io::Error::other("path goes through a link"))
                } else {
                    copy_entry(primary, worktree, &rel, &source, &target).await
                }
            }
            Err(e) => Err(e),
        };
        match copied {
            Ok(true) => push(&mut warnings, "include_not_ignored"),
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(rel, "copie non faite : {e}");
                push(&mut warnings, "include_copy_failed");
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::projects::git;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Dépôt `<dir>/repo` qui ignore `ignore` (`.gitignore` commité), et son worktree lié `<dir>/wt`, qui
    /// l'ignore aussi : une copie n'y va que si la branche du nouvel espace l'ignore.
    fn bench(dir: &Path, ignore: &str) -> (PathBuf, PathBuf) {
        let repo = repo(dir);
        git::set_env(isolated_env(dir));
        std::fs::write(repo.join(".gitignore"), ignore).unwrap();
        sh_git(&repo, &["add", ".gitignore"]);
        sh_git(&repo, &["commit", "-q", "--no-verify", "-m", "ignore"]);
        let wt = dir.join("wt");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()],
        );
        (repo, wt)
    }

    /// Entrées de `wt` hors de ce que git y a mis (`.git`, `.gitignore`).
    fn added(wt: &Path) -> usize {
        let entries = std::fs::read_dir(wt)
            .unwrap()
            .map(|e| e.unwrap().file_name());
        entries.filter(|n| n != ".git" && n != ".gitignore").count()
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn safe_relative_cases() {
        let ok = [
            ("./node_modules/", "node_modules"),
            ("a\\b", "a/b"),
            ("a/b//", "a/b"),
            (".venv", ".venv"),
            (".github", ".github"),
            ("été", "été"),
            ("abcé", "abcé"),
            ("日本/x", "日本/x"),
        ];
        for (raw, want) in ok {
            assert_eq!(safe_relative(raw).as_deref(), Some(want), "{raw:?}");
        }
        let refused = [
            "/etc",
            "C:\\x",
            "c:x",
            "\\\\srv\\x",
            "../x",
            "a/../b",
            "a/./b",
            "a//b",
            ".",
            "./",
            "",
            ".git",
            ".GIT/x",
            "a/.git",
            ":(glob)*",
            ":!x",
            ":x/y",
            // Lecteur ou flux NTFS dans un segment suivant.
            "a/C:x",
            "a/c:",
            "x:y",
            ".git::$INDEX_ALLOCATION",
            "xy::$INDEX_ALLOCATION",
            ".env:s",
            // Alias Win32 : points et espaces de fin ôtés, nom court 8.3.
            ".git.",
            "a/.git ",
            "x./y",
            "GIT~1",
            "git~1",
            "sub/git~2",
        ];
        for raw in refused {
            assert_eq!(safe_relative(raw), None, "{raw:?}");
        }
        let root = Path::new("racine");
        assert_eq!(under(root, "a/b"), Some(root.join("a").join("b")));
        #[cfg(windows)]
        assert_eq!(under(root, "a/C:x"), None);
        let list: Vec<String> = ["a", "./a", "/x", "b"]
            .iter()
            .map(|s| s.to_string())
            .chain((0..200).map(|i| format!("d{i}")))
            .collect();
        let dirs = shared_dirs(&list);
        assert_eq!(dirs.len(), 100);
        assert_eq!(dirs[..3], ["a", "b", "d0"]);
    }

    #[tokio::test]
    async fn links_only_ignored_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "node_modules/\nkept/\ndeep/\n");
        write(&repo.join("node_modules/a"), "A");
        write(&repo.join("deep/er/b"), "B");
        write(&repo.join("src/x"), "X");
        sh_git(&repo, &["add", "src"]);
        write(&repo.join("kept/k"), "primaire");
        write(&wt.join("kept/k"), "worktree");
        let dirs = ["node_modules", "src", "kept", "absent", "deep/er"].map(String::from);
        let warnings = link_shared(&repo, &wt, &dirs).await;
        assert_eq!(warnings, ["shared_dir_not_ignored"]);
        assert!(is_link(&wt.join("node_modules")));
        assert_eq!(read(&wt.join("node_modules/a")), "A");
        assert!(is_link(&wt.join("deep/er")) && !is_link(&wt.join("deep")));
        assert_eq!(read(&wt.join("deep").join("er").join("b")), "B");
        assert!(!wt.join("src").exists() && !wt.join("absent").exists());
        assert!(!is_link(&wt.join("kept")));
        assert_eq!(read(&wt.join("kept/k")), "worktree");

        // Lien posé par un autre au nom d'un dossier partagé : il reste, et `links_left` le voit.
        let other = dir.path().join("autre");
        write(&other.join("o"), "O");
        link_dir(&other, &wt.join("absent")).unwrap();
        assert!(links_left(&wt, &dirs));

        // Retirés sans suivre : le contenu du checkout principal reste, un vrai dossier aussi.
        unlink_shared(&repo, &wt, &dirs);
        assert!(!wt.join("node_modules").exists() && !wt.join("deep/er").exists());
        assert!(is_link(&wt.join("absent")) && links_left(&wt, &dirs));
        assert_eq!(read(&other.join("o")), "O");
        std::fs::remove_dir(wt.join("absent"))
            .or_else(|_| std::fs::remove_file(wt.join("absent")))
            .unwrap();
        assert!(!links_left(&wt, &dirs));
        assert_eq!(read(&repo.join("node_modules/a")), "A");
        assert_eq!(read(&repo.join("deep/er/b")), "B");
        assert_eq!(read(&wt.join("kept/k")), "worktree");
    }

    /// Jamais à travers un lien du worktree : ni un dossier partagé, ni une copie.
    #[cfg(unix)]
    #[tokio::test]
    async fn never_writes_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "cache/\n");
        write(&repo.join("cache/a/b"), "B");
        write(&repo.join("cache/f"), "F");
        write(&repo.join(".worktreeinclude"), "cache/f\n");
        let elsewhere = dir.path().join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, wt.join("cache")).unwrap();
        let warnings = link_shared(&repo, &wt, &["cache/a".into()]).await;
        assert_eq!(warnings, ["shared_dir_link_failed"]);
        let warnings = copy_includes(&repo, &wt, BUDGET).await;
        assert_eq!(warnings, ["include_copy_failed"]);
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    /// Source qui est, ou passe par, un lien du checkout principal vers l'extérieur : jamais liée ni copiée.
    #[cfg(unix)]
    #[tokio::test]
    async fn primary_links_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "node_modules\ncache\n");
        let outside = dir.path().join("dehors");
        write(&outside.join("a/secret"), "S");
        std::os::unix::fs::symlink(&outside, repo.join("node_modules")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("cache")).unwrap();
        write(&repo.join(".worktreeinclude"), "cache/a\n");
        let dirs = ["node_modules", "cache/a"].map(String::from);
        assert_eq!(
            link_shared(&repo, &wt, &dirs).await,
            ["shared_dir_link_failed"]
        );
        let warnings = copy_includes(&repo, &wt, BUDGET).await;
        assert_eq!(warnings, ["include_copy_failed"]);
        assert_eq!(added(&wt), 0);
    }

    /// Jonction (repli sans droit de lien symbolique) : retirée sans suivre.
    #[cfg(windows)]
    #[tokio::test]
    async fn junction_is_unlinked_without_following() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "node_modules/\n");
        write(&repo.join("node_modules/a"), "A");
        junction(&repo.join("node_modules"), &wt.join("node_modules")).unwrap();
        assert_eq!(read(&wt.join("node_modules").join("a")), "A");
        assert!(links_left(&wt, &["node_modules".into()]));
        unlink_shared(&repo, &wt, &["node_modules".into()]);
        assert!(!links_left(&wt, &["node_modules".into()]));
        assert_eq!(read(&repo.join("node_modules/a")), "A");
    }

    /// Lien dont la cible est écrite sans `\\?\` et checkout principal passé avec, puis l'inverse : le
    /// nôtre dans les deux cas.
    #[cfg(windows)]
    #[tokio::test]
    async fn our_link_matches_plain_and_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "node_modules/\n");
        write(&repo.join("node_modules/a"), "A");
        let verbatim = std::fs::canonicalize(&repo).unwrap();
        assert!(
            verbatim.to_string_lossy().starts_with(r"\\?\"),
            "{verbatim:?}"
        );
        let plain = dunce::simplified(&verbatim).to_path_buf();
        let link = wt.join("node_modules");
        for (written, passed) in [(&plain, &verbatim), (&verbatim, &plain)] {
            link_dir(&written.join("node_modules"), &link).unwrap();
            assert_eq!(read(&link.join("a")), "A");
            assert_eq!(
                our_link(passed, &wt, "node_modules"),
                Some(true),
                "{written:?}"
            );
            std::fs::remove_dir(&link).unwrap();
        }
    }

    #[test]
    fn include_parsing() {
        let text =
            "# commentaire\n!x\n*.env\na?\n.env\r\n  ./config/local.json  \n\n../x\n/etc/y\n.env\n";
        assert_eq!(include_entries(text), [".env", "config/local.json"]);
        let many: String = (0..1001).map(|i| format!("f{i}\n")).collect();
        let entries = include_entries(&many);
        assert_eq!((entries.len(), entries[999].as_str()), (1000, "f999"));
        assert_eq!(include_entries("\u{feff}.env\n"), [".env"]);
    }

    /// `.worktreeinclude` de plus de 256 Kio : ignoré.
    #[tokio::test]
    async fn include_file_too_big_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".env\n");
        write(&repo.join(".env"), "E");
        let mut text = ".env\n".to_string();
        text.push_str(&"#".repeat(256 * 1024));
        write(&repo.join(".worktreeinclude"), &text);
        assert!(copy_includes(&repo, &wt, BUDGET).await.is_empty());
        assert!(!wt.join(".env").exists());
    }

    /// Dossiers copiés privés pendant la copie, puis aux droits de leur source ; parents créés de même.
    #[cfg(unix)]
    #[tokio::test]
    async fn copied_dirs_keep_their_mode() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| p.metadata().unwrap().permissions().mode() & 0o777;
        let set = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".secrets/\nconf/.env\n");
        write(&repo.join(".worktreeinclude"), ".secrets\nconf/.env\n");
        write(&repo.join(".secrets/a/b"), "B");
        write(&repo.join("conf/.env"), "E");
        set(&repo.join(".secrets"), 0o700);
        set(&repo.join(".secrets/a"), 0o750);
        set(&repo.join("conf"), 0o711);
        write(&repo.join(".secrets/ro/f"), "F");
        set(&repo.join(".secrets/ro/f"), 0o444);
        set(&repo.join(".secrets/ro"), 0o555);
        assert!(copy_includes(&repo, &wt, BUDGET).await.is_empty());
        assert_eq!(mode(&wt.join(".secrets")), 0o700);
        assert_eq!(mode(&wt.join(".secrets/a")), 0o750);
        assert_eq!(mode(&wt.join("conf")), 0o711);
        // Dossier en lecture seule : copié inscriptible par son propriétaire, pour qu'il puisse partir ;
        // un fichier garde ses droits exacts.
        assert_eq!(mode(&wt.join(".secrets/ro")), 0o755);
        assert_eq!(mode(&wt.join(".secrets/ro/f")), 0o444);
        set(&repo.join(".secrets/ro"), 0o755);
        assert_eq!(read(&wt.join("conf/.env")), "E");
    }

    /// Entrée qui est elle-même un lien : recopiée en lien, jamais suivie.
    #[cfg(unix)]
    #[tokio::test]
    async fn included_link_is_copied_as_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".env\n");
        let outside = dir.path().join("partage.env");
        write(&outside, "S");
        std::os::unix::fs::symlink(&outside, repo.join(".env")).unwrap();
        write(&repo.join(".worktreeinclude"), ".env\n");
        assert!(copy_includes(&repo, &wt, BUDGET).await.is_empty());
        assert_eq!(std::fs::read_link(wt.join(".env")).unwrap(), outside);
    }

    #[tokio::test]
    async fn copy_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".env\n.secrets/\n");
        write(&repo.join(".worktreeinclude"), ".env\n.secrets\n");
        write(&repo.join(".env"), "primaire");
        write(&repo.join(".secrets/a/b"), "B");
        write(&wt.join(".env"), "worktree");
        let warnings = copy_includes(&repo, &wt, BUDGET).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read(&wt.join(".env")), "worktree");
        assert_eq!(read(&wt.join(".secrets/a/b")), "B");
        assert!(!is_link(&wt.join(".secrets")));
    }

    /// Lien dans un dossier copié : recopié tel quel, jamais suivi.
    #[cfg(unix)]
    #[tokio::test]
    async fn copy_keeps_links_as_links() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".secrets/\n");
        write(&repo.join(".worktreeinclude"), ".secrets\n");
        let outside = dir.path().join("dehors");
        write(&outside.join("gros"), "G");
        std::fs::create_dir(repo.join(".secrets")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join(".secrets/lien")).unwrap();
        assert!(copy_includes(&repo, &wt, BUDGET).await.is_empty());
        let copied = wt.join(".secrets/lien");
        assert_eq!(std::fs::read_link(&copied).unwrap(), outside);
    }

    #[tokio::test]
    async fn copy_respects_budget() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".a\n.b\n.c\n");
        write(&repo.join(".worktreeinclude"), ".a\n.b\n.c\n");
        for f in [".a", ".b", ".c"] {
            write(&repo.join(f), "douze octets");
        }
        let small = Budget {
            bytes: 10,
            entries: 50_000,
        };
        let warnings = copy_includes(&repo, &wt, small).await;
        assert_eq!(warnings, ["include_budget_exceeded"]);
        assert_eq!(added(&wt), 0);

        let two = Budget {
            bytes: 2 << 30,
            entries: 2,
        };
        let warnings = copy_includes(&repo, &wt, two).await;
        assert_eq!(warnings, ["include_budget_exceeded"]);
        let copied = [".a", ".b", ".c"].map(|f| wt.join(f).exists());
        assert_eq!(copied, [true, true, false]);
    }

    /// Ignoré par le checkout principal, pas par la branche du nouvel espace : jamais copié (un `git add -A`
    /// l'y commiterait), `include_not_ignored`. Un dossier que la branche ignore (`.secrets/`, qui ne
    /// vise qu'un dossier) est copié.
    #[tokio::test]
    async fn copy_needs_the_new_branch_to_ignore_it() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), ".secrets/\n");
        write(&repo.join(".gitignore"), ".secrets/\n.env\n");
        write(&repo.join(".worktreeinclude"), ".env\n.secrets\n");
        write(&repo.join(".env"), "SECRET=1");
        write(&repo.join(".secrets/a"), "A");
        let warnings = copy_includes(&repo, &wt, BUDGET).await;
        assert_eq!(warnings, ["include_not_ignored"]);
        assert!(!wt.join(".env").exists());
        assert_eq!(read(&wt.join(".secrets/a")), "A");
    }

    /// Dossier que le checkout principal ignore, mais dont la branche du nouvel espace ré-inclut un fichier
    /// (`secrets/*` puis `!secrets/config.env`) : ce fichier-là n'est pas copié, les autres le sont.
    #[tokio::test]
    async fn copy_checks_each_file_in_the_new_branch() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "secrets/*\n!secrets/config.env\n");
        write(&repo.join(".gitignore"), "secrets/\n");
        write(&repo.join(".worktreeinclude"), "secrets\n");
        write(&repo.join("secrets/config.env"), "SECRET=1");
        write(&repo.join("secrets/a"), "A");
        write(&repo.join("secrets/sous/b"), "B");
        let warnings = copy_includes(&repo, &wt, BUDGET).await;
        assert_eq!(warnings, ["include_not_ignored"]);
        assert!(!wt.join("secrets/config.env").exists());
        assert_eq!(read(&wt.join("secrets/a")), "A");
        assert_eq!(read(&wt.join("secrets/sous/b")), "B");
    }

    /// Git qui échoue dans le nouvel espace (ici, pas un dépôt) : rien de copié, et l'avertissement dit un
    /// échec de copie, pas une entrée non ignorée.
    #[tokio::test]
    async fn copy_fails_closed_when_git_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) = bench(dir.path(), ".env\n");
        write(&repo.join(".worktreeinclude"), ".env\n");
        write(&repo.join(".env"), "SECRET=1");
        let plain = tempfile::tempdir().unwrap();
        let warnings = copy_includes(&repo, plain.path(), BUDGET).await;
        assert_eq!(warnings, ["include_copy_failed"]);
        assert!(!plain.path().join(".env").exists());
    }

    #[tokio::test]
    async fn copy_skips_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = bench(dir.path(), "");
        write(&repo.join(".worktreeinclude"), "config.json\n");
        write(&repo.join("config.json"), "{}");
        sh_git(&repo, &["add", "config.json"]);
        assert!(copy_includes(&repo, &wt, BUDGET).await.is_empty());
        assert!(!wt.join("config.json").exists());
    }
}
