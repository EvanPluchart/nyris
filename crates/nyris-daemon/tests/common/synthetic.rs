//! Dépôts synthétiques des bancs du graphe (spec J5 §5.21) : `git fast-import` d'un flux déterministe,
//! gardés sous `target/nyris-bench/` d'une exécution à l'autre. Std seulement, configuration git isolée
//! propre : les tests du démon l'incluent aussi par `#[path]`.
#![allow(dead_code)]

use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Dossier des dépôts gardés.
pub fn bench_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/nyris-bench")
}

/// `git` dans `dir`, configuration `<racine>/gitconfig` seulement (ni système, ni globale du
/// propriétaire, ni identité héritée).
fn git(dir: &Path, root: &Path) -> Command {
    let mut cmd = Command::new("git");
    for var in [
        "EMAIL",
        "GIT_AUTHOR_NAME",
        "GIT_AUTHOR_EMAIL",
        "GIT_AUTHOR_DATE",
        "GIT_COMMITTER_NAME",
        "GIT_COMMITTER_EMAIL",
        "GIT_COMMITTER_DATE",
        "XDG_CONFIG_HOME",
    ] {
        cmd.env_remove(var);
    }
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("gitconfig"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HOME", root)
        .current_dir(dir);
    cmd
}

fn run(mut cmd: Command, what: &str) -> String {
    let out = cmd.output().expect("lancer git");
    assert!(
        out.status.success(),
        "{what} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Parents de chaque commit, du plus ancien au plus récent, et sa branche : `commits` commits répartis
/// sur `branches` branches (la branche 0 est `main`), chacun sur la pointe de sa branche (une branche
/// neuve part de `main`) ; un commit sur `merge_every` fusionne en plus la pointe d'une autre branche.
/// Aucune pointe abandonnée : chaque commit est atteint depuis les branches.
pub fn topology(commits: usize, branches: usize, merge_every: usize) -> Vec<(usize, Vec<usize>)> {
    let mut tips: Vec<Option<usize>> = vec![None; branches];
    let mut out = Vec::with_capacity(commits);
    for k in 0..commits {
        let b = if k == 0 { 0 } else { k * 7 % branches };
        let mut parents: Vec<usize> = tips[b].or(tips[0]).into_iter().collect();
        if k > 0 && k.is_multiple_of(merge_every) && branches > 1 {
            let other = tips[(b + 1 + k % (branches - 1)) % branches];
            if let Some(o) = other.filter(|o| !parents.contains(o)) {
                parents.push(o);
            }
        }
        tips[b] = Some(k);
        out.push((b, parents));
    }
    out
}

fn branch(b: usize) -> String {
    match b {
        0 => "main".into(),
        b => format!("b{b:02}"),
    }
}

/// Dépôt `<dir>/<paramètres>/repo` : `commits` commits vides (`topology`), sujets d'une cinquantaine
/// d'octets, 25 auteurs, une minute entre deux commits ; commit-graph écrit si `commit_graph`. Déjà
/// fabriqué (témoin `.git/nyris-synthetic`) : rendu tel quel.
pub fn synthetic_repo(
    dir: &Path,
    commits: usize,
    branches: usize,
    merge_every: usize,
    commit_graph: bool,
) -> PathBuf {
    let cg = if commit_graph { "cg" } else { "nocg" };
    let root = dir.join(format!("{commits}c-{branches}b-{merge_every}m-{cg}"));
    let repo = root.join("repo");
    let done = repo.join(".git").join("nyris-synthetic");
    if done.is_file() {
        return repo;
    }
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(
        root.join("gitconfig"),
        "[user]\n\tname = Nyris Bench\n\temail = bench@example.invalid\n[commit]\n\tgpgsign = false\n[gc]\n\tauto = 0\n",
    )
    .unwrap();
    let mut init = git(&repo, &root);
    init.args(["init", "-q", "-b", "main"]);
    run(init, "git init");
    let mut import = git(&repo, &root);
    import
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = import.spawn().expect("lancer git fast-import");
    {
        let mut w = BufWriter::new(child.stdin.take().unwrap());
        const VERBS: [&str; 5] = ["Corrige", "Ajoute", "Simplifie", "Renomme", "Documente"];
        const AREAS: [&str; 7] = [
            "démon", "graphe", "terminal", "barre", "git", "thème", "tests",
        ];
        for (k, (b, parents)) in topology(commits, branches, merge_every).iter().enumerate() {
            let msg = format!(
                "{} {} : changement synthétique numéro {k}",
                VERBS[k % 5],
                AREAS[k % 7]
            );
            let who = format!("Auteur {0} <auteur{0}@example.invalid>", k % 25);
            let at = 1_600_000_000 + 60 * k as u64;
            write!(
                w,
                "commit refs/heads/{}\nmark :{}\nauthor {who} {at} +0000\ncommitter {who} {at} +0000\ndata {}\n{msg}\n",
                branch(*b),
                k + 1,
                msg.len()
            )
            .unwrap();
            for (i, p) in parents.iter().enumerate() {
                let verb = if i == 0 { "from" } else { "merge" };
                writeln!(w, "{verb} :{}", p + 1).unwrap();
            }
            writeln!(w).unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "fast-import : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    if commit_graph {
        let mut write = git(&repo, &root);
        write.args(["commit-graph", "write", "--reachable"]);
        run(write, "git commit-graph write");
    }
    std::fs::write(&done, "").unwrap();
    repo
}

/// `n` références `refs/remotes/origin/r<i>` réparties sur les commits des branches de `repo` (un dépôt
/// de `synthetic_repo`), par `git update-ref --stdin` ; posées une fois.
pub fn add_remote_refs(repo: &Path, n: usize) {
    let root = repo.parent().unwrap();
    let mut count = git(repo, root);
    count.args(["for-each-ref", "--format=x", "refs/remotes/"]);
    if run(count, "for-each-ref").lines().count() == n {
        return;
    }
    let mut list = git(repo, root);
    list.args(["rev-list", "--branches"]);
    let shas = run(list, "rev-list");
    let shas: Vec<&str> = shas.lines().collect();
    let mut stdin = String::new();
    for i in 0..n {
        let sha = shas[i * shas.len() / n];
        stdin.push_str(&format!("update refs/remotes/origin/r{i:05} {sha}\n"));
    }
    let mut update = git(repo, root);
    update
        .args(["update-ref", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = update.spawn().expect("lancer git update-ref");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "update-ref : {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
