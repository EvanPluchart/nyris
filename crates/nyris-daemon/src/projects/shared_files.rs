//! Dossiers partagés et fichiers copiés (`.worktreeinclude`) dans un nouvel espace.
//!
//! Règles d'Orca (MIT, commit `aa011193`, `src/main/ipc/worktrees/linked-paths/worktree-symlinks.ts` et
//! `src/main/git/worktrees/content-paths/worktree-include-file.ts`), code écrit pour Nyris.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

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

/// `p` en chemin relatif sûr, séparé par `/` ; absolu, lettre de lecteur, `:` en tête, `..`, `.`, vide ou `.git` :
/// `None`.
pub(crate) fn safe_relative(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    let p = p.strip_prefix("./").unwrap_or(&p).trim_end_matches('/');
    // `:` en tête : magie de pathspec pour git (`:(glob)`, `:!`).
    let drive = p.as_bytes().get(1) == Some(&b':') || p.starts_with(':');
    let bad = |s: &str| matches!(s, "" | "." | "..") || s.eq_ignore_ascii_case(".git");
    // Absolu (`/`, `//serveur` venu de `\\`) : un segment vide en tête.
    (!drive && !p.split('/').any(bad)).then(|| p.to_owned())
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
fn under(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |p, part| p.join(part))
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
        let (source, target) = (under(primary, rel), under(worktree, rel));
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
fn link_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

/// Lien symbolique (droit de développeur), sinon jonction par `mklink /J`.
#[cfg(windows)]
fn link_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    if std::os::windows::fs::symlink_dir(source, target).is_ok() {
        return Ok(());
    }
    let (s, t) = (source.to_string_lossy(), target.to_string_lossy());
    // `cmd` relit la ligne : un de ces caractères dans un chemin du dépôt y glisserait une commande.
    if [&s, &t]
        .iter()
        .any(|p| p.contains(['&', '|', '<', '>', '^', '%', '"', '!']))
    {
        return Err(std::io::Error::other("path unsafe for mklink"));
    }
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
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

/// Retire de `worktree` les liens `dirs`, sans jamais suivre : ce qui n'est pas un lien (une jonction en
/// est un pour std) reste.
pub(crate) fn unlink_shared(worktree: &Path, dirs: &[String]) {
    for rel in dirs {
        let target = under(worktree, rel);
        let link = target.symlink_metadata();
        if link.is_ok_and(|m| m.file_type().is_symlink()) && !through_link(worktree, rel) {
            // Sous Windows, un lien de dossier ou une jonction part par `remove_dir`, qui ne suit pas.
            let removed = std::fs::remove_file(&target).or_else(|_| std::fs::remove_dir(&target));
            if let Err(e) = removed {
                tracing::warn!(rel, "lien partagé non retiré : {e}");
            }
        }
    }
}

const INCLUDE_FILE: &str = ".worktreeinclude";
const INCLUDE_MAX_BYTES: u64 = 256 * 1024;
const INCLUDE_MAX_ENTRIES: usize = 1000;

/// Chemins de `.worktreeinclude` : un chemin littéral par ligne, `#` commentaire ; motifs (`!`, `*`, `?`)
/// et chemins non sûrs sautés ; 1000 au plus, sans doublon.
pub(crate) fn include_entries(text: &str) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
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

/// Copie `source` en `target`, liens recopiés tels quels, sans rien écraser. Rend la main entre deux
/// entrées : annulée, la copie s'arrête là (jamais en tâche de fond, pour que l'annulation la trouve finie).
// ponytail: un gros fichier bloque un fil du runtime le temps de sa copie (clone APFS : instantané).
async fn copy_tree(source: &Path, target: &Path) -> std::io::Result<()> {
    let mut todo = vec![(source.to_path_buf(), target.to_path_buf())];
    while let Some((s, t)) = todo.pop() {
        tokio::task::yield_now().await;
        if t.symlink_metadata().is_ok() {
            continue;
        }
        let kind = s.symlink_metadata()?.file_type();
        if kind.is_dir() {
            std::fs::create_dir(&t)?;
            for e in std::fs::read_dir(&s)? {
                let e = e?;
                todo.push((e.path(), t.join(e.file_name())));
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

/// Copie dans `worktree` les entrées de `.worktreeinclude` du checkout principal `primary` : existantes,
/// ignorées par git, cible absente. Une entrée qui ne tient plus dans `budget` arrête tout avant d'être
/// entamée. Rend les avertissements ; rien n'est bloquant.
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
        let (source, target) = (under(primary, &rel), under(worktree, &rel));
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
                    let parent = target.parent().unwrap_or(worktree);
                    match std::fs::create_dir_all(parent) {
                        Ok(()) => copy_tree(&source, &target).await,
                        Err(e) => Err(e),
                    }
                }
            }
            Err(e) => Err(e),
        };
        if let Err(e) = copied {
            tracing::warn!(rel, "copie non faite : {e}");
            push(&mut warnings, "include_copy_failed");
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

    /// Dépôt `<dir>/repo` qui ignore `ignore` (lignes de `.gitignore`), et un worktree cible vide `<dir>/wt`.
    fn bench(dir: &Path, ignore: &str) -> (PathBuf, PathBuf) {
        let repo = repo(dir);
        git::set_env(isolated_env(dir));
        std::fs::write(repo.join(".gitignore"), ignore).unwrap();
        let wt = dir.join("wt");
        std::fs::create_dir(&wt).unwrap();
        (repo, wt)
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    fn is_link(path: &Path) -> bool {
        path.symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
    }

    #[test]
    fn safe_relative_cases() {
        let ok = [
            ("./node_modules/", "node_modules"),
            ("a\\b", "a/b"),
            ("a/b//", "a/b"),
            (".venv", ".venv"),
            (".github", ".github"),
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
        ];
        for raw in refused {
            assert_eq!(safe_relative(raw), None, "{raw:?}");
        }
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

        // Retirés sans suivre : le contenu du checkout principal reste, un vrai dossier aussi.
        unlink_shared(&wt, &dirs);
        assert!(!wt.join("node_modules").exists() && !wt.join("deep/er").exists());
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
        assert_eq!(std::fs::read_dir(&wt).unwrap().count(), 0);
    }

    #[test]
    fn include_parsing() {
        let text =
            "# commentaire\n!x\n*.env\na?\n.env\r\n  ./config/local.json  \n\n../x\n/etc/y\n.env\n";
        assert_eq!(include_entries(text), [".env", "config/local.json"]);
        let many: String = (0..1001).map(|i| format!("f{i}\n")).collect();
        let entries = include_entries(&many);
        assert_eq!((entries.len(), entries[999].as_str()), (1000, "f999"));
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
        assert_eq!(std::fs::read_dir(&wt).unwrap().count(), 0);

        let two = Budget {
            bytes: 2 << 30,
            entries: 2,
        };
        let warnings = copy_includes(&repo, &wt, two).await;
        assert_eq!(warnings, ["include_budget_exceeded"]);
        let copied = [".a", ".b", ".c"].map(|f| wt.join(f).exists());
        assert_eq!(copied, [true, true, false]);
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
