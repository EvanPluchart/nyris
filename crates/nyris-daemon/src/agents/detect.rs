//! Détection des agents (J6a, spec §5.2) : chaque commande du catalogue cherchée dans le `PATH` de
//! l'environnement de connexion, **sans jamais lancer le binaire** (certaines CLI font un appel réseau
//! au démarrage).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use nyris_runtime::agents::{AgentDef, CATALOG};

/// `path` désigne un fichier exécutable : régulier (lien suivi) et, sous Unix, avec un bit d'exécution.
fn executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && runnable(&meta)
}

#[cfg(unix)]
fn runnable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn runnable(_meta: &std::fs::Metadata) -> bool {
    true
}

/// Premier `cmd` exécutable des dossiers absolus de `path_var` ; sous Windows, avec chaque extension de
/// `PATHEXT`. Un nom avec un séparateur ou vide n'est jamais cherché ; un chemin absolu est vérifié tel
/// quel. Rien n'est lancé.
pub(crate) fn which(cmd: &str, path_var: &OsStr) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").ok();
        crate::terminals::shell::pathext_list(pathext.as_deref())
            .into_iter()
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    // Unix : le nom tel quel. Windows, ordre de `cmd.exe` : le nom suivi de chaque extension de
    // `PATHEXT` (un nom à point, `gemini-2.5`, aussi), puis le nom nu seulement si son extension en est
    // une (le script sh `claude` que npm pose à côté de `claude.cmd` ne se lance pas).
    let find = |base: PathBuf| {
        if exts.is_empty() {
            return executable(&base).then_some(base);
        }
        let with = exts.iter().map(|ext| {
            let mut with_ext = base.clone().into_os_string();
            with_ext.push(ext);
            PathBuf::from(with_ext)
        });
        let bare_ok = base.extension().is_some_and(|e| {
            let e = format!(".{}", e.to_string_lossy());
            exts.iter().any(|x| x.eq_ignore_ascii_case(&e))
        });
        with.chain(bare_ok.then(|| base.clone()))
            .find(|p| executable(p))
    };
    if Path::new(cmd).is_absolute() {
        return find(cmd.into());
    }
    if cmd.is_empty() || cmd.contains(['/', '\\']) {
        return None;
    }
    std::env::split_paths(path_var)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| find(dir.join(cmd)))
}

/// Résultat d'une détection : `found` donne, par agent installé, le chemin trouvé.
#[derive(Debug, Clone, Default)]
pub(crate) struct Detection {
    /// ms depuis l'epoch.
    pub at: i64,
    pub found: HashMap<&'static str, PathBuf>,
}

/// L'agent est installé : sa commande ou un alias, et chaque commande requise (`requires`).
fn installed(def: &AgentDef, path_var: &OsStr) -> Option<PathBuf> {
    let path = def.detect.iter().find_map(|c| which(c, path_var))?;
    def.requires
        .iter()
        .all(|c| which(c, path_var).is_some())
        .then_some(path)
}

/// Détecte les agents du catalogue dans `path_var`, sans rien lancer.
pub(crate) fn detect(path_var: &OsStr, now: i64) -> Detection {
    let found = CATALOG
        .iter()
        .filter_map(|def| Some((def.id, installed(def, path_var)?)))
        .collect();
    Detection { at: now, found }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn exe(dir: &Path, name: &str, mode: u32, body: &str) {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn which_finds_executable_only() {
        let dir = tempfile::tempdir().unwrap();
        exe(dir.path(), "claude", 0o755, "#!/bin/sh\n");
        exe(dir.path(), "codex", 0o644, "#!/bin/sh\n");
        std::fs::create_dir(dir.path().join("omp")).unwrap();
        let path = std::env::join_paths(["relatif".as_ref(), dir.path()]).unwrap();
        assert_eq!(which("claude", &path), Some(dir.path().join("claude")));
        assert_eq!(which("codex", &path), None);
        assert_eq!(which("omp", &path), None);
        assert_eq!(which("../claude", &path), None);
        let found = detect(&path, 5);
        assert_eq!(found.at, 5);
        assert!(found.found.contains_key("claude"));
        assert!(!found.found.contains_key("codex"));
        // Agent Teams exige `claude` en plus d'`orca`.
        exe(dir.path(), "orca", 0o755, "#!/bin/sh\n");
        assert!(detect(&path, 6).found.contains_key("claude-agent-teams"));
        std::fs::remove_file(dir.path().join("claude")).unwrap();
        assert!(!detect(&path, 7).found.contains_key("claude-agent-teams"));
    }

    #[test]
    fn detect_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let witness = dir.path().join("lancé");
        exe(
            dir.path(),
            "claude",
            0o755,
            &format!("#!/bin/sh\ntouch '{}'\n", witness.display()),
        );
        let found = detect(dir.path().as_os_str(), 0);
        assert!(found.found.contains_key("claude"));
        assert!(!witness.exists(), "le binaire a été lancé");
    }

    /// `PATH` de 30 dossiers de 200 fichiers : les 47 agents détectés en moins de 50 ms (×4 en CI, mesure
    /// unique en horloge réelle).
    #[test]
    fn detection_budget() {
        let root = tempfile::tempdir().unwrap();
        let mut dirs = Vec::new();
        for d in 0..30 {
            let dir = root.path().join(format!("d{d}"));
            std::fs::create_dir(&dir).unwrap();
            for f in 0..200 {
                std::fs::write(dir.join(format!("outil{f}")), "").unwrap();
            }
            dirs.push(dir);
        }
        let path = std::env::join_paths(&dirs).unwrap();
        let at = std::time::Instant::now();
        detect(&path, 0);
        let took = at.elapsed();
        let budget = std::time::Duration::from_millis(if std::env::var_os("CI").is_some() {
            200
        } else {
            50
        });
        assert!(took < budget, "{took:?}");
    }
}
