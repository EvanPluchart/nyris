//! « Ajouter un dossier… » et « Réanalyser le dossier » (J3d, spec §5.11) : les dépôts git d'un
//! dossier, ajoutés comme projets séparés ou rangés dans un groupe adossé au dossier. Le démon
//! parcourt et écrit ; la barre se relit sur `ProjectsChanged`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, Context, PathPromptOptions, WeakEntity, Window, div, prelude::*, px};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};

use super::trust::{enter_presses_the_button, first_focus};
use super::{add, call, op_error_text, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Chemins listés par le dialogue ; les autres sont comptés.
const LISTED: usize = 10;

fn failed(message: String, cx: &mut App) {
    show_toast(Notification::error(message).title("Dossier non ajouté"), cx);
}

/// « Ajouter un dossier… » : un dossier choisi, parcouru à blanc. Son seul dépôt est lui-même :
/// ajout ordinaire ; aucun dépôt : un toast propose de l'ajouter comme dossier ; sinon le dialogue
/// « Ajouter <dossier> ».
pub(crate) fn add_folder(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Ajouter".into()),
    });
    cx.spawn_in(window, async move |shell, cx| {
        let root = match picked.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                cx.update(|_, cx| failed(e.to_string(), cx)).ok();
                None
            }
            _ => None,
        };
        let Some(root) = root else {
            return;
        };
        let preview = {
            let req = v1::ScanFolder {
                path: root.to_string_lossy().into_owned(),
                dry_run: true,
                ..Default::default()
            };
            let conn = conn.clone();
            call(cx, async move { conn.scan_folder(req).await }).await
        };
        match preview {
            Err(e) => {
                cx.update(|_, cx| failed(op_error_text("scan", &e), cx))
                    .ok();
            }
            Ok(found) if found.repos.is_empty() => {
                cx.update(|_, cx| no_repo(shell, conn, root, cx)).ok();
            }
            Ok(found) if found.repos.len() == 1 && Path::new(&found.repos[0]) == root => {
                add::add_path(shell, conn, root, false, cx).await;
            }
            Ok(found) => {
                cx.update(|window, cx| confirm(conn, root, found, window, cx))
                    .ok();
            }
        }
    })
    .detach();
}

/// « Aucun dépôt git trouvé », avec « Ajouter comme dossier ».
fn no_repo(shell: WeakEntity<Shell>, conn: Arc<Connection>, root: PathBuf, cx: &mut App) {
    struct NoRepo;
    let toast = Notification::warning("Aucun dépôt git trouvé")
        .id::<NoRepo>()
        .action(move |_, _, cx| {
            let (shell, conn, root) = (shell.clone(), conn.clone(), root.clone());
            let note = cx.entity().downgrade();
            Button::new("scan-folder-as-folder")
                .label("Ajouter comme dossier")
                .debug_selector(|| "scan-folder-as-folder".into())
                .on_click(move |_, window, cx| {
                    let (shell, conn, root) = (shell.clone(), conn.clone(), root.clone());
                    window
                        .spawn(cx, async move |cx| {
                            add::add_path(shell, conn, root, true, cx).await
                        })
                        .detach();
                    note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                })
        });
    show_toast(toast, cx);
}

/// Dialogue « Ajouter <dossier> » : « Projets séparés », « Groupe adossé au dossier » (focalisé :
/// Entrée le presse) ou « Annuler » (Échap).
fn confirm(
    conn: Arc<Connection>,
    root: PathBuf,
    found: v1::FolderScan,
    window: &mut Window,
    cx: &mut App,
) {
    let name = root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let lines = summary_text(&root, &found);
    let path = root.to_string_lossy().into_owned();
    let run = Arc::new(move |as_group: bool, window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        let req = v1::ScanFolder {
            path: path.clone(),
            as_group,
            ..Default::default()
        };
        scan(conn.clone(), req, cx);
    });
    let grouped = cx.focus_handle();
    let focus = first_focus(&grouped);
    window.open_dialog(cx, move |dialog, window, cx| {
        focus(window, cx);
        let (separate, group) = (run.clone(), run.clone());
        dialog
            .title(format!("Ajouter {name}"))
            .keyboard(true)
            .w(px(480.))
            .child(
                v_flex()
                    .gap_1()
                    .debug_selector(|| "scan-folder-summary".into())
                    .children(lines.iter().map(|l| div().text_sm().child(l.clone()))),
            )
            .on_ok(enter_presses_the_button)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("scan-folder-cancel")
                            .label("Annuler")
                            .debug_selector(|| "scan-folder-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("scan-folder-separate")
                            .label("Projets séparés")
                            .debug_selector(|| "scan-folder-separate".into())
                            .on_click(move |_, window, cx| separate(false, window, cx)),
                    )
                    .child(
                        Button::new("scan-folder-group")
                            .label("Groupe adossé au dossier")
                            .primary()
                            .track_focus(&grouped)
                            .debug_selector(|| "scan-folder-group".into())
                            .on_click(move |_, window, cx| group(true, window, cx)),
                    ),
            )
    });
}

/// Lignes du dialogue : le compte, les 10 premiers chemins relatifs à `root`, « et N autres », la
/// limite atteinte, le parcours arrêté à temps.
fn summary_text(root: &Path, found: &v1::FolderScan) -> Vec<String> {
    let n = found.repos.len();
    let head = match n {
        1 => "1 dépôt trouvé".to_owned(),
        n => format!("{n} dépôts trouvés"),
    };
    let listed = found.repos.iter().take(LISTED).map(|r| {
        let path = Path::new(r);
        path.strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
    });
    let more = match n.saturating_sub(LISTED) {
        0 => None,
        1 => Some("et 1 autre".to_owned()),
        m => Some(format!("et {m} autres")),
    };
    let limit = found
        .truncated
        .then(|| "Limite de 100 dépôts atteinte".to_owned());
    let late = found
        .timed_out
        .then(|| "Parcours interrompu après 10 s".to_owned());
    std::iter::once(head)
        .chain(listed)
        .chain(more)
        .chain(limit)
        .chain(late)
        .collect()
}

/// Ajout des dépôts de `req.path` (`as_group` : dans le groupe adossé au dossier ; `group_id` : la
/// réanalyse de ce groupe), puis un toast : le nombre de projets ajoutés et les refus.
pub(crate) fn scan(conn: Arc<Connection>, req: v1::ScanFolder, cx: &mut App) {
    let failed = match req.group_id.is_empty() {
        true => "Dossier non ajouté",
        false => "Dossier non réanalysé",
    };
    let task = call(cx, async move { conn.scan_folder(req).await });
    cx.spawn(async move |cx| {
        let toast = match task.await {
            Ok(done) => {
                let (title, warnings) = done_text(&done);
                if warnings.is_empty() {
                    Notification::info(title)
                } else {
                    Notification::warning(warnings.join("\n")).title(title)
                }
            }
            Err(e) => Notification::error(op_error_text("scan", &e)).title(failed),
        };
        cx.update(|cx| show_toast(toast, cx))
    })
    .detach();
}

/// « N projets ajoutés », et chaque refus « <chemin> : <raison> » (`<chemin>\t<code>` du démon).
fn done_text(done: &v1::FolderScan) -> (String, Vec<String>) {
    let title = match done.added.len() {
        0 => "Aucun projet ajouté".to_owned(),
        1 => "1 projet ajouté".to_owned(),
        n => format!("{n} projets ajoutés"),
    };
    let warnings = done
        .warnings
        .iter()
        .map(|w| match w.split_once('\t') {
            Some((path, code)) => {
                let refusal = ClientError::Daemon(v1::Error {
                    code: code.into(),
                    message: String::new(),
                });
                format!("{path} : {}", op_error_text("scan", &refusal))
            }
            None => w.clone(),
        })
        .collect();
    (title, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_text() {
        let root = Path::new("/r/travail");
        let found = v1::FolderScan {
            repos: (0..12).map(|i| format!("/r/travail/x/r{i:02}")).collect(),
            truncated: true,
            timed_out: true,
            ..Default::default()
        };
        let lines = super::summary_text(root, &found);
        assert_eq!(lines[0], "12 dépôts trouvés");
        assert_eq!(lines.len(), 1 + 10 + 3);
        assert_eq!(lines[1], Path::new("x/r00").display().to_string());
        assert_eq!(lines[10], Path::new("x/r09").display().to_string());
        assert_eq!(lines[11], "et 2 autres");
        assert_eq!(lines[12], "Limite de 100 dépôts atteinte");
        assert_eq!(lines[13], "Parcours interrompu après 10 s");
        let one = v1::FolderScan {
            repos: vec!["/r/travail/a".into()],
            ..Default::default()
        };
        assert_eq!(super::summary_text(root, &one), ["1 dépôt trouvé", "a"]);
    }

    /// Refus du démon en français, sans « : » pendant (le message ne vient pas).
    #[test]
    fn done_text_counts_and_translates_refusals() {
        let done = v1::FolderScan {
            added: vec!["/r/a".into(), "/r/b".into()],
            warnings: vec![
                "x/c\tgit_failed".into(),
                "d\tdubious_ownership".into(),
                "e\tnot_a_git_repository".into(),
            ],
            ..Default::default()
        };
        let (title, warnings) = done_text(&done);
        assert_eq!(title, "2 projets ajoutés");
        assert_eq!(
            warnings,
            [
                "x/c : git a échoué",
                "d : Git refuse ce dépôt (propriétaire différent)",
                "e : Ce dossier n'est pas un dépôt git",
            ]
        );
        let none = v1::FolderScan::default();
        assert_eq!(done_text(&none).0, "Aucun projet ajouté");
        let bad = ClientError::Daemon(v1::Error {
            code: "invalid_argument".into(),
            message: "\"x\" is not an absolute path".into(),
        });
        assert_eq!(op_error_text("scan", &bad), "Chemin de dossier invalide");
    }
}

/// Sur un vrai démon, par la coquille (commande, sélecteur de dossier simulé, dialogue).
#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::{Entity, Modifiers, TestAppContext};

    use super::*;
    use crate::commands::AddFolder;
    use crate::sidebar::model::ProjectsStatus;
    use crate::test_support::{Harness, git_repo, init, open_shell, wait};

    /// Coquille branchée au démon du test, barre prête, premier panneau focalisé.
    fn ready(cx: &mut TestAppContext) -> Option<(Harness<'_>, Entity<Shell>)> {
        let (daemon, conn) = init(cx)?;
        let (mut h, shell) = open_shell(cx, daemon, conn);
        wait(&mut h, "barre prête, connectée", |h| {
            shell.read_with(h.cx, |s, cx| {
                s.connection(cx).is_some() && s.projects.read(cx).status() == ProjectsStatus::Ready
            })
        });
        wait(&mut h, "premier panneau", |h| h.panes().len() == 1);
        let first = h.panes()[0].clone();
        wait(&mut h, "premier panneau focalisé", |h| h.focused(&first));
        Some((h, shell))
    }

    fn painted(h: &mut Harness, key: &str) -> bool {
        h.cx.debug_bounds(format!("sidebar-row-{key}").leak())
            .is_some()
    }

    /// « Ajouter un dossier… », deux dépôts dessous : le dialogue les compte ; « Groupe adossé au
    /// dossier » → l'en-tête du groupe peint, ses deux projets dessous.
    #[gpui::test]
    fn add_folder_end_to_end(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("travail");
        for rel in ["a", "b"] {
            std::fs::create_dir_all(root.join(rel)).unwrap();
            git_repo(&root.join(rel));
        }
        let Some((mut h, shell)) = ready(cx) else {
            return;
        };
        h.cx.dispatch_action(AddFolder);
        wait(&mut h, "sélecteur ouvert", |h| h.cx.did_prompt_for_paths());
        let picked = root.clone();
        h.cx.simulate_path_prompt_response(move |o| {
            assert!(o.directories && !o.files && !o.multiple, "{o:?}");
            Some(vec![picked])
        });
        wait(&mut h, "dialogue « Ajouter travail »", |h| {
            h.cx.debug_bounds("scan-folder-group").is_some()
        });
        assert!(h.cx.debug_bounds("scan-folder-summary").is_some());
        let b = h.cx.debug_bounds("scan-folder-group").unwrap();
        h.cx.simulate_click(b.center(), Modifiers::none());
        let grouped = |h: &mut Harness| {
            shell.read_with(h.cx, |s, cx| {
                let snap = s.projects.read(cx).snapshot()?;
                let g = snap.groups.iter().find(|g| g.name == "travail")?;
                let projects: Vec<String> = snap
                    .projects
                    .iter()
                    .filter(|p| p.group_id == g.id)
                    .map(|p| p.id.clone())
                    .collect();
                Some((g.id.clone(), g.created_from.clone(), projects))
            })
        };
        wait(&mut h, "groupe et ses deux projets peints", |h| {
            grouped(h).is_some_and(|(g, _, projects)| {
                projects.len() == 2
                    && painted(h, &format!("group:{g}"))
                    && projects.iter().all(|p| painted(h, &format!("project:{p}")))
            })
        });
        let (_, from, _) = grouped(&mut h).unwrap();
        assert_eq!(from, "folder-scan");
        assert!(!h.cx.update(|window, cx| window.has_active_dialog(cx)));
    }
}
