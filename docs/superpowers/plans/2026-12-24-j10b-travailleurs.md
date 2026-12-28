# J10b — Travailleurs supervisés : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j10*.md` et la spec
> `2026-12-28-j10-orchestration-taches-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §7). **J10b** (ce plan, 11
tâches) part de `j3-projets` **après la fusion de J10a**, à côté de J10d (`2026-12-24-j10d-taches-forges.md`). Il
livre :
- `worker-start` (opération longue) : placement, lignée, lancement en terminal ou en chat, préambule, attente de
  l'agent, terminaux marqués, adoption d'un agent existant ;
- le règlement d'une affectation (compte rendu, sortie, perte, disjoncteur, redémarrages) ;
- l'observation, la fin de vie, les bornes ;
- les permissions des travailleurs (`deny`, `approve` en proposition, escalade) ;
- `nyris agent hooks prepare-codex`, la règle de nettoyage des travailleurs, `nyris claude-teams` et son pont `tmux`.

**Goal :** à la fin de J10b, un coordinateur lance trois travailleurs Codex dans trois nouveaux espaces, termine son
tour, et chaque `worker_done` le réveille ; un travailleur qui plante échoue sa tâche au troisième échec ; aucun agent
n'obtient l'accès complet, ni une permission d'outil, sans un geste de l'humain.

**Architecture :**
- **Protocole** : section `// J10b` de `orchestration.proto` ; `Workspace.created_by_dispatch`,
  `OperationResult.dispatch_id`, `CleanupPolicy.orchestration_worker_days` (Amendement (pré-vol J9/J10, C9)) ; capacité `orchestration.workers.v1`
  (`CAP_ORCH_WORKERS`).
- **Runtime** (pur) : `nyris-runtime/src/{preamble.rs,tmux.rs}`.
- **Démon** : `orch/workers/{mod.rs,start.rs,launch.rs,item.rs,settle.rs,observe.rs,life.rs,limits.rs,permissions.rs}`,
  `orch/teams.rs`, `agents/codex_prepare.rs` ; touche `upkeep/` (J5e), `agents/launch.rs` (J6b), `confirm.rs` (J8a).
- **CLI** : `crates/nyris-cli/src/{orch_workers.rs,claude_teams.rs}`, `agent.rs` (J8b) gagne `hooks prepare-codex`.
- **App** : `notify.rs` (J6c, escalades et propositions, tâche 7) ; menu « Nouvel agent » (J6b, tâche 10).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `clap` 4.6.10, `serde_json`, gpui `=0.3.0`,
gpui-kit `1.0.0`, CLI `git`, `claude`, `codex`. **Aucun crate nouveau.**

**Spec :** `docs/superpowers/specs/2026-12-24-j10-orchestration-design.md`. Sections utilisées : §2 objectifs 1 et 3 ;
§3 (délais, `worker-start` opération longue) ; §5.6 ; §5.7 ; §5.9 (lignes J10b) ; §5.10 (`new-child`,
`created_by_dispatch`) ; §5.11 ; §5.12 (délégation, part J10b) ; §5.13 ; §5.20 lignes J10b ; §5.22 ligne J10b et codes ;
§6 lignes J10b ; §7 « J10b » ; §8 l. 540, 541, 543, 267, 268, 402, 478, 479, 484, J5e ; §9 décisions 5–7, 11, 12, 27,
32–35, 37. Contrôle du constructeur : Q3, Q7, Q8, Q9, Q10, Q11, Q12, Q14 (`claude-teams`, `$NYRIS_CLI` absolu,
`--teammate-mode in-process`). Plans amont : `2026-12-24-j10a-socle-orchestration.md` (table des numéros, `Principal`,
`mail`, `wake`, `authority`, `human_gesture`, `ticket_branch`), `2026-12-24-j8a-socle-cli.md` (`Terminals::mark`,
`consent`, relais `PaneSplit`), `2026-12-24-j8b-commandes.md` (`lifts_permissions`, `agent launch`, `workspace create`,
règle 9 des scripts), `2026-12-24-j6b-integrations.md` (`AgentLaunch`, `wait-for-setup`, `CodexRpc`),
`2026-12-24-j6e-revue-agents.md` (`Sender::send`, livraison par empreinte), `2026-12-24-j7a-socle-chat.md`
(`ChatCreate`, `ChatStop`, reprise), `2026-12-24-j5e-entretien.md` (règles, `Blocker`), `2026-12-22-j3c-worktrees-
scripts.md` (`Operations`, `hook_trust`).

**Sources (MIT) :** Orca `aa011193` : `src/cli/specs/orchestration-worker-specs.ts`, `src/main/runtime/orchestration/
workers/launch/worker-dispatch-preamble.ts` (forme du préambule), `db/dispatch-context/{dispatch-completion,
dispatch-circuit-breaker}.ts`, `coordinator/escalation/coordinator-escalation-triage.ts`, `src/shared/orchestration/
{orchestration-timing-budgets,workers/nested-worker-depth}.ts`, `src/shared/terminal/input/agent-smart-keys.ts`
(touches : Échap arrête un tour de Claude et de Codex ; refus d'une permission : Échap pour Claude, `n` pour Codex,
« Esc would also drop every queued approval » ; règle de préfixe de Codex : `p` ; 120 ms entre deux écritures),
`src/main/runtime/terminal/{launch/claude-agent-teams-shim-env,agent-teams/claude-agent-teams-tmux-dispatcher}.ts`,
`src/shared/agent-launch/startup/claude-agent-teams-tmux-compat.ts`, `src/cli/runtime/connection/runtime-access-
denied.ts`, `src/cli/specs/agent-hooks.ts`, `src/cli/specs/core.ts` (`claude-teams`).

**Écart avec la spec §7 :** aucun dans le découpage. Précisions :
- Les « voies » de la spec (« démon (1–9) puis CLI ») se lisent **dans** chaque tâche : sa partie démon, puis son verbe
  de CLI, testés ensemble. La tâche 10 touche démon, CLI et app ; la tâche 7 touche `notify.rs` (contrôle Q10).
- `OrchDispatch` de la spec §5.22 (noms indicatifs) n'est pas une requête : `dispatch --task --terminal [--inject]` est
  la forme basse de `WorkerStart { terminal_id }` ; `dispatch-show` lit `WorkerGet` ; `brief` est `OrchBrief`.
- Ajouts : `TeamRegister` (Amendement (pré-vol J9/J10, C6) : écrit `bypass_consented` de l'équipe) ; `OrchLimitsGet`/`OrchLimitsSet` (les bornes « écrites par l'app seule » ont besoin d'une requête ; aucune
  écriture générique de `daemon_settings` n'existe) ; `CodexPrepared`.

## Numéros de J10b (bloc fixé par J10a, repris tel quel)

Nombres réels (Amendement (pré-vol J9/J10, C2)).

| Message ou ressource | Bloc J10b | Pris par ce plan | Laissé libre |
|---|---|---|---|
| `Request` | 236…253 | 236 `worker_start`, 237 `worker_get`, 238 `worker_read`, 239 `worker_list`, 240 `worker_stop`, 241 `worker_abandon`, 242 `worker_release`, 243 `worker_keep_open`, 244 `worker_deny`, 245 `worker_approve`, 246 `orch_brief`, 247 `codex_prepare`, 248 `team_tmux`, 249 `orch_limits_get`, 250 `orch_limits_set`, 251 `team_register` (Amendement (pré-vol J9/J10, C6)) | 252, 253 |
| `Response` | 117…121 | 117 `worker`, 118 `workers`, 119 `worker_output`, 120 `orch_limits`, 121 `codex_prepared` | — |
| `Workspace` | 54 | `created_by_dispatch` | — |
| `OperationResult` | 11 | `dispatch_id` | — |
| `CleanupPolicy` (J5e : 1–8) | 9 | `orchestration_worker_days` (Amendement (pré-vol J9/J10, C9)) | — |
| Messages J10a (`orchestration.proto`) | champs 20–29 | `OrchChanged.pending_proposals = 20` (`uint32`), `OrchChanged.waiting_dispatches = 21` (`repeated string`, travailleurs qui attendent l'humain) | 22–29 |
| Capacité | `orchestration.workers.v1` | `CAP_ORCH_WORKERS` | — |
| `daemon_settings` | — | `orchestration.maxDepth`, `orchestration.maxLiveWorkers`, `orchestration.maxLiveWorkersPerRun` | — |

Règles de la table de J10a : un plan qui manque de place s'arrête et le signale ; si un numéro est pris à la fusion, la
tâche 1 renumérote dans le bloc J10b et met à jour la table **de J10a et celle-ci**.

**Fichiers partagés avec J10d (parallèle) :** `daemon.proto` (oneofs, blocs disjoints), `crates/nyris-cli/src/main.rs`
(sous-commandes), `crates/nyris-protocol/src/lib.rs` (constantes), et (Amendement (pré-vol J9/J10, C10))
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-daemon/src/projects/create.rs`
(J10b T2 : `created_by_dispatch` ; J10d T5 : espace depuis un élément), `crates/nyris-daemon/src/agents/launch.rs`
(J10b T6 ; J10d T5), `rail.rs` et `commands.rs`. Le second fusionné garde les lignes des deux ; il additionne aussi les
décomptes par catégorie de `commands.rs` (Amendement (pré-vol J9/J10, C12) : chaque tâche qui ajoute une commande de
palette met à jour le décompte de sa catégorie dans la même tâche).

## Global Constraints

Celles de J10a (protocole, sortie de la CLI, consentement, machine et tests, portes par tâche dont le clippy Windows du
démon, `nice -n 10`, `-j 3`, `--test-threads=3`, pty-host construit avant les tests du démon,
`NYRIS_REQUIRE_DAEMON_TESTS=1`), plus :
- **Codes d'erreur de J10b** : `dispatch_not_found`, `dispatch_settled`, `not_dispatch_owner`, `worker_limit`,
  `worker_depth`, `agent_readiness_timeout`, `circuit_broken`, `stop_unknown`, `release_unknown`, `deny_unsupported`,
  `deny_stale`, `integration_disabled`, `placement_unsupported` ; réutilisés : `confirmation_required` (3),
  `not_run_coordinator`, `not_an_agent_terminal`, `term_send_refused`, `setup_decision_required` (J8b).
- **Budgets d'Orca** : prêt en 60 s au plus ; libération 2 min après `worker_done` ; profondeur 4 ; 8 travailleurs
  vivants par exécution, 16 en tout ; disjoncteur à 3 échecs ; travailleur muet signalé à 30 min.
- **Consentement** (spec §5.7, §5.9) : « l'accès complet n'est possible que si un humain répond : un agent n'a aucun
  moyen de l'obtenir, pas même `--yes` (`confirmation_required`, sortie 3) » ; même règle pour l'adoption d'un agent en
  accès complet ou `bypassPermissions` ; `approve` n'est qu'une proposition ; `deny` direct mais lié à la question
  visée ; un agent appelant ne satisfait jamais la confiance des scripts de setup ni celle d'un chat ; terminaux de
  travailleurs et de coéquipiers marqués à la création. Côté démon, ces gestes passent par `human_gesture` (J10a T7),
  donc par la modale `ConfirmHuman` liée à l'empreinte de la requête exacte.
- **Le silence ne prouve rien** : « rien n'est arrêté ni relancé sans preuve ».

## Review Focus

1. **Un coordinateur qui se donne l'accès complet** : `worker-start --full-access --yes` d'un agent ; adoption par
   `--terminal` d'un Claude en `bypassPermissions` ; `claude-teams --dangerously-skip-permissions` d'un agent ; un
   coéquipier ou un travailleur qui confirme lui-même dans son terminal marqué. → tâches 3 (`orch_consent`), 10
   (`teams_strip_bypass`).
2. **Un travailleur cru mort qui vit** : démon redémarré, chat arrêté par le démon, agent muet 30 min, vie
   `unverifiable` : rien arrêté, rien relancé, affectation gardée ou `lost` avec escalade. → tâche 4
   (`orch_restart_recovery`).
3. **Un refus qui part sur la mauvaise question** : `deny` après que la question a changé, ou pendant que l'humain tape
   → `deny_stale`, aucune touche. → tâche 7 (`deny_stale_no_key`).
4. **Un compte rendu usurpé** : `worker_done` d'un autre jeton, d'un travailleur réglé, d'un coordinateur pour son
   travailleur → refusé (`not_dispatch_owner`, `dispatch_settled`). → tâche 4 (`orch_worker_done_settles`).
5. **Le pont tmux qui tape hors de l'équipe ou s'arroge l'accès complet** : `send-keys -t <terminal de l'utilisateur>`,
   `kill-pane` d'un panneau étranger, cale appelée par un `PATH` planté → refusé, et la cale n'appelle que le chemin
   absolu de `$NYRIS_CLI` ; tête non humaine qui lance `split-window`/`respawn-pane` avec
   `--dangerously-skip-permissions` → option retirée ; `send-keys` dans la question de permission d'un coéquipier →
   `term_send_refused`. → tâche 10 (`claude_teams_tmux`, `teams_strip_bypass`).

---

### Task 1 : contrat (blocs J10b), capacité `orchestration.workers.v1` (seule)

**Files :** Modify `proto/nyris/v1/{orchestration.proto,daemon.proto,project.proto,worktree.proto,upkeep.proto}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test :
`#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`.

**Interfaces :**
- Consumes : `Caller`, `OrchReceipt` (J10a T1), `Permission` (J6b, `agent.proto`).
- Produces (section `// J10b`) :
  - `enum WorkerPlacement { PLACEMENT_CURRENT = 0; PLACEMENT_SELECTOR = 1; PLACEMENT_NEW_CHILD = 2;
    PLACEMENT_NEW_TOP_LEVEL = 3; }` ; `enum WorkerSurface { SURFACE_DEFAULT = 0; SURFACE_TERMINAL = 1; SURFACE_CHAT =
    2; }` ; `enum SetupMode { SETUP_INHERIT = 0; SETUP_RUN = 1; SETUP_SKIP = 2; }` ;
  - `WorkerStart { Caller caller = 1; string request_id = 2; string task_id = 3; string spec = 4; string agent = 5;
    string terminal_id = 6; WorkerPlacement placement = 7; string workspace = 8; string project = 9; string
    base_branch = 10; string name = 11; string model = 12; string effort = 13; Permission permission = 14;
    WorkerSurface surface = 15; string item_ref = 16; SetupMode setup = 17; bool keep_open = 18; string retry_of = 19;
    uint32 timeout_ms = 20; string cwd = 21; bool inject = 22; }` ;
  - `enum DispatchState { DISPATCH_STATE_UNSPECIFIED = 0; DISPATCH_STARTING = 1; DISPATCH_READY = 2; DISPATCH_SETTLED
    = 3; DISPATCH_FAILED = 4; DISPATCH_LOST = 5; DISPATCH_ABANDONED = 6; }` ; `enum Liveness { LIVENESS_UNSPECIFIED =
    0; LIVENESS_LIVE = 1; LIVENESS_EXITED = 2; LIVENESS_UNVERIFIABLE = 3; }` ;
  - `Worker { string dispatch_id = 1; string task_id = 2; string run_id = 3; string target_kind = 4; string target_id
    = 5; string workspace_id = 6; string agent = 7; string model = 8; string effort = 9; Permission permission = 10;
    uint32 depth = 11; bool keep_open = 12; DispatchState state = 13; string stop_reason = 14; string outcome = 15;
    string report = 16; string report_path = 17; repeated string files_modified = 18; Liveness liveness = 19; string
    waiting = 20 /* permission | question | auth | repo_trust */; repeated string next = 21; int64 started_at = 22;
    int64 settled_at = 23; int64 auto_release_at = 24; string retry_of = 25; uint32 chain_failures = 26; string
    preamble = 27; string note = 28; int64 released_at = 29; }` ; `Workers { repeated Worker workers = 1; }` ;
    `WorkerOutput { string dispatch_id = 1; string source = 2; string text = 3; int32 exit_code = 4; }` ;
  - `WorkerGet { Caller caller = 1; string dispatch_id = 2; }` ; `WorkerRead { Caller caller = 1; string dispatch_id =
    2; string source = 3 /* auto | transcript | terminal */; uint32 limit = 4; }` ; `WorkerList { Caller caller = 1;
    string run_id = 2; repeated DispatchState states = 3; }` ; `WorkerStop`, `WorkerAbandon`, `WorkerRelease` (`Caller
    caller = 1; string request_id = 2; string dispatch_id = 3;`) ; `WorkerKeepOpen { …; string dispatch_id = 3; bool
    keep_open = 4; }` ; `WorkerDeny { …; string dispatch_id = 3; string prompt_id = 4; string reason = 5; }` ;
    `WorkerApprove { …; string dispatch_id = 3; string prompt_id = 4; string reason = 5; }` ; `OrchBrief { Caller
    caller = 1; string dispatch_id = 2; bool inject = 3; }` (réponse `Worker`) ;
  - `CodexPrepare { Caller caller = 1; string account_id = 2; }` ; `CodexPrepared { repeated string approved = 1; bool
    trusted = 2; }` ;
  - `TeamRegister { Caller caller = 1; string team_id = 2; bool bypass_kept = 3; }` → `Empty ok` (Amendement (pré-vol
    J9/J10, C6)) ;
  - `TeamTmux { Caller caller = 1; string team_id = 2; repeated string argv = 3; string pane = 4; }` (réponse
    `WorkerOutput`, `source` = `tmux`) ;
  - `OrchLimitsGet {}` ; `OrchLimitsSet { uint32 max_depth = 1; uint32 max_live_workers = 2; uint32
    max_live_workers_per_run = 3; }` ; `OrchLimits { uint32 max_depth = 1; uint32 max_live_workers = 2; uint32
    max_live_workers_per_run = 3; uint32 live_workers = 4; }` ;
  - `OrchChanged` (J10a) gagne `uint32 pending_proposals = 20; repeated string waiting_dispatches = 21;` ;
  - `project.proto` : `Workspace.created_by_dispatch` ; `worktree.proto` : `OperationResult.dispatch_id` ;
    `upkeep.proto` : `CleanupPolicy.orchestration_worker_days = 9` (`uint32`, 0 → 1 ; Amendement (pré-vol J9/J10, C9)).
  - `lib.rs` : `pub const CAP_ORCH_WORKERS: &str = "orchestration.workers.v1";` ; `client.rs` : une méthode par
    requête, `require(CAP_ORCH_WORKERS)` ; `worker_start` rend `OperationStarted` (forme de `workspace_create`).
  - `server.rs` : capacité annoncée ; bras en `unsupported` jusqu'à leur tâche ; `mutates()` gagne les requêtes à
    `request_id`, `CodexPrepare`, `TeamRegister`, `TeamTmux`, `OrchLimitsSet`.
- [ ] **Step 0 :** numéros de la table libres (`grep -n` dans `daemon.proto`, `project.proto`, `worktree.proto`,
  `upkeep.proto`) ; sinon renuméroter dans le bloc et mettre à jour les deux tables.
- [ ] **Step 1 : tests rouges** : `workers_messages_roundtrip` (`WorkerStart` complet ; `Worker` à `next` de deux
  lignes) ; `workspace_without_dispatch_reads` ; `worker_methods_need_cap`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -- --test-threads=3 workers_messages
  workspace_without worker_methods` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; clippy du workspace et clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : travailleurs supervisés (blocs de J10b) ».

### Task 2 : `worker-start` — placement, lignée, `created_by_dispatch` (démon puis CLI)

**Files :** Create `crates/nyris-daemon/src/orch/workers/{mod.rs,start.rs}`, `crates/nyris-cli/src/orch_workers.rs` ;
Modify `crates/nyris-daemon/src/{orch/mod.rs,projects/create.rs,db/projects.rs,server.rs}`,
`crates/nyris-cli/src/{orchestration.rs,main.rs}` ; Test : `#[cfg(test)]` de `start.rs`, `crates/nyris-daemon/tests/
workers.rs` (neuf), `crates/nyris-cli/tests/orchestration.rs`.

**Interfaces :**
- Consumes : `operations::{start, OpHandle::{progress, or_cancelled, done}}` (J3c) ; `projects::create` et
  `WorkspaceCreate.parent_id` (J3c), `wait-for-setup` (J6b) ; `projects::resolve::workspace_resolve` (J8a T6) ;
  `Principal`, `run_current`, `task_create`, `receipts::once` (J10a) ; `ticket_branch` (J10a T9).
- Produces :
  - `orch/workers/start.rs` :
    - `pub(crate) enum Place { Existing(String), NewChild { parent: String }, NewTopLevel { project: String } }` ;
      `pub(crate) fn placement(p: &Principal, req: &v1::WorkerStart, caller_ws: Option<&str>) -> Result<Place,
      v1::Error>` (pur : `current` sans espace d'appelant → `invalid_argument` « pas dans un espace » ; `selector` → via
      `workspace_resolve` ; `new-child` → parent = espace de l'appelant ; `new-top-level` sans `project` →
      `invalid_argument`) ;
    - `pub(crate) async fn start(state, conn, p: Principal, req: v1::WorkerStart, op: OpHandle)` : reçu
      (`receipts::once`) ; sans exécution courante et `spec` → exécution créée au nom des 60 premiers signes de la
      consigne, tâche créée ; `task_id` → tâche `ready` exigée (`task_not_ready` sinon) ; bornes (tâche 6) ; espace
      neuf par `projects::create` (nom `req.name`, sinon `<titre de la tâche>` passé par `ticket_branch` ; base
      `base_branch` ; `setup` : `run`, `skip`, `inherit` = règle de J6b ; la CLI n'envoie jamais d'empreinte
      approuvée, J8b règle 9), `parent_id` = parent du placement ; `created_by_dispatch` posé sur l'espace créé ;
      `keep_open` vrai par défaut pour un espace neuf ; ligne `orch_dispatches` en `starting` (`depth` = profondeur de
      l'appelant + 1) ; lancement (tâche 3) ; `OperationResult { workspace_id, dispatch_id }`. Amendement (pré-vol
      J9/J10, C7) : `effect_started()` (J10a T5) est appelé avant `projects::create` ; un échec après (dont
      `agent_readiness_timeout` de la tâche 3) est rangé dans le reçu, donc un `--retry-request` ne crée jamais un
      second espace ni un second agent ; un refus avant (bornes, `task_not_ready`, `confirmation_required`) se relance.
    - setup non approuvé : affectation `starting`, `waiting = "repo_trust"`, `next: ["attend l'humain : confiance du
      dépôt"]` ; l'opération se termine avec ce reçu ; quand l'humain approuve dans l'app (J3c, `hook_trust`), le démon
      reprend le lancement (`workers::resume_after_trust(workspace_id)`) avec la surface et le préambule rangés dans
      l'affectation (colonnes `surface`, `preamble` : Amendement (pré-vol J9/J10, C11)).
  - `db/projects.rs` : `created_by_dispatch` lu et écrit ; `Workspace.created_by_dispatch` rempli.
  - CLI `orch_workers.rs` : `WorkerStart` en arguments clap (`--task | --spec | --spec-file`, `--agent | --terminal`,
    `--worktree current|<sélecteur>|new-child|new-top-level`, `--project`, `--base-branch`, `--name`, `--model`,
    `--effort` (exige `--model`, `requires = "model"`), `--permission default|edits`, `--full-access`, `--surface
    terminal|chat`, `--item`, `--setup run|skip|inherit`, `--keep-open`, `--retry-of`, `RetryArg`, `--timeout`) ;
    `--on` et `--environment` cachés → `placement_unsupported` « Serveurs appairés : J11 » ; attente de l'opération
    (forme de `workspace create`, J8b) ; JSON = `Worker` ; texte : « Travailleur <d-…> lancé dans <espace> (<agent>) »
    puis les lignes `next`.
- [ ] **Step 1 : tests rouges** :
  - `start.rs` : `placement_rules` (chaque forme ; `current` hors espace ; `new-top-level` sans projet).
  - `tests/workers.rs` (démon réel, faux agent `codex` en script) : `new_child_has_parent_and_dispatch` (espace créé,
    `parent_id` = espace de l'appelant, `created_by_dispatch` = l'affectation, `keep_open` vrai) ;
    `spec_without_run_creates_one` ; `setup_untrusted_waits_for_human` (dépôt avec setup non approuvé → `waiting:
    repo_trust`, aucun script lancé, aucun agent ; approbation par une connexion `Desktop` → lancement repris).
  - CLI : `effort_requires_model` (sortie 2) ; `on_is_placement_unsupported`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 placement_rules new_child spec_without
  setup_untrusted effort_requires on_is_placement` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : worker-start, placement et lignée ».

### Task 3 : lancement — agent, modèle, permission, surface, `--item`, préambule, attente, adoption, `brief`

**Files :** Create `crates/nyris-runtime/src/preamble.rs`, `crates/nyris-daemon/src/orch/workers/{launch.rs,item.rs}`,
`crates/nyris-runtime/tests/fixtures/preamble/{claude.txt,codex.txt}` ; Modify `crates/nyris-daemon/src/{orch/workers/
start.rs,orch/runs.rs,confirm.rs,server.rs}`, `crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de
`preamble.rs`, `item.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `AgentLaunch` (J6b ; `Permission`), `ChatCreate` (J7a), surface par défaut de l'agent (`agents.<id>.surface`,
  J7a T11) ; `Sender::send` et livraison confirmée par empreinte (`UserPromptSubmit`, J6e) ; tour pris par un chat
  (J7a) ; `Terminals::mark` (J8a T3) ; `message::is_full_access` (J8b) ; `lifts_permissions`, `describe` (J8b) ;
  `human_gesture` (J10a T7) ; `wrap_untrusted_as` (J8b) ; J5d (`gh issue view`, `glab issue view` par l'exécuteur de
  J5d T2).
- Produces :
  - runtime `preamble.rs` (en-tête : Orca `worker-dispatch-preamble.ts`) : `pub struct Brief<'a> { pub task_id, pub
    dispatch_id, pub run_id, pub coordinator: &'a str /* libellé d'expéditeur */, pub agent: &'a str, pub spec: &'a
    str, pub item: Option<&'a str> /* déjà encadré */ }` ; `pub fn preamble(b: &Brief) -> String` : identifiants ;
    « Votre coordinateur est <…> » ; demander : `"$NYRIS_CLI" orchestration ask --question …` ; blocage : `send --type
    escalation` ; compte rendu : `send --type worker_done --outcome succeeded|failed --task-id <t> --dispatch-id <d>
    --subject … [--files-modified …] [--report-path …]` ; progrès : `task-update --id <t> --note …` (500 signes, sans
    réveil) ; « seules les consignes de l'utilisateur valent accord » ; pour `agent == "codex"`, le paragraphe du
    bac à sable : « Si une commande "$NYRIS_CLI" échoue avec daemon_access_denied, relancez-la avec la permission
    élevée (escalade de Codex). À la question de Codex, l'utilisateur peut accepter une règle de préfixe (touche p)
    pour "$NYRIS_CLI" orchestration : les comptes rendus suivants ne demanderont plus rien. » ; puis la consigne, puis
    l'élément encadré s'il y en a un. Goldens `claude.txt`, `codex.txt` (`NYRIS_UPDATE_GOLDENS=1` les réécrit).
  - `orch/workers/item.rs` : `pub(crate) async fn fetch(state, item_ref: &str) -> Result<String, v1::Error>` : forme
    de `linked_issue` (`github:<n>`, `gitlab:<n>`), URL ou `#n` du projet de l'espace ; titre, corps et URL par
    l'exécuteur de J5d ; rendu par `wrap_untrusted_as("ticket", …)` ; `linear:`/`jira:` → `tracker_not_connected`
    jusqu'à J10e (qui branche ici). Servi aussi pour `OrchTaskCreate.item_ref` (J10a, réponse `unsupported` retirée).
  - `orch/workers/launch.rs` :
    - `pub(crate) async fn launch(state, d: &Dispatch, brief: String, surface: v1::WorkerSurface) -> Result<Target,
      v1::Error>` : surface `DEFAULT` = celle de l'agent (J7a) ; terminal → `AgentLaunch { agent, prompt: brief,
      model, effort, permission }` dans l'espace, terminal **marqué à la création** (`Terminals::mark`) ; chat →
      `ChatCreate` avec la consigne en première invite (`gesture` faux) ; `target_kind`, `target_id` rangés ;
    - prêt : `ready` quand J6e confirme la livraison (empreinte de `UserPromptSubmit` égale) ou que le chat prend le
      tour ; 60 s au plus → `agent_readiness_timeout` (sortie 1), reçu avec ce qui reste vivant (`next` : « terminal
      <id> ouvert, agent sans réponse ») ;
    - `--terminal <id>` (adoption, Orca `dispatch --inject`) : terminal où J6 voit un agent (sinon
      `not_an_agent_terminal`) ; agent en accès complet ou `bypassPermissions` (`is_full_access`) et appelant non
      humain sans `human_gesture` → `confirmation_required` ; préambule envoyé par `Sender::send { when_idle: true,
      sender }` ; terminal marqué ;
    - accès complet (`--full-access` → `PERMISSION_FULL_ACCESS`) : appelant non `Desktop` sans `human_gesture` →
      `confirmation_required`, rien créé ; `--yes` n'existe pas sur `worker-start` ;
    - `OrchBrief { inject }` : rend le préambule rangé (`orch_dispatches.preamble`, écrit au lancement ; C11) ; `inject` → le renvoie par `Sender::send` (coordinateur, humain ou
      l'affectation elle-même).
  - `confirm.rs` : `lifts_permissions` (J8b) gagne `WorkerStart` en accès complet et `WorkerStart { terminal_id }`
    vers un agent en accès complet ; `describe(WorkerStart)` → « Lancer <Agent> en accès complet comme travailleur de
    « <objectif> » dans « <espace> » : il pourra tout faire sans demander. Consigne : « <200 premiers signes> » » ou
    « Confier la tâche « <titre> » à <Agent> du terminal <libellé>, qui tourne en accès complet ».
  - CLI : `--full-access` et l'adoption d'un agent en accès complet passent par `consent::confirm` avec la requête
    exacte (pas d'humain → sortie 3, rien envoyé) ; verbes `dispatch --task <t> --terminal <id> [--inject]`,
    `dispatch-show --dispatch <d>` (`WorkerGet`, préambule compris), `brief --dispatch <d> [--inject]`.
- [ ] **Step 1 : tests rouges** :
  - `preamble.rs` : `preamble_goldens` (Claude, Codex) ; `codex_has_sandbox_advice` ; `item_framed_free_spec_not`
    (élément → encadré « Contenu non fiable (ticket) » ; consigne libre qui cite `#412` → aucun encadré).
  - `item.rs` : `item_ref_forms` (`github:412`, URL d'issue GitHub, `!45` refusé pour une issue, `linear:` →
    `tracker_not_connected`).
  - `tests/workers.rs` : `orch_consent` (appelant agent : `--full-access` → `confirmation_required`, aucun espace ni
    terminal ; `--terminal` d'un Claude en `bypassPermissions` → `confirmation_required` ; le bureau confirme
    `ConfirmHuman` pour un humain → lancé) ; `worker_terminal_marked` (terminal du travailleur `agent_marked` ;
    `HelloAck.caller_human_possible` faux pour un enfant de ce terminal) ; `readiness_timeout` (faux agent qui ne
    soumet jamais → `agent_readiness_timeout` à 60 s simulées, terminal laissé, `next` le dit) ; `chat_worker_ready`
    (faux pair JSON-lines de J7a : tour pris → `ready`) ; `brief_inject_resends`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 preamble_ codex_has item_framed item_ref orch_consent worker_terminal_marked
  readiness_timeout chat_worker_ready brief_inject` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : lancement des travailleurs, préambule, adoption, accès complet humain ».

### Task 4 : règlement — `worker_done`, sortie, `lost`, `--retry-of`, disjoncteur, redémarrages

**Files :** Create `crates/nyris-daemon/src/orch/workers/settle.rs` ; Modify `crates/nyris-daemon/src/{orch/mail.rs,
orch/runs.rs,orch/authority.rs,orch/workers/mod.rs,agents/mod.rs,chat/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de
`settle.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `AgentChanged` et reprise des agents au démarrage (J6a, J6b T7) ; sortie du processus d'un chat et sa
  cause (J7a : arrêt par le démon ou non) ; `mail::send` (type `escalation`), `wake::on_mail` (J10a) ; `receipts`.
- Produces :
  - `settle.rs` :
    - `pub(crate) const CIRCUIT_LIMIT: u32 = 3;` ; `pub(crate) fn chain_failures(rows: &[DispatchRow]) -> u32` (pur :
      échecs de démarrage et sorties sans compte rendu de toutes les affectations de la tâche ; `worker_done --outcome
      failed` ne compte pas) ;
    - `pub(crate) fn on_worker_done(state, p: &Principal, msg: &v1::OrchSend) -> Result<(), v1::Error>` : appelé par
      `mail::send` pour `worker_done` ; l'appelant doit être la cible de l'affectation (`not_dispatch_owner`) ;
      affectation réglée → `dispatch_settled` ; `succeeded` → tâche `completed` (même si le rapport liste des
      problèmes), `failed` → tâche `failed` ; rapport, `files_modified`, `report_path` rangés ; libération armée
      (tâche 6) ;
    - `pub(crate) fn on_exit(state, dispatch_id, cause: ExitCause)` : `AgentGone` (J6 : plus au premier plan) ou
      `ChatExited` → affectation `failed`, `stop_reason: exited`, tâche remise `ready`, escalade au coordinateur ; la
      chaîne atteint 3 → tâche `failed`, `result: circuit_broken`, escalade qui le dit ; `ChatStoppedByDaemon` →
      rien compté, session reprise par son identifiant (J7a), affectation gardée ;
    - au démarrage : affectation `ready` dont l'agent est repris par J6 → gardée ; reprise impossible → `lost`, tâche
      laissée `dispatched`, escalade ; reçu `worker-start` `pending` → `outcome_unknown` avec `{workspace_id,
      terminal_id, chat_id}` laissés (Orca `residualResources`) ;
    - veille : affectation `ready` sans sortie de terminal, ni tour de chat, ni note depuis 30 min → une escalade « silencieux
      depuis 30 min » (une seule par silence) et le fait pour J10c ; jamais d'arrêt.
  - `--retry-of <d>` : nouvelle affectation de la même tâche, `retry_of` posé ; refusée si la tâche est `failed` par le
    disjoncteur (`circuit_broken`).
  - J10a : `task_note` réservé au travailleur actif de la tâche ; `run_current` d'un travailleur = l'exécution de son
    affectation ; `ask` vers le coordinateur de son affectation ; `authority::commands` accepte le coordinateur d'une
    exécution ancêtre (exécution de l'affectation de l'appelant, en remontant).
- [ ] **Step 1 : tests rouges** :
  - `settle.rs` : `chain_counts_exits_not_reported_failures` (2 sorties + 1 `failed` rapporté → 2) ; `third_failure_breaks`.
  - `tests/workers.rs` : `orch_worker_done_settles` (préambule livré, `worker_done` du travailleur → tâche `completed`,
    coordinateur réveillé ; `worker_done` d'un autre jeton → `not_dispatch_owner` ; second `worker_done` →
    `dispatch_settled`) ; `orch_exit_escalates` (faux agent qui quitte → `exited`, tâche `ready`, escalade au
    coordinateur) ; `circuit_after_three_exits` (trois lancements qui quittent → tâche `failed`, `circuit_broken`,
    `--retry-of` refusé) ; `orch_restart_recovery` (démon redémarré : agent repris → affectation gardée ; reprise
    impossible → `lost`, tâche `dispatched`, escalade, rien relancé ; `worker-start` coupé → `outcome_unknown` avec ses
    ressources ; chat travailleur arrêté par le démon → session reprise, affectation gardée, `chain_failures`
    inchangé ; muet 30 min simulées → une escalade, aucun arrêt).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  chain_counts third_failure orch_worker_done orch_exit circuit_after orch_restart_recovery` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `dispatch-completion.ts`, `dispatch-circuit-breaker.ts`,
  `coordinator-escalation-triage.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : règlement des affectations, disjoncteur, reprise ».

### Task 5 : observation — `worker-show`, `worker-read`, `worker-list`

**Files :** Create `crates/nyris-daemon/src/orch/workers/observe.rs` ; Modify `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de `observe.rs`, `tests/workers.rs`,
`crates/nyris-cli/tests/orchestration.rs`.

**Interfaces :**
- Consumes : états de J6 (`blocked{permission|question|auth}`), `agent_sessions.transcript_path` (J6a), historique des
  chats (`ChatPage` côté démon, J7a), `TerminalRead` (J2/J8b `term read`), `ps::last_texts` (J10a T9, forme des
  transcriptions).
- Produces :
  - `observe.rs` : `pub(crate) fn liveness(state, d: &DispatchRow) -> v1::Liveness` (terminal vivant et agent au
    premier plan → `live` ; terminal fermé ou processus de chat sorti → `exited` ; sonde illisible → `unverifiable`) ;
    `pub(crate) fn next_hints(w: &v1::Worker) -> Vec<String>` (pur : `waiting` → « attend l'humain : <permission |
    question | connexion | confiance du dépôt> » ; `lost` → « affectation perdue : worker-abandon ou nouvel essai
    --retry-of » ; réglé non libéré → « worker-release pour fermer son terminal ») ; `get`, `list` (par exécution et
    états), `read(state, req) -> v1::WorkerOutput` (`auto` : transcription de J6 ou historique de J7, sinon
    `TerminalRead` ; `limit` en lignes, 200 par défaut, texte rendu tel quel).
  - CLI : `worker-show --dispatch`, `worker-read --dispatch [--source] [--limit]`, `worker-list [--run] [--state]` ;
    texte : état et vie en mots, `next` en lignes ; JSON = `Worker`, `{"workers": […]}`, `WorkerOutput`.
- [ ] **Step 1 : tests rouges** : `next_hints_rules` ; `tests/workers.rs` `worker_show_blocked_permission` (état J6
  `blocked{permission}` → `waiting: permission`, `next` le dit) ; `worker_read_prefers_transcript` (transcription posée
  → elle ; absente → `TerminalRead`) ; CLI `worker_verbs_json`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 next_hints worker_show worker_read worker_verbs` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : worker-show, worker-read, worker-list ».

### Task 6 : fin de vie, libération à 2 min, bornes écrites par l'app seule

**Files :** Create `crates/nyris-daemon/src/orch/workers/{life.rs,limits.rs}` ; Modify `crates/nyris-daemon/src/{orch/
workers/settle.rs,agents/launch.rs,server.rs}`, `crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de
`life.rs`, `limits.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `authority::commands` (J10a T7) ; `TerminalKill`/fermeture d'onglet (J2, J4) ; `ChatStop` (J7a) ;
  `proc::descendants` (J8a T12) ; `daemon_settings` (J5a) ; `AgentLaunch` venu d'un agent (J8b T10) ;
  `consent::confirm_destructive` (J8a).
- Produces :
  - `limits.rs` : `pub(crate) struct Limits { pub max_depth: u32, pub max_live: u32, pub max_live_per_run: u32 }`
    (défauts 4, 16, 8 ; lus de `daemon_settings`) ; `pub(crate) fn admit(l: &Limits, depth: u32, live: u32,
    live_in_run: u32) -> Result<(), v1::Error>` (pur : profondeur > 4 → `worker_depth` ; ≥ 16 ou ≥ 8 → `worker_limit`,
    message « attendez qu'un travailleur rende compte ») ; `live_count(state)` = affectations vivantes + agents lancés
    par un appelant agent encore vivants (J8b `agent launch`, coéquipiers de la tâche 10) ; `AgentLaunch` d'un
    `Principal::Agent` passe par `admit` (profondeur ignorée) ; `OrchLimitsSet` d'une connexion non `Desktop` →
    `confirmation_required` (« set from the Nyris app only ») ; `OrchLimitsGet` pour tous.
  - `life.rs` (chaque verbe : `commands` exigé ; affectation inconnue → `dispatch_not_found`) :
    - libération automatique : `worker_done` accepté, `keep_open` faux → `auto_release_at = now + 120 s` ; à
      l'échéance, si l'agent est au repos → terminal fermé ou chat arrêté (la session reste, J6/J7), `released_at` ;
      agent repris entre-temps ou `send` vers l'affectation → annulée ; un `send` vers une affectation libérée la rouvre
      par reprise de session ;
    - `keep_open(state, d, bool)` ; `stop(state, d)` : arrête l'agent et ses aides (descendants du shell du terminal ;
      chat → `ChatStop`), puis vérifie la fin des processus (5 s) ; sans preuve → `stop_unknown` (sortie 1),
      affectation laissée telle quelle ; `release(state, d)` : affectation réglée seulement (`dispatch_settled` inverse
      : non réglée → `invalid_argument`), ferme le terminal ; sans preuve → `release_unknown` ; `abandon(state, d)` :
      règle `abandoned` sans toucher aux processus, tâche remise `ready` ; aucun verbe ne supprime un espace.
  - CLI : `worker-stop`, `worker-release` (destructives : `YesArg`, `confirm_destructive`), `worker-abandon`,
    `worker-keep-open [--off]`, `worker-retain` (alias caché de `worker-keep-open`).
- [ ] **Step 1 : tests rouges** :
  - `limits.rs` : `admit_rules` (profondeur 5 → `worker_depth` ; 9ᵉ de l'exécution → `worker_limit` ; 17ᵉ →
    `worker_limit`).
  - `life.rs` : `release_armed_and_cancelled` (horloge simulée : 2 min au repos → fermé ; reprise à 1 min → annulée).
  - `tests/workers.rs` : `orch_limits` (profondeur 5 refusée, 9ᵉ travailleur d'une exécution refusé) ;
    `orch_settings_app_only` (`OrchLimitsSet` d'une connexion `Cli` → `confirmation_required` ; du bureau → écrit ;
    `agent launch` d'un agent compté dans `live_workers`) ; `stop_without_proof` (faux agent qui ignore les signaux →
    `stop_unknown`, affectation inchangée) ; `worker_stop_needs_yes` (CLI hors terminal → 3) ;
    `new_workspace_kept_open`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 admit_rules release_armed orch_limits orch_settings stop_without worker_stop_needs new_workspace_kept`
  → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `limits.rs` : Orca `nested-worker-depth.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : fin de vie des travailleurs, bornes écrites par l'app ».

### Task 7 : permissions — escalade, `deny`, `approve` en proposition, notification (démon, touche l'app)

**Files :** Create `crates/nyris-daemon/src/orch/workers/permissions.rs` ; Modify `crates/nyris-daemon/src/{agents/
mod.rs,chat/mod.rs,server.rs}`, `crates/nyris-app/src/{notify.rs,daemon_link.rs}`, `crates/nyris-cli/src/
orch_workers.rs` ; Test : `#[cfg(test)]` de `permissions.rs`, `notify.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : état `blocked{permission}` de J6 avec sa demande (session, `stamp_ms`, outil, commande : J6a T8, hook
  `PermissionRequest`) ; cartes de permission des chats (J7b, J7c) et réponse « refuser une fois » ; écriture interne
  au PTY ; `Terminals::last_desktop_input` (J10a T6) ; `guard::input_refused` (J8a T3) ; `mail::send` (J10a).
- Produces :
  - `permissions.rs` :
    - `pub(crate) fn prompt_ref(session_id: &str, stamp_ms: i64) -> String` (`<session>:<stamp_ms>` ; chat :
      identifiant de la carte de J7) ;
    - escalade : à l'entrée d'un travailleur en `blocked{permission}`, courrier `escalation` au coordinateur « Le
      travailleur <d> demande : <outil> — <commande> » avec `prompt_id` dans le corps ; une seule par demande ;
    - `pub(crate) const DENY_KEYS: &[(&str, &str)] = &[("claude", "\x1b"), ("codex", "n")];` (Orca
      `agent-smart-keys.ts` : Échap pour Claude ; `n` pour Codex, qui « ne refuse que cette demande ») ;
    - `deny(state, p, req)` : `commands` exigé ; chat → réponse « refuser une fois » à la carte ; terminal : agent hors
      de `DENY_KEYS` → `deny_unsupported` ; J6 voit encore `blocked{permission}` de même `prompt_ref` et aucune entrée
      `Desktop` depuis 1 s → la touche part (écriture interne, hors garde `term_send_refused`), sinon `deny_stale`,
      rien écrit ; la raison suit en courrier au travailleur ;
    - `approve(state, p, req)` : `commands` exigé ; ligne `orch_approvals` `proposed` dont `summary` = outil et
      commande **de la demande enregistrée** (jamais des arguments) et `reason` = raison du coordinateur ; rend
      `next: ["proposé à l'humain"]`, état `proposed` ; rien n'est envoyé à l'agent ; la demande disparue → `expired`.
  - App `notify.rs` : `Change::Escalation { dispatch_id, terminal_id | chat_id, text }` et `Change::Proposal {
    approval_id, … }` tirés d'`OrchChanged` (`pending_proposals`, `waiting_dispatches` : champs 20 et 21, posés en
    tâche 1 dans le bloc J10b du message J10a) ; notification « Le coordinateur propose d'autoriser : <outil, commande> » ou « <travailleur>
    attend l'humain : confiance du dépôt » ; clic → `reveal_terminal` du travailleur ou `open_chat`, où l'humain répond
    (cartes de J7 en chat). Les cartes elles-mêmes : J10c.
  - `term send` et `agent send` d'un non-humain vers un travailleur `blocked{permission}` : refus de J8a/J8b, vérifié ici.
  - CLI : `deny --dispatch --prompt <id> --reason`, `approve --dispatch --prompt <id> --reason` (JSON `{"state":
    "proposed"}`).
- [ ] **Step 1 : tests rouges** :
  - `permissions.rs` : `deny_keys_known` ; `approve_summary_from_record` (arguments du coordinateur qui décrivent une
    autre commande → `summary` reste celle de la demande).
  - `tests/workers.rs` : `escalation_on_permission` ; `deny_stale_no_key` (question changée → `deny_stale`, faux agent
    n'a rien lu ; entrée `Desktop` il y a 0,5 s → `deny_stale`) ; `deny_codex_sends_n` ; `approve_is_proposal` (état
    `proposed`, aucune entrée vers l'agent) ; `term_send_to_blocked_worker_refused`.
  - `notify.rs` : `proposal_notifies_and_reveals` (clic → `reveal_terminal` du travailleur).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 deny_keys approve_summary escalation_on deny_stale deny_codex approve_is term_send_to_blocked
  proposal_notifies` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : escalades de permission, deny lié à la question, approve proposé ».

### Task 8 : `nyris agent hooks prepare-codex` et son appel par `worker-start`

**Files :** Create `crates/nyris-daemon/src/agents/codex_prepare.rs` ; Modify `crates/nyris-daemon/src/{orch/workers/
start.rs,server.rs}`, `crates/nyris-cli/src/agent.rs` (J8b) ; Test : `#[cfg(test)]` de `codex_prepare.rs`,
`tests/workers.rs`, `crates/nyris-cli/tests/agent.rs`.

**Interfaces :**
- Consumes : `CodexRpc` (`hooks/list`, `config/batchWrite`) et l'approbation de J6 §5.5 (J6b T4 : empreintes des hooks
  posés par Nyris, confiance du checkout principal en `pre-trust`) ; comptes de J6d (`CODEX_HOME`) ; interrupteur
  d'intégration (`agents.integrations`, J6b).
- Produces : `pub(crate) async fn prepare(state, account_id: &str) -> Result<v1::CodexPrepared, v1::Error>` :
  intégration coupée → `integration_disabled` ; `hooks/list` puis `config/batchWrite` des seules entrées posées par
  Nyris dont l'empreinte est égale ; confiance du checkout principal pour un projet `pre-trust` ; rien d'autre écrit ;
  `worker-start --agent codex` l'appelle avant le lancement (échec → `next` le dit, lancement quand même). CLI :
  `nyris agent hooks prepare-codex [--account <id>]` (sans l'app), JSON `CodexPrepared`. WSL → J14.
- [ ] **Step 1 : tests rouges** : `only_nyris_hooks_with_equal_digest` (faux serveur d'app de J6b : un hook de Nyris à
  jour, un modifié, un étranger → seul le premier écrit) ; `disabled_integration_refused` ;
  `worker_start_codex_prepares_first` ; CLI `prepare_codex_json`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 only_nyris_hooks disabled_integration worker_start_codex prepare_codex` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `agent-hooks.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agent hooks prepare-codex ».

### Task 9 : nettoyage — règle « Travailleurs d'orchestration » et bloquant

**Files :** Modify `crates/nyris-daemon/src/upkeep/{policy.rs,rules.rs}` (J5e ; Amendement (pré-vol J9/J10, C9) : il
n'y a pas de `blockers.rs`), `crates/nyris-app/src/settings_window/` (page de nettoyage de J5e, champ de jours) ; Test : `#[cfg(test)]` des
deux modules, `tests/upkeep.rs` (J5e).

**Interfaces :**
- Consumes : `Blocker` et `PROTECTIONS` (15) de `rules.rs`, `Input`, `Rules.orchestration_workers` de `policy.rs`
  (`CleanupPolicy.orchestration_workers = 8`, J5e, posée « sans effet ») ; `created_by_dispatch`, `orch_dispatches`.
- Produces : `Blocker::OrchestrationWorker` (id `orchestration-worker`, forme des ids de J5e, « travailleur
  d'orchestration actif »), rangé juste après `LiveAgent` et inséré après `live-agent` dans `PROTECTIONS` (15 → 16) ;
  `Rules` gagne `orchestration_worker_days: u32` (`normalize` : absent → 1, borné par `MIN_DAYS`/`MAX_DAYS`) ; posé quand une affectation non réglée vit dans l'espace ; la règle
  `orchestration_workers` (désactivée par défaut) retient un espace `created_by_dispatch` dont l'affectation est réglée
  **et** libérée depuis `orchestration_worker_days` jours (1 par défaut) ; champ « jours » dans la page de nettoyage.
- [ ] **Step 0 :** (noms relevés par le pré-vol, C9 : `policy.rs::Rules`, `rules.rs::{Blocker, PROTECTIONS}`.)
- [ ] **Step 1 : tests rouges** : `cleanup_worker_blocker` (affectation non réglée → bloquant après `live-agent` ;
  réglée → absent) ; `worker_rule_disabled_by_default` ; `worker_rule_after_days` (libérée depuis 1 j + 1 ms → retenue ;
  non libérée → non).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 cleanup_worker worker_rule` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « nettoyage : travailleurs d'orchestration ».

### Task 10 : `nyris claude-teams`, pont `tmux`, entrée « Claude (équipes) » (démon, CLI, app)

**Files :** Create `crates/nyris-runtime/src/tmux.rs`, `crates/nyris-daemon/src/orch/teams.rs`,
`crates/nyris-cli/src/claude_teams.rs`, `crates/nyris-daemon/tests/teams.rs` ; Modify `crates/nyris-daemon/src/
server.rs`, `crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/agents/launch_dialog.rs` et le menu ▾ du « + »
(J6b T9) ; Test : `#[cfg(test)]` de `tmux.rs`, `claude_teams.rs`, `tests/teams.rs`.

**Interfaces :**
- Consumes : relais `AppCommand::PaneSplit` (J8a T7, T8), `Terminals::create` et `mark` (J8a), `TerminalInput`,
  `TerminalRead` ; `consent::human` (J8a T5) ; `limits::admit` (tâche 6) ; `Principal` (J10a).
- Produces :
  - runtime `tmux.rs` (en-tête : Orca `claude-agent-teams-tmux-dispatcher.ts`) : `pub enum Verb { Version,
    ShowOptions, DisplayMessage, SplitWindow, RespawnPane, SelectLayout, ResizePane, ListPanes, SendKeys, CapturePane,
    SelectPane, KillPane, LastPane, SetOption, SetWindowOption, SetHook, RefreshClient, AttachSession, DetachClient,
    SourceFile, WaitFor, HasSession }` ; `pub fn parse(argv: &[String]) -> Result<(Verb, Args), String>` (alias
    courts : `splitw`, `send`, `lsp`, `killp`, `selectp`, `resizep`, `capturep`, `display`, `respawnp`, `selectl`,
    `show`, `set`, `setw`, `lastp`, `refresh`, `attach`, `detach`, `source`, `has` ; `-V` → `Version`) ;
    `Args { target: Option<String>, format: Option<String>, keys: Vec<String>, command: Option<String>, horizontal:
    bool, … }`.
  - `orch/teams.rs` : équipe = `team_id` (uuid) lié au terminal de tête (jeton de J6 vérifié par `resolve`) ;
    `bypass_consented` rangé **à la création de l'équipe**, vrai seulement si `consent::human` tenait quand
    `claude-teams` l'a enregistrée (jamais recalculé par appel : `nyris tmux` est lancé par `claude`, pas par un TTY).
    Amendement (pré-vol J9/J10, C6) : la création est `TeamRegister` (Request 251), envoyée par `claude-teams` avant
    l'`exec` ; `pub(crate) async fn register(state, conn, p, req: v1::TeamRegister) -> Result<(), v1::Error>` range
    `bypass_consented = req.bypass_kept &&` le verdict **du démon** pour cette connexion (`caller_human_possible` de
    J8a, jamais l'affirmation de la CLI) ; `team_id` déjà connu → `invalid_argument` ; `TeamTmux` d'un `team_id`
    inconnu → `invalid_argument`, rien servi ;
    `pub(crate) fn strip_bypass(argv: &mut Vec<String>) -> bool` (partagé avec la CLI : les quatre formes) ;
    `pub(crate) async fn serve(state, p, req: v1::TeamTmux) -> v1::WorkerOutput` : la cible (`-t %<n>`) doit être un
    panneau de **cette** équipe, sinon sortie 1 « can't find pane » ; `split-window` et `respawn-pane` → `limits::admit`
    (`split-window`), commande passée par `strip_bypass` sauf si `bypass_consented`, terminal neuf **marqué** lancé avec
    cette commande, inséré dans l'onglet de tête par `PaneSplit` (app ouverte ; sinon
    terminal hors disposition, toujours servi) ; `send-keys` → `TerminalInput` vers le panneau, après `guard::input_refused` (J8a T3) : coéquipier tenu ou en
    `blocked{permission}` → sortie 1, `term_send_refused`, rien écrit ; `capture-pane` →
    `TerminalRead` ; `list-panes`/`display-message` → formats `#{pane_id}`, `#{pane_index}`, `#{window_id}` ; verbes
    de réglage → succès vide ; `kill-pane` → ferme le panneau de l'équipe ;
  - CLI `claude_teams.rs` : `nyris claude-teams [arguments de claude…]` (`trailing_var_arg`) : hors terminal de Nyris
    (`NYRIS_TERMINAL_ID` absent) → `not_an_agent_terminal` ; appelant non humain (`consent::human` faux) → retire
    `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--permission-mode bypassPermissions`
    (et la forme `--permission-mode=bypassPermissions`) et écrit sur stderr « Options de contournement retirées : un
    agent ne les accorde pas » ; Unix : dossier `<NYRIS_HOME>/run/teams/<team_id>/bin/` avec un `tmux` exécutable
    (`#!/bin/sh` + `exec '<chemin absolu de $NYRIS_CLI>' tmux "$@"`, chemin entre apostrophes échappées), puis `exec`
    de `claude` avec `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`, `PATH=<cales>:$PATH`, `TMUX=/tmp/nyris-teams-<id>,<pid>,0`,
    `TMUX_PANE=%0`, `NYRIS_TEAM_ID=<id>`, après `TeamRegister { team_id, bypass_kept }` (`bypass_kept` vrai si aucune
    option n'a été retirée ; C6) ; Windows : `claude --teammate-mode in-process`, sans cale ; `nyris tmux …`
    caché → `TeamTmux { team_id: $NYRIS_TEAM_ID, argv }`, stdout et code de sortie rendus tels quels.
  - App : entrée « Claude (équipes) » du menu « Nouvel agent » (J6b) → onglet dont la commande est `"$NYRIS_CLI"
    claude-teams`.
- [ ] **Step 1 : tests rouges** :
  - `tmux.rs` : `parse_verbs_and_aliases` (chaque verbe ; `splitw -h -t %1 'cmd'` ; verbe inconnu → `Err`).
  - `claude_teams.rs` : `teams_strip_bypass` (non humain : les quatre formes retirées, stderr le dit ; humain :
    gardées) ; `shim_calls_absolute_cli` (script écrit : `exec '/abs/nyris' tmux "$@"`, aucun mot `nyris` nu).
  - `tests/teams.rs` : `claude_teams_tmux` (faux `claude` en script qui appelle `tmux split-window` puis `tmux
    send-keys -t %1 echo ok Enter` → un terminal marqué créé, il lit `echo ok` ; `send-keys -t <terminal de
    l'utilisateur>` → refusé, rien lu ; coéquipier compté dans `live_workers` ; équipe d'un appelant non humain :
    `split-window 'claude --dangerously-skip-permissions'` et `respawn-pane` de même → coéquipier lancé sans l'option ;
    `send-keys` vers un coéquipier en `blocked{permission}` → `term_send_refused`, rien lu ; C6 : `TeamRegister {
    bypass_kept: true }` depuis un terminal marqué d'agent → `bypass_consented` faux, option retirée quand même ;
    `TeamTmux` d'une équipe non enregistrée → `invalid_argument`) ; `menu_entry_runs_claude_teams` (app,
    faux démon : l'entrée crée un onglet de commande `"$NYRIS_CLI" claude-teams`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -p nyris-app -- --test-threads=3 parse_verbs teams_strip shim_calls claude_teams_tmux menu_entry_runs`
  → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `claude-agent-teams-shim-env.ts`, `claude-agent-teams-tmux-compat.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « nyris claude-teams : équipes de Claude en panneaux natifs ».

### Task 11 : bout en bout, guides, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-cli/tests/e2e.rs`, `crates/nyris-cli/guides/nyris-orchestration/{workers,teardown,
delegation}.md` (commandes de J10b citées en code), `crates/nyris-cli/tests/fixtures/agent-context.json`,
`THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : test** `j10b_workers_end_to_end` (démon réel, faux `claude` coordinateur et faux `codex` travailleurs) :
  le coordinateur lance trois `worker-start --agent codex --worktree new-child --spec …` → trois espaces enfants,
  trois terminaux marqués, préambule livré ; chaque faux `codex` répond `worker_done --outcome succeeded` → trois
  réveils du coordinateur, tâches `completed`, libération à 2 min simulées ; un quatrième qui quitte trois fois →
  `circuit_broken` ; `workspace ps` montre exécution et tâches.
- [ ] **Step 2 :** guides : `worker-start`, `worker-show`, `worker-read`, `worker-stop`, `worker-release`, `--item`,
  délégation `worker-start --agent <autre> --keep-open` en code ; `every_guide_cites_real_commands` vert ; golden
  `agent-context` régénéré et relu.
- [ ] **Step 3 :** notices (Orca : préambule, disjoncteur, budgets 60 s, 2 min, profondeur 4, 3 échecs, verbes tmux du
  pont, touches d'`agent-smart-keys.ts`) ; `features.md` (table ci-dessous).
- [ ] **Step 4 :** suite complète une fois (pty-host construit, `NYRIS_REQUIRE_DAEMON_TESTS=1`, workspace), clippy,
  clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 5 :** commit « J10b : bout en bout, guides, notices, features.md ».

## `docs/features.md` : lignes de J10b

Chaque ligne est retrouvée **par son texte** : les numéros sont ceux de l'écriture du plan et peuvent avoir glissé
(Amendement (pré-vol J9/J10, C15)).

| Ligne | Après J10b | Tâche |
|---|---|---|
| 540 exécutions, tâches, travailleurs | `[x]` | 2–4 |
| 541 travailleurs supervisés | `[~]` (tout ; « sur un serveur appairé » → J11) | 2–6 |
| 543 portes, `approve`/`deny` | `[~]` (`approve` proposé ; carte de l'humain → J10c) | 7 |
| 267 Claude Code (part « équipes ») | note « équipes : J10b » | 10 |
| 268 équipes d'agents Claude en splits | `[x]` | 10 |
| 402 délégation entre fournisseurs | `[~]` (`worker-start --keep-open` ; puce `@<modèle>` J10c ; autre machine J11) | 11 (guide) |
| 478 `agent hooks … prepare-codex` | `[x]` (WSL → J14) | 8 |
| 479 `claude-teams` | `[x]` | 10 |
| 484 `orchestration …` | `[x]` | 2–7 |
| J5e règle « travailleurs d'orchestration » | note « J10b » | 9 |

## Self-review

- **Couverture de la spec** : §5.6 → 2 (placement, confiance du dépôt), 3 (lancement, préambule, Codex, `--item`,
  prêt), 4 (règlement, courses Q12, disjoncteur Q7), 5 (observer), 6 (fin de vie, bornes Q8) ; §5.7 → 3 (accès complet,
  adoption), 7 (escalade, `deny`, `approve`, pas de frappe, avant J10c) ; §5.10 → 2 ; §5.11 → 8, 10 ; §5.12 délégation
  → 11 (guide ; le chemin est `worker-start`) ; §5.13 → 9 ; §5.20 J10b → 2–8, 10 ; §6 J10b (`orch_worker_done_settles`,
  `orch_exit_escalates`, `orch_restart_recovery`, `orch_consent`, `orch_limits`, `orch_settings_app_only`,
  `orch_marked_terminal` via `worker_terminal_marked`, `cleanup_worker_blocker`, `claude_teams_tmux`).
- **Types** : `Dispatch`/`DispatchRow` (T2) en T3–T7 ; `Limits::admit` (T6) en T2 et T10 ; `prompt_ref` (T7) seule ;
  `preamble` (T3) en T3 et `brief` ; `item::fetch` (T3) repris par J10e.
- **Review Focus** : cinq lignes, chacune avec son test.
- **Proportion** : signatures et tests ; corps seulement pour le comptage du disjoncteur et la cale `tmux`.
