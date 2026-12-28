# J10a — Socle de l'orchestration : exécutions, tâches, courrier, expéditeurs : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)**. **J10a** (ce plan, **11 tâches**) part
de `main` **après la fusion de J6 à J9** ; il est seul dans sa phase. Il pose pour tout J10 la table des numéros,
`orchestration.proto` et la migration `0015` ; pour lui-même : identité de l'appelant, expéditeurs, exécutions, tâches,
courrier, réveil, portes, autorité, reçus, réglages, `nyris orchestration`, `workspace ps`, lignée, skill.

**Remplace** `2026-12-24-j10a-socle-orchestration.md`, gardé comme historique ; un constructeur ne le suit plus.

**Goal :** un agent crée une exécution et des tâches, écrit à un autre agent de son exécution, qui est réveillé au
repos par un pointeur nommant l'expéditeur ; une porte `--human` ne se résout que par l'humain ; un travailleur ne
lève pas sa propre porte et ne prend pas la main ; `nyris workspace ps` résume espaces et agents.

**Architecture :**
- **Protocole** : `proto/nyris/v1/orchestration.proto` (neuf, importé par `daemon.proto`) ; champs partagés dans
  `agent.proto`, `chat.proto`, `cli.proto`, `worktree.proto` ; capacité `orchestration.v1` (`CAP_ORCHESTRATION`).
- **Runtime** (pur) : `crates/nyris-runtime/src/orch.rs` (états et transitions, graphe, adresses, en-têtes, pointeur,
  budgets d'Orca) ; `crates/nyris-runtime/skills/nyris-orchestration/SKILL.md`.
- **Démon** : module neuf `crates/nyris-daemon/src/orch/` (`mod`, `caller`, `runs`, `receipts`, `mail`, `wait`,
  `wake`, `gates`, `authority`, `settings`, `ps`), `db/orch.rs`, `migrations/0015_orchestration.sql` ; touche
  `server.rs`, `db.rs`, `peer.rs` et `confirm.rs` (J8a), `assist/send.rs` (J6e), `agents/message.rs` (J8b), `chat/`
  (J7a), `terminals/mod.rs`, `projects/{create,naming}.rs`.
- **CLI** : `crates/nyris-cli/src/orchestration.rs` (neuf), `workspace.rs` (J8b), `output.rs` ; guides
  `crates/nyris-cli/guides/nyris-orchestration/`.
- **App** : `notify.rs` (J6c, courrier et décisions pour l'humain) ; puce d'expéditeur du chat (J7a).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14, rusqlite 0.44, clap 4, gpui `=0.3.0`, gpui-kit 1.0.0, `sha2`,
`subtle`, `getrandom`, `uuid`, `serde_json`. **Aucun crate neuf** (`keyring`, `keyring-core`, `zeroize` : J10e).

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md` : §1, §2 (objectifs 1, 2, 7 ;
anti-objectifs), §3, §4 (réveil, chats travailleurs), §5.1–5.5, §5.8, §5.9 (lignes J10a), §5.10, §5.19, §5.20 et §5.22
(J10a), §5.21, §5.25, §6 (J10a), §8, §9, §10.1, §11, **§15 (prime)** : 15.1 points 1–3 et 8 ; Q1, Q2, Q5–Q8, Q10, Q13,
Q18–Q20 ; 15.3 points 1, 7, 9 ; 15.4.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` (clone hors dépôt) :
`src/cli/specs/orchestration{,-send-spec,-send-flags,-gate-specs}.ts` ; `src/cli/skills/guides/orchestration{.md,/}` ;
`src/shared/orchestration/{orchestration-timing-budgets,orchestration-retry-request-id}.ts` ;
`src/shared/orchestration/mailbox/{agent-status-rule,agent-sender-resolution,orchestration-party-identity,
orchestration-ask-timeout,orchestration-message-wait-timeout}.ts` ; `src/main/runtime/orchestration/mailbox/
{delivery-hold,notifications,senders}/`. Chaque fichier qui reprend une forme le dit en tête ; notices en tâche 11.

**Écarts avec la spec :**
1. Ruling: `MessageSender` et `SenderKind` vivent dans `agent.proto` (section `// J10a`) — `AgentSend` et `ChatSend`
   les portent, et `orchestration.proto` importera `agent.proto` en J10b (`AgentStatus`) : l'inverse ferait un cycle —
   coût si faux : un message à déplacer, aucun numéro de champ changé.
2. Ruling: un chat est prouvé par son jeton **et**, sous Unix, par son processus (pid et départ) parmi les ancêtres du
   pair ; sous Windows, par le jeton seul — §15 Q1 dit « jeton = preuve d'un chat » ; l'ascendance est déjà lue par
   J8a et ferme un jeton copié hors du chat — coût si faux : un outil détaché du chat (double fork) appelle `external`.
3. Ruling: `run-show --open` ne relaie rien en J10a (sortie 1, « La vue Exécution arrive avec J10c ») ;
   `AppCommand.run_show` est seulement défini (§15 Q20) — coût si faux : aucun.
4. Ruling: `j10_settings_set` (259) à `key` vide est une lecture, permise à tous, qui rend toutes les clés dans
   `OrchReceipt.settings_json` ; une écriture hors `Desktop` effectif sort `confirmation_required` (« réglage modifiable
   depuis l'app seulement ») — 259 est le seul numéro des réglages et le §5.22 n'a pas de code dédié — coût si faux :
   une requête de lecture à prendre dans `125–129`.
5. Ruling: `projects/naming.rs::ticket_branch` (§5.6) est posé ici — J10b (`--item`) et J10d (« Démarrer un espace »)
   tournent en parallèle et en ont besoin tous deux — coût si faux : 30 lignes livrées un plan plus tôt.

## Numéros de tout J10 (table fixe, recopiée de la spec §10.1 et §15.4)

| Ressource | J10a | J10b | J10c | J10d | J10e | Libre après J10 |
|---|---|---|---|---|---|---|
| `Request` (`daemon.proto`) | 216–233, 259 | 234–242 | 243–245 | 246–251 | 252–258 | — |
| `Response` | 109–114 | 115–117 | 118 | 119–121 | 122–124 | 125–129 |
| `Event` | 35 `orch_changed` | — | 36 `activity_changed` | 37 `task_items_changed` | 38 `trackers_changed` | 39–44 |
| `AppCommand` (`cli.proto`) | 25 `run_show` (servi par J10c) | — | — | 26 `task_item_show` | — | 27–29 |
| `AgentSend` (`agent.proto`, J6e 1–8 ; J10 9–18) | 9 `sender` (démon seul) | — | — | — | — | 10 |
| `ChatSend` (`chat.proto`, J7 ≤ 59 ; J10 60–69) | 60 `sender` | — | — | — | — | 61 |
| `AgentMessage` (`cli.proto`, J8b 1–6 ; J10 7–16) | 7 `caller` (`OrchCaller`) | — | — | — | — | 8 |
| `AgentHookEvent` (`agent.proto` ; J10 26–35) | — | 26 `tool_input` | — | — | — | 27 |
| `WorkspaceCreate` (`worktree.proto` ; J10 23–32) | 23 `no_parent` | — | — | 24 `from_item` | — | 25 |
| `Workspace` (`project.proto` ; J10 54–63) | — | 54 `created_by_dispatch` | — | — | — | 55 |
| `TerminalInfo` (`terminal.proto` ; J10 28–37) | — | 28 `dispatch_id`, 29 `team_id` | — | — | — | 30 |
| `OperationResult` (`worktree.proto` ; J10 11–20) | — | 11 `dispatch_id` | — | — | — | 12 |
| `CleanupPolicy`, `WorkspaceUpdate`, `ProjectSettings` | — | — | — | — | — | inchangés (J10 : 9–18, 26–35, 23–32 ; `ProjectSettingsSet` 12–21) |
| Migration | `0015_orchestration.sql` (toutes les tables du §5.21) | — | — | — | — | `0016` |
| Capacité | `orchestration.v1` | `orchestration.workers.v1` | `activity.v1` | `tasks.v1` | `trackers.v1` | — |

**Requêtes** :
- J10a : 216 `orch_run_create`, 217 `orch_run_use`, 218 `orch_run_list`, 219 `orch_run_get`, 220 `orch_task_create`,
  221 `orch_task_list`, 222 `orch_task_update`, 223 `orch_send`, 224 `orch_check`, 225 `orch_reply`, 226 `orch_inbox`,
  227 `orch_ask`, 228 `orch_gate_create`, 229 `orch_gate_resolve`, 230 `orch_gate_list`, 231 `orch_request_get`,
  232 `orch_reset`, 233 `workspace_ps`, 259 `j10_settings_set` ;
- J10b : 234 `worker_start`, 235 `worker_get`, 236 `worker_read`, 237 `worker_list`, 238 `worker_end`,
  239 `worker_permission`, 240 `orch_dispatch`, 241 `codex_prepare`, 242 `team_tmux` ;
- J10c : 243 `activity_list`, 244 `activity_mark`, 245 `human_answer` ;
- J10d : 246 `task_items_list`, 247 `task_item_get`, 248 `task_item_update`, 249 `projects_v2_list`,
  250 `projects_v2_get`, 251 `projects_v2_field_set` ;
- J10e : 252 `tracker_source_list`, 253 `tracker_source_set`, 254 `tracker_source_test`, 255 `tracker_source_remove`,
  256 `linear_call`, 257 `jira_call`, 258 `tracker_media_get`.

**Réponses** : J10a 109 `orch_receipt`, 110 `orch_runs`, 111 `orch_tasks`, 112 `orch_messages`, 113 `orch_gates`,
114 `workspace_ps_result` ; J10b 115 `worker`, 116 `workers`, 117 `worker_output` ; J10c 118 `activity` ; J10d
119 `task_items`, 120 `task_item`, 121 `projects_v2` ; J10e 122 `tracker_sources`, 123 `tracker_result`,
124 `tracker_media`.

**Règles de la table** :
- fixe ; le Step 0 de la tâche 1 de chaque plan vérifie ses numéros ; un plan à court de place s'arrête et le signale,
  il ne déborde jamais sur le bloc d'un autre ;
- `orchestration.proto` : sections `// J10a`, `// J10b`, `// J10c` ; `tasks.proto` : `// J10d`, `// J10e` ; un champ
  ajouté à un message d'un plan antérieur prend le premier numéro libre de ce message ;
- fin de vie, permission et préambule des travailleurs passent chacun par une requête à variante (J10b) ;
- à la fusion de deux plans parallèles, **le second fusionné garde les lignes des deux** : blocs de
  `orchestration.proto` et `tasks.proto`, sous-commandes de `crates/nyris-cli/src/main.rs`, rail et `commands.rs`,
  bras de `server.rs::dispatch` et de `mutates`, `CAPABILITIES`.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 5 → 6 → 7 ∥ voie C : 8 → 9 → 10) → 11.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{orchestration,daemon,agent,chat,worktree,cli}.proto`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, migration, `tests/db.rs` |
| 2 | **D** (démon) | 3–7 | `nyris-runtime/src/{orch.rs,lib.rs}`, `nyris-daemon/src/{orch/*,db/orch.rs,peer.rs,confirm.rs,assist/send.rs,agents/message.rs,chat/*,terminals/mod.rs,server.rs,lib.rs}`, `nyris-app/src/{notify.rs,chat/*}`, `tests/orch.rs` |
| 2 | **C** (CLI) | 8–10 | `nyris-cli/src/{orchestration.rs,workspace.rs,main.rs,output.rs}`, `nyris-cli/guides/nyris-orchestration/`, `nyris-runtime/{src/bundled_skills.rs,skills/}`, `nyris-cli/tests/*`, `nyris-daemon/src/{orch/ps.rs,projects/{create,naming}.rs}` (T9) |
| 3 | seule | 11 | `nyris-cli/tests/e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- La voie C se teste sur faux démon tant que D n'est pas fusionnée ; T9 touche `ps.rs`, la lignée et le bras 233.
- **Fichiers partagés entre voies** : `server.rs` (bras de `dispatch`), `nyris-runtime/src/lib.rs` (`mod`). Le second
  fusionné garde les lignes des deux. Deux agents lourds au plus ; en série, l'ordre 1 à 11 vaut tel quel.

## Global Constraints

**Protocole et données**
- « Protocole additif. Deux fichiers neufs, importés par `daemon.proto` » ; « Sans capacité, […] la CLI refuse avec la
  phrase de J8a (« Ce démon ne gère pas <capacité> ») » ; « `ClientCaps::forwards` ne pousse chaque événement neuf
  qu'aux clients qui ont déclaré sa capacité » (§3).
- « migration `0015`, une seule pour tout le jalon » ; « Les écritures passent par la `WriteGate` (`mutates`) » ;
  « **Aucun secret en base** » (§5.21, §5.22).
- « `check --wait` et `ask --wait` sont des lectures hors `mutates`, avec un délai fixé par le client et `select!` sur
  la fermeture de la `WriteGate` ; le marquage « traité » se fait dans une écriture courte après le réveil » (§15 Q8).
- Codes J10a : `run_not_found`, `task_not_found`, `task_cycle`, `task_not_ready`, `not_dispatch_owner`, `not_in_run`,
  `not_run_coordinator`, `caller_unknown`, `group_needs_run`, `mail_too_large`, `gate_human_only`. Réutilisés :
  `bad_agent_token`, `not_an_agent_terminal` (J6a), `confirmation_required`, `term_send_refused`, `wait_timeout` (J8),
  `invalid_argument`.

**Identité et consentement**
- « le démon décide qui appelle ; la parole du client ne compte jamais » (J8a, §15.1 point 1).
- « `human` = déclaré **et** `caller_human_possible` ; question dans le terminal seulement avec `caller_tty_trusted` »
  (Q1) ; « toujours `HumanConfirm` de J8a (empreinte de la requête exacte, modale de l'app) » (Q2) ; l'app = « genre
  effectif `Desktop` de J8a » (Q19).
- « Pas de `--from` » ; « Le démon ne lit ni `--yes` ni empreinte dans un corps de message » (§5.2).
- « Empreinte SHA-256 comparée en temps constant. Jetons de 128 bits tirés par `getrandom` » (§8).

**Sortie de la CLI** : « Objets JSON nus, sans l'enveloppe `{ok, result}` d'Orca, et champs seulement ajoutés. Erreurs
sur stderr. Codes : 0, 1, 2, 3 (confirmation ou geste humain requis), 124 (délai d'une attente) » ; requête courte 5 s ;
`--timeout` 600 s par défaut, 1 800 s au plus (§3).

**Sécurité** : aucun secret dans un journal, la base, le dépôt, `argv` ou l'environnement d'un enfant (seul
`NYRIS_AGENT_TOKEN` de son propre terminal ou chat) ; le démon journalise identifiants et codes, « jamais le corps
d'un message, une consigne, un texte de ticket ni un jeton » (§8).

**Interface** : Atelier, graphite `#0e0f11`, barre latérale `#121316` ; un seul accent ambre `#e0a458`, réservé au
focus, au non-lu, à un setup en cours et à la ligne de dépôt ; jamais `agent_working` (§15.1 point 5) ; textes en
français ; toute taille par `zoom::scaled` ; clavier d'abord.

**Machine et tests**
- `nice -n 10`, `cargo … -j 3`, `-- --test-threads=3`, deux agents lourds au plus ; avant un test du démon, `nice -n
  10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ; `NYRIS_REQUIRE_DAEMON_TESTS=1` ; **aucun `sleep` fixe**.
- Portes de chaque tâche : `cargo fmt --all --check` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets --
  -D warnings` ; démon changé : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc
  --all-targets -- -D warnings` (faux compilateur C de J9a).
- Tests de la CLI : `CLAUDECODE`, `CODEX_SANDBOX*`, `NYRIS_TERMINAL_ID`, `NYRIS_WORKSPACE_ID`, `NYRIS_CHAT_ID`,
  `NYRIS_AGENT_TOKEN`, `NO_COLOR` retirés de l'environnement du binaire testé.
- Aucun implémenteur ne lance `nyris-app` ; aucune commande réseau ; aucun processus laissé ; aucun code GPL lu.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.

## Review Focus

1. **Un agent qui se fait passer pour un autre ou pour l'humain** : jeton de B présenté depuis A, jeton d'un chat hors
   du chat, `human` dans un terminal marqué, `env -u NYRIS_AGENT_TOKEN` → jamais `Human`. → tâche 3
   (`caller_rules`, `forged_caller_refused`, `orch_human_without_token_refused`, `orch_marked_terminal`).
2. **Un travailleur qui se donne raison** : `gate-resolve` de sa porte, `run-use` de son exécution, `task-update
   --status completed`, `reset --all --yes`, `completed → *` par un agent → refusés. → tâche 7 (`orch_authority`,
   `human_gate_by_agent`, `completed_is_human_only`).
3. **Le réveil qui colle dans l'invite de l'humain, se double ou se perd** : frappe dans les 3 s, autre envoi en
   attente, attente de J6e expirée, redémarrage → différé ou réarmé, jamais doublé. → tâche 6 (`orch_wake_pointer`).
4. **Deux agents qui se remercient sans fin** : 21ᵉ message d'une paire dans l'heure → gardé sans réveil. → tâche 6
   (`wake_cap_per_pair`).
5. **Une relance qui double l'effet, une attente qui bloque l'arrêt** : même `--retry-request` deux fois → un effet ;
   `pending` au redémarrage → `outcome_unknown` ; `check --wait` pendant l'arrêt → rendu sans tenir la `WriteGate`. →
   tâches 4, 5 (`orch_retry_request`, `receipt_pending_after_restart`, `wait_releases_on_shutdown`).
6. **Courrier de groupe marqué pour tous par un seul lecteur** → tâche 5 (`group_delivery_per_mailbox`).

---

### Task 1 : protocole — `orchestration.proto` (J10a), champs partagés, capacité, client (seule)

**Files :** Create `proto/nyris/v1/orchestration.proto` ; Modify `proto/nyris/v1/{daemon,agent,chat,worktree,
cli}.proto`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` des trois fichiers Rust.

**Interfaces :**
- Consumes : `Error` (`worktree.proto`), `require` du client, `ClientCaps::{from_hello, forwards}`, `CAPABILITIES`,
  `dispatch`, `mutates`.
- Produces :
  - `agent.proto`, `// J10a` : `enum SenderKind { SENDER_KIND_UNSPECIFIED = 0; SENDER_HUMAN = 1; SENDER_AGENT = 2;
    SENDER_PROCESS = 3; SENDER_EXTERNAL = 4; SENDER_NYRIS = 5; }` ; `MessageSender { SenderKind kind = 1; string agent
    = 2; string terminal_id = 3; string chat_id = 4; string label = 5; string workspace_name = 6; bool gone = 7; }`
    (`label` : titre de l'onglet, sinon 6 premiers signes de l'id) ; `AgentSend.sender = 9`.
  - `chat.proto` : `ChatSend.sender = 60` ; `worktree.proto` : `WorkspaceCreate.no_parent = 23` (`bool`) ;
    `cli.proto` : `AgentMessage.caller = 7` (`OrchCaller`), `AppCommand` `RunShow run_show = 25` (`RunShow { string
    run_id = 1; }`).
  - `orchestration.proto`, `// J10a` (en-tête : capacités des trois sections, crédit Orca) :
    - `OrchCaller { string terminal_id = 1; string chat_id = 2; string token = 3; bool human = 4; }` ;
    - `enum OrchTaskStatus { ORCH_TASK_STATUS_UNSPECIFIED = 0; ORCH_PENDING = 1; ORCH_READY = 2; ORCH_DISPATCHED = 3;
      ORCH_COMPLETED = 4; ORCH_FAILED = 5; ORCH_BLOCKED = 6; }` ;
    - `OrchRun { string id = 1; string objective = 2; MessageSender coordinator = 3; string workspace_id = 4; int64
      created_at = 5; int64 closed_at = 6; uint32 open_tasks = 7; string parent_run_id = 8; }` ;
    - `OrchTask { string id = 1; string run_id = 2; string title = 3; string spec = 4; repeated string deps = 5;
      string parent_id = 6; OrchTaskStatus status = 7; string result = 8; string note = 9; int64 note_at = 10; int64
      created_at = 11; int64 updated_at = 12; string item_ref = 13; }` ;
    - `OrchMessage { string id = 1; string run_id = 2; MessageSender from = 3; string to = 4; string type = 5; string
      subject = 6; string body = 7; string thread_id = 8; string task_id = 9; string dispatch_id = 10; int64
      created_at = 11; int64 handled_at = 12; repeated string files_modified = 13; string report_path = 14; string
      outcome = 15; }` (`handled_at` : celui de la livraison du lecteur) ;
    - `OrchGate { string id = 1; string task_id = 2; string run_id = 3; string question = 4; repeated string options
      = 5; bool human_only = 6; string status = 7; string resolution = 8; MessageSender resolved_by = 9; int64
      created_at = 10; int64 resolved_at = 11; string dispatch_id = 12; }` ;
    - requêtes : toutes `OrchCaller caller = 1;`, et `string request_id = 2;` si elles changent l'état (« … ») :
      `OrchRunCreate { …; string objective = 3; }` ; `OrchRunUse { …; string run_id = 3; }` ; `OrchRunList { caller
      = 1; bool current_only = 2; bool include_closed = 3; }` ; `OrchRunGet { caller = 1; string run_id = 2; }` ;
      `OrchTaskCreate { …; string run_id = 3; string title = 4; string spec = 5; repeated string deps = 6; string
      parent_id = 7; string item_ref = 8; }` ; `OrchTaskList { caller = 1; string run_id = 2; repeated OrchTaskStatus
      statuses = 3; bool ready = 4; }` ; `OrchTaskUpdate { …; string task_id = 3; OrchTaskStatus status = 4; optional
      string result = 5; optional string note = 6; }` ; `OrchSend { …; string to = 3; string type = 4; string subject
      = 5; string body = 6; string thread_id = 7; string task_id = 8; string dispatch_id = 9; repeated string
      files_modified = 10; string report_path = 11; bool interrupt = 12; string outcome = 13; }` ; `OrchCheck {
      caller = 1; bool peek = 2; bool all = 3; uint32 wait_ms = 4; string thread_id = 5; }` ; `OrchReply { …; string
      message_id = 3; string body = 4; }` ; `OrchInbox { caller = 1; string run_id = 2; string terminal_id = 3;
      uint32 limit = 4; bool full = 5; }` ; `OrchAsk { …; string question = 3; repeated string options = 4; string
      task_id = 5; string dispatch_id = 6; }` ; `OrchGateCreate { …; string task_id = 3; string question = 4; repeated
      string options = 5; bool human_only = 6; }` ; `OrchGateResolve { …; string gate_id = 3; string resolution = 4;
      }` ; `OrchGateList { caller = 1; string task_id = 2; string status = 3; string run_id = 4; }` ; `OrchRequestGet
      { caller = 1; string request_id = 2; }` ; `OrchReset { …; ResetScope scope = 3; string run_id = 4; }` (`enum
      ResetScope { RESET_SCOPE_MINE = 0; RESET_SCOPE_TASKS = 1; RESET_SCOPE_MESSAGES = 2; RESET_SCOPE_ALL = 3; }`) ;
      `WorkspacePs { caller = 1; int64 since_ms = 2; uint32 limit = 3; bool agent_wait = 4; }` ; `J10SettingsSet {
      string key = 1; string value_json = 2; }` ;
    - réponses : `enum ReceiptState { RECEIPT_STATE_UNSPECIFIED = 0; RECEIPT_COMPLETED = 1; RECEIPT_PENDING = 2;
      RECEIPT_OUTCOME_UNKNOWN = 3; RECEIPT_ABSENT = 4; }` ; `OrchReceipt { string request_id = 1; ReceiptState state
      = 2; string run_id = 3; string task_id = 4; string message_id = 5; string gate_id = 6; string dispatch_id = 7;
      repeated string next = 8; bool woke = 9; bool interrupted = 10; string command = 11; string thread_id = 12;
      string settings_json = 13; }` ; `OrchRuns { repeated OrchRun runs = 1; string current_run_id = 2; }` ;
      `OrchTasks`, `OrchMessages`, `OrchGates` (une liste, champ 1) ; `PsAgent { string terminal_id = 1; string
      chat_id = 2; string agent = 3; string state = 4; string last_asked = 5; string last_said = 6; string waiting =
      7; bool texts_hidden = 8; }` ; `PsWorkspace { string workspace_id = 1; string name = 2; string project_name = 3;
      string linked_review = 4; string linked_issue = 5; string run_id = 6; string task_id = 7; int64 last_active_at
      = 8; repeated PsAgent agents = 9; }` ; `WorkspacePsResult { repeated PsWorkspace workspaces = 1; }` ;
    - événement : `OrchChanged { repeated string run_ids = 1; repeated string mailboxes = 2; uint32 human_unread = 3;
      MessageSender latest_from = 4; string latest_subject = 5; string human_gate_id = 6; string human_gate_question
      = 7; }`.
  - `daemon.proto` : `import "nyris/v1/orchestration.proto";`, oneofs aux numéros de la table ;
    `nyris-protocol/src/lib.rs` : `pub const CAP_ORCHESTRATION: &str = "orchestration.v1";`.
  - `client.rs` : une méthode par requête (`orch_run_create(&self, r: v1::OrchRunCreate) -> Result<v1::OrchReceipt,
    ClientError>` … `workspace_ps`, `j10_settings_set`), chacune `require(CAP_ORCHESTRATION)` ; `orch_check` porte
    son délai de requête à `wait_ms + 5 s`.
  - `server.rs` : `CAPABILITIES` gagne la capacité ; `mutates()` vrai pour les requêtes à `request_id` et
    `J10SettingsSet` à clé non vide ; faux pour `OrchCheck` (même sans `peek`, Q8), `OrchInbox`, listes, `get`,
    `WorkspacePs` ; bras J10a à `unsupported` (« not yet ») jusqu'aux tâches 3–9 ; `OrchChanged` filtré par capacité.
- [ ] **Step 0 : numéros libres et noms amont.**
  - `grep -n` des numéros J10a dans `daemon.proto` (216–233, 259 ; 109–114 ; 35), `agent.proto` (`AgentSend` 9),
    `chat.proto` (60), `cli.proto` (`AgentMessage` 7, `AppCommand` 25), `worktree.proto` (23) → libres ;
    `0012`–`0014` présents, `0015` absent. Sinon : s'arrêter et le signaler (la table est fixe).
  - Noms amont vérifiés après fusion (un nom changé s'écrit en tête de ce plan, puis se suit) : J6a
    `agents/token.rs::{new_token, hash, check}`, `agent_sessions.{permission_mode, transcript_path}` ; J6c
    `notify.rs::{Change, Prefs, reveal_space}` ; J6e `assist/send.rs::Sender::send`, `AgentSend` 1–8,
    `AgentSendChanged`, `TerminalInfo.pending_send` ; J7a `chat/process.rs::{SpawnSpec.extra_env, Supervised}`,
    `ChatSend` (≤ 59), `ChatInterrupt`, `SendMode`, table `chats`, import de `agent.proto` par `chat.proto` ; J8a
    `peer.rs::PeerIdentity`, `ConnHandle.peer`, `HelloAck.caller_*`, `confirm.rs::{Confirmations, action_digest,
    describe}`, `HumanConfirm` (151), `terminals/guard.rs`, `Terminals::is_marked`, CLI `consent.rs`, `output.rs`,
    `guide.rs` ; J8b `AgentMessage` (154, 1–6), `agents/message.rs::{deliver, is_full_access}`, `wrap_untrusted_as`,
    CLI `workspace.rs` ; J8c `bundled_skills.rs::BUNDLED`.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `orch_messages_roundtrip` (`OrchSend` à deux `files_modified` et `OrchCaller { terminal_id: "t1",
    token: "x", human: false }`, `OrchReceipt` à deux `next`, `WorkspacePsResult` à deux agents → identiques) ;
    `agent_send_without_sender_reads` (`AgentSend` de J6e → `sender == None`) ; `chat_send_sender_is_60`.
  - `client.rs` : `orch_methods_need_cap` (sans la capacité → `unsupported`, aucune trame) ;
    `check_wait_extends_request_timeout` (`wait_ms` 10 000 → délai 15 s).
  - `server.rs` : `hello_ack_announces_orchestration` ; `orch_mutates_table` (`OrchSend`, `OrchReset`,
    `J10SettingsSet { key: "orchestration.maxDepth" }` → vrai ; `OrchCheck`, `OrchInbox`, `WorkspacePs`,
    `J10SettingsSet { key: "" }` → faux) ; `orch_changed_forwarded_by_cap`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  orch_ agent_send_without chat_send_sender check_wait_extends hello_ack_announces` → FAIL.
- [ ] **Step 3 :** écrire le proto, la constante, les méthodes et les bras.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : orchestration.proto (J10a), champs partagés, table des numéros de J10 ».

### Task 2 : migration `0015_orchestration.sql`, toutes les tables de J10 (seule)

**Files :** Create `crates/nyris-daemon/migrations/0015_orchestration.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(15, include_str!(…))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `chats` (J7a), `workspaces` (`0006`), `terminals` (`0002`), `PRAGMA foreign_keys = ON`.
- Produces (§5.21 corrigé par §15.4 ; dates en ms ; préfixes `run_`, `task_`, `d-`, `msg_`, `gate_`, `card_`, `act_`,
  `src_`) :
  - `orch_runs (id PK, objective NOT NULL, coordinator_kind CHECK IN ('human','agent','process','external'),
    coordinator_id NOT NULL, parent_run_id → orch_runs SET NULL, workspace_id → workspaces SET NULL, created_at,
    closed_at)` (`coordinator_id` : `terminal:<id>`, `chat:<id>`, `human`) ;
  - `orch_tasks (id PK, run_id → orch_runs CASCADE, title, spec, item_ref, deps DEFAULT '[]', parent_id → orch_tasks
    SET NULL, status NOT NULL, result, note, note_at, created_by NOT NULL, created_at, updated_at)` + index
    `(run_id, status)` ;
  - `orch_dispatches (id PK, task_id → CASCADE, run_id → CASCADE, retry_of, chain_failures DEFAULT 0, target_kind CHECK
    IN ('terminal','chat'), target_id, workspace_id, agent, model, effort, permission, surface CHECK IN
    ('terminal','chat'), preamble DEFAULT '', depth, keep_open DEFAULT 0, state CHECK IN ('starting','ready',
    'running','settled','released','outcome_unknown'), stop_reason, outcome CHECK (NULL ou 'succeeded','failed',
    'exited','lost','abandoned','circuit_broken'), report, report_path, files_modified, auto_release_at, released_at,
    last_heard_at NOT NULL, started_at NOT NULL, settled_at)` + index `(run_id, state)`, `(target_kind, target_id)` ;
  - `orch_messages (id PK, run_id → CASCADE, from_kind, from_id, from_label, to_address, type, subject, body,
    thread_id, task_id, dispatch_id, files_modified, report_path, outcome, created_at)` — **sans `handled_at`** ;
  - `orch_deliveries (message_id → orch_messages CASCADE, mailbox, handled_at, PRIMARY KEY (message_id, mailbox))` +
    index `(mailbox, handled_at)` ; `orch_current (caller_key PK, run_id → orch_runs CASCADE)` ;
  - `orch_gates (id PK, task_id → CASCADE, run_id → CASCADE, dispatch_id, question, options DEFAULT '[]', human_only,
    status CHECK IN ('open','resolved'), resolution, resolved_by, created_at, resolved_at)` ;
  - `orch_human_cards (id PK, kind CHECK IN ('approve','gate','full_access','trust'), dispatch_id, gate_id,
    prompt_ref, summary NOT NULL, reason, state CHECK IN ('open','allowed','denied','expired'), created_at,
    answered_at)` ;
  - `orch_requests (request_id PK, caller, command, state CHECK IN ('pending','completed','outcome_unknown'), result,
    created_at)` ;
  - `activity_events (id PK, kind, workspace_id, terminal_id, chat_id, run_id, dispatch_id, title, needs_human DEFAULT
    0, created_at, read_at, cleared_at)` + index `(created_at)` ;
  - `tracker_sources (id PK, kind CHECK IN ('linear','jira_cloud','jira_dc'), label, base_url, email, cloud_id, secret
    NOT NULL CHECK IN ('keychain','file'), link_key NOT NULL, account_label, hidden DEFAULT 0, status_sync DEFAULT
    '{}', created_at)` — **ni jeton ni `token_env`** ;
  - `vault_entries (name PK, kind NOT NULL, label NOT NULL DEFAULT '', owner NOT NULL DEFAULT '', created_at NOT NULL,
    used_at)` — coffre de tout Nyris, rempli par J10e et étendu par les jalons suivants sans changer le schéma
    (réconciliation du 2026-12-28, spec §16) ;
  - `ALTER TABLE chats ADD COLUMN agent_token_hash BLOB` ; `ALTER TABLE workspaces ADD COLUMN created_by_dispatch
    TEXT` ; `ALTER TABLE terminals ADD COLUMN team_id TEXT`.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j10_tables` (`PRAGMA table_info` → colonnes exactement
  celles-ci, dans l'ordre ; `orch_messages` sans `handled_at`, `tracker_sources` sans `token_env`) ;
  `migration_from_j9_upgrades` (base v14 avec un chat, un espace, un terminal → v15, lignes intactes, colonnes neuves
  à NULL) ; `run_delete_cascades` (tâches, affectations, messages, livraisons, portes, `orch_current` partis) ;
  `tracker_secret_checked` (`'env'` refusé ; `'keychain'`, `'file'` acceptés) ; `dispatch_state_checked` (`state
  'done'`, `outcome 'cancelled'` refusés).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3 migration_ run_delete
  tracker_secret dispatch_state` → FAIL.
- [ ] **Step 3 :** écrire la migration, l'enregistrer.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « démon : migration 0015, toutes les tables de J10 ».

### Task 3 : identité — `OrchCaller`, jeton des chats, expéditeur sur `AgentSend`, `ChatSend`, `agent send` (voie D)

**Files :** Create `crates/nyris-runtime/src/orch.rs` (partie « expéditeur »), `crates/nyris-daemon/src/orch/{mod.rs,
caller.rs}` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{peer.rs,assist/send.rs,
agents/message.rs,chat/mod.rs,chat/process.rs,db.rs,server.rs,lib.rs}`, `crates/nyris-app/src/chat/` ; Test :
`#[cfg(test)]` de `orch.rs`, `caller.rs` ; `crates/nyris-daemon/tests/{orch.rs,chat.rs,agent_message.rs}`.

**Interfaces :**
- Consumes : `ConnHandle.{kind, peer}`, `PeerIdentity`, `proc::ancestry`, `guard::human_possible`,
  `Terminals::is_marked` (J8a) ; `token::{new_token, hash, check}` (J6a) ; `SpawnSpec.extra_env`, `Supervised::{pid,
  started_at}` (J7a) ; `Sender::send` (J6e) ; `message::{deliver, is_full_access}`, `wrap_untrusted_as` (J8b).
- Produces :
  - runtime : `pub fn sender_header(s: &v1::MessageSender) -> Option<String>` : agent → « [Nyris] Message de <Agent> ·
    <terminal|chat> <label> · espace <nom> » ; process → « [Nyris] Message d'un processus · terminal <label> » ;
    external → « [Nyris] Message d'un processus externe » ; nyris → « [Nyris] Message de Nyris » ; human → `None` ;
    `pub fn with_header(s: &v1::MessageSender, text: &str) -> String`.
  - `db.rs` : `Db::chat_set_token_hash(&self, chat_id: &str, hash: &[u8; 32])`, `Db::chat_token_hash(&self, chat_id:
    &str) -> rusqlite::Result<Option<[u8; 32]>>`.
  - chats : chaque processus de chat reçoit dans `extra_env` `NYRIS_CHAT_ID=<id>` et `NYRIS_AGENT_TOKEN=<32 hex>`
    (128 bits, neuf à chaque lancement), empreinte rangée ; `Chats::hosted(&self) -> HashMap<String, (u32,
    Option<i64>)>` ; les autres `NYRIS_*` restent retirées.
  - `peer.rs` : `PeerIdentity.chat_id: Option<String>` (ancêtre égal au processus d'un chat, pid et départ ; Unix).
  - `orch/caller.rs` : `pub(crate) enum Target { Terminal(String), Chat(String) }` ; `pub(crate) enum Principal {
    Human, Agent { target: Target, agent: String }, Process { terminal: String }, External, Nyris }` ;
    `pub(crate) fn resolve(state: &State, conn: &ConnHandle, c: &v1::OrchCaller) -> Result<Principal, v1::Error>` :
    1. `Desktop` effectif → `Human` ;
    2. `c.human` et `caller_human_possible` (faux dans un terminal marqué ou un chat, jeton ou non) → `Human` ;
    3. terminal du pair : `c.terminal_id` non vide et différent, ou `c.chat_id` posé → `bad_agent_token` ; jeton vide
       → `External` ; `token::check` faux → `bad_agent_token` ; agent vu par J6 ou `peer.agent_ancestor` → `Agent`,
       sinon `Process` ;
    4. chat : empreinte égale (`subtle`) et, sous Unix, `peer.chat_id == c.chat_id` → `Agent { Chat }`, sinon
       `bad_agent_token` ;
    5. ni l'un ni l'autre : jeton présent → `bad_agent_token`, sinon `External`.

    `sender_of(state, p) -> v1::MessageSender` (libellé, espace, `gone` si fermé) ; `key(p) -> String` (`human`,
    `terminal:<id>`, `chat:<id>`, `external`, `nyris`).
  - `assist/send.rs` : `AgentSend.sender` venu d'un client est **effacé** ; posé par le démon, `compose` met
    `with_header` en tête, l'encadré non fiable dessous.
  - `agents/message.rs` : `deliver` résout `AgentMessage.caller` et construit lui-même `AgentSend` ou `ChatSend` avec
    `sender` (§15.1 point 2) ; **aucun `not_in_run`** (`agent send` reste hors graphe, §5.4).
  - chat : `ChatSend.sender` → texte = `with_header(…)` ; l'app rend la ligne « [Nyris] Message … » d'un message
    utilisateur en puce d'expéditeur (icône d'agent, tons neutres). Ruling: puce tirée du texte, sans champ
    d'historique — aucun numéro de J7 n'est réservé pour cela — coût si faux : un faux en-tête tapé par l'humain
    s'affiche en puce ; le texte reçu par l'agent est le même.
- [ ] **Step 1 : tests rouges** :
  - runtime : `sender_header_texts` (golden des cinq sortes).
  - `caller.rs` : `caller_rules` (`Desktop` → `Human` ; humain possible → `Human` ; humain dans un terminal marqué ou
    un chat → pas `Human` ; jeton juste avec agent → `Agent`, sans → `Process` ; sans jeton → `External` ; jeton faux
    ou `terminal_id` ≠ ascendance → `bad_agent_token`).
  - `tests/orch.rs` : `forged_caller_refused` (enfant de A avec jeton et id de B → `bad_agent_token`) ;
    `chat_identity_by_token_and_ancestry` (enfant du faux pair JSON-lines → `Agent { Chat }` ; même jeton hors du
    chat → `bad_agent_token`, Unix) ; **`orch_human_without_token_refused`** (§15.3 point 1 : enfant d'un terminal
    marqué sous `env -u NYRIS_AGENT_TOKEN`, `human: true` → `External` ; une porte `--human` reste
    `gate_human_only`) ; `orch_marked_terminal` (terminal de `term new`, `human: true`, bon jeton → `Process`).
  - `tests/chat.rs` : `chat_children_env` (J7a amendé : `NYRIS_CHAT_ID` = id, jeton de 32 hex dont l'empreinte égale
    `chats.agent_token_hash`, deux lancements → deux jetons ; seules `NYRIS_CLI`, `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`).
  - `tests/agent_message.rs` : `agent_send_carries_header` (Codex de A → B : le faux de B lit d'abord « [Nyris]
    Message de Codex · terminal … ») ; `agent_send_not_scoped` (hors exécution → livré) ; `client_sender_cleared`
    (`AgentSend` brut à `sender` humain depuis une CLI → l'en-tête collé est celui de l'appelant réel).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 sender_header caller_rules
  forged_caller chat_identity orch_human_without orch_marked chat_children_env agent_send_ client_sender` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; J7a `child_env_has_no_nyris_vars`, J6e `generation_cannot_act` inchangés et verts ;
  portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « expéditeurs : OrchCaller prouvé par le démon, jeton des chats, en-tête des messages ».

### Task 4 : exécutions et tâches — table des états, graphe, exécution courante, reçus (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{runs.rs,receipts.rs}`, `crates/nyris-daemon/src/db/orch.rs` ;
Modify `crates/nyris-runtime/src/orch.rs` (« états », « graphe »), `crates/nyris-daemon/src/{orch/mod.rs,server.rs}` ;
Test : `#[cfg(test)]` de `orch.rs`, `runs.rs`, `receipts.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : `Principal`, `resolve`, `key` (T3) ; tables (T2) ; `WriteGate`.
- Produces :
  - runtime, **table des états** (§15 Q5, Q10), publiée pour J10b et J10c : `pub enum TaskStatus { Pending, Ready,
    Dispatched, Completed, Failed, Blocked }` ; `pub enum Actor { Daemon, Coordinator, Worker, Human }` ;
    `pub fn task_transition(from: TaskStatus, to: TaskStatus, by: Actor) -> bool` :

    | De → vers | Permis à |
    |---|---|
    | `pending` ↔ `ready` ; `pending`/`ready` ↔ `blocked` | démon (dépendances, portes, `dep_failed`) |
    | `ready` → `dispatched` ; `dispatched` → `ready` | démon (affectation ; sortie sans compte rendu, J10b) |
    | `dispatched` → `completed` / `failed` | travailleur (`worker_done`, J10b), coordinateur, humain |
    | tout sauf `completed` → `failed` (`--result cancelled`) ; `failed` → `pending` | coordinateur, humain |
    | `completed` → tout | **humain seul** |
    | le reste | personne (`invalid_argument`) |

    `pub enum DispatchState { Starting, Ready, Running, Settled, Released, OutcomeUnknown }` ; `pub enum Outcome {
    Succeeded, Failed, Exited, Lost, Abandoned, CircuitBroken }` ; `pub fn dispatch_transition(from, to) -> bool`
    (`starting → ready | settled | outcome_unknown` ; `ready → running | settled` ; `running → settled` ; `settled →
    released` ; `outcome_unknown → settled` ; `settled` d'issue `lost` → `settled` d'issue `abandoned`,
    seul changement d'issue permis, par le coordinateur ou l'humain : `worker-abandon` de J10b, spec §5.6 cas 2) ; `pub enum Life { Live, Exited, Unverifiable }` (calculée à
    l'affichage, J10b) ; `SPEC_MAX = 32_000`, `NOTE_MAX = 500` ; `pub struct Node { id, deps, stored: TaskStatus,
    open_gate: bool }` ; `pub fn has_cycle(nodes: &[Node], new: &Node) -> bool` ; `pub fn effective(nodes: &[Node])
    -> Vec<(String, TaskStatus, Option<&'static str>)>` (une passe topologique : dépendances `completed` sans porte →
    `ready` ; porte ouverte → `blocked` ; dépendance `failed` → `blocked`, raison `dep_failed`).
  - `db/orch.rs` : `run_insert`, `run_get`, `runs_of`, `current_get`, `current_set`, `task_insert`, `tasks_of`,
    `task_set_status`, `task_set_note`, `runs_close_idle(before_ms) -> usize`, `request_*` ; une transaction par
    mutation.
  - `orch/runs.rs` :
    - `run_create(state, p, objective) -> Result<v1::OrchRun, v1::Error>` : coordinateur = appelant, `workspace_id`
      de son terminal ou chat, `parent_run_id` = exécution de son affectation vivante (J10b ; tests : ligne insérée),
      `orch_current[key(p)]` posé ; `run_current`, `run_list`, `run_get` ;
    - `task_create(state, p, req)` : exécution vide → courante, sinon `run_not_found` ; > 32 000 → `invalid_argument` ;
      dépendance hors exécution → `task_not_found` ; `has_cycle` → `task_cycle` ; `item_ref` posé → `unsupported`
      (« --item : J10b ») ;
    - `recompute(tx, run_id) -> Vec<Escalation>` : écrit les statuts effectifs changés ; chaque `dep_failed` donne
      une escalade `nyris` au coordinateur (envoyée par T5) ;
    - `task_note(state, p, id, note)` : travailleur de la tâche ou coordinateur ; coupée à 500 ; jamais de réveil ;
    - `close_idle_runs(state, now_ms)` au démarrage : 30 jours sans tâche ouverte → `closed_at` ; close → toute
      écriture `run_not_found` (« run is closed »).
  - `orch/receipts.rs` : `pub(crate) async fn once<F>(state, caller_key: &str, request_id: &str, command: &str, run:
    F) -> Result<v1::OrchReceipt, v1::Error>` : `completed` → rejoué ; `pending` → `RECEIPT_PENDING`, rien relancé ;
    absent → ligne `pending` avant l'effet ; `run` appelle `effect_started()` avant son premier effet ; `Err` avant
    → ligne retirée (le même id relance) ; `Err` après → rangé et rejoué ; autre appelant → `invalid_argument` ;
    `get(…)` (`absent` si inconnu) ; démarrage : `pending` → `outcome_unknown` ; purge à 24 h, au démarrage et chaque
    heure.
  - `server.rs` : bras 216, 218–221, 222 (note ; statut : T7), 231 ; écritures par `receipts::once` ; `OrchChanged
    { run_ids }` publié.
- [ ] **Step 1 : tests rouges** :
  - runtime : `task_transitions_table` (chaque case ; `completed → failed` par `Coordinator` faux, par `Human` vrai) ;
    `dispatch_transitions_table` ; `ready_when_deps_completed` ; `cycle_refused` (`a→b`, `b→c`, nouveau `c→a` ;
    auto-dépendance) ; `gate_blocks` ; `dep_failed_blocks` ; `diamond_one_pass`.
  - `runs.rs` : `current_set_on_create` ; `closed_after_30_days` (horloge en argument : 30 j + 1 ms → close ; une
    tâche `pending` → ouverte).
  - `receipts.rs` : `replay_same_result` ; `other_caller_same_id_refused` ; `error_before_effect_releases`.
  - `tests/orch.rs` : `task_create_cycle_is_task_cycle` ; `spec_too_long` (32 001) ;
    `run_create_by_agent_binds_terminal` ; `dep_failed_escalates` (A `failed` → B `blocked`, une `escalation` de
    Nyris dans `run:<id>`) ; `receipt_pending_after_restart` (redémarrage → `request-show` rend `outcome_unknown`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 transitions_table ready_when cycle_refused gate_blocks dep_failed diamond current_set closed_after
  replay_same other_caller error_before task_create_cycle spec_too_long run_create_by receipt_pending` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : table des états, exécutions, tâches en graphe, reçus d'idempotence ».

### Task 5 : courrier — livraisons par destinataire, portée, groupes, encadré, attentes longues (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{mail.rs,wait.rs}` ; Modify `crates/nyris-runtime/src/orch.rs`
(« adresses »), `crates/nyris-daemon/src/{orch/mod.rs,db/orch.rs,server.rs}` ; Test : `#[cfg(test)]` de `orch.rs`,
`mail.rs`, `wait.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : T3, T4 ; `message::is_full_access`, `wrap_untrusted_as` (J8b) ; états de J6 ; `WriteGate::closing`.
- Produces :
  - runtime : `pub enum Address { Run(String), Dispatch(String), Terminal(String), Chat(String), All, Idle,
    Agent(String), Workspace(String) }` ; `pub fn parse_address(s: &str) -> Result<Address, String>` ; `BODY_MAX =
    64 * 1024` ; `TYPES = ["status", "message", "question", "escalation", "worker_done"]` ; `pub fn wakes(kind: &str,
    thread_id: &str) -> bool` (`status` sans fil → faux).
  - `orch/mail.rs` :
    - `send(state, p, req) -> Result<v1::OrchReceipt, v1::Error>` : type vide → `status`, inconnu →
      `invalid_argument` ; > 64 Kio → `mail_too_large` ; `outcome`, `files_modified`, `report_path` hors `worker_done`
      → `invalid_argument` (Q18), `outcome` ∉ {`succeeded`, `failed`} → `invalid_argument` ; `worker_done` d'un autre
      que l'affectation → `not_dispatch_owner` ; `report_path` relatif, confiné au worktree, jamais lu (§15.3 point 7) ;
    - groupes : sans exécution courante → `group_needs_run` ; résolus à l'envoi en affectations vivantes, jamais le
      coordinateur ; **une ligne `orch_deliveries` par boîte** (Q6) ;
    - portée (non humain) : `reachable(state, p, &addr)` faux → `not_in_run` ; `interrupt` hors coordinateur et hors
      ses affectations → `not_run_coordinator` ; `reachable` = coordinateur, affectations et descendants,
      coordinateurs des exécutions ancêtres ;
    - `mailboxes_of(state, p)` : `terminal:`/`chat:` de l'appelant, `dispatch:` de ses affectations vivantes, `run:`
      de ses exécutions ;
    - `check(state, p, peek, all, thread_id)` : sans `all`, le plus ancien lot non lu (même fil consécutif) ; marque
      **ses seules livraisons** sauf `peek`/`all` ;
    - `reply` (au `from`, même fil, type `message`) ; `ask` (vers le coordinateur de l'affectation, sinon de
      l'exécution courante ; type `question` ; fil neuf dans `OrchReceipt.thread_id` ; rend aussitôt) ; `inbox`
      (traités, récents d'abord, 20, corps à 200 signes sans `full`) ;
    - vers un agent en accès complet ou `bypassPermissions`, d'un expéditeur non humain →
      `wrap_untrusted_as("autre agent", …)` sous l'en-tête.
  - `orch/wait.rs` (Q8) : `pub(crate) async fn check_wait(state, p, req) -> Result<v1::OrchMessages, v1::Error>` :
    abonnement au canal interne des livraisons **avant** la lecture ; `tokio::select!` sur livraison (boîte et fil) |
    `sleep(wait_ms)` | `writes.closing()` ; marquage par `state.writes.run(…)` court ; délai → `wait_timeout` ;
    fermeture → `db`.
  - `server.rs` : bras 223–227 ; 224 à `wait_ms > 0` → `check_wait`.
- [ ] **Step 1 : tests rouges** :
  - runtime : `address_forms` (`@worktree:x` → `Err`) ; `status_rule`.
  - `mail.rs` : `outcome_only_with_worker_done`.
  - `tests/orch.rs` : `orch_scope` (affectation insérée : hors exécution → `not_in_run` ; vers son coordinateur →
    livré ; `--interrupt` → `not_run_coordinator`) ; `group_excludes_coordinator` ; `group_without_run` ;
    `group_delivery_per_mailbox` (`@all` vers trois → trois livraisons ; une lit, deux gardent leur non-lu) ;
    `mail_too_large` (65 537 octets) ; `worker_done_owner` ; `orch_retry_request` (même `request_id` deux fois, l'un
    pendant l'autre → un message, deux reçus égaux) ; `full_access_target_framed` ; `check_wait_wakes_on_mail` ;
    `check_wait_timeout` (`wait_ms` 50, horloge suspendue) ; `wait_releases_on_shutdown` (arrêt pendant l'attente →
    `db` avant la fin de l'arrêt ; une écriture concurrente n'a jamais attendu).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 address_forms status_rule outcome_only orch_scope group_ mail_too_large worker_done_owner
  orch_retry full_access_target check_wait wait_releases` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : courrier par destinataire, portée, attentes hors barrière ».

### Task 6 : réveil — pointeur de terminal, chat en file, humain notifié, plafond, `--interrupt` (voie D, app)

**Files :** Create `crates/nyris-daemon/src/orch/wake.rs` ; Modify `crates/nyris-runtime/src/orch.rs` (pointeur),
`crates/nyris-daemon/src/{orch/{mod.rs,mail.rs},assist/send.rs,terminals/mod.rs,server.rs}`,
`crates/nyris-app/src/{notify.rs,daemon_link.rs}` ; Test : `#[cfg(test)]` de `orch.rs`, `wake.rs`, `notify.rs`,
`tests/orch.rs`.

**Interfaces :**
- Consumes : `Sender::send`, `AgentSendChanged`, `TerminalInfo.pending_send` (J6e) ; `AgentChanged` (J6a) ;
  `ChatSend`, `ChatInterrupt`, `SendMode::{NOW, QUEUE}` (J7a) ; `Change`, `Prefs`, `reveal_space` (J6c) ; T5.
- Produces :
  - runtime : `pub fn pointer_text(unread: u32, last: &v1::MessageSender) -> String` → « [Nyris] 2 messages non lus,
    dernier de Codex · terminal 3 : lancez "$NYRIS_CLI" orchestration check » (« 1 message non lu ») ;
    `CHAT_WAKE_MAX = 8_000`, `WAKES_PER_HOUR = 20`, `TYPING_QUIET = 3 s`.
  - `terminals/mod.rs` : `Terminals::last_desktop_input(&self, id: &str) -> Option<Instant>`.
  - `orch/wake.rs` :
    - `Wakes` : pointeur par terminal (`armed`, `send_id` en vol), `Budget` ;
    - `on_mail(state, msg, deliveries)` : `wakes` faux → rien ; terminal → `arm` ; chat → `ChatSend { text:
      with_header(corps) si ≤ 8 000, sinon pointer_text ; mode: QUEUE ; sender }` ; humain → `human_unread` monte ;
    - `arm` puis `try_fire` : agent au repos selon J6, aucun autre envoi en attente, `last_desktop_input` > 3 s (sinon
      nouvel essai à l'échéance) ; `AgentSend { text: pointer_text, submit: true, when_idle: true, sender: Nyris }` ;
      un seul pointeur en vol ; texte recalculé à chaque départ ;
    - réarmement : passage au repos avec du non-lu ; `EXPIRED` ou `CANCELLED` du pointeur ; démarrage du démon ;
    - `Budget::allow(&mut self, from: &str, to: &str, now: Instant) -> bool` (une heure glissante, 20 par paire
      d'agents ; humain et `nyris` non comptés) ; refus → gardé, `woke: false`, `next: ["réveil plafonné : 20 par
      heure entre deux agents"]`, compteur `capped` (ligne d'activité : J10c) ;
    - `--interrupt` : chat → `ChatInterrupt` puis `ChatSend` `NOW` ; terminal → si J6 voit `working` (jamais
      `blocked`), touche d'interruption du catalogue (Échap, vérifiée au plan), puis le pointeur ; sinon
      `interrupted: false`.
  - App `notify.rs` (réveils humains de J10a, §5.4, §5.5) : `Change::Mail { from: v1::MessageSender, subject: String
    }` quand `human_unread` monte ; `Change::Decision { question: String }` quand `human_gate_id` est posé ;
    « <expéditeur> : <sujet> » ou « Décision requise : <question> » (réglage `agent_needs_you`) ; clic →
    `reveal_space` de l'espace de l'exécution ; aucun texte injecté.
- [ ] **Step 1 : tests rouges** :
  - runtime : `pointer_text_golden`. `wake.rs` : `wake_cap_per_pair` (20 accordés, 21ᵉ refusé, une heure simulée plus
    tard accordé ; autre paire libre ; humain jamais compté).
  - `tests/orch.rs` (faux agents en script nommés `claude`) : `orch_wake_when_idle` (`working` → rien tapé ; au repos
    → pointeur lu une fois, expéditeur nommé ; `status` sans fil → aucun réveil) ; `orch_wake_pointer` (envoi en
    attente → différé ; 30 min simulées → réarmé ; redémarrage avec du non-lu → un seul pointeur ; `TerminalInput`
    `Desktop` il y a 1 s → parti à 3 s) ; `orch_chat_wake` (`QUEUE`, en-tête + corps ; 9 000 → pointeur) ;
    `interrupt_only_when_working` (`blocked` → aucune touche, `interrupted: false`).
  - `notify.rs` : `mail_for_human_notifies` (0 → 1 : une notification ; 1 → 1 : aucune) ; `human_gate_notifies`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-app -- --test-threads=3 pointer_text wake_cap orch_wake orch_chat_wake interrupt_only mail_for_human
  human_gate_notifies` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `wake.rs` : Orca `mailbox/delivery-hold/`, `agent-status-rule.ts`.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : réveil par pointeur, chats en file, humain notifié ».

### Task 7 : portes, autorité du coordinateur, `reset`, gestes humains, réglages de J10 (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{gates.rs,authority.rs,settings.rs}` ; Modify
`crates/nyris-daemon/src/{orch/{mod.rs,runs.rs},confirm.rs,server.rs}` ; Test : `#[cfg(test)]` de `authority.rs`,
`settings.rs`, `confirm.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : `Confirmations::take`, `action_digest`, `describe`, `HumanConfirm` (J8a) ; `Principal` (T3) ;
  `task_transition`, `recompute` (T4) ; `mail::send` (T5) ; `wake::on_mail` (T6).
- Produces :
  - `confirm.rs` : `pub(crate) fn human_gesture(state: &State, conn: &ConnHandle, method: &request::Method) -> bool`
    (`Desktop` effectif, ou `Confirmations::take(conn.id, &action_digest(method))`) ; `describe` gagne :
    `OrchGateResolve` `--human` → « Trancher la décision « <question> » de la tâche « <titre> » : <résolution> » ;
    `OrchRunUse` → « Prendre la coordination de l'exécution « <objectif> », tenue par <expéditeur> » ; `OrchReset`
    `ALL` → « Effacer toute la coordination : <n> exécutions, leurs tâches, messages et affectations » ;
    `OrchTaskUpdate` depuis `completed` → « Rouvrir la tâche terminée « <titre> » ».
  - `orch/authority.rs` : `commands(state, p, run_id)` (`Human`, coordinateur ou coordinateur d'une ancêtre → `Ok`,
    sinon `not_run_coordinator`) ; `not_party(state, p, gate)` (affectation qui a posé la porte ou bloquée →
    `not_run_coordinator`) ; `run_use(state, conn, p, run_id, method)` (un travailleur ne prend ni sa propre exécution
    ni une ancêtre → `not_run_coordinator` ; coordinateur agent vivant, appelant non humain sans `human_gesture` →
    `confirmation_required` ; sinon `orch_current` mis à jour, l'ancien prévenu par un courrier `nyris` « Coordination
    reprise par <expéditeur> ») ; `reset(…)` (`ALL` → `human_gesture` ; d'un agent, les autres portées ne touchent
    que ses exécutions).
  - `orch/gates.rs` : `create` (coordinateur ou travailleur de la tâche ; tâche `blocked` ; `human_only` →
    `OrchChanged.human_gate_id`, `question`) ; `resolve` (`human_only` sans `human_gesture` → `gate_human_only` ;
    sinon `commands` et `not_party` ; tâche recalculée ; demandeur réveillé par un message `nyris` sur le fil) ;
    `list`.
  - `orch_task_update` à `status` : `commands`, puis `task_transition(from, to, actor)` ; `completed → *` exige
    `human_gesture` (Q10).
  - `orch/settings.rs` (Q13) : `KEYS = ["orchestration.maxDepth", "orchestration.maxLiveWorkers",
    "orchestration.maxLiveWorkersPerRun", "activity.retentionDays", "tasks.lastSource", "tasks.hiddenSources"]` ;
    `set(state, conn, req)` : clé vide → lecture (`settings_json`, défauts 4, 16, 8, 30, `{}`, `[]`) ; clé hors liste
    → `invalid_argument` ; non `Desktop` → `confirmation_required` ; bornes 1–8, 1–64, 1–32, 1–365, objet
    `{projet: source}`, tableau de chaînes ; écrit dans `daemon_settings`.
    Ruling: ces plafonds sont fixés au plan — la spec donne les défauts, pas les bornes, et un plafond garde un
    réglage d'ôter la garde — coût si faux : un nombre à changer dans `settings.rs`.
  - `server.rs` : bras 217, 222 (statut), 228–230, 232, 259.
- [ ] **Step 1 : tests rouges** :
  - `commands_rules` ; `settings_bounds` (`maxDepth` 9, clé `orchestration.foo` → `invalid_argument` ; clé vide →
    défauts) ; `describe_orch_actions` (quatre résumés exacts).
  - `tests/orch.rs` : `orch_authority` (affectation insérée : `run-use` de sa propre exécution → `not_run_coordinator`
    ; prise d'un coordinateur agent vivant par un agent → `confirmation_required`, puis après `HumanConfirm` du bureau
    → pris, l'ancien prévenu ; `gate-resolve` et `task-update --status completed` par l'affectation bloquée →
    `not_run_coordinator` ; `reset --all` d'un agent → `confirmation_required`) ; `human_gate_by_agent`
    (coordinateur agent → `gate_human_only`, porte `open` ; bureau → résolue, tâche `ready`, demandeur réveillé) ;
    `completed_is_human_only` (coordinateur `completed → pending` → `confirmation_required` ; bureau → permis) ;
    `orch_settings_app_only` (CLI, même humaine → `confirmation_required` ; bureau → écrit ; lecture à clé vide
    depuis la CLI → permise).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  commands_rules settings_bounds describe_orch orch_authority human_gate completed_is_human orch_settings` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : portes, autorité du coordinateur, gestes humains, réglages de J10 ».

### Task 8 : CLI `nyris orchestration` (verbes J10a), reçus, attentes (voie C)

**Files :** Create `crates/nyris-cli/src/orchestration.rs`, `crates/nyris-cli/tests/orchestration.rs` ; Modify
`crates/nyris-cli/src/{main.rs,output.rs}`, `crates/nyris-cli/tests/fixtures/agent-context.json`.

**Interfaces :**
- Consumes : `Failure`, `classify`, `exit_for`, `french`, `need_cap`, `within` (J8a) ; `consent::{human, confirm,
  confirm_destructive, YesArg}` (J8a) ; struct `Caller` de J8a (inchangée) ; client (T1).
- Produces :
  - `orchestration.rs` (en-tête : Orca `src/cli/specs/orchestration*.ts`) :
    - `pub(crate) fn orch_caller(conn: &Connection, json: bool) -> v1::OrchCaller` (`NYRIS_TERMINAL_ID`,
      `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`, `human = consent::human(conn, json)` ; le démon décide) ;
    - `pub(crate) struct RetryArg { #[arg(long = "retry-request")] pub id: Option<String> }` ; `request_id(a) ->
      String` (fourni, sinon UUID v4) ; un échec d'écriture ajoute `"request_id"` au JSON et « Pour relancer sans
      doubler : --retry-request <id> » au texte ;
    - `pub(crate) struct OrchTimeout { #[arg(long, default_value_t = 600, value_parser =
      clap::value_parser!(u32).range(1..=1800))] pub timeout: u32 }` ;
    - `pub(crate) enum OrchCommand` : `RunCreate { --objective }`, `RunUse { id }`, `RunCurrent`, `RunList { --all }`,
      `RunShow { id?, --open }`, `TaskCreate { --spec | --spec-file <chemin|->, --task-title, --deps <JSON>,
      --parent, --run, --item }`, `TaskList { --status, --ready, --brief, --run }`, `TaskUpdate { --id, --status,
      --result, --note }`, `Send { --to, --subject, --body | --body-file, --type, --thread-id, --task-id,
      --dispatch-id, --files-modified…, --report-path, --outcome succeeded|failed, --interrupt }`, `Check { --peek,
      --all, --wait, OrchTimeout }`, `Reply { --id, --body }`, `Inbox { --run, --terminal, --limit, --full }`, `Ask {
      --question, --options a,b, --wait, OrchTimeout }`, `GateCreate { --task, --question, --options <JSON>, --human
      }`, `GateResolve { --id, --resolution }`, `GateList { --task, --status, --run }`, `RequestShow { --request }`,
      `Reset { --all | --tasks | --messages, YesArg }` ; écritures avec `RetryArg` ;
    - `pub(crate) async fn run(conn, cmd: OrchCommand, json: bool) -> Result<(), Failure>`.
  - Règles : `need_cap(CAP_ORCHESTRATION)` ; `--spec-file -` lit stdin ; `--deps` invalide → `invalid_argument`
    local ; `confirmation_required` ou `gate_human_only` et un humain répond → `consent::confirm` envoie
    `HumanConfirm` de la requête **identique** (même `request_id`) puis la relance ; `--yes` n'y suffit jamais ;
    `reset` : `confirm_destructive` (sortie 3 sans `--yes` hors terminal), puis `confirm` pour `--all` ; `check
    --wait` → `OrchCheck { wait_ms }` ; `ask --wait` → `OrchAsk` puis `OrchCheck { thread_id, wait_ms }` ; délai →
    124 ; `run-show --open` → sortie 1, « La vue Exécution arrive avec J10c » ; aucun `--from`.
  - `output.rs` : `exit_for("gate_human_only") == 3` ; `french` pour chaque code J10a (« Exécution introuvable »,
    « Tâche introuvable », « Ces dépendances formeraient un cycle », « Tâche pas prête », « Seule l'affectation
    elle-même rend ce compte », « Hors de votre exécution : écrivez à votre coordinateur ou à vos travailleurs »,
    « Seul le coordinateur de l'exécution ou l'humain peut faire cela », « Appelant inconnu », « Un groupe demande une
    exécution courante », « Message trop long (64 Kio au plus) », « Seul l'humain tranche cette décision »).
  - Sorties : JSON nu (`{"request_id", "state", …, "next": []}`, `{"runs", "current_run_id"}`, `{"tasks"}`,
    `{"messages"}`, `{"gates"}`) ; texte : une ligne par élément, état en mot (« en attente », « prête »,
    « affectée », « terminée », « échouée », « bloquée »), expéditeur sur chaque message, via `printable`.
- [ ] **Step 1 : tests rouges** :
  - `orchestration.rs` : `request_id_generated_or_kept` ; `timeout_bounds` (1801 → sortie 2) ; `deps_json_checked` ;
    `no_from_flag` (`send --from x` → sortie 2).
  - `tests/orchestration.rs` (démon réel) : `orch_verbs_json_shapes` (chaque verbe J10a, texte et `--json`) ;
    `check_wait_timeout_124` ; `ask_wait_returns_reply` ; `reset_needs_yes_off_tty` (→ 3) ;
    `gate_resolve_human_from_test_desktop` (le bureau reçoit `ConfirmHuman` dont le résumé cite la question) ;
    `retry_hint_on_failure` ; `need_cap_message` ; `run_show_open_exit_1`.
  - `agent-context` : golden régénéré (`NYRIS_UPDATE_GOLDENS=1`), diff relu : `reset` marqué `destructive`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  orchestration request_id_ timeout_bounds deps_json no_from_flag agent_context` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « cli : nyris orchestration, exécutions, tâches, courrier, portes ».

### Task 9 : `nyris workspace ps` borné au graphe, parent inféré, `--no-parent` (voie C, touche le démon)

**Files :** Create `crates/nyris-daemon/src/orch/ps.rs` ; Modify `crates/nyris-daemon/src/{projects/create.rs,
projects/naming.rs,server.rs}`, `crates/nyris-cli/src/{workspace.rs,main.rs}` ; Test : `#[cfg(test)]` de `ps.rs`,
`naming.rs`, `crates/nyris-daemon/tests/orch.rs`, `crates/nyris-cli/tests/workspace.rs` (J8b).

**Interfaces :**
- Consumes : `Projects` (`linked_review`, `linked_issue`), états de J6, `agent_sessions.transcript_path`, historique
  de J7a, `orch_dispatches`, `Principal` et `mail::reachable` (T3, T5 ; avant leur fusion, un agent ne voit que
  l'état), `WorkspaceCreate.parent_id` (champ 9), `no_parent` (T1).
- Produces :
  - `orch/ps.rs` : `TAIL_MAX = 256 * 1024`, `TEXT_MAX = 120` ; `pub(crate) fn last_texts(path: &Path, agent: &str) ->
    (String, String)` (256 derniers Kio, lignes JSON depuis la fin ; Claude `type: "user" | "assistant"`,
    `message.content` ; Codex `response_item`, `role` ; 120 signes, sauts de ligne en espaces ; rien gardé) ;
    `parse_since(s) -> Result<i64, String>` (`30m`, `12h`, `7d`, `2w`) ; `pub(crate) async fn ps(state, p:
    &Principal, req) -> v1::WorkspacePsResult` (actifs depuis `since`, défaut 7 j, récents d'abord, `limit` 50 ;
    exécution et tâche d'une affectation vivante ; un `PsAgent` par terminal ou chat ouvert, `waiting` si
    `agent_wait` ; **appelant agent : textes lus seulement dans son graphe, sinon `texts_hidden` et l'état J6**,
    §15.3 point 9 ; `spawn_blocking`, 8 lectures en parallèle au plus).
  - `projects/create.rs` (§5.10, §15.1 point 8) : `WorkspaceCreate` non `Desktop`, `parent_id` vide, `no_parent` faux
    → `parent_id` = espace du terminal (`ConnHandle.peer`) ou du chat (`peer.chat_id`) de l'appelant, s'il est du
    même projet.
  - `projects/naming.rs` : `pub(crate) async fn ticket_branch(candidate: &str, key: &str) -> String` (gardé s'il ne
    commence pas par `-` et que `git check-ref-format --branch` l'accepte ; sinon tiré de la clé : `ABC-123` →
    `abc-123`, `github:412` → `issue-412`).
  - CLI `workspace.rs` : `ps { --since, --limit, --agent-wait }` (alias `worktree ps`) ; texte « <projet> / <espace>
    PR #<n>  issue <clé>  exécution <id> · tâche <titre> » puis, indenté, « <Agent> · <état> · demandé : « … » · dit :
    « … » » ; JSON `{"workspaces": […]}` ; `create --no-parent`.
- [ ] **Step 1 : tests rouges** :
  - `ps.rs` : `since_forms` (`7x` → `Err`) ; `tail_reads_last_texts` (300 Kio, textes en fin trouvés, début jamais
    lu) ; `codex_rollout_texts` ; `text_cut_at_120`. `naming.rs` : `ticket_branch_rules` (`feat/abc` gardé ; `-x`,
    `a..b`, `x.lock`, `a b` → tirés de la clé).
  - `tests/orch.rs` : `ps_scoped_for_agent` (agent hors du graphe de B → `texts_hidden`, `last_said` vide ; humain →
    textes) ; `inferred_parent` (enfant d'un terminal de A → A ; `no_parent` → vide ; bureau → vide ; chat de A → A).
  - `tests/workspace.rs` : `workspace_ps_json` ; `worktree_ps_alias` ; `create_no_parent_flag`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 since_forms tail_reads codex_rollout text_cut ticket_branch ps_scoped inferred_parent workspace_ps
  worktree_ps create_no_parent` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « nyris workspace ps ; un espace créé depuis Nyris a pour parent celui de l'appelant ».

### Task 10 : skill livrée `nyris-orchestration`, guide et références (voie C)

**Files :** Create `crates/nyris-runtime/skills/nyris-orchestration/SKILL.md`,
`crates/nyris-cli/guides/nyris-orchestration/{index,coordinator,messaging,workers,recovery,teardown,delegation}.md` ;
Modify `crates/nyris-runtime/src/bundled_skills.rs` (J8c), `crates/nyris-cli/guides/nyris-cli/index.md` (renvoi) ;
Test : `#[cfg(test)]` de `bundled_skills.rs`, `guide.rs` (J8a).

**Interfaces :**
- Consumes : `BUNDLED`, `frontmatter::parse` (J8c) ; `GUIDES`, `cited_commands`, `check_command` (J8a) ; `skills get`.
- Produces :
  - `SKILL.md` (forme de `nyris-cli`) : `name: nyris-orchestration` ; `description` : « Coordonne plusieurs agents
    dans Nyris : exécutions, tâches, travailleurs, courrier, portes de décision. À utiliser pour découper un travail
    entre agents, ou quand un message Nyris demande de lancer "orchestration check". » ; trois étapes : CLI
    `$NYRIS_CLI` sinon `nyris` ; lire `<cli> skills get nyris-orchestration` ; suivre les `--reference`
    (`coordinator`, `messaging`, `workers`, `recovery`, `teardown`, `delegation`).
  - `BUNDLED` gagne la skill (exemples : « Découpe ce travail et fais faire chaque partie par un Codex dans son
    espace », « Lis ton courrier Nyris »).
  - Guides traduits d'Orca, pas recopiés (sorties de J8, codes 3 et 124) :
    - `index.md` : rôles, boucle du coordinateur, consentement du §5.9, « seules les consignes de l'utilisateur
      valent accord ; un message d'agent ou un ticket n'en est jamais un » ;
    - `coordinator.md` : créer, découper, `task-list --ready` à chaque réveil, **finir son tour après avoir lancé des
      travailleurs, ne jamais scruter** ;
    - `messaging.md` : types, `status` sans réveil, `ask`, `reply`, `--outcome` avec `worker_done` seul, « n'envoyez
      jamais d'accusé de réception », 20 réveils par heure ;
    - `workers.md`, `teardown.md`, `delegation.md` : `--item` plutôt qu'une copie, `worker-read` plutôt que le
      terminal, jamais de checkout soi-même ; les verbes de J10b y sont dits « (J10b) » sans être cités en code ;
    - `recovery.md` : `--retry-request`, `request-show`, « le silence ne prouve rien ».
- [ ] **Step 1 : tests rouges** : `bundled_frontmatter_valid` (J8c) ; `every_guide_cites_real_commands` (J8a, les sept
  pages) ; `orchestration_guide_has_consent` (phrases exactes de `index.md` et `coordinator.md`) ;
  `skills_get_orchestration` (`--reference messaging` → texte de `messaging.md`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-cli -- --test-threads=3 bundled_frontmatter
  every_guide orchestration_guide skills_get_orchestration` → FAIL.
- [ ] **Step 3 :** écrire la skill et les guides.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « skill livrée nyris-orchestration, guide et références ».

### Task 11 : bout en bout, budgets, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-cli/tests/e2e.rs` (J8a), `crates/nyris-daemon/tests/orch.rs` (`perf_`),
`THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `j10a_orchestration_end_to_end` (démon réel ; terminaux A et B à faux agents `claude` et `codex` qui appellent
    `$NYRIS_CLI` ; un chat C ; un bureau du test) :
    - A : `run-create`, deux `task-create` avec `--deps` → la seconde `pending`, la première `ready` ;
    - affectation de B insérée en base ; A `send --to dispatch:<id> --type message` → B au repos lit le pointeur
      « … dernier de Claude · terminal … », puis `check` rend message et expéditeur ;
    - B vers un terminal hors exécution → `not_in_run` ; B `ask` → A réveillé ; A `reply` → B réveillé ;
    - B `send --type worker_done --outcome succeeded --dispatch-id <id>` → accepté ; `--type message --outcome
      succeeded` → `invalid_argument` ;
    - A `gate-create --human`, A `gate-resolve` → 3 ; le bureau confirme → résolue ; « Décision requise » émise ;
    - C `send` vers A → « [Nyris] Message de Claude · chat … » ;
    - `workspace ps --json` → deux espaces, `run_id`, `last_said`.
  - Budgets du §6 en `#[ignore]` (`-- --ignored perf_`) : `perf_orch_read_p50` (`check`, `task-list` ≤ 50 ms p50,
    200 appels, démon chaud) ; `perf_wake_latency` (message → pointeur lu ≤ 500 ms) ; `perf_workspace_ps` (100
    espaces, 200 agents → ≤ 300 ms).
- [ ] **Step 1 :** écrire les tests ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test e2e
  -- --test-threads=3 j10a` → PASS (sinon corriger la tâche en cause, pas le test) ; `perf_` une fois à la main,
  chiffres dans le message de commit.
- [ ] **Step 2 :** accessibilité : états dits en mot dans la sortie texte ; notification « Décision requise :
  <question> » ; puce de chat nommée « Message de <agent> » pour le lecteur d'écran.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : « modèle exécution, tâche, affectation, porte ; verbes de
  `orchestration` ; budgets (600 s, 1 800 s, 64 Kio, 32 000, 500, 24 h) ; « le statut ne réveille pas » ; pointeur de
  réveil ; guide `orchestration` traduit ».
- [ ] **Step 4 :** `docs/features.md` (ci-dessous, lignes retrouvées **par leur texte**) ; suite complète : build du
  démon et du pty-host, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  clippy du workspace et Windows, `cargo fmt --all --check` → verts.
- [ ] **Step 5 :** commit « J10a : bout en bout, budgets, notices, features.md ».

**`docs/features.md`** — règle : `[x]` seulement si toute la ligne est servie ; sinon `[~]` et une note « <partie> :
J10x » par reste ; un report hors J10 dit « J11 » ou « J14 ».

| Ligne (texte) | Après J10a | Tâche |
|---|---|---|
| 540 Orchestration Runs… supervised workers | `[~]` (exécutions, tâches ; travailleurs : J10b) | 4 |
| 542 Mailbox messaging… wakes the target agent | `[x]` | 5, 6 |
| 543 Decision gates… approvals | `[~]` (portes ; `approve`/`deny` : J10b, J10c) | 7 |
| 544 Federated workers | note « J11 » | 11 |
| 546 `orca worktree ps` | `[x]` (`nyris workspace ps`) | 9 |
| 547 `agent send\|read\|wait` | note « J8b ; en-tête d'expéditeur : J10a » | 3 |
| 548 Runtime agent senders / principals | `[x]` | 3 |
| 549 `agent-context` | note « J8a » | — |
| 484 `orca orchestration …` | `[~]` (verbes J10a ; travailleurs, `approve`, `deny`, `dispatch` : J10b) | 8 |
| 475 `orca worktree … ps` | `[x]` si J8b a servi le reste, sinon `[~]` et sa note | 9 |
| 427 Bundled Orca skills | `[~]` (`nyris-orchestration` ; `nyris-linear`, `nyris-jira` : J10e) | 10 |
| 146 lignée | note « parent inféré : J10a (`workspace create`), J10b (`new-child`) » | 9 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Affectations ; `worker_done` rangé ; `--note` au travailleur seul ; `ask` vers le coordinateur de l'affectation ; `parent_run_id` | J10b |
| `item_ref` servi (`--item`), ticket encadré, `ticket_branch` | J10b ; J10d |
| Accès complet et adoption par `human_gesture` ; bornes lues dans `orchestration.*` ; `dispatch_transition`, `Life` ; `--on` → `placement_unsupported` | J10b |
| Lignes d'activité (réveils plafonnés, courrier humain, porte `--human`) ; vue `run` ; `run-show --open` relaie | J10c |
| `tasks.lastSource`, `tasks.hiddenSources` par `j10_settings_set` | J10d, J10e |
| `TrackerSourceSet`, `TrackerSourceRemove` par `human_gesture` ; `tracker_sources` sans changement de schéma | J10e |

Règles : aucune migration après `0015` dans J10 ; tout geste humain passe par `human_gesture` ; tout texte envoyé à un
agent au nom d'un autre passe par `with_header`.

## Self-review

**(a) Couverture**

| Section ou exigence | Tâche |
|---|---|
| §3 capacité, protocole additif, sortie CLI, délais | 1, 8 |
| §5.1 adresses ; §5.2 preuve, `OrchCaller`, en-tête, pas de `--from`, `gone` | 5 ; 3, 8 |
| §5.3 exécutions, tâches, cycles, idempotence, `reset`, autorité | 4, 7 |
| §5.4 courrier, portée, groupes, réveil, pointeur, plafond, `--interrupt` | 5, 6 |
| §5.5 portes, `--human` (notification J6c) | 7, 6 |
| §5.8 `workspace ps` ; §5.10 lignée, `no_parent` | 9 |
| §5.9 lignes J10a | 5, 7 |
| §5.19 `nyris-orchestration` ; §5.20 lignes J10a | 10 ; 8, 9 |
| §5.21 et §15.4, toutes les tables | 2 |
| §5.22 J10a, codes ; §10.1 table et règles | 1, 8 ; en-tête, 1 (Step 0) |
| §6 lignes J10a | 11 (`perf_`) |
| §9 tests J10a (`orch_wake_when_idle`, `orch_wake_pointer`, `orch_retry_request`, `orch_scope`, `orch_authority`, `orch_marked_terminal`, `orch_settings_app_only`) | 3–7 |
| §15.1 points 1–3, 8 ; Q5, Q10 ; Q6, Q7 ; Q8 ; Q13 ; Q18 ; Q19 ; Q20 | 3, 9 ; 4 ; 2, 5 ; 5 ; 7 ; 5 ; 3 ; 8 |
| §15.3 points 1, 7, 9 | 3 ; 5 ; 9 |

`orch_chat_worker`, `orch_consent`, `orch_limits`, `orch_exit_escalates`, `orch_restart_recovery` : J10b.

**(b) Types et numéros** : `OrchCaller` côté protocole, `Caller` reste la struct CLI de J8a ; `MessageSender` pour
`AgentSend.sender`, `ChatSend.sender`, `OrchMessage.from` ; `Principal`, `resolve`, `key` (T3) en T4–T9 ;
`task_transition`, `recompute` (T4) en T7 ; `reachable` (T5) en T9 ; `human_gesture` (T7) en T8, J10b, J10e ; tous les
numéros sont dans le bloc.

**(c) Proportion** : onze tâches de taille voisine, un sujet chacune ; T11 : tests et documents seulement.

**(d) Vérifié au plan (par l'implémenteur)** :
- noms de J6b à J9 (Step 0 de la tâche 1) ; import de `agent.proto` par `chat.proto` ;
- touche d'interruption de Claude et de Codex (Échap) par leur aide ;
- formes des transcriptions de Claude et de Codex lues par `last_texts` ;
- `git check-ref-format --branch` à la version minimale de `git` de Nyris ;
- `ConnHandle.peer` trouve le pid d'un chat sous macOS et Linux (sinon : jeton seul, écrit en tête du plan).
