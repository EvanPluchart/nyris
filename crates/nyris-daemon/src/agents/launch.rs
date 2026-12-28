//! Lancement d'un agent (J6b, spec §5.6) : un terminal de shell, la commande de l'agent construite par le
//! catalogue (jamais depuis un texte libre hors `agents.<id>.command`), citée pour le shell du terminal et
//! écrite avec Entrée à la première invite (OSC 133 A, sinon après 2 s), ou après la réussite du setup
//! (`wait-for-setup`) ; `pending_launch` vrai jusque-là. Modèle, effort et permission choisis sont rangés
//! dans `agent_sessions` pour la reprise (§5.7).
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`), telles que la
//! spec §5.6 les rapporte : l'agent démarre dans un shell, `setupAgentStartupPolicy` (`wait-for-setup`,
//! défaut `start-immediately`) ; les arguments eux-mêmes viennent du catalogue
//! (`nyris_runtime::agents::launch_argv`).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use nyris_protocol::v1;
use nyris_runtime::agents::{AgentDef, LaunchSpec, PromptMode, find, launch_argv, new_session_id};
use nyris_runtime::quote::quote_word;
use tokio::sync::{Notify, broadcast};

use super::Agents;
use super::resume::{Shell, banner, safe_effort, safe_model};
use super::sessions::HOOKED;
use super::settings::AgentSettings;
use crate::db::SessionRow;
use crate::projects::default_tabs::{READY_TIMEOUT, wait_ready};
use crate::projects::err;

/// Invite au lancement, en caractères (borne des commandes rapides de J2c1).
pub(crate) const PROMPT_MAX: usize = 4000;
/// Bandeau d'un lancement retenu par un setup en échec (`wait-for-setup`).
const SETUP_FAILED: &str = "Setup en échec : agent non lancé";
/// Bandeau d'un lancement retenu par une saisie de l'utilisateur en cours à l'invite.
const TYPING: &str = "Saisie en cours : agent non lancé";
/// Bandeau d'un lancement retenu par un programme au premier plan (pas le shell).
const PROGRAM: &str = "Programme au premier plan : agent non lancé";

/// Issue du setup attendue avant d'écrire la commande (`wait-for-setup`) : vrai, réussi.
pub(crate) type SetupHold = Pin<Box<dyn Future<Output = bool> + Send>>;

/// Lancement en attente d'un terminal.
pub(crate) struct Pending {
    /// Agent résolu (jamais vide), validé.
    launch: v1::AgentLaunch,
    /// Identifiant choisi par Nyris (`--session-id`), pour les agents qui le prennent.
    session_id: Option<String>,
    /// Commande écrite ; l'entrée reste jusqu'à ce que le shell la lance (OSC 133 C) ou qu'une invite
    /// la suive : l'invite qui la précède ne clôt pas la session ouverte au lancement.
    written: bool,
    /// Invites (`Terminals::prompts`) qui précèdent la commande : celles vues à l'écriture, au moins la
    /// première (écrite avant l'invite d'un shell lent, la commande la suit).
    armed_after: u64,
    /// Réveille l'attente quand la commande part par un autre chemin (`AgentLaunchNow`).
    wake: Arc<Notify>,
}

/// Choix d'un lancement sans identifiant de session choisi par Nyris (Codex) : rangés dans la première
/// session que l'agent ouvre dans ce terminal (`SessionStart`).
#[derive(Debug, Default)]
pub(crate) struct Chosen {
    agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: Option<&'static str>,
}

fn invalid(message: impl Into<String>) -> v1::Error {
    err("invalid_argument", message)
}

fn some(s: &str) -> Option<&str> {
    let s = s.trim();
    (!s.is_empty()).then_some(s)
}

/// Permission rangée dans `agent_sessions.permission_mode`, sous la forme que la reprise relit (quel que
/// soit l'agent) : `acceptEdits` (seule rejouée) ou `bypassPermissions` (jamais rejouée, bandeau) ; défaut :
/// rien.
pub(crate) fn stored_permission(p: v1::Permission) -> Option<&'static str> {
    match p {
        v1::Permission::AcceptEdits => Some("acceptEdits"),
        v1::Permission::FullAccess => Some("bypassPermissions"),
        v1::Permission::Default => None,
    }
}

/// Drapeaux de la permission `p` pour `def` ; un agent dont le catalogue ne connaît pas les drapeaux
/// refuse toute permission autre que le défaut.
fn permission_args(def: &AgentDef, p: v1::Permission) -> Result<Vec<String>, v1::Error> {
    use v1::Permission as P;
    let words: &[&str] = match (def.id, p) {
        (_, P::Default) => &[],
        ("claude", P::AcceptEdits) => &["--permission-mode", "acceptEdits"],
        ("claude", P::FullAccess) => &["--permission-mode", "bypassPermissions"],
        ("codex", P::AcceptEdits) => &["-s", "workspace-write"],
        ("codex", P::FullAccess) => &["--dangerously-bypass-approvals-and-sandbox"],
        _ => {
            let message = format!("{} : permission non prise en charge au lancement", def.name);
            return Err(invalid(message));
        }
    };
    Ok(words.iter().map(|&w| w.to_owned()).collect())
}

/// `word` cité pour `shell` ; une invite sur plusieurs lignes garde ses fins de ligne à l'intérieur des
/// apostrophes (POSIX) ou des guillemets (PowerShell), chaque ligne passant les règles de `quote_word`.
fn quote(shell: Shell, word: &str) -> Option<String> {
    if !word.contains('\n') {
        return shell.quote(word);
    }
    let windows = match shell {
        Shell::Posix => false,
        Shell::Pwsh | Shell::Powershell5 => true,
        Shell::Other => return None,
    };
    if word
        .split('\n')
        .any(|line| !line.is_empty() && quote_word(line, windows).is_none())
    {
        return None;
    }
    Some(match windows {
        true => format!("\"{word}\""),
        false => format!("'{}'", word.replace('\'', r"'\''")),
    })
}

/// Ligne écrite au shell `shell` pour lancer `launch` (agent `def`, réglages `settings`, identifiant de
/// session `session_id` posé si l'agent a `session_flag`), sans l'Entrée. Pure.
///
/// Refus : `agent_disabled` ; `invalid_argument` pour un compte (J6d), un modèle ou un effort qui n'est pas
/// un mot sûr, une permission que l'agent ne prend pas, une invite de plus de 4 000 caractères ou qu'aucune
/// citation ne protège, un shell non pris en charge.
pub(crate) fn command_line(
    launch: &v1::AgentLaunch,
    def: &AgentDef,
    settings: &AgentSettings,
    session_id: Option<&str>,
    shell: Shell,
) -> Result<String, v1::Error> {
    if settings.disabled(def) {
        let message = format!("{} est désactivé dans les réglages", def.name);
        return Err(err("agent_disabled", message));
    }
    if !launch.account_id.is_empty() {
        return Err(invalid("comptes d'agents : pas encore pris en charge"));
    }
    let model = some(&launch.model);
    if model.is_some_and(|m| !safe_model(m)) {
        return Err(invalid("modèle invalide"));
    }
    let effort = some(&launch.effort);
    if effort.is_some_and(|e| !safe_effort(e)) {
        return Err(invalid("effort invalide"));
    }
    let permission =
        v1::Permission::try_from(launch.permission).map_err(|_| invalid("permission inconnue"))?;
    let permission_args = permission_args(def, permission)?;
    let prompt = launch.prompt.replace("\r\n", "\n");
    let prompt = prompt.trim();
    if prompt.chars().count() > PROMPT_MAX {
        return Err(invalid("invite de plus de 4 000 caractères"));
    }
    // Sans `--` devant elle, une invite qui commence par `-` serait lue comme une option.
    if def.prompt == PromptMode::Argv && !def.separator && prompt.starts_with('-') {
        return Err(invalid(
            "invite qui commence par « - » : refusée pour cet agent",
        ));
    }
    if !prompt.is_empty() && matches!(def.prompt, PromptMode::StdinAfterStart | PromptMode::None) {
        tracing::info!(
            agent = def.id,
            "invite ignorée : l'agent n'en prend pas au lancement"
        );
    }
    let spec = LaunchSpec {
        command: settings.commands.get(def.id).map(Vec::as_slice),
        extra_args: settings.args.get(def.id).map_or(&[], Vec::as_slice),
        prompt: some(prompt),
        model,
        effort,
        session_id,
        permission_args: &permission_args,
    };
    if shell == Shell::Other {
        return Err(invalid("shell non pris en charge"));
    }
    let words = launch_argv(def, &spec)
        .iter()
        .map(|w| quote(shell, w))
        .collect::<Option<Vec<String>>>()
        .ok_or_else(|| invalid("caractère que le shell ne peut pas recevoir (contrôle, \\…)"))?;
    Ok(format!("{}{}", shell.call_prefix(), words.join(" ")))
}

/// Shell supposé avant que le terminal n'existe (validation d'une requête) : celui de J2.
fn expected_shell() -> Shell {
    if cfg!(windows) {
        Shell::Pwsh
    } else {
        Shell::Posix
    }
}

impl Agents {
    /// Lancement `launch` résolu et validé : agent vide → agent par défaut du catalogue ; inconnu →
    /// `invalid_argument` ; non installé (surcharge de commande comprise) → `agent_not_installed` ; puis
    /// les refus de `command_line`. Lectures du disque hors du runtime.
    pub(crate) async fn prepare_launch(
        self: &Arc<Self>,
        launch: &v1::AgentLaunch,
    ) -> Result<(v1::AgentLaunch, &'static AgentDef), v1::Error> {
        let agents = self.clone();
        let (catalog, settings) =
            tokio::task::spawn_blocking(move || (agents.catalog(false), agents.settings()))
                .await
                .map_err(|e| err("io", e.to_string()))?;
        let id = match launch.agent.trim() {
            "" => catalog.default_agent.clone(),
            id => id.to_owned(),
        };
        if id.is_empty() {
            return Err(err("agent_not_installed", "aucun agent installé"));
        }
        let def = find(&id).ok_or_else(|| invalid(format!("agent inconnu : {id}")))?;
        if !catalog.agents.iter().any(|a| a.id == def.id && a.installed) {
            let message = format!("{} n'est pas installé", def.name);
            return Err(err("agent_not_installed", message));
        }
        let launch = v1::AgentLaunch {
            agent: def.id.into(),
            ..launch.clone()
        };
        command_line(&launch, def, &settings, None, expected_shell())?;
        Ok((launch, def))
    }

    /// `TerminalCreate.agent` : terminal de shell (`argv` doit être vide) dont la commande de l'agent part
    /// à la première invite, après `hold` s'il est donné (`wait-for-setup`). Rend l'identifiant du terminal
    /// une fois créé, sans attendre la commande.
    pub(crate) async fn launch_terminal(
        self: &Arc<Self>,
        mut req: v1::TerminalCreate,
        hold: Option<SetupHold>,
    ) -> Result<String, v1::Error> {
        let launch = req.agent.take().unwrap_or_default();
        if !req.argv.is_empty() {
            return Err(invalid("un terminal d'agent ne prend pas d'argv"));
        }
        let (launch, def) = self.prepare_launch(&launch).await?;
        let session_id = def.session_flag.map(|_| new_session_id());
        // Abonné avant la création : la première invite n'est pas perdue.
        let events = self.terminals.events();
        let id = self.terminals.create(req).await?;
        let wake = Arc::new(Notify::new());
        {
            let mut launches = self.launches.lock().unwrap_or_else(|e| e.into_inner());
            let pending = Pending {
                launch,
                session_id,
                written: false,
                armed_after: 0,
                wake: wake.clone(),
            };
            launches.insert(id.clone(), pending);
        }
        self.mark_changed(&id);
        let (agents, terminal) = (self.clone(), id.clone());
        tokio::spawn(async move {
            agents
                .launch_when_ready(&terminal, events, hold, wake)
                .await
        });
        Ok(id)
    }

    /// Attend le setup (`hold`), puis la première invite (2 s au plus), et écrit la commande sous la
    /// barrière d'écriture ; s'arrête si elle est partie autrement (`AgentLaunchNow`). Setup en échec :
    /// bandeau, la commande reste en attente.
    async fn launch_when_ready(
        self: &Arc<Self>,
        id: &str,
        events: broadcast::Receiver<v1::Event>,
        hold: Option<SetupHold>,
        wake: Arc<Notify>,
    ) {
        if let Some(hold) = hold {
            tokio::select! {
                ok = hold => if !ok {
                    tracing::info!(terminal = id, "setup en échec : agent non lancé");
                    if self.pending_launch(id) {
                        let b = banner(v1::BannerKind::SetupFailed, SETUP_FAILED.into());
                        self.set_banner(id, Some(b));
                    }
                    return;
                },
                () = wake.notified() => return,
            }
        }
        // Le shell a pu afficher son invite pendant le setup.
        if !self.terminals.readiness(id).is_some_and(|(ready, _)| ready) {
            tokio::select! {
                _ = wait_ready(events, id, READY_TIMEOUT) => {}
                () = wake.notified() => return,
            }
        }
        let Some(_writing) = self.try_writing(id) else {
            return;
        };
        let Ok(_entered) = self.writes.enter().await else {
            return;
        };
        match self.write_launch(id, false).await {
            Ok(()) => {}
            Err(e) if e.code == "not_found" => {}
            Err(e) => tracing::info!(terminal = id, code = e.code, "lancement : {}", e.message),
        }
    }

    /// « Lancer quand même » (`AgentLaunchNow`, sous la barrière de la requête) : la commande en attente
    /// de `id` écrite tout de suite ; `not_found` si rien n'attend, `busy` si une écriture est en cours.
    pub(crate) async fn launch_now(self: &Arc<Self>, id: &str) -> Result<(), v1::Error> {
        if !self.pending_launch(id) {
            return Err(err(
                "not_found",
                format!("aucun agent en attente dans {id}"),
            ));
        }
        let _writing = self
            .try_writing(id)
            .ok_or_else(|| err("busy", "écriture déjà en cours"))?;
        self.write_launch(id, true).await
    }

    /// Écrit la commande en attente de `id` une seule fois, et range la session. Sans `forced` (« Lancer
    /// quand même »), une saisie en cours à l'invite ou un programme au premier plan la retient : bandeau,
    /// toujours en attente (`busy`). Tout autre échec abandonne le lancement sans rien écrire, bandeau
    /// « Agent non lancé : … ». L'appelant tient la barrière d'écriture et la garde d'écriture du
    /// terminal.
    async fn write_launch(self: &Arc<Self>, id: &str, forced: bool) -> Result<(), v1::Error> {
        // Terminaux avant les lancements (ordre des verrous).
        let prompts = self.terminals.prompts(id).unwrap_or(0);
        let (launch, session_id, wake) = {
            let mut launches = self.launches.lock().unwrap_or_else(|e| e.into_inner());
            let pending = launches
                .get_mut(id)
                .filter(|p| !p.written)
                .ok_or_else(|| err("not_found", format!("aucun agent en attente dans {id}")))?;
            pending.written = true;
            pending.armed_after = prompts.max(1);
            (
                pending.launch.clone(),
                pending.session_id.clone(),
                pending.wake.clone(),
            )
        };
        let typed = self
            .type_launch(id, &launch, session_id.as_deref(), forced)
            .await;
        if let Ok(Some(held)) = typed {
            if let Some(p) = self
                .launches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(id)
            {
                p.written = false;
            }
            tracing::info!(terminal = id, "lancement retenu : {held}");
            let b = banner(v1::BannerKind::SetupFailed, held.into());
            self.set_banner(id, Some(b));
            return Err(err("busy", held));
        }
        wake.notify_one();
        if self
            .banner_of(id)
            .is_some_and(|b| b.kind == v1::BannerKind::SetupFailed as i32)
        {
            self.set_banner(id, None);
        }
        if let Err(e) = typed {
            self.launches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
            let text = format!("Agent non lancé : {}", e.message);
            self.set_banner(id, Some(banner(v1::BannerKind::NotResumed, text)));
            self.mark_changed(id);
            return Err(e);
        }
        self.mark_changed(id);
        Ok(())
    }

    /// Ligne citée pour le shell du terminal, écrite avec Entrée ; session ouverte (identifiant choisi)
    /// ou choix retenus pour la première session de l'agent (Codex). `Some(raison)` : retenue (saisie en
    /// cours, programme au premier plan), rien d'écrit ; jamais avec `forced`.
    async fn type_launch(
        self: &Arc<Self>,
        id: &str,
        launch: &v1::AgentLaunch,
        session_id: Option<&str>,
        forced: bool,
    ) -> Result<Option<&'static str>, v1::Error> {
        let def = find(&launch.agent).ok_or_else(|| invalid("agent inconnu"))?;
        let (shell, program, inspected) = self.shell_now(id).await;
        if !forced && program {
            return Ok(Some(PROGRAM));
        }
        if !forced && self.terminals.typed_since_prompt(id) {
            return Ok(Some(TYPING));
        }
        let agents = self.clone();
        let settings = tokio::task::spawn_blocking(move || agents.settings())
            .await
            .map_err(|e| err("io", e.to_string()))?;
        let line = command_line(launch, def, &settings, session_id, shell)?;
        // Terminaux avant la base (ordre des verrous).
        let (_, cwd) = self
            .terminals
            .readiness(id)
            .ok_or_else(|| err("not_found", format!("terminal {id} inconnu")))?;
        let workspace_id = self.terminals.workspace_of(id);
        self.terminals
            .write_startup(id, format!("{line}\r").as_bytes())?;
        tracing::info!(terminal = id, agent = def.id, "agent lancé");
        let (model, effort) = (some(&launch.model), some(&launch.effort));
        let permission = stored_permission(launch.permission());
        // Premier plan impossible à inspecter (Windows, pty-host sans la capacité) : aucune session ni
        // choix rangés. Ni l'invite ni la sonde ne pourraient la clore, elle serait reprise à chaque
        // redémarrage.
        if !inspected {
            tracing::info!(terminal = id, "premier plan inconnu : session non rangée");
            return Ok(None);
        }
        match session_id {
            Some(session_id) => {
                let now = crate::db::now_ms();
                let row = SessionRow {
                    id: uuid::Uuid::now_v7().to_string(),
                    terminal_id: id.to_owned(),
                    workspace_id,
                    agent: def.id.into(),
                    session_id: session_id.into(),
                    cwd,
                    model: model.map(str::to_owned),
                    effort: effort.map(str::to_owned),
                    permission_mode: permission.map(str::to_owned),
                    state: "idle".into(),
                    started_at: now,
                    last_event_at: now,
                    ..Default::default()
                };
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(e) = db.session_open(&row) {
                    tracing::warn!(error = %e, terminal = id, "base : session lancée");
                }
            }
            None if HOOKED.contains(&def.id) => {
                let chosen = Chosen {
                    agent: def.id.into(),
                    model: model.map(str::to_owned),
                    effort: effort.map(str::to_owned),
                    permission,
                };
                let mut all = self.chosen.lock().unwrap_or_else(|e| e.into_inner());
                all.insert(id.to_owned(), chosen);
            }
            None => {}
        }
        Ok(None)
    }

    /// Une commande d'agent attend l'invite ou le setup dans `id` (`TerminalInfo.pending_launch`).
    pub(crate) fn pending_launch(&self, id: &str) -> bool {
        let launches = self.launches.lock().unwrap_or_else(|e| e.into_inner());
        launches.get(id).is_some_and(|p| !p.written)
    }

    /// Le shell de `id` lance une commande (OSC 133 C) : un lancement écrit est désormais en cours,
    /// l'invite suivante pourra clore sa session.
    pub(crate) fn launch_ran(&self, id: &str) {
        let mut launches = self.launches.lock().unwrap_or_else(|e| e.into_inner());
        if launches.get(id).is_some_and(|p| p.written) {
            launches.remove(id);
        }
    }

    /// Une invite de `id` vient d'arriver : vrai si elle précède la commande d'un lancement (en attente,
    /// ou écrite après elle) ; sinon le lancement, s'il y en a un, a tourné et l'entrée part. Lu dans
    /// l'ordre des événements : une invite traitée après l'écriture mais lue avant compte encore pour
    /// avant (`Terminals::prompts`).
    pub(crate) fn launch_unarmed(&self, id: &str) -> bool {
        // Terminaux avant les lancements (ordre des verrous de `write_launch`).
        let prompts = self.terminals.prompts(id).unwrap_or(0);
        let mut launches = self.launches.lock().unwrap_or_else(|e| e.into_inner());
        match launches.get(id) {
            Some(p) if !p.written || prompts <= p.armed_after => true,
            Some(_) => {
                launches.remove(id);
                false
            }
            None => false,
        }
    }

    /// Choix du lancement de `agent` dans `terminal`, une fois.
    pub(crate) fn take_chosen(&self, terminal: &str, agent: &str) -> Option<Chosen> {
        let mut all = self.chosen.lock().unwrap_or_else(|e| e.into_inner());
        match all.get(terminal) {
            Some(c) if c.agent == agent => all.remove(terminal),
            _ => None,
        }
    }

    /// L'invite de `id` est revenue au shell (premier plan et sonde vérifiés). Après la commande d'un
    /// lancement (`armed` : l'invite ne la précède pas), ses choix retenus pour Codex partent : un `codex`
    /// tapé ensuite à la main n'en hérite pas.
    pub(crate) fn prompt_back(&self, id: &str, armed: bool) {
        if armed {
            self.chosen
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
        }
    }

    /// Terminal oublié ou shell neuf : son lancement en attente et ses choix oubliés.
    pub(crate) fn forget_launch(&self, id: &str) {
        let pending = self
            .launches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some();
        self.chosen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        if pending {
            self.mark_changed(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use nyris_runtime::agents::CATALOG;

    use super::*;

    const SID: &str = "3f2b8c1e-9d4a-4c7b-8e2f-1a2b3c4d5e6f";

    fn launch(agent: &str, prompt: &str) -> v1::AgentLaunch {
        v1::AgentLaunch {
            agent: agent.into(),
            prompt: prompt.into(),
            ..Default::default()
        }
    }

    fn line(l: &v1::AgentLaunch, settings: &AgentSettings, sid: Option<&str>) -> String {
        let def = find(&l.agent).unwrap();
        command_line(l, def, settings, sid, Shell::Posix).unwrap()
    }

    fn code(l: &v1::AgentLaunch, settings: &AgentSettings) -> String {
        let def = find(&l.agent).unwrap();
        command_line(l, def, settings, None, Shell::Posix)
            .unwrap_err()
            .code
    }

    /// `--session-id` présent, modèle et effort, invite après `--`, citée ; sur plusieurs lignes, entre
    /// apostrophes ; PowerShell : `&` et guillemets.
    #[test]
    fn command_line_claude() {
        let mut l = launch("claude", "fix it");
        l.model = "opus".into();
        l.effort = "high".into();
        let s = AgentSettings::default();
        assert_eq!(
            line(&l, &s, Some(SID)),
            format!("claude --session-id {SID} --model opus --effort high -- 'fix it'")
        );
        l.prompt = "l'un\r\npuis l'autre".into();
        l.model.clear();
        l.effort.clear();
        assert_eq!(
            line(&l, &s, Some(SID)),
            format!("claude --session-id {SID} -- 'l'\\''un\npuis l'\\''autre'")
        );
        let def = find("claude").unwrap();
        l.prompt = "go".into();
        assert_eq!(
            command_line(&l, def, &s, None, Shell::Pwsh).unwrap(),
            "& claude -- go"
        );
        assert_eq!(
            command_line(&l, def, &s, None, Shell::Other)
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        // Invite trop longue, caractère caché, `\` (fish le lit entre apostrophes), modèle qui serait une
        // option : refusés.
        for bad in [
            "x".repeat(PROMPT_MAX + 1),
            "a\u{202e}b".into(),
            "a\\b".into(),
        ] {
            assert_eq!(code(&launch("claude", &bad), &s), "invalid_argument");
        }
        assert!(
            command_line(
                &launch("claude", &"é".repeat(PROMPT_MAX)),
                def,
                &s,
                None,
                Shell::Posix
            )
            .is_ok()
        );
        for model in ["--dangerously-skip-permissions", "a b", "m;id"] {
            let mut l = launch("claude", "");
            l.model = model.into();
            assert_eq!(code(&l, &s), "invalid_argument", "{model}");
        }
        let mut l = launch("claude", "");
        l.effort = "high'".into();
        assert_eq!(code(&l, &s), "invalid_argument");
        l.effort.clear();
        l.account_id = "a".into();
        assert_eq!(code(&l, &s), "invalid_argument");
    }

    /// `codex --no-daemon … -- 'fix it'`, effort par `-c`, aucun identifiant de session.
    #[test]
    fn command_line_codex() {
        let mut l = launch("codex", "fix it");
        l.model = "o3".into();
        l.effort = "high".into();
        assert_eq!(
            line(&l, &AgentSettings::default(), None),
            "codex --no-daemon -m o3 -c 'model_reasoning_effort=high' -- 'fix it'"
        );
    }

    /// Défaut : aucun drapeau ; « Modifications acceptées » et « Accès complet » selon l'agent ; un agent
    /// sans drapeaux connus refuse ; rangées sous la forme que relit la reprise.
    #[test]
    fn permission_flags() {
        use v1::Permission as P;
        let s = AgentSettings::default();
        let with = |agent: &str, p: P| {
            let mut l = launch(agent, "");
            l.permission = p as i32;
            l
        };
        assert_eq!(line(&with("claude", P::Default), &s, None), "claude");
        assert_eq!(
            line(&with("claude", P::AcceptEdits), &s, None),
            "claude --permission-mode acceptEdits"
        );
        assert_eq!(
            line(&with("claude", P::FullAccess), &s, None),
            "claude --permission-mode bypassPermissions"
        );
        assert_eq!(
            line(&with("codex", P::AcceptEdits), &s, None),
            "codex --no-daemon -s workspace-write"
        );
        assert_eq!(
            line(&with("codex", P::FullAccess), &s, None),
            "codex --no-daemon --dangerously-bypass-approvals-and-sandbox"
        );
        assert_eq!(
            line(&with("omp", P::Default), &s, Some(SID)),
            format!("omp --session-id {SID}")
        );
        assert_eq!(code(&with("omp", P::FullAccess), &s), "invalid_argument");
        let mut unknown = launch("claude", "");
        unknown.permission = 9;
        assert_eq!(code(&unknown, &s), "invalid_argument");
        assert_eq!(stored_permission(P::Default), None);
        assert_eq!(stored_permission(P::AcceptEdits), Some("acceptEdits"));
        assert_eq!(stored_permission(P::FullAccess), Some("bypassPermissions"));
    }

    /// Agent désactivé (liste de l'utilisateur, ou désactivé par défaut sans liste) : `agent_disabled`.
    #[test]
    fn disabled_agent_refused() {
        let s = AgentSettings {
            disabled: Some(vec!["claude".into()]),
            ..Default::default()
        };
        assert_eq!(code(&launch("claude", "x"), &s), "agent_disabled");
        assert!(
            command_line(
                &launch("codex", "x"),
                find("codex").unwrap(),
                &s,
                None,
                Shell::Posix
            )
            .is_ok()
        );
    }

    /// Windows : l'inspection ne dit rien du premier plan ; le shell lancé par le démon (pwsh, ou
    /// Windows PowerShell 5) donne la citation, la commande seule part par `& "…"`.
    #[test]
    fn windows_shell_fallback() {
        assert_eq!(Shell::pick(None, Some("pwsh.exe"), true), Shell::Pwsh);
        assert_eq!(
            Shell::pick(None, Some("powershell.exe"), true),
            Shell::Powershell5
        );
        assert_eq!(Shell::pick(None, Some("cmd.exe"), true), Shell::Other);
        assert_eq!(Shell::pick(None, None, false), Shell::Posix);
        assert_eq!(
            Shell::pick(Some("zsh"), Some("powershell.exe"), true),
            Shell::Posix
        );
        let def = find("claude").unwrap();
        let s = AgentSettings::default();
        assert_eq!(
            command_line(
                &launch("claude", "fix it"),
                def,
                &s,
                None,
                Shell::Powershell5
            )
            .unwrap(),
            "& claude -- \"fix it\""
        );
    }

    /// Agent à invite positionnelle sans `--` (pi, droid) : une invite qui commence par `-` serait une
    /// option, refusée ; avec `--` (Claude), elle passe.
    #[test]
    fn dash_prompt_without_separator_refused() {
        let s = AgentSettings::default();
        let bare = CATALOG
            .iter()
            .find(|d| d.prompt == PromptMode::Argv && !d.separator)
            .expect("un agent sans séparateur");
        let l = launch(bare.id, "-x fais-le");
        assert_eq!(
            command_line(&l, bare, &s, None, Shell::Posix)
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        assert!(command_line(&launch(bare.id, "fais -x"), bare, &s, None, Shell::Posix).is_ok());
        assert_eq!(line(&launch("claude", "-x"), &s, None), "claude -- -x");
    }

    /// Choix d'un lancement Codex : gardés à l'invite qui précède la commande, rangés dans la première
    /// session de Codex seulement ; partis à l'invite qui suit la commande (un `codex` tapé ensuite à la
    /// main n'en hérite pas).
    #[cfg(unix)]
    #[tokio::test]
    async fn codex_choices_dropped_after_launch_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let agents = crate::agents::tests::bare(dir.path());
        let chosen = || Chosen {
            agent: "codex".into(),
            model: Some("o3".into()),
            ..Default::default()
        };
        agents.chosen.lock().unwrap().insert("t".into(), chosen());
        agents.prompt_back("t", false);
        assert!(agents.take_chosen("t", "claude").is_none(), "autre agent");
        let taken = agents
            .take_chosen("t", "codex")
            .expect("gardés avant la commande");
        assert_eq!(taken.model.as_deref(), Some("o3"));
        assert!(agents.take_chosen("t", "codex").is_none(), "une fois");
        agents.chosen.lock().unwrap().insert("t".into(), chosen());
        agents.prompt_back("t", true);
        assert!(
            agents.take_chosen("t", "codex").is_none(),
            "partis après la commande"
        );
    }

    /// `agents.<id>.command` remplace le binaire, `agents.<id>.args` suit ; chaque mot cité.
    #[test]
    fn override_used() {
        let mut s = AgentSettings::default();
        s.commands.insert(
            "claude".into(),
            vec!["/opt/mon claude/bin/claude".into(), "--x".into()],
        );
        s.args.insert("claude".into(), vec!["--verbose".into()]);
        assert_eq!(
            line(&launch("claude", "go"), &s, Some(SID)),
            format!("'/opt/mon claude/bin/claude' --x --verbose --session-id {SID} -- go")
        );
    }
}
