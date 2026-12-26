//! `GitCommitGet` : en-tête, message et fichiers d'un commit, lus à la demande dans l'espace qui demande.

use nyris_protocol::v1;

use super::parse::{PARENTS_MAX, TEXT_MAX, short_text, time};
use super::records;
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::OpCtx;
use crate::scm::Reader;
use crate::scm::admission::Queue;
use crate::scm::catfile::is_sha;
use crate::scm::exec::{GitCmd, Kind};

/// Octets gardés du message.
const MESSAGE_MAX: usize = 64 << 10;
/// Fichiers rendus au plus (`files_truncated` au-delà).
const FILES_MAX: usize = 5000;
/// Octets lus au plus de chaque passe de `diff-tree`.
const FILES_BYTES: usize = 4 << 20;
/// Octets gardés d'un chemin.
const PATH_MAX: usize = 4096;
/// En-tête : champs séparés par NUL et non par `\x1f` (spec) : un dépôt étranger peut mettre `\x1f` dans un
/// nom ; le message vient en dernier. `%G?` seulement dans un emplacement approuvé.
const HEADER: &str = "--format=%H%x00%P%x00%aN%x00%aE%x00%at%x00%cN%x00%cE%x00%ct%x00%G?%x00%B";
/// Non approuvé : la vérification suivrait la configuration du dépôt (`gpg.ssh.allowedSignersFile`,
/// `gpg.minTrustLevel`, fichier de révocation) et pourrait dire `G` à tort ; le champ reste, vide.
const UNVERIFIED: &str = "--format=%H%x00%P%x00%aN%x00%aE%x00%at%x00%cN%x00%cE%x00%ct%x00%x00%B";
const HEADER_FIELDS: usize = 10;

/// `GitCommitGet` : `sha` hexadécimal (40 ou 64) seulement ; lu dans l'espace qui demande, file
/// `Interactive`, neutralisé par son relevé. Approuvé, `%G?` vérifie la signature comme le terminal ; non
/// approuvé, aucune vérification (`signature` vide, « non vérifiée »). Chaque sortie est bornée à la lecture.
pub(crate) async fn commit_get(
    ctx: &OpCtx,
    req: v1::GitCommitGet,
) -> Result<v1::CommitDetail, v1::Error> {
    if !is_sha(&req.sha) {
        return Err(err(
            "invalid_argument",
            format!("invalid sha {:?}", req.sha),
        ));
    }
    let (path, checkout_id) = crate::scm::workspace_location(ctx, &req.workspace_id)?;
    let r = crate::scm::read_location(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
    let fixed = [
        "log",
        "-1",
        "-z",
        "--no-color",
        "--no-show-signature",
        "--encoding=UTF-8",
        if r.approved { HEADER } else { UNVERIFIED },
    ];
    let cap = |i| {
        1 + match i {
            0 => 64,
            1 => PARENTS_MAX * 65,
            4 | 7 => 31,
            8 => 7,
            9 => MESSAGE_MAX,
            _ => TEXT_MAX,
        }
    };
    let args = [&fixed[..], &[req.sha.as_str()]].concat();
    let (header, _) = records(cmd(&r, &args), HEADER_FIELDS, usize::MAX, cap).await?;
    let mut d = parse_header(&joined(header))?;
    // Premier parent seul (une fusion se lit contre sa ligne principale) ; une racine contre l'arbre vide.
    let range = match d.parents.first() {
        Some(parent) => vec![parent.as_str(), req.sha.as_str()],
        None => vec!["--root", req.sha.as_str()],
    };
    let diff = |what| {
        let fixed = [
            "diff-tree",
            "-r",
            "-M",
            "--no-commit-id",
            // Borne de la détection des renommages : `diff.renameLimit=0` du dépôt la rendrait illimitée.
            "-l1000",
            what,
            "-z",
            "--no-textconv",
            "--no-ext-diff",
        ];
        [&fixed[..], &range].concat()
    };
    // Trois jetons au plus par fichier (un renommage) : de quoi voir `FILES_MAX + 1` fichiers.
    let tokens = 3 * (FILES_MAX + 1);
    let numstat = records(cmd(&r, &diff("--numstat")), tokens, FILES_BYTES, |_| {
        PATH_MAX + 1
    });
    let (numstat, cut) = numstat.await?;
    let status = records(cmd(&r, &diff("--name-status")), tokens, FILES_BYTES, |_| {
        PATH_MAX + 1
    });
    let (status, _) = status.await?;
    let (files, truncated) = parse_files(&joined(numstat), &joined(status));
    (d.files, d.files_truncated) = (files, truncated || cut);
    Ok(d)
}

/// Git dans l'espace de `r`, neutralisé, file `Interactive` (lu par `records`, aucun transport).
fn cmd(r: &Reader, args: &[&str]) -> GitCmd {
    let mut cmd = GitCmd::new(&r.path, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
    r.neutral.apply(&mut cmd);
    cmd
}

/// Enregistrements bout à bout, chacun terminé par NUL (sortie `-z` lue bornée).
fn joined(records: Vec<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    for r in records {
        out.extend_from_slice(&r);
        out.push(0);
    }
    out
}

/// En-tête de `log -1 -z` au format `HEADER` : neuf champs terminés par NUL, puis le message (qui peut en
/// contenir). Sha et parents hexadécimaux, sinon `git_failed`.
fn parse_header(out: &[u8]) -> Result<v1::CommitDetail, v1::Error> {
    let bad = || err("git_failed", "unexpected git log output");
    let out = out.strip_suffix(b"\0").unwrap_or(out);
    let fields: Vec<&[u8]> = out.splitn(HEADER_FIELDS, |&b| b == 0).collect();
    let [sha, parents, an, ae, at, cn, ce, ct, sig, message] = fields[..] else {
        return Err(bad());
    };
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let hex = |b: &[u8]| Some(text(b)).filter(|s| is_sha(s));
    // Au plus `PARENTS_MAX` : au-delà, la borne de lecture (`commit_get`) a pu couper un sha, jamais lu.
    let mut tokens = parents.split(|&b| b == b' ').filter(|t| !t.is_empty());
    let parents = (&mut tokens)
        .take(PARENTS_MAX)
        .map(hex)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(bad)?;
    let parents_truncated = tokens.next().is_some();
    let cut = message.len() > MESSAGE_MAX;
    let mut message = text(&message[..message.len().min(MESSAGE_MAX)]);
    if cut && message.ends_with('\u{FFFD}') {
        message.pop(); // caractère coupé par la limite
    }
    Ok(v1::CommitDetail {
        sha: hex(sha).ok_or_else(bad)?,
        parents,
        author_name: short_text(an),
        author_email: short_text(ae),
        author_time: time(at),
        committer_name: short_text(cn),
        committer_email: short_text(ce),
        committer_time: time(ct),
        message: message.trim_end_matches('\n').to_owned(),
        signature: text(sig),
        files: Vec::new(),
        files_truncated: false,
        parents_truncated,
    })
}

/// Fichiers de `diff-tree --numstat -z` et de `--name-status -z` (mêmes options, même ordre) ; au plus
/// `FILES_MAX`, vrai si d'autres suivaient. Numstat : `a\td\tchemin\0`, un renommage
/// `a\td\t\0ancien\0nouveau\0`, un binaire `-\t-\t…` ; statut : `M\0chemin\0`, `R100\0ancien\0nouveau\0`.
fn parse_files(numstat: &[u8], status: &[u8]) -> (Vec<v1::CommitDetailFile>, bool) {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut letters = status.split(|&b| b == 0).filter(|t| !t.is_empty());
    let mut statuses = Vec::new();
    while let Some(s) = letters.next() {
        let pair = matches!(s.first(), Some(b'R' | b'C'));
        letters.nth(usize::from(pair)); // chemins
        statuses.push(text(&s[..1]));
        if statuses.len() > FILES_MAX {
            break;
        }
    }
    let mut tokens = numstat.split(|&b| b == 0);
    let mut files = Vec::new();
    while let Some(t) = tokens.next() {
        if t.is_empty() {
            continue;
        }
        let mut parts = t.splitn(3, |&b| b == b'\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if files.len() == FILES_MAX {
            return (files, true);
        }
        let (old_path, path) = match path {
            [] => (
                text(tokens.next().unwrap_or_default()),
                text(tokens.next().unwrap_or_default()),
            ),
            p => (String::new(), text(p)),
        };
        let count = |n: &[u8]| {
            std::str::from_utf8(n)
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
        };
        files.push(v1::CommitDetailFile {
            path,
            old_path,
            status: statuses.get(files.len()).cloned().unwrap_or_default(),
            added: count(a),
            deleted: count(d),
            binary: a == b"-" && d == b"-",
        });
    }
    (files, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn parses_detail_and_files() {
        let header = |parents: &str, message: &str| {
            let mut out = [
                A, parents, "Ann\x1fX", "ann@x", "10", "Bob", "bob@x", "20", "G", message,
            ]
            .join("\0")
            .into_bytes();
            out.push(0);
            out
        };
        let d = parse_header(&header(&format!("{B} {C}"), "Titre\n\ncorps\x1f\0reste\n")).unwrap();
        assert_eq!(d.sha, A);
        assert_eq!(d.parents, [B, C]);
        assert_eq!(
            (d.author_name.as_str(), d.author_email.as_str()),
            ("Ann\x1fX", "ann@x")
        );
        assert_eq!((d.author_time, d.committer_time), (10, 20));
        assert_eq!(
            (d.committer_name.as_str(), d.committer_email.as_str()),
            ("Bob", "bob@x")
        );
        assert_eq!(d.signature, "G");
        assert_eq!(d.message, "Titre\n\ncorps\x1f\0reste");
        // Racine ; date illisible à 0 ; message borné à 64 Kio, sans caractère coupé.
        let long = "é".repeat(MESSAGE_MAX);
        let mut h = header("", &long);
        h = String::from_utf8(h)
            .unwrap()
            .replace("\u{0}10\u{0}", "\u{0}x\u{0}")
            .into_bytes();
        let d = parse_header(&h).unwrap();
        assert!(d.parents.is_empty());
        assert_eq!(d.author_time, 0);
        assert_eq!(d.message, "é".repeat(MESSAGE_MAX / 2));
        // Noms et courriels coupés à 1 Kio.
        let long = "n".repeat(5000);
        let mut out = [A, "", &long, &long, "1", &long, &long, "2", "N", "m"]
            .join("\0")
            .into_bytes();
        out.push(0);
        let d = parse_header(&out).unwrap();
        for f in [
            &d.author_name,
            &d.author_email,
            &d.committer_name,
            &d.committer_email,
        ] {
            assert_eq!(f.len(), 1024);
        }
        // Mal formés.
        assert!(parse_header(b"").is_err());
        assert!(parse_header(&header("zz", "m")).is_err());
        assert!(parse_header(A.as_bytes()).is_err());

        // Modifié, binaire, renommé.
        let numstat = b"1\t2\ta.txt\0-\t-\timg.png\x000\t0\t\0old.rs\0new.rs\0";
        let status = b"M\0a.txt\0A\0img.png\0R100\0old.rs\0new.rs\0";
        let (files, truncated) = parse_files(numstat, status);
        assert!(!truncated);
        let got: Vec<(&str, &str, &str, u32, u32, bool)> = files
            .iter()
            .map(|f| {
                let (p, o, s) = (f.path.as_str(), f.old_path.as_str(), f.status.as_str());
                (p, o, s, f.added, f.deleted, f.binary)
            })
            .collect();
        assert_eq!(
            got,
            [
                ("a.txt", "", "M", 1, 2, false),
                ("img.png", "", "A", 0, 0, true),
                ("new.rs", "old.rs", "R", 0, 0, false),
            ]
        );
        // Plus de `FILES_MAX` : tronqué.
        let (mut numstat, mut status) = (Vec::new(), Vec::new());
        for i in 0..FILES_MAX + 3 {
            numstat.extend_from_slice(format!("1\t0\tf{i}\0").as_bytes());
            status.extend_from_slice(format!("A\0f{i}\0").as_bytes());
        }
        let (files, truncated) = parse_files(&numstat, &status);
        assert_eq!((files.len(), truncated), (FILES_MAX, true));
        assert_eq!(files[FILES_MAX - 1].path, format!("f{}", FILES_MAX - 1));
    }

    /// Plus de `PARENTS_MAX` parents : les premiers gardés, `parents_truncated`, jamais un échec ; un
    /// dernier sha coupé par la borne de lecture (`records`) est ignoré.
    #[test]
    fn many_parents_truncated() {
        let header = |parents: &[u8]| {
            let mut out = Vec::new();
            for f in [
                A.as_bytes(),
                parents,
                b"a",
                b"a@x",
                b"1",
                b"c",
                b"c@x",
                b"2",
                b"",
                b"m",
            ] {
                out.extend_from_slice(f);
                out.push(0);
            }
            out
        };
        let shas: Vec<String> = (0..900).map(|i| format!("{i:040x}")).collect();
        let all = shas.join(" ").into_bytes();
        // Lu comme `commit_get` le lit : coupé à `PARENTS_MAX × 65` octets, au milieu d'un sha.
        let cut = &all[..PARENTS_MAX * 65];
        for parents in [&all[..], cut] {
            let d = parse_header(&header(parents)).unwrap();
            assert_eq!(d.parents.len(), PARENTS_MAX);
            assert_eq!(d.parents[PARENTS_MAX - 1], shas[PARENTS_MAX - 1]);
            assert!(d.parents_truncated);
        }
        let few = shas[..PARENTS_MAX].join(" ").into_bytes();
        let d = parse_header(&header(&few)).unwrap();
        assert_eq!((d.parents.len(), d.parents_truncated), (PARENTS_MAX, false));
    }
}
