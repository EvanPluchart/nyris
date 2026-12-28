//! Onglets par défaut (`defaultTabs`) d'un nouveau worktree : un terminal par entrée, dans l'ordre,
//! et sa commande, une fois le shell prêt, si le contenu du fichier est approuvé.
//!
//! Règles d'Orca (MIT, commit `aa011193`,
//! `src/renderer/src/lib/workspace/activation/initial-surface/worktree-default-terminal-tabs.ts`), code écrit
//! pour Nyris : le marqueur de shell prêt d'Orca est remplacé par le premier repère OSC 133 A de
//! l'intégration au shell, avec une échéance (spec J4 §5.13).

use std::sync::Arc;
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::broadcast::{self, error::RecvError};

use super::Projects;
use super::config::Tab;
use super::operations::OpCtx;
use crate::agents::launch::SetupHold;
use crate::db::WorkspaceRow;

/// Attente de l'invite avant d'écrire la commande quand même (shell sans intégration).
pub(crate) const READY_TIMEOUT: Duration = Duration::from_secs(2);
/// Onglets par défaut ouverts au plus par worktree (Orca n'en fixe pas) : un fichier du dépôt, même
/// non approuvé, ne remplit pas le plafond de terminaux du démon. Les suivants sont ignorés
/// (`default_tabs_capped`) ; l'empreinte couvre toujours tout le fichier.
pub(crate) const MAX_DEFAULT_TABS: usize = 10;

/// Ouvre un terminal d'arrière-plan de l'espace par onglet, l'un après l'autre (ordre de la barre),
/// titre et couleur en indices. `approved` : chaque commande part dans le sien, telle qu'approuvée,
/// une fois le shell prêt ; sinon aucune. Au plus `MAX_DEFAULT_TABS` ; plafond de terminaux atteint
/// ou pty-host injoignable : les suivants ne sont pas tentés. `wait` (`wait-for-setup`, J6b) : chaque
/// commande attend aussi la réussite du setup de l'espace, et ne part pas s'il échoue. Rend les
/// avertissements (`default_tab_failed`, `default_tabs_not_run`, `default_tabs_capped`), chacun une fois.
pub(crate) async fn open(
    ctx: &OpCtx,
    ws: &WorkspaceRow,
    tabs: &[Tab],
    approved: bool,
    wait: SetupWait,
) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();
    if tabs.len() > MAX_DEFAULT_TABS {
        warnings.push("default_tabs_capped".into());
    }
    for tab in tabs.iter().take(MAX_DEFAULT_TABS) {
        // Abonné avant la création : la première invite n'est pas perdue.
        let events = ctx.terminals.events();
        let create = v1::TerminalCreate {
            workspace_id: ws.id.clone(),
            cwd: ws.path.clone(),
            background: true,
            tab_title: tab.title.clone().unwrap_or_default(),
            tab_color: tab.color.unwrap_or_default().into(),
            ..Default::default()
        };
        let id = match ctx.terminals.create(create).await {
            Ok(id) => id,
            Err(e) => {
                tracing::warn!(workspace = %ws.id, code = %e.code, "onglet par défaut : {}", e.message);
                warnings.push("default_tab_failed".into());
                // Les suivants échoueraient de même, chacun après la même attente.
                if ["limit", "pty_host_unavailable"].contains(&e.code.as_str()) {
                    break;
                }
                continue;
            }
        };
        let Some(command) = &tab.command else {
            continue;
        };
        if !approved {
            warnings.push("default_tabs_not_run".into());
            continue;
        }
        let bytes = typed(command);
        let terminals = ctx.terminals.clone();
        let setup = wait.hold(&ctx.projects, &ws.id);
        tokio::spawn(async move {
            if let Some(setup) = setup
                && !setup.await
            {
                tracing::info!(terminal = %id, "commande d'onglet non lancée : setup en échec");
                return;
            }
            // Le shell a pu afficher son invite pendant le setup.
            if !terminals.readiness(&id).is_some_and(|(ready, _)| ready) {
                wait_ready(events, &id, READY_TIMEOUT).await;
            }
            if let Err(e) = terminals.write_startup(&id, bytes.as_bytes()) {
                tracing::warn!(terminal = %id, code = %e.code, "commande d'onglet : {}", e.message);
            }
        });
    }
    warnings.sort();
    warnings.dedup();
    warnings
}

/// Octets tapés pour `command` : le texte approuvé (rogné, `config::parse`), chaque fin de ligne
/// envoyée comme Entrée, puis Entrée.
fn typed(command: &str) -> String {
    format!("{}\r", command.replace('\n', "\r"))
}

/// Attente du setup d'un nouvel espace avant ses commandes (`wait-for-setup`, J6b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupWait {
    /// Aucune (`start-immediately`).
    No,
    /// L'issue du setup de l'espace (`setup_outcome`) : sans setup, rien n'attend.
    Outcome,
    /// Setup voulu mais pas lancé (confiance refusée, lancement en échec) : vaut un échec.
    NotStarted,
}

impl SetupWait {
    /// Ce que la commande attend ; `None` : rien.
    pub(crate) fn hold(self, projects: &Arc<Projects>, workspace_id: &str) -> Option<SetupHold> {
        match self {
            SetupWait::No => None,
            SetupWait::Outcome => Some(Box::pin(setup_outcome(
                projects.clone(),
                workspace_id.to_owned(),
            ))),
            SetupWait::NotStarted => Some(Box::pin(std::future::ready(false))),
        }
    }
}

/// Issue du setup de l'espace `workspace_id` pour `wait-for-setup` : vrai à `succeeded`, ou sans setup
/// (état vide) ; faux à l'échec, ou si l'espace disparaît ; attend tant qu'il est `running` (relu à
/// chaque `ProjectsChanged`).
pub(crate) async fn setup_outcome(projects: Arc<Projects>, workspace_id: String) -> bool {
    // Abonné avant la première lecture : aucune fin ne tombe entre les deux.
    let mut events = projects.events();
    loop {
        let state = projects.db().workspace(&workspace_id);
        match state.ok().flatten().map(|w| w.setup_state).as_deref() {
            Some("" | "succeeded") => return true,
            Some("running") => {}
            _ => return false,
        }
        if let Err(RecvError::Closed) = events.recv().await {
            return false;
        }
    }
}

/// Rend à la première invite (OSC 133 A) du terminal `id` (vrai), ou à l'échéance (faux).
pub(crate) async fn wait_ready(
    mut events: broadcast::Receiver<v1::Event>,
    id: &str,
    timeout: Duration,
) -> bool {
    let prompt = async {
        loop {
            match events.recv().await {
                Ok(v1::Event {
                    kind: Some(v1::event::Kind::TerminalCommand(c)),
                }) if c.terminal_id == id && c.phase() == v1::CommandPhase::Prompt => return true,
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return false,
            }
        }
    };
    tokio::time::timeout(timeout, prompt).await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;

    fn command(id: &str, phase: v1::CommandPhase) -> v1::Event {
        v1::Event {
            kind: Some(v1::event::Kind::TerminalCommand(v1::TerminalCommand {
                terminal_id: id.into(),
                phase: phase.into(),
                exit_code: None,
            })),
        }
    }

    /// Commande sur plusieurs lignes : les octets du texte approuvé, chaque `\n` envoyé comme `\r`.
    #[test]
    fn multi_line_command_typed_as_approved() {
        let yaml = "defaultTabs:\n  - title: Dev\n    command: |\n      make\n      make test\n";
        let c = crate::projects::config::parse("orca.yaml", yaml).unwrap();
        let content = crate::projects::trust::setup_content(None, &c.default_tabs);
        let command = c.default_tabs[0].command.as_deref().unwrap();
        assert_eq!(typed(command), "make\rmake test\r");
        let sent = typed(command).replace('\r', "\n");
        assert_eq!(
            content,
            format!("# defaultTabs[1] Dev\n{}", sent.trim_end())
        );
    }

    /// Pty-host injoignable : la première création échoue (`pty_host_unavailable`, au bout de son
    /// attente) et la boucle s'arrête, au lieu d'attendre autant pour chaque onglet.
    #[tokio::test(start_paused = true)]
    async fn unavailable_host_stops_the_loop() {
        let dir = tempfile::tempdir().unwrap();
        let projects = crate::projects::create::tests::project(dir.path(), "git", dir.path());
        let ws = WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: dir.path().display().to_string(),
            kind: "worktree".into(),
            ..Default::default()
        };
        projects.db().workspace_upsert(&ws).unwrap();
        let terminals =
            crate::terminals::tests::persisted_in(projects.db.clone(), dir.path().join("t"));
        let (terminals, _host) = terminals;
        let ctx = OpCtx {
            projects,
            terminals: std::sync::Arc::new(terminals),
            writes: Default::default(),
            settings: dir.path().join("settings.json"),
            agents: None,
        };
        let tab = Tab {
            title: Some("A".into()),
            ..Tab::default()
        };
        let start = Instant::now();
        let warnings = open(
            &ctx,
            &ws,
            &[tab.clone(), tab.clone(), tab],
            false,
            SetupWait::No,
        )
        .await;
        assert_eq!(warnings, ["default_tab_failed"]);
        // Une attente du pty-host (5 s), pas trois.
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }

    /// L'invite d'un autre terminal, ou une autre phase du sien, ne suffit pas ; la sienne, si.
    #[tokio::test(start_paused = true)]
    async fn ready_on_prompt() {
        let (tx, rx) = broadcast::channel(16);
        let start = Instant::now();
        let waiting = tokio::spawn(async move { wait_ready(rx, "t", READY_TIMEOUT).await });
        tx.send(command("autre", v1::CommandPhase::Prompt)).unwrap();
        tx.send(command("t", v1::CommandPhase::Running)).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!waiting.is_finished(), "rendu sans son invite");
        tx.send(command("t", v1::CommandPhase::Prompt)).unwrap();
        waiting.await.unwrap();
        assert!(start.elapsed() < READY_TIMEOUT, "{:?}", start.elapsed());
    }

    /// Aucune invite : rend à l'échéance, pas avant.
    #[tokio::test(start_paused = true)]
    async fn ready_after_timeout() {
        // Émetteur gardé : un canal fermé rendrait tout de suite.
        let (_tx, rx) = broadcast::channel::<v1::Event>(16);
        let start = Instant::now();
        wait_ready(rx, "t", READY_TIMEOUT).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed >= READY_TIMEOUT && elapsed < READY_TIMEOUT + Duration::from_millis(10),
            "{elapsed:?}"
        );
    }
}
