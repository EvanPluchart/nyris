//! Historique du shell par espace (spec J5 §5.16). D'après Orca (`src/main/pty/history/terminal-history.ts`,
//! `worktree-history-file-path.ts`, `terminal-history-id.ts`,
//! `fish-history-session.ts`, commit aa011193), Copyright (c) 2026 Lovecast
//! Inc., MIT (voir `THIRD_PARTY_NOTICES.md`). L'identifiant d'espace (UUID) sert de clé tel quel, sans hachage.

use std::path::{Path, PathBuf};

use crate::db::WorkspaceRow;

/// `terminal.history_scope` de `settings.json` : `workspace` (défaut) ou `global`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Workspace,
    Global,
}

impl Scope {
    /// Relu à chaque terminal ; fichier, clé ou valeur absents ou invalides : `Workspace`.
    pub(crate) fn read(settings: &Path) -> Scope {
        let global = super::shell::settings_object(settings, "terminal")
            .and_then(|t| t.get("history_scope")?.as_str().map(|v| v == "global"));
        match global {
            Some(true) => Scope::Global,
            _ => Scope::Workspace,
        }
    }
}

/// Dossier des historiques, sous le dossier de données du démon (spec §5.16).
pub(crate) const DIR: &str = "history";
/// Ménage des historiques : au démarrage du démon, puis à cet intervalle.
pub(crate) const PRUNE_EVERY: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Dossier d'espace effacé 30 jours après `gone_at` ou la suppression (spec §5.16).
const KEEP_GONE_MS: i64 = 30 * 24 * 3600 * 1000;
/// Dans le dossier d'un espace : date (ms) où le ménage l'a vu absent de la base la première fois.
const GONE: &str = "gone";
/// Dans le dossier d'un espace : dossier de données de fish du terminal, où est sa session.
const FISH: &str = "fish";
/// Préfixe des sessions fish de Nyris (Orca : `orca_`).
const FISH_PREFIX: &str = "nyris_";

/// Dernière valeur de `key` dans `env`.
fn last<'a>(env: &'a [String], key: &str) -> Option<&'a str> {
    env.iter()
        .rev()
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

/// Retire toutes les valeurs de `key`.
fn remove(env: &mut Vec<String>, key: &str) {
    env.retain(|kv| {
        kv.strip_prefix(key)
            .is_none_or(|rest| !rest.starts_with('='))
    });
}

/// Identifiant d'espace sous la forme que le démon crée (UUID en minuscules à tirets) : sûr comme nom de
/// dossier et, sans ses tirets, comme nom de session fish.
fn is_uuid(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok_and(|u| u.hyphenated().to_string() == id)
}

/// Environnement d'historique du terminal `env` (« clé=valeur », la dernière valeur gagne) lancé avec le
/// shell `shell` (nom du programme ; `bash-5.2` compte comme bash, comme chez Orca). D'abord, ce qui vient
/// d'un terminal Nyris est retiré, pour qu'un shell imbriqué n'écrive pas chez un autre espace :
/// `NYRIS_HISTFILE`, le `HISTFILE` qui lui est égal, un `fish_history` en `nyris_`. Puis, pour un espace
/// (`workspace_id`) et `Scope::Workspace`, sans `HISTFILE` (ou `fish_history`) laissé par l'utilisateur :
/// zsh et bash écrivent dans `<root>/<workspace_id>/<shell>_history` (dossier créé en 0700 ; en échec,
/// rien), fish dans sa session `nyris_<id sans tirets>` (son dossier de données, d'après `XDG_DATA_HOME` ou
/// `HOME` du terminal comme fish, noté dans `<root>/<workspace_id>/fish` pour le ménage). Autres shells : rien.
pub(crate) fn apply(
    env: &mut Vec<String>,
    shell: &str,
    workspace_id: Option<&str>,
    root: &Path,
    scope: Scope,
) {
    let nested = last(env, "NYRIS_HISTFILE").filter(|n| last(env, "HISTFILE") == Some(*n));
    if nested.is_some() {
        remove(env, "HISTFILE");
    }
    remove(env, "NYRIS_HISTFILE");
    if last(env, "fish_history").is_some_and(|f| f.starts_with(FISH_PREFIX)) {
        remove(env, "fish_history");
    }
    let Some(id) = workspace_id.filter(|id| scope == Scope::Workspace && is_uuid(id)) else {
        return;
    };
    let shell = shell.to_ascii_lowercase();
    let kind = ["zsh", "bash", "fish"]
        .into_iter()
        .find(|k| shell.starts_with(k));
    match kind {
        Some("fish") if last(env, "fish_history").is_none() => {
            if let Some(data) = fish_dir(env) {
                let dir = root.join(id);
                let noted = crate::private::dir(&dir).and_then(|()| {
                    let mut file = crate::private::open(
                        &dir.join(FISH),
                        std::fs::OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(true),
                    )?;
                    std::io::Write::write_all(&mut file, data.as_os_str().as_encoded_bytes())
                });
                if let Err(e) = noted {
                    tracing::warn!(dir = %dir.display(), error = %e, "fish history not recorded");
                    return;
                }
            }
            env.push(format!("fish_history={FISH_PREFIX}{}", id.replace('-', "")));
        }
        Some(kind @ ("zsh" | "bash")) if last(env, "HISTFILE").is_none() => {
            let dir = root.join(id);
            if let Err(e) = crate::private::dir(&dir) {
                tracing::warn!(dir = %dir.display(), error = %e, "history directory not created");
                return;
            }
            let file = dir.join(format!("{kind}_history"));
            let file = file.to_string_lossy();
            env.push(format!("HISTFILE={file}"));
            env.push(format!("NYRIS_HISTFILE={file}"));
        }
        _ => {}
    }
}

/// Dossier de données de fish d'après l'environnement du terminal (Orca, `resolveFishHistoryDir`) :
/// `$XDG_DATA_HOME/fish` s'il est absolu, sinon `$HOME/.local/share/fish`.
fn fish_dir(env: &[String]) -> Option<PathBuf> {
    let xdg = last(env, "XDG_DATA_HOME").map(str::trim).map(Path::new);
    match xdg.filter(|x| x.is_absolute()) {
        Some(xdg) => Some(xdg.join("fish")),
        None => {
            let home = last(env, "HOME").map(str::trim).filter(|h| !h.is_empty())?;
            Some(Path::new(home).join(".local/share/fish"))
        }
    }
}

/// Efface sous `root` le dossier d'un espace (et sa session fish) 30 jours après son `gone_at`, ou après sa
/// suppression : un espace absent de `workspaces` reçoit au premier passage une marque datée de `now`
/// (`GONE`, ms), le délai court d'elle ; revenu dans la base, la marque est retirée. Seuls les dossiers
/// nommés d'un UUID sont touchés. Un espace créé après la lecture de la base n'est que marqué : retiré
/// au passage suivant.
pub(crate) fn prune(root: &Path, workspaces: &[WorkspaceRow], now: i64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_uuid(n))
        .collect();
    for name in names {
        let dir = root.join(&name);
        let marker = dir.join(GONE);
        let since = match workspaces.iter().find(|w| w.id == name) {
            Some(w) => {
                if let Err(e) = std::fs::remove_file(&marker)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(dir = %dir.display(), error = %e, "history marker not removed");
                }
                w.gone_at
            }
            None => {
                let marked = std::fs::read_to_string(&marker).ok();
                let marked = marked.and_then(|t| t.trim().parse::<i64>().ok());
                if marked.is_none() {
                    let written = crate::private::open(
                        &marker,
                        std::fs::OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(true),
                    )
                    .and_then(|mut f| {
                        std::io::Write::write_all(&mut f, now.to_string().as_bytes())
                    });
                    if let Err(e) = written {
                        tracing::warn!(dir = %dir.display(), error = %e, "history marker not written");
                    }
                }
                marked
            }
        };
        if since.is_none_or(|since| now - since < KEEP_GONE_MS) {
            continue;
        }
        // Session fish notée par `apply` : le fichier exact, ordinaire, jamais un lien ni un dossier.
        if let Ok(data) = std::fs::read_to_string(dir.join(FISH)) {
            let file =
                Path::new(&data).join(format!("{FISH_PREFIX}{}_history", name.replace('-', "")));
            if std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file())
                && let Err(e) = std::fs::remove_file(&file)
            {
                tracing::warn!(file = %file.display(), error = %e, "fish history not removed");
            }
        }
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => tracing::info!(workspace_id = name, "shell history removed"),
            Err(e) => tracing::warn!(dir = %dir.display(), error = %e, "shell history not removed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WS: &str = "0190a2b3-c4d5-7e6f-8a9b-0c1d2e3f4a5b";
    const OTHER: &str = "0190a2b3-c4d5-7e6f-8a9b-ffffffffffff";

    fn applied(
        env: &[&str],
        shell: &str,
        ws: Option<&str>,
        root: &Path,
        scope: Scope,
    ) -> Vec<String> {
        let mut env: Vec<String> = env.iter().map(|s| s.to_string()).collect();
        apply(&mut env, shell, ws, root, scope);
        env
    }

    fn get<'a>(env: &'a [String], key: &str) -> Option<&'a str> {
        env.iter()
            .rev()
            .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
    }

    #[test]
    fn per_workspace_env() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("history");
        let env = applied(&["PATH=/bin"], "zsh", Some(WS), &root, Scope::Workspace);
        let file = root.join(WS).join("zsh_history");
        let file = file.to_str().unwrap();
        assert_eq!(get(&env, "HISTFILE"), Some(file));
        assert_eq!(get(&env, "NYRIS_HISTFILE"), Some(file));
        assert!(root.join(WS).is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join(WS))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        let env = applied(&[], "bash", Some(WS), &root, Scope::Workspace);
        let bash = root.join(WS).join("bash_history");
        assert_eq!(get(&env, "HISTFILE"), bash.to_str());
        let env = applied(&[], "fish", Some(WS), &root, Scope::Workspace);
        let fish = format!("nyris_{}", WS.replace('-', ""));
        assert_eq!(get(&env, "fish_history"), Some(fish.as_str()));
        assert_eq!(get(&env, "HISTFILE"), None);
        for shell in ["pwsh", "cmd", "sh"] {
            let env = applied(&["PATH=/bin"], shell, Some(WS), &root, Scope::Workspace);
            assert_eq!(env, ["PATH=/bin"], "{shell}");
        }
        // Identifiant qui n'est pas un UUID : jamais un chemin.
        let env = applied(&[], "zsh", Some("../x"), &root, Scope::Workspace);
        assert!(env.is_empty(), "{env:?}");
    }

    #[test]
    fn user_histfile_respected() {
        let dir = tempfile::tempdir().unwrap();
        let env = ["HISTFILE=/home/u/.hist", "fish_history=perso"];
        for shell in ["zsh", "bash", "fish"] {
            let got = applied(&env, shell, Some(WS), dir.path(), Scope::Workspace);
            assert_eq!(got, env, "{shell}");
        }
        assert!(!dir.path().join(WS).exists());
    }

    #[test]
    fn nested_nyris_histfile_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let theirs = root.join(OTHER).join("zsh_history");
        let theirs = theirs.to_str().unwrap();
        let fish = format!("nyris_{}", OTHER.replace('-', ""));
        let inherited = [
            format!("HISTFILE={theirs}"),
            format!("NYRIS_HISTFILE={theirs}"),
            format!("fish_history={fish}"),
            "PATH=/bin".to_owned(),
        ];
        let inherited: Vec<&str> = inherited.iter().map(String::as_str).collect();
        let env = applied(&inherited, "zsh", Some(WS), root, Scope::Workspace);
        let ours = root.join(WS).join("zsh_history");
        assert_eq!(get(&env, "HISTFILE"), ours.to_str());
        assert_eq!(get(&env, "NYRIS_HISTFILE"), ours.to_str());
        assert!(
            !env.iter()
                .any(|kv| kv.contains(OTHER) || kv.contains(&fish)),
            "{env:?}"
        );
        let env = applied(&inherited, "fish", Some(WS), root, Scope::Workspace);
        let ours = format!("nyris_{}", WS.replace('-', ""));
        assert_eq!(get(&env, "fish_history"), Some(ours.as_str()));
        assert!(!env.iter().any(|kv| kv.contains(OTHER)), "{env:?}");
        // Hors projet : retirés, rien d'ajouté.
        let env = applied(&inherited, "zsh", None, root, Scope::Workspace);
        assert_eq!(env, ["PATH=/bin"]);
        // `NYRIS_HISTFILE` seul (le `HISTFILE` hérité a été changé par l'utilisateur) : retiré, son
        // `HISTFILE` gardé.
        let env = applied(
            &["HISTFILE=/u/.h", &format!("NYRIS_HISTFILE={theirs}")],
            "zsh",
            Some(WS),
            root,
            Scope::Workspace,
        );
        assert_eq!(env, ["HISTFILE=/u/.h"]);
    }

    #[test]
    fn global_scope() {
        let dir = tempfile::tempdir().unwrap();
        for shell in ["zsh", "fish"] {
            let env = applied(&["PATH=/bin"], shell, Some(WS), dir.path(), Scope::Global);
            assert_eq!(env, ["PATH=/bin"]);
        }
        assert!(!dir.path().join(WS).exists());
        let settings = dir.path().join("settings.json");
        assert_eq!(Scope::read(&settings), Scope::Workspace, "fichier absent");
        std::fs::write(&settings, r#"{"terminal":{"history_scope":"global"}}"#).unwrap();
        assert_eq!(Scope::read(&settings), Scope::Global);
        std::fs::write(&settings, r#"{"terminal":{"history_scope":"autre"}}"#).unwrap();
        assert_eq!(Scope::read(&settings), Scope::Workspace, "valeur invalide");
    }

    const DAY: i64 = 24 * 3600 * 1000;

    fn row(id: &str, gone_at: Option<i64>) -> WorkspaceRow {
        WorkspaceRow {
            id: id.into(),
            gone_at,
            ..Default::default()
        }
    }

    fn seed(root: &Path, name: &str) {
        std::fs::create_dir_all(root.join(name)).unwrap();
        std::fs::write(root.join(name).join("zsh_history"), "ls\n").unwrap();
    }

    /// Espace vivant gardé ; disparu (`gone_at`) effacé à 30 jours ; dossier qui n'est pas un UUID jamais
    /// touché ; dossier des historiques absent : rien.
    #[test]
    fn prune_after_30_days() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("history");
        let now = 100 * DAY;
        let (live, gone29, gone30) = (WS, OTHER, "0190a2b3-0000-7000-8000-000000000003");
        let rows = [
            row(live, None),
            row(gone29, Some(now - 29 * DAY)),
            row(gone30, Some(now - 30 * DAY)),
        ];
        for name in [live, gone29, gone30, "pas-un-espace"] {
            seed(&root, name);
        }
        prune(&root, &rows, now);
        let kept = |name: &str| root.join(name).join("zsh_history").exists();
        assert!(
            kept(live) && kept(gone29),
            "vivant, disparu depuis 29 jours"
        );
        assert!(!root.join(gone30).exists(), "disparu depuis 30 jours");
        assert!(kept("pas-un-espace"), "rien d'autre n'est effacé");
        prune(&dir.path().join("absent"), &rows, now);
    }

    /// Espace supprimé (absent de la base) : gardé le jour où le ménage le voit absent (marque posée),
    /// encore à 29 jours, effacé à 30. Revenu entre-temps : marque retirée, le délai repart de zéro.
    #[test]
    fn prune_deleted_after_30_days() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("history");
        let t0 = 100 * DAY;
        seed(&root, WS);
        prune(&root, &[], t0);
        assert!(root.join(WS).join("zsh_history").exists(), "jour 0");
        prune(&root, &[], t0 + 29 * DAY);
        assert!(root.join(WS).exists(), "jour 29");
        prune(&root, &[], t0 + 30 * DAY);
        assert!(!root.join(WS).exists(), "jour 30");

        seed(&root, WS);
        prune(&root, &[], t0);
        prune(&root, &[row(WS, None)], t0 + 10 * DAY);
        prune(&root, &[], t0 + 35 * DAY);
        assert!(root.join(WS).exists(), "revenu : délai reparti de zéro");
        prune(&root, &[], t0 + 64 * DAY);
        assert!(root.join(WS).exists(), "29 jours après la nouvelle absence");
        prune(&root, &[], t0 + 65 * DAY);
        assert!(
            !root.join(WS).exists(),
            "30 jours après la nouvelle absence"
        );
    }

    /// L'historique fish (`nyris_<id sans tirets>_history`, dans le dossier de données de fish du
    /// terminal, `HOME` synthétique) suit la même règle : gardé à 29 jours, effacé à 30 (supprimé ou
    /// disparu). Celui d'un autre espace n'est pas touché.
    #[test]
    fn prune_fish_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("history");
        let home = dir.path().join("home");
        let data = home.join(".local/share/fish");
        std::fs::create_dir_all(&data).unwrap();
        let file = |id: &str| data.join(format!("nyris_{}_history", id.replace('-', "")));
        let home_env = format!("HOME={}", home.display());
        for id in [WS, OTHER] {
            let env = applied(&[&home_env], "fish", Some(id), &root, Scope::Workspace);
            assert!(get(&env, "fish_history").is_some());
            std::fs::write(file(id), "- cmd: ls\n").unwrap();
        }
        let t0 = 100 * DAY;
        let gone = [row(OTHER, Some(t0))];
        prune(&root, &gone, t0);
        prune(&root, &gone, t0 + 29 * DAY);
        assert!(file(WS).exists() && file(OTHER).exists(), "jour 29");
        prune(&root, &gone, t0 + 30 * DAY);
        assert!(!file(WS).exists(), "supprimé : effacé à 30 jours");
        assert!(!file(OTHER).exists(), "disparu : effacé à 30 jours");
        assert!(!root.join(WS).exists() && !root.join(OTHER).exists());
        // `XDG_DATA_HOME` absolu : le dossier de fish est dessous.
        let xdg = dir.path().join("xdg");
        let env = [
            home_env.as_str(),
            &format!("XDG_DATA_HOME={}", xdg.display()),
        ];
        applied(&env, "fish", Some(WS), &root, Scope::Workspace);
        let record = std::fs::read_to_string(root.join(WS).join("fish")).unwrap();
        assert_eq!(Path::new(&record), xdg.join("fish"));
    }
}
