//! Reprise d'une session d'agent après la restauration d'un terminal (J6b, spec §5.7) : la commande de
//! reprise, validée et citée pour le shell du terminal, écrite à la première invite du shell neuf ; le
//! garde-fou des 10 s ; les bandeaux du terminal (`TerminalInfo.banner`).
//!
//! Règle reprise d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/shared/agent-launch/startup/agent-resume-argv.ts` (on rejoue le modèle et l'effort, jamais le mode de
//! permission rapporté par les hooks) ; les arguments eux-mêmes viennent du catalogue
//! (`nyris_runtime::agents::resume_argv`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nyris_protocol::v1;
use nyris_runtime::agents::{ResumeSpec, find, resume_argv};
use nyris_runtime::quote::quote_word;
use tokio::sync::broadcast::{self, error::RecvError};

use super::Agents;
use crate::db::SessionRow;
use crate::projects::default_tabs::wait_ready;
use crate::projects::err;

/// Garde-fou : une reprise dont le shell revient à l'invite avant ce délai a échoué (spec §5.7).
const GUARD: Duration = Duration::from_secs(10);
/// Attente de la première invite d'un shell restauré ; passé ce délai (shell sans intégration), la
/// commande est écrite quand même, sans garde-fou.
const READY_WAIT: Duration = Duration::from_secs(10);
/// Seul mode de permission rejoué : « Modifications acceptées » choisi au lancement. `default` n'est pas
/// accepté par `--permission-mode`, l'accès complet n'est jamais rejoué.
const REPLAYED_PERMISSION: &str = "acceptEdits";
/// Mode de permission de l'accès complet (`Permission::FULL_ACCESS`).
const FULL_ACCESS: &str = "bypassPermissions";

/// Ce que la reprise d'une session écrit au shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Ligne écrite au shell (sans l'Entrée).
    Run(String),
    /// Reprise refusée, pour cette raison.
    Refused(String),
    /// Agent sans reprise.
    Nothing,
}

/// Famille du shell qui tourne dans le terminal : sa citation et son enchaînement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shell {
    /// sh, bash, zsh, dash, ksh, et fish (3.0 et plus : `&&`) : apostrophes (règle de J2c1).
    Posix,
    /// PowerShell 7 (`pwsh`) : guillemets doubles sans `$` ni `` ` ``, commande lancée par `&`.
    Pwsh,
    /// Windows PowerShell 5 (`powershell`) : comme `Pwsh`, sans `&&` (une commande seule, sans `cd`).
    Powershell5,
    /// Tout autre shell (cmd, nu…) : aucune écriture.
    Other,
}

impl Shell {
    /// Shell du terminal : le nom lu au premier plan (`foreground`) s'il est connu ; sinon (Windows :
    /// aucune inspection) le programme lancé par le démon dans ce PTY (`launched`), à défaut le shell
    /// par défaut des réglages ; hors Windows, POSIX.
    pub(crate) fn pick(foreground: Option<&str>, launched: Option<&str>, windows: bool) -> Shell {
        let name = match (foreground, windows) {
            (Some(name), _) => name.to_owned(),
            (None, false) => return Shell::Posix,
            (None, true) => match launched {
                Some(name) => name.to_owned(),
                None => match crate::terminals::shell::default_shell().first() {
                    Some(first) => first.rsplit(['/', '\\']).next().unwrap_or(first).to_owned(),
                    None => return Shell::Other,
                },
            },
        };
        let name = name.trim_start_matches('-').to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        match name {
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "mksh" | "fish" => Shell::Posix,
            "pwsh" => Shell::Pwsh,
            "powershell" => Shell::Powershell5,
            _ => Shell::Other,
        }
    }

    pub(crate) fn quote(self, word: &str) -> Option<String> {
        match self {
            Shell::Posix => quote_word(word, false),
            Shell::Pwsh | Shell::Powershell5 => quote_word(word, true),
            Shell::Other => None,
        }
    }

    /// PowerShell : une commande se lance par `& `.
    pub(crate) fn call_prefix(self) -> &'static str {
        match self {
            Shell::Pwsh | Shell::Powershell5 => "& ",
            _ => "",
        }
    }
}

pub(crate) fn banner(kind: v1::BannerKind, text: String) -> v1::AgentBanner {
    v1::AgentBanner {
        kind: kind as i32,
        text,
    }
}

fn refused(reason: &str) -> (Plan, Option<v1::AgentBanner>) {
    let text = format!("Session non reprise : {reason}");
    (
        Plan::Refused(reason.to_owned()),
        Some(banner(v1::BannerKind::NotResumed, text)),
    )
}

/// Identifiant de session à la forme canonique d'un UUID (36 caractères, tirets).
fn is_uuid(s: &str) -> bool {
    s.len() == 36 && uuid::Uuid::try_parse(s).is_ok()
}

/// Modèle sûr à écrire : 1 à 128 caractères de `A-Za-z0-9._:/@[]-`, sans `-` en tête (il serait lu
/// comme une option).
pub(crate) fn safe_model(m: &str) -> bool {
    (1..=128).contains(&m.len())
        && !m.starts_with('-')
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:/@[]-".contains(c))
}

/// Effort sûr : 1 à 32 lettres ou chiffres ASCII (`low`, `high`, `xhigh`…).
pub(crate) fn safe_effort(e: &str) -> bool {
    (1..=32).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `path` absolu, sans caractère de contrôle, résolu (liens, `..`) ; `None` s'il n'existe pas.
fn resolved(path: &str) -> Option<PathBuf> {
    if path.chars().any(char::is_control) || !Path::new(path).is_absolute() {
        return None;
    }
    dunce::canonicalize(path).ok()
}

/// Plan de reprise de la session `row` dans un terminal dont le shell est `shell`, au dossier
/// `current_cwd`, de l'espace `workspace_root` et de son dépôt `repo_root` (aucun des deux : terminal
/// hors espace, seule l'existence du dossier compte). `command` : surcharge `agents.<id>.command`. Rend
/// aussi le bandeau à montrer (refus, accès complet non rejoué).
///
/// Validation : identifiant UUID, dossier existant sous l'espace ou son dépôt ; modèle et effort de la
/// ligne gardés seulement s'ils sont des mots sûrs ; permission rejouée seulement si c'est
/// « Modifications acceptées » choisi au lancement. Chaque mot est cité pour le shell ; `cd -- '<dossier>'
/// && ` seulement si le dossier diffère.
pub(crate) fn plan(
    row: &SessionRow,
    current_cwd: &str,
    workspace_root: Option<&Path>,
    repo_root: Option<&Path>,
    shell: Shell,
    command: Option<&[String]>,
) -> (Plan, Option<v1::AgentBanner>) {
    let Some(def) = find(&row.agent) else {
        return (Plan::Nothing, None);
    };
    let probe = ResumeSpec {
        command,
        session_id: "",
        model: None,
        effort: None,
        permission: None,
    };
    if resume_argv(def, &probe).is_none() {
        return (Plan::Nothing, None);
    }
    if !is_uuid(&row.session_id) {
        return refused("identifiant invalide");
    }
    let Some(dir) = resolved(&row.cwd).filter(|d| d.is_dir()) else {
        return refused("dossier introuvable");
    };
    let roots: Vec<PathBuf> = [workspace_root, repo_root]
        .into_iter()
        .flatten()
        .filter_map(|r| dunce::canonicalize(r).ok())
        .collect();
    let bounded = workspace_root.is_some() || repo_root.is_some();
    if bounded && !roots.iter().any(|r| dir.starts_with(r)) {
        return refused("dossier introuvable");
    }
    if shell == Shell::Other {
        return refused("shell non pris en charge");
    }
    let model = row.model.as_deref().filter(|m| {
        let ok = safe_model(m);
        if !ok {
            tracing::warn!(
                session = row.id,
                "reprise : modèle rangé ignoré (mot non sûr)"
            );
        }
        ok
    });
    let effort = row.effort.as_deref().filter(|e| {
        let ok = safe_effort(e);
        if !ok {
            tracing::warn!(
                session = row.id,
                "reprise : effort rangé ignoré (mot non sûr)"
            );
        }
        ok
    });
    let mut note = None;
    let permission = match row.permission_mode.as_deref() {
        Some(REPLAYED_PERMISSION) => Some(REPLAYED_PERMISSION),
        Some(FULL_ACCESS) => {
            note = Some(banner(
                v1::BannerKind::FullAccessNotReplayed,
                "Relancé en mode par défaut : accès complet non rejoué".into(),
            ));
            None
        }
        _ => None,
    };
    let spec = ResumeSpec {
        command,
        session_id: &row.session_id,
        model,
        effort,
        permission,
    };
    let Some(argv) = resume_argv(def, &spec) else {
        return (Plan::Nothing, None);
    };
    let Some(words) = argv
        .iter()
        .map(|w| shell.quote(w))
        .collect::<Option<Vec<String>>>()
    else {
        return refused("commande impossible à citer");
    };
    let mut line = String::new();
    if resolved(current_cwd).as_deref() != Some(dir.as_path()) {
        // Windows PowerShell 5 n'a pas `&&`.
        if shell == Shell::Powershell5 {
            return refused("shell non pris en charge");
        }
        let Some(cd) = dir.to_str().and_then(|d| shell.quote(d)) else {
            return refused("dossier impossible à citer");
        };
        line.push_str(&format!("cd -- {cd} && "));
    }
    line.push_str(shell.call_prefix());
    line.push_str(&words.join(" "));
    (Plan::Run(line), note)
}

impl Agents {
    /// Bandeau du terminal `id` (`TerminalInfo.banner`).
    pub(crate) fn banner_of(&self, id: &str) -> Option<v1::AgentBanner> {
        let banners = self.banners.lock().unwrap_or_else(|e| e.into_inner());
        banners.get(id).cloned()
    }

    /// Pose (ou efface) le bandeau de `id` ; un changement est publié (`AgentChanged`).
    pub(crate) fn set_banner(&self, id: &str, banner: Option<v1::AgentBanner>) {
        let changed = {
            let mut banners = self.banners.lock().unwrap_or_else(|e| e.into_inner());
            match banner {
                Some(b) => banners.insert(id.to_owned(), b.clone()) != Some(b),
                None => banners.remove(id).is_some(),
            }
        };
        if changed {
            self.mark_changed(id);
        }
    }

    /// « Fermer » (`AgentBannerDismiss`) : le bandeau de `id` effacé pour tous ; `not_found` pour un
    /// terminal inconnu.
    pub(crate) fn dismiss_banner(&self, id: &str) -> Result<(), v1::Error> {
        if !self.terminals.knows(id) {
            return Err(err("not_found", format!("terminal {id} inconnu")));
        }
        self.set_banner(id, None);
        Ok(())
    }

    /// Marque de reprise de l'état de `id` (`AgentState.resumed_at`) ; 0 l'efface.
    fn mark_resumed(&self, id: &str, at: i64) {
        let changed = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            let tracker = trackers.entry(id.to_owned()).or_default();
            let changed = tracker.set_resumed(at, crate::db::now_ms());
            if tracker.idle() {
                trackers.remove(id);
            }
            changed
        };
        if changed {
            self.mark_changed(id);
        }
    }

    /// Écriture d'une commande (reprise, lancement) au shell de `id` : `None` si une autre y est déjà en
    /// cours. Jamais deux écritures à la fois dans un terminal ; la garde rend la place à sa destruction.
    pub(crate) fn try_writing(self: &Arc<Self>, id: &str) -> Option<Writing> {
        let mut writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        writing.insert(id.to_owned()).then(|| Writing {
            agents: self.clone(),
            id: id.to_owned(),
        })
    }

    /// Shell neuf d'un terminal restauré dont le PTY a été perdu (signal `Reborn`, jamais pour un démon
    /// redémarré seul qui retrouve son pty-host) : sa session restée ouverte est reprise à la première
    /// invite, sous la barrière d'écriture, une seule fois ; garde-fou si la commande a été écrite à
    /// l'invite. Une reprise déjà en cours (« Réessayer ») : rien.
    pub(crate) async fn resume_restored(self: &Arc<Self>, id: &str) {
        if self.current_row(id).is_none() {
            return;
        }
        let Some(writing) = self.try_writing(id) else {
            return;
        };
        let events = self.terminals.events();
        let Some((ready, _)) = self.terminals.readiness(id) else {
            return;
        };
        let at_prompt = ready || wait_ready(events, id, READY_WAIT).await;
        let Ok(_entered) = self.writes.enter().await else {
            return;
        };
        let after = self.terminals.events();
        match self.resume_now(id, false).await {
            Ok(()) if at_prompt => self.guard(id, after, writing),
            Ok(()) => {
                tracing::info!(
                    terminal = id,
                    "reprise écrite sans invite : pas de garde-fou"
                );
                drop(writing);
                self.forget_unseen_resume(id, after);
            }
            Err(e) if e.code == "not_found" => {}
            Err(e) => tracing::info!(terminal = id, code = e.code, "reprise : {}", e.message),
        }
    }

    /// « Réessayer » (`AgentResume`, sous la barrière de la requête) : la reprise de la session ouverte de
    /// `id` refaite tout de suite si le shell est à l'invite (sinon `busy`), avec le même garde-fou. Une
    /// reprise déjà en cours (automatique, ou un autre « Réessayer ») : `busy`.
    pub(crate) async fn resume_request(self: &Arc<Self>, id: &str) -> Result<(), v1::Error> {
        let writing = self
            .try_writing(id)
            .ok_or_else(|| err("busy", "reprise déjà en cours"))?;
        if !self.terminals.knows(id) {
            return Err(err("not_found", format!("terminal {id} inconnu")));
        }
        if self.current_row(id).is_none() {
            return Err(err(
                "not_found",
                format!("aucune session ouverte dans {id}"),
            ));
        }
        if !matches!(self.terminals.probe(id).await, Ok(v1::ProbeState::Idle)) {
            return Err(err(
                "busy",
                "un programme tourne dans le terminal : réessayez à l'invite",
            ));
        }
        let guard = self.terminals.events();
        self.resume_now(id, true).await?;
        self.guard(id, guard, writing);
        Ok(())
    }

    /// Plan de la session ouverte de `id` et, s'il y a une commande, son écriture au shell, la reprise
    /// rangée (`resumed_at`, `resume_count`) et marquée sur l'état. Refus : bandeau, `resume_invalid`.
    /// L'appelant tient la barrière d'écriture.
    async fn resume_now(self: &Arc<Self>, id: &str, forced: bool) -> Result<(), v1::Error> {
        let unknown = || err("not_found", format!("terminal {id} inconnu"));
        // Terminaux avant la base (ordre des verrous).
        let (_, cwd) = self.terminals.readiness(id).ok_or_else(unknown)?;
        let workspace = self.terminals.workspace_of(id);
        let (shell, program, _) = self.shell_now(id).await;
        // Jamais collée à une saisie de l'utilisateur, ni tapée dans un programme : « Réessayer ».
        let held = match (program, self.terminals.typed_since_prompt(id)) {
            _ if forced => None,
            (true, _) => Some("Programme au premier plan : session non reprise"),
            (false, true) => Some("Saisie en cours : session non reprise"),
            (false, false) => None,
        };
        if let Some(text) = held {
            self.set_banner(id, Some(banner(v1::BannerKind::ResumeFailed, text.into())));
            return Err(err("busy", text));
        }
        let agents = self.clone();
        let settings = tokio::task::spawn_blocking(move || agents.settings())
            .await
            .map_err(|e| err("io", e.to_string()))?;
        let (row, workspace_root, repo_root) = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let db_err = |e: rusqlite::Error| err("db", e.to_string());
            let row = db
                .session_current(id)
                .map_err(db_err)?
                .ok_or_else(|| err("not_found", format!("aucune session ouverte dans {id}")))?;
            let ws = match &workspace {
                Some(ws) => db.workspace(ws).map_err(db_err)?,
                None => None,
            };
            let repo = match ws.as_ref().and_then(|w| w.checkout_id.clone()) {
                Some(checkout) => db
                    .checkouts()
                    .map_err(db_err)?
                    .into_iter()
                    .find(|c| c.id == checkout)
                    .map(|c| PathBuf::from(c.path)),
                None => None,
            };
            (row, ws.map(|w| PathBuf::from(w.path)), repo)
        };
        let command = settings.commands.get(&row.agent).map(Vec::as_slice);
        let (plan, note) = plan(
            &row,
            &cwd,
            workspace_root.as_deref(),
            repo_root.as_deref(),
            shell,
            command,
        );
        match plan {
            Plan::Run(line) => {
                self.terminals
                    .write_startup(id, format!("{line}\r").as_bytes())?;
                let now = crate::db::now_ms();
                let stored = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    db.session_resumed(&row.id, now)
                };
                if let Err(e) = stored {
                    tracing::warn!(error = %e, terminal = id, "base : reprise de session");
                }
                tracing::info!(terminal = id, agent = row.agent, "session reprise");
                self.mark_resumed(id, now);
                self.set_banner(id, note);
                Ok(())
            }
            Plan::Refused(reason) => {
                self.set_banner(id, note);
                Err(err("resume_invalid", reason))
            }
            Plan::Nothing => Err(err("resume_invalid", "agent sans reprise")),
        }
    }

    /// Shell du terminal `id` (`Shell::pick` : nom lu au premier plan, sinon le programme lancé par le
    /// démon), si un programme autre que le shell est au premier plan, et si le premier plan a pu être
    /// inspecté (jamais sous Windows).
    pub(crate) async fn shell_now(&self, id: &str) -> (Shell, bool, bool) {
        let shell_pid = self.terminals.shell_of(id).map(|(pid, _)| pid);
        let launched = self.terminals.launched_shell(id);
        let windows = cfg!(windows);
        let by_launch = Shell::pick(launched.as_deref(), launched.as_deref(), windows);
        match self.terminals.foreground_name(id).await {
            Some((pid, name)) if Some(pid) == shell_pid => {
                (Shell::pick(Some(&name), None, windows), false, true)
            }
            Some(_) => (by_launch, true, true),
            None => (
                Shell::pick(None, launched.as_deref(), windows),
                false,
                false,
            ),
        }
    }

    /// Attend le retour du shell de `id` à l'invite : OSC 133 A, shell au premier plan, sonde `IDLE` (un
    /// repère forgé par l'agent ne compte pas). Faux si le terminal sort ou si le canal ferme.
    async fn back_at_prompt(&self, events: &mut broadcast::Receiver<v1::Event>, id: &str) -> bool {
        loop {
            match events.recv().await {
                Ok(v1::Event {
                    kind: Some(v1::event::Kind::TerminalCommand(c)),
                }) if c.terminal_id == id && c.phase() == v1::CommandPhase::Prompt => {
                    let shell = matches!(
                        self.foreground_lookup(id, Duration::ZERO).await,
                        Some((_, None))
                    );
                    if shell && matches!(self.terminals.probe(id).await, Ok(v1::ProbeState::Idle)) {
                        return true;
                    }
                }
                Ok(v1::Event {
                    kind: Some(v1::event::Kind::TerminalExited(e)),
                }) if e.terminal_id == id => return false,
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return false,
            }
        }
    }

    /// Garde-fou : si le shell de `id` revient à l'invite dans les 10 s, marque de reprise effacée et, si
    /// la session est encore ouverte (un `/exit` l'a close), bandeau « Reprise échouée » ; jamais de
    /// nouvelle tentative automatique. Passé les 10 s, la session est tenue pour vivre dans ce shell
    /// (`mark_live`). `events` : abonnement pris avant l'écriture de la commande ;
    /// `writing` : rendue à la fin du garde-fou.
    fn guard(
        self: &Arc<Self>,
        id: &str,
        mut events: broadcast::Receiver<v1::Event>,
        writing: Writing,
    ) {
        let (agents, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            let _writing = writing;
            let returned = agents.back_at_prompt(&mut events, &id);
            match tokio::time::timeout(GUARD, returned).await {
                Ok(true) => {
                    tracing::info!(terminal = id, "reprise échouée : invite revenue");
                    agents.mark_resumed(&id, 0);
                    if agents.current_row(&id).is_some() {
                        let text = "Reprise échouée".to_owned();
                        agents.set_banner(&id, Some(banner(v1::BannerKind::ResumeFailed, text)));
                    }
                }
                // L'agent repris tourne encore : sa session vit dans ce shell, même sans hooks, et le
                // retour à l'invite la clôturera.
                Err(_) => agents.mark_live(&id),
                Ok(false) => {}
            }
        });
    }

    /// Reprise écrite sans invite (pas de garde-fou) : une fois la commande lancée par le shell (OSC 133
    /// C), la première invite qui suit efface la marque de reprise, que l'agent se soit montré ou non ;
    /// un agent lancé ensuite à la main n'en hérite pas. Le shell sans intégration n'a ni l'un ni l'autre :
    /// la tâche finit avec le terminal.
    fn forget_unseen_resume(
        self: &Arc<Self>,
        id: &str,
        mut events: broadcast::Receiver<v1::Event>,
    ) {
        let (agents, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(v1::Event {
                        kind: Some(v1::event::Kind::TerminalCommand(c)),
                    }) if c.terminal_id == id && c.phase() == v1::CommandPhase::Running => {
                        // Commande lancée par le shell : la session reprise y vit désormais.
                        agents.mark_live(&id);
                        break;
                    }
                    Ok(v1::Event {
                        kind: Some(v1::event::Kind::TerminalExited(e)),
                    }) if e.terminal_id == id => return,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
            }
            if agents.back_at_prompt(&mut events, &id).await {
                agents.mark_resumed(&id, 0);
            }
        });
    }
}

/// Une écriture en cours au shell d'un terminal (`Agents::try_writing`).
pub(crate) struct Writing {
    agents: Arc<Agents>,
    id: String,
}

impl Drop for Writing {
    fn drop(&mut self) {
        let mut writing = self
            .agents
            .writing
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        writing.remove(&self.id);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const ID: &str = "3f2b8c1e-9d4a-4c7b-8e2f-1a2b3c4d5e6f";

    fn row(agent: &str, cwd: &Path) -> SessionRow {
        SessionRow {
            id: "r".into(),
            terminal_id: "t".into(),
            agent: agent.into(),
            session_id: ID.into(),
            cwd: cwd.to_str().unwrap().into(),
            state: "idle".into(),
            ..Default::default()
        }
    }

    fn dir() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = dunce::canonicalize(d.path()).unwrap();
        (d, p)
    }

    fn run(p: (Plan, Option<v1::AgentBanner>)) -> (String, Option<v1::AgentBanner>) {
        match p {
            (Plan::Run(line), b) => (line, b),
            other => panic!("Run attendu : {other:?}"),
        }
    }

    /// Modèle et effort de la ligne : `claude --model m --effort high --resume <id>`, sans `cd` au même
    /// dossier.
    #[test]
    fn plan_claude() {
        let (_d, cwd) = dir();
        let mut r = row("claude", &cwd);
        r.model = Some("m".into());
        r.effort = Some("high".into());
        let here = cwd.to_str().unwrap();
        let (line, banner) = run(plan(&r, here, Some(&cwd), None, Shell::Posix, None));
        assert_eq!(
            line,
            format!("claude --model m --effort high --resume {ID}")
        );
        assert_eq!(banner, None);
        // Mots non sûrs : ignorés, jamais écrits.
        r.model = Some("--dangerously-skip-permissions".into());
        r.effort = None;
        let (line, _) = run(plan(&r, here, Some(&cwd), None, Shell::Posix, None));
        assert_eq!(line, format!("claude --resume {ID}"), "option en tête");
        r.model = Some("m; rm -rf ~".into());
        r.effort = Some("high'".into());
        let (line, _) = run(plan(&r, here, Some(&cwd), None, Shell::Posix, None));
        assert_eq!(line, format!("claude --resume {ID}"));
    }

    /// Review Focus 5 : `default` (rapporté par les hooks, ou « Manual ») → aucun `--permission-mode` ;
    /// lancé en accès complet → aucun drapeau et bandeau ; en « Modifications acceptées » →
    /// `--permission-mode acceptEdits`.
    #[test]
    fn resume_never_replays_risky_permission() {
        let (_d, cwd) = dir();
        let here = cwd.to_str().unwrap();
        let mut r = row("claude", &cwd);
        for mode in ["default", "plan", "dontAsk"] {
            r.permission_mode = Some(mode.into());
            let (line, banner) = run(plan(&r, here, None, None, Shell::Posix, None));
            assert_eq!(line, format!("claude --resume {ID}"), "{mode}");
            assert_eq!(banner, None);
        }
        r.permission_mode = Some("bypassPermissions".into());
        let (line, banner) = run(plan(&r, here, None, None, Shell::Posix, None));
        assert_eq!(line, format!("claude --resume {ID}"));
        let banner = banner.expect("bandeau");
        assert_eq!(banner.kind, v1::BannerKind::FullAccessNotReplayed as i32);
        assert_eq!(
            banner.text,
            "Relancé en mode par défaut : accès complet non rejoué"
        );
        r.permission_mode = Some("acceptEdits".into());
        let (line, _) = run(plan(&r, here, None, None, Shell::Posix, None));
        assert_eq!(
            line,
            format!("claude --permission-mode acceptEdits --resume {ID}")
        );
    }

    /// Codex : `codex resume --no-daemon <id>` ; un agent sans reprise : rien.
    #[test]
    fn plan_codex_no_daemon() {
        let (_d, cwd) = dir();
        let here = cwd.to_str().unwrap();
        let (line, _) = run(plan(
            &row("codex", &cwd),
            here,
            None,
            None,
            Shell::Posix,
            None,
        ));
        assert_eq!(line, format!("codex resume --no-daemon {ID}"));
        // « Modifications acceptées » rejoué (`-s workspace-write`), jamais l'accès complet.
        let mut r = row("codex", &cwd);
        r.permission_mode = Some("acceptEdits".into());
        let (line, _) = run(plan(&r, here, None, None, Shell::Posix, None));
        assert_eq!(
            line,
            format!("codex resume --no-daemon -s workspace-write {ID}")
        );
        r.permission_mode = Some("bypassPermissions".into());
        let (line, banner) = run(plan(&r, here, None, None, Shell::Posix, None));
        assert_eq!(line, format!("codex resume --no-daemon {ID}"));
        assert!(banner.is_some());
        // Windows PowerShell 5 : la commande seule, par `&` ; un `cd` (qui demande `&&`) refusé.
        let (line, _) = run(plan(
            &row("codex", &cwd),
            here,
            None,
            None,
            Shell::Powershell5,
            None,
        ));
        assert_eq!(line, format!("& codex resume --no-daemon {ID}"));
        let elsewhere = cwd.join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        let p = plan(
            &row("codex", &elsewhere),
            here,
            None,
            None,
            Shell::Powershell5,
            None,
        );
        assert_eq!(p.0, Plan::Refused("shell non pris en charge".into()));
        let p = plan(&row("aider", &cwd), here, None, None, Shell::Posix, None);
        assert_eq!(p, (Plan::Nothing, None));
    }

    /// `cd -- '<dossier>' && ` seulement si le dossier diffère (après résolution des liens).
    #[test]
    fn plan_cd_only_when_needed() {
        let (_d, root) = dir();
        let sub = root.join("sous dossier");
        std::fs::create_dir(&sub).unwrap();
        let link = root.join("lien");
        std::os::unix::fs::symlink(&sub, &link).unwrap();
        let r = row("claude", &sub);
        let ws = Some(root.as_path());
        let (line, _) = run(plan(
            &r,
            root.to_str().unwrap(),
            ws,
            None,
            Shell::Posix,
            None,
        ));
        assert_eq!(
            line,
            format!("cd -- '{}' && claude --resume {ID}", sub.display())
        );
        let (line, _) = run(plan(
            &r,
            link.to_str().unwrap(),
            ws,
            None,
            Shell::Posix,
            None,
        ));
        assert_eq!(line, format!("claude --resume {ID}"));
    }

    /// Identifiant qui n'est pas un UUID canonique : refus « identifiant invalide », bandeau.
    #[test]
    fn bad_uuid_refused() {
        let (_d, cwd) = dir();
        let here = cwd.to_str().unwrap();
        for bad in [
            "",
            "s1",
            "3f2b8c1e9d4a4c7b8e2f1a2b3c4d5e6f",
            "3f2b8c1e-9d4a-4c7b-8e2f-1a2b3c4d5e6f; rm",
            "{3f2b8c1e-9d4a-4c7b-8e2f-1a2b3c4d5e6}",
        ] {
            let mut r = row("claude", &cwd);
            r.session_id = bad.into();
            let (p, banner) = plan(&r, here, None, None, Shell::Posix, None);
            assert_eq!(p, Plan::Refused("identifiant invalide".into()), "{bad}");
            let banner = banner.unwrap();
            assert_eq!(banner.kind, v1::BannerKind::NotResumed as i32);
            assert_eq!(banner.text, "Session non reprise : identifiant invalide");
        }
    }

    /// Dossier hors de l'espace et de son dépôt (y compris par `..`), ou disparu : « dossier introuvable ».
    #[test]
    fn dir_outside_workspace_refused() {
        let (_d, root) = dir();
        let (ws, repo, other) = (root.join("ws"), root.join("repo"), root.join("autre"));
        for d in [&ws, &repo, &other] {
            std::fs::create_dir(d).unwrap();
        }
        let refused = Plan::Refused("dossier introuvable".into());
        let here = root.to_str().unwrap();
        let at = |cwd: &Path| {
            plan(
                &row("claude", cwd),
                here,
                Some(&ws),
                Some(&repo),
                Shell::Posix,
                None,
            )
            .0
        };
        assert_eq!(at(&other), refused);
        assert_eq!(at(&ws.join("..").join("autre")), refused);
        assert_eq!(at(&ws.join("disparu")), refused);
        let mut relative = row("claude", &ws);
        relative.cwd = "ws".into();
        assert_eq!(
            plan(&relative, here, Some(&ws), None, Shell::Posix, None).0,
            refused
        );
        assert!(matches!(at(&ws), Plan::Run(_)));
        assert!(matches!(at(&repo), Plan::Run(_)));
        // Hors espace : seule l'existence compte.
        assert!(matches!(
            plan(&row("claude", &other), here, None, None, Shell::Posix, None).0,
            Plan::Run(_)
        ));
    }

    /// Dossier avec `'` et espace : la ligne citée par apostrophes ramène bien dans ce dossier sous chaque
    /// shell présent (sh, bash, zsh, fish), et lance la commande avec ses arguments intacts ; PowerShell :
    /// guillemets et `&` ; un autre shell : refus.
    #[test]
    fn quoting_per_shell() {
        let (_d, root) = dir();
        let sub = root.join("l'agent d'ici");
        std::fs::create_dir(&sub).unwrap();
        let bin = root.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let out = root.join("out");
        let fake = bin.join("claude");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nprintf '%s|' \"$PWD\" \"$@\" > '{}'\n",
                out.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let r = row("claude", &sub);
        let (line, _) = run(plan(
            &r,
            root.to_str().unwrap(),
            None,
            None,
            Shell::Posix,
            None,
        ));
        let quoted = sub.display().to_string().replace('\'', r"'\''");
        assert_eq!(line, format!("cd -- '{quoted}' && claude --resume {ID}"));
        let mut ran = 0;
        for shell in [
            "/bin/sh",
            "/bin/bash",
            "/bin/zsh",
            "/usr/bin/zsh",
            "/usr/bin/fish",
            "/opt/homebrew/bin/fish",
            "/usr/local/bin/fish",
        ] {
            if !Path::new(shell).is_file() {
                continue;
            }
            let _ = std::fs::remove_file(&out);
            let status = std::process::Command::new(shell)
                .args(["-c", &line])
                .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
                .env("HOME", &root)
                .env_remove("XDG_CONFIG_HOME")
                .current_dir(&root)
                .status()
                .unwrap();
            assert!(status.success(), "{shell}");
            let got = std::fs::read_to_string(&out).unwrap();
            assert_eq!(got, format!("{}|--resume|{ID}|", sub.display()), "{shell}");
            ran += 1;
        }
        assert!(ran > 0);
        let (line, _) = run(plan(
            &r,
            root.to_str().unwrap(),
            None,
            None,
            Shell::Pwsh,
            None,
        ));
        assert_eq!(
            line,
            format!("cd -- \"{}\" && & claude --resume {ID}", sub.display())
        );
        let other = plan(&r, root.to_str().unwrap(), None, None, Shell::Other, None).0;
        assert_eq!(other, Plan::Refused("shell non pris en charge".into()));
        let named = |n| Shell::pick(Some(n), None, false);
        assert_eq!(named("-zsh"), Shell::Posix);
        assert_eq!(named("fish"), Shell::Posix);
        assert_eq!(named("pwsh.exe"), Shell::Pwsh);
        assert_eq!(named("powershell.exe"), Shell::Powershell5);
        assert_eq!(named("nu"), Shell::Other);
    }
}
