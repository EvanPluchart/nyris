//! Statut d'un espace (spec J5 §5.3, §5.9). Valeurs et règles d'Orca (MIT, commit `aa011193` :
//! `src/shared/git/status/git-status-limit.ts`, `src/main/git/source-control/mutations/git-conflict-operation.ts:34-53`,
//! `src/main/git/source-control/status/status-index-lock-wait.ts`), code écrit pour Nyris.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use nyris_protocol::v1;
use tokio::sync::OwnedMutexGuard;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind, STATUS_TIMEOUT};
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT};

/// Entrées gardées au plus (Orca : `DEFAULT_GIT_STATUS_LIMIT`).
pub(crate) const STATUS_LIMIT: usize = 1_000;
/// Sondage d'un `index.lock` posé par un autre git, et attente au plus.
const INDEX_LOCK_POLL: Duration = Duration::from_millis(50);
const INDEX_LOCK_WAIT: Duration = Duration::from_secs(1);
/// Message du dernier commit et modèle de message : lus au plus.
const TEXT_MAX: usize = 64 * 1024;

/// `git status --porcelain=v2 -z --branch --show-stash` lu.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Parsed {
    pub branch: String,
    pub head: String,
    pub detached: bool,
    pub unborn: bool,
    pub upstream: String,
    pub ahead: u32,
    pub behind: u32,
    pub stashes: u32,
    pub entries: Vec<v1::GitEntry>,
    /// Entrées vues, au-delà de `limit` comprises.
    pub total: u32,
}

/// Lit la sortie `-z` de `status --porcelain=v2 --branch --show-stash` : en-têtes `# branch.*` et
/// `# stash N`, puis entrées `1` (changée), `2` (renommée ou copiée, ancien chemin au champ suivant), `u`
/// (conflit, masque dans `conflict`), `?` (non suivie). `limit` entrées gardées, `total` toutes.
pub(crate) fn parse_porcelain_v2(z: &[u8], limit: usize) -> Parsed {
    let mut p = Parsed::default();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut fields = z.split(|&b| b == 0).filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        let line = text(field);
        if let Some(header) = line.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" if value == "(initial)" => p.unborn = true,
                "branch.oid" => p.head = value.to_owned(),
                "branch.head" if value == "(detached)" => p.detached = true,
                "branch.head" => p.branch = value.to_owned(),
                "branch.upstream" => p.upstream = value.to_owned(),
                "branch.ab" => {
                    let mut ab = value.split(' ');
                    let num = |s: Option<&str>| {
                        s.and_then(|s| s.get(1..)?.parse().ok()).unwrap_or_default()
                    };
                    p.ahead = num(ab.next());
                    p.behind = num(ab.next());
                }
                "stash" => p.stashes = value.parse().unwrap_or_default(),
                _ => {}
            }
            continue;
        }
        // Champs avant le chemin : `1` 8, `2` 9, `u` 10, `?` 1.
        let (kind, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let before = match kind {
            "1" => 7,
            "2" => 8,
            "u" => 9,
            "?" => 0,
            _ => continue,
        };
        let parts: Vec<&str> = rest.splitn(before + 1, ' ').collect();
        let Some(path) = parts.get(before) else {
            continue;
        };
        let mut entry = v1::GitEntry {
            path: (*path).to_owned(),
            ..Default::default()
        };
        if kind == "?" {
            entry.x = "?".into();
            entry.y = "?".into();
        } else {
            let xy = parts[0];
            entry.x = xy.get(..1).unwrap_or_default().to_owned();
            entry.y = xy.get(1..2).unwrap_or_default().to_owned();
            entry.submodule = parts[1].starts_with('S');
            if kind == "u" {
                entry.conflict = xy.to_owned();
            }
        }
        if kind == "2" {
            entry.old_path = fields.next().map(text).unwrap_or_default();
        }
        p.total += 1;
        if p.entries.len() < limit {
            p.entries.push(entry);
        }
    }
    p
}

/// Petit fichier de `.git` : ouvert sans bloquer (une FIFO ne retient rien), fichier ordinaire seulement,
/// `max` octets au plus. `None` : absent, spécial ou illisible.
pub(crate) fn read_small(path: &Path, max: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);
    let file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut buf = Vec::new();
    file.take(max as u64).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// Première ligne de `path` (`read_small`), sans fin de ligne.
fn first_line(path: &Path) -> Option<String> {
    let bytes = read_small(path, 4096)?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.lines().next().unwrap_or_default().trim().to_owned())
}

/// Nombre écrit dans `path`.
fn number(path: &Path) -> u32 {
    first_line(path)
        .and_then(|l| l.parse().ok())
        .unwrap_or_default()
}

/// Opération en cours dans le dossier git `git_dir` : `rebase-merge/` → `rebase` (pas `msgnum` sur `end`),
/// `rebase-apply/` → `am` s'il porte `applying`, sinon `rebase` (`next` sur `last`), `MERGE_HEAD` → `merge`,
/// `CHERRY_PICK_HEAD` → `cherry_pick`, `REVERT_HEAD` → `revert`. Le rebase d'abord : une ligne `merge` (ou une
/// fusion lancée à la main) pendant un rebase pose `MERGE_HEAD`, et c'est le rebase qui mène.
pub(crate) fn detect_operation(git_dir: &Path) -> Option<v1::GitOperationState> {
    let op = |kind: &str, step: u32, total: u32| v1::GitOperationState {
        kind: kind.into(),
        step,
        total,
        ..Default::default()
    };
    let merge = git_dir.join("rebase-merge");
    let apply = git_dir.join("rebase-apply");
    if merge.is_dir() {
        Some(op(
            "rebase",
            number(&merge.join("msgnum")),
            number(&merge.join("end")),
        ))
    } else if apply.is_dir() {
        let kind = if apply.join("applying").exists() {
            "am"
        } else {
            "rebase"
        };
        Some(op(
            kind,
            number(&apply.join("next")),
            number(&apply.join("last")),
        ))
    } else if git_dir.join("MERGE_HEAD").is_file() {
        Some(op("merge", 0, 0))
    } else if git_dir.join("CHERRY_PICK_HEAD").is_file() {
        Some(op("cherry_pick", 0, 0))
    } else if git_dir.join("REVERT_HEAD").is_file() {
        Some(op("revert", 0, 0))
    } else {
        None
    }
}

/// Libellés « Actuel » et « Entrant » d'un conflit, nommés selon l'opération `kind` (spec §5.9) :
/// fusion « Actuel (HEAD · main) », « Entrant (feature/x) » ; rebase « Actuel (base du rebase ·
/// origin/main) », « Entrant (votre commit a1b2c3d « sujet ») » ; cherry-pick, revert (et `am`) :
/// « Entrant (commit a1b2c3d « sujet ») ».
pub(crate) fn conflict_labels(
    kind: &str,
    head_branch: &str,
    onto: &str,
    incoming: &str,
    subject: &str,
) -> (String, String) {
    let head = if head_branch.is_empty() {
        "Actuel (HEAD)".to_owned()
    } else {
        format!("Actuel (HEAD · {head_branch})")
    };
    match kind {
        "merge" => (head, format!("Entrant ({incoming})")),
        "rebase" => (
            format!("Actuel (base du rebase · {onto})"),
            format!("Entrant (votre commit {incoming} « {subject} »)"),
        ),
        _ => (head, format!("Entrant (commit {incoming} « {subject} »)")),
    }
}

/// Sept premiers caractères d'un sha lu dans `path`.
fn short_sha(path: &Path) -> String {
    first_line(path)
        .map(|s| s.chars().take(7).collect())
        .unwrap_or_default()
}

/// Opération en cours de `git_dir` et ses libellés ; `branch` : branche courte de HEAD.
pub(crate) fn operation(git_dir: &Path, branch: &str) -> Option<v1::GitOperationState> {
    let mut op = detect_operation(git_dir)?;
    let msg = first_line(&git_dir.join("MERGE_MSG")).unwrap_or_default();
    let (onto, incoming, subject) = match op.kind.as_str() {
        "merge" => {
            // « Merge branch 'x' », « Merge remote-tracking branch 'origin/x' » ; sinon le commit.
            let named = msg.split('\'').nth(1).map(str::to_owned);
            let incoming = named.unwrap_or_else(|| short_sha(&git_dir.join("MERGE_HEAD")));
            (String::new(), incoming, String::new())
        }
        "rebase" => {
            // ponytail: base nommée par son sha court ; `name-rev` donnerait « origin/main » pour un git de
            // plus par relecture.
            let dir = ["rebase-merge", "rebase-apply"]
                .map(|d| git_dir.join(d))
                .into_iter()
                .find(|d| d.is_dir())
                .unwrap_or_default();
            let subject = first_line(&dir.join("message")).unwrap_or_default();
            (
                short_sha(&dir.join("onto")),
                short_sha(&git_dir.join("REBASE_HEAD")),
                subject,
            )
        }
        "revert" => (String::new(), short_sha(&git_dir.join("REVERT_HEAD")), msg),
        _ => (
            String::new(),
            short_sha(&git_dir.join("CHERRY_PICK_HEAD")),
            msg,
        ),
    };
    let (current, incoming) = conflict_labels(&op.kind, branch, &onto, &incoming, &subject);
    op.current_label = current;
    op.incoming_label = incoming;
    Some(op)
}

/// Branche courte de HEAD dans `git_dir` (`ref: refs/heads/<b>`) ; détaché : vide.
pub(crate) fn head_branch(git_dir: &Path) -> String {
    let head = first_line(&git_dir.join("HEAD")).unwrap_or_default();
    head.strip_prefix("ref: refs/heads/")
        .unwrap_or_default()
        .to_owned()
}

/// Dossier git de l'espace `ws` : `.git` (dossier), ou celui que nomme le fichier `.git` d'un worktree lié.
pub(crate) fn git_dir(ws: &Path) -> Option<PathBuf> {
    let dot = ws.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let line = first_line(&dot)?;
    let dir = Path::new(line.strip_prefix("gitdir:")?.trim());
    Some(ws.join(dir))
}

/// Dossier commun de `git_dir` (fichier `commondir` d'un worktree lié).
fn common_of(git_dir: &Path) -> PathBuf {
    first_line(&git_dir.join("commondir"))
        .map_or_else(|| git_dir.to_path_buf(), |c| git_dir.join(c))
}

/// Date (ms) de la dernière récupération : `FETCH_HEAD` de l'espace ou du dossier commun, le plus récent
/// (la récupération périodique tourne dans le checkout principal).
fn fetched_at(git_dir: &Path) -> i64 {
    [git_dir.to_path_buf(), common_of(git_dir)]
        .iter()
        .filter_map(|d| {
            std::fs::metadata(d.join("FETCH_HEAD"))
                .ok()?
                .modified()
                .ok()
        })
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .max()
        .unwrap_or_default()
}

/// `git <args>` de lecture du statut dans `ws`, neutralisé (`neutral`) ; stdout, ou l'erreur.
async fn read(
    ws: &Path,
    queue: Queue,
    limit: Duration,
    neutral: &Neutral,
    args: &[&str],
) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(ws, queue, Kind::Read(limit), args);
    neutral.apply(&mut cmd);
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

/// Texte de `out`, coupé à `TEXT_MAX` octets sur une frontière de caractère.
fn bounded(mut out: Vec<u8>) -> String {
    out.truncate(TEXT_MAX);
    let mut text = String::from_utf8_lossy(&out).into_owned();
    if text.len() > TEXT_MAX {
        let mut end = TEXT_MAX;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// Modèle de message (`commit.template`), fichier ordinaire de `TEXT_MAX` octets au plus. Emplacement non
/// approuvé : seule une valeur de confiance (`system`, `global`, `command`) compte — la valeur locale
/// pourrait désigner n'importe quel fichier lisible, que le client recevrait. Une valeur du dépôt (`local`,
/// `worktree`), même approuvée, et toute valeur relative restent dans l'arbre, liens résolus.
async fn template(ws: &Path, queue: Queue, neutral: &Neutral, approved: bool) -> String {
    let args = [
        "config",
        "-z",
        "--show-scope",
        "--type=path",
        "--get-all",
        "commit.template",
    ];
    let Ok(out) = read(ws, queue, GIT_TIMEOUT, neutral, &args).await else {
        return String::new();
    };
    let Some(scoped) = super::exec::parse_scopes(&out) else {
        return String::new();
    };
    let trusted = |s: &str| matches!(s, "system" | "global" | "command");
    let Some((scope, value)) = scoped.iter().rfind(|(s, _)| approved || trusted(s)) else {
        return String::new();
    };
    // Valeur du dépôt (`local`, `worktree`), absolue ou relative : dans l'arbre seulement.
    let anywhere = trusted(scope);
    let (ws, value) = (ws.to_path_buf(), PathBuf::from(value));
    let read = tokio::task::spawn_blocking(move || {
        let path = if anywhere && value.is_absolute() {
            value
        } else {
            let (path, tree) = (ws.join(value).canonicalize().ok()?, ws.canonicalize().ok()?);
            path.starts_with(&tree).then_some(path)?
        };
        read_small(&path, TEXT_MAX + 1)
    })
    .await;
    match read.ok().flatten() {
        Some(bytes) if bytes.len() <= TEXT_MAX => String::from_utf8_lossy(&bytes).into_owned(),
        _ => String::new(),
    }
}

/// `write_lock` de l'espace `ws` d'une lecture de fond ou d'un statut (`GIT_TIMEOUT` au plus, sinon
/// `git_timeout`) : pris **avant** le relevé de l'emplacement, tenu jusqu'à la fin du git qui suit. Un geste
/// (un tirer qui apporte de la configuration) finit donc et relève l'emplacement d'abord, et aucun ne change
/// la configuration entre le relevé et git. Toujours le seul verrou tenu (ordre worktree → dépôt → commun).
///
/// Ce verrou n'est que celui de cet arbre : un tirer dans un autre worktree du checkout ne l'attend pas, et
/// la configuration commune (`<commun>/config`) est partagée. Course fermée par `remote::includes_in_tree` :
/// un tirer refuse dès qu'une inclusion se résout dans un arbre ; il ne change donc jamais la configuration
/// en vigueur, ni celle d'ici, ni celle d'un autre worktree (`--set-upstream` d'un envoi n'écrit que
/// `branch.<b>.*`, jamais relevée).
pub(crate) async fn status_lock(ws: &Path) -> Result<OwnedMutexGuard<()>, v1::Error> {
    tokio::time::timeout(GIT_TIMEOUT, git::write_lock(ws))
        .await
        .map_err(|_| err("git_timeout", "workspace being written: status deferred"))
}

/// Statut de l'espace `ws` : `git status --porcelain=v2 -z --branch --show-stash -unormal
/// --ignore-submodules=dirty` (`--ignore-submodules=all` non approuvé, `git::status_args`), configuration
/// neutralisée par `neutral`. `background` : relecture (file `Status`, `GIT_NO_LAZY_FETCH`), sinon geste
/// (file `Interactive`). `held` : le `write_lock` de l'espace (`status_lock`), pris avant le relevé qui a
/// donné `neutral` et tenu jusqu'à la fin : aucun geste ne change la configuration entre les deux. Un
/// `index.lock` posé est sondé toutes les 50 ms pendant 1 s, puis une relecture est reportée (`git_timeout`, relue au
/// prochain événement) et un geste lit quand même (Orca). `head_message` et `template` ne sont relus que
/// si `head` a changé depuis `prev`. `revision` reste à 0 : `Scm` la donne.
pub(crate) async fn read_status(
    ws: &Path,
    background: bool,
    neutral: &Neutral,
    prev: Option<&v1::GitStatus>,
    _held: &OwnedMutexGuard<()>,
) -> Result<v1::GitStatus, v1::Error> {
    let busy = |what: &str| err("git_timeout", format!("{what}: status deferred"));
    let dir = git_dir(ws);
    if let Some(index_lock) = dir.as_ref().map(|d| d.join("index.lock")) {
        let deadline = Instant::now() + INDEX_LOCK_WAIT;
        while index_lock.exists() && Instant::now() < deadline {
            tokio::time::sleep(INDEX_LOCK_POLL).await;
        }
        if background && index_lock.exists() {
            return Err(busy("index.lock held"));
        }
    }
    // Non approuvé (`neutral` non vide) : `--ignore-submodules=all` en plus.
    let unapproved = if *neutral == Neutral::default() {
        Vec::new()
    } else {
        neutral.env.clone()
    };
    let mut neutral = neutral.clone();
    let queue = if background {
        if !neutral.env.iter().any(|(k, _)| k == "GIT_NO_LAZY_FETCH") {
            neutral.env.push(("GIT_NO_LAZY_FETCH".into(), "1".into()));
        }
        Queue::Status
    } else {
        Queue::Interactive
    };
    let base = [
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--show-stash",
        "-unormal",
        "--ignore-submodules=dirty",
    ];
    let args = git::status_args(&base, &unapproved);
    let out = read(ws, queue, STATUS_TIMEOUT, &neutral, &args).await?;
    let p = parse_porcelain_v2(&out, STATUS_LIMIT);
    let mut status = v1::GitStatus {
        branch: p.branch,
        head: p.head,
        detached: p.detached,
        unborn: p.unborn,
        upstream: p.upstream,
        ahead: p.ahead,
        behind: p.behind,
        truncated: p.total as usize > p.entries.len(),
        entries: p.entries,
        total: p.total,
        stashes: p.stashes,
        ..Default::default()
    };
    if let Some(dir) = dir {
        let branch = status.branch.clone();
        let facts =
            tokio::task::spawn_blocking(move || (operation(&dir, &branch), fetched_at(&dir)));
        if let Ok((op, fetched)) = facts.await {
            status.operation = op;
            status.fetched_at = fetched;
        }
    }
    if !status.upstream.is_empty() && !status.unborn {
        let args = ["merge-base", "--is-ancestor", "HEAD", "@{u}"];
        status.head_pushed = read(ws, queue, GIT_TIMEOUT, &neutral, &args).await.is_ok();
    }
    match prev.filter(|p| p.head == status.head) {
        Some(p) => {
            status.head_message = p.head_message.clone();
            status.template = p.template.clone();
        }
        None => {
            if !status.unborn {
                let args = ["log", "-1", "--format=%B"];
                let out = read(ws, queue, GIT_TIMEOUT, &neutral, &args).await;
                status.head_message = out.map(bounded).unwrap_or_default();
            }
            status.template = template(ws, queue, &neutral, unapproved.is_empty()).await;
        }
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Dépôt approuvé à `commit.template` local relatif (`modele`) : une relecture de fond le rend (m3).
    #[tokio::test]
    async fn background_read_keeps_approved_template() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(repo.join("modele"), "Titre\n").unwrap();
        sh_git(&repo, &["config", "commit.template", "modele"]);
        let held = status_lock(&repo).await.unwrap();
        let s = read_status(&repo, true, &Neutral::default(), None, &held)
            .await
            .unwrap();
        assert_eq!(s.template, "Titre\n");
    }

    /// `commit.template` relatif qui sort de l'arbre par un lien du dépôt : rien n'est lu (m2).
    #[cfg(unix)]
    #[tokio::test]
    async fn relative_template_never_leaves_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(dir.path().join("secret"), "SECRET\n").unwrap();
        std::os::unix::fs::symlink("../secret", repo.join(".gitmessage")).unwrap();
        sh_git(&repo, &["config", "commit.template", ".gitmessage"]);
        let held = status_lock(&repo).await.unwrap();
        let s = read_status(&repo, false, &Neutral::default(), None, &held)
            .await
            .unwrap();
        assert_eq!(s.template, "");
    }

    /// `commit.template` absolu hors de l'arbre : local (même approuvé), rien n'est lu ; global, lu.
    #[tokio::test]
    async fn absolute_template_kept_to_its_scope() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let outside = dir.path().join("secret");
        std::fs::write(&outside, "SECRET\n").unwrap();
        let outside = outside.to_str().unwrap();
        sh_git(&repo, &["config", "commit.template", outside]);
        let held = status_lock(&repo).await.unwrap();
        let s = read_status(&repo, false, &Neutral::default(), None, &held)
            .await
            .unwrap();
        assert_eq!(s.template, "");
        sh_git(&repo, &["config", "--unset", "commit.template"]);
        sh_git(&repo, &["config", "--global", "commit.template", outside]);
        let s = read_status(&repo, false, &Neutral::default(), None, &held)
            .await
            .unwrap();
        assert_eq!(s.template, "SECRET\n");
    }

    fn entry(path: &str, x: &str, y: &str) -> v1::GitEntry {
        v1::GitEntry {
            path: path.into(),
            x: x.into(),
            y: y.into(),
            ..Default::default()
        }
    }

    #[test]
    fn porcelain_v2_cases() {
        let mut z = Vec::new();
        let mut put = |s: &str| {
            z.extend_from_slice(s.as_bytes());
            z.push(0);
        };
        put("# branch.oid 1111111111111111111111111111111111111111");
        put("# branch.head main");
        put("# branch.upstream origin/main");
        put("# branch.ab +2 -1");
        put("# stash 3");
        put("1 .M N... 100644 100644 100644 aaa aaa src/a b.rs");
        put("2 R. N... 100644 100644 100644 aaa aaa R100 nouveau nom.rs");
        put("ancien nom.rs");
        put("2 C. N... 100644 100644 100644 aaa aaa C75 copie.rs");
        put("source.rs");
        for xy in ["DD", "AU", "UD", "UA", "DU", "AA", "UU"] {
            put(&format!(
                "u {xy} N... 100644 100644 100644 100644 a b c conflit {xy}.rs"
            ));
        }
        put("1 .M SC.. 160000 160000 160000 aaa aaa module");
        put("? non suivi.txt");
        let p = parse_porcelain_v2(&z, STATUS_LIMIT);
        assert_eq!(
            (p.branch.as_str(), p.upstream.as_str(), p.ahead, p.behind),
            ("main", "origin/main", 2, 1)
        );
        assert_eq!(p.stashes, 3);
        assert!(!p.detached && !p.unborn);
        assert_eq!(p.head.len(), 40);
        assert_eq!(p.entries[0], entry("src/a b.rs", ".", "M"));
        let renamed = v1::GitEntry {
            old_path: "ancien nom.rs".into(),
            ..entry("nouveau nom.rs", "R", ".")
        };
        assert_eq!(p.entries[1], renamed);
        assert_eq!(p.entries[2].old_path, "source.rs");
        assert_eq!(p.entries[2].x, "C");
        let conflicts: Vec<&str> = p.entries[3..10]
            .iter()
            .map(|e| e.conflict.as_str())
            .collect();
        assert_eq!(conflicts, ["DD", "AU", "UD", "UA", "DU", "AA", "UU"]);
        assert_eq!(p.entries[3].path, "conflit DD.rs");
        assert!(p.entries[10].submodule && !p.entries[0].submodule);
        assert_eq!(p.entries[11], entry("non suivi.txt", "?", "?"));
        assert_eq!(p.total, 12);

        let mut z = Vec::new();
        for s in ["# branch.oid (initial)", "# branch.head (detached)"] {
            z.extend_from_slice(s.as_bytes());
            z.push(0);
        }
        let p = parse_porcelain_v2(&z, STATUS_LIMIT);
        assert!(p.unborn && p.detached);
        assert_eq!((p.head.as_str(), p.branch.as_str()), ("", ""));
    }

    #[test]
    fn truncates_at_1000() {
        let mut z = Vec::new();
        for i in 0..1200 {
            z.extend_from_slice(format!("? f{i}").as_bytes());
            z.push(0);
        }
        let p = parse_porcelain_v2(&z, STATUS_LIMIT);
        assert_eq!((p.entries.len(), p.total), (1000, 1200));
    }

    /// m5, vrai git : rebase arrêté (`break`), fusion sans commit lancée dedans (`MERGE_HEAD`) : un rebase.
    #[test]
    fn rebase_with_merge_head_is_a_rebase() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        sh_git(&repo, &["commit", "-q", "--allow-empty", "-m", "deux"]);
        sh_git(&repo, &["branch", "autre", "HEAD~1"]);
        sh_git(&repo, &["checkout", "-q", "autre"]);
        std::fs::write(repo.join("f"), "f\n").unwrap();
        sh_git(&repo, &["add", "f"]);
        sh_git(&repo, &["commit", "-q", "-m", "f"]);
        sh_git(&repo, &["checkout", "-q", "main"]);
        let editor = "sequence.editor=sh -c 'echo break > \"$1\"' -";
        sh_git(&repo, &["-c", editor, "rebase", "-q", "-i", "HEAD~1"]);
        sh_git(&repo, &["merge", "-q", "--no-commit", "--no-ff", "autre"]);
        let g = repo.join(".git");
        assert!(g.join("MERGE_HEAD").is_file() && g.join("rebase-merge").is_dir());
        assert_eq!(detect_operation(&g).unwrap().kind, "rebase");
    }

    #[test]
    fn detects_operations() {
        let dir = tempfile::tempdir().unwrap();
        let g = dir.path();
        assert_eq!(detect_operation(g), None);
        std::fs::create_dir(g.join("rebase-merge")).unwrap();
        std::fs::write(g.join("rebase-merge/msgnum"), "3\n").unwrap();
        std::fs::write(g.join("rebase-merge/end"), "7\n").unwrap();
        let op = detect_operation(g).unwrap();
        assert_eq!((op.kind.as_str(), op.step, op.total), ("rebase", 3, 7));
        // m5 : une fusion lancée pendant le rebase (ligne `merge`, ou à la main) : c'est le rebase qui mène.
        std::fs::write(g.join("MERGE_HEAD"), "abc\n").unwrap();
        assert_eq!(detect_operation(g).unwrap().kind, "rebase");
        std::fs::remove_file(g.join("MERGE_HEAD")).unwrap();
        std::fs::remove_dir_all(g.join("rebase-merge")).unwrap();
        std::fs::create_dir(g.join("rebase-apply")).unwrap();
        std::fs::write(g.join("rebase-apply/next"), "1").unwrap();
        std::fs::write(g.join("rebase-apply/last"), "2").unwrap();
        assert_eq!(detect_operation(g).unwrap().kind, "rebase");
        std::fs::write(g.join("rebase-apply/applying"), "").unwrap();
        let op = detect_operation(g).unwrap();
        assert_eq!((op.kind.as_str(), op.step, op.total), ("am", 1, 2));
        std::fs::remove_dir_all(g.join("rebase-apply")).unwrap();
        std::fs::write(g.join("CHERRY_PICK_HEAD"), "abc").unwrap();
        assert_eq!(detect_operation(g).unwrap().kind, "cherry_pick");
        std::fs::remove_file(g.join("CHERRY_PICK_HEAD")).unwrap();
        std::fs::write(g.join("REVERT_HEAD"), "abc").unwrap();
        assert_eq!(detect_operation(g).unwrap().kind, "revert");
    }

    #[test]
    fn conflict_labels_by_role() {
        let l = |kind| conflict_labels(kind, "main", "origin/main", "a1b2c3d", "sujet");
        assert_eq!(
            conflict_labels("merge", "main", "", "feature/x", ""),
            (
                "Actuel (HEAD · main)".to_owned(),
                "Entrant (feature/x)".to_owned()
            )
        );
        assert_eq!(
            l("rebase"),
            (
                "Actuel (base du rebase · origin/main)".to_owned(),
                "Entrant (votre commit a1b2c3d « sujet »)".to_owned()
            )
        );
        for kind in ["cherry_pick", "revert"] {
            assert_eq!(l(kind).1, "Entrant (commit a1b2c3d « sujet »)");
        }
    }
}
