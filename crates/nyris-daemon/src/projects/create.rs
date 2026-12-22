//! Création d'un espace (worktree) : aperçu et opération.

use std::collections::HashSet;
use std::path::Path;

use nyris_protocol::v1;

use super::config::local_checkout;
use super::discovery::db_err;
use super::git::{self, Mode};
use super::naming::{
    NamePlan, Planned, branch_prefix, generated_name, plan_name, random_index, validate_branch,
    workspace_settings, workspaces_root,
};
use super::operations::OpCtx;
use super::{Projects, err, path_key};
use crate::terminals::home_dir;

// ponytail: base et setup vides jusqu'aux tâches 4 et 7.
pub(crate) async fn preview(
    ctx: &OpCtx,
    req: v1::WorkspaceCreatePreview,
) -> Result<v1::response::Result, v1::Error> {
    let p = plan(&ctx.projects, &ctx.settings, Path::new(&home_dir()), &req).await?;
    Ok(v1::response::Result::CreatePreview(v1::CreatePreview {
        name: p.display,
        branch: p.branch,
        path: p.path.display().to_string(),
        ..Default::default()
    }))
}

/// Nom, branche et chemin de l'espace demandé. Branche donnée (`branch`) : gardée telle quelle, à
/// l'appelant de vérifier si elle existe. `existing_branch` : ni validée ni forcément choisie (vide).
/// Projet dossier : son propre chemin, sans branche.
pub(crate) async fn plan(
    projects: &Projects,
    settings: &Path,
    home: &Path,
    req: &v1::WorkspaceCreatePreview,
) -> Result<Planned, v1::Error> {
    let (checkout, folder, workspaces, (retired, exhausted_tiers)) = {
        let db = projects.db();
        let checkout = local_checkout(&db, &req.project_id)?;
        let folder = db
            .projects()
            .map_err(db_err)?
            .iter()
            .any(|p| p.id == checkout.project_id && p.kind == "folder");
        let retired = db.retired(&checkout.id).map_err(db_err)?;
        (checkout, folder, db.workspaces().map_err(db_err)?, retired)
    };
    let settings = workspace_settings(settings);
    let repo = Path::new(&checkout.path);
    let live = workspaces.iter().filter(|w| w.gone_at.is_none());
    // Les espaces d'un projet dossier partagent leur chemin : c'est leur nom qui les distingue.
    let mut used: HashSet<String> = live
        .clone()
        .filter_map(|w| match &w.display_name {
            Some(name) if w.kind == "folder" => Some(name.clone()),
            _ => Some(Path::new(&w.path).file_name()?.to_string_lossy().into()),
        })
        .collect();

    if folder {
        used.extend(retired);
        let display = match req.name.trim() {
            "" => generated_name(&settings.naming, &used, exhausted_tiers, &mut random_index),
            name => name.to_owned(),
        };
        return Ok(Planned {
            display,
            dir: String::new(),
            branch: String::new(),
            path: repo.to_path_buf(),
        });
    }

    let given = req.branch.trim();
    let auto_branch = given.is_empty() && !req.existing_branch;
    let (prefix, branches) = if auto_branch {
        let imported = checkout.git_username.as_deref();
        let prefix = branch_prefix(repo, &settings.branch_prefix, imported).await;
        let branches = branch_names(repo).await?;
        let prefix = prefix.map(|p| joined_prefix(&branches, &p));
        (prefix.unwrap_or_default(), branches)
    } else {
        Default::default()
    };
    let name = repo.file_name().unwrap_or_default().to_string_lossy();
    // Worktree encore inscrit dont le dossier a disparu : git refuserait son chemin.
    let paths: HashSet<String> = live.map(|w| path_key(Path::new(&w.path))).collect();
    let mut planned = plan_name(
        &req.name,
        &NamePlan {
            naming: &settings.naming,
            used: &used,
            retired: &retired,
            exhausted_tiers,
            root: &workspaces_root(&settings, &checkout, home),
            repo: name.strip_suffix(".git").unwrap_or(&name),
            prefix: &prefix,
            windows: cfg!(windows),
        },
        &|path, branch| {
            paths.contains(&path_key(path)) || (auto_branch && branch_taken(&branches, branch))
        },
        &mut random_index,
    )?;
    if !auto_branch {
        planned.branch = given.to_owned();
    }
    // Branche existante : texte de recherche (`feat/`) à chaque frappe, pas encore un nom.
    if !req.existing_branch {
        validate_branch(repo, &planned.branch).await?;
    }
    Ok(planned)
}

/// Noms de branches, en minuscules : sous macOS et Windows, deux branches de même nom à la casse près
/// sont le même fichier.
#[derive(Default)]
struct Branches {
    local: HashSet<String>,
    /// Sans le nom du distant.
    remote: HashSet<String>,
}

async fn branch_names(repo: &Path) -> Result<Branches, v1::Error> {
    let args = [
        "for-each-ref",
        "--format=%(refname)",
        "refs/heads",
        "refs/remotes",
    ];
    let out = git::git(repo, &args, &[], Mode::Read).await?;
    let mut branches = Branches::default();
    for r in out.lines() {
        if let Some(b) = r.strip_prefix("refs/heads/") {
            branches.local.insert(b.to_lowercase());
        // ponytail: un distant dont le nom contient `/` n'est pas reconnu ; lire `git remote` s'il en vient.
        } else if let Some((_, b)) = r
            .strip_prefix("refs/remotes/")
            .and_then(|r| r.split_once('/'))
        {
            branches.remote.insert(b.to_lowercase());
        }
    }
    Ok(branches)
}

/// `<prefix>/`, chaque `/` précédé d'une branche locale devenant `-` : à côté d'une branche `evan`, git
/// refuse `evan/x`, donc `evan-x` (Orca, `flattenBlockedBranchSegment`). Un distant ne gêne pas.
fn joined_prefix(branches: &Branches, prefix: &str) -> String {
    prefix.split('/').fold(String::new(), |mut joined, part| {
        joined += part;
        let blocked = branches.local.contains(&joined.to_lowercase());
        joined.push(if blocked { '-' } else { '/' });
        joined
    })
}

/// `branch` existe, ou une branche est au-dessous d'elle : git ne garde pas `a` et `a/b` ensemble.
/// Au-dessus : voir `joined_prefix`.
fn branch_taken(branches: &Branches, branch: &str) -> bool {
    let branch = branch.to_lowercase();
    let blocks = |b: &String| {
        b.strip_prefix(&branch)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    branches.local.iter().chain(&branches.remote).any(blocks)
}

pub(crate) async fn start(
    _ctx: &OpCtx,
    _req: v1::WorkspaceCreate,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};
    use crate::projects::creatures::CREATURES;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::projects::tests::projects_in;

    /// Projet `p` (emplacement `c`) de type `kind` sur `path`.
    fn project(dir: &Path, kind: &str, path: &Path) -> Arc<Projects> {
        let projects = projects_in(dir);
        let db = projects.db();
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: kind.into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: path.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        drop(db);
        projects
    }

    fn workspace(projects: &Projects, id: &str, path: &Path, kind: &str, name: Option<&str>) {
        let row = WorkspaceRow {
            id: id.into(),
            checkout_id: Some("c".into()),
            path: path.display().to_string(),
            kind: kind.into(),
            instance_id: id.into(),
            origin: "nyris".into(),
            display_name: name.map(str::to_owned),
            ..Default::default()
        };
        projects.db().workspace_upsert(&row).unwrap();
    }

    fn asked(name: &str, branch: &str, existing_branch: bool) -> v1::WorkspaceCreatePreview {
        v1::WorkspaceCreatePreview {
            project_id: "p".into(),
            name: name.into(),
            branch: branch.into(),
            existing_branch,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn plans_name_branch_and_path() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&repo, &["config", "github.user", "tester"]);
        sh_git(&repo, &["branch", "tester/Pris"]);
        sh_git(&repo, &["branch", "tester/sous/branche"]);
        sh_git(
            &repo,
            &["update-ref", "refs/remotes/origin/tester/loin", "HEAD"],
        );
        // Branche distante nommée comme le préfixe : ne gêne aucune branche locale.
        sh_git(&repo, &["update-ref", "refs/remotes/autre/tester", "HEAD"]);
        let projects = project(dir.path(), "git", &repo);
        let home = dir.path().join("home");
        let root = home.join("nyris").join("workspaces").join("repo");
        let settings = dir.path().join("settings.json");
        let plan = async |req| plan(&projects, &settings, &home, &req).await;

        let p = plan(asked("Ma Tâche 🚀", "", false)).await.unwrap();
        assert_eq!(p.display, "Ma Tâche 🚀");
        assert_eq!(p.branch, "tester/Ma-Tâche");
        assert_eq!(p.path, root.join("Ma-Tâche"));
        // Branche locale (casse ignorée), branche au-dessous, branche distante.
        for name in ["pris", "sous", "loin"] {
            let p = plan(asked(name, "", false)).await.unwrap();
            assert_eq!(p.branch, format!("tester/{name}-2"));
        }
        // Worktree inscrit dont le dossier a disparu.
        workspace(&projects, "w", &root.join("perdu"), "worktree", None);
        let p = plan(asked("perdu", "", false)).await.unwrap();
        assert_eq!(p.dir, "perdu-2");
        // Branche donnée : telle quelle, même si elle existe ; pas encore choisie : vide.
        let p = plan(asked("x", "tester/Pris", true)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("tester/Pris", "x"));
        let p = plan(asked("x", "", true)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("", "x"));
        // Recherche en cours dans l'onglet « Branche » : pas une erreur.
        let p = plan(asked("x", "feat/", true)).await.unwrap();
        assert_eq!(p.branch, "feat/");
        let e = plan(asked("x", "a..b", false)).await.unwrap_err();
        assert_eq!(e.code, "invalid_name");
        // Préfixe réglé que git refuse.
        std::fs::write(
            &settings,
            r#"{"workspaces":{"branch_prefix":"custom","branch_prefix_custom":"a b"}}"#,
        )
        .unwrap();
        let e = plan(asked("x", "", false)).await.unwrap_err();
        assert_eq!(e.code, "invalid_name");
        // Branche locale nommée comme le préfixe : git refuse `bloc/x`, d'où la forme plate.
        std::fs::write(
            &settings,
            r#"{"workspaces":{"branch_prefix":"custom","branch_prefix_custom":"bloc"}}"#,
        )
        .unwrap();
        assert_eq!(plan(asked("x", "", false)).await.unwrap().branch, "bloc/x");
        sh_git(&repo, &["branch", "bloc"]);
        let p = plan(asked("x", "", false)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("bloc-x", "x"));
        sh_git(&repo, &["branch", &p.branch]);
        let p = plan(asked("x", "", false)).await.unwrap();
        assert_eq!(p.branch, "bloc-x-2");
        let unknown = v1::WorkspaceCreatePreview::default();
        assert_eq!(plan(unknown).await.unwrap_err().code, "unknown_project");
    }

    #[test]
    fn flat_prefix_cases() {
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect();
        let branches = Branches {
            local: names(&["evan", "equipe", "a", "a-b", "x/y"]),
            remote: names(&["loin"]),
        };
        for (prefix, want) in [
            ("libre", "libre/"),
            ("evan", "evan-"),
            ("Evan", "Evan-"),
            ("equipe/evan", "equipe-evan/"),
            ("a/b", "a-b-"),
            ("x/y", "x/y-"),
            ("x", "x/"),
            ("loin", "loin/"),
        ] {
            assert_eq!(joined_prefix(&branches, prefix), want, "{prefix}");
        }
    }

    /// Dossier personnel inconnu : `~` est refusé, jamais pris pour un dossier du dépôt.
    #[tokio::test]
    async fn tilde_without_home_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &repo);
        let settings = dir.path().join("settings.json");
        for (root, home) in [("~", ""), ("~/x", ""), ("~autre/x", ""), ("~autre/x", "/h")] {
            let json = format!(r#"{{"workspaces":{{"dir":"{root}"}}}}"#);
            std::fs::write(&settings, json).unwrap();
            let e = plan(
                &projects,
                &settings,
                Path::new(home),
                &asked("x", "", false),
            )
            .await
            .unwrap_err();
            assert_eq!(e.code, "invalid_name", "{root} {home}");
        }
    }

    /// Une seule créature ni vivante ni retirée : elle est proposée.
    #[tokio::test]
    async fn generated_name_skips_live_and_retired() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &repo);
        assert_eq!(projects.db().retired("c").unwrap(), (Vec::new(), 0));
        workspace(
            &projects,
            "w",
            Path::new("/ailleurs/Nautilus"),
            "worktree",
            None,
        );
        let retired: Vec<String> = CREATURES[2..].iter().map(|c| c.to_lowercase()).collect();
        projects
            .db()
            .conn()
            .execute(
                "INSERT INTO retired_names (checkout_id, names_json) VALUES ('c', ?1)",
                [serde_json::to_string(&retired).unwrap()],
            )
            .unwrap();
        assert_eq!(projects.db().retired("c").unwrap(), (retired, 0));
        let settings = dir.path().join("settings.json");
        let p = plan(&projects, &settings, dir.path(), &asked("", "", false))
            .await
            .unwrap();
        // `user.name = Nyris Test` ne fait pas un préfixe.
        assert_eq!(
            (p.dir.as_str(), p.branch.as_str()),
            ("seahorse", "seahorse")
        );
    }

    #[tokio::test]
    async fn folder_project_keeps_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let projects = project(dir.path(), "folder", dir.path());
        let settings = dir.path().join("settings.json");
        std::fs::write(
            &settings,
            r#"{"workspaces":{"naming":"prefix","naming_prefix":"tache"}}"#,
        )
        .unwrap();
        workspace(&projects, "w", dir.path(), "folder", Some("tache-1"));
        for (name, want) in [("", "tache-2"), (" Notes ", "Notes")] {
            let p = plan(&projects, &settings, dir.path(), &asked(name, "", false))
                .await
                .unwrap();
            assert_eq!(p.display, want);
            assert_eq!((p.branch.as_str(), p.path.as_path()), ("", dir.path()));
        }
    }
}
