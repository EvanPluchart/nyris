//! Historique du shell par espace (spec J5 §5.16). D'après Orca (`src/main/pty/history/terminal-history.ts`,
//! `worktree-history-file-path.ts`, `terminal-history-id.ts`, commit aa011193), Copyright (c) 2026 Lovecast
//! Inc., MIT (voir `THIRD_PARTY_NOTICES.md`). L'identifiant d'espace (UUID) sert de clé tel quel, sans hachage.

use std::path::Path;

use crate::db::Db;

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

/// Dossier d'espace effacé 30 jours après `gone_at` (spec §5.16).
const KEEP_GONE_MS: i64 = 30 * 24 * 3600 * 1000;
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
/// rien), fish dans sa session `nyris_<id sans tirets>`. Autres shells : rien.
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

/// Efface sous `root` le dossier d'un espace absent de `db`, ou disparu (`gone_at`) depuis plus de 30
/// jours (`now`, en ms). Seuls les dossiers nommés d'un UUID sont touchés ; base illisible : rien. Les
/// dossiers sont listés avant la lecture de la base : un espace créé entre-temps y figure déjà.
pub(crate) fn prune(root: &Path, db: &Db, now: i64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_uuid(n))
        .collect();
    let workspaces = match db.workspaces() {
        Ok(w) => w,
        Err(e) => {
            tracing::warn!(error = %e, "history cleanup skipped: database unreadable");
            return;
        }
    };
    for name in names {
        let keep = workspaces
            .iter()
            .find(|w| w.id == name)
            .is_some_and(|w| w.gone_at.is_none_or(|gone| now - gone <= KEEP_GONE_MS));
        if keep {
            continue;
        }
        let dir = root.join(&name);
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

    #[test]
    fn prune_after_30_days() {
        use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("history");
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        let project = ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: "git".into(),
            ..Default::default()
        };
        db.project_upsert(&project).unwrap();
        let checkout = CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: "/r".into(),
            ..Default::default()
        };
        db.checkout_upsert(&checkout).unwrap();
        let day: i64 = 24 * 3600 * 1000;
        let now = 100 * day;
        let ids = [
            ("0190a2b3-0000-7000-8000-000000000001", None),
            ("0190a2b3-0000-7000-8000-000000000002", Some(now - 29 * day)),
            ("0190a2b3-0000-7000-8000-000000000003", Some(now - 31 * day)),
        ];
        for (id, gone_at) in ids {
            let w = WorkspaceRow {
                id: id.into(),
                checkout_id: Some("c".into()),
                path: format!("/r/{id}"),
                kind: "worktree".into(),
                instance_id: id.into(),
                origin: "nyris".into(),
                gone_at,
                ..Default::default()
            };
            db.workspace_upsert(&w).unwrap();
        }
        let absent = "0190a2b3-0000-7000-8000-000000000004";
        for name in ids
            .iter()
            .map(|(id, _)| *id)
            .chain([absent, "pas-un-espace"])
        {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("zsh_history"), "ls\n").unwrap();
        }
        prune(&root, &db, now);
        let kept = |name: &str| root.join(name).join("zsh_history").exists();
        assert!(
            kept(ids[0].0) && kept(ids[1].0),
            "vivant, disparu depuis 29 jours"
        );
        assert!(
            !kept(ids[2].0) && !root.join(ids[2].0).exists(),
            "disparu depuis 31 jours"
        );
        assert!(!root.join(absent).exists(), "absent de la base");
        assert!(kept("pas-un-espace"), "rien d'autre n'est effacé");
        prune(&dir.path().join("absent"), &db, now);
    }
}
