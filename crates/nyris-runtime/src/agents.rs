//! Catalogue des agents (J6a, spec §5.2) et construction de leurs lignes de commande, partagés par le
//! démon, la CLI et l'app.
//!
//! Repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/shared/agent-launch/catalog/{tui-agent-config,tui-agent-config-types,tui-agent-display-names}.ts`
//! (identifiants, noms, commandes de détection et alias, commande de lancement, processus attendu, mode
//! d'invite, séparateur `--`), `src/shared/agent-launch/startup/{agent-resume-argv,tui-agent-startup,
//! flag-prompt-startup}.ts` (arguments de reprise et drapeaux d'invite),
//! `src/shared/program-status/agent-status-projector.ts` (`APP_TO_AGENT_TYPE`) et
//! `src/shared/agent-launch/catalog/tui-agent-selection.ts` (`DEFAULT_DISABLED_TUI_AGENTS`, vide). Les
//! champs propres à Windows, à WSL et au collage d'Electron ne sont pas repris, ni `argvReservedPrompts`
//! (minimax-code), ni la requête de démarrage de Hermes (son invite est tapée après le lancement) ; une
//! reprise qui demande la transcription ou le dossier (pi, prime-agent, dsh, hermes), dont la commande de
//! lancement porte des mots en plus (kiro, muse, opencode2) ou qui colle l'identifiant (copilot
//! `--resume=<id>`) attend J14 ; rovo n'en a pas. Valeurs de la spec, qui priment sur Orca :
//! `claude`, `codex` (`--no-daemon`, `-m`, effort par `-c`), `omp` (`--session-id`, `--model`,
//! `--thinking`). Pas de `--prefill` pour Claude (spec §5.2).

/// Comment l'invite de départ atteint l'agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptMode {
    /// Argument positionnel, après `--` si [`AgentDef::separator`].
    Argv,
    /// Drapeau suivi de l'invite (`--prompt`, `--prompt-interactive`, `-i`).
    Flag(&'static str),
    /// Tapée dans l'agent une fois lancé (J6b).
    StdinAfterStart,
    /// Aucune invite au lancement.
    None,
}

/// Comment reprendre une session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resume {
    None,
    /// Drapeau suivi de l'identifiant (`claude --resume <id>`).
    Flag(&'static str),
    /// Sous-commande suivie de l'identifiant (`codex resume <id>`).
    Sub(&'static str),
}

/// Un agent du catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentDef {
    pub id: &'static str,
    pub name: &'static str,
    /// Commande cherchée dans le `PATH`, puis ses alias.
    pub detect: &'static [&'static str],
    /// Autres commandes qui doivent aussi être dans le `PATH` pour que l'agent compte comme installé.
    pub requires: &'static [&'static str],
    /// Commande de lancement, mot par mot.
    pub launch: &'static [&'static str],
    /// Noms courts du processus au premier plan qui identifient l'agent.
    pub process: &'static [&'static str],
    pub prompt: PromptMode,
    /// `--` avant une invite positionnelle.
    pub separator: bool,
    pub model_flag: Option<&'static str>,
    pub effort_flag: Option<&'static str>,
    pub session_flag: Option<&'static str>,
    pub resume: Resume,
    pub default_disabled: bool,
    /// Valeur `app` de ses rapports OSC 7501 quand elle diffère de son identifiant.
    pub osc_app: Option<&'static str>,
}

/// Les 47 agents d'Orca, dans son ordre.
pub static CATALOG: &[AgentDef] = &[
    AgentDef {
        id: "claude",
        name: "Claude",
        detect: &["claude"],
        requires: &[],
        launch: &["claude"],
        process: &["claude"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: Some("--model"),
        effort_flag: Some("--effort"),
        session_flag: Some("--session-id"),
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: Some("claude-code"),
    },
    AgentDef {
        id: "claude-agent-teams",
        name: "Claude Agent Teams",
        detect: &["orca", "orca-dev", "orca-ide"],
        requires: &["claude"],
        launch: &["orca", "claude-teams"],
        process: &["claude"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "codebuddy",
        name: "CodeBuddy",
        detect: &["codebuddy", "cbc"],
        requires: &[],
        launch: &["codebuddy"],
        process: &["codebuddy"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "openclaude",
        name: "OpenClaude",
        detect: &["openclaude"],
        requires: &[],
        launch: &["openclaude"],
        process: &["openclaude"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "codex",
        name: "Codex",
        detect: &["codex"],
        requires: &[],
        launch: &["codex", "--no-daemon"],
        process: &["codex"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: Some("-m"),
        effort_flag: None,
        session_flag: None,
        resume: Resume::Sub("resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "autohand",
        name: "Autohand Code",
        detect: &["autohand"],
        requires: &[],
        launch: &["autohand"],
        process: &["autohand"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "ante",
        name: "Ante",
        detect: &["ante"],
        requires: &[],
        launch: &["ante"],
        process: &["ante"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "trae",
        name: "Trae",
        detect: &["traecli"],
        requires: &[],
        launch: &["traecli"],
        process: &["traecli"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "opencode",
        name: "OpenCode",
        detect: &["opencode"],
        requires: &[],
        launch: &["opencode"],
        process: &["opencode"],
        prompt: PromptMode::Flag("--prompt"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--session"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "opencode2",
        name: "OpenCode 2",
        detect: &["opencode2"],
        requires: &[],
        launch: &["opencode2", "--standalone"],
        process: &["opencode2"],
        prompt: PromptMode::Flag("--prompt"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "mimo-code",
        name: "MiMo Code",
        detect: &["mimo"],
        requires: &[],
        launch: &["mimo"],
        process: &["mimo"],
        prompt: PromptMode::Flag("--prompt"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--session"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "minimax-code",
        name: "MiniMax Code",
        detect: &["mcode"],
        requires: &[],
        launch: &["mcode"],
        process: &["minimax-code"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: Some("mcode"),
    },
    AgentDef {
        id: "pi",
        name: "Pi",
        detect: &["pi"],
        requires: &[],
        launch: &["pi"],
        process: &["pi"],
        prompt: PromptMode::Argv,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "omp",
        name: "OMP",
        detect: &["omp"],
        requires: &[],
        launch: &["omp"],
        process: &["omp"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: Some("--model"),
        effort_flag: Some("--thinking"),
        session_flag: Some("--session-id"),
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "prime-agent",
        name: "Prime Agent",
        detect: &["prime-agent"],
        requires: &[],
        launch: &["prime-agent"],
        process: &["prime-agent"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "qoder",
        name: "Qoder CLI",
        detect: &["qodercli", "qoder"],
        requires: &[],
        launch: &["qodercli"],
        process: &["qodercli"],
        prompt: PromptMode::Flag("--prompt-interactive"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: Some("qodercli"),
    },
    AgentDef {
        id: "qoder-cn",
        name: "Qoder CLI China",
        detect: &["qoderclicn", "qodercn"],
        requires: &[],
        launch: &["qoderclicn"],
        process: &["qoderclicn"],
        prompt: PromptMode::Flag("--prompt-interactive"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: Some("qoderclicn"),
    },
    AgentDef {
        id: "gemini",
        name: "Gemini",
        detect: &["gemini"],
        requires: &[],
        launch: &["gemini"],
        process: &["gemini"],
        prompt: PromptMode::Flag("--prompt-interactive"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "antigravity",
        name: "Antigravity",
        detect: &["agy"],
        requires: &[],
        launch: &["agy"],
        process: &["agy"],
        prompt: PromptMode::Flag("--prompt-interactive"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--conversation"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "aider",
        name: "Aider",
        detect: &["aider"],
        requires: &[],
        launch: &["aider"],
        process: &["aider"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "goose",
        name: "Goose",
        detect: &["goose"],
        requires: &[],
        launch: &["goose"],
        process: &["goose"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "amp",
        name: "Amp",
        detect: &["amp"],
        requires: &[],
        launch: &["amp"],
        process: &["amp"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "kilo",
        name: "Kilocode",
        detect: &["kilo"],
        requires: &[],
        launch: &["kilo"],
        process: &["kilo"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "kiro",
        name: "Kiro",
        detect: &["kiro-cli"],
        requires: &[],
        launch: &["kiro-cli", "chat", "--tui"],
        process: &["kiro-cli"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: Some("kiro-cli"),
    },
    AgentDef {
        id: "crush",
        name: "Charm",
        detect: &["crush"],
        requires: &[],
        launch: &["crush"],
        process: &["crush"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "aug",
        name: "Auggie",
        detect: &["auggie"],
        requires: &[],
        launch: &["auggie"],
        process: &["auggie"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "cline",
        name: "Cline",
        detect: &["cline"],
        requires: &[],
        launch: &["cline"],
        process: &["cline"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "freebuff",
        name: "Freebuff",
        detect: &["freebuff"],
        requires: &[],
        launch: &["freebuff"],
        process: &["freebuff"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "codebuff",
        name: "Codebuff",
        detect: &["codebuff"],
        requires: &[],
        launch: &["codebuff"],
        process: &["codebuff"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "command-code",
        name: "Command Code",
        detect: &["command-code"],
        requires: &[],
        launch: &["command-code", "--trust"],
        process: &["command-code"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "continue",
        name: "Continue",
        detect: &["cn"],
        requires: &[],
        launch: &["cn"],
        process: &["cn"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "cursor",
        name: "Cursor",
        detect: &["cursor-agent"],
        requires: &[],
        launch: &["cursor-agent"],
        process: &["cursor-agent"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "droid",
        name: "Droid",
        detect: &["droid"],
        requires: &[],
        launch: &["droid"],
        process: &["droid"],
        prompt: PromptMode::Argv,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "kimi",
        name: "Kimi",
        detect: &["kimi", "kimi-code"],
        requires: &[],
        launch: &["kimi"],
        process: &["kimi"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--session"),
        default_disabled: false,
        osc_app: Some("kimi-code"),
    },
    AgentDef {
        id: "mistral-vibe",
        name: "Mistral Vibe",
        detect: &["vibe", "mistral-vibe"],
        requires: &[],
        launch: &["vibe"],
        process: &["vibe"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "qwen-code",
        name: "Qwen Code",
        detect: &["qwen"],
        requires: &[],
        launch: &["qwen"],
        process: &["qwen"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "rovo",
        name: "Rovo Dev",
        detect: &["acli"],
        requires: &[],
        launch: &["acli", "rovodev", "run"],
        process: &["acli"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "hermes",
        name: "Hermes",
        detect: &["hermes"],
        requires: &[],
        launch: &["hermes", "--tui"],
        process: &["hermes"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "openclaw",
        name: "OpenClaw",
        detect: &["openclaw"],
        requires: &[],
        launch: &["openclaw"],
        process: &["openclaw"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "copilot",
        name: "GitHub Copilot",
        detect: &["copilot"],
        requires: &[],
        launch: &["copilot"],
        process: &["copilot"],
        prompt: PromptMode::Flag("-i"),
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "grok",
        name: "Grok",
        detect: &["grok"],
        requires: &[],
        launch: &["grok"],
        process: &["grok"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: Some("grok-build"),
    },
    AgentDef {
        id: "muse",
        name: "Muse",
        detect: &["muse"],
        requires: &[],
        launch: &["muse", "--trust-workspace"],
        process: &["muse"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "dsh",
        name: "DeepSeek Harness",
        detect: &["dsh-tui", "dst"],
        requires: &["dsh"],
        launch: &["dsh-tui", "."],
        process: &["dsh"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: Some("dsh-tui"),
    },
    AgentDef {
        id: "zcode",
        name: "ZCode",
        detect: &["zcode"],
        requires: &[],
        launch: &["zcode"],
        process: &["zcode-cli"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "devin",
        name: "Devin",
        detect: &["devin"],
        requires: &[],
        launch: &["devin"],
        process: &["devin"],
        prompt: PromptMode::Argv,
        separator: true,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "jcode",
        name: "Jcode",
        detect: &["jcode"],
        requires: &[],
        launch: &["jcode"],
        process: &["jcode"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::Flag("--resume"),
        default_disabled: false,
        osc_app: None,
    },
    AgentDef {
        id: "reasonix",
        name: "Reasonix",
        detect: &["reasonix"],
        requires: &[],
        launch: &["reasonix"],
        process: &["reasonix"],
        prompt: PromptMode::StdinAfterStart,
        separator: false,
        model_flag: None,
        effort_flag: None,
        session_flag: None,
        resume: Resume::None,
        default_disabled: false,
        osc_app: None,
    },
];

/// L'agent d'identifiant `id`.
pub fn find(id: &str) -> Option<&'static AgentDef> {
    CATALOG.iter().find(|d| d.id == id)
}

/// L'agent dont `name` (nom court du processus au premier plan) est un processus attendu ; le premier du
/// catalogue gagne (`claude` avant `claude-agent-teams`). Un interpréteur (`node`, `python`…) n'identifie
/// jamais un agent seul.
pub fn by_process(name: &str) -> Option<&'static AgentDef> {
    if name.is_empty() {
        return None;
    }
    CATALOG.iter().find(|d| d.process.contains(&name))
}

/// L'agent d'un rapport OSC 7501 `app=…` : la valeur propre de l'agent (`claude-code` → `claude`), sinon son
/// identifiant.
pub fn by_osc_app(app: &str) -> Option<&'static AgentDef> {
    CATALOG
        .iter()
        .find(|d| d.osc_app == Some(app))
        .or_else(|| find(app))
}

/// Lancement d'un agent : tout est optionnel.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchSpec<'a> {
    /// Surcharge de la commande (`agents.<id>.command`) : remplace [`AgentDef::launch`].
    pub command: Option<&'a [String]>,
    /// Arguments ajoutés après la commande (`agents.<id>.args`).
    pub extra_args: &'a [String],
    pub prompt: Option<&'a str>,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub session_id: Option<&'a str>,
    /// Drapeaux de permission choisis par le démon (`--permission-mode acceptEdits`,
    /// `-s workspace-write`…), posés après le modèle et l'effort, avant l'invite.
    pub permission_args: &'a [String],
}

/// Reprise d'une session.
#[derive(Debug, Clone, Copy)]
pub struct ResumeSpec<'a> {
    /// Surcharge de la commande (`agents.<id>.command`) : remplace [`AgentDef::launch`].
    pub command: Option<&'a [String]>,
    pub session_id: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub permission: Option<&'a str>,
}

/// Arguments de modèle, d'effort et de permission. Codex prend l'effort par `-c` ; une permission
/// `default` ou `bypassPermissions` n'est jamais émise (spec §5.7) ; Claude prend la sienne par
/// `--permission-mode`, Codex seulement `acceptEdits` (`-s workspace-write`).
fn options(
    def: &AgentDef,
    model: Option<&str>,
    effort: Option<&str>,
    permission: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(flag), Some(m)) = (def.model_flag, model.filter(|m| !m.is_empty())) {
        out.extend([flag.to_owned(), m.to_owned()]);
    }
    if let Some(e) = effort.filter(|e| !e.is_empty()) {
        if def.id == "codex" {
            out.extend(["-c".to_owned(), format!("model_reasoning_effort={e}")]);
        } else if let Some(flag) = def.effort_flag {
            out.extend([flag.to_owned(), e.to_owned()]);
        }
    }
    let permission =
        permission.filter(|p| !p.is_empty() && *p != "default" && *p != "bypassPermissions");
    match (def.id, permission) {
        ("claude", Some(p)) => out.extend(["--permission-mode".to_owned(), p.to_owned()]),
        // « Modifications acceptées » de Codex : son bac à sable `workspace-write`.
        ("codex", Some("acceptEdits")) => {
            out.extend(["-s".to_owned(), "workspace-write".to_owned()])
        }
        _ => {}
    }
    out
}

/// Ligne de commande du lancement de `def`, mot par mot (jamais passée à un shell ici).
pub fn launch_argv(def: &AgentDef, spec: &LaunchSpec) -> Vec<String> {
    let mut argv: Vec<String> = match spec.command.filter(|c| !c.is_empty()) {
        Some(command) => command.to_vec(),
        None => def.launch.iter().map(|&w| w.to_owned()).collect(),
    };
    argv.extend(spec.extra_args.iter().cloned());
    if let (Some(flag), Some(id)) = (def.session_flag, spec.session_id) {
        argv.extend([flag.to_owned(), id.to_owned()]);
    }
    argv.extend(options(def, spec.model, spec.effort, None));
    argv.extend(spec.permission_args.iter().cloned());
    if let Some(prompt) = spec.prompt.map(str::trim).filter(|p| !p.is_empty()) {
        match def.prompt {
            PromptMode::Argv => {
                if def.separator {
                    argv.push("--".into());
                }
                argv.push(prompt.to_owned());
            }
            PromptMode::Flag(flag) => argv.extend([flag.to_owned(), prompt.to_owned()]),
            PromptMode::StdinAfterStart | PromptMode::None => {}
        }
    }
    argv
}

/// Ligne de commande de la reprise de `spec.session_id` ; `None` pour un agent sans reprise. Une
/// sous-commande suit le binaire, ses drapeaux de lancement après elle (`codex resume --no-daemon <id>`,
/// spec §5.7).
pub fn resume_argv(def: &AgentDef, spec: &ResumeSpec) -> Option<Vec<String>> {
    let launch: Vec<String> = match spec.command.filter(|c| !c.is_empty()) {
        Some(command) => command.to_vec(),
        None => def.launch.iter().map(|&w| w.to_owned()).collect(),
    };
    let options = options(def, spec.model, spec.effort, spec.permission);
    let mut argv = Vec::new();
    match def.resume {
        Resume::None => return None,
        Resume::Flag(flag) => {
            argv.extend(launch);
            argv.extend(options);
            argv.push(flag.to_owned());
        }
        Resume::Sub(sub) => {
            let mut words = launch.into_iter();
            argv.extend(words.next());
            argv.push(sub.to_owned());
            argv.extend(words);
            argv.extend(options);
        }
    }
    argv.push(spec.session_id.to_owned());
    Some(argv)
}

/// Nouvel identifiant de session (UUID v4 en minuscules), pour `--session-id`.
pub fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Variables d'identité d'un terminal Nyris (J6a, spec §5.3) : posées dans chaque terminal, retirées de
/// tout processus lancé hors d'un terminal.
pub const IDENTITY_VARS: [&str; 4] = [
    "NYRIS_TERMINAL_ID",
    "NYRIS_AGENT_TOKEN",
    "NYRIS_HOOK",
    "NYRIS_WORKSPACE_ID",
];

/// Invite normalisée avant son empreinte (`AgentHookEvent.prompt_hash`) : CRLF → LF, espaces et
/// tabulations de fin de ligne retirés. Partagée par `nyris hook` et la livraison (J6e).
pub fn normalize_prompt(prompt: &str) -> String {
    prompt
        .replace("\r\n", "\n")
        .split('\n')
        .map(|l| l.trim_end_matches([' ', '\t']))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Empreinte d'une ligne écrite (attribution, spec §5.14) : 64 premiers bits du SHA-256 de la ligne sans
/// espaces de fin ; `None` pour une ligne de moins de 4 caractères non blancs (`}`, `*/`). Partagée par
/// `nyris hook` et `AttributionGet` (J6e).
pub fn line_hash(line: &str) -> Option<u64> {
    use sha2::{Digest, Sha256};
    let line = line.trim_end();
    if line.chars().filter(|c| !c.is_whitespace()).count() < 4 {
        return None;
    }
    let digest = Sha256::digest(line.as_bytes());
    Some(u64::from_be_bytes(digest[..8].try_into().ok()?))
}

/// Hexadécimal en minuscules.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Octets d'un texte hexadécimal ; `None` s'il est mal formé.
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// Une ligne du dossier d'attente (`$NYRIS_HOME/agents/spool/<terminal>.jsonl`) : l'événement en JSON,
/// octets en hexadécimal, empreintes de lignes en hexadécimal (un `u64` ne tient pas dans un nombre
/// JSON sûr).
pub fn spool_line(ev: &nyris_protocol::v1::AgentHookEvent) -> String {
    use serde_json::{Value, json};
    let lines: Vec<Value> = ev
        .lines
        .iter()
        .map(|l| {
            let hashes: Vec<String> = l.hashes.iter().map(|h| format!("{h:016x}")).collect();
            json!({"path": l.path, "hashes": hashes})
        })
        .collect();
    json!({
        "terminal_id": ev.terminal_id,
        "token": hex(&ev.token),
        "agent": ev.agent,
        "event": ev.event,
        "stamp_ms": ev.stamp_ms,
        "agent_pid": ev.agent_pid,
        "session_id": ev.session_id,
        "transcript_path": ev.transcript_path,
        "cwd": ev.cwd,
        "permission_mode": ev.permission_mode,
        "model": ev.model,
        "source": ev.source,
        "reason": ev.reason,
        "notification_type": ev.notification_type,
        "message": ev.message,
        "session_title": ev.session_title,
        "tool_name": ev.tool_name,
        "agent_id": ev.agent_id,
        "prompt_hash": hex(&ev.prompt_hash),
        "prompt_title": ev.prompt_title,
        "effort": ev.effort,
        "config_dir": ev.config_dir,
        "version": ev.version,
        "lines": lines,
    })
    .to_string()
}

/// L'événement d'une ligne du dossier d'attente ; `None` si elle est illisible.
pub fn parse_spool_line(line: &str) -> Option<nyris_protocol::v1::AgentHookEvent> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let o = v.as_object()?;
    let text = |k: &str| {
        o.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let bytes = |k: &str| unhex(o.get(k).and_then(|v| v.as_str()).unwrap_or_default());
    let lines = o
        .get("lines")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|l| {
                    let hashes = l
                        .get("hashes")?
                        .as_array()?
                        .iter()
                        .filter_map(|h| u64::from_str_radix(h.as_str()?, 16).ok())
                        .collect();
                    Some(nyris_protocol::v1::LineHashes {
                        path: l.get("path")?.as_str()?.to_owned(),
                        hashes,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(nyris_protocol::v1::AgentHookEvent {
        terminal_id: text("terminal_id"),
        token: bytes("token")?,
        agent: text("agent"),
        event: text("event"),
        stamp_ms: o.get("stamp_ms")?.as_i64()?,
        agent_pid: o
            .get("agent_pid")
            .and_then(|v| v.as_u64())
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or_default(),
        session_id: text("session_id"),
        transcript_path: text("transcript_path"),
        cwd: text("cwd"),
        permission_mode: text("permission_mode"),
        model: text("model"),
        source: text("source"),
        reason: text("reason"),
        notification_type: text("notification_type"),
        message: text("message"),
        session_title: text("session_title"),
        tool_name: text("tool_name"),
        agent_id: text("agent_id"),
        prompt_hash: bytes("prompt_hash").unwrap_or_default(),
        prompt_title: text("prompt_title"),
        effort: text("effort"),
        config_dir: text("config_dir"),
        version: text("version"),
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(words: &[&str]) -> Vec<String> {
        words.iter().map(|&w| w.to_owned()).collect()
    }

    #[test]
    fn catalog_has_47_entries() {
        assert_eq!(CATALOG.len(), 47);
        let ids: std::collections::HashSet<_> = CATALOG.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), 47);
        for d in CATALOG {
            assert!(
                !d.detect.is_empty() && !d.launch.is_empty() && !d.process.is_empty(),
                "{}",
                d.id
            );
            assert!(!d.name.is_empty());
            assert!(!d.process.contains(&"node"), "{}", d.id);
        }
    }

    #[test]
    fn catalog_spec_values() {
        let claude = find("claude").unwrap();
        assert_eq!(claude.launch, ["claude"]);
        assert_eq!(claude.session_flag, Some("--session-id"));
        assert_eq!(claude.effort_flag, Some("--effort"));
        assert_eq!(claude.model_flag, Some("--model"));
        assert_eq!(claude.resume, Resume::Flag("--resume"));
        assert_eq!(claude.osc_app, Some("claude-code"));
        assert_eq!((claude.prompt, claude.separator), (PromptMode::Argv, true));
        let codex = find("codex").unwrap();
        assert_eq!(codex.launch, ["codex", "--no-daemon"]);
        assert_eq!(codex.model_flag, Some("-m"));
        assert_eq!(codex.resume, Resume::Sub("resume"));
        assert_eq!((codex.prompt, codex.separator), (PromptMode::Argv, true));
        let omp = find("omp").unwrap();
        assert_eq!(omp.launch, ["omp"]);
        assert_eq!(omp.session_flag, Some("--session-id"));
        assert_eq!(omp.model_flag, Some("--model"));
        assert_eq!(omp.effort_flag, Some("--thinking"));
        assert_eq!(omp.resume, Resume::Flag("--resume"));
        assert_eq!(by_process("claude").unwrap().id, "claude");
        assert_eq!(by_process("node"), None);
        assert_eq!(by_process(""), None);
        assert_eq!(by_osc_app("claude-code").unwrap().id, "claude");
        assert_eq!(by_osc_app("codex").unwrap().id, "codex");
        assert_eq!(by_osc_app("inconnu"), None);
    }

    #[test]
    fn launch_argv_claude() {
        let spec = LaunchSpec {
            session_id: Some("abc"),
            model: Some("opus"),
            prompt: Some("-x help"),
            ..Default::default()
        };
        assert_eq!(
            launch_argv(find("claude").unwrap(), &spec),
            s(&[
                "claude",
                "--session-id",
                "abc",
                "--model",
                "opus",
                "--",
                "-x help"
            ])
        );
        // Une invite « help » reste une invite.
        let help = LaunchSpec {
            prompt: Some("help"),
            ..Default::default()
        };
        assert_eq!(
            launch_argv(find("claude").unwrap(), &help),
            s(&["claude", "--", "help"])
        );
    }

    #[test]
    fn launch_argv_codex_no_daemon() {
        let spec = LaunchSpec {
            model: Some("o3"),
            effort: Some("high"),
            prompt: Some("fix"),
            ..Default::default()
        };
        assert_eq!(
            launch_argv(find("codex").unwrap(), &spec),
            s(&[
                "codex",
                "--no-daemon",
                "-m",
                "o3",
                "-c",
                "model_reasoning_effort=high",
                "--",
                "fix"
            ])
        );
    }

    #[test]
    fn launch_argv_override() {
        let command = s(&["/opt/c", "--x"]);
        let extra = s(&["--y", "1"]);
        let spec = LaunchSpec {
            command: Some(&command),
            extra_args: &extra,
            ..Default::default()
        };
        assert_eq!(
            launch_argv(find("claude").unwrap(), &spec),
            s(&["/opt/c", "--x", "--y", "1"])
        );
        let go = LaunchSpec {
            prompt: Some("go"),
            ..Default::default()
        };
        assert_eq!(
            launch_argv(find("gemini").unwrap(), &go),
            s(&["gemini", "--prompt-interactive", "go"])
        );
        assert_eq!(launch_argv(find("aider").unwrap(), &go), s(&["aider"]));
        let blank = LaunchSpec {
            prompt: Some("   "),
            ..Default::default()
        };
        assert_eq!(launch_argv(find("claude").unwrap(), &blank), s(&["claude"]));
        assert_eq!(find("claude-agent-teams").unwrap().requires, ["claude"]);
    }

    #[test]
    fn resume_argv_rules() {
        let claude = find("claude").unwrap();
        let spec = ResumeSpec {
            session_id: "id",
            command: None,
            model: Some("m"),
            effort: Some("high"),
            permission: None,
        };
        assert_eq!(
            resume_argv(claude, &spec).unwrap(),
            s(&[
                "claude", "--model", "m", "--effort", "high", "--resume", "id"
            ])
        );
        let with = |p| ResumeSpec {
            command: None,
            session_id: "id",
            model: None,
            effort: None,
            permission: p,
        };
        for p in ["default", "bypassPermissions"] {
            assert_eq!(
                resume_argv(claude, &with(Some(p))).unwrap(),
                s(&["claude", "--resume", "id"])
            );
        }
        assert_eq!(
            resume_argv(claude, &with(Some("plan"))).unwrap(),
            s(&["claude", "--permission-mode", "plan", "--resume", "id"])
        );
        assert_eq!(
            resume_argv(find("codex").unwrap(), &with(None)).unwrap(),
            s(&["codex", "resume", "--no-daemon", "id"])
        );
        assert_eq!(
            resume_argv(find("codex").unwrap(), &with(Some("acceptEdits"))).unwrap(),
            s(&[
                "codex",
                "resume",
                "--no-daemon",
                "-s",
                "workspace-write",
                "id"
            ])
        );
        for p in ["bypassPermissions", "plan"] {
            assert_eq!(
                resume_argv(find("codex").unwrap(), &with(Some(p))).unwrap(),
                s(&["codex", "resume", "--no-daemon", "id"]),
                "{p}"
            );
        }
        let command = s(&["/opt/claude"]);
        let over = ResumeSpec {
            command: Some(&command),
            ..with(None)
        };
        assert_eq!(
            resume_argv(claude, &over).unwrap(),
            s(&["/opt/claude", "--resume", "id"])
        );
        assert_eq!(resume_argv(find("aider").unwrap(), &with(None)), None);
    }

    #[test]
    fn spool_line_roundtrip() {
        let ev = nyris_protocol::v1::AgentHookEvent {
            terminal_id: "t".into(),
            token: vec![0xab; 16],
            event: "Stop".into(),
            stamp_ms: 12,
            agent_pid: 7,
            message: "« ligne »\n".into(),
            prompt_hash: vec![1, 2],
            lines: vec![nyris_protocol::v1::LineHashes {
                path: "/a.rs".into(),
                hashes: vec![u64::MAX, 3],
            }],
            ..Default::default()
        };
        let line = spool_line(&ev);
        assert!(!line.contains('\n'));
        assert_eq!(parse_spool_line(&line).unwrap(), ev);
        assert_eq!(parse_spool_line("{pas du json"), None);
        assert_eq!(parse_spool_line(r#"{"token":"zz","stamp_ms":1}"#), None);
    }

    #[test]
    fn session_ids_are_lowercase_v4() {
        let id = new_session_id();
        let parsed = uuid::Uuid::parse_str(&id).unwrap();
        assert_eq!(parsed.get_version_num(), 4);
        assert!(!id.chars().any(|c| c.is_ascii_uppercase()), "{id}");
    }
}
