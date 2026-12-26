//! Patch d'un bloc (J5b, spec §5.6) : indexer, retirer de l'index ou abandonner un bloc. Le démon relit le
//! diff lui-même et en tire le patch ; l'app n'envoie qu'une référence (`HunkRef`), refusée en `stale_diff`
//! si le fichier a changé depuis l'affichage.

use nyris_protocol::v1;

use super::admission::Queue;
use super::diff::{PATCH_MAX, split_patch};
use super::exec::{GitCmd, Kind, STATUS_TIMEOUT};
use super::journal::{self, OP_DISCARD};
use super::{Gesture, remote, snapshot, stage};
use crate::projects::err;
use crate::projects::git;
use crate::projects::operations::OpCtx;

/// Ce qu'on fait du bloc : l'indexer, le retirer de l'index, l'abandonner dans l'arbre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum HunkMode {
    Stage,
    Unstage,
    Discard,
}

/// `name` tel que git l'écrit dans un en-tête de diff (`quote_c_style`, `core.quotePath=false` posé par
/// `GitCmd`) : entre `"` dès qu'il porte un `"`, un `\` ou un caractère de contrôle, échappés en `\"`,
/// `\\`, `\t`… ou en octal ; les octets non ASCII restent tels quels.
fn git_quoted(name: &str) -> String {
    let control = |c: char| c < ' ' || c == '\x7f';
    if !name.chars().any(|c| control(c) || c == '"' || c == '\\') {
        return name.to_owned();
    }
    let mut q = String::from("\"");
    for c in name.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            '\x07' => q.push_str("\\a"),
            '\x08' => q.push_str("\\b"),
            '\t' => q.push_str("\\t"),
            '\n' => q.push_str("\\n"),
            '\x0b' => q.push_str("\\v"),
            '\x0c' => q.push_str("\\f"),
            '\r' => q.push_str("\\r"),
            c if control(c) => q.push_str(&format!("\\{:03o}", c as u32)),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// `diff --git a/<old> b/<new>` comme git l'écrit.
fn git_header(old: &str, new: &str) -> String {
    let (a, b) = (
        git_quoted(&format!("a/{old}")),
        git_quoted(&format!("b/{new}")),
    );
    format!("diff --git {a} {b}")
}

/// Patch du seul bloc `h` du diff `raw` d'un fichier : un seul fichier, `path` (ou le renommage de
/// `h.old_path` en `path`) ; ligne `index` aux blobs de la référence (sha nul ou `""` : côté absent) et
/// bloc `@@` de mêmes plages, sinon `stale_diff`. Rend l'en-tête du fichier plus les octets bruts du bloc,
/// sans décodage ; pour un renommage, un en-tête de simple modification de `path` : appliqué (même à
/// rebours), le bloc ne touche que le contenu, jamais le renommage.
pub(crate) fn hunk_patch(raw: &[u8], path: &str, h: &v1::HunkRef) -> Result<Vec<u8>, v1::Error> {
    let stale = || err("stale_diff", "file changed since the diff was shown");
    if raw.is_empty() {
        return Err(stale());
    }
    let header = git_header(path, path);
    let first = raw.split(|&b| b == b'\n').next();
    let renamed = !h.old_path.is_empty()
        && h.old_path != path
        && first == Some(git_header(&h.old_path, path).as_bytes());
    let files = raw
        .split(|&b| b == b'\n')
        .filter(|l| l.starts_with(b"diff "));
    if (!renamed && first != Some(header.as_bytes())) || files.count() != 1 {
        return Err(err(
            "invalid_argument",
            format!("the diff is not of {path}"),
        ));
    }
    let parts = split_patch(raw);
    let zero = |s: &str| match s.bytes().all(|b| b == b'0') {
        true => String::new(),
        false => s.to_owned(),
    };
    let same =
        |(a, b): &(String, String)| (zero(a), zero(b)) == (zero(&h.old_blob), zero(&h.new_blob));
    if !parts.index.as_ref().is_some_and(same) {
        return Err(stale());
    }
    let wanted = (h.old_start, h.old_lines, h.new_start, h.new_lines);
    let (_, range) = parts
        .hunks
        .iter()
        .find(|(i, _)| (i.old_start, i.old_lines, i.new_start, i.new_lines) == wanted)
        .ok_or_else(stale)?;
    if renamed {
        let (a, b) = (
            git_quoted(&format!("a/{path}")),
            git_quoted(&format!("b/{path}")),
        );
        let header = format!("{header}\n--- {a}\n+++ {b}\n");
        return Ok([header.as_bytes(), &raw[range.clone()]].concat());
    }
    Ok([&raw[parts.header.clone()], &raw[range.clone()]].concat())
}

/// Applique le bloc `h` de `path` pour le geste `g`, `write_lock` tenu par l'appelant (jamais repris ici :
/// ni `scm::reader`, ni `status_lock`). Diff relu par le démon : worktree contre index (`Stage`, `Discard`),
/// index contre HEAD (`Unstage`), avec `-M` et l'ancien chemin d'un renommage comme la vue l'a lu
/// (`GitDiffFile`) ; patch sur l'entrée de `git apply`. `Discard` écrit l'arbre par les
/// filtres : modèle du tirer (`tree_moving`, `tree_gate`, `reclassify`), instantané et ligne `discard` au
/// journal, annulable.
pub(crate) async fn apply_hunk_locked(
    ctx: &OpCtx,
    g: &Gesture,
    ws_id: &str,
    path: &str,
    h: &v1::HunkRef,
    mode: HunkMode,
) -> Result<(), v1::Error> {
    let ws = g.path.as_path();
    let old_path = Some(h.old_path.as_str()).filter(|p| !p.is_empty() && *p != path);
    if let Some(p) = old_path {
        snapshot::checked(p)?;
    }
    let n = match mode {
        HunkMode::Discard => remote::tree_moving(g),
        _ => g.writes(),
    };
    // Sortie de diff stable quelle que soit la configuration (couleur, préfixes).
    let mut base = vec![
        "diff",
        "--full-index",
        "-U3",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    if mode == HunkMode::Unstage {
        base.push("--cached");
    }
    let args = git::status_args(&base, &n.env);
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(STATUS_TIMEOUT), &args);
    let paths = old_path.into_iter().chain([path]);
    cmd.operands = paths.map(|p| stage::literal(p).into()).collect();
    n.apply(&mut cmd);
    let (out, tally) = cmd.run_capped(PATCH_MAX as usize).await?;
    // Trop gros pour être montré : aucun bloc n'a pu en être choisi.
    if tally.bytes > PATCH_MAX {
        return Err(err("stale_diff", "file changed since the diff was shown"));
    }
    let raw = out.stdout;
    if raw.is_empty() && mode != HunkMode::Unstage {
        let tracked = stage::read_paths(ws, &["ls-files", "-z"], &[path.to_owned()], &n).await?;
        if tracked.is_empty() {
            let message = format!("{path} is untracked: stage the whole file");
            return Err(err("invalid_argument", message));
        }
    }
    let patch = hunk_patch(&raw, path, h)?;
    let args: &[&str] = match mode {
        HunkMode::Stage => &["apply", "--cached", "--recount", "--whitespace=nowarn", "-"],
        HunkMode::Unstage => &[
            "apply",
            "--cached",
            "--recount",
            "--whitespace=nowarn",
            "-R",
            "-",
        ],
        HunkMode::Discard => &["apply", "--recount", "--whitespace=nowarn", "-R", "-"],
    };
    let mut apply = GitCmd::new(ws, Queue::Interactive, Kind::Write, args);
    apply.stdin = Some(patch);
    n.apply(&mut apply);
    if mode != HunkMode::Discard {
        return apply.run(None, |_| {}).await.map(drop);
    }
    super::refs::tree_gate(ctx, g, &n).await?;
    let paths = [path.to_owned()];
    let snap = snapshot::take(ws, &paths, &n).await?;
    let label = format!("Abandon d'un bloc de {path}");
    let pending = journal::begin(ws, ws_id, OP_DISCARD, label, &[], &n).await?;
    let pending = pending.with_snapshot(snap);
    // Écriture ratée en route : journalisée quand même (`seal` relève l'état réel).
    let wrote = apply.run(None, |_| {}).await.map(drop);
    remote::reclassify(ctx, g).await;
    let finished = pending.finish(ctx).await;
    wrote?;
    finished
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &[u8] = b"diff --git a/f b/f\n\
index 1111111111111111111111111111111111111111..2222222222222222222222222222222222222222 100644\n\
--- a/f\n\
+++ b/f\n\
@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n\
@@ -10,3 +10,3 @@ fn x\n j\n-k\r\n+K\xe9\r\n l\n";
    const HEADER: &[u8] = b"diff --git a/f b/f\n\
index 1111111111111111111111111111111111111111..2222222222222222222222222222222222222222 100644\n\
--- a/f\n\
+++ b/f\n";

    fn href(old_start: u32, new_start: u32) -> v1::HunkRef {
        v1::HunkRef {
            old_blob: "1".repeat(40),
            new_blob: "2".repeat(40),
            old_start,
            old_lines: 3,
            new_start,
            new_lines: 3,
            ..Default::default()
        }
    }

    fn code(r: Result<Vec<u8>, v1::Error>) -> String {
        r.unwrap_err().code
    }

    #[test]
    fn hunk_patch_picks_one_hunk() {
        let patch = hunk_patch(RAW, "f", &href(10, 10)).unwrap();
        let hunk = b"@@ -10,3 +10,3 @@ fn x\n j\n-k\r\n+K\xe9\r\n l\n";
        assert_eq!(patch, [HEADER, hunk.as_slice()].concat());
        // Fichier neuf dans l'index : l'ancien côté nul vaut `""` dans la référence.
        let new = b"diff --git a/f b/f\nnew file mode 100644\n\
index 0000000000000000000000000000000000000000..2222222222222222222222222222222222222222\n\
--- /dev/null\n+++ b/f\n@@ -0,0 +1 @@\n+x\n";
        let h = v1::HunkRef {
            old_blob: String::new(),
            new_blob: "2".repeat(40),
            old_start: 0,
            old_lines: 0,
            new_start: 1,
            new_lines: 1,
            ..Default::default()
        };
        assert_eq!(hunk_patch(new, "f", &h).unwrap(), new);
    }

    /// Renommage relu en `-M` : en-tête rendu en simple modification du nouveau chemin (appliqué à
    /// rebours, le renommage reste) ; sans l'ancien chemin dans la référence, ce n'est pas le diff de `f`.
    #[test]
    fn renamed_hunk_patch_keeps_the_rename() {
        let index = format!("index {}..{} 100644\n", "1".repeat(40), "2".repeat(40));
        let hunk = b"@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n".as_slice();
        let raw = [
            b"diff --git a/o b/f\nsimilarity index 90%\nrename from o\nrename to f\n".as_slice(),
            index.as_bytes(),
            b"--- a/o\n+++ b/f\n",
            hunk,
        ]
        .concat();
        let h = v1::HunkRef {
            old_path: "o".into(),
            ..href(1, 1)
        };
        let want = [b"diff --git a/f b/f\n--- a/f\n+++ b/f\n".as_slice(), hunk].concat();
        assert_eq!(hunk_patch(&raw, "f", &h).unwrap(), want);
        assert_eq!(code(hunk_patch(&raw, "f", &href(1, 1))), "invalid_argument");
    }

    #[test]
    fn wrong_blob_is_stale() {
        let mut h = href(1, 1);
        h.new_blob = "3".repeat(40);
        assert_eq!(code(hunk_patch(RAW, "f", &h)), "stale_diff");
        let mut h = href(1, 1);
        h.old_blob = String::new();
        assert_eq!(code(hunk_patch(RAW, "f", &h)), "stale_diff");
        assert_eq!(code(hunk_patch(b"", "f", &href(1, 1))), "stale_diff");
    }

    /// En-tête d'un diff `-w` (blocs autrement découpés) : absent du diff relu.
    #[test]
    fn missing_header_is_stale() {
        let mut h = href(1, 1);
        h.old_lines = 12;
        assert_eq!(code(hunk_patch(RAW, "f", &h)), "stale_diff");
    }

    /// En-tête cité comme git (`core.quotePath=false`) : `"`, `\\`, tabulation, autre contrôle en octal.
    #[test]
    fn quoted_path_header() {
        let raw = [
            b"diff --git \"a/q\\\"b\\\\c\\t\\001\xc3\xa9\" \"b/q\\\"b\\\\c\\t\\001\xc3\xa9\"\n"
                .as_slice(),
            &RAW[RAW.iter().position(|&b| b == b'\n').unwrap() + 1..],
        ]
        .concat();
        assert!(hunk_patch(&raw, "q\"b\\c\t\x01é", &href(1, 1)).is_ok());
    }

    #[test]
    fn other_path_refused() {
        assert_eq!(code(hunk_patch(RAW, "g", &href(1, 1))), "invalid_argument");
        let two = [RAW, b"diff --git a/g b/g\n@@ -1 +1 @@\n-x\n+y\n".as_slice()].concat();
        assert_eq!(code(hunk_patch(&two, "f", &href(1, 1))), "invalid_argument");
    }
}
