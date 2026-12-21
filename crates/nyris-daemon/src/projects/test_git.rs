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
    let out = cmd
        .envs(env_of(&config))
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("lancer git");
    assert!(
        out.status.success(),
        "git {args:?} dans {dir:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
