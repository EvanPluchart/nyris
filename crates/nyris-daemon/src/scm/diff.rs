//! Lectures du diff (J5b, spec §5.5) : sources, liste des fichiers, patch d'un fichier, budgets, décodage
//! windows-1252. Plafonds d'après Orca (MIT, commit `aa011193`,
//! `src/shared/source-control/diff/large-diff-render-limit.ts`, `src/main/git/source-control/git-show-max-bytes.ts`),
//! code écrit pour Nyris.
//!
//! Chaque git passe par `scm::reader` (relevé, `status_lock` tenu jusqu'au dernier git, `Reader.neutral`), file
//! `Interactive`, `Kind::Read(60 s)`, `--no-ext-diff --no-textconv`, `--ignore-submodules=all` non approuvé
//! (`git::status_args`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;
use v1::DiffSourceKind as K;

use super::admission::Queue;
use super::exec::{GitCmd, Kind, STATUS_TIMEOUT};
use super::{Reader, blob, snapshot, stage};
use crate::projects::discovery::db_err;
use crate::projects::operations::OpCtx;
use crate::projects::{bases, err, git};

/// Arbre vide SHA-1 (un dépôt SHA-256 le relit par `hash-object`).
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Fichiers listés au plus (`truncated`, `total`).
const LIST_MAX: usize = 5000;
/// Octets de chemins (`path` et `old_path`) gardés au plus dans la liste : un nom de git peut faire
/// 64 Kio (`FIELD_MAX`) ; au-delà, compté sans être gardé (`truncated`).
const LIST_BYTES_MAX: usize = 8 << 20;
/// Patch gardé au plus ; au-delà, compté sans être gardé (`too_large`).
pub(crate) const PATCH_MAX: u64 = 8 << 20;
/// Lignes d'un côté au plus (Orca `MAX_RENDERED_DIFF_LINES_PER_SIDE`).
const SIDE_LINES_MAX: u64 = 120_000;
/// Caractères au plus (Orca `MAX_RENDERED_DIFF_COMBINED_CHARACTERS`).
const CHARS_MAX: u64 = 6_000_000;
/// Début d'un fichier où un NUL dit « binaire ».
const BINARY_PROBE: usize = 8192;
/// Révision d'une source, octets au plus.
const REV_MAX: usize = 256;

/// Octets 0x80 à 0x9F de windows-1252 ; les cinq non définis gardent leur point de code C1 (WHATWG).
const CP1252: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

/// Arguments de git d'une source (après toutes les options : `--cached`, `--end-of-options`, révisions) et
/// ses deux côtés : révision (sha une fois résolue), `:0` pour l'index, vide pour le worktree.
#[derive(Debug, PartialEq)]
pub(crate) struct SourceArgs {
    pub args: Vec<OsString>,
    pub old_rev: String,
    pub new_rev: String,
}

/// Révision venue du client : ni vide, ni option, ni caractère de contrôle, `REV_MAX` octets au plus.
pub(crate) fn rev_ok(rev: &str) -> Result<&str, v1::Error> {
    let bad = rev.is_empty()
        || rev.starts_with('-')
        || rev.len() > REV_MAX
        || rev.chars().any(char::is_control);
    match bad {
        true => Err(err("invalid_argument", format!("invalid revision {rev:?}"))),
        false => Ok(rev),
    }
}

/// Arguments de la source `src` ; `merge_base` : sha de `merge-base` d'une branche (`BRANCH`) ou d'une plage
/// symétrique (`RANGE`).
pub(crate) fn source_args(
    src: &v1::DiffSource,
    merge_base: Option<&str>,
) -> Result<SourceArgs, v1::Error> {
    let rev = |r: &str| rev_ok(r).map(str::to_owned);
    let (flags, revs, old_rev, new_rev): (&[&str], Vec<String>, String, String) = match src.kind() {
        K::DiffSourceUnstaged => (&[], vec![], ":0".into(), String::new()),
        K::DiffSourceStaged => (&["--cached"], vec![], "HEAD".into(), ":0".into()),
        K::DiffSourceHead => (&[], vec!["HEAD".into()], "HEAD".into(), String::new()),
        K::DiffSourceBranch => {
            let mb = rev(merge_base.unwrap_or_default())?;
            (&[], vec![mb.clone()], mb, String::new())
        }
        K::DiffSourceCommit => {
            let a = rev(&src.a)?;
            let parent = format!("{a}^{}", u64::from(src.parent) + 1);
            (&[], vec![parent.clone(), a.clone()], parent, a)
        }
        K::DiffSourceRange => {
            let (a, b) = (rev(&src.a)?, rev(&src.b)?);
            let dots = if src.symmetric { "..." } else { ".." };
            let old = match (src.symmetric, merge_base) {
                (true, Some(mb)) => mb.to_owned(),
                _ => a.clone(),
            };
            (&[], vec![format!("{a}{dots}{b}")], old, b)
        }
        K::DiffSourceReview => return Err(err("unsupported", "review diffs arrive with J5d")),
        K::DiffSourceUnspecified => return Err(err("invalid_argument", "no diff source")),
    };
    let mut args: Vec<OsString> = flags.iter().map(OsString::from).collect();
    if !revs.is_empty() {
        args.push("--end-of-options".into());
        args.extend(revs.into_iter().map(OsString::from));
    }
    Ok(SourceArgs {
        args,
        old_rev,
        new_rev,
    })
}

/// Liste de `diff --raw --numstat -z -M --full-index --no-abbrev` : `limit` fichiers au plus, et leur nombre
/// total. Un chemin en conflit (`U`) n'est listé qu'une fois.
#[cfg(test)]
fn parse_raw_numstat_z(z: &[u8], limit: usize) -> (Vec<v1::DiffFileEntry>, u32) {
    let mut p = RawNumstat::new(limit);
    p.feed(z);
    p.finish()
}

/// Champ au plus gardé en cours de lecture ; au-delà, coupé (un nom de git n'a pas de longueur maximale).
const FIELD_MAX: usize = 64 << 10;

/// Appelle `f` pour chaque champ fini par NUL de `chunk` ; le dernier, inachevé, attend dans `partial`.
pub(crate) fn nul_fields(partial: &mut Vec<u8>, chunk: &[u8], mut f: impl FnMut(&[u8])) {
    let keep = |partial: &mut Vec<u8>, bytes: &[u8]| {
        let room = FIELD_MAX.saturating_sub(partial.len()).min(bytes.len());
        partial.extend_from_slice(&bytes[..room]);
    };
    let mut rest = chunk;
    while let Some(at) = rest.iter().position(|&b| b == 0) {
        keep(partial, &rest[..at]);
        f(partial);
        partial.clear();
        rest = &rest[at + 1..];
    }
    keep(partial, rest);
}

/// Où en est la lecture : `--raw` (méta, puis un ou deux chemins), puis `--numstat`.
#[derive(Default)]
enum Step {
    #[default]
    Meta,
    Path(v1::DiffFileEntry, bool),
    NewPath(v1::DiffFileEntry, String),
    /// Champs de chemins d'un `--numstat` de renommage, sautés.
    Skip(u8),
}

/// Lecture en flux de `diff --raw --numstat -z` : `limit` fichiers et `LIST_BYTES_MAX` octets de chemins
/// gardés au plus, le reste seulement compté (une sortie géante ne tient jamais en mémoire). Les deux sections sont dans le même ordre ; un
/// chemin en conflit sort deux fois de suite (`U`, puis sa modification) : compté une fois, `U` gardé.
pub(crate) struct RawNumstat {
    limit: usize,
    partial: Vec<u8>,
    /// Fichiers gardés et le rang de leur enregistrement `--raw`, où se rapporte le `--numstat` de même rang.
    files: Vec<(usize, v1::DiffFileEntry)>,
    total: u32,
    /// Octets de chemins gardés.
    bytes: usize,
    raws: usize,
    stats: usize,
    /// Chemin du dernier enregistrement `--raw` et s'il est `U`.
    last: Option<(String, bool)>,
    step: Step,
}

impl RawNumstat {
    pub(crate) fn new(limit: usize) -> Self {
        RawNumstat {
            limit,
            partial: Vec::new(),
            files: Vec::new(),
            total: 0,
            bytes: 0,
            raws: 0,
            stats: 0,
            last: None,
            step: Step::Meta,
        }
    }

    pub(crate) fn feed(&mut self, chunk: &[u8]) {
        let mut partial = std::mem::take(&mut self.partial);
        nul_fields(&mut partial, chunk, |f| self.field(f));
        self.partial = partial;
    }

    #[cfg(test)]
    fn kept(&self) -> usize {
        self.files.len()
    }

    pub(crate) fn finish(self) -> (Vec<v1::DiffFileEntry>, u32) {
        (self.files.into_iter().map(|(_, e)| e).collect(), self.total)
    }

    fn field(&mut self, f: &[u8]) {
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let blob = |s: &str| match s.bytes().all(|b| b == b'0') {
            true => String::new(),
            false => s.to_owned(),
        };
        match std::mem::take(&mut self.step) {
            // `:<mode> <mode> <sha> <sha> <lettre>[score]`.
            Step::Meta if f.starts_with(b":") => {
                let meta = text(&f[1..]);
                let m: Vec<&str> = meta.split(' ').collect();
                let [old_mode, new_mode, old_sha, new_sha, status] = m[..] else {
                    return;
                };
                let letter = &status[..status.len().min(1)];
                let e = v1::DiffFileEntry {
                    status: letter.to_owned(),
                    submodule: old_mode == "160000" || new_mode == "160000",
                    old_blob: blob(old_sha),
                    new_blob: blob(new_sha),
                    ..Default::default()
                };
                self.step = Step::Path(e, matches!(letter, "R" | "C"));
            }
            Step::Path(e, true) => self.step = Step::NewPath(e, text(f)),
            Step::Path(e, false) => self.record(v1::DiffFileEntry { path: text(f), ..e }),
            Step::NewPath(e, old_path) => self.record(v1::DiffFileEntry {
                path: text(f),
                old_path,
                ..e
            }),
            Step::Skip(n) => {
                if n > 1 {
                    self.step = Step::Skip(n - 1);
                }
            }
            // `<ajouts>\t<retraits>\t<chemin>`, ou `…\t` puis `<ancien>`, `<nouveau>` ; `-\t-` : binaire.
            Step::Meta => {
                let stat = text(f);
                let mut parts = stat.splitn(3, '\t');
                let (adds, dels) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                if parts.next().is_some_and(str::is_empty) {
                    self.step = Step::Skip(2);
                }
                let rank = self.stats;
                self.stats += 1;
                if let Ok(i) = self.files.binary_search_by_key(&rank, |(r, _)| *r) {
                    let e = &mut self.files[i].1;
                    e.binary = adds == "-" && dels == "-";
                    e.additions = adds.parse().unwrap_or(0);
                    e.deletions = dels.parse().unwrap_or(0);
                }
            }
        }
    }

    fn record(&mut self, e: v1::DiffFileEntry) {
        let rank = self.raws;
        self.raws += 1;
        let unmerged = e.status == "U";
        let twice = self
            .last
            .as_ref()
            .is_some_and(|(p, u)| *p == e.path && (*u || unmerged));
        if twice {
            // Seul `U` reste : il remplace la modification gardée juste avant lui.
            if unmerged && let Some(kept) = self.files.last_mut().filter(|(r, _)| *r + 1 == rank) {
                *kept = (rank, e);
            }
            return;
        }
        self.total += 1;
        self.last = Some((e.path.clone(), unmerged));
        let size = e.path.len() + e.old_path.len();
        if self.files.len() < self.limit && self.bytes + size <= LIST_BYTES_MAX {
            self.bytes += size;
            self.files.push((rank, e));
        } else {
            // Liste pleine : plus rien de gardé, pas même un plus petit (la liste reste un début).
            self.limit = 0;
        }
    }
}

/// Patch d'un fichier découpé : blobs de la ligne `index`, binaire, blocs (`@@` et plage d'octets), en-tête.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct PatchParts {
    pub index: Option<(String, String)>,
    pub binary: bool,
    pub hunks: Vec<(v1::HunkInfo, Range<usize>)>,
    pub header: Range<usize>,
}

/// Découpe le patch d'un seul fichier.
pub(crate) fn split_patch(raw: &[u8]) -> PatchParts {
    let mut parts = PatchParts {
        header: 0..raw.len(),
        ..Default::default()
    };
    let mut open: Option<(v1::HunkInfo, usize)> = None;
    let mut at = 0;
    for (n, line) in raw.split_inclusive(|&b| b == b'\n').enumerate() {
        let start = at;
        at += line.len();
        if let Some(h) = line
            .starts_with(b"@@ ")
            .then(|| hunk(line, n as u32))
            .flatten()
        {
            match open.take() {
                Some((info, s)) => parts.hunks.push((info, s..start)),
                None => parts.header = 0..start,
            }
            open = Some((h, start));
        } else if open.is_none() {
            let line = line.strip_suffix(b"\n").unwrap_or(line);
            if let Some(rest) = line.strip_prefix(b"index ") {
                let rest = String::from_utf8_lossy(rest);
                let shas = rest.split(' ').next().unwrap_or_default();
                if let Some((a, b)) = shas.split_once("..") {
                    parts.index = Some((a.to_owned(), b.to_owned()));
                }
            }
            if line.starts_with(b"Binary files ") || line == b"GIT binary patch" {
                parts.binary = true;
            }
        }
    }
    if let Some((info, s)) = open {
        parts.hunks.push((info, s..at));
    }
    parts
}

/// `@@ -a[,b] +c[,d] @@…`, ligne `line` du patch.
fn hunk(line: &[u8], line_no: u32) -> Option<v1::HunkInfo> {
    let end = line[3..].windows(3).position(|w| w == b" @@")? + 3;
    let ranges = std::str::from_utf8(&line[3..end]).ok()?;
    let (old, new) = ranges.split_once(' ')?;
    let range = |s: &str| -> Option<(u32, u32)> {
        match s.split_once(',') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    let (old_start, old_lines) = range(old.strip_prefix('-')?)?;
    let (new_start, new_lines) = range(new.strip_prefix('+')?)?;
    Some(v1::HunkInfo {
        old_start,
        old_lines,
        new_start,
        new_lines,
        line: line_no,
    })
}

/// NUL dans les `BINARY_PROBE` premiers octets.
pub(crate) fn looks_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_PROBE)].contains(&0)
}

/// Encodage dit par la marque d'ordre des octets (UTF-32 avant UTF-16 : `FF FE 00 00` commence comme
/// `FF FE`).
pub(crate) fn bom(bytes: &[u8]) -> Option<&'static str> {
    const MARKS: [(&[u8], &str); 5] = [
        (b"\xef\xbb\xbf", "utf-8"),
        (b"\xff\xfe\0\0", "utf-32le"),
        (b"\0\0\xfe\xff", "utf-32be"),
        (b"\xff\xfe", "utf-16le"),
        (b"\xfe\xff", "utf-16be"),
    ];
    MARKS
        .iter()
        .find(|(m, _)| bytes.starts_with(m))
        .map(|(_, e)| *e)
}

/// Texte de `raw` : UTF-8 valide (marque retirée) → encodage `""` ; sinon windows-1252, un caractère par
/// octet (nombre de lignes et en-têtes `@@` inchangés). La marque n'est retirée qu'en tête : un contenu nu ;
/// un patch commence par `diff --git` et garde celle de ses lignes (T3 le réapplique tel quel).
pub(crate) fn decode(raw: &[u8]) -> (String, &'static str) {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    match std::str::from_utf8(raw) {
        Ok(text) => (text.to_owned(), ""),
        Err(_) => {
            let char_of = |b: u8| match b {
                0x80..=0x9f => CP1252[usize::from(b - 0x80)],
                _ => char::from(b),
            };
            (raw.iter().copied().map(char_of).collect(), "windows-1252")
        }
    }
}

/// Patch trop gros pour être montré : plus de `PATCH_MAX` octets, de `SIDE_LINES_MAX` lignes d'un côté ou
/// de `CHARS_MAX` caractères.
pub(crate) fn over_budget(raw_len: u64, lines_old: u64, lines_new: u64, chars: u64) -> bool {
    raw_len > PATCH_MAX
        || lines_old > SIDE_LINES_MAX
        || lines_new > SIDE_LINES_MAX
        || chars > CHARS_MAX
}

/// Patch d'un fichier non suivi `path`, de contenu `bytes`, comme git l'écrirait.
pub(crate) fn added_file_patch(path: &str, bytes: &[u8]) -> Vec<u8> {
    let mut p = format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n"
    )
    .into_bytes();
    if bytes.is_empty() {
        return p;
    }
    p.extend_from_slice(format!("@@ -0,0 +1,{} @@\n", count_lines(bytes)).as_bytes());
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        p.push(b'+');
        p.extend_from_slice(line);
    }
    if !bytes.ends_with(b"\n") {
        p.extend_from_slice(b"\n\\ No newline at end of file\n");
    }
    p
}

/// Image que l'app sait montrer, d'après l'extension (toute casse).
pub(crate) fn is_image(path: &str) -> bool {
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    // Jamais svg : du texte, montré en diff ; son rendu n'a pas de budget (revue T5).
    ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"].contains(&ext.as_str())
}

/// Commande à copier (« Copier la commande git diff ») : `git diff <arguments de la source> -- <chemins>`.
pub(crate) fn diff_command(sa: &SourceArgs, paths: &[&str]) -> String {
    let quoted = |s: &str| match !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-^~:@+=,".contains(&b))
    {
        true => s.to_owned(),
        false => format!("'{}'", s.replace('\'', "'\\''")),
    };
    let mut c = String::from("git diff");
    for a in sa.args.iter().filter(|a| *a != "--end-of-options") {
        c.push(' ');
        c.push_str(&quoted(&a.to_string_lossy()));
    }
    c.push_str(" --");
    for p in paths {
        c.push(' ');
        c.push_str(&quoted(p));
    }
    c
}

/// Lignes d'un texte lu en flux, rien gardé ; `None` : binaire (NUL dans les `BINARY_PROBE` premiers octets),
/// lu jusque-là seulement.
fn text_lines(r: &mut impl std::io::Read) -> std::io::Result<Option<u64>> {
    let mut head = Vec::with_capacity(BINARY_PROBE);
    r.by_ref()
        .take(BINARY_PROBE as u64)
        .read_to_end(&mut head)?;
    if looks_binary(&head) {
        return Ok(None);
    }
    let newlines = |b: &[u8]| b.iter().filter(|&&c| c == b'\n').count() as u64;
    let (mut lines, mut last) = (newlines(&head), head.last().copied());
    let mut buf = vec![0; 64 << 10];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        lines += newlines(&buf[..n]);
        last = Some(buf[n - 1]);
    }
    Ok(Some(lines + u64::from(last.is_some_and(|b| b != b'\n'))))
}

/// Lignes de `bytes` (une dernière sans fin de ligne compte).
fn count_lines(bytes: &[u8]) -> u64 {
    bytes.split_inclusive(|&b| b == b'\n').count() as u64
}

// Requêtes.

/// Sources où le worktree est un côté : non suivis listés, conflits renvoyés à leur vue.
fn worktree_side(kind: K) -> bool {
    matches!(
        kind,
        K::DiffSourceUnstaged | K::DiffSourceHead | K::DiffSourceBranch
    )
}

/// Un git de lecture de `r`, neutralisé.
fn read_cmd(r: &Reader, args: Vec<OsString>) -> GitCmd {
    let mut cmd = GitCmd::new(&r.path, Queue::Interactive, Kind::Read(STATUS_TIMEOUT), &[]);
    cmd.args = args;
    r.neutral.apply(&mut cmd);
    cmd
}

pub(crate) async fn read(
    r: &Reader,
    args: &[&str],
    stdin: Option<Vec<u8>>,
) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = read_cmd(r, args.iter().map(OsString::from).collect());
    cmd.stdin = stdin;
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

/// `git diff --no-color --no-ext-diff --no-textconv <opts>` (`--ignore-submodules=all` non approuvé), puis la
/// source. `--no-color` : un `color.ui=always` de l'utilisateur casserait l'analyse.
fn diff_args(r: &Reader, opts: &[&str], sa: &SourceArgs) -> Vec<OsString> {
    let mut base = vec!["diff", "--no-color", "--no-ext-diff", "--no-textconv"];
    base.extend_from_slice(opts);
    let mut args: Vec<OsString> = git::status_args(&base, &r.neutral.env)
        .into_iter()
        .map(OsString::from)
        .collect();
    args.extend(sa.args.iter().cloned());
    args
}

/// Base d'une source `BRANCH` : celle de l'espace, sinon celle de l'emplacement, sinon la base détectée.
async fn branch_base(ctx: &OpCtx, src: &v1::DiffSource) -> Result<Option<String>, v1::Error> {
    if src.kind() != K::DiffSourceBranch {
        return Ok(None);
    }
    let (stored, main) = {
        let db = ctx.projects.db();
        let ws = db.workspaces().map_err(db_err)?;
        let ws = ws.into_iter().find(|w| w.id == src.workspace_id);
        let checkouts = db.checkouts().map_err(db_err)?;
        let checkout = ws.as_ref().and_then(|w| {
            let id = w.checkout_id.as_deref()?;
            checkouts.into_iter().find(|c| c.id == id)
        });
        let stored = ws.and_then(|w| w.base_ref).filter(|b| !b.is_empty());
        let stored = stored.or(checkout.as_ref().and_then(|c| c.base_ref.clone()));
        (stored, checkout.map(|c| PathBuf::from(c.path)))
    };
    let base = match (stored.filter(|b| !b.is_empty()), main) {
        (Some(b), _) => b,
        (None, Some(main)) => bases::detect(&main).await,
        (None, None) => String::new(),
    };
    Ok(Some(base))
}

/// `merge-base --end-of-options <a> <b>`.
async fn merge_base(r: &Reader, a: &str, b: &str) -> Result<String, v1::Error> {
    match read(r, &["merge-base", "--end-of-options", a, b], None).await {
        Ok(out) => Ok(String::from_utf8_lossy(&out).trim().to_owned()),
        // Sortie 1, muette : aucun ancêtre commun.
        Err(e) if e.code == "git_failed" && e.message.trim().is_empty() => Err(err(
            "invalid_argument",
            format!("no common ancestor between {a} and {b}"),
        )),
        Err(e) => Err(e),
    }
}

/// Commit que désigne `rev`, ou `None`.
async fn commit_sha(r: &Reader, rev: &str) -> Result<Option<String>, v1::Error> {
    let spec = format!("{rev}^{{commit}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &spec,
    ];
    match read(r, &args, None).await {
        Ok(out) => Ok(Some(String::from_utf8_lossy(&out).trim().to_owned())),
        Err(e) if e.code == "git_failed" => Ok(None),
        Err(e) => Err(e),
    }
}

/// Arbre vide du format d'objets du dépôt.
async fn empty_tree(r: &Reader) -> Result<String, v1::Error> {
    let out = read(
        r,
        &["hash-object", "-t", "tree", "--stdin"],
        Some(Vec::new()),
    )
    .await?;
    let sha = String::from_utf8_lossy(&out).trim().to_owned();
    Ok(if sha.is_empty() {
        EMPTY_TREE.into()
    } else {
        sha
    })
}

/// Arguments de `src` pour `r`, côtés résolus en sha : `merge-base` d'abord (`BRANCH` contre `base`, plage
/// symétrique) ; sans commit (HEAD naissant, commit racine), l'ancien côté est l'arbre vide.
async fn prepare(
    r: &Reader,
    src: &v1::DiffSource,
    base: Option<&str>,
) -> Result<SourceArgs, v1::Error> {
    let mb = match src.kind() {
        K::DiffSourceBranch => {
            let base = base.unwrap_or_default();
            if base.is_empty() {
                return Err(err("invalid_argument", "no base branch for this workspace"));
            }
            Some(merge_base(r, rev_ok(base)?, "HEAD").await?)
        }
        K::DiffSourceRange if src.symmetric => {
            Some(merge_base(r, rev_ok(&src.a)?, rev_ok(&src.b)?).await?)
        }
        _ => None,
    };
    let mut sa = source_args(src, mb.as_deref())?;
    let rootless = matches!(src.kind(), K::DiffSourceHead | K::DiffSourceStaged)
        || (src.kind() == K::DiffSourceCommit && src.parent == 0);
    for new in [false, true] {
        let rev = if new { &sa.new_rev } else { &sa.old_rev }.clone();
        if rev.is_empty() || rev.starts_with(':') {
            continue;
        }
        let sha = match commit_sha(r, &rev).await? {
            Some(sha) => sha,
            None if !new && rootless => {
                let tree = empty_tree(r).await?;
                for a in sa.args.iter_mut().filter(|a| **a == *rev) {
                    *a = tree.clone().into();
                }
                tree
            }
            None => return Err(err("invalid_argument", format!("unknown revision {rev:?}"))),
        };
        *if new {
            &mut sa.new_rev
        } else {
            &mut sa.old_rev
        } = sha;
    }
    Ok(sa)
}

/// Taille de chaque objet `shas` (`cat-file --batch-check`) : `Some(None)` absent (élagué), rien pour un
/// objet qui n'est pas un blob.
pub(crate) async fn blob_sizes(
    r: &Reader,
    shas: &[&str],
) -> Result<HashMap<String, Option<u64>>, v1::Error> {
    let mut sizes = HashMap::new();
    if shas.is_empty() {
        return Ok(sizes);
    }
    let input: String = shas.iter().map(|s| format!("{s}\n")).collect();
    let out = read(r, &["cat-file", "--batch-check"], Some(input.into_bytes())).await?;
    for line in String::from_utf8_lossy(&out).lines() {
        match line.split(' ').collect::<Vec<_>>()[..] {
            [sha, "missing"] => {
                sizes.insert(sha.to_owned(), None);
            }
            [sha, "blob", size] => {
                sizes.insert(sha.to_owned(), size.parse().ok());
            }
            _ => {}
        }
    }
    Ok(sizes)
}

/// Taille d'un fichier du worktree, lien non suivi ; absent : 0.
fn disk_size(root: &Path, rel: &str) -> u64 {
    blob::worktree_file(root, rel)
        .and_then(|p| std::fs::symlink_metadata(p).map_err(|e| err("io", e.to_string())))
        .map_or(0, |m| m.len())
}

/// Entrée d'un fichier non suivi : taille par `metadata`, binaire reniflé sur `BINARY_PROBE` octets, lignes
/// comptées en flux pour un texte de `blob::BLOB_MAX` octets au plus (rien gardé). Lien : sa cible en texte.
fn untracked_entry(root: &Path, path: String) -> v1::DiffFileEntry {
    let mut e = v1::DiffFileEntry {
        status: "A".into(),
        untracked: true,
        ..Default::default()
    };
    let full = blob::worktree_file(root, &path).ok();
    let meta = full
        .as_ref()
        .and_then(|f| std::fs::symlink_metadata(f).ok());
    let lines = match (&full, &meta) {
        (Some(f), Some(m)) if m.is_symlink() => {
            snapshot::link_target(f).ok().map(|t| Some(count_lines(&t)))
        }
        (Some(f), Some(m)) => snapshot::open_regular(f).ok().and_then(|file| {
            // Au-delà de `BLOB_MAX`, seul le reniflage est lu.
            let cap = if m.len() > blob::BLOB_MAX {
                BINARY_PROBE as u64
            } else {
                u64::MAX
            };
            text_lines(&mut file.take(cap)).ok()
        }),
        _ => None,
    };
    match lines {
        Some(None) => {
            e.binary = true;
            e.new_size = meta.map_or(0, |m| m.len());
        }
        Some(Some(n)) if meta.is_some_and(|m| m.len() <= blob::BLOB_MAX) => e.additions = n as u32,
        _ => {}
    }
    e.path = path;
    e
}

/// `GitDiffList`.
pub(crate) async fn list(ctx: &OpCtx, src: v1::DiffSource) -> Result<v1::DiffSummary, v1::Error> {
    // Relevé d'abord : un emplacement refusé ne lance aucun git, pas même la détection de la base.
    let (r, held) = super::reader(ctx, &src.workspace_id).await?;
    let base = branch_base(ctx, &src).await?;
    let sa = prepare(&r, &src, base.as_deref()).await?;
    let opts = [
        "--raw",
        "--numstat",
        "-z",
        "-M",
        "--full-index",
        "--no-abbrev",
        "--ignore-submodules=dirty",
    ];
    // En flux : `LIST_MAX` fichiers et `LIST_BYTES_MAX` octets de chemins gardés au plus, le reste compté.
    let mut parsed = RawNumstat::new(LIST_MAX);
    read_cmd(&r, diff_args(&r, &opts, &sa))
        .run_streamed(|chunk| parsed.feed(chunk))
        .await?;
    let (mut files, mut total) = parsed.finish();
    let mut untracked = Vec::new();
    if worktree_side(src.kind()) {
        let args = ["ls-files", "--others", "--exclude-standard", "-z"];
        let mut room = LIST_MAX.saturating_sub(files.len());
        let used: usize = files.iter().map(|f| f.path.len() + f.old_path.len()).sum();
        let mut room_bytes = LIST_BYTES_MAX.saturating_sub(used);
        let mut partial = Vec::new();
        read_cmd(&r, args.iter().map(OsString::from).collect())
            .run_streamed(|chunk| {
                nul_fields(&mut partial, chunk, |name| {
                    total += 1;
                    if untracked.len() < room && name.len() <= room_bytes {
                        room_bytes -= name.len();
                        untracked.push(String::from_utf8_lossy(name).into_owned());
                    } else {
                        room = 0;
                    }
                });
            })
            .await?;
    }
    let shas: Vec<&str> = files
        .iter()
        .filter(|f| f.binary)
        .flat_map(|f| [f.old_blob.as_str(), f.new_blob.as_str()])
        .filter(|s| !s.is_empty())
        .collect();
    let sizes = blob_sizes(&r, &shas).await?;
    drop(held);
    let size = |sha: &str| sizes.get(sha).copied().flatten().unwrap_or(0);
    for f in files.iter_mut().filter(|f| f.binary) {
        f.old_size = size(&f.old_blob);
        f.new_size = match sa.new_rev.is_empty() {
            true => disk_size(&r.path, &f.path),
            false => size(&f.new_blob),
        };
    }
    let root = r.path.clone();
    let entries = tokio::task::spawn_blocking(move || {
        let entries = untracked.into_iter().map(|p| untracked_entry(&root, p));
        entries.collect::<Vec<_>>()
    });
    files.extend(
        entries
            .await
            .map_err(|e| err("io", format!("untracked files: {e}")))?,
    );
    Ok(v1::DiffSummary {
        additions: files.iter().map(|f| f.additions).sum(),
        deletions: files.iter().map(|f| f.deletions).sum(),
        truncated: total as usize > files.len(),
        total,
        files,
        old_rev: sa.old_rev,
        new_rev: sa.new_rev,
    })
}

/// Premiers octets (marque d'encodage) du côté qui existe, le nouveau d'abord : non suivi, worktree, ou blob par
/// `cat-file blob` dont 4 octets seulement sont gardés.
async fn side_head(
    r: &Reader,
    patch: &v1::DiffPatch,
    on_disk: bool,
    untracked: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if let Some(b) = untracked {
        return Some(b[..b.len().min(4)].to_vec());
    }
    if on_disk && let Some(head) = blob::worktree_prefix(&r.path, &patch.path, 4) {
        return Some(head);
    }
    let new = (!on_disk).then_some(patch.new_blob.as_str());
    for sha in new.into_iter().chain([patch.old_blob.as_str()]) {
        if sha.is_empty() {
            continue;
        }
        let args = ["cat-file", "blob", sha].map(OsString::from).to_vec();
        if let Ok((out, _)) = read_cmd(r, args).run_capped(4).await {
            return Some(out.stdout);
        }
    }
    None
}

/// Commande à copier pour un non suivi : `git diff` seul n'en montre rien.
fn untracked_command(path: &str) -> String {
    let sa = SourceArgs {
        args: vec!["--no-index".into()],
        old_rev: String::new(),
        new_rev: String::new(),
    };
    diff_command(&sa, &["/dev/null", path])
}

/// `GitDiffFile`.
pub(crate) async fn file(ctx: &OpCtx, req: v1::GitDiffFile) -> Result<v1::DiffPatch, v1::Error> {
    let src = req.source.clone().unwrap_or_default();
    snapshot::checked(&req.path)?;
    let old_path = Some(req.old_path.as_str()).filter(|p| !p.is_empty() && *p != req.path);
    if let Some(p) = old_path {
        snapshot::checked(p)?;
    }
    // Relevé d'abord : un emplacement refusé ne lance aucun git, pas même la détection de la base.
    let (r, held) = super::reader(ctx, &src.workspace_id).await?;
    let base = branch_base(ctx, &src).await?;
    let sa = prepare(&r, &src, base.as_deref()).await?;
    let in_tree = !matches!(src.kind(), K::DiffSourceCommit | K::DiffSourceRange);
    if in_tree
        && !stage::unmerged(&r.path, std::slice::from_ref(&req.path), &r.neutral)
            .await?
            .is_empty()
    {
        return Err(err("conflicts", "open the conflict view"));
    }
    let context = match (req.whole_file, req.context) {
        (true, _) => "-U99999999".to_owned(),
        (false, 0) => "-U3".to_owned(),
        (false, n) => format!("-U{n}"),
    };
    let mut opts = vec![context.as_str(), "--full-index", "-M"];
    if req.ignore_whitespace {
        opts.push("-w");
    }
    let mut cmd = read_cmd(&r, diff_args(&r, &opts, &sa));
    let paths = old_path.into_iter().chain([req.path.as_str()]);
    cmd.operands = paths.map(|p| stage::literal(p).into()).collect();
    let (out, tally) = cmd.run_capped(PATCH_MAX as usize).await?;
    let mut raw = out.stdout;
    let mut untracked = None;
    if raw.is_empty() && worktree_side(src.kind()) {
        let args = ["ls-files", "--others", "--exclude-standard", "-z", "--"];
        let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
        args.push(stage::literal(&req.path).into());
        let out = read_cmd(&r, args).run(None, |_| {}).await?.stdout;
        if !out.is_empty() {
            untracked = Some(blob::read_worktree(&r.path, &req.path, PATCH_MAX)?);
        }
    }
    let command = match &untracked {
        Some(_) => untracked_command(&req.path),
        None => diff_command(&sa, &[&req.path]),
    };
    let mut patch = v1::DiffPatch {
        path: req.path.clone(),
        old_rev: sa.old_rev.clone(),
        new_rev: sa.new_rev.clone(),
        ..Default::default()
    };
    let too_large = |bytes, lines| {
        v1::diff_patch::Body::TooLarge(v1::DiffTooLarge {
            bytes,
            lines,
            command: command.clone(),
        })
    };
    let (bytes, lines) = match &untracked {
        Some(b) => (b.size, if b.too_large { 0 } else { count_lines(&b.data) }),
        None => (tally.bytes, tally.lines),
    };
    if bytes > PATCH_MAX {
        drop(held);
        patch.body = Some(too_large(bytes, lines));
        return Ok(patch);
    }
    let mut new_bytes = None;
    if let Some(b) = untracked {
        raw = added_file_patch(&req.path, &b.data);
        new_bytes = Some(b.data);
    }
    let parts = split_patch(&raw);
    let (old_blob, new_blob) = parts.index.clone().unwrap_or_default();
    let zero = |s: String| match s.bytes().all(|b| b == b'0') {
        true => String::new(),
        false => s,
    };
    patch.old_blob = zero(old_blob);
    patch.new_blob = zero(new_blob);
    let body = &raw[parts.header.end.min(raw.len())..];
    let wide = |b: &[u8]| matches!(bom(b), Some(e) if e != "utf-8");
    // Côté worktree : `index` porte le sha calculé du contenu, absent de la base d'objets.
    let on_disk = sa.new_rev.is_empty();
    let mut head = None;
    let mut binary = parts.binary || looks_binary(body) || new_bytes.as_deref().is_some_and(wide);
    // Un texte qui n'est pas de l'UTF-8 peut être de l'UTF-16 sans NUL (décision 9) : la marque est lue dans le
    // contenu du côté, jamais dans le patch (un bloc loin de la ligne 1 ne la porte pas).
    if !binary && std::str::from_utf8(&raw).is_err() {
        head = side_head(&r, &patch, on_disk, new_bytes.as_deref()).await;
        binary = head.as_deref().is_some_and(wide);
    }
    if binary {
        let shas: Vec<&str> = [patch.old_blob.as_str(), patch.new_blob.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        let sizes = blob_sizes(&r, &shas).await?;
        let size = |sha: &str| sizes.get(sha).copied().flatten().unwrap_or(0);
        if head.is_none() {
            head = side_head(&r, &patch, on_disk, new_bytes.as_deref()).await;
        }
        drop(held);
        patch.body = Some(v1::diff_patch::Body::Binary(v1::DiffBinary {
            old_size: size(&patch.old_blob),
            new_size: match on_disk {
                true => disk_size(&r.path, &req.path),
                false => size(&patch.new_blob),
            },
            image: is_image(&req.path),
            encoding: head.as_deref().and_then(bom).unwrap_or_default().into(),
        }));
        return Ok(patch);
    }
    drop(held);
    let (text, encoding) = decode(&raw);
    let (old_lines, new_lines) = parts.hunks.iter().fold((0, 0), |(o, n), (h, _)| {
        (o + u64::from(h.old_lines), n + u64::from(h.new_lines))
    });
    let chars = text.chars().count() as u64;
    // Taille décodée : windows-1252 grossit (« € » : 3 octets), la trame doit tenir.
    if over_budget(text.len() as u64, old_lines, new_lines, chars) {
        patch.body = Some(too_large(raw.len() as u64, count_lines(&raw)));
        return Ok(patch);
    }
    patch.encoding = encoding.into();
    patch.hunks = parts.hunks.into_iter().map(|(h, _)| h).collect();
    patch.body = Some(v1::diff_patch::Body::Text(text));
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(kind: K, a: &str, b: &str) -> v1::DiffSource {
        v1::DiffSource {
            workspace_id: "w".into(),
            kind: kind as i32,
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }
    }

    fn args(sa: &SourceArgs) -> Vec<&str> {
        sa.args.iter().map(|a| a.to_str().unwrap()).collect()
    }

    #[test]
    fn source_args_cases() {
        let sa = source_args(&src(K::DiffSourceUnstaged, "", ""), None).unwrap();
        assert_eq!((args(&sa), &*sa.old_rev, &*sa.new_rev), (vec![], ":0", ""));
        let sa = source_args(&src(K::DiffSourceStaged, "", ""), None).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--cached"], "HEAD", ":0")
        );
        let sa = source_args(&src(K::DiffSourceHead, "", ""), None).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--end-of-options", "HEAD"], "HEAD", "")
        );
        let sa = source_args(&src(K::DiffSourceBranch, "", ""), Some("abc")).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--end-of-options", "abc"], "abc", "")
        );
        let mut c = src(K::DiffSourceCommit, "a1", "");
        c.parent = 1;
        let sa = source_args(&c, None).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--end-of-options", "a1^2", "a1"], "a1^2", "a1")
        );
        let sa = source_args(&src(K::DiffSourceRange, "a", "b"), None).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--end-of-options", "a..b"], "a", "b")
        );
        let mut s = src(K::DiffSourceRange, "a", "b");
        s.symmetric = true;
        let sa = source_args(&s, Some("mb")).unwrap();
        assert_eq!(
            (args(&sa), &*sa.old_rev, &*sa.new_rev),
            (vec!["--end-of-options", "a...b"], "mb", "b")
        );
        let code = |s: &v1::DiffSource| source_args(s, None).unwrap_err().code;
        for bad in ["-x", "a\nb", &"a".repeat(257), ""] {
            assert_eq!(
                code(&src(K::DiffSourceCommit, bad, "")),
                "invalid_argument",
                "{bad:?}"
            );
            assert_eq!(
                code(&src(K::DiffSourceRange, "a", bad)),
                "invalid_argument",
                "{bad:?}"
            );
        }
        assert_eq!(code(&src(K::DiffSourceReview, "", "")), "unsupported");
        assert_eq!(code(&src(K::DiffSourceBranch, "", "")), "invalid_argument");
    }

    #[test]
    fn raw_numstat_cases() {
        let (a, b, z) = ("a".repeat(40), "b".repeat(40), "0".repeat(40));
        let raw = format!(
            ":100644 100644 {a} {b} R090\0old.rs\0new.rs\0\
             :100644 100644 {a} {b} M\0img.png\0\
             :160000 160000 {a} {b} M\0sub\0\
             :100644 000000 {a} {z} D\0gone\0\
             :000000 100644 {z} {z} U\0c\0\
             :100644 100644 {a} {z} M\0c\0\
             1\t2\t\0old.rs\0new.rs\0-\t-\timg.png\0\
             1\t1\tsub\0\
             0\t3\tgone\0\
             0\t0\tc\0\
             4\t0\tc\0"
        );
        let (files, total) = parse_raw_numstat_z(raw.as_bytes(), 100);
        assert_eq!(total, 5);
        let e = &files[0];
        assert_eq!(
            (&*e.path, &*e.old_path, &*e.status, e.additions, e.deletions),
            ("new.rs", "old.rs", "R", 1, 2)
        );
        assert_eq!((&*e.old_blob, &*e.new_blob), (a.as_str(), b.as_str()));
        assert!(files[1].binary && !files[1].submodule);
        assert!(files[2].submodule);
        let d = &files[3];
        assert_eq!((&*d.status, d.deletions, &*d.new_blob), ("D", 3, ""));
        assert_eq!((&*files[4].path, &*files[4].status), ("c", "U"));
        let (files, total) = parse_raw_numstat_z(raw.as_bytes(), 2);
        assert_eq!((files.len(), total), (2, 5));
        assert_eq!(parse_raw_numstat_z(b"", 10), (vec![], 0));
    }

    /// Sortie de 30 000 chemins lue par morceaux de 64 Kio : jamais plus de `LIST_MAX` fichiers gardés, le
    /// reste compté ; chaque `--numstat` rapporté à son `--raw`.
    #[test]
    fn raw_numstat_streams_bounded() {
        const N: usize = 30_000;
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let mut z = Vec::new();
        for i in 0..N {
            z.extend_from_slice(format!(":100644 100644 {a} {b} M\0d/f{i}\0").as_bytes());
        }
        for i in 0..N {
            z.extend_from_slice(format!("{}\t1\td/f{i}\0", i % 7).as_bytes());
        }
        let mut p = RawNumstat::new(LIST_MAX);
        for chunk in z.chunks(64 << 10) {
            p.feed(chunk);
            assert!(p.kept() <= LIST_MAX, "{} gardés", p.kept());
        }
        let (files, total) = p.finish();
        assert_eq!((files.len(), total), (LIST_MAX, N as u32));
        assert_eq!(files[4999].path, "d/f4999");
        assert_eq!(files[4999].additions, 4999 % 7);
    }

    /// Noms de 60 000 octets (git les accepte) : la liste garde `LIST_BYTES_MAX` octets de chemins au
    /// plus, le reste est compté.
    #[test]
    fn raw_numstat_bounded_in_bytes() {
        const N: usize = 200;
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let name = |i: usize| format!("{i:03}{}", "x".repeat(60_000));
        let mut z = Vec::new();
        for i in 0..N {
            z.extend_from_slice(format!(":100644 100644 {a} {b} M\0{}\0", name(i)).as_bytes());
        }
        for i in 0..N {
            z.extend_from_slice(format!("1\t1\t{}\0", name(i)).as_bytes());
        }
        let mut p = RawNumstat::new(LIST_MAX);
        for chunk in z.chunks(64 << 10) {
            p.feed(chunk);
        }
        let (files, total) = p.finish();
        let kept: usize = files.iter().map(|f| f.path.len()).sum();
        assert!(kept <= LIST_BYTES_MAX, "{kept} octets gardés");
        assert!(
            !files.is_empty() && files.len() < N,
            "{} gardés",
            files.len()
        );
        assert_eq!(total, N as u32);
        assert_eq!(files.last().unwrap().additions, 1);
    }

    const PATCH: &[u8] = b"diff --git a/f b/f\n\
index 1111111111111111111111111111111111111111..2222222222222222222222222222222222222222 100644\n\
--- a/f\n\
+++ b/f\n\
@@ -1,2 +1,2 @@ fn x\n\
 a\n\
-b\n\
+c\n\
@@ -10 +10,3 @@\n\
-y\n\
+y\n\
+z\n\
+w\n";

    #[test]
    fn split_patch_finds_hunks_and_index() {
        let p = split_patch(PATCH);
        assert_eq!(p.index, Some(("1".repeat(40), "2".repeat(40))));
        assert!(!p.binary);
        assert_eq!(p.hunks.len(), 2);
        let (h, r) = &p.hunks[0];
        assert_eq!(
            (h.old_start, h.old_lines, h.new_start, h.new_lines, h.line),
            (1, 2, 1, 2, 4)
        );
        assert!(PATCH[r.clone()].starts_with(b"@@ -1,2"));
        let (h, r) = &p.hunks[1];
        assert_eq!(
            (h.old_start, h.old_lines, h.new_start, h.new_lines, h.line),
            (10, 1, 10, 3, 8)
        );
        assert_eq!(r.end, PATCH.len());
        assert!(PATCH[p.header.clone()].ends_with(b"+++ b/f\n"));
        assert_eq!(p.hunks[0].1.start, p.header.end);
    }

    #[test]
    fn binary_by_nul_and_git_line() {
        assert!(looks_binary(b"ab\0c"));
        assert!(!looks_binary(b"abc\n"));
        let mut late = vec![b'a'; BINARY_PROBE];
        late.push(0);
        assert!(!looks_binary(&late));
        let raw = b"diff --git a/i.png b/i.png\nindex 1..2 100644\nBinary files a/i.png and b/i.png differ\n";
        let p = split_patch(raw);
        assert!(p.binary && p.hunks.is_empty());
        assert_eq!(p.index, Some(("1".into(), "2".into())));
    }

    #[test]
    fn decode_utf8_bom_cp1252() {
        assert_eq!(decode(b"caf\xe9"), ("café".into(), "windows-1252"));
        assert_eq!(decode(b"\x80"), ("€".into(), "windows-1252"));
        assert_eq!(decode(b"\x81"), ("\u{81}".into(), "windows-1252"));
        assert_eq!(decode(b"\xef\xbb\xbfcaf\xc3\xa9"), ("café".into(), ""));
        assert_eq!(decode("été".as_bytes()), ("été".into(), ""));
        let raw = b"@@ -1 +1 @@\n-\x92a\n+b\x93\n";
        let (text, _) = decode(raw);
        assert_eq!(text.lines().count(), raw.split(|&b| b == b'\n').count() - 1);
        assert!(text.starts_with("@@ -1 +1 @@\n"));
    }

    #[test]
    fn bom_utf32_before_utf16() {
        assert_eq!(bom(b"\xff\xfe\0\0a"), Some("utf-32le"));
        assert_eq!(bom(b"\0\0\xfe\xff"), Some("utf-32be"));
        assert_eq!(bom(b"\xff\xfea\0"), Some("utf-16le"));
        assert_eq!(bom(b"\xfe\xff\0a"), Some("utf-16be"));
        assert_eq!(bom(b"\xef\xbb\xbfa"), Some("utf-8"));
        assert_eq!(bom(b"abc"), None);
    }

    #[test]
    fn budgets_cut_before_frame() {
        assert!(over_budget(PATCH_MAX + 1, 0, 0, 0));
        assert!(over_budget(0, 120_001, 0, 0));
        assert!(over_budget(0, 0, 120_001, 0));
        assert!(over_budget(0, 0, 0, 6_000_001));
        assert!(!over_budget(PATCH_MAX, 120_000, 120_000, 6_000_000));
    }

    #[test]
    fn added_file_patch_parses() {
        let raw = added_file_patch("src/a.rs", b"un\ndeux");
        let text = String::from_utf8(raw.clone()).unwrap();
        assert_eq!(
            text,
            "diff --git a/src/a.rs b/src/a.rs\nnew file mode 100644\n--- /dev/null\n+++ b/src/a.rs\n\
             @@ -0,0 +1,2 @@\n+un\n+deux\n\\ No newline at end of file\n"
        );
        let p = split_patch(&raw);
        assert_eq!(p.hunks.len(), 1);
        let h = &p.hunks[0].0;
        assert_eq!(
            (h.old_lines, h.new_start, h.new_lines, h.line),
            (0, 1, 2, 4)
        );
        let empty = String::from_utf8(added_file_patch("e", b"")).unwrap();
        assert!(!empty.contains("@@") && empty.ends_with("+++ b/e\n"));
    }

    /// Lecteur qui compte les octets rendus.
    struct Counted<R>(R, u64);

    impl<R: std::io::Read> std::io::Read for Counted<R> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1 += n as u64;
            Ok(n)
        }
    }

    /// Non suivi de la liste : un binaire de 10 Mio n'est lu que sur `BINARY_PROBE` octets ; un texte est
    /// compté en flux.
    #[test]
    fn untracked_binary_read_by_prefix() {
        let mut big = vec![b'a'; 10 << 20];
        big[10] = 0;
        let mut r = Counted(std::io::Cursor::new(big), 0);
        assert_eq!(text_lines(&mut r).unwrap(), None);
        assert!(r.1 <= BINARY_PROBE as u64, "{} octets lus", r.1);
        let text = "l\n".repeat(5 << 20);
        let mut r = Counted(std::io::Cursor::new(text.into_bytes()), 0);
        assert_eq!(text_lines(&mut r).unwrap(), Some(5 << 20));
        assert_eq!(r.1, 10 << 20);
        for (t, n) in [(&b""[..], 0), (b"a", 1), (b"a\nb", 2), (b"a\n", 1)] {
            assert_eq!(text_lines(&mut &t[..]).unwrap(), Some(n), "{t:?}");
        }
    }

    #[test]
    fn images_and_command() {
        assert!(is_image("a/B.PNG") && is_image("p.jpeg"));
        assert!(!is_image("a.rs") && !is_image("png") && !is_image("x.svg"));
        let sa = SourceArgs {
            args: vec!["--cached".into()],
            old_rev: String::new(),
            new_rev: String::new(),
        };
        assert_eq!(
            diff_command(&sa, &["src/app.rs"]),
            "git diff --cached -- src/app.rs"
        );
        let sa = SourceArgs {
            args: vec!["--end-of-options".into(), "a^1".into(), "a".into()],
            old_rev: String::new(),
            new_rev: String::new(),
        };
        assert_eq!(
            diff_command(&sa, &["it's x"]),
            "git diff a^1 a -- 'it'\\''s x'"
        );
        assert_eq!(
            untracked_command("a -- b"),
            "git diff --no-index -- /dev/null 'a -- b'"
        );
    }
}
