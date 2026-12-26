//! Instantané par chemin (spec §5.12) : ce qu'une écriture (abandon, réinitialisation dure, stash) va
//! remplacer, gardé en blobs (`hash-object -w`) pour être remis par « Annuler ». Jamais hors de l'arbre :
//! chemins relatifs sans `..` ni `.git`, aucun dossier parent qui soit un lien, aucun lien suivi, aucune
//! FIFO ni fichier spécial ouvert ; tailles et nombre bornés.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use nyris_protocol::v1;
use sha2::{Digest, Sha256};

use super::admission::Queue;
use super::catfile;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;

pub(crate) use crate::db::PathSnap;

/// Un fichier de plus est refusé (`too_large`).
pub(crate) const FILE_MAX: u64 = 32 << 20;
/// Total d'un instantané.
const TOTAL_MAX: u64 = 128 << 20;
/// Chemins d'un instantané, dossiers dépliés.
const PATHS_MAX: usize = 10_000;
/// Chemins par `ls-files`.
const CHUNK: usize = 200;

const MODE_FILE: u32 = 0o100644;
#[cfg(unix)]
const MODE_EXEC: u32 = 0o100755;
const MODE_LINK: u32 = 0o120000;

/// Ce que le disque porte à un chemin.
enum Disk {
    Absent,
    File { mode: u32, perm: Option<u32> },
    Link(Vec<u8>),
}

fn invalid(message: String) -> v1::Error {
    err("invalid_argument", message)
}

fn blocking_err(e: tokio::task::JoinError) -> v1::Error {
    err("io", format!("snapshot task: {e}"))
}

/// `rel`, chemin relatif d'un espace : composants ordinaires seulement, jamais `.git` (toute casse).
pub(crate) fn checked(rel: &str) -> Result<PathBuf, v1::Error> {
    let path = Path::new(rel);
    let ok = !rel.is_empty()
        && !rel.contains('\0')
        && path.components().all(|c| match c {
            Component::Normal(name) => !name.eq_ignore_ascii_case(".git"),
            _ => false,
        });
    ok.then(|| path.to_path_buf())
        .ok_or_else(|| invalid(format!("invalid path {rel:?}")))
}

/// Aucun dossier parent de `rel` sous `ws` n'est un lien ni autre chose qu'un dossier (un parent absent
/// arrête la vérification : rien plus bas n'existe).
pub(crate) fn inside(ws: &Path, rel: &Path) -> bool {
    let mut at = ws.to_path_buf();
    let parents: Vec<_> = rel.components().collect();
    for c in &parents[..parents.len().saturating_sub(1)] {
        at.push(c);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => return false,
        }
    }
    true
}

/// Un dossier parent de `rel` est un fichier ordinaire, sans lien avant lui (RR1 : un fichier ignoré là où
/// la cible met un dossier, ou l'inverse) : le chemin est absent, rien n'est suivi.
fn under_file(ws: &Path, rel: &Path) -> bool {
    let mut at = ws.to_path_buf();
    for c in rel.parent().into_iter().flat_map(Path::components) {
        at.push(c);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_dir() => {}
            Ok(m) => return m.is_file(),
            Err(_) => return false,
        }
    }
    false
}

/// Ouvre `path` sans suivre de lien ni bloquer sur une FIFO ; fichier ordinaire seulement.
pub(crate) fn open_regular(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    Ok(file)
}

/// Droits (`rwx` des trois classes) d'un fichier ordinaire ; `None` hors Unix.
fn file_perm(m: &std::fs::Metadata) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        None
    }
}

fn file_mode(m: &std::fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if m.permissions().mode() & 0o111 != 0 {
            return MODE_EXEC;
        }
    }
    let _ = m;
    MODE_FILE
}

pub(crate) fn link_target(path: &Path) -> std::io::Result<Vec<u8>> {
    let target = std::fs::read_link(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(target.as_os_str().as_bytes().to_vec())
    }
    #[cfg(not(unix))]
    Ok(target.to_string_lossy().into_owned().into_bytes())
}

/// Chemins `paths` de `ws` dépliés (un dossier donne ses fichiers et liens, sans entrer dans un lien ni
/// dans `.git`) et ce que le disque porte à chacun. Fichier spécial, hors de l'arbre, trop gros ou trop
/// nombreux : refus.
fn expand(ws: &Path, paths: &[String]) -> Result<BTreeMap<String, Disk>, v1::Error> {
    let mut found = BTreeMap::new();
    let mut total = 0u64;
    let io = |rel: &str, e: std::io::Error| err("io", format!("{rel}: {e}"));
    let mut stack: Vec<String> = paths.iter().rev().cloned().collect();
    while let Some(rel) = stack.pop() {
        let path = checked(&rel)?;
        if !inside(ws, &path) {
            if under_file(ws, &path) {
                found.insert(rel, Disk::Absent);
                continue;
            }
            return Err(invalid(format!("{rel} is outside the worktree")));
        }
        if found.len() >= PATHS_MAX {
            return Err(err(
                "snapshot_too_large",
                format!("more than {PATHS_MAX} paths"),
            ));
        }
        let full = ws.join(&path);
        let meta = match std::fs::symlink_metadata(&full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                found.insert(rel, Disk::Absent);
                continue;
            }
            other => other.map_err(|e| io(&rel, e))?,
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            let target = link_target(&full).map_err(|e| io(&rel, e))?;
            found.insert(rel, Disk::Link(target));
        } else if kind.is_dir() {
            let mut names = Vec::new();
            for entry in std::fs::read_dir(&full).map_err(|e| io(&rel, e))? {
                let name = entry.map_err(|e| io(&rel, e))?.file_name();
                let name = name
                    .to_str()
                    .ok_or_else(|| invalid(format!("{rel}: file name is not UTF-8")))?
                    .to_owned();
                if !name.eq_ignore_ascii_case(".git") {
                    names.push(format!("{}/{name}", rel.trim_end_matches('/')));
                }
            }
            names.sort();
            stack.extend(names.into_iter().rev());
        } else if kind.is_file() {
            if meta.len() > FILE_MAX {
                return Err(err(
                    "snapshot_too_large",
                    format!("{rel} is over {FILE_MAX} bytes"),
                ));
            }
            total += meta.len();
            if total > TOTAL_MAX {
                return Err(err(
                    "snapshot_too_large",
                    format!("snapshot over {TOTAL_MAX} bytes"),
                ));
            }
            found.insert(
                rel,
                Disk::File {
                    mode: file_mode(&meta),
                    perm: file_perm(&meta),
                },
            );
        } else {
            return Err(invalid(format!("{rel} is not a regular file")));
        }
    }
    Ok(found)
}

/// Chemin cité à la C pour `hash-object --stdin-paths` (qui déguillemette une ligne commençant par `"`).
fn quoted(rel: &str) -> String {
    let mut out = String::with_capacity(rel.len() + 2);
    out.push('"');
    for c in rel.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

async fn git_out(
    ws: &Path,
    kind: Kind,
    args: &[&str],
    operands: Vec<String>,
    stdin: Option<Vec<u8>>,
    neutral: &Neutral,
) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, kind, args);
    cmd.operands = operands.into_iter().map(Into::into).collect();
    cmd.stdin = stdin;
    neutral.apply(&mut cmd);
    // Objets d'un instantané : un `.env` jamais ajouté par l'utilisateur ne devient pas lisible de tous
    // dans `.git/objects` (`umask 077` et `core.sharedRepository=0600`, par `GIT_CONFIG_KEY_<n>`).
    if args.first() == Some(&"hash-object") {
        cmd.private = true;
        let key = ("core.sharedRepository".to_owned(), "0600".to_owned());
        cmd.config.push(key);
    }
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

/// Étapes de conflit d'un chemin : `(mode, sha, étape)`.
type Stages = HashMap<String, Vec<(u32, String, u8)>>;

/// Entrées d'index (étape 0) des chemins `rels`, leurs étapes de conflit (1 à 3), et les chemins qu'il
/// suit à une étape quelconque.
async fn index_of(
    ws: &Path,
    rels: &[&String],
    neutral: &Neutral,
) -> Result<(HashMap<String, (u32, String)>, Stages, HashSet<String>), v1::Error> {
    let (mut entries, mut stages, mut tracked) = (HashMap::new(), Stages::new(), HashSet::new());
    for chunk in rels.chunks(CHUNK) {
        let specs = chunk.iter().map(|r| format!(":(literal){r}")).collect();
        let read = Kind::Read(GIT_TIMEOUT);
        let out = git_out(ws, read, &["ls-files", "-s", "-z"], specs, None, neutral).await?;
        for record in out.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            let Some((meta, path)) = text.split_once('\t') else {
                continue;
            };
            let fields: Vec<&str> = meta.split(' ').collect();
            let [mode, sha, stage] = fields[..] else {
                continue;
            };
            tracked.insert(path.to_owned());
            let (Ok(mode), Ok(stage)) = (u32::from_str_radix(mode, 8), stage.parse::<u8>()) else {
                continue;
            };
            match stage {
                0 => {
                    entries.insert(path.to_owned(), (mode, sha.to_owned()));
                }
                _ => stages
                    .entry(path.to_owned())
                    .or_default()
                    .push((mode, sha.to_owned(), stage)),
            }
        }
    }
    Ok((entries, stages, tracked))
}

/// Instantané des chemins `paths` de l'espace `ws` avant une écriture : un dossier (non suivi) est déplié
/// en fichiers ; contenu du disque écrit en blobs (`hash-object -w --no-filters --stdin-paths` ; un lien,
/// par son texte sur `--stdin`, jamais suivi) ; entrées d'index (`ls-files -s -z`). `neutral` : celle du
/// geste (`Gesture::writes`). `disk_hash` reste vide jusqu'à `seal`.
pub(crate) async fn take(
    ws: &Path,
    paths: &[String],
    neutral: &Neutral,
) -> Result<Vec<PathSnap>, v1::Error> {
    let (root, asked) = (ws.to_path_buf(), paths.to_vec());
    let found = tokio::task::spawn_blocking(move || expand(&root, &asked))
        .await
        .map_err(blocking_err)??;
    let rels: Vec<&String> = found.keys().collect();
    let (index, stages, tracked) = index_of(ws, &rels, neutral).await?;
    let files: Vec<&String> = found
        .iter()
        .filter(|(_, d)| matches!(d, Disk::File { .. }))
        .map(|(r, _)| r)
        .collect();
    let mut blobs: HashMap<&str, String> = HashMap::new();
    if !files.is_empty() {
        let input: String = files.iter().map(|r| quoted(r) + "\n").collect();
        let args = ["hash-object", "-w", "--no-filters", "--stdin-paths"];
        let out = git_out(
            ws,
            Kind::Write,
            &args,
            Vec::new(),
            Some(input.into()),
            neutral,
        )
        .await?;
        let shas: Vec<String> = String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_owned)
            .collect();
        if shas.len() != files.len() || !shas.iter().all(|s| catfile::is_sha(s)) {
            return Err(err("git_failed", "git hash-object: unexpected output"));
        }
        blobs.extend(files.iter().map(|r| r.as_str()).zip(shas));
    }
    let mut snaps = Vec::with_capacity(found.len());
    for (rel, disk) in &found {
        let (blob, mode, perm) = match disk {
            Disk::Absent => (None, 0, None),
            Disk::File { mode, perm } => (blobs.get(rel.as_str()).cloned(), *mode, *perm),
            Disk::Link(target) => {
                let args = ["hash-object", "-w", "--no-filters", "--stdin"];
                let out = git_out(
                    ws,
                    Kind::Write,
                    &args,
                    Vec::new(),
                    Some(target.clone()),
                    neutral,
                )
                .await?;
                let sha = String::from_utf8_lossy(&out).trim().to_owned();
                if !catfile::is_sha(&sha) {
                    return Err(err("git_failed", "git hash-object: unexpected output"));
                }
                (Some(sha), MODE_LINK, None)
            }
        };
        let entry = index.get(rel);
        snaps.push(PathSnap {
            path: rel.clone(),
            blob,
            mode,
            index_blob: entry.map(|(_, sha)| sha.clone()),
            index_mode: entry.map(|(mode, _)| *mode),
            tracked: tracked.contains(rel),
            disk_hash: String::new(),
            perm,
            index_stages: stages.get(rel).cloned().unwrap_or_default(),
        });
    }
    Ok(snaps)
}

/// Empreinte du disque à `rel` : `""` absent (un parent fichier compris) ; `dir` un dossier ; SHA-256 du mode
/// et des octets (d'un lien : son texte). Un fichier de plus de `FILE_MAX` : taille et date. `None` : hors de l'arbre, spécial ou illisible — jamais
/// égal à une empreinte scellée.
pub(crate) fn fingerprint(ws: &Path, rel: &str) -> Option<String> {
    let path = checked(rel).ok()?;
    if !inside(ws, &path) {
        return under_file(ws, &path).then(String::new);
    }
    let full = ws.join(&path);
    let meta = match std::fs::symlink_metadata(&full) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(String::new()),
        other => other.ok()?,
    };
    let mut hash = Sha256::new();
    if meta.is_dir() {
        // Un dossier a pris la place du fichier (RR1) : `put` le refuse s'il est encore là à la remise.
        return Some("dir".into());
    }
    if meta.file_type().is_symlink() {
        hash.update(format!("{MODE_LINK:o}\0"));
        hash.update(link_target(&full).ok()?);
    } else if meta.is_file() {
        let file = open_regular(&full).ok()?;
        let meta = file.metadata().ok()?;
        if meta.len() > FILE_MAX {
            let mtime = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            return Some(format!("big:{}:{}", meta.len(), mtime.as_nanos()));
        }
        hash.update(format!("{:o}\0", file_mode(&meta)));
        let mut buf = Vec::new();
        file.take(FILE_MAX + 1).read_to_end(&mut buf).ok()?;
        hash.update(&buf);
    } else {
        return None;
    }
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Empreinte du disque après l'écriture, chemin par chemin (dans le processus ; bloquant).
pub(crate) fn seal(snaps: &mut [PathSnap], ws: &Path) {
    for s in snaps {
        s.disk_hash = fingerprint(ws, &s.path).unwrap_or_else(|| "?".into());
    }
}

/// Chemins dont l'empreinte actuelle n'est plus celle d'après l'écriture (bloquant).
pub(crate) fn changed_since(ws: &Path, snaps: &[PathSnap]) -> Vec<String> {
    snaps
        .iter()
        .filter(|s| fingerprint(ws, &s.path).as_ref() != Some(&s.disk_hash))
        .map(|s| s.path.clone())
        .collect()
}

/// Contenu de chaque blob de `snaps` (`None` : chemin absent), lu avant toute écriture : un blob élagué
/// refuse tout (`undo_stale`) sans rien avoir touché.
pub(crate) async fn fetch(
    checkout: &Path,
    snaps: &[PathSnap],
) -> Result<Vec<Option<Vec<u8>>>, v1::Error> {
    let mut out = Vec::with_capacity(snaps.len());
    for s in snaps {
        out.push(match &s.blob {
            Some(sha) => Some(catfile::read_blob(checkout, sha, FILE_MAX as usize).await?),
            None => None,
        });
    }
    Ok(out)
}

/// Écrit `content` dans le fichier `rel` (à côté puis renommé, comme `put`), droits du fichier en place
/// gardés ; absent : 0644.
pub(crate) fn write_file(ws: &Path, rel: &str, content: &[u8]) -> std::io::Result<()> {
    let existing = checked(rel)
        .ok()
        .filter(|p| inside(ws, p))
        .and_then(|p| std::fs::symlink_metadata(ws.join(p)).ok())
        .filter(|m| m.is_file());
    let snap = PathSnap {
        path: rel.to_owned(),
        mode: existing.as_ref().map_or(MODE_FILE, file_mode),
        perm: Some(existing.as_ref().and_then(file_perm).unwrap_or(0o644)),
        ..Default::default()
    };
    put(ws, &snap, Some(content))
}

/// Remet `rel` sur le disque : absent, lien, ou fichier (écrit à côté puis renommé : un lien posé là est
/// remplacé, jamais suivi). Refus si un parent sort de l'arbre ou si un dossier occupe le chemin.
fn put(ws: &Path, snap: &PathSnap, content: Option<&[u8]>) -> std::io::Result<()> {
    let refused = |why: &str| std::io::Error::other(why.to_owned());
    let rel = checked(&snap.path).map_err(|_| refused("invalid path"))?;
    if !inside(ws, &rel) {
        return Err(refused("outside the worktree"));
    }
    let full = ws.join(&rel);
    let existing = std::fs::symlink_metadata(&full).ok();
    if existing.as_ref().is_some_and(|m| m.is_dir()) {
        return Err(refused("a directory is in the way"));
    }
    let Some(content) = content else {
        return match existing {
            Some(_) => std::fs::remove_file(&full),
            None => Ok(()),
        };
    };
    let parent = full.parent().ok_or_else(|| refused("no parent"))?;
    std::fs::create_dir_all(parent)?;
    // Recréés à l'instant : un lien glissé entre-temps est refusé.
    if !inside(ws, &rel) {
        return Err(refused("outside the worktree"));
    }
    #[cfg(unix)]
    if snap.mode == MODE_LINK {
        use std::os::unix::ffi::OsStrExt;
        if existing.is_some() {
            std::fs::remove_file(&full)?;
        }
        return std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(content), &full);
    }
    let name = full.file_name().ok_or_else(|| refused("no file name"))?;
    let temp = parent.join(format!(
        ".{}.nyris-{}",
        name.to_string_lossy(),
        uuid::Uuid::now_v7()
    ));
    // Créé 0600, droits d'origine posés avant le renommage : un `.env` en 0600 ne passe jamais par 0644.
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temp)?;
        std::io::Write::write_all(&mut file, content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let fallback = if snap.mode == MODE_EXEC { 0o700 } else { 0o600 };
            let perm = snap.perm.unwrap_or(fallback) & 0o777;
            file.set_permissions(std::fs::Permissions::from_mode(perm))?;
        }
        drop(file);
        std::fs::rename(&temp, &full)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Remet `snaps` (contenus de `fetch`, dans le même ordre) : disque, puis index (`update-index -z
/// --index-info`, mode 0 pour retirer une entrée). Rend les chemins refusés à l'écriture.
pub(crate) async fn write_back(
    ws: &Path,
    snaps: &[PathSnap],
    contents: Vec<Option<Vec<u8>>>,
    neutral: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    let (root, list) = (ws.to_path_buf(), snaps.to_vec());
    let refused = tokio::task::spawn_blocking(move || {
        let mut refused = Vec::new();
        for (s, c) in list.iter().zip(&contents) {
            if let Err(e) = put(&root, s, c.as_deref()) {
                tracing::warn!(path = %s.path, error = %e, "snapshot path not restored");
                refused.push(s.path.clone());
            }
        }
        refused
    })
    .await
    .map_err(blocking_err)?;
    let mut zero = None;
    let mut info = Vec::new();
    for s in snaps.iter().filter(|s| !refused.contains(&s.path)) {
        let (mode, sha) = match (&s.index_blob, s.index_mode) {
            (Some(sha), Some(mode)) => (mode, sha.clone()),
            _ => {
                if zero.is_none() {
                    let args = ["rev-parse", "--show-object-format"];
                    let out = git_out(
                        ws,
                        Kind::Read(GIT_TIMEOUT),
                        &args,
                        Vec::new(),
                        None,
                        neutral,
                    )
                    .await?;
                    let len = if String::from_utf8_lossy(&out).trim() == "sha256" {
                        64
                    } else {
                        40
                    };
                    zero = Some("0".repeat(len));
                }
                (0, zero.clone().unwrap_or_default())
            }
        };
        info.extend_from_slice(format!("{mode:o} {sha}\t{}\0", s.path).as_bytes());
        // Conflit d'avant (aucune étape 0) : le chemin retiré ci-dessus (`mode` 0), puis chaque étape remise.
        for (mode, sha, stage) in &s.index_stages {
            info.extend_from_slice(format!("{mode:o} {sha} {stage}\t{}\0", s.path).as_bytes());
        }
    }
    if !info.is_empty() {
        let args = ["update-index", "-z", "--index-info"];
        git_out(ws, Kind::Write, &args, Vec::new(), Some(info), neutral).await?;
    }
    Ok(refused)
}

/// Remet les chemins de `snaps` dont l'empreinte est encore celle d'après l'écriture : contenu par
/// `read_blob` (emplacement `checkout`), mode, lien ; entrée d'index. Rend les chemins refusés (modifiés
/// depuis, ou impossibles à écrire) ; les autres sont remis.
/// Test seulement : « Annuler » enchaîne lui-même `changed_since`, `fetch` et `write_back` (une
/// réinitialisation dure lit ses blobs avant `reset --keep`).
#[cfg(all(test, unix))]
pub(crate) async fn restore(
    ws: &Path,
    checkout: &Path,
    snaps: &[PathSnap],
    neutral: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    let (root, list) = (ws.to_path_buf(), snaps.to_vec());
    let mut refused = tokio::task::spawn_blocking(move || changed_since(&root, &list))
        .await
        .map_err(blocking_err)?;
    let keep: Vec<PathSnap> = snaps
        .iter()
        .filter(|s| !refused.contains(&s.path))
        .cloned()
        .collect();
    let contents = fetch(checkout, &keep).await?;
    refused.extend(write_back(ws, &keep, contents, neutral).await?);
    Ok(refused)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    fn sealed(ws: &Path, mut snaps: Vec<PathSnap>) -> Vec<PathSnap> {
        seal(&mut snaps, ws);
        snaps
    }

    /// Un fichier suivi modifié, un non suivi dans un dossier, un lien : pris, abandonnés (disque et
    /// index), puis remis ; un chemin modifié depuis l'abandon est refusé, les autres remis.
    #[tokio::test]
    async fn take_seal_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let ws = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(ws.join("suivi"), "v1\n").unwrap();
        std::fs::write(ws.join("autre"), "a1\n").unwrap();
        sh_git(&ws, &["add", "suivi", "autre"]);
        sh_git(&ws, &["commit", "-q", "-m", "base"]);
        std::fs::write(ws.join("suivi"), "v2 indexé\n").unwrap();
        sh_git(&ws, &["add", "suivi"]);
        std::fs::write(ws.join("suivi"), "v3 disque\n").unwrap();
        std::fs::write(ws.join("autre"), "a2\n").unwrap();
        std::fs::create_dir(ws.join("neuf")).unwrap();
        std::fs::write(ws.join("neuf/x.sh"), "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(ws.join("neuf/x.sh"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        std::os::unix::fs::symlink("suivi", ws.join("lien")).unwrap();
        let paths: Vec<String> = ["suivi", "autre", "neuf", "lien"].map(String::from).into();
        let snaps = take(&ws, &paths, &Neutral::default()).await.unwrap();
        let names: Vec<&str> = snaps.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(names, ["autre", "lien", "neuf/x.sh", "suivi"]);
        assert!(snaps[3].tracked && snaps[3].index_blob.is_some());
        assert!(!snaps[2].tracked && snaps[2].mode == MODE_EXEC);
        assert_eq!(snaps[1].mode, MODE_LINK);
        // Abandon : tout revient à HEAD, le non suivi et le lien partent.
        sh_git(&ws, &["checkout", "-q", "HEAD", "--", "suivi", "autre"]);
        std::fs::remove_dir_all(ws.join("neuf")).unwrap();
        std::fs::remove_file(ws.join("lien")).unwrap();
        let snaps = sealed(&ws, snaps);
        // Modifié depuis par un agent : jamais écrasé.
        std::fs::write(ws.join("autre"), "agent\n").unwrap();
        let refused = restore(&ws, &ws, &snaps, &Neutral::default())
            .await
            .unwrap();
        assert_eq!(refused, ["autre"]);
        assert_eq!(
            std::fs::read_to_string(ws.join("suivi")).unwrap(),
            "v3 disque\n"
        );
        assert_eq!(
            std::fs::read_to_string(ws.join("autre")).unwrap(),
            "agent\n"
        );
        let mode = std::fs::metadata(ws.join("neuf/x.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(
            std::fs::read_link(ws.join("lien")).unwrap(),
            Path::new("suivi")
        );
        let out = std::process::Command::new("git")
            .args(["show", ":suivi"])
            .current_dir(&ws)
            .envs(isolated_env(dir.path()))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "v2 indexé\n");
    }

    /// Un fichier en 0600 (`.env`) pris puis remis revient en 0600, jamais lisible par tous.
    #[tokio::test]
    async fn restore_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ws = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(ws.join(".env"), "TOKEN=x\n").unwrap();
        std::fs::set_permissions(ws.join(".env"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let snaps = take(&ws, &[".env".into()], &Neutral::default())
            .await
            .unwrap();
        assert_eq!(snaps[0].perm, Some(0o600));
        std::fs::remove_file(ws.join(".env")).unwrap();
        let snaps = sealed(&ws, snaps);
        let refused = restore(&ws, &ws, &snaps, &Neutral::default())
            .await
            .unwrap();
        assert!(refused.is_empty(), "{refused:?}");
        let mode = std::fs::metadata(ws.join(".env"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(
            std::fs::read_to_string(ws.join(".env")).unwrap(),
            "TOKEN=x\n"
        );
    }

    /// Un fichier non suivi en 0600 (`.env`) pris : son objet libre (et un dossier de répartition créé pour
    /// lui) n'est lisible ni du groupe ni des autres.
    #[tokio::test]
    async fn snapshot_objects_stay_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ws = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let secret = format!("TOKEN={}\n", uuid::Uuid::now_v7());
        std::fs::write(ws.join(".env"), &secret).unwrap();
        std::fs::set_permissions(ws.join(".env"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let out = std::process::Command::new("git")
            .args(["hash-object", ".env"])
            .current_dir(&ws)
            .envs(isolated_env(dir.path()))
            .output()
            .unwrap();
        let sha = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        let fanout = ws.join(".git/objects").join(&sha[..2]);
        let fresh = !fanout.exists();
        let snaps = take(&ws, &[".env".into()], &Neutral::default())
            .await
            .unwrap();
        assert_eq!(snaps[0].blob.as_deref(), Some(sha.as_str()));
        let object = fanout.join(&sha[2..]);
        let mode = std::fs::metadata(&object).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "objet en {:o}", mode & 0o777);
        if fresh {
            let mode = std::fs::metadata(&fanout).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "dossier en {:o}", mode & 0o777);
        }
    }

    /// Jamais hors de l'arbre : `..`, `.git`, absolu, parent qui est un lien ; FIFO refusée sans bloquer ;
    /// un lien vers un fichier extérieur est pris par son texte, jamais par le contenu visé.
    #[tokio::test]
    async fn never_leaves_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let ws = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let outside = dir.path().join("dehors");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret"), "SECRET\n").unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("passage")).unwrap();
        for bad in [
            "../dehors/secret",
            ".git/config",
            ".GIT/config",
            "/etc/hosts",
            "passage/secret",
        ] {
            let e = take(&ws, &[bad.into()], &Neutral::default())
                .await
                .unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{bad}");
        }
        let fifo = ws.join("tube");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: chemin C valide, terminé par NUL.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let e = take(&ws, &["tube".into()], &Neutral::default())
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        assert_eq!(fingerprint(&ws, "tube"), None);
        // Restaurer à travers un parent lien : refusé, rien n'est écrit dehors.
        let snap = PathSnap {
            path: "passage/secret".into(),
            blob: None,
            disk_hash: String::new(),
            ..Default::default()
        };
        let refused = restore(&ws, &ws, &[snap], &Neutral::default())
            .await
            .unwrap();
        assert_eq!(refused, ["passage/secret"]);
        assert!(outside.join("secret").exists());
        // Lien vers un fichier extérieur : son texte, pas « SECRET ».
        std::os::unix::fs::symlink(outside.join("secret"), ws.join("vers")).unwrap();
        let snaps = take(&ws, &["vers".into()], &Neutral::default())
            .await
            .unwrap();
        let blob = catfile::read_blob(&ws, snaps[0].blob.as_ref().unwrap(), 4096)
            .await
            .unwrap();
        assert_eq!(blob, outside.join("secret").to_str().unwrap().as_bytes());
    }
}
