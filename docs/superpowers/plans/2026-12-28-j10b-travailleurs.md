# J10b — Travailleurs supervisés : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §10). J10b (ce plan, **11 tâches**) part de `main`
**après la fusion de J10a**, en parallèle de J10d (un agent lourd chacun) ; J10c l'attend.

**Remplace `2026-12-24-j10b-travailleurs.md`** (historique, plus suivi : ses 236–253, `TeamRegister`, `OrchLimitsSet`
et `CleanupPolicy.orchestration_worker_days` sont caducs).

**Goal :** un coordinateur Claude lance trois travailleurs Codex dans trois espaces neufs, finit son tour, et chaque
`worker_done` le réveille ; un travailleur qui plante échoue sa tâche au troisième échec ; un redémarrage ne tue ni ne
relance personne ; aucun agent n'obtient accès complet, permission d'outil ou confiance d'un dépôt sans geste humain ;
`nyris claude-teams` ouvre une équipe Claude en panneaux natifs.

**Architecture :**
- **Protocole** : section `// J10b` de `proto/nyris/v1/orchestration.proto` (fichier de J10a) ; `daemon.proto`
  (Request 234–242, Response 115–117) ; `Workspace.created_by_dispatch = 54`, `TerminalInfo.dispatch_id = 28` et
  `team_id = 29`, `OperationResult.dispatch_id = 11`, `AgentHookEvent.tool_input = 26` ; capacité
  `orchestration.workers.v1` (`CAP_ORCH_WORKERS`). **Aucune migration** : `0015` de J10a porte tout J10.
- **Runtime** (pur) : `crates/nyris-runtime/src/{preamble.rs,tmux.rs}` (neufs) ; `agents.rs` (`permission_keys`) ;
  `client.rs` (une méthode par requête).
- **Démon** : neufs `orch/workers/{mod,start,limits,launch,item,consent,settle,recover,observe,life,permissions}.rs`,
  `orch/teams.rs`, `agents/codex_prepare.rs`, `db/orch_dispatches.rs` ; modifiés `server.rs`, `projects/create.rs`,
  `db/projects.rs`, `terminals/mod.rs`, `agents/{mod.rs,launch.rs}`, `confirm.rs`,
  `upkeep/cleanup/{evidence.rs,rules.rs}` ; tests `tests/{workers.rs,teams.rs}` (neufs), `tests/upkeep.rs`.
- **CLI** : neufs `crates/nyris-cli/src/{orch_workers.rs,claude_teams.rs}` ; modifiés `orchestration.rs` (J10a),
  `agent.rs` (J8b, `hooks prepare-codex`), `hook.rs` (J6a, `tool_input`), `main.rs` (`claude-teams`, `tmux` caché).
- **App** : une seule touche (T10) : « Claude (équipes) » du menu « Nouvel agent » (`nyris-app/src/agents/menu.rs`).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14, rusqlite 0.44, clap 4, serde_json, sha2, gpui `=0.3.0`,
gpui-kit 1.0.0 ; `git`, `claude`, `codex` (faux en test). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md` : §2 objectifs 1 et 3 ; §3 ; §5.1 ;
§5.2 ; **§5.6 et §5.7 en entier** ; §5.9 (lignes travailleurs) ; §5.10 ; §5.11 ; §5.12 (délégation) ; §5.13 ; §5.20
et §5.22 (J10b, codes) ; §5.21 ; §6 ; §8 ; §9 ; §10, §10.1 ; §11. **§15 prime** : 15.1 points 1, 6, 7, 8 ; Q1–Q5,
Q12, Q13, Q18, Q19 ; 15.3 points 1, 3, 4, 6, 7.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` :
- `src/cli/specs/{orchestration,orchestration-worker-specs}.ts` (verbes, options) ;
  `src/shared/orchestration/{orchestration-timing-budgets,workers/nested-worker-depth}.ts` ;
- `src/main/runtime/orchestration/` : `workers/launch/worker-dispatch-preamble.ts`,
  `db/dispatch-context/{dispatch-completion,dispatch-circuit-breaker}.ts`,
  `coordinator/escalation/coordinator-escalation-triage.ts` ;
- `src/shared/terminal/input/agent-smart-keys.ts` (Claude : `1` accepte, Échap refuse ; Codex : `y` accepte, `n`
  refuse « cette demande seule », car Échap « drop every queued approval ») ;
- `src/main/runtime/terminal/{launch/claude-agent-teams-shim-env,agent-teams/claude-agent-teams-tmux-dispatcher}.ts`,
  `src/shared/agent-launch/startup/claude-agent-teams-tmux-compat.ts` (`isDirectClaudeCommand`, `--teammate-mode`) ;
- `src/cli/runtime/connection/runtime-access-denied.ts`, `src/cli/specs/agent-hooks.ts`.

**Écarts avec la spec et décisions du plan :**
1. Ruling: `CodexPrepare` et `TeamTmux` répondent par `WorkerOutput` (champ `items`) ; `WorkerEnd` et
   `WorkerPermission` par `OrchReceipt` de J10a — le bloc J10b n'a que trois réponses (115–117) et 125–129 restent
   à l'après-J10 — coût si faux : une sortie JSON moins typée pour quatre commandes.
2. Ruling: `dispatch --task <t> --terminal <id> --inject` est la forme d'Orca de `worker-start --task --terminal` :
   la CLI envoie `WorkerStart`. `OrchDispatch` ne crée jamais d'affectation : `INJECT` renvoie le préambule rangé à
   la cible (`brief --dispatch <d> --inject`), `SHOW` sert `dispatch-show` et l'aperçu de `dispatch` sans
   `--inject`, `BRIEF` sert `brief` — une seule voie d'adoption garde un seul jeu de gardes (§5.7) — coût si faux :
   `dispatch` sans `--inject` n'est qu'un aperçu, et la sortie le dit.
3. Ruling: en J10b, la proposition d'`approve` part par le courrier pour l'humain de J10a, que J6c notifie ; le clic
   ouvre l'espace de l'exécution (comportement de J10a), et le sujet nomme le terminal ou le chat du travailleur —
   la consigne réserve l'app à l'entrée de menu, et la carte arrive en J10c — coût si faux : un clic de plus jusqu'à
   J10c. La mention « Travailleur de <exécution> » sur la carte d'espace (§5.10) passe aussi à J10c.
4. Ruling: la ligne d'activité du travailleur muet (§5.6 cas 4) est écrite par J10c ; J10b envoie l'escalade —
   `activity.v1` est la capacité de J10c — coût si faux : le fil ne montre les muets qu'en J10c.
5. Ruling: liste blanche de `claude-teams` (§15.3 point 4), pour une équipe ouverte par un appelant non humain :
   - tête : `--model`, `--resume`/`-r`, `--continue`/`-c`, `-p`/`--print`, `--teammate-mode`, `--verbose` ;
   - coéquipier (`split-window`, `respawn-pane`) : les mêmes, plus `--agent-id`, `--agent-name`, `--team-name`,
     `--agent-color`, `--parent-session-id`, `--plan-mode-required` (vérifiés au Step 0 de la tâche 10) ;
   - pour toute équipe, `split-window` n'accepte qu'une commande directe de `claude` (`isDirectClaudeCommand`
     d'Orca : ni `;&|<>` ni accent grave, premier mot `claude`) ; une équipe ouverte par un humain garde ses options —
   un agent ne doit rien glisser à Claude qui élargisse ses droits, et l'humain a consenti à l'ouverture — coût si
   faux : une option utile manque à une équipe d'agent ; elle s'ajoute en une ligne.
6. Ruling: `bypass_consented` d'une équipe vit en mémoire, faux après un redémarrage — pas de table sans migration,
   et faux est le côté sûr — coût si faux : une équipe humaine relancée perd ses options de contournement.
7. Ruling: `tool_input` passe par `projects/redact.rs::redact` avant d'entrer dans le corps d'une escalade, seul
   endroit où il touche la base — une commande peut porter un jeton — coût si faux : un faux positif masqué.
8. Ruling: les touches de permission vivent dans `nyris_runtime::agents::permission_keys(id)`, pas dans `AgentDef`
   — deux agents sur 47 en ont — coût si faux : une petite table à côté du catalogue.
9. Ruling: l'affectation passe `running` à la première entrée `working` vue par J6 ou J7 après `ready` — Q5 nomme
   l'état sans dire quand — coût si faux : un état de plus à l'affichage, aucune règle n'en dépend.

## Numéros de J10b (recopiés de la spec §10.1 et §15.4)

| Ressource | Numéros de J10b |
|---|---|
| `Request` (`daemon.proto`) | 234 `worker_start`, 235 `worker_get`, 236 `worker_read`, 237 `worker_list`, 238 `worker_end`, 239 `worker_permission`, 240 `orch_dispatch`, 241 `codex_prepare`, 242 `team_tmux` |
| `Response` | 115 `worker`, 116 `workers`, 117 `worker_output` |
| `Event`, `AppCommand` | — (J10b publie `OrchChanged`, Event 35 de J10a) |
| `AgentHookEvent` (`agent.proto`, bloc J10 26–35) | 26 `tool_input` |
| `Workspace` (`project.proto`, bloc J10 54–63) | 54 `created_by_dispatch` |
| `TerminalInfo` (`terminal.proto`, bloc J10 28–37) | 28 `dispatch_id`, 29 `team_id` |
| `OperationResult` (`worktree.proto`, bloc J10 11–20) | 11 `dispatch_id` |
| `CleanupPolicy`, `WorkspaceUpdate`, `ProjectSettings` | inchangés |
| Migration | aucune (`0015_orchestration.sql` de J10a : `orch_dispatches`, `orch_human_cards`, `workspaces.created_by_dispatch`, `terminals.team_id`) |
| Capacité | `orchestration.workers.v1` |

Règles (§10.1) : Step 0 de T1 ; un plan à court de place s'arrête et le signale, sans déborder. Messages dans la
section `// J10b` de `orchestration.proto`, chaque requête avec `OrchCaller caller = 1` (§5.2).

## Carte du parallélisme

Un seul agent lourd (J10d à côté) : **1 → … → 8 → (9 ∥ 10) → 11** ; 9 et 10 ne dépendent que de 1 et 2.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{orchestration,daemon,project,terminal,worktree,agent}.proto`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | démon puis CLI | 2–4 | `nyris-runtime/src/preamble.rs`, `nyris-daemon/src/{orch/workers/{mod,start,limits,launch,item,consent}.rs,db/orch_dispatches.rs,db/projects.rs,projects/create.rs,terminals/mod.rs,agents/launch.rs,confirm.rs,server.rs}`, `nyris-cli/src/{orch_workers.rs,orchestration.rs,main.rs}` |
| 3 | démon puis CLI | 5–8 | `nyris-daemon/src/{orch/workers/{settle,recover,observe,life,permissions}.rs,agents/mod.rs,server.rs,lib.rs}`, `nyris-runtime/src/agents.rs`, `nyris-cli/src/{hook.rs,orch_workers.rs}` |
| 4 | démon, CLI, app | 9, 10 | `nyris-daemon/src/{agents/codex_prepare.rs,upkeep/cleanup/{evidence,rules}.rs,orch/teams.rs}`, `nyris-runtime/src/tmux.rs`, `nyris-cli/src/{agent.rs,claude_teams.rs,main.rs}`, `nyris-app/src/agents/menu.rs` |
| 5 | seule | 11 | `nyris-cli/tests/e2e.rs`, guides `nyris-orchestration`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

**Fichiers partagés avec J10d** — à la fusion, **le second fusionné garde les lignes des deux** (spec §10) :
- `daemon.proto` (oneofs, blocs disjoints) ; `worktree.proto` (ici `OperationResult.dispatch_id = 11`, J10d
  `WorkspaceCreate.from_item = 24`) ;
- `nyris-protocol/src/lib.rs` (`CAP_*`), `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` (`dispatch`,
  `mutates`, `CAPABILITIES`) ;
- `nyris-daemon/src/projects/create.rs` (ici `created_by_dispatch`, J10d espace depuis un élément) et
  `agents/launch.rs` (ici bornes, J10d agent d'un élément) ;
- `nyris-cli/src/main.rs` (sous-commandes) ; `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
- encadré d'un ticket : le second fusionné fait appeler `item_prompt` de J10d par `item::fetch` (T3), une seule
  voie d'encadré (report écrit par J10d).

## Global Constraints

**Protocole** (§3, §5.22, §15.2 Q5) :
- Additif derrière `orchestration.workers.v1` ; sans elle, la CLI refuse (« Ce démon ne gère pas <capacité> »).
- « Les écritures passent par la `WriteGate` (`mutates`) » ; `WorkerGet|Read|List`, `OrchDispatch` `SHOW`/`BRIEF`
  sont des lectures.
- Codes de J10b : `worker_limit`, `worker_depth`, `agent_readiness_timeout`, `circuit_broken`, `stop_unknown`,
  `release_unknown`, `deny_unsupported`, `deny_stale`, `placement_unsupported`, `integration_disabled` ; de J10a :
  `dispatch_not_found`, `dispatch_settled`, `not_dispatch_owner`, `not_run_coordinator`, `task_not_ready` ;
  réutilisés : `bad_agent_token`, `not_an_agent_terminal` (J6a), `confirmation_required`, `term_send_refused` (J8).
- États (Q5) : `starting`, `ready`, `running`, `settled` (`outcome` : `succeeded`, `failed`, `exited`, `lost`,
  `abandoned`, `circuit_broken`), `released`, `outcome_unknown` ; vie `live|exited|unverifiable` calculée à
  l'affichage ; transitions = `nyris_runtime::orch::dispatch_transition` (J10a).

**Sortie de la CLI** (J8) : JSON nu, champs seulement ajoutés ; erreurs sur stderr ; codes 0, 1, 2, 3 (« confirmation
ou geste humain requis »), 124 ; `--on`, `--environment` → `placement_unsupported` « Serveurs appairés : J11 ».

**Consentement** (§5.7, §5.9, §15.2 Q2, §15.3.6) :
- « l'accès complet n'est possible que si un humain répond, et `--yes` n'y suffit pas (`confirmation_required`,
  sortie 3) » ; « toujours `HumanConfirm` de J8a » ; « `worker-start` est confirmé entier, à empreinte égale ».
- « un agent ne peut pas adopter comme travailleur […] un agent que J6 voit en accès complet ou en
  `bypassPermissions` » ; « Mode de permission inconnu […] : refusé à l'adoption par un appelant agent ».
- « un agent appelant ne satisfait jamais la confiance des scripts de setup […] ni celle d'un chat » ; « `approve`
  n'est qu'une proposition » ; « outil et commande sont tirés de la demande enregistrée par J6 ou J7 ».
- `worker-stop`, `worker-release` : destructives de J8 ; bornes : app seulement (`j10_settings_set`, 259, J10a).

**Sécurité** (§8) : « Le pont tmux ne touche que son équipe » ; « `claude-teams` venu d'un agent perd ses options de
contournement » ; « Le bac à sable de Codex n'est jamais élargi par Nyris » ; « Le démon journalise les identifiants
[…] et les codes, jamais le corps d'un message, une consigne, un texte de ticket ni un jeton » (ni `tool_input`) ;
jamais de secret dans un journal, le dépôt, `argv` ou l'environnement ; la cale `tmux` n'écrit aucun jeton ; tout
ticket inséré par `--item` est encadré « Contenu non fiable ».

**Interface** (T10 seulement) : Atelier, graphite `#0e0f11`, barre latérale `#121316` ; un seul accent ambre
`#e0a458` (focus, non-lu, setup en cours, ligne de dépôt) ; français ; tailles par `zoom::scaled` ; clavier d'abord.

**Machine et tests** :
- `uptime` avant toute construction lourde (charge au-dessus du nombre de cœurs → attendre et prévenir) ;
  `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` avant les tests du démon ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>`.
- **Portes** de chaque tâche (le démon change dans toutes) : `nice -n 10 cargo clippy -j 3 --workspace --all-targets
  -- -D warnings` ; clippy Windows du démon (faux compilateur C de J9a) : `nice -n 10 cargo clippy -j 3 --target
  x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- Faux `claude` et `codex`, `HOME` et `NYRIS_HOME` temporaires ; aucun implémenteur ne lance `nyris-app` ; aucune
  commande réseau ; aucun `sleep` fixe (`tokio::time::pause` ou horloge injectée) ; aucun code GPL lu.

**Commits** : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.

## Review Focus

1. **Un coordinateur qui se donne l'accès complet** : `--full-access --yes` d'un agent ; adoption d'un Claude en
   `bypassPermissions` ou d'un agent au mode inconnu ; requête confirmée puis modifiée avant l'envoi ; `claude-teams
   --dangerously-skip-permissions` d'un agent. → T4 (`orch_consent`, `full_access_digest_bound`,
   `adopt_unknown_mode_refused`), T10 (`teams_allowlist`).
2. **Un travailleur cru mort qui vit** : redémarrage, chat arrêté par le démon, muet 30 min, vie `unverifiable` :
   rien arrêté ni relancé ; `lost` garde la tâche `dispatched`. → T6 (`orch_restart_recovery`,
   `silent_worker_escalates_once`).
3. **Une touche sur la mauvaise question** : `deny` ou « Autoriser une fois » après un changement de demande (autre
   `since_ms`) ou pendant une frappe humaine → `deny_stale`, rien écrit. → T8 (`deny_stale_no_key`,
   `allow_once_same_guard`).
4. **Un compte rendu usurpé** : `worker_done` d'un autre jeton, d'une affectation réglée, du coordinateur ;
   `--report-path` hors du worktree. → T5 (`orch_worker_done_settles`, `report_path_confined`).
5. **Le pont tmux hors de son équipe** : `send-keys`/`kill-pane` étrangers, `split-window` avec `;` ou sans
   `claude`, `send-keys` sur une permission. → T10 (`foreign_pane_refused`, `split_command_direct_only`).
6. **Le nettoyage qui retire un travailleur vivant** : affectation non réglée → bloquant ; libérée depuis 24 h − 1 ms
   → aucune raison. → T9 (`cleanup_worker_evidence`, `protections_has_17`).

---

### Task 1 : contrat (bloc J10b), capacité `orchestration.workers.v1`

**Files :** Modify `proto/nyris/v1/{orchestration.proto,daemon.proto,project.proto,terminal.proto,worktree.proto,
agent.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces trois fichiers Rust.

**Interfaces :**
- Consumes (J10a) : `OrchCaller`, `OrchReceipt`, `OrchChanged`, section `// J10b` de `orchestration.proto`.
- Produces (section `// J10b`) :
  - `enum WorkerPlacement { PLACEMENT_CURRENT = 0; PLACEMENT_SELECTOR = 1; PLACEMENT_NEW_CHILD = 2;
    PLACEMENT_NEW_TOP_LEVEL = 3; }` ; `enum WorkerSurface { SURFACE_DEFAULT = 0; SURFACE_TERMINAL = 1; SURFACE_CHAT =
    2; }` ; `enum WorkerSetup { SETUP_INHERIT = 0; SETUP_RUN = 1; SETUP_SKIP = 2; }` ; `enum WorkerPermissionMode
    { WORKER_PERMISSION_DEFAULT = 0; WORKER_PERMISSION_EDITS = 1; WORKER_PERMISSION_FULL_ACCESS = 2; }`.
  - `WorkerStart { OrchCaller caller = 1; string request_id = 2; string task_id = 3; string spec = 4; string
    task_title = 5; string agent = 6; string terminal_id = 7; WorkerPlacement placement = 8; string workspace = 9;
    string project = 10; string base_branch = 11; string name = 12; string model = 13; string effort = 14;
    WorkerPermissionMode permission = 15; WorkerSurface surface = 16; string item_ref = 17; WorkerSetup setup = 18;
    bool keep_open = 19; string retry_of = 20; uint32 timeout_ms = 21; }` → `Operation` (résultat
    `OperationResult { workspace_id, dispatch_id }`).
  - `WorkerGet { OrchCaller caller = 1; string dispatch_id = 2; }` ; `WorkerRead { OrchCaller caller = 1; string
    dispatch_id = 2; string source = 3; uint32 limit = 4; }` ; `WorkerList { OrchCaller caller = 1; string run_id = 2;
    repeated string states = 3; }`.
  - `enum WorkerEndAction { WORKER_END_UNSPECIFIED = 0; WORKER_END_STOP = 1; WORKER_END_ABANDON = 2;
    WORKER_END_RELEASE = 3; WORKER_END_KEEP_OPEN = 4; WORKER_END_RETAIN = 5; }` ; `WorkerEnd { OrchCaller caller = 1;
    string request_id = 2; string dispatch_id = 3; WorkerEndAction action = 4; bool off = 5; }` → `OrchReceipt`.
  - `enum PermissionVerb { PERMISSION_VERB_UNSPECIFIED = 0; PERMISSION_VERB_APPROVE = 1; PERMISSION_VERB_DENY = 2; }`
    ; `WorkerPermission { OrchCaller caller = 1; string request_id = 2; string dispatch_id = 3; PermissionVerb verb =
    4; string prompt_ref = 5; string reason = 6; }` → `OrchReceipt` (`state` : `proposed` ou `denied`).
  - `enum DispatchMode { DISPATCH_MODE_UNSPECIFIED = 0; DISPATCH_MODE_INJECT = 1; DISPATCH_MODE_SHOW = 2;
    DISPATCH_MODE_BRIEF = 3; }` ; `OrchDispatch { OrchCaller caller = 1; string request_id = 2; DispatchMode mode = 3;
    string dispatch_id = 4; string task_id = 5; string terminal_id = 6; bool with_preamble = 7; }`.
  - `CodexPrepare { OrchCaller caller = 1; string account_id = 2; }` ; `TeamTmux { OrchCaller caller = 1; string
    team_id = 2; repeated string argv = 3; }`.
  - `Worker { string dispatch_id = 1; string task_id = 2; string run_id = 3; string target_kind = 4; string target_id
    = 5; string workspace_id = 6; string agent = 7; string model = 8; string effort = 9; WorkerPermissionMode
    permission = 10; string surface = 11; uint32 depth = 12; bool keep_open = 13; string state = 14; string outcome =
    15; string stop_reason = 16; string report = 17; string report_path = 18; repeated string files_modified = 19;
    string liveness = 20; string waiting = 21; repeated string next = 22; string retry_of = 23; uint32 chain_failures
    = 24; string preamble = 25; string note = 26; int64 started_at = 27; int64 settled_at = 28; int64 auto_release_at
    = 29; int64 released_at = 30; int64 last_heard_at = 31; }` (`waiting` : `permission`, `question`, `auth`,
    `repo_trust` ou vide) ; `Workers { repeated Worker workers = 1; }` ; `WorkerOutput { string dispatch_id = 1;
    string source = 2; string text = 3; int32 exit_code = 4; repeated string items = 5; }`.
  - Champs partagés : `Workspace.created_by_dispatch = 54` ; `TerminalInfo.dispatch_id = 28`, `team_id = 29` ;
    `OperationResult.dispatch_id = 11` ; `AgentHookEvent.tool_input = 26` (« 4 Kio au plus »).
  - `lib.rs` : `pub const CAP_ORCH_WORKERS: &str = "orchestration.workers.v1";` ; `client.rs` : `worker_start` (rend
    `OperationStarted`, forme de `workspace_create`), `worker_get`, `worker_read`, `worker_list`, `worker_end`,
    `worker_permission`, `orch_dispatch`, `codex_prepare`, `team_tmux`, chacune `require(CAP_ORCH_WORKERS)`.
  - `server.rs` : capacité dans `CAPABILITIES` ; bras 234–242 en `unsupported` jusqu'à leur tâche ; `mutates()` vrai
    pour `WorkerStart`, `WorkerEnd`, `WorkerPermission`, `OrchDispatch` en `INJECT`, `CodexPrepare`, `TeamTmux`.
- [ ] **Step 0 :** numéros libres (`grep -n` de `= 234;` à `= 242;` et de 115 à 117 dans `daemon.proto` ; 54 dans
  `Workspace`, 28 et 29 dans `TerminalInfo`, 11 dans `OperationResult`, 26 dans `AgentHookEvent`) ; un numéro pris →
  s'arrêter et le signaler. Noms amont vérifiés après fusion, écarts écrits dans l'en-tête de ce plan :
  - J10a : `Principal`, `sender_of`, `orch/{mail,receipts,authority,settings,runs,ps}.rs`, `mail::send` (contrôles
    de `worker_done`), `confirm.rs::human_gesture`, `naming.rs::ticket_branch`, `orch.rs::dispatch_transition` ;
  - J8a : `HumanConfirm`, `Confirmations::take`, `consent::confirm`, `guard::input_refused`, `Terminals::mark`,
    `caller_human_possible`, `PaneSplit` ; J8b : `lifts_permissions`, `describe`, `is_full_access`, `agent.rs` ;
  - J6b : `AgentLaunch`, `CodexRpc`, `approve`, `trust_project`, `agents/{launch,menu}.rs` ; J6d : `CODEX_HOME` ;
    J6e : `Sender::send` ; J7a–J7c : `ChatCreate`, `ChatStop`, « refuser une fois » ; J3c : `projects/trust.rs`.
- [ ] **Step 1 : tests rouges** :
  - `workers_messages_roundtrip` : `WorkerStart` aux 21 champs posés, encodé puis décodé, égal ; `Worker` à deux
    lignes `next` ; `WorkerEnd { action: RETAIN }` relu `RETAIN`.
  - `shared_fields_default_empty` (messages d'avant J10b → champs neufs vides) ; `worker_methods_need_cap` (sans
    capacité : refus, rien envoyé) ; `workers_cap_announced` (`HelloAck` la contient ; bras 234 → `unsupported`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  workers_messages shared_fields_default worker_methods_need workers_cap` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « protocole : travailleurs supervisés (bloc J10b) ».

### Task 2 : `worker-start` — placement, lignée, bornes, reçu, confiance du dépôt

**Files :** Create `crates/nyris-daemon/src/orch/workers/{mod.rs,start.rs,limits.rs}`,
`crates/nyris-daemon/src/db/orch_dispatches.rs`, `crates/nyris-cli/src/orch_workers.rs`,
`crates/nyris-daemon/tests/workers.rs`, `crates/nyris-cli/tests/orch_workers.rs` ; Modify
`crates/nyris-daemon/src/{orch/mod.rs,db.rs,db/projects.rs,projects/create.rs,agents/launch.rs,server.rs}`,
`crates/nyris-cli/src/{orchestration.rs,main.rs}` ; Test : `#[cfg(test)]` de `start.rs`, `limits.rs`, les deux
fichiers de `tests/`.

**Interfaces :**
- Consumes : `operations::{start, OpHandle}` (`projects/operations.rs`) ; `projects::create`,
  `WorkspaceCreate.parent_id = 9`, parent inféré du pair (J10a, §15.1.8) ; `wait-for-setup` (J6b) ;
  `projects/trust.rs` ; résolution d'espace de J8a ; reçus, `run_current`, `task_create`, `ticket_branch` (J10a) ;
  `orch/settings.rs` (`orchestration.maxDepth`, `maxLiveWorkers`, `maxLiveWorkersPerRun`).
- Produces :
  - `db/orch_dispatches.rs` : `pub(crate) struct DispatchRow` (colonnes de `orch_dispatches`, §5.21) ;
    `Db::{dispatch_insert, dispatch_get, dispatch_set_state, dispatches_of_task, dispatches_of_run, dispatches_live,
    dispatch_by_target}` ; `dispatch_set_state` refuse ce que `dispatch_transition` refuse (`invalid_argument`).
  - `limits.rs` (en-tête : Orca `nested-worker-depth.ts`) : `pub(crate) struct Limits { pub max_depth: u32, pub
    max_live: u32, pub max_live_per_run: u32 }` (4, 16, 8) ; `pub(crate) fn admit(l: &Limits, depth: u32, live: u32,
    live_in_run: u32) -> Result<(), v1::Error>` (pur : `depth > max_depth` → `worker_depth` ; `live >= max_live` ou
    `live_in_run >= max_live_per_run` → `worker_limit`, « attendez qu'un travailleur rende compte ») ;
    `live_count(state)` = affectations non réglées + agents lancés par un appelant agent encore vivants (`agent
    launch` de J8b, coéquipiers de T10). `agents/launch.rs` : un `AgentLaunch` d'appelant agent passe `admit`
    (profondeur ignorée).
  - `start.rs` :
    - `pub(crate) enum Place { Existing(String), NewChild { parent: String }, NewTopLevel { project: String } }` ;
      `pub(crate) fn placement(req: &v1::WorkerStart, caller_ws: Option<&str>) -> Result<Place, v1::Error>` (pur :
      `CURRENT` hors espace → `invalid_argument` « pas dans un espace » ; `NEW_TOP_LEVEL` sans projet →
      `invalid_argument`) ;
    - `pub(crate) async fn start(state, conn, p: Principal, req: v1::WorkerStart, op: OpHandle)` : reçu d'abord (un
      `--retry-request` rejoue le résultat) ; `effort` sans `model` → `invalid_argument` ; `task_id` exige `ready`
      (`task_not_ready`), sinon `spec` crée la tâche (et l'exécution, au nom des 60 premiers signes, s'il n'y en a pas
      de courante) ; `admit` ; espace neuf par `projects::create` (nom `req.name`, sinon `ticket_branch` du titre) ;
      `created_by_dispatch` posé ; `keep_open` vrai d'office pour un espace neuf ; ligne en `starting`, `depth` =
      profondeur de l'appelant + 1 ; lancement (T3) ; `OperationResult { workspace_id, dispatch_id }`.
    - confiance : un appelant agent ne satisfait jamais la confiance du setup ; setup non approuvé → `starting`,
      `waiting = "repo_trust"`, `next = ["attend l'humain : confiance du dépôt"]`, opération finie avec ce reçu ;
      `pub(crate) async fn resume_after_trust(state, workspace_id)` reprend le lancement après l'approbation humaine.
  - `db/projects.rs` : `created_by_dispatch` lu, écrit, rendu dans `Workspace`.
  - CLI `orch_workers.rs` : `worker-start` (`--task | --spec | --spec-file <chemin|->`, `--task-title`, `--agent |
    --terminal`, `--worktree current|<sélecteur>|new-child|new-top-level`, `--project`, `--base-branch`, `--name`,
    `--model`, `--effort` (`requires = "model"`), `--permission default|edits`, `--full-access`, `--surface
    terminal|chat`, `--item`, `--setup run|skip|inherit`, `--keep-open`, `--retry-of`, `--retry-request`,
    `--timeout`) ; `--on`, `--environment` cachés → `placement_unsupported` ; attente de l'opération (forme de
    `workspace create`) ; JSON `Worker` ; texte « Travailleur <d-…> lancé dans <espace> (<agent>) » puis `next`.
- [ ] **Step 1 : tests rouges** :
  - `placement_rules` (quatre formes et deux refus) ; `admit_rules` (profondeur 5 → `worker_depth` ; 9ᵉ de
    l'exécution, 17ᵉ en tout → `worker_limit` ; 8ᵉ → `Ok`).
  - `tests/workers.rs` : `new_child_has_parent_and_dispatch` (`parent_id` = espace de l'appelant,
    `created_by_dispatch` = l'affectation, `keep_open` vrai, `OperationResult.dispatch_id` posé) ;
    `spec_without_run_creates_one` ; `setup_untrusted_waits_for_human` (aucun script ni agent lancé, `waiting:
    repo_trust` ; approbation par une connexion `Desktop` → lancement repris) ; `worker_start_retry_request` (même
    `request_id` → même `dispatch_id`, un seul espace) ; `orch_limits` (profondeur 5, 9ᵉ de l'exécution refusés ;
    `agent launch` d'un agent compté) ; `bad_branch_name_from_title` (titres `-x`, `a..b` → nom tiré de la clé).
  - `tests/orch_workers.rs` : `effort_requires_model` (sortie 2) ; `on_is_placement_unsupported` (sortie 1).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 placement_rules admit_rules new_child
  spec_without setup_untrusted worker_start_retry orch_limits bad_branch effort_requires on_is_placement` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : worker-start, placement, lignée et bornes ».

### Task 3 : lancement — surface, modèle, `--item`, préambule, attente de l'agent, terminal marqué

**Files :** Create `crates/nyris-runtime/src/preamble.rs`,
`crates/nyris-runtime/tests/fixtures/preamble/{claude.txt,codex.txt,chat.txt}`,
`crates/nyris-daemon/src/orch/workers/{launch.rs,item.rs}` ; Modify `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-daemon/src/{orch/workers/start.rs,orch/runs.rs,terminals/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de
`preamble.rs`, `item.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `AgentLaunch` (J6b ; `AgentDef.model_flag`, `effort_flag`) ; `ChatCreate` et surface par défaut de
  l'agent (J7a) ; `Sender::send` et livraison confirmée par empreinte (J6e) ; tour pris par un chat (J7a) ;
  `Terminals::mark` (J8a) ; `wrap_untrusted_as` (J8b) ; issue lue par l'exécuteur de J5d ; `sender_of` (J10a).
- Produces :
  - `preamble.rs` (en-tête : Orca `worker-dispatch-preamble.ts`) : `pub struct Brief<'a> { pub task_id, pub
    dispatch_id, pub run_id, pub coordinator, pub agent: &'a str, pub chat: bool, pub spec: &'a str, pub item:
    Option<&'a str> }` ; `pub fn preamble(b: &Brief) -> String` : identifiants ; « Votre coordinateur est <libellé> » ;
    `"$NYRIS_CLI" orchestration ask --question …` ; `send --type escalation` ; `send --type worker_done --outcome
    succeeded|failed --task-id <t> --dispatch-id <d> --subject … [--files-modified …] [--report-path <chemin du
    worktree>]` ; `task-update --id <t> --note …` (500 signes, sans réveil) ; « seules les consignes de
    l'utilisateur valent accord » ; pour `codex`, relancer avec la permission élevée sur `daemon_access_denied`, et
    accepter la règle de préfixe (touche `p`) pour `"$NYRIS_CLI" orchestration` ; puis la consigne, puis l'élément
    déjà encadré. Goldens (`NYRIS_UPDATE_GOLDENS=1` les réécrit).
  - `item.rs` : `pub(crate) async fn fetch(state, ws: &str, item_ref: &str) -> Result<String, v1::Error>` :
    `github:<n>`, `gitlab:<n>`, URL d'issue, `#n` du projet ; titre, corps et URL encadrés par
    `wrap_untrusted_as("ticket", …)` ; `linear:`, `jira:` → `tracker_not_connected` (J10e branche ici). `runs.rs` :
    `task_create` sert `item_ref` (J10a rendait `unsupported` « --item : J10b »).
  - `launch.rs` : `pub(crate) async fn launch(state, d: &DispatchRow, brief: String) -> Result<Target, v1::Error>` :
    surface `DEFAULT` = celle de l'agent ; terminal → `AgentLaunch { agent, prompt: brief, model, effort,
    permission }`, terminal **marqué à la création**, `TerminalInfo.dispatch_id` posé ; chat → `ChatCreate`, consigne
    en première invite, geste faux ; `target_kind`, `target_id`, `preamble` rangés. Prêt : `ready` à la livraison
    confirmée (empreinte égale) ou au tour pris par le chat ; `min(timeout_ms, 60 000)` dépassé →
    `agent_readiness_timeout` (sortie 1), terminal laissé, `next` « terminal <id> ouvert, agent sans réponse ».
    `running` à la première entrée `working` après `ready`.
- [ ] **Step 1 : tests rouges** :
  - `preamble.rs` : `preamble_goldens` (Claude, Codex, chat) ; `codex_has_sandbox_advice` (absent pour Claude) ;
    `item_framed_free_spec_not` (élément → « Contenu non fiable (ticket) » ; consigne qui cite `#412` → aucun
    encadré) ; `preamble_cites_cli_by_variable` (aucun `nyris` nu hors `"$NYRIS_CLI"`).
  - `item.rs` : `item_ref_forms` (`github:412`, URL d'issue, `!45` refusé, `linear:abc/ENG-1` →
    `tracker_not_connected`).
  - `tests/workers.rs` : `worker_terminal_marked` (`agent_marked`, `dispatch_id` ; `caller_human_possible` faux pour
    un enfant du terminal) ; `readiness_timeout` (faux agent muet, horloge suspendue → code à 60 s, terminal vivant) ;
    `orch_chat_worker` (faux pair JSON-lines de J7a : tour pris → `ready`, `target_kind = chat`) ;
    `model_and_effort_passed` (`argv` enregistré par le faux `codex`) ; `running_after_working` ;
    `task_create_item_framed` (`task-create --item github:7` → consigne encadrée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 preamble_ codex_has item_framed item_ref worker_terminal_marked readiness_timeout orch_chat_worker
  model_and_effort running_after task_create_item` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : lancement des travailleurs, préambule, attente de l'agent ».

### Task 4 : consentement — accès complet, adoption, `dispatch`, `dispatch-show`, `brief`

**Files :** Create `crates/nyris-daemon/src/orch/workers/consent.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/{start.rs,launch.rs},confirm.rs,server.rs}`,
`crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de `consent.rs`, `tests/workers.rs`,
`tests/orch_workers.rs`.

**Interfaces :**
- Consumes : `human_gesture` (J10a, sur `Confirmations::take` et `HumanConfirm` de J8a) ; `consent::confirm` (J8a) ;
  `lifts_permissions`, `describe`, `is_full_access` (J8b) ; `agent_sessions.permission_mode` (J6a) ; `Sender::send`
  (J6e) ; `ChatSend` (J7a).
- Produces :
  - `consent.rs` : `pub(crate) enum TargetMode { Guarded, FullAccess, Unknown }` ; `pub(crate) fn target_mode(mode:
    Option<&str>, chat: Option<&v1::Chat>) -> TargetMode` (pur : `bypassPermissions` ou accès complet →
    `FullAccess` ; mode absent, agent tapé à la main, Codex sans hook → `Unknown`) ; `pub(crate) fn needs_human(req:
    &v1::WorkerStart, target: Option<TargetMode>) -> bool`.
  - bras 234 : `needs_human` et `human_gesture(state, conn, &method)` faux → `confirmation_required`, rien créé ;
    l'empreinte couvre la requête **entière**, `request_id` compris ; `worker-start` n'a pas de `--yes`.
  - `confirm.rs` : `lifts_permissions` vrai pour ces `WorkerStart` ; `describe(WorkerStart)` → « Lancer <Agent> en
    accès complet comme travailleur de « <objectif> » dans « <espace> » : il pourra tout faire sans demander.
    Consigne : « <200 premiers signes> » » ou « Confier la tâche « <titre> » à <Agent> du terminal <libellé>, qui
    tourne <en accès complet | avec un mode de permission inconnu> ».
  - adoption (`WorkerStart.terminal_id`) : J6 voit un agent, sinon `not_an_agent_terminal` ; préambule par
    `Sender::send { when_idle: true }` avec l'en-tête d'expéditeur de J10a ; terminal marqué.
  - bras 240 : `SHOW` (`task_id` → affectation active ; `with_preamble` ; avec `terminal_id` sans affectation →
    aperçu : gardes, bornes et préambule calculés, rien créé) → `Worker` ; `BRIEF` → `WorkerOutput { source: "brief",
    text: préambule et consigne }` ; `INJECT` (coordinateur, humain ou l'affectation elle-même) → préambule rangé
    renvoyé par `Sender::send` ou `ChatSend` → `Worker`.
  - CLI : `--full-access` et l'adoption d'une cible `FullAccess`/`Unknown` passent par `consent::confirm` avec la
    requête exacte, envoyée ensuite octet pour octet (pas d'humain → sortie 3, rien envoyé) ; `dispatch --task
    --terminal --inject` → `WorkerStart` ; `dispatch` sans `--inject` → aperçu (« Aperçu seulement : ajoutez --inject
    pour confier la tâche ») ; `dispatch-show --task [--preamble]` ; `brief --dispatch [--inject]`.
- [ ] **Step 1 : tests rouges** :
  - `consent.rs` : `target_mode_rules` ; `needs_human_rules`.
  - `tests/workers.rs` : `orch_consent` (appelant agent : `--full-access` → `confirmation_required`, aucun espace ni
    terminal ; `--terminal` d'un Claude en `bypassPermissions` → idem ; humain dont l'app confirme → lancé) ;
    `full_access_digest_bound` (confirmation accordée, puis requête qui diffère par `spec` →
    `confirmation_required`) ; `adopt_unknown_mode_refused` (agent sans hook, appelant agent → refus) ;
    `adopt_injects_preamble` (cible gardée → préambule livré avec l'en-tête, `ready`) ; `brief_inject_resends` ;
    `dispatch_without_inject_previews` (aucune ligne `orch_dispatches`).
  - `tests/orch_workers.rs` : `full_access_no_human_exit_3` (aucun `WorkerStart` reçu par le faux démon) ;
    `worker_start_has_no_yes` (`--yes` → sortie 2).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 target_mode needs_human orch_consent full_access_ adopt_ brief_inject dispatch_without
  worker_start_has_no_yes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : accès complet humain, adoption gardée, dispatch et brief ».

### Task 5 : règlement — `worker_done`, sortie, `--retry-of`, disjoncteur

**Files :** Create `crates/nyris-daemon/src/orch/workers/settle.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/mod.rs,orch/mail.rs,agents/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de
`settle.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `mail::send` de J10a (type `worker_done`, `--outcome`, contrôles du propriétaire et de `report_path`,
  §15.2 Q18, §15.3.7) ; escalade et réveil (J10a) ; fin d'un agent au premier plan (J6a) ; sortie d'un chat et sa
  cause (J7a).
- Produces :
  - `settle.rs` (en-têtes : Orca `dispatch-completion.ts`, `dispatch-circuit-breaker.ts`) :
    - `pub(crate) const CIRCUIT_LIMIT: u32 = 3;` ; `pub(crate) fn chain_failures(rows: &[DispatchRow]) -> u32` (pur :
      échecs de démarrage et sorties sans compte rendu sur la chaîne `retry_of`, remis à zéro par un succès ; un
      `worker_done --outcome failed` ne compte pas) ;
    - `pub(crate) async fn on_worker_done(state, d: &DispatchRow, msg)` (appelé par `mail::send` après ses contrôles)
      : affectation réglée → `dispatch_settled` ; `succeeded` → tâche `completed`, `failed` → tâche `failed` ;
      rapport, `files_modified`, `report_path` (chaîne seule, jamais ouverte) rangés ; `settled` ; libération armée
      (T7) ;
    - `pub(crate) async fn on_exit(state, dispatch_id, cause: ExitCause)` : `AgentGone`, `ChatExited` →
      `settled/exited`, tâche remise `ready`, escalade ; chaîne à 3 → tâche `failed`, `result: circuit_broken`,
      affectation `settled/circuit_broken`, escalade qui le dit ; `ChatStoppedByDaemon` → rien compté (T6).
  - `--retry-of <d>` : nouvelle affectation de la même tâche, `retry_of` posé ; tâche `circuit_broken` → refus.
  - Si J10a n'a pas posé le confinement de `report_path` (Step 0), `settle.rs` gagne `pub(crate) fn
    report_path_ok(worktree: &Path, p: &str) -> bool` (lexical, jamais `canonicalize`) et `mail::send` l'appelle.
- [ ] **Step 1 : tests rouges** :
  - `settle.rs` : `chain_counts_exits_not_reported_failures` (2 sorties + 1 `failed` rapporté → 2) ;
    `third_failure_breaks` ; `success_resets_chain`.
  - `tests/workers.rs` : `orch_worker_done_settles` (`worker_done` du travailleur → tâche `completed`, coordinateur
    réveillé ; d'un autre jeton → `not_dispatch_owner` ; second → `dispatch_settled` ; du coordinateur pour son
    travailleur → `not_dispatch_owner`) ; `report_path_confined` (vraie affectation : `../x`, `/etc/passwd` →
    refus, affectation inchangée ; chemin vers un FIFO du worktree accepté sans blocage : jamais ouvert) ;
    `orch_exit_escalates` (faux agent qui quitte → `exited`, tâche `ready`, une escalade) ;
    `circuit_after_three_exits` (tâche `failed`, `circuit_broken`, `--retry-of` refusé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  chain_counts third_failure success_resets orch_worker_done report_path_confined orch_exit circuit_after` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : règlement des affectations et disjoncteur ».

### Task 6 : courses et redémarrages — les quatre cas, travailleur muet

**Files :** Create `crates/nyris-daemon/src/orch/workers/recover.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/{mod.rs,settle.rs},server.rs,lib.rs}` ; Test : `#[cfg(test)]` de
`recover.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : reprise des agents (J6b) et des chats (J7a) ; reçus `pending` et escalade (J10a).
- Produces (`recover.rs`, en-tête : Orca `coordinator-escalation-triage.ts`) :
  - `pub(crate) async fn on_startup(state)` :
    1. reçu `worker_start` resté `pending` → `outcome_unknown`, résultat `{workspace_id, terminal_id, chat_id}`
       laissés, affectation `outcome_unknown` ;
    2. affectation `ready`/`running` dont J6 reprend l'agent → gardée ; reprise impossible → `settled/lost`, tâche
       laissée `dispatched`, escalade ; rien relancé (seuls le coordinateur ou l'humain abandonnent, T7) ;
    3. chat arrêté par le démon lui-même → session reprise, affectation gardée, `chain_failures` inchangé ;
  - muet (cas 4) : `pub(crate) const SILENT_AFTER_MS: i64 = 30 * 60 * 1000;` ; veille par minute : `ready`/`running`
    sans sortie, tour de chat ni note depuis 30 min → une escalade par silence et `OrchChanged` ; jamais d'arrêt.
- [ ] **Step 1 : tests rouges** :
  - `recover.rs` : `silence_window` (29 min 59 s → rien ; 30 min → une escalade ; 31 min → toujours une).
  - `tests/workers.rs` : `orch_restart_recovery` (redémarrage : agent repris → gardée ; reprise impossible → `lost`,
    tâche `dispatched`, une escalade, aucun processus lancé ; `worker-start` coupé → `outcome_unknown` avec ses
    ressources, `request-show` le dit ; chat arrêté par le démon → session reprise, `chain_failures` inchangé) ;
    `silent_worker_escalates_once` (aucun arrêt, aucune touche).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  silence_window orch_restart_recovery silent_worker` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : reprise après redémarrage, travailleurs muets ».

### Task 7 : observation et fin de vie — `worker-show|read|list`, `WorkerEnd`, libération à 2 min

**Files :** Create `crates/nyris-daemon/src/orch/workers/{observe.rs,life.rs}` ; Modify
`crates/nyris-daemon/src/{orch/workers/settle.rs,server.rs}`, `crates/nyris-cli/src/orch_workers.rs` ; Test :
`#[cfg(test)]` de `observe.rs`, `life.rs`, `tests/workers.rs`, `tests/orch_workers.rs`.

**Interfaces :**
- Consumes : états de J6, `transcript_path` (J6a), historique et `ChatStop` (J7a), lecture d'un terminal (J8b), fin
  de transcription (`orch/ps.rs`), `authority::commands` (J10a), descendants (J8a), destructives de J8.
- Produces :
  - `observe.rs` : `pub(crate) fn liveness(state, d: &DispatchRow) -> &'static str` (`live`, `exited`,
    `unverifiable` si la sonde est illisible) ; `pub(crate) fn next_hints(w: &v1::Worker) -> Vec<String>` (pur :
    `waiting` → « attend l'humain : <permission | question | connexion | confiance du dépôt> » ; `lost` →
    « affectation perdue : worker-abandon ou --retry-of » ; réglé non libéré → « worker-release pour fermer son
    terminal ») ; bras 235, 237 (exécution, états), 236 (`auto` : transcription, puis historique du chat, puis
    terminal ; 200 lignes par défaut).
  - `life.rs` (chaque action : `authority::commands`, sinon `not_run_coordinator` ; inconnue → `dispatch_not_found`)
    :
    - `pub(crate) const RELEASE_AFTER_MS: i64 = 120_000;` ; `worker_done` accepté, `keep_open` faux →
      `auto_release_at` ; à l'échéance, agent au repos → terminal fermé ou chat arrêté (la session reste),
      `released` ; agent repris ou `send` vers l'affectation entre-temps → annulée ; un `send` vers une affectation
      libérée la rouvre par reprise ;
    - `STOP` : arrête l'agent et ses aides, preuve de fin en 5 s, sinon `stop_unknown`, affectation inchangée ;
      `RELEASE` : affectation réglée seulement, ferme le terminal, sinon `release_unknown` ; `ABANDON` :
      `settled/abandoned` (aussi depuis `lost`) sans toucher aux processus, tâche remise `ready` ; `KEEP_OPEN` (`off`
      le retire) et `RETAIN` (même effet) ; aucune action ne supprime un espace.
  - CLI : `worker-show --dispatch`, `worker-read --dispatch [--source] [--limit]`, `worker-list [--run] [--state]`
    (état et vie en mots ; JSON `Worker`, `{"workers": […]}`, `WorkerOutput`) ; `worker-stop`, `worker-release`
    (question à l'humain qui répond, sinon `--yes`, sinon 3) ; `worker-abandon` ; `worker-keep-open [--off]` ;
    `worker-retain` caché.
- [ ] **Step 1 : tests rouges** :
  - `next_hints_rules` ; `release_armed_and_cancelled` (horloge injectée : 2 min au repos → fermé ; reprise à 1 min →
    annulée ; `keep_open` → jamais armé).
  - `tests/workers.rs` : `worker_show_blocked_permission` (`waiting: permission`) ; `worker_read_prefers_transcript` ;
    `stop_without_proof` (faux agent qui ignore les signaux → `stop_unknown`) ; `abandon_lost_frees_task` ;
    `new_workspace_kept_open` ; `end_needs_authority` (un travailleur qui arrête son voisin → `not_run_coordinator`).
  - `tests/orch_workers.rs` : `worker_verbs_json` ; `worker_stop_needs_yes` (hors terminal, sans `--yes` → 3).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 next_hints release_armed worker_show_blocked worker_read_prefers stop_without abandon_lost
  new_workspace_kept end_needs worker_verbs_json worker_stop_needs` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : observation et fin de vie des travailleurs ».

### Task 8 : permissions — `tool_input`, `prompt_ref`, escalade, `deny`, `approve` proposé, « Autoriser une fois »

**Files :** Create `crates/nyris-daemon/src/orch/workers/permissions.rs` ; Modify `crates/nyris-cli/src/hook.rs`,
`crates/nyris-daemon/src/{agents/mod.rs,server.rs}`, `crates/nyris-runtime/src/agents.rs`,
`crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de `hook.rs`, `agents.rs`, `permissions.rs`,
`tests/workers.rs`.

**Interfaces :**
- Consumes : `blocked{permission}` de J6a (`AgentState.session_id`, `since_ms`) ; cartes de permission des chats et
  leurs réponses « une fois » (J7b, J7c) ; écriture interne au PTY ; dernière frappe `Desktop` (J10a) ;
  `guard::input_refused` (J8a) ; `redact` ; `orch_human_cards` (J10a) ; courrier pour l'humain (J10a).
- Produces :
  - `hook.rs::reduce` : `PermissionRequest` de Claude → `tool_input` = `command` (Bash), sinon `file_path`, sinon JSON
    compact ; coupé à 4 096 octets sur une limite de caractère ; vide pour Codex (« commande inconnue »).
  - `agents/mod.rs` : `tool_input` gardé en mémoire avec l'état, jamais en base ni au journal ; effacé à la sortie de
    `blocked`.
  - runtime `agents.rs` : `pub struct PermissionKeys { pub accept: &'static str, pub deny: &'static str }` ;
    `pub fn permission_keys(id: &str) -> Option<PermissionKeys>` (`claude` : `"1"`, `"\x1b"` ; `codex` : `"y"`,
    `"n"` ; autres : `None`).
  - `permissions.rs` :
    - `pub(crate) fn prompt_ref(target_id: &str, session_id: &str, since_ms: i64) -> String` (pur :
      `hex(sha256("<target>|<session>|<since_ms>"))[..12]`, §15.1.6 ; chat : son id et le `since_ms` de sa carte) ;
    - escalade à l'entrée en `blocked{permission}`, une par `prompt_ref` : « Le travailleur <d> demande : <outil> —
      <commande | commande inconnue> », `tool_input` passé par `redact`, `prompt_ref` dans le corps ;
    - `pub(crate) fn key_allowed(seen: Option<&str>, want: &str, last_input_ms: Option<i64>, now: i64) -> bool`
      (pur : même `prompt_ref` toujours vu, aucune frappe `Desktop` depuis 1 s) ;
    - `deny` : `authority::commands` ; chat → « refuser une fois » de J7 ; terminal : pas de `permission_keys` →
      `deny_unsupported` ; `key_allowed` faux → `deny_stale`, rien écrit ; sinon touche de refus par écriture interne
      (hors `term_send_refused`), raison suivie en courrier au travailleur ; `OrchReceipt { state: "denied" }` ;
    - `approve` : `authority::commands` ; `orch_human_cards { kind: approve, dispatch_id, prompt_ref, summary,
      reason, state: open }`, `summary` = outil et commande **de la demande enregistrée** ; courrier à l'humain
      « Le coordinateur propose d'autoriser : <résumé> — <raison> (terminal <libellé>) » ; rien vers l'agent ;
      `OrchReceipt { state: "proposed" }` ; demande disparue → carte `expired` ;
    - `pub(crate) async fn allow_once(state, card_id) -> Result<(), v1::Error>` (pour `HumanAnswer` de J10c) : chat
      → « autoriser une fois » de J7 ; terminal → touche d'acceptation sous la même garde (sinon `deny_stale`, carte
      `expired`) ; carte `allowed`.
  - CLI : `deny --dispatch --prompt <ref> --reason`, `approve --dispatch --prompt <ref> --reason` (JSON
    `{"state": "proposed"}`).
- [ ] **Step 1 : tests rouges** :
  - `hook.rs` : `tool_input_from_permission_request` (Bash → commande ; Edit → chemin ; 10 Kio → 4 096 octets en
    UTF-8 valide ; Codex → vide).
  - `agents.rs` : `permission_keys_known` (Claude, Codex ; `aider` → `None`).
  - `permissions.rs` : `prompt_ref_formula` (valeur calculée à la main pour `t1|s1|42`) ; `key_guard_rules` ;
    `approve_summary_from_record` (raison décrivant une autre commande → `summary` inchangé).
  - `tests/workers.rs` : `escalation_on_permission` (une par `prompt_ref` ; `ghp_…` dans la commande → masqué) ;
    `deny_stale_no_key` (demande changée → `deny_stale`, rien lu par le faux agent ; frappe `Desktop` à 0,5 s →
    `deny_stale`) ; `deny_codex_sends_n` ; `approve_is_proposal` (`proposed`, carte `open`, rien vers l'agent, courrier
    pour l'humain) ; `allow_once_same_guard` (même demande → `1` écrit, carte `allowed` ; demande changée → rien,
    `expired`) ; `term_send_to_blocked_worker_refused`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 tool_input_from permission_keys prompt_ref key_guard approve_ escalation_on deny_
  allow_once term_send_to_blocked` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : permissions des travailleurs, deny lié, approve proposé ».

### Task 9 : `agent hooks prepare-codex` et preuve du nettoyage des travailleurs

**Files :** Create `crates/nyris-daemon/src/agents/codex_prepare.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/start.rs,upkeep/cleanup/{evidence.rs,rules.rs},server.rs}`,
`crates/nyris-cli/src/agent.rs` ; Test : `#[cfg(test)]` de `codex_prepare.rs`, `evidence.rs`, `rules.rs`,
`crates/nyris-daemon/tests/{workers.rs,upkeep.rs}`, `crates/nyris-cli/tests/agent.rs`.

**Interfaces :**
- Consumes : `CodexRpc`, `approve`, `trust_project` (J6b) ; comptes `CODEX_HOME` (J6d) ; `agents.integrations`
  (J6b) ; `evidence.rs::{collect, terminal_blockers}`, `rules.rs::{Reason::OrchestrationWorker, Blocker, KeepCause,
  PROTECTIONS}`, `policy.rs::Rules.orchestration_workers` (J5e, sur `main`) ; `orch_dispatches`.
- Produces :
  - `codex_prepare.rs` (en-tête : Orca `agent-hooks.ts`) : `pub(crate) async fn prepare(state, account_id: &str) ->
    Result<v1::WorkerOutput, v1::Error>` : intégration coupée → `integration_disabled` ; `hooks/list`, puis un
    `config/batchWrite` des **seules** entrées posées par Nyris à empreinte égale ; confiance du checkout principal
    pour un projet `pre-trust` ; rien d'autre ; `items` = entrées approuvées. Bras 241. `worker-start --agent codex`
    l'appelle avant le lancement (échec → ligne `next`, lancement quand même). CLI : `nyris agent hooks prepare-codex
    [--account <id>]`, sans l'app, JSON `WorkerOutput`. WSL → J14.
  - `rules.rs` : `Blocker::OrchestrationWorkerActive` (`"orchestration-worker-active"`) après `LiveAgent` ;
    `KeepCause::OrchestrationWorker` (`"orchestration-worker"`, « travailleur actif ») ; `PROTECTIONS: [(Blocker,
    KeepCause); 17]`, couple inséré juste après `(LiveAgent, AgentRunning)`. **Aucun champ de `CleanupPolicy`.**
  - `evidence.rs` : `pub(crate) const WORKER_RELEASED_FOR_MS: i64 = 24 * 60 * 60 * 1000;` ; `pub(crate) fn
    worker_evidence(created_by: Option<&str>, rows: &[DispatchRow], live_terminal: bool, now_ms: i64) ->
    (Option<Blocker>, Option<Reason>)` (pur : affectation non réglée dans l'espace → bloquant ; espace
    `created_by_dispatch` dont l'affectation est `released` depuis 24 h, sans terminal vivant →
    `Reason::OrchestrationWorker`) ; `collect` l'appelle à côté de `terminal_blockers`.
- [ ] **Step 1 : tests rouges** :
  - `codex_prepare.rs` : `only_nyris_hooks_with_equal_digest` (faux serveur d'app de J6b : hook de Nyris à jour,
    modifié, étranger → seul le premier écrit) ; `disabled_integration_refused`.
  - `tests/workers.rs` : `worker_start_codex_prepares_first` (`hooks/list` reçu avant le lancement) ;
    `crates/nyris-cli/tests/agent.rs` : `prepare_codex_json`.
  - `rules.rs` : `protections_has_17` (longueur 17, couple juste après `LiveAgent`, ids attendus) ;
    `worker_blocker_keeps` (→ `Keep { cause: OrchestrationWorker }`).
  - `evidence.rs` et `tests/upkeep.rs` : `cleanup_worker_evidence` (non réglée → bloquant ; libérée depuis 24 h −
    1 ms → aucune raison ; 24 h → `OrchestrationWorker` ; réglée non libérée → aucune ; terminal vivant → aucune ;
    règle désactivée par défaut → rien retiré).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 only_nyris_hooks disabled_integration worker_start_codex prepare_codex protections_has
  worker_blocker cleanup_worker_evidence` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `tests/upkeep.rs` entier vert ; portes.
- [ ] **Step 5 :** commit « prepare-codex ; nettoyage : preuve des travailleurs d'orchestration ».

### Task 10 : `nyris claude-teams`, pont `tmux`, entrée « Claude (équipes) » (démon, CLI, app)

**Files :** Create `crates/nyris-runtime/src/tmux.rs`, `crates/nyris-daemon/src/orch/teams.rs`,
`crates/nyris-cli/src/claude_teams.rs`, `crates/nyris-daemon/tests/teams.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{server.rs,terminals/mod.rs}`,
`crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/agents/menu.rs` ; Test : `#[cfg(test)]` de `tmux.rs`,
`claude_teams.rs`, `menu.rs`, `tests/teams.rs`.

**Interfaces :**
- Consumes : relais `PaneSplit`, `Terminals::{create, mark}`, `guard::input_refused`, `caller_human_possible` (J8a) ;
  entrée et lecture d'un terminal (J2) ; `limits::admit` (T2) ; colonne `terminals.team_id` (J10a).
- Produces :
  - `tmux.rs` (en-tête : Orca `claude-agent-teams-tmux-dispatcher.ts`) : `pub enum Verb { Init, Version, ShowOptions,
    DisplayMessage, SplitWindow, RespawnPane, SelectLayout, ResizePane, ListPanes, SendKeys, CapturePane, SelectPane,
    KillPane, LastPane, SetOption, SetWindowOption, SetHook, RefreshClient, AttachSession, DetachClient, SourceFile,
    WaitFor, HasSession }` ; `pub fn parse(argv: &[String]) -> Result<(Verb, Args), String>` (alias d'Orca : `splitw`,
    `send`, `lsp`, `killp`, `selectp`, `resizep`, `capturep`, `display`, `respawnp`, `selectl`, `show`, `set`, `setw`,
    `lastp`, `refresh`, `attach`, `detach`, `source`, `has` ; `-V`) ; `pub fn direct_claude(command: &str) -> bool` ;
    `pub fn filter_options(words: &[String], split: bool) -> (Vec<String>, Vec<String>)` (gardées, retirées).
  - `orch/teams.rs`, bras 242 :
    - `init` : `team_id` = id du terminal meneur (pair de la connexion), écrit dans `terminals.team_id` ;
      `bypass_consented` = `caller_human_possible`, en mémoire ; rend `WorkerOutput { text: team_id }` ; hors
      terminal de Nyris → `not_an_agent_terminal` ;
    - autres verbes : `team_id` inconnu → `invalid_argument` ; cible `-t %<n>` hors de l'équipe → sortie 1 « can't
      find pane » ; `split-window`/`respawn-pane` → `direct_claude` exigé (sinon sortie 1), `admit`, options filtrées
      sauf `bypass_consented`, terminal neuf **marqué d'office** avec `team_id` (même créé par le relais de l'app,
      §15.2 Q12), inséré dans l'onglet du meneur par `PaneSplit` (sans app : hors disposition) ; `send-keys` →
      `guard::input_refused` d'abord (coéquipier tenu ou `blocked{permission}` → sortie 1, `term_send_refused`) ;
      `capture-pane` → lecture ; `list-panes`, `display-message` → `#{pane_id}`, `#{pane_index}`, `#{window_id}` ;
      réglages → succès vide ; `kill-pane` → ferme un panneau de l'équipe.
  - `terminals/mod.rs` : `TerminalInfo.team_id` rempli.
  - CLI `claude_teams.rs` : `nyris claude-teams [arguments de claude…]` (`trailing_var_arg`) : hors terminal de Nyris
    → `not_an_agent_terminal` ; `TeamTmux init` ; appelant non humain → `filter_options(…, false)`, stderr « Options
    retirées : un agent ne les accorde pas : <liste> » ; Unix : cale `<NYRIS_HOME>/run/teams/<team_id>/bin/tmux`
    (0700 ; `#!/bin/sh` puis `exec '<chemin absolu de $NYRIS_CLI>' tmux "$@"`, apostrophes échappées), puis `exec` de
    `claude` avec `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`, `PATH=<cales>:$PATH`, `TMUX=/tmp/nyris-teams-<id>,<pid>,0`,
    `TMUX_PANE=%0`, `NYRIS_TEAM_ID=<id>` ; Windows : `claude --teammate-mode in-process`, sans cale. `nyris tmux …`
    (caché) → `TeamTmux { team_id: $NYRIS_TEAM_ID, argv }`, stdout et code rendus tels quels.
  - App `agents/menu.rs` : entrée « Claude (équipes) » sous « Claude », onglet de commande `"$NYRIS_CLI"
    claude-teams` ; absente sans `orchestration.workers.v1` ; atteinte aux flèches ; aucune couleur neuve.
- [ ] **Step 0 :** confirmer la liste blanche des coéquipiers (écart 5) par `claude --help` si `claude` est installé ;
  sinon la garder et l'écrire dans le rapport (vérification manuelle). Aucune commande réseau.
- [ ] **Step 1 : tests rouges** :
  - `tmux.rs` : `parse_verbs_and_aliases` (chaque verbe ; `splitw -h -t %1 'cmd'` ; verbe inconnu → `Err`) ;
    `split_command_direct_only` (`claude --agent-id a`, `/abs/bin/claude` → vrai ; `claude; rm -rf ~`, `sh -c claude`,
    accent grave → faux) ; `teams_allowlist` (`--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`,
    `--permission-mode bypassPermissions`, `--permission-mode=bypassPermissions`, `--settings x` → retirées ;
    `--model opus` gardée ; `--agent-id` gardée en split, retirée en tête).
  - `claude_teams.rs` : `shim_calls_absolute_cli` (`exec '/abs/nyris' tmux "$@"`, aucun `nyris` nu, 0700) ;
    `outside_terminal_refused`.
  - `tests/teams.rs` : `claude_teams_tmux` (faux `claude` : `tmux split-window 'claude --agent-id a'` puis `tmux
    send-keys -t %1 echo ok Enter` → terminal marqué, `team_id` posé, il lit `echo ok`, compté dans `live_count`) ;
    `foreign_pane_refused` (`send-keys`, `kill-pane` vers un terminal de l'utilisateur → sortie 1, rien écrit ni
    fermé) ; `agent_team_strips_bypass` (équipe d'agent → coéquipier sans l'option ; équipe humaine → gardée) ;
    `send_keys_on_permission_refused` ; `unknown_team_refused`.
  - `menu.rs` : `menu_entry_runs_claude_teams` (faux démon : onglet de commande `"$NYRIS_CLI" claude-teams` ; sans
    capacité, entrée absente).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -p nyris-app -- --test-threads=3 parse_verbs split_command teams_allowlist shim_calls outside_terminal
  claude_teams_tmux foreign_pane agent_team_strips send_keys_on unknown_team menu_entry_runs` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `claude-agent-teams-shim-env.ts`, `claude-agent-teams-tmux-compat.ts`.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « nyris claude-teams : équipes de Claude en panneaux natifs ».

### Task 11 : bout en bout, guides, budgets, notices, `features.md`

**Files :** Modify `crates/nyris-cli/tests/e2e.rs`,
`crates/nyris-cli/guides/nyris-orchestration/{workers,teardown,recovery,delegation}.md` (J10a),
`crates/nyris-cli/tests/fixtures/agent-context.json` (J8a), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`tests/e2e.rs`, `crates/nyris-daemon/tests/workers.rs` (`perf_`), suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; test de J8a des commandes citées par les guides.
- Produces : guides citant en code `worker-start|show|read|stop|release`, `--item`, `approve` (proposition),
  `dispatch --inject`, délégation `worker-start --agent <autre> [--model] --keep-open` (J10a les disait « (J10b) »).
  Accessibilité : rien de neuf hors l'entrée de menu (T10).
- [ ] **Step 1 : tests rouges** :
  - `j10b_workers_end_to_end` (démon réel, faux `claude` coordinateur, faux `codex` travailleurs) : trois
    `worker-start --agent codex --worktree new-child --spec …` → trois espaces enfants, trois terminaux marqués,
    préambules livrés ; trois `worker_done --outcome succeeded` → trois réveils, tâches `completed`, libération à
    2 min (horloge suspendue) ; un quatrième qui quitte trois fois → `circuit_broken` ; redémarrage au milieu → rien
    relancé ; `workspace ps` montre exécution et tâches.
  - `every_guide_cites_real_commands` vert ; golden `agent-context` régénéré et relu.
  - Budgets §6, `#[ignore]` : `perf_worker_start_existing` (espace existant, faux agent instantané : ≤ 300 ms hors
    lancement) ; `perf_worker_show` (p50 ≤ 50 ms sur 200 appels, démon chaud).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  j10b_workers every_guide` → FAIL ; guides et golden → PASS. Mesure une fois : `nice -n 10 cargo test -j 3 -p
  nyris-daemon --release -- --ignored perf_` ; résultat au rapport ; un dépassement est signalé, rien changé ici.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : préambule, disjoncteur, budgets (60 s, 2 min, 30 min,
  profondeur 4, 8 et 16), verbes et alias tmux, `isDirectClaudeCommand`, touches d'`agent-smart-keys.ts`,
  `--teammate-mode in-process`.
- [ ] **Step 4 :** `docs/features.md`, lignes retrouvées **par leur texte**. `[x]` seulement si toute la ligne est
  servie ; sinon `[~]` avec le report écrit sur la ligne.

  | Ligne (texte) | Après J10b |
  |---|---|
  | 540 « Orchestration Runs » | `[x]` |
  | 541 « Supervised workers » | `[~]` « sur un serveur appairé → J11 » |
  | 543 « Decision gates … approvals » | `[~]` « `approve` proposé ; carte humaine → J10c » |
  | 484 « `orca orchestration` … » | `[x]` |
  | 478 « `orca agent launch` … `prepare-codex` » | `[~]` « `prepare-codex` : J10b ; WSL → J14 » |
  | 268 « Agent Teams in native Orca splits », 479 « `orca claude-teams` » | `[x]` |
  | 267 « Claude Code: … subagents/teams » | état inchangé, note « équipes : J10b » |
  | 402 « Cross-provider delegation » | `[~]` « `worker-start --keep-open` ; puce `@<modèle>` → J10c ; autre machine → J11 » |
  | 146 « Parent/child worktree lineage » | note « parent inféré aussi par `worker-start new-child` (J10b) » |
  | 153 « Automatic workspace cleanup rules » | note « travailleurs d'orchestration : J10b » |
- [ ] **Step 5 :** suite complète une fois : `uptime`, build du démon et du pty-host, `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, clippy Windows du démon,
  `cargo fmt --all --check` → verts.
- [ ] **Step 6 :** commit « J10b : bout en bout, guides, notices, features.md ».

**Vérification manuelle (propriétaire, Mac AZERTY)** : trois Codex réveillent leur Claude ; clics d'élévation de
Codex comptés ; `approve` reste une proposition ; redémarrage au milieu ; `nyris claude-teams` à deux coéquipiers ;
« Claude (équipes) » au clavier ; touches `1`/Échap (Claude) et `y`/`n` (Codex) sur les versions installées.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Cartes « propose d'autoriser » (bouton « Autoriser une fois » → `permissions::allow_once`), « Accès complet demandé », « Attend l'humain : confiance du dépôt » | J10c |
| Lignes d'activité : muet, compte rendu, escalade, proposition | J10c |
| Bande d'équipe, vue Exécution, « Travailleur de <exécution> » sur la carte d'espace | J10c |
| Puce `@<modèle>`, même invite à plusieurs modèles (sur `WorkerStart`) | J10c |
| `item::fetch` pour `linear:` et `jira:` | J10e |
| Travailleurs sur un serveur appairé, `--on` | J11 |
| `prepare-codex` sous WSL | J14 |

Règles : `WorkerStart` est la seule voie qui crée une affectation ; aucun plan suivant n'ajoute de réponse dans 115–117.

## Self-review

**(a) Couverture**

| Section ou exigence de la spec | Tâche |
|---|---|
| §5.6 démarrer, où, bornes ; §5.10 lignée et `created_by_dispatch` ; confiance du dépôt | 2 |
| §5.6 comment : surface, modèle, effort, préambule, prêt 60 s, `--item`, Codex en bac à sable | 3 |
| §5.6 adoption ; `dispatch`, `dispatch-show`, `brief` ; §5.7 accès complet ; §15.2 Q2 ; §15.3.6 | 4 |
| §5.6 rendre compte, fin sans compte rendu, disjoncteur, `--retry-of` ; §15.3.7 | 5 |
| §5.6 courses et redémarrages (4 cas), muet 30 min | 6 |
| §5.6 observer ; fin de vie, libération 2 min, `stop_unknown`, `release_unknown` | 7 |
| §5.7 question de permission, `deny`, `deny_stale`, `approve` ; §15.1.6 ; §15.2 Q3, Q4 | 8 |
| §5.11 `prepare-codex` ; §5.13 ; §15.1.7 | 9 |
| §5.11 `claude-teams`, pont tmux, Windows, menu ; §15.2 Q12 ; §15.3.3, §15.3.4 | 10 |
| §5.12 délégation (guide sur `worker-start`) ; §6 J10b ; §11 lignes J10b | 11 |
| §5.9 lignes travailleurs | 2, 4, 7, 8 |
| §5.20, §5.22 J10b et codes ; §10.1 | 1, puis 2–10 |
| §9 : `orch_worker_done_settles`, `orch_exit_escalates` (5) ; `orch_chat_worker` (3) ; `orch_restart_recovery` (6) ; `orch_consent` (4) ; `orch_limits` (2) ; `cleanup_worker_evidence` (9) ; `claude_teams_tmux` (10) | — |

Hors J10b : `orch_wake_*`, `orch_scope`, `orch_authority`, `orch_marked_terminal`, `orch_settings_app_only` (J10a).

**(b) Types et numéros** : `DispatchRow` (T2) en T3–T9 ; `Limits::admit` (T2) en T10 ; `preamble` (T3) en T4 ;
`prompt_ref`, `allow_once`, `permission_keys` (T8) ; `worker_evidence` (T9) ; `direct_claude`, `filter_options` (T10).
Request 234–242, Response 115–117, champs 54, 28, 29, 11, 26 : tous au bloc, aucun hors §10.1.

**(c) Proportion** : un module démon principal et 4 à 10 tests par tâche ; T2, T8, T10 les plus larges ; seule T10
touche l'app.

**(d) À vérifier au plan (par l'implémenteur)** :
- noms de J10a du 2026-12-28 et de J6b–J9 après fusion (Step 0 de T1), dont le confinement de `report_path` dans
  `mail::send` (T5) ;
- `ABANDON` d'une affectation `lost` : changement d'`outcome` dans `settled`, que `dispatch_transition` ne couvre
  pas (écart à écrire si J10a le refuse) ;
- touches de permission de Claude (`1`, Échap) et de Codex (`y`, `n`) ; règle de préfixe de Codex (`codex --help`) ;
- liste blanche des coéquipiers de Claude (Step 0 de T10) ; empreinte de livraison de J6e d'un préambule long.
