//! Portée du flux du graphe : arguments de `git log` et pointes passées sur son entrée.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::read;
use crate::projects::git::parse_worktree_list;
use crate::projects::path_key;
use crate::scm::catfile::is_sha;
use crate::scm::config::Neutral;

/// Arguments de portée de `git log` et son entrée (`--stdin`) : un sha par ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub args: Vec<OsString>,
    pub stdin: Vec<u8>,
}

/// Pointes de la portée par défaut, sha hexadécimaux : HEAD de chaque espace, amont de chaque branche
/// extraite, `base_ref` de chaque espace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Tips {
    pub heads: Vec<(String, Vec<u8>)>,
    pub upstreams: Vec<Vec<u8>>,
    pub bases: Vec<Vec<u8>>,
    /// Branche extraite de chaque espace (nom complet) : `(espace, branche)`.
    pub branches: Vec<(String, String)>,
    /// Amont de chaque branche locale qui en a un : `(branche, amont)`, noms complets.
    pub upstream_of: Vec<(String, String)>,
}

/// Portée de `f` (pure). Défaut : `--branches` et les pointes de `tips` sur l'entrée ; `branches` non vide :
/// ces seules références à la place du défaut. Jamais `--skip`.
pub(crate) fn scope(f: &v1::GraphFilter, tips: &Tips) -> Scope {
    let mut args: Vec<OsString> = Vec::new();
    let mut stdin = Vec::new();
    if f.branches.is_empty() {
        args.push("--branches".into());
        let heads = tips.heads.iter().map(|(_, sha)| sha);
        for sha in heads.chain(&tips.upstreams).chain(&tips.bases) {
            stdin.extend_from_slice(sha);
            stdin.push(b'\n');
        }
    } else {
        args.extend(f.branches.iter().map(OsString::from));
    }
    if f.remotes {
        args.push("--remotes".into());
    }
    if f.tags {
        args.push("--tags".into());
    }
    args.push(
        if f.date_order {
            "--date-order"
        } else {
            "--topo-order"
        }
        .into(),
    );
    if f.first_parent {
        args.push("--first-parent".into());
    }
    // Nom exact de l'auteur (`Nom <courriel>`), en expression basique quel que soit `grep.patternType`.
    if !f.authors.is_empty() {
        args.push("--basic-regexp".into());
        for a in &f.authors {
            args.push(format!("--author=^{} <", escape_bre(a)).into());
        }
    }
    if !stdin.is_empty() {
        args.push("--stdin".into());
    }
    Scope { args, stdin }
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `s` littéral dans une expression régulière basique (`\ . [ ] * ^ $` échappés).
pub(crate) fn escape_bre(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '.' | '[' | ']' | '*' | '^' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Pointes de l'emplacement `checkout` pour `workspaces` (identifiant, dossier, `base_ref`), en trois git
/// neutralisés par `n` :
/// - HEAD et branche de chaque espace par `worktree list --porcelain -z` ; un HEAD nul (espace sans commit)
///   est sauté : passé à `log --stdin`, il ferait échouer tout le flux (`fatal: bad object`) ;
/// - amonts des branches extraites par `for-each-ref` ;
/// - amonts et bases résolus en une passe `cat-file --batch-check` ; un nom introuvable est sauté.
pub(crate) async fn tips(
    checkout: &Path,
    workspaces: &[(String, PathBuf, Option<String>)],
    n: &Neutral,
) -> Result<Tips, v1::Error> {
    let list = read(
        checkout,
        &["worktree", "list", "--porcelain", "-z"],
        n,
        None,
    )
    .await?;
    let entries: HashMap<String, _> = parse_worktree_list(&list)
        .into_iter()
        .map(|e| (path_key(&e.path), e))
        .collect();
    let mut tips = Tips::default();
    let mut branches = Vec::new();
    for (id, path, _) in workspaces {
        let Some(e) = entries.get(&path_key(path)) else {
            continue;
        };
        if is_sha(&e.head) && e.head.bytes().any(|b| b != b'0') {
            tips.heads.push((id.clone(), e.head.clone().into_bytes()));
        }
        if let Some(b) = &e.branch {
            tips.branches.push((id.clone(), b.clone()));
        }
        branches.extend(e.branch.clone());
    }
    let refs = read(
        checkout,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(upstream)",
            "refs/heads",
        ],
        n,
        None,
    )
    .await?;
    let upstream: HashMap<&[u8], &[u8]> = refs
        .split(|&b| b == b'\n')
        .filter_map(|l| {
            let at = l.iter().position(|&b| b == 0)?;
            Some((&l[..at], &l[at + 1..])).filter(|(_, u)| !u.is_empty())
        })
        .collect();
    tips.upstream_of = (upstream.iter())
        .map(|(b, u)| (lossy(b), lossy(u)))
        .collect();
    tips.upstream_of.sort();
    let mut names: Vec<Vec<u8>> = branches
        .iter()
        .filter_map(|b| upstream.get(b.as_bytes()).map(|u| u.to_vec()))
        .collect();
    let upstreams = names.len();
    let bases = workspaces.iter().filter_map(|(_, _, base)| base.as_deref());
    names.extend(
        bases
            .filter(|b| !b.is_empty() && !b.contains('\n'))
            .map(|b| b.as_bytes().to_vec()),
    );
    if names.is_empty() {
        return Ok(tips);
    }
    let mut input = Vec::new();
    for name in &names {
        input.extend_from_slice(name);
        input.extend_from_slice(b"^{commit}\n");
    }
    let out = read(
        checkout,
        &["cat-file", "--batch-check=%(objectname)"],
        n,
        Some(input),
    )
    .await?;
    // Une ligne par nom, dans l'ordre : le sha, ou `<nom> missing` (jamais un sha seul).
    for (i, line) in out.split(|&b| b == b'\n').take(names.len()).enumerate() {
        if !std::str::from_utf8(line).is_ok_and(is_sha) {
            continue;
        }
        match i < upstreams {
            true => tips.upstreams.push(line.to_vec()),
            false => tips.bases.push(line.to_vec()),
        }
    }
    Ok(tips)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &Scope) -> Vec<&str> {
        s.args.iter().map(|a| a.to_str().unwrap()).collect()
    }

    #[test]
    fn author_filter_escaped() {
        assert_eq!(escape_bre("a.b [x]"), r"a\.b \[x\]");
        assert_eq!(escape_bre(r"\.[]*^$é"), r"\\\.\[\]\*\^\$é");
        let f = v1::GraphFilter {
            authors: vec!["a.b [x]".into(), "Zoé".into()],
            ..Default::default()
        };
        let s = scope(&f, &Tips::default());
        assert_eq!(
            args(&s),
            [
                "--branches",
                "--topo-order",
                "--basic-regexp",
                r"--author=^a\.b \[x\] <",
                "--author=^Zoé <"
            ]
        );
    }

    #[test]
    fn default_scope_args() {
        let tips = Tips {
            heads: vec![("w1".into(), b"aa".to_vec()), ("w2".into(), b"bb".to_vec())],
            upstreams: vec![b"cc".to_vec()],
            bases: vec![b"dd".to_vec()],
            ..Default::default()
        };
        let none = v1::GraphFilter::default();
        let s = scope(&none, &tips);
        assert_eq!(args(&s), ["--branches", "--topo-order", "--stdin"]);
        assert_eq!(s.stdin, b"aa\nbb\ncc\ndd\n");
        // Sans pointe : pas de `--stdin`.
        let s = scope(&none, &Tips::default());
        assert_eq!(args(&s), ["--branches", "--topo-order"]);
        assert!(s.stdin.is_empty());
        let all = v1::GraphFilter {
            remotes: true,
            tags: true,
            first_parent: true,
            date_order: true,
            ..Default::default()
        };
        let s = scope(&all, &tips);
        assert_eq!(
            args(&s),
            [
                "--branches",
                "--remotes",
                "--tags",
                "--date-order",
                "--first-parent",
                "--stdin"
            ]
        );
        // Branches nommées : elles seules, à la place du défaut.
        let named = v1::GraphFilter {
            branches: vec!["refs/heads/a".into(), "refs/remotes/o/b".into()],
            ..Default::default()
        };
        let s = scope(&named, &tips);
        assert_eq!(
            args(&s),
            ["refs/heads/a", "refs/remotes/o/b", "--topo-order"]
        );
        assert!(s.stdin.is_empty());
        for f in [none, all, named] {
            let s = scope(&f, &tips);
            assert!(args(&s).iter().all(|a| !a.starts_with("--skip")), "{f:?}");
        }
    }
}
