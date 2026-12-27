//! Dépôts temporaires des tests git (tâche 2). Indépendant de la crate (std seulement) : les tests
//! d'intégration l'incluent par `#[path]`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Variables d'identité que git lirait dans l'environnement de la machine : retirées des tests.
pub(crate) const IDENTITY_VARS: &[&str] = &[
    "EMAIL",
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_AUTHOR_DATE",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_COMMITTER_DATE",
];

/// Environnement git isolé : ni configuration système ni globale du propriétaire. Écrit
/// `<dir>/gitconfig` (identité de test, pas de signature).
pub(crate) fn isolated_env(dir: &Path) -> Vec<(String, String)> {
    let config = dir.join("gitconfig");
    std::fs::write(
        &config,
        "[user]\n\tname = Nyris Test\n\temail = nyris@example.invalid\n[commit]\n\tgpgsign = false\n",
    )
    .expect("écrire gitconfig");
    env_of(&config)
}

fn env_of(config: &Path) -> Vec<(String, String)> {
    vec![
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        (
            "GIT_CONFIG_GLOBAL".into(),
            config.to_string_lossy().into_owned(),
        ),
    ]
}

/// Dépôt `<dir>/repo` (branche `main`, un commit vide) ; configuration dans `<dir>/gitconfig`.
pub(crate) fn repo(dir: &Path) -> PathBuf {
    isolated_env(dir);
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).expect("créer le dépôt");
    sh_git(&repo, &["init", "-q", "-b", "main"]);
    sh_git(
        &repo,
        &["commit", "-q", "--allow-empty", "--no-verify", "-m", "init"],
    );
    repo
}

/// `git <args>` dans `dir` ; échec = panique. Configuration isolée : le `gitconfig` du plus proche
/// ancêtre qui en a un (celui de `repo` ou d'`isolated_env`), jamais réécrit ici.
pub(crate) fn sh_git(dir: &Path, args: &[&str]) {
    let out = git_in(dir).args(args).output().expect("lancer git");
    assert!(
        out.status.success(),
        "git {args:?} dans {dir:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `git <args>` dans `dir`, comme `sh_git` ; sa sortie, blancs de fin retirés.
#[allow(dead_code)] // Seuls certains tests de bout en bout la lisent.
pub(crate) fn sh_git_out(dir: &Path, args: &[&str]) -> String {
    let out = git_in(dir).args(args).output().expect("lancer git");
    assert!(
        out.status.success(),
        "git {args:?} dans {dir:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

/// `git fast-import --quiet` dans `dir`, `stream` sur son entrée ; échec = panique. Des milliers de
/// commits en un seul processus.
#[allow(dead_code)] // Les tests de l'app incluent ce fichier sans elle.
pub(crate) fn fast_import(dir: &Path, stream: &str) {
    use std::io::Write;
    let mut child = git_in(dir)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("lancer git");
    let mut stdin = child.stdin.take().expect("entrée");
    stdin.write_all(stream.as_bytes()).expect("écrire le flux");
    drop(stdin);
    let out = child.wait_with_output().expect("attendre git");
    assert!(
        out.status.success(),
        "fast-import dans {dir:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Flux de `fast_import` : `n` commits vides à la suite sur `refs/heads/<branch>`, le premier sur `from`
/// (sha ou nom), sinon une racine. Marques `:<base + 1>`…, horodatage croissant d'une seconde.
#[allow(dead_code)] // Idem.
pub(crate) fn linear_commits(branch: &str, n: usize, from: Option<&str>, base: usize) -> String {
    let mut out = String::new();
    for i in 0..n {
        let mark = base + i + 1;
        let msg = format!("{branch} {i}");
        out.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{mark}\ncommitter Nyris Test <nyris@example.invalid> {} +0000\ndata {}\n{msg}\n",
            1_700_000_000 + mark,
            msg.len()
        ));
        match (i, from) {
            (0, Some(f)) => out.push_str(&format!("from {f}\n")),
            (0, None) => {}
            _ => out.push_str(&format!("from :{}\n", mark - 1)),
        }
        out.push('\n');
    }
    out
}

/// `git` dans `dir`, environnement isolé de `sh_git`.
fn git_in(dir: &Path) -> Command {
    let config = dir
        .ancestors()
        .map(|a| a.join("gitconfig"))
        .find(|c| c.is_file())
        .unwrap_or_else(|| {
            panic!("aucun gitconfig au-dessus de {dir:?} : appeler `repo` ou `isolated_env`")
        });
    let mut cmd = Command::new("git");
    for var in IDENTITY_VARS {
        cmd.env_remove(var);
    }
    cmd.envs(env_of(&config))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HOME", config.parent().unwrap())
        .env_remove("XDG_CONFIG_HOME")
        .current_dir(dir);
    cmd
}

/// Pose dans `bin` un `git` dont `worktree add` est `body` (`REAL` : le vrai git, `BIN` : `bin`, `$@` : ce
/// qui suit `worktree add`). Toute autre commande va au vrai git. Rend le `PATH` à employer.
#[cfg(unix)]
#[allow(dead_code)] // Les tests de l'app incluent ce fichier sans elle.
pub(crate) fn fake_worktree_add(bin: &Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let out = Command::new("sh").args(["-c", "command -v git"]).output();
    let real = String::from_utf8(out.expect("lancer sh").stdout).expect("chemin de git");
    let bin = bin.to_str().expect("dossier en UTF-8");
    let text = format!(
        "#!/bin/sh\nif [ \"$1 $2\" != \"worktree add\" ]; then exec 'REAL' \"$@\"; fi\nshift 2\n{body}\n"
    );
    let text = text.replace("REAL", real.trim()).replace("BIN", bin);
    std::fs::create_dir_all(bin).expect("créer le dossier du faux git");
    let git = Path::new(bin).join("git");
    std::fs::write(&git, text).expect("écrire le faux git");
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).expect("droits");
    format!("{bin}:{}", std::env::var("PATH").expect("PATH"))
}

/// `git` qui s'arrête au milieu de `worktree add`, comme pendant une longue extraction : branche créée,
/// inscription verrouillée, dossier entamé, un enfant en cours. Il écrit alors le PID de
/// l'enfant dans `<bin>/pid`.
#[cfg(unix)]
#[allow(dead_code)] // Idem.
pub(crate) fn stuck_worktree_add(bin: &Path) -> String {
    let body = r#"'REAL' worktree add --lock --no-checkout "$@" || exit 1
for a; do case $a in /*) echo x > "$a/moitie"; break;; esac; done
# Le vrai git, sur SIGTERM, efface d'abord l'inscription, puis le dossier, ce qui peut être long.
admin=$(sed 's/^gitdir: //' "$a/.git")
trap 'rm -rf "$admin"; sleep 30' TERM
sleep 60 &
echo $! > 'BIN/pid.tmp'
mv 'BIN/pid.tmp' 'BIN/pid'
wait"#;
    fake_worktree_add(bin, body)
}
