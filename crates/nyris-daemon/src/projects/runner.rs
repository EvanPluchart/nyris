//! Scripts de setup (et d'archive, tâche 8) lancés dans un terminal de l'espace.
//!
//! Le script passe par un lanceur écrit dans le dossier git du worktree, jamais dans l'arbre de
//! travail. Rien du dépôt n'est interprété par les lignes propres au lanceur : son titre est filtré,
//! les options reprises du shebang sont une liste fermée, et les chemins ne passent que par
//! l'environnement.
//!
//! Valeurs et règles d'Orca (MIT, commit `aa011193`), code écrit pour Nyris : lanceur
//! (`src/main/workspace-hooks/setup-runner-script-text.ts`, `worktree-runner-script.ts`), options du
//! shebang (`src/shared/workspace-setup/setup-script-shebang.ts`), variables
//! (`src/main/workspace-hooks/setup-hook-env-vars.ts`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::config::LocalHooks;
use super::discovery::db_err;
use super::operations::OpCtx;
use super::trust::{Approved, Setup};
use super::{Projects, cmd_runner, err, git};
use crate::db::{CheckoutRow, WorkspaceRow};

/// Attente du pty-host pour créer un terminal : au-delà des 10 s que `Terminals::create` passe au pire
/// avant de lui demander.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);

/// Texte du lanceur : `.cmd` si `windows`, sinon bash. `title` : titre du terminal (OSC 0).
pub(crate) fn runner_text(script: &str, title: &str, windows: bool) -> String {
    let title: String = title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c))
        .collect();
    if windows {
        return cmd_runner::text(script, &title);
    }
    let (first, rest) = script.split_once('\n').unwrap_or((script, ""));
    let (options, body) = match shebang_options(first) {
        Some(options) if options.is_empty() => (String::new(), rest),
        Some(options) => (format!("set {}\n", options.join(" ")), rest),
        None => (String::new(), script),
    };
    let body = body.replace("\r\n", "\n");
    format!("#!/usr/bin/env bash\nset -e\nprintf '\\033]0;%s\\007' '{title}'\n{options}{body}\n")
}

/// Écrit le lanceur `nyris/<titre en minuscules>-runner.sh` (`.cmd` sous Windows) du dossier git de
/// `worktree` et rend son chemin.
pub(crate) async fn write_runner(
    worktree: &Path,
    title: &str,
    script: &Approved,
) -> Result<PathBuf, v1::Error> {
    let extension = if cfg!(windows) { "cmd" } else { "sh" };
    let name = format!("nyris/{}-runner.{extension}", title.to_lowercase());
    let args = ["rev-parse", "--path-format=absolute", "--git-path", &name];
    let path = git::line(git::git(worktree, &args, &[], git::Mode::Read).await?)?;
    // Git rend `C:/…` ; recomposé avec les séparateurs du système, pour `cmd`.
    let path: PathBuf = path.components().collect();
    let text = runner_text(script.text(), title, cfg!(windows));
    let write = |path: &Path| -> std::io::Result<()> {
        crate::private::dir(path.parent().unwrap_or(path))?;
        // Voisin puis `rename` : un bash qui lirait encore l'ancien lanceur le garde entier.
        let tmp = path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        crate::private::open(&tmp, &mut options)?.write_all(text.as_bytes())?;
        crate::private::tighten(&tmp, 0o755)?;
        std::fs::rename(&tmp, path)
    };
    write(&path).map_err(|e| err("io", format!("{}: {e}", path.display())))?;
    Ok(path)
}

/// Variables d'un script : celles de Nyris, et leurs alias d'Orca et de Conductor. `root` : le
/// checkout principal ; `name` : nom du dossier de l'espace.
pub(crate) fn setup_env(
    root: &Path,
    worktree: &Path,
    name: &str,
    workspace_id: &str,
) -> Vec<(String, String)> {
    let (root, worktree) = (root.to_string_lossy(), worktree.to_string_lossy());
    [
        ("NYRIS_ROOT_PATH", &*root),
        ("NYRIS_WORKTREE_PATH", &*worktree),
        ("NYRIS_WORKSPACE_NAME", name),
        ("NYRIS_WORKSPACE_ID", workspace_id),
        ("ORCA_ROOT_PATH", &*root),
        ("ORCA_WORKTREE_PATH", &*worktree),
        ("ORCA_WORKSPACE_NAME", name),
        ("ORCA_WORKSPACE_ID", workspace_id),
        ("ORCA_WORKTREE_ID", workspace_id),
        ("CONDUCTOR_ROOT_PATH", &*root),
        ("CONDUCTOR_WORKSPACE_PATH", &*worktree),
        ("CONDUCTOR_WORKSPACE_NAME", name),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .to_vec()
}

/// Options du shebang rejouées par `set` (`bash <fichier>` ignore le shebang) ; `None` : `line` n'en est
/// pas un. Liste fermée d'Orca : options que `set` accepte, sans `-n`, `-t`, `noexec` ni `onecmd`, qui
/// sauteraient le script en rendant un succès. Le reste est ignoré.
fn shebang_options(line: &str) -> Option<Vec<String>> {
    let mut words = line.trim().strip_prefix("#!")?.split_whitespace();
    let interpreter = words.find_map(|w| {
        let name = w.rsplit(['/', '\\']).next()?.to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_owned();
        // `env` (et son `-S`) ne fait que transmettre.
        (!name.is_empty() && name != "env" && !name.starts_with('-')).then_some(name)
    })?;
    let mut options = Vec::new();
    if !["sh", "bash", "zsh", "dash", "ksh", "ash"].contains(&interpreter.as_str()) {
        return Some(options);
    }
    let words: Vec<&str> = words.collect();
    let kept = |flags: &str| {
        let kept = flags.replace(['n', 't'], "");
        (kept.len() > 1).then_some(kept)
    };
    let mut i = 0;
    while let Some(word) = words.get(i) {
        i += 1;
        let Some(flags) = word.strip_prefix(['-', '+']) else {
            continue;
        };
        let short = flags.strip_suffix('o').unwrap_or(flags);
        if !short.chars().all(|c| "abefhkmnptuvxBCHP".contains(c)) {
            continue;
        }
        if short.len() == flags.len() {
            options.extend(kept(word));
            continue;
        }
        // `-o` et `-euo` prennent un nom, sans quoi `set` afficherait sa table.
        let name = words
            .get(i)
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        if let Some(name) = name {
            i += 1;
            if ["noexec", "onecmd"].contains(name) {
                options.extend(kept(&word[..word.len() - 1]));
            } else {
                options.extend(kept(word));
                options.push((*name).to_owned());
            }
        }
    }
    Some(options)
}

fn unknown(workspace_id: &str) -> v1::Error {
    let message = format!("unknown workspace: {workspace_id}");
    err("unknown_workspace", message)
}

/// L'espace et son emplacement. Projet dossier, espace d'un groupe : `invalid_argument`, avant tout appel
/// à git (un dossier parent peut être un dépôt).
fn target(ctx: &OpCtx, workspace_id: &str) -> Result<(WorkspaceRow, CheckoutRow), v1::Error> {
    let db = ctx.projects.db();
    let ws = db.workspace(workspace_id).map_err(db_err)?;
    let ws = ws.ok_or_else(|| unknown(workspace_id))?;
    let checkouts = db.checkouts().map_err(db_err)?;
    let checkout = checkouts
        .into_iter()
        .find(|c| ws.kind != "folder" && Some(&c.id) == ws.checkout_id.as_ref())
        .ok_or_else(|| err("invalid_argument", "scripts need a git workspace"))?;
    Ok((ws, checkout))
}

/// Écrit le lanceur de `script` et le lance dans un terminal de l'espace ; rend l'identifiant du
/// terminal.
async fn launch(
    ctx: &OpCtx,
    ws: &WorkspaceRow,
    checkout: &CheckoutRow,
    title: &str,
    script: &Approved,
) -> Result<String, v1::Error> {
    let worktree = Path::new(&ws.path);
    let runner = write_runner(worktree, title, script).await?;
    let runner = runner.to_string_lossy().into_owned();
    let name = worktree.file_name().unwrap_or_default().to_string_lossy();
    let env = setup_env(Path::new(&checkout.path), worktree, &name, &ws.id);
    let create = v1::TerminalCreate {
        // Donné : vide, un worktree disparu enverrait le script dans le dossier personnel.
        cwd: ws.path.clone(),
        // Windows : le pty-host lance un `.cmd` par `ComSpec`, chemin cité sans danger (`pty.batch.v1`) ;
        // `cmd /c <chemin>` lirait un `&` du chemin comme une seconde commande.
        argv: if cfg!(windows) {
            vec![runner]
        } else {
            vec!["bash".into(), runner]
        },
        env: env.into_iter().map(|(k, v)| format!("{k}={v}")).collect(),
        workspace_id: ws.id.clone(),
        ..Default::default()
    };
    // Borné : l'arrêt attend la barrière que tient l'appelant, un pty-host muet ne le retient pas.
    timeout(LAUNCH_TIMEOUT, ctx.terminals.create(create))
        .await
        .unwrap_or_else(|_| {
            Err(err(
                "pty_host_unavailable",
                "pty-host did not answer in time",
            ))
        })
}

/// Oublie le terminal, en le tuant s'il vit, sauf `only_if_exited`.
async fn forget(ctx: &OpCtx, terminal_id: &str, only_if_exited: bool) {
    let kill = v1::TerminalKill {
        terminal_id: terminal_id.into(),
        only_if_exited,
    };
    // Borné comme `launch`.
    match timeout(LAUNCH_TIMEOUT, ctx.terminals.kill(kill)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::debug!(terminal_id, code = %e.code, "terminal de setup gardé"),
        Err(_) => tracing::warn!(
            terminal_id,
            "terminal de setup : pas de réponse du pty-host"
        ),
    }
}

/// Lance `script` dans un terminal « Setup » de l'espace, à la place du précédent s'il est fini, et
/// rend l'identifiant du terminal. Un setup encore en cours : `conflict`. Écrit en base sans prendre la
/// barrière d'écriture : l'appelant la tient.
pub(crate) async fn start_setup(
    ctx: &OpCtx,
    ws: &WorkspaceRow,
    script: &Approved,
) -> Result<String, v1::Error> {
    let conflict = || err("conflict", "setup is still running");
    let starting = ctx.projects.operations.starting(&ws.id);
    let _starting = starting.ok_or_else(conflict)?;
    ctx.terminals.wait_restored().await;
    let (ws, checkout) = target(ctx, &ws.id)?;
    let previous = ws.setup_terminal_id.clone();
    let alive = |t: &String| ctx.terminals.ended(t).is_none();
    if ws.setup_state == "running" && previous.as_ref().is_some_and(alive) {
        return Err(conflict());
    }
    let terminal = launch(ctx, &ws, &checkout, "Setup", script).await?;
    match track(ctx, &ws.id, &terminal) {
        Ok(true) => {}
        // Espace oublié entre-temps, ou base en échec : personne ne suivrait ce script.
        other => {
            forget(ctx, &terminal, false).await;
            return Err(other.map_or_else(db_err, |_| unknown(&ws.id)));
        }
    }
    // Après le lancement : un refus garde la sortie du précédent. Relancé en simple shell : il reste.
    if let Some(previous) = previous {
        forget(ctx, &previous, true).await;
    }
    Ok(terminal)
}

/// Note le setup lancé dans `terminal`, et le publie ; faux si l'espace n'existe plus.
fn track(ctx: &OpCtx, workspace_id: &str, terminal: &str) -> rusqlite::Result<bool> {
    let db = ctx.projects.db();
    let written = db.workspace_set_setup(workspace_id, "running", Some(terminal))?;
    drop(db);
    if written {
        // Fini avant d'être noté : `watch_setups` n'a rien reconnu.
        if let Some(code) = ctx.terminals.ended(terminal) {
            settle(&ctx.projects, terminal, code);
        }
        ctx.projects.changed();
    }
    Ok(written)
}

/// `SetupRun` : lance ou relance le setup de l'espace, relu dans son worktree. Tenu par la barrière
/// d'écriture (`mutates`).
pub(crate) async fn setup_run(
    ctx: &OpCtx,
    req: v1::SetupRun,
) -> Result<v1::response::Result, v1::Error> {
    let (ws, checkout) = target(ctx, &req.workspace_id)?;
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let root = PathBuf::from(&ws.path);
    let setup = tokio::task::spawn_blocking(move || Setup::read(&root, &hooks))
        .await
        .map_err(|e| err("db", format!("lecture interrompue : {e}")))?;
    let script = setup.approve(&ctx.projects.db(), &checkout.id, &req.approved_hash)?;
    start_setup(ctx, &ws, &script).await?;
    Ok(v1::response::Result::Ok(v1::Empty {}))
}

/// Suit les terminaux de setup jusqu'à l'arrêt (étape 4 : avortée avec la veille, avant de lâcher la
/// base : ses écritures se passent de la barrière).
pub(crate) fn watch_setups(ctx: OpCtx) -> JoinHandle<()> {
    // Abonnée avant toute lecture de l'état : aucune sortie ne tombe entre les deux.
    let mut events = ctx.terminals.events();
    let reconciled = |ctx: &OpCtx| {
        if let Err(e) = reconcile(ctx) {
            tracing::error!(error = %e, "base : setups en cours");
        }
    };
    tokio::spawn(async move {
        // Pas avant : un terminal pas encore restauré passerait pour perdu.
        ctx.terminals.wait_restored().await;
        reconciled(&ctx);
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(v1::Event { kind: Some(v1::event::Kind::TerminalExited(e)) }) => {
                        settle(&ctx.projects, &e.terminal_id, e.code);
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => reconciled(&ctx),
                    Err(RecvError::Closed) => return,
                },
                () = ctx.terminals.reborns.notified() => reconciled(&ctx),
            }
        }
    })
}

/// Note la fin du setup lancé dans `terminal_id`, et la publie ; faux si aucun n'y tournait.
fn settle(projects: &Projects, terminal_id: &str, code: Option<i32>) -> bool {
    let state = if code == Some(0) {
        "succeeded"
    } else {
        "failed"
    };
    let settled = projects.db().setup_settle(terminal_id, state);
    let settled = settled.unwrap_or_else(|e| {
        tracing::error!(terminal_id, error = %e, "base : fin du setup");
        false
    });
    if settled {
        projects.changed();
    }
    settled
}

/// Setups `running` dont le terminal est fini, oublié ou relancé en simple shell : notés. Rend leur
/// nombre.
fn reconcile(ctx: &OpCtx) -> rusqlite::Result<usize> {
    // Lignes d'abord, terminaux ensuite, hors du verrou de la base (`Terminals::ended`) : un setup lancé
    // entre les deux n'est pas dans la liste.
    let running = ctx.projects.db().setups_running()?;
    let settled = running.iter().filter(|terminal| {
        let code = ctx.terminals.ended(terminal);
        code.is_some_and(|code| settle(&ctx.projects, terminal, code))
    });
    Ok(settled.count())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::terminals::EVENTS;
    use crate::terminals::tests::{add_live, bare, set_exit};

    #[test]
    fn runner_text_posix_and_cmd() {
        let head = "#!/usr/bin/env bash\nset -e\nprintf '\\033]0;%s\\007' 'Setup'\n";
        let posix = |script: &str| {
            let text = runner_text(script, "Setup", false);
            text.strip_prefix(head).expect(&text).to_owned()
        };
        assert_eq!(posix("pnpm i\r\npnpm build"), "pnpm i\npnpm build\n");
        assert_eq!(posix("#!/bin/bash -eu\r\nmake"), "set -eu\nmake\n");
        assert_eq!(
            posix("#!/usr/bin/env -S bash -euo pipefail -x\nmake"),
            "set -euo pipefail -x\nmake\n"
        );
        // Options d'un autre interpréteur, ou qui sauteraient le script : absentes.
        assert_eq!(posix("#!/usr/bin/python3 -u\nmake"), "make\n");
        assert_eq!(posix("#!/bin/sh -n -et -o noexec\nmake"), "set -e\nmake\n");
        assert_eq!(posix("#!/bin/sh"), "\n");

        let cmd = runner_text("npm ci\nnpm run build", "Setup", true);
        let check = "if errorlevel 1 (exit /b) else if not errorlevel 0 exit /b";
        let want = [
            "@echo off",
            "title Setup",
            "setlocal EnableExtensions DisableDelayedExpansion",
            "call :nyris_script",
            "exit /b %errorlevel%",
            ":nyris_script",
            "call npm ci",
            check,
            "call npm run build",
            check,
            "",
        ]
        .join("\r\n");
        assert_eq!(cmd, want);
    }

    /// Ni le shebang ni le titre ne glissent une commande dans les lignes du lanceur.
    #[test]
    fn wrapper_lines_take_nothing_from_the_script() {
        for shebang in [
            "#!/bin/bash -e;touch${IFS}x",
            "#!/bin/bash $(touch x) `id`",
            "#!/bin/bash -o $(touch) -e",
            "#!/bin/bash -o a;b -e",
            "#!/bin/bash -c id -- x",
        ] {
            let text = runner_text(&format!("{shebang}\nmake"), "Setup", false);
            let own: Vec<&str> = text.lines().skip(3).collect();
            assert!(
                own == ["make"] || own == ["set -e", "make"],
                "{shebang} : {own:?}"
            );
        }
        for (windows, line) in [
            (false, "printf '\\033]0;%s\\007' 'axP b'"),
            (true, "title axP b"),
        ] {
            let text = runner_text("make", "a'$(x)`\"&%P%\r\n\x1b\x07; b", windows);
            assert!(text.lines().any(|l| l == line), "{text}");
        }
    }

    #[test]
    fn env_has_all_aliases() {
        let env = setup_env(Path::new("/r"), Path::new("/w/x"), "x", "id");
        let want = [
            ("NYRIS_ROOT_PATH", "/r"),
            ("NYRIS_WORKTREE_PATH", "/w/x"),
            ("NYRIS_WORKSPACE_NAME", "x"),
            ("NYRIS_WORKSPACE_ID", "id"),
            ("ORCA_ROOT_PATH", "/r"),
            ("ORCA_WORKTREE_PATH", "/w/x"),
            ("ORCA_WORKSPACE_NAME", "x"),
            ("ORCA_WORKSPACE_ID", "id"),
            ("ORCA_WORKTREE_ID", "id"),
            ("CONDUCTOR_ROOT_PATH", "/r"),
            ("CONDUCTOR_WORKSPACE_PATH", "/w/x"),
            ("CONDUCTOR_WORKSPACE_NAME", "x"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(env, want);
    }

    /// Contexte avec le projet `p` sur `path` et l'espace `w`, setup `state` dans `terminal`.
    fn with_workspace(dir: &Path, path: &Path, kind: &str, state: &str, terminal: &str) -> OpCtx {
        let projects = project(dir, "git", path);
        projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c".into()),
                path: path.display().to_string(),
                kind: kind.into(),
                instance_id: "i".into(),
                origin: "nyris".into(),
                setup_state: state.into(),
                setup_terminal_id: Some(terminal.into()),
                ..Default::default()
            })
            .unwrap();
        ctx(&projects, dir)
    }

    fn state(ctx: &OpCtx) -> String {
        ctx.projects
            .db()
            .workspace("w")
            .unwrap()
            .unwrap()
            .setup_state
    }

    fn approved(ctx: &OpCtx, script: &str) -> Approved {
        let hooks = LocalHooks {
            setup: script.into(),
            ..Default::default()
        };
        Setup::read(Path::new("/nulle-part"), &hooks)
            .approve(&ctx.projects.db(), "c", "")
            .unwrap()
    }

    /// Terminal inconnu : `failed` ; vivant : suivi.
    #[tokio::test]
    async fn setup_state_reconciled_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = with_workspace(dir.path(), dir.path(), "main", "running", "t");
        let (terminals, _host) = bare();
        add_live(&terminals, "t");
        let lost = ctx.clone();
        ctx.terminals = Arc::new(terminals);
        assert_eq!(reconcile(&ctx).unwrap(), 0);
        assert_eq!(state(&ctx), "running");
        assert_eq!(reconcile(&lost).unwrap(), 1);
        assert_eq!(state(&ctx), "failed");
    }

    /// La veille note la fin du terminal suivi seulement, avec son code.
    #[tokio::test]
    async fn watcher_settles_its_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = with_workspace(dir.path(), dir.path(), "main", "running", "t");
        let (terminals, _host) = bare();
        add_live(&terminals, "t");
        ctx.terminals = Arc::new(terminals);
        let mut changes = ctx.projects.events();
        let watch = watch_setups(ctx.clone());
        for (terminal_id, code) in [("autre", 1), ("t", 0)] {
            let exited = v1::TerminalExited {
                terminal_id: terminal_id.into(),
                code: Some(code),
            };
            ctx.terminals
                .publish(v1::event::Kind::TerminalExited(exited));
        }
        tokio::time::timeout(Duration::from_secs(5), changes.recv())
            .await
            .expect("ProjectsChanged attendu")
            .unwrap();
        assert_eq!(state(&ctx), "succeeded");
        watch.abort();
    }

    /// Script fini avant que son terminal soit noté : jamais bloqué sur `running`, sans évènement ni
    /// veille.
    #[tokio::test]
    async fn fast_setup_settles() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = with_workspace(dir.path(), dir.path(), "main", "", "");
        let (terminals, _host) = bare();
        for (id, code) in [("ok", 0), ("ko", 1)] {
            add_live(&terminals, id);
            set_exit(&terminals, id, code);
        }
        add_live(&terminals, "vif");
        ctx.terminals = Arc::new(terminals);
        for (id, want) in [("ok", "succeeded"), ("ko", "failed"), ("vif", "running")] {
            assert!(track(&ctx, "w", id).unwrap());
            assert_eq!(state(&ctx), want);
        }
        assert!(!track(&ctx, "oublié", "ok").unwrap());
    }

    /// Sortie perdue par une veille en retard : l'état est relu.
    #[tokio::test]
    async fn lagged_watcher_settles() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = with_workspace(dir.path(), dir.path(), "main", "running", "perdu");
        let (terminals, _host) = bare();
        add_live(&terminals, "t");
        ctx.terminals = Arc::new(terminals);
        let mut changes = ctx.projects.events();
        let watch = watch_setups(ctx.clone());
        let changed = async |changes: &mut tokio::sync::broadcast::Receiver<_>| {
            let event = timeout(Duration::from_secs(5), changes.recv()).await;
            event.expect("ProjectsChanged attendu").unwrap();
        };
        // Première relecture faite : la veille attend un évènement.
        changed(&mut changes).await;
        assert_eq!(state(&ctx), "failed");
        assert!(track(&ctx, "w", "t").unwrap());
        changed(&mut changes).await;
        set_exit(&ctx.terminals, "t", 0);
        // Sans rendre la main : la sortie de `t` est la première perdue.
        for i in 0..=EVENTS {
            let exited = v1::TerminalExited {
                terminal_id: if i == 0 { "t" } else { "autre" }.into(),
                code: Some(0),
            };
            ctx.terminals
                .publish(v1::event::Kind::TerminalExited(exited));
        }
        changed(&mut changes).await;
        assert_eq!(state(&ctx), "succeeded");
        watch.abort();
    }

    /// Lancement déjà en cours dans l'espace : `conflict` aussitôt, sans attendre ; ailleurs, rien.
    #[tokio::test]
    async fn concurrent_start_is_refused_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = with_workspace(dir.path(), dir.path(), "main", "", "");
        let ws = ctx.projects.db().workspace("w").unwrap().unwrap();
        let script = approved(&ctx, "make");
        let operations = &ctx.projects.operations;
        let first = operations.starting("w").unwrap();
        assert!(operations.starting("autre").is_some());
        let e = start_setup(&ctx, &ws, &script).await.unwrap_err();
        assert_eq!(e.code, "conflict");
        drop(first);
        assert!(operations.starting("w").is_some());
    }

    /// Setup en cours : `conflict`, avant d'écrire le moindre lanceur. Projet dossier : pas de git, même
    /// sous un dépôt.
    #[tokio::test]
    async fn running_or_folder_setup_refused() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        for (kind, state, code) in [
            ("main", "running", "conflict"),
            ("folder", "", "invalid_argument"),
        ] {
            let sub = dir.path().join(kind);
            std::fs::create_dir(&sub).unwrap();
            let mut ctx = with_workspace(&sub, &repo, kind, state, "t");
            let (terminals, _host) = bare();
            add_live(&terminals, "t");
            ctx.terminals = Arc::new(terminals);
            let ws = ctx.projects.db().workspace("w").unwrap().unwrap();
            let script = approved(&ctx, "make");
            let e = start_setup(&ctx, &ws, &script).await.unwrap_err();
            assert_eq!(e.code, code);
            assert!(!repo.join(".git/nyris").exists());
        }
        let unknown = setup_run(
            &ctx(&project(&dir.path().join("main"), "git", &repo), dir.path()),
            v1::SetupRun::default(),
        )
        .await
        .unwrap_err();
        assert_eq!(unknown.code, "unknown_workspace");
    }

    /// Lanceur dans le dossier git du worktree, arbre de travail intact, texte approuvé tel quel.
    #[tokio::test]
    async fn runner_stays_out_of_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let linked = dir.path().join("lié");
        let linked_arg = linked.display().to_string();
        sh_git(&repo, &["worktree", "add", "-q", "-b", "x", &linked_arg]);
        let ctx = with_workspace(dir.path(), &repo, "main", "", "");
        for script in ["echo un", "echo deux"] {
            let script = approved(&ctx, script);
            for root in [&repo, &linked] {
                let path = write_runner(root, "Setup", &script).await.unwrap();
                let common = std::fs::canonicalize(repo.join(".git")).unwrap();
                let real = std::fs::canonicalize(&path).unwrap();
                assert!(real.starts_with(&common), "{real:?}");
                assert_eq!(
                    std::fs::read_to_string(&path).unwrap(),
                    runner_text(script.text(), "Setup", cfg!(windows))
                );
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                    assert_eq!(mode & 0o777, 0o755);
                }
                let files: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().collect();
                assert_eq!(files.len(), 1, "{files:?}");
            }
        }
        assert_eq!(std::fs::read_dir(&linked).unwrap().count(), 1, ".git seul");
    }
}
