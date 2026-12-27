# J10a — Socle de l'orchestration : exécutions, tâches, courrier, expéditeurs : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)**. **J10a** (ce plan, **11 tâches**) part
de `main` **après la fusion de J6 à J9**. Il est seul dans sa phase : aucun plan parallèle. Il pose pour tout J10 :
- la table des numéros, `orchestration.proto` (sections `// J10a`, `// J10b`, `// J10c`) et la migration `0015` ;
- l'identité de l'appelant (`OrchCaller`), le jeton des chats et l'expéditeur de tout texte reçu par un agent ;
- les exécutions, les tâches en graphe, la table des états, le courrier et son réveil, les portes, l'autorité du
  coordinateur, les reçus d'idempotence, les réglages de J10 ;
- `nyris orchestration` (verbes J10a), `nyris workspace ps`, la lignée inférée, la skill `nyris-orchestration`.

**Remplace** `2026-12-24-j10a-socle-orchestration.md`, qui reste comme historique. Un constructeur ne le suit plus.

**Goal :** à la fin de J10a, un agent crée une exécution et des tâches, écrit à un autre agent de son exécution, et
celui-ci est réveillé au repos par un pointeur qui nomme l'expéditeur. Une porte `--human` ne se résout que par
l'humain. Un travailleur ne peut ni lever sa propre porte ni prendre la main sur l'exécution. `nyris workspace ps`
résume espaces et agents.

**Architecture :**
- **Protocole** :
  - `proto/nyris/v1/orchestration.proto` (neuf), importé par `daemon.proto` ;
  - `agent.proto` : `AgentSend.sender = 9`, messages neufs `MessageSender` et `SenderKind` (section `// J10a`) ;
  - `chat.proto` : `ChatSend.sender = 60` ; `cli.proto` : `AgentMessage.caller = 7`, `AppCommand` 25 `run_show` ;
  - `worktree.proto` : `WorkspaceCreate.no_parent = 23` ;
  - capacité `orchestration.v1` (`CAP_ORCHESTRATION`, `crates/nyris-protocol/src/lib.rs`).
- **Runtime** (pur) : `crates/nyris-runtime/src/orch.rs` — états et transitions, graphe, adresses, en-têtes, pointeur,
  budgets d'Orca ; `skills/nyris-orchestration/SKILL.md`.
- **Démon** : module neuf `crates/nyris-daemon/src/orch/` (`mod.rs`, `caller.rs`, `runs.rs`, `receipts.rs`,
  `mail.rs`, `wait.rs`, `wake.rs`, `gates.rs`, `authority.rs`, `settings.rs`, `ps.rs`), `db/orch.rs`, migration
  `0015_orchestration.sql`. Touche `server.rs`, `db.rs`, `peer.rs` (J8a), `confirm.rs` (J8a), `assist/send.rs` (J6e),
  `agents/message.rs` (J8b), `chat/` (J7a), `terminals/mod.rs`, `projects/{create.rs,naming.rs}`.
- **CLI** : `crates/nyris-cli/src/orchestration.rs` (neuf), `workspace.rs` (J8b : `ps`, `--no-parent`), `output.rs`
  (codes), guides `crates/nyris-cli/guides/nyris-orchestration/`.
- **App** : `notify.rs` (J6c, courrier et décisions pour l'humain) et la puce d'expéditeur du chat (J7a).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14, rusqlite 0.44, clap 4, gpui `=0.3.0`, gpui-kit 1.0.0, `sha2`,
`subtle`, `getrandom`, `uuid`, `serde_json`. **Aucun crate neuf** (`keyring`, `keyring-core`, `zeroize` : J10e).

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md`. Sections utilisées : §1 ; §2
objectifs 1, 2, 7 et anti-objectifs ; §3 ; §4 « réveiller un agent », « chats travailleurs » ; §5.1 à §5.5 ; §5.8 ;
§5.9 (lignes J10a) ; §5.10 ; §5.19 (`nyris-orchestration`) ; §5.20 (lignes J10a) ; §5.21 ; §5.22 (J10a, codes) ;
§5.25 ; §6 (lignes J10a) ; §8 identité ; §9 ; §10, §10.1 ; §11 ; **§15 (prime)** : 15.1 points 1–3 et 8, Q1, Q2, Q5–Q8,
Q10, Q13, Q18–Q20, 15.3 points 1 et 9, 15.4.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` (clone hors dépôt) :
- `src/cli/specs/{orchestration,orchestration-send-spec,orchestration-send-flags,orchestration-gate-specs}.ts` ;
- `src/cli/skills/guides/orchestration.md`, `src/cli/skills/guides/orchestration/` ;
- `src/shared/orchestration/{orchestration-timing-budgets,orchestration-retry-request-id,
  orchestration-mutation-request}.ts` ;
- `src/shared/orchestration/mailbox/{agent-status-rule,agent-sender-resolution,orchestration-party-identity,
  orchestration-ask-timeout,orchestration-message-wait-timeout}.ts` ;
- `src/main/runtime/orchestration/mailbox/{delivery-hold,notifications,senders}/` (pointeur, retenue des réveils).

Chaque fichier qui reprend une forme le dit dans son en-tête ; notices en tâche 11.

**Écarts avec la spec :**
1. Ruling: `MessageSender` et `SenderKind` vivent dans `agent.proto` (section `// J10a`), pas dans
   `orchestration.proto` — `AgentSend` et `ChatSend` les portent, et `orchestration.proto` importera `agent.proto` en
   J10b (`AgentStatus`, `BlockKind`) : l'inverse ferait un cycle d'imports — coût si faux : un message à déplacer,
   sans changer un seul numéro de champ.
2. Ruling: un chat est prouvé par son jeton **et**, sous Unix, par la présence de son processus (pid et départ) parmi
   les ancêtres du pair ; sous Windows, par le jeton seul — la spec (§15 Q1) dit « jeton = preuve d'un chat » ;
   l'ascendance coûte une lecture déjà faite par J8a et ferme un jeton copié hors du chat — coût si faux : un outil
   qui se détache du chat (double fork) appelle `external`.
3. Ruling: `run-show --open` ne relaie rien en J10a : la CLI sort avec 1 et « La vue Exécution arrive avec J10c » ;
   `AppCommand.run_show` est défini pour que J10c n'ait rien à numéroter (§15 Q20) — coût si faux : aucun.
4. Ruling: `j10_settings_set` (259) avec `key` vide est une lecture, permise à tout client, et rend dans
   `OrchReceipt.settings_json` toutes les clés de J10 ; une écriture exige une connexion `Desktop` effective, sinon
   `confirmation_required` (sortie 3, « réglage modifiable depuis l'app seulement ») — 259 est le seul numéro réservé
   aux réglages, et aucun code neuf n'est au §5.22 — coût si faux : une requête de lecture à ajouter dans `125–129`.
5. Ruling: `projects/naming.rs::ticket_branch` (§5.6, nom de branche tiré d'un ticket) est posé ici — J10b
   (`--item`) et J10d (« Démarrer un espace ») tournent en parallèle et en ont besoin tous deux — coût si faux : une
   fonction de 30 lignes livrée un plan plus tôt.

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
| `CleanupPolicy`, `WorkspaceUpdate`, `ProjectSettings` | — | — | — | — | — | inchangés (J10 : 9–18, 26–35, 22–31) |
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
114 `workspace_ps_result` ; J10b 115 `worker`, 116 `workers`, 117 `worker_output` ; J10c 118 `activity` ; J10d 119
`task_items`, 120 `task_item`, 121 `projects_v2` ; J10e 122 `tracker_sources`, 123 `tracker_result`, 124
`tracker_media`.

**Règles de la table** :
- fixe : aucun plan n'en sort ; une case vide n'ajoute rien ;
- le Step 0 de la tâche 1 de chaque plan vérifie que ses numéros sont libres ; un plan qui manque de place s'arrête et
  le signale, il ne déborde jamais sur le bloc d'un autre ;
- `orchestration.proto` : chaque plan écrit ses messages dans sa section (`// J10a`, `// J10b`, `// J10c`) ; un plan
  qui ajoute un champ à un message d'un plan antérieur prend le premier numéro libre de ce message ;
  `tasks.proto` : sections `// J10d`, `// J10e` ;
- verbes à variante (§10.1) : fin de vie, permission et préambule passent chacun par une seule requête (J10b) ;
- à la fusion de deux plans parallèles, **le second fusionné garde les lignes des deux** dans : les blocs de
  `orchestration.proto` et `tasks.proto`, les sous-commandes de `crates/nyris-cli/src/main.rs`, le rail et
  `commands.rs`, les bras de `server.rs::dispatch` et de `mutates`, `CAPABILITIES`.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 5 → 6 → 7 ∥ voie C : 8 → 9 → 10) → 11.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{orchestration,daemon,agent,chat,worktree,cli}.proto`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, `migrations/0015_orchestration.sql`, `tests/db.rs` |
| 2 | **D** (démon) | 3–7 | `nyris-runtime/src/{orch.rs,lib.rs}`, `nyris-daemon/src/{orch/{mod,caller,runs,receipts,mail,wait,wake,gates,authority,settings}.rs,db/orch.rs,peer.rs,confirm.rs,assist/send.rs,agents/message.rs,chat/*,terminals/mod.rs,server.rs,lib.rs}`, `nyris-app/src/{notify.rs,chat/*}`, `tests/orch.rs` |
| 2 | **C** (CLI) | 8–10 | `nyris-cli/src/{orchestration.rs,workspace.rs,main.rs,output.rs}`, `nyris-cli/guides/nyris-orchestration/`, `nyris-runtime/{src/bundled_skills.rs,skills/nyris-orchestration/}`, `nyris-cli/tests/*`, `nyris-daemon/src/{orch/ps.rs,projects/{create,naming}.rs}` (T9) |
| 3 | seule | 11 | `nyris-cli/tests/e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- La voie C se teste sur faux démon tant que D n'est pas fusionnée ; T9 touche le démon (`ps.rs`, lignée) et le bras
  233 de `server.rs`.
- **Fichiers partagés entre voies** : `server.rs` (bras de `dispatch`) et `crates/nyris-runtime/src/lib.rs` (`mod`).
  Le second fusionné garde les lignes des deux.
- Deux agents lourds au plus ; en série, l'ordre 1 à 11 vaut tel quel.

## Global Constraints

**Protocole et données**
- « Protocole additif. Deux fichiers neufs, importés par `daemon.proto` » ; « Sans capacité, l'app masque la page et
  la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> ») » ; « `ClientCaps::forwards` ne pousse
  chaque événement neuf qu'aux clients qui ont déclaré sa capacité » (§3).
- « migration `0015`, une seule pour tout le jalon » ; « Les écritures passent par la `WriteGate` (`mutates`) »
  (§5.22) ; « **Aucun secret en base** » (§5.21).
- Attentes longues : « `check --wait` et `ask --wait` sont des lectures hors `mutates`, avec un délai fixé par le
  client et `select!` sur la fermeture de la `WriteGate` ; le marquage « traité » se fait dans une écriture courte
  après le réveil » (§15 Q8).
- Codes de J10a : `run_not_found`, `task_not_found`, `task_cycle`, `task_not_ready`, `not_dispatch_owner`,
  `not_in_run`, `not_run_coordinator`, `caller_unknown`, `group_needs_run`, `mail_too_large`, `gate_human_only`.
  Réutilisés : `bad_agent_token`, `not_an_agent_terminal` (J6a), `confirmation_required`, `term_send_refused`,
  `wait_timeout` (J8), `invalid_argument`.

**Identité et consentement**
- « le démon décide qui appelle ; la parole du client ne compte jamais » (J8a, §15.1 point 1).
- « `human` = déclaré **et** `caller_human_possible` ; question dans le terminal seulement avec
  `caller_tty_trusted` » (§15 Q1) ; « geste humain dans la CLI : toujours `HumanConfirm` de J8a (empreinte de la
  requête exacte, modale de l'app) » (Q2) ; « genre effectif `Desktop` de J8a » = l'app (Q19).
- « Pas de `--from` » ; « Le démon ne lit ni `--yes` ni empreinte dans un corps de message » (§5.2).
- « Empreinte SHA-256 comparée en temps constant. Jetons de 128 bits tirés par `getrandom` » (§8).

**Sortie de la CLI** : « Objets JSON nus, sans l'enveloppe `{ok, result}` d'Orca, et champs seulement ajoutés.
Erreurs sur stderr. Codes : 0, 1, 2, 3 (confirmation ou geste humain requis), 124 (délai d'une attente) » ; requête
courte 5 s ; `--timeout` 600 s par défaut, 1 800 s au plus, puis 124 (§3).

**Sécurité** : jamais de secret ni de jeton dans un journal, la base, le dépôt, `argv` ou l'environnement d'un enfant
hors `NYRIS_AGENT_TOKEN` de son propre terminal ou chat ; le démon journalise identifiants et codes, « jamais le corps
d'un message, une consigne, un texte de ticket ni un jeton » (§8).

**Interface** : Atelier, graphite `#0e0f11`, barre latérale `#121316` ; un seul accent ambre `#e0a458`, réservé au
focus, au non-lu, à un setup en cours et à la ligne de dépôt ; jamais `agent_working` (§15.1 point 5) ; textes en
français ; toute taille par `zoom::scaled` ; clavier d'abord.

**Machine et tests**
- Processus longs sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; deux agents lourds au plus.
- Avant un test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ; tests au démon réel avec
  `NYRIS_REQUIRE_DAEMON_TESTS=1` ; attente d'un état réel, **aucun `sleep` fixe** ; délais par horloge simulée
  (`tokio::time::pause` ou horloge passée en argument).
- Portes de chaque tâche : `cargo fmt --all --check` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets --
  -D warnings` ; quand le démon change : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target
  x86_64-pc-windows-msvc --all-targets -- -D warnings` (faux compilateur C de J9a).
- Les tests de la CLI retirent `CLAUDECODE`, `CODEX_SANDBOX*`, `NYRIS_TERMINAL_ID`, `NYRIS_WORKSPACE_ID`,
  `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`, `NO_COLOR` de l'environnement du binaire testé.
- Aucun implémenteur ne lance `nyris-app` ; aucune commande réseau réelle ; aucun processus laissé derrière soi.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.
- Aucun code GPL lu ; Orca seulement dans son clone MIT.

## Review Focus

1. **Un agent qui se fait passer pour un autre ou pour l'humain** : jeton du terminal B présenté depuis A, jeton d'un
   chat présenté hors du chat, `human` déclaré dans un terminal marqué, `NYRIS_AGENT_TOKEN` retiré
   (`env -u`) → jamais `Human`. → tâche 3 (`caller_rules`, `forged_caller_refused`,
   `orch_human_without_token_refused`, `orch_marked_terminal`).
2. **Un travailleur qui se donne raison** : `gate-resolve` de la porte qui bloque sa tâche, `run-use` de son exécution,
   `task-update --status completed`, `reset --all --yes`, `completed → failed` par un agent → refusés. → tâche 7
   (`orch_authority`, `human_gate_by_agent`, `completed_is_human_only`).
3. **Le réveil qui colle dans l'invite de l'humain, se double ou se perd** : frappe dans les 3 s, autre envoi en
   attente, attente de J6e expirée, redémarrage avec du non-lu → différé ou réarmé, jamais doublé. → tâche 6
   (`orch_wake_pointer`, `orch_wake_when_idle`).
4. **Deux agents qui se remercient sans fin** : 21ᵉ message d'une même paire dans l'heure → gardé sans réveil. →
   tâche 6 (`wake_cap_per_pair`).
5. **Une relance qui double l'effet, une attente qui bloque l'arrêt** : même `--retry-request` deux fois → un seul
   effet ; reçu `pending` au redémarrage → `outcome_unknown` ; `check --wait` en cours pendant l'arrêt → rendu sans
   tenir la `WriteGate`. → tâches 4 et 5 (`orch_retry_request`, `receipt_pending_after_restart`,
   `wait_releases_on_shutdown`).
6. **Courrier de groupe marqué pour tous par un seul lecteur** : `@all` vers trois affectations, une lit → les deux
   autres gardent leur non-lu. → tâche 5 (`group_delivery_per_mailbox`).

---

### Task 1 : protocole — `orchestration.proto` (J10a), champs partagés, capacité, client (seule)

**Files :**
- Create : `proto/nyris/v1/orchestration.proto`.
- Modify : `proto/nyris/v1/{daemon.proto,agent.proto,chat.proto,worktree.proto,cli.proto}`,
  `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
  `crates/nyris-daemon/src/server.rs`.
- Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes : `Error` (`worktree.proto`), `require` du client, `ClientCaps::{from_hello, forwards}`, `CAPABILITIES`,
  `dispatch`, `mutates` (`server.rs`).
- Produces :
  - `agent.proto`, section `// J10a` : `enum SenderKind { SENDER_KIND_UNSPECIFIED = 0; SENDER_HUMAN = 1;
    SENDER_AGENT = 2; SENDER_PROCESS = 3; SENDER_EXTERNAL = 4; SENDER_NYRIS = 5; }` ; `MessageSender { SenderKind
    kind = 1; string agent = 2; string terminal_id = 3; string chat_id = 4; string label = 5; string
    workspace_name = 6; bool gone = 7; }` (`label` : titre de l'onglet, sinon 6 premiers signes de l'id) ;
    `AgentSend.sender = 9` (`MessageSender`).
  - `chat.proto` : `ChatSend.sender = 60` ; `worktree.proto` : `WorkspaceCreate.no_parent = 23` (`bool`).
  - `cli.proto` : `AgentMessage.caller = 7` (`OrchCaller`) ; `AppCommand` gagne `RunShow run_show = 25`
    (`RunShow { string run_id = 1; }`).
  - `orchestration.proto` (`package nyris.v1` ; en-tête : capacités des trois sections, crédit Orca, règle des
    sections), section `// J10a` :
    - `OrchCaller { string terminal_id = 1; string chat_id = 2; string token = 3; bool human = 4; }` ;
    - `enum OrchTaskStatus { ORCH_TASK_STATUS_UNSPECIFIED = 0; ORCH_PENDING = 1; ORCH_READY = 2; ORCH_DISPATCHED = 3;
      ORCH_COMPLETED = 4; ORCH_FAILED = 5; ORCH_BLOCKED = 6; }` ;
    - `OrchRun { string id = 1; string objective = 2; MessageSender coordinator = 3; string workspace_id = 4; int64
      created_at = 5; int64 closed_at = 6; uint32 open_tasks = 7; string parent_run_id = 8; }` ;
    - `OrchTask { string id = 1; string run_id = 2; string title = 3; string spec = 4; repeated string deps = 5;
      string parent_id = 6; OrchTaskStatus status = 7; string result = 8; string note = 9; int64 note_at = 10;
      int64 created_at = 11; int64 updated_at = 12; string item_ref = 13; }` ;
    - `OrchMessage { string id = 1; string run_id = 2; MessageSender from = 3; string to = 4; string type = 5; string
      subject = 6; string body = 7; string thread_id = 8; string task_id = 9; string dispatch_id = 10; int64
      created_at = 11; int64 handled_at = 12; repeated string files_modified = 13; string report_path = 14; string
      outcome = 15; }` (`handled_at` : celui de la boîte du lecteur, tiré de `orch_deliveries`) ;
    - `OrchGate { string id = 1; string task_id = 2; string run_id = 3; string question = 4; repeated string options
      = 5; bool human_only = 6; string status = 7; string resolution = 8; MessageSender resolved_by = 9; int64
      created_at = 10; int64 resolved_at = 11; string dispatch_id = 12; }` ;
    - requêtes, chacune `OrchCaller caller = 1;`, et `string request_id = 2;` si elle change l'état :
      `OrchRunCreate { …; string objective = 3; }` ; `OrchRunUse { …; string run_id = 3; }` ;
      `OrchRunList { caller = 1; bool current_only = 2; bool include_closed = 3; }` ;
      `OrchRunGet { caller = 1; string run_id = 2; }` ;
      `OrchTaskCreate { …; string run_id = 3; string title = 4; string spec = 5; repeated string deps = 6; string
      parent_id = 7; string item_ref = 8; }` ;
      `OrchTaskList { caller = 1; string run_id = 2; repeated OrchTaskStatus statuses = 3; bool ready = 4; }` ;
      `OrchTaskUpdate { …; string task_id = 3; OrchTaskStatus status = 4; optional string result = 5; optional
      string note = 6; }` ;
      `OrchSend { …; string to = 3; string type = 4; string subject = 5; string body = 6; string thread_id = 7;
      string task_id = 8; string dispatch_id = 9; repeated string files_modified = 10; string report_path = 11;
      bool interrupt = 12; string outcome = 13; }` ;
      `OrchCheck { caller = 1; bool peek = 2; bool all = 3; uint32 wait_ms = 4; string thread_id = 5; }` ;
      `OrchReply { …; string message_id = 3; string body = 4; }` ;
      `OrchInbox { caller = 1; string run_id = 2; string terminal_id = 3; uint32 limit = 4; bool full = 5; }` ;
      `OrchAsk { …; string question = 3; repeated string options = 4; string task_id = 5; string dispatch_id = 6; }` ;
      `OrchGateCreate { …; string task_id = 3; string question = 4; repeated string options = 5; bool human_only =
      6; }` ; `OrchGateResolve { …; string gate_id = 3; string resolution = 4; }` ;
      `OrchGateList { caller = 1; string task_id = 2; string status = 3; string run_id = 4; }` ;
      `OrchRequestGet { caller = 1; string request_id = 2; }` ;
      `OrchReset { …; ResetScope scope = 3; string run_id = 4; }` (`enum ResetScope { RESET_SCOPE_MINE = 0;
      RESET_SCOPE_TASKS = 1; RESET_SCOPE_MESSAGES = 2; RESET_SCOPE_ALL = 3; }`) ;
      `WorkspacePs { caller = 1; int64 since_ms = 2; uint32 limit = 3; bool agent_wait = 4; }` ;
      `J10SettingsSet { string key = 1; string value_json = 2; }` ;
    - réponses : `enum ReceiptState { RECEIPT_STATE_UNSPECIFIED = 0; RECEIPT_COMPLETED = 1; RECEIPT_PENDING = 2;
      RECEIPT_OUTCOME_UNKNOWN = 3; RECEIPT_ABSENT = 4; }` ; `OrchReceipt { string request_id = 1; ReceiptState state
      = 2; string run_id = 3; string task_id = 4; string message_id = 5; string gate_id = 6; string dispatch_id = 7;
      repeated string next = 8; bool woke = 9; bool interrupted = 10; string command = 11; string thread_id = 12;
      string settings_json = 13; }` ; `OrchRuns { repeated OrchRun runs = 1; string current_run_id = 2; }` ;
      `OrchTasks { repeated OrchTask tasks = 1; }` ; `OrchMessages { repeated OrchMessage messages = 1; }` ;
      `OrchGates { repeated OrchGate gates = 1; }` ; `PsAgent { string terminal_id = 1; string chat_id = 2; string
      agent = 3; string state = 4; string last_asked = 5; string last_said = 6; string waiting = 7; bool
      texts_hidden = 8; }` ; `PsWorkspace { string workspace_id = 1; string name = 2; string project_name = 3; string
      linked_review = 4; string linked_issue = 5; string run_id = 6; string task_id = 7; int64 last_active_at = 8;
      repeated PsAgent agents = 9; }` ; `WorkspacePsResult { repeated PsWorkspace workspaces = 1; }` ;
    - événement : `OrchChanged { repeated string run_ids = 1; repeated string mailboxes = 2; uint32 human_unread = 3;
      MessageSender latest_from = 4; string latest_subject = 5; string human_gate_id = 6; string human_gate_question
      = 7; }`.
  - `daemon.proto` : `import "nyris/v1/orchestration.proto";` ; oneofs aux numéros de la table.
  - `nyris-protocol/src/lib.rs` : `pub const CAP_ORCHESTRATION: &str = "orchestration.v1";`.
  - `client.rs` : une méthode par requête, nom en snake_case (`orch_run_create(&self, r: v1::OrchRunCreate) ->
    Result<v1::OrchReceipt, ClientError>` … `workspace_ps(…) -> Result<v1::WorkspacePsResult, _>`,
    `j10_settings_set(…) -> Result<v1::OrchReceipt, _>`), chacune `require(CAP_ORCHESTRATION)` ; `orch_check` règle
    son délai de requête à `wait_ms + 5 s`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_ORCHESTRATION` ; `mutates()` vrai pour les requêtes à `request_id`, pour
    `J10SettingsSet` à clé non vide ; faux pour `OrchCheck` (même sans `peek`, §15 Q8), `OrchInbox`, listes, `get`,
    `WorkspacePs` ; bras J10a qui rendent `unsupported` (« not yet ») jusqu'aux tâches 3 à 9 ; `ClientCaps::forwards`
    ne pousse `OrchChanged` qu'aux clients `orchestration.v1`.
- [ ] **Step 0 : numéros libres et noms amont.**
  - `grep -n` de chaque numéro J10a dans `daemon.proto` (216–233, 259 ; 109–114 ; 35), `agent.proto` (`AgentSend` 9),
    `chat.proto` (`ChatSend` 60), `cli.proto` (`AgentMessage` 7, `AppCommand` 25), `worktree.proto`
    (`WorkspaceCreate` 23) → aucun pris ; `migrations/0015*` absent, `0012`–`0014` présents. Sinon : s'arrêter et
    le signaler (la table est fixe).
  - Noms des plans amont, vérifiés après fusion (un nom changé s'écrit en tête de ce plan, puis se suit) :
    - J6a : `agents/token.rs::{new_token, hash, check, terminal_env, scrub_nyris_env}`, `agent_sessions.permission_mode`,
      `transcript_path` ;
    - J6c : `nyris-app/src/notify.rs::{Change, Prefs, reveal_space}` ;
    - J6e : `assist/send.rs::Sender::send`, `AgentSend` 1–8, `AgentSendState`, `AgentSendChanged`,
      `TerminalInfo.pending_send` ;
    - J7a : `chat/process.rs::{SpawnSpec.extra_env, Supervised::{pid, started_at}}`, `ChatSend` (blocs ≤ 59),
      `ChatInterrupt`, `SendMode::{NOW, QUEUE}`, table `chats` ; `chat.proto` importe-t-il déjà `agent.proto` ;
    - J8a : `peer.rs::PeerIdentity`, `ConnHandle.peer`, `HelloAck.{caller_terminal_id, caller_human_possible,
      caller_tty_trusted}`, `confirm.rs::{Confirmations, action_digest, describe}`, `HumanConfirm` (151),
      `terminals/guard.rs::{human_possible, input_refused}`, `Terminals::is_marked`, CLI `consent.rs`, `output.rs`
      (`need_cap`, `exit_for`, `french`, `within`), `relay.rs`, `guide.rs` (`GUIDES`, `cited_commands`) ;
    - J8b : `AgentMessage` (154, champs 1–6), `agents/message.rs::{deliver, is_full_access}`,
      `review.rs::wrap_untrusted_as`, CLI `workspace.rs` (`create`), `TimeoutArg` ;
    - J8c : `bundled_skills.rs::BUNDLED` ; J9 : rien de requis.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `orch_messages_roundtrip` (`OrchSend` à deux `files_modified` et `OrchCaller { terminal_id:
    "t1", token: "x", human: false }` ; `OrchReceipt` à `next` de deux lignes ; `WorkspacePsResult` à deux agents →
    décodés à l'identique) ; `agent_send_without_sender_reads` (un `AgentSend` de J6e encodé → `sender == None`) ;
    `chat_send_sender_is_60` (descripteur : `ChatSend.sender` a le numéro 60).
  - `client.rs` : `orch_methods_need_cap` (faux démon sans la capacité → `unsupported`, aucune trame envoyée) ;
    `check_wait_extends_request_timeout` (`wait_ms` 10 000 → délai de requête 15 s).
  - `server.rs` : `hello_ack_announces_orchestration` ; `orch_mutates_table` (`OrchSend`, `OrchReset`,
    `J10SettingsSet { key: "orchestration.maxDepth" }` → vrai ; `OrchCheck` sans `peek`, `OrchInbox`,
    `WorkspacePs`, `J10SettingsSet { key: "" }` → faux) ; `orch_changed_forwarded_by_cap` (client sans la capacité →
    aucun `OrchChanged`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  orch_ agent_send_without chat_send_sender check_wait_extends hello_ack_announces` → FAIL.
- [ ] **Step 3 :** écrire le proto, la constante, les méthodes et les bras.
- [ ] **Step 4 :** même commande → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : orchestration.proto (J10a), champs partagés, table des numéros de J10 ».

### Task 2 : migration `0015_orchestration.sql`, toutes les tables de J10 (seule)

**Files :** Create `crates/nyris-daemon/migrations/0015_orchestration.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(15, include_str!("../migrations/0015_orchestration.sql"))`) ; Test :
`crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `chats` (J7a), `workspaces` (`0006`), `terminals` (`0002`), `PRAGMA foreign_keys = ON`.
- Produces (spec §5.21 corrigé par §15.4 ; dates en ms Unix ; préfixes `run_`, `task_`, `d-`, `msg_`, `gate_`,
  `card_`, `act_`, `src_`) :
  - `orch_runs (id TEXT PRIMARY KEY, objective TEXT NOT NULL, coordinator_kind TEXT NOT NULL CHECK
    (coordinator_kind IN ('human','agent','process','external')), coordinator_id TEXT NOT NULL, parent_run_id TEXT
    REFERENCES orch_runs(id) ON DELETE SET NULL, workspace_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL, closed_at INTEGER)` (`coordinator_id` : `terminal:<id>`, `chat:<id>`, `human`) ;
  - `orch_tasks (id, run_id → orch_runs CASCADE, title, spec, item_ref, deps TEXT NOT NULL DEFAULT '[]', parent_id →
    orch_tasks SET NULL, status TEXT NOT NULL, result, note, note_at, created_by TEXT NOT NULL, created_at,
    updated_at)` + index `(run_id, status)` ;
  - `orch_dispatches (id, task_id → orch_tasks CASCADE, run_id → orch_runs CASCADE, retry_of, chain_failures
    INTEGER NOT NULL DEFAULT 0, target_kind CHECK IN ('terminal','chat'), target_id NOT NULL, workspace_id, agent NOT
    NULL, model, effort, permission NOT NULL, surface TEXT NOT NULL CHECK (surface IN ('terminal','chat')), preamble
    TEXT NOT NULL DEFAULT '', depth INTEGER NOT NULL, keep_open INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL
    CHECK (state IN ('starting','ready','running','settled','released','outcome_unknown')), stop_reason, outcome
    CHECK (outcome IS NULL OR outcome IN ('succeeded','failed','exited','lost','abandoned','circuit_broken')),
    report, report_path, files_modified, auto_release_at, released_at, last_heard_at INTEGER NOT NULL, started_at
    INTEGER NOT NULL, settled_at)` + index `(run_id, state)`, `(target_kind, target_id)` ;
  - `orch_messages (id, run_id → orch_runs CASCADE, from_kind NOT NULL, from_id NOT NULL, from_label NOT NULL,
    to_address NOT NULL, type NOT NULL, subject NOT NULL, body NOT NULL, thread_id, task_id, dispatch_id,
    files_modified, report_path, outcome, created_at NOT NULL)` — **sans `handled_at`** ;
  - `orch_deliveries (message_id TEXT NOT NULL REFERENCES orch_messages(id) ON DELETE CASCADE, mailbox TEXT NOT NULL,
    handled_at INTEGER, PRIMARY KEY (message_id, mailbox))` + index `(mailbox, handled_at)` ;
  - `orch_current (caller_key TEXT PRIMARY KEY, run_id TEXT NOT NULL REFERENCES orch_runs(id) ON DELETE CASCADE)` ;
  - `orch_gates (id, task_id → orch_tasks CASCADE, run_id → orch_runs CASCADE, dispatch_id, question NOT NULL, options
    DEFAULT '[]', human_only INTEGER NOT NULL, status CHECK IN ('open','resolved'), resolution, resolved_by,
    created_at, resolved_at)` ;
  - `orch_human_cards (id, kind CHECK IN ('approve','gate','full_access','trust'), dispatch_id, gate_id, prompt_ref,
    summary NOT NULL, reason, state CHECK IN ('open','allowed','denied','expired'), created_at, answered_at)` ;
  - `orch_requests (request_id TEXT PRIMARY KEY, caller TEXT NOT NULL, command TEXT NOT NULL, state TEXT NOT NULL
    CHECK (state IN ('pending','completed','outcome_unknown')), result TEXT, created_at INTEGER NOT NULL)` ;
  - `activity_events (id, kind NOT NULL, workspace_id, terminal_id, chat_id, run_id, dispatch_id, title NOT NULL,
    needs_human INTEGER NOT NULL DEFAULT 0, created_at NOT NULL, read_at, cleared_at)` + index `(created_at)` ;
  - `tracker_sources (id, kind CHECK IN ('linear','jira_cloud','jira_dc'), label NOT NULL, base_url, email, cloud_id,
    secret TEXT NOT NULL CHECK (secret IN ('keychain','file')), link_key TEXT NOT NULL, account_label, hidden INTEGER
    NOT NULL DEFAULT 0, status_sync TEXT NOT NULL DEFAULT '{}', created_at NOT NULL)` — **aucune colonne de jeton ni
    `token_env`** ;
  - `ALTER TABLE chats ADD COLUMN agent_token_hash BLOB` ; `ALTER TABLE workspaces ADD COLUMN created_by_dispatch
    TEXT` ; `ALTER TABLE terminals ADD COLUMN team_id TEXT`.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) :
  - `migration_j10_tables` : `PRAGMA table_info` de chaque table → colonnes exactement celles ci-dessus, dans
    l'ordre ; `orch_messages` sans `handled_at` ; `tracker_sources` sans `token_env`.
  - `migration_from_j9_upgrades` : base à la version 14 avec un chat, un espace, un terminal → ouverte → version 15,
    lignes intactes, `agent_token_hash`, `created_by_dispatch`, `team_id` à NULL.
  - `run_delete_cascades` : exécution supprimée → tâches, affectations, messages, livraisons, portes, `orch_current`
    partis.
  - `tracker_secret_checked` : `secret = 'env'` → refusé ; `'keychain'` et `'file'` → acceptés.
  - `dispatch_state_checked` : `state = 'done'` → refusé ; `outcome = 'cancelled'` → refusé.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3 migration_ run_delete
  tracker_secret dispatch_state` → FAIL.
- [ ] **Step 3 :** écrire la migration, l'enregistrer.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « démon : migration 0015, toutes les tables de J10 ».

### Task 3 : identité — `OrchCaller`, jeton des chats, expéditeur sur `AgentSend`, `ChatSend` et `agent send` (voie D)

**Files :**
- Create : `crates/nyris-runtime/src/orch.rs` (partie « expéditeur »), `crates/nyris-daemon/src/orch/{mod.rs,
  caller.rs}`.
- Modify : `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{peer.rs,assist/send.rs,agents/message.rs,
  chat/mod.rs,chat/process.rs,db.rs,server.rs,lib.rs}`, `crates/nyris-app/src/chat/` (puce d'expéditeur).
- Test : `#[cfg(test)]` de `orch.rs`, `caller.rs` ; `crates/nyris-daemon/tests/{orch.rs,chat.rs,agent_message.rs}`.

**Interfaces :**
- Consumes : `ConnHandle.{kind, peer}`, `PeerIdentity`, `proc::ancestry`, `guard::human_possible`,
  `Terminals::is_marked` (J8a) ; `token::{new_token, hash, check}` (J6a) ; `SpawnSpec.extra_env`,
  `Supervised::{pid, started_at}` (J7a) ; `Sender::send` (J6e) ; `message::{deliver, is_full_access}`,
  `wrap_untrusted_as` (J8b).
- Produces :
  - runtime `orch.rs` : `pub fn sender_header(s: &v1::MessageSender) -> Option<String>` (pur) : agent →
    « [Nyris] Message de <Agent> · <terminal|chat> <label> · espace <nom> » ; process → « [Nyris] Message d'un
    processus · terminal <label> » ; external → « [Nyris] Message d'un processus externe » ; nyris → « [Nyris]
    Message de Nyris » ; human → `None`. `<Agent>` = nom d'affichage du catalogue (`Claude`, `Codex`…).
    `pub fn with_header(s: &v1::MessageSender, text: &str) -> String` (inchangé pour l'humain).
  - `db.rs` : `Db::chat_set_token_hash(&self, chat_id: &str, hash: &[u8; 32])`,
    `Db::chat_token_hash(&self, chat_id: &str) -> rusqlite::Result<Option<[u8; 32]>>`.
  - chats : chaque lancement de processus de chat pose `NYRIS_CHAT_ID=<id>` et `NYRIS_AGENT_TOKEN=<32 hex>` (128
    bits, `getrandom`, neuf à chaque processus) dans `extra_env` ; empreinte SHA-256 rangée ;
    `Chats::hosted(&self) -> HashMap<String, (u32, Option<i64>)>` (chat → pid et départ). Les autres `NYRIS_*`
    restent retirées (seule exception de plus à J7 §5.2, §4).
  - `peer.rs` : `PeerIdentity` gagne `chat_id: Option<String>` (premier ancêtre qui est le processus d'un chat, pid et
    départ égaux ; Unix seulement).
  - `orch/caller.rs` :
    - `pub(crate) enum Target { Terminal(String), Chat(String) }` ;
    - `pub(crate) enum Principal { Human, Agent { target: Target, agent: String }, Process { terminal: String },
      External, Nyris }` ;
    - `pub(crate) fn resolve(state: &State, conn: &ConnHandle, c: &v1::OrchCaller) -> Result<Principal, v1::Error>`,
      dans cet ordre :
      1. genre effectif `Desktop` → `Human` ;
      2. `c.human` et `caller_human_possible` (faux dans un terminal marqué ou un chat, quel que soit le jeton) →
         `Human` ;
      3. terminal du pair connu : `c.terminal_id` non vide et différent, ou `c.chat_id` non vide →
         `bad_agent_token` ; jeton vide → `External` ; `token::check` faux → `bad_agent_token` ; agent vu par J6 ou
         `peer.agent_ancestor` → `Agent`, sinon `Process` ;
      4. chat : `c.chat_id` non vide, empreinte de `chats.agent_token_hash` égale (`subtle`), et sous Unix
         `peer.chat_id == c.chat_id` → `Agent { Chat }` ; sinon `bad_agent_token` ;
      5. ni terminal ni chat : jeton présent → `bad_agent_token` ; sinon `External`.
    - `pub(crate) fn sender_of(state: &State, p: &Principal) -> v1::MessageSender` (libellé, espace, `gone` si fermé) ;
    - `pub(crate) fn key(p: &Principal) -> String` (`human`, `terminal:<id>`, `chat:<id>`, `external`, `nyris`).
  - `assist/send.rs` : `AgentSend.sender` venu d'un client est **effacé** à l'entrée du bras ; posé par le démon,
    `compose` met `with_header` en tête du texte collé, l'encadré non fiable sous l'en-tête.
  - `agents/message.rs` : `deliver` résout `AgentMessage.caller` par `resolve`, construit lui-même l'`AgentSend` ou le
    `ChatSend` avec `sender` (§15.1 point 2) ; **aucun `not_in_run`** (§5.4 : `agent send` reste hors graphe) ;
    encadré de J8b inchangé.
  - chat : `ChatSend.sender` posé → texte envoyé = `with_header(…)`. App : une ligne d'en-tête `[Nyris] Message …`
    en tête d'un message utilisateur se rend en puce d'expéditeur (icône d'agent et texte, tons neutres).
    Ruling: la puce est tirée du texte, sans champ d'historique — aucun numéro de J7 n'est réservé pour cela — coût
    si faux : un humain qui tape un faux en-tête voit une puce ; le texte envoyé à l'agent est le même.
- [ ] **Step 1 : tests rouges** :
  - runtime : `sender_header_texts` (golden des cinq sortes, textes exacts ci-dessus).
  - `caller.rs` : `caller_rules` (table : `Desktop` → `Human` ; humain déclaré et possible → `Human` ; humain déclaré
    dans un terminal marqué → pas `Human` ; depuis un chat → pas `Human` ; jeton juste, agent vu → `Agent` ; sans agent
    → `Process` ; sans jeton → `External` ; jeton faux → `bad_agent_token` ; `terminal_id` ≠ ascendance →
    `bad_agent_token`).
  - `tests/orch.rs` (démon réel) :
    - `forged_caller_refused` : enfant du terminal A avec le jeton et le `terminal_id` de B → `bad_agent_token` ;
    - `chat_identity_by_token_and_ancestry` : faux pair JSON-lines dont l'enfant appelle avec `NYRIS_CHAT_ID` et son
      jeton → `Agent { Chat }` ; même jeton hors du chat → `bad_agent_token` (Unix) ;
    - `orch_human_without_token_refused` (§15.3 point 1) : enfant d'un terminal marqué lancé par
      `env -u NYRIS_AGENT_TOKEN`, `human: true` → principal `External`, jamais `Human` ; une porte `--human` reste
      `gate_human_only` ;
    - `orch_marked_terminal` : terminal ouvert par `term new` (marqué), `human: true` avec le bon jeton → `Process`.
  - `tests/chat.rs` : `chat_children_env` (J7a, amendé) : `NYRIS_CHAT_ID` égal à l'id, `NYRIS_AGENT_TOKEN` de 32
    hexadécimaux, empreinte égale à `chats.agent_token_hash`, deux lancements → deux jetons ; seules `NYRIS_*` :
    `NYRIS_CLI`, `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`.
  - `tests/agent_message.rs` : `agent_send_carries_header` (Codex du terminal A → `agent send` vers B : le faux de B
    lit d'abord « [Nyris] Message de Codex · terminal … ») ; `agent_send_not_scoped` (vers un agent hors exécution →
    livré) ; `client_sender_cleared` (`AgentSend` brut avec `sender` de sorte `human` venu d'une CLI → texte collé
    sans en-tête humain usurpé : l'en-tête est celui de l'appelant réel).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3
  sender_header caller_rules forged_caller chat_identity orch_human_without orch_marked chat_children_env
  agent_send_carries agent_send_not_scoped client_sender_cleared` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; J7a `child_env_has_no_nyris_vars` et J6e `generation_cannot_act` verts sans changement ;
  portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « expéditeurs : OrchCaller prouvé par le démon, jeton des chats, en-tête des messages ».

### Task 4 : exécutions et tâches — table des états, graphe, exécution courante, reçus (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{runs.rs,receipts.rs}`, `crates/nyris-daemon/src/db/orch.rs` ;
Modify `crates/nyris-runtime/src/orch.rs` (parties « états » et « graphe »), `crates/nyris-daemon/src/{orch/mod.rs,
server.rs}` ; Test : `#[cfg(test)]` de `orch.rs`, `runs.rs`, `receipts.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : `Principal`, `resolve`, `key` (tâche 3) ; tables (tâche 2) ; `WriteGate`.
- Produces :
  - runtime `orch.rs`, **table des états** (§15 Q5, Q10), publiée pour J10b et J10c :
    - `pub enum TaskStatus { Pending, Ready, Dispatched, Completed, Failed, Blocked }` ;
      `pub enum Actor { Daemon, Coordinator, Worker, Human }` ;
      `pub fn task_transition(from: TaskStatus, to: TaskStatus, by: Actor) -> bool` :

      | De → vers | Permis à |
      |---|---|
      | `pending` ↔ `ready`, `pending`/`ready` ↔ `blocked` | démon (dépendances, portes, `dep_failed`) |
      | `ready` → `dispatched` ; `dispatched` → `ready` | démon (affectation ; sortie sans compte rendu, J10b) |
      | `dispatched` → `completed`/`failed` | travailleur (`worker_done`, J10b), coordinateur, humain |
      | tout sauf `completed` → `failed` (`--result cancelled`) | coordinateur, humain |
      | `failed` → `pending` (relance) | coordinateur, humain |
      | `completed` → tout | **humain seul** |
      | le reste | personne (`invalid_argument`) |

    - `pub enum DispatchState { Starting, Ready, Running, Settled, Released, OutcomeUnknown }`,
      `pub enum Outcome { Succeeded, Failed, Exited, Lost, Abandoned, CircuitBroken }`,
      `pub fn dispatch_transition(from: DispatchState, to: DispatchState) -> bool` (`starting → ready | settled |
      outcome_unknown` ; `ready → running | settled` ; `running → settled` ; `settled → released` ; `outcome_unknown →
      settled` ; rien d'autre) ; `pub enum Life { Live, Exited, Unverifiable }` calculée à l'affichage (J10b) ;
    - `pub const SPEC_MAX: usize = 32_000;` `pub const NOTE_MAX: usize = 500;` ;
    - `pub struct Node { pub id: String, pub deps: Vec<String>, pub stored: TaskStatus, pub open_gate: bool }` ;
      `pub fn has_cycle(nodes: &[Node], new: &Node) -> bool` ; `pub fn effective(nodes: &[Node]) -> Vec<(String,
      TaskStatus, Option<&'static str>)>` (une passe topologique : toutes dépendances `completed` et pas de porte →
      `ready` ; porte ouverte → `blocked` ; une dépendance `failed` → `blocked` avec raison `dep_failed`).
  - `db/orch.rs` : lectures et écritures des tables `orch_*` (`run_insert`, `run_get`, `runs_of`, `current_get`,
    `current_set`, `task_insert`, `tasks_of`, `task_set_status`, `task_set_note`, `runs_close_idle(before_ms) ->
    usize`, `request_*`) ; une transaction par mutation.
  - `orch/runs.rs` :
    - `run_create(state, p, objective) -> Result<v1::OrchRun, v1::Error>` : coordinateur = appelant, `workspace_id` =
      espace de son terminal ou chat, `parent_run_id` = exécution de son affectation vivante (J10b ; tests : ligne
      insérée) ; `orch_current[key(p)] = run` ;
    - `run_current(state, p) -> Option<String>` (`orch_current`, sinon l'exécution de son affectation vivante) ;
      `run_list`, `run_get` ;
    - `task_create(state, p, req)` : exécution vide → courante, sinon `run_not_found` ; consigne > 32 000 →
      `invalid_argument` ; dépendance hors exécution → `task_not_found` ; `has_cycle` → `task_cycle` ; `item_ref` non
      vide → `unsupported` (« --item : J10b ») ;
    - `recompute(tx, run_id) -> Vec<Escalation>` : applique `effective`, écrit les statuts changés ; chaque tâche
      passée `blocked` par `dep_failed` donne une escalade `nyris` au coordinateur (envoyée par la tâche 5) ;
    - `task_note(state, p, id, note)` : le travailleur de la tâche, ou le coordinateur ; coupée à 500 ; jamais de
      réveil ;
    - `close_idle_runs(state, now_ms)` au démarrage : sans tâche ouverte depuis 30 jours → `closed_at` ; une
      exécution close refuse toute écriture (`run_not_found`, « run is closed »).
  - `orch/receipts.rs` : `pub(crate) async fn once<F>(state, caller_key: &str, request_id: &str, command: &str, run:
    F) -> Result<v1::OrchReceipt, v1::Error>` :
    - reçu `completed` → rejoué tel quel ; `pending` → `RECEIPT_PENDING`, rien relancé ;
    - absent → ligne `pending` posée avant l'effet ; `run` reçoit `effect_started()` à appeler juste avant son
      premier effet ; `Err` avant ce marqueur (validation, refus, `confirmation_required`) → ligne retirée, le même
      id relance ; `Err` après → l'échec devient le résultat rejoué ;
    - même `request_id` d'un autre appelant → `invalid_argument` ;
    - `get(state, caller_key, request_id) -> v1::OrchReceipt` (`absent` si inconnu) ;
    - démarrage : `pending` → `outcome_unknown` ; purge à 24 h au démarrage et chaque heure.
  - `server.rs` : bras 216 (création), 218, 219, 220, 221, 222 (`note` seule ; le statut : tâche 7), 231 ; toute
    requête à `request_id` passe par `receipts::once` ; chaque écriture publie `OrchChanged { run_ids }`.
- [ ] **Step 1 : tests rouges** :
  - runtime : `task_transitions_table` (chaque case du tableau, permis et refusé ; `completed → failed` par
    `Coordinator` → faux, par `Human` → vrai) ; `dispatch_transitions_table` ; `ready_when_deps_completed` ;
    `cycle_refused` (`a→b`, `b→c`, nouveau `c→a` → vrai ; auto-dépendance → vrai) ; `gate_blocks` ;
    `dep_failed_blocks` (dépendance `failed` → `blocked`, raison `dep_failed`) ; `diamond_one_pass`.
  - `runs.rs` : `current_set_on_create` ; `closed_after_30_days` (horloge en argument : 30 j + 1 ms → close ; une
    tâche `pending` → reste ouverte).
  - `receipts.rs` : `replay_same_result` ; `other_caller_same_id_refused` ; `error_before_effect_releases`.
  - `tests/orch.rs` : `task_create_cycle_is_task_cycle` ; `spec_too_long` (32 001 → `invalid_argument`) ;
    `run_create_by_agent_binds_terminal` (`coordinator.terminal_id` = terminal du pair) ;
    `dep_failed_escalates` (tâche A `failed` → B `blocked`, un message `escalation` de Nyris dans `run:<id>`) ;
    `receipt_pending_after_restart` (ligne `pending`, démon redémarré → `request-show` rend `outcome_unknown`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 transitions_table ready_when cycle_refused gate_blocks dep_failed diamond current_set closed_after
  replay_same other_caller error_before task_create_cycle spec_too_long run_create_by receipt_pending` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : table des états, exécutions, tâches en graphe, reçus d'idempotence ».

### Task 5 : courrier — livraisons par destinataire, portée, groupes, encadré, attentes longues (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{mail.rs,wait.rs}` ; Modify `crates/nyris-runtime/src/orch.rs`
(partie « adresses »), `crates/nyris-daemon/src/{orch/mod.rs,db/orch.rs,server.rs}` ; Test : `#[cfg(test)]` de
`orch.rs`, `mail.rs`, `wait.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : tâches 3 et 4 ; `message::is_full_access`, `wrap_untrusted_as` (J8b) ; états de J6 en mémoire ;
  `WriteGate::closing` (`server.rs`).
- Produces :
  - runtime `orch.rs` : `pub enum Address { Run(String), Dispatch(String), Terminal(String), Chat(String), All, Idle,
    Agent(String), Workspace(String) }` ; `pub fn parse_address(s: &str) -> Result<Address, String>` (`run:`,
    `dispatch:`, `terminal:`, `chat:`, `@all`, `@idle`, `@claude`, `@codex`, `@workspace:<id>` ; autre → `Err`) ;
    `pub const BODY_MAX: usize = 64 * 1024;` ; `pub const TYPES: [&str; 5] = ["status", "message", "question",
    "escalation", "worker_done"];` ; `pub fn wakes(kind: &str, thread_id: &str) -> bool` (`status` sans fil → faux).
  - `orch/mail.rs` :
    - `send(state, p, req) -> Result<v1::OrchReceipt, v1::Error>` : type vide → `status` ; inconnu →
      `invalid_argument` ; corps > 64 Kio → `mail_too_large` ; `outcome`, `files_modified`, `report_path` hors
      `worker_done` → `invalid_argument` (§15 Q18) ; `outcome` ∉ {`succeeded`, `failed`} → `invalid_argument` ;
      `worker_done` d'un autre que l'affectation nommée → `not_dispatch_owner` ; `report_path` : chemin relatif
      confiné au worktree de l'affectation, jamais lu (§15.3 point 7) ;
    - groupes : sans exécution courante → `group_needs_run` ; résolus à l'envoi en affectations vivantes de
      l'exécution de l'expéditeur, jamais son coordinateur ;
    - **une ligne `orch_deliveries` par boîte destinataire**, créée à l'envoi (§15 Q6) ;
    - portée (appelant non humain) : `reachable(state, p, &addr)` faux → `not_in_run` ; `interrupt` d'un
      non-coordinateur ou hors de ses affectations → `not_run_coordinator` ;
    - corps rangé tel quel, `from_label` de `sender_of` ; réveil par `wake::on_mail` (tâche 6) ;
    - `pub(crate) fn reachable(state, p, addr) -> bool` : coordinateur, affectations et leurs descendants,
      coordinateurs des exécutions ancêtres (`parent_run_id`) ;
    - `mailboxes_of(state, p) -> Vec<String>` : `terminal:`/`chat:` de l'appelant, `dispatch:` de ses affectations
      vivantes, `run:` des exécutions qu'il coordonne ; humain : `run:` des siennes ;
    - `check(state, p, peek, all, thread_id) -> v1::OrchMessages` : sans `all`, le plus ancien lot non lu (même
      `thread_id` consécutifs) ; marque `handled_at` **de ses seules livraisons** sauf `peek` et `all` ;
    - `reply(state, p, message_id, body)` : au `from`, même fil (l'id du message s'il n'en avait pas), type `message` ;
    - `ask(state, p, req)` : vers le coordinateur de l'affectation de l'appelant, sinon de son exécution courante ;
      type `question`, fil neuf rendu dans `OrchReceipt.thread_id`, rend aussitôt ;
    - `inbox(state, p, req)` : traités, récents d'abord, `limit` 20, corps coupé à 200 signes sans `full` ;
    - texte destiné à un agent en accès complet ou `bypassPermissions` (`agent_sessions.permission_mode`) d'un
      expéditeur non humain → `wrap_untrusted_as("autre agent", …)` sous l'en-tête.
  - `orch/wait.rs` (§15 Q8) : `pub(crate) async fn check_wait(state, conn, p, req) -> Result<v1::OrchMessages,
    v1::Error>` : abonnement au canal interne des livraisons **avant** la première lecture ; `tokio::select!` sur
    (livraison pour une de ses boîtes et, s'il est posé, ce `thread_id`) | `sleep(wait_ms)` | `writes.closing()` ;
    hors `mutates` ; au réveil, le marquage passe par une écriture courte `state.writes.run(…)` ; délai → `wait_timeout`
    ; fermeture → `db` (« daemon shutting down »).
  - `server.rs` : bras 223–227 ; 224 avec `wait_ms > 0` → `wait::check_wait`, sinon `mail::check` (marquage par
    écriture courte).
- [ ] **Step 1 : tests rouges** :
  - runtime : `address_forms` (chaque forme ; `@worktree:x` → `Err`) ; `status_rule`.
  - `mail.rs` : `outcome_only_with_worker_done` (`--type message --outcome succeeded` → `invalid_argument`).
  - `tests/orch.rs` :
    - `orch_scope` : affectation insérée → `send` vers un terminal hors exécution → `not_in_run` ; vers son
      coordinateur → livré ; `--interrupt` du travailleur → `not_run_coordinator` ;
    - `group_excludes_coordinator` ; `group_without_run` (→ `group_needs_run`) ;
    - `group_delivery_per_mailbox` : `@all` vers trois affectations → trois livraisons ; la première lit → les deux
      autres gardent leur non-lu ;
    - `mail_too_large` (65 537 octets) ; `worker_done_owner` (`worker_done` d'un autre → `not_dispatch_owner`) ;
    - `orch_retry_request` : deux `send` de même `request_id`, l'un pendant l'autre → un seul message, deux reçus
      égaux ;
    - `full_access_target_framed` : destinataire `bypassPermissions` → corps sous « Contenu non fiable (autre agent) » ;
      agent par défaut → non encadré ;
    - `check_wait_wakes_on_mail` : `check --wait` puis `send` d'une seconde connexion → rendu avec le message,
      marqué traité ; `check_wait_timeout` (`wait_ms` 50, horloge suspendue → `wait_timeout`) ;
    - `wait_releases_on_shutdown` : `check --wait` en cours, arrêt du démon → réponse `db` avant la fin de l'arrêt,
      et une écriture concurrente n'a jamais attendu derrière l'attente.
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
  `ChatSend`, `ChatInterrupt`, `SendMode::{NOW, QUEUE}` (J7a) ; `Change`, `Prefs`, `reveal_space` (J6c) ; tâche 5.
- Produces :
  - runtime `orch.rs` : `pub fn pointer_text(unread: u32, last: &v1::MessageSender) -> String` → « [Nyris] 2 messages
    non lus, dernier de Codex · terminal 3 : lancez "$NYRIS_CLI" orchestration check » (« 1 message non lu ») ;
    `pub const CHAT_WAKE_MAX: usize = 8_000;` `pub const WAKES_PER_HOUR: u32 = 20;` `pub const TYPING_QUIET:
    Duration = Duration::from_secs(3);`.
  - `terminals/mod.rs` : `Terminals::last_desktop_input(&self, id: &str) -> Option<Instant>` (posé à chaque
    `TerminalInput` d'une connexion `Desktop` effective).
  - `orch/wake.rs` :
    - `pub(crate) struct Wakes` (dans `Orch`) : pointeur par terminal (`armed`, `send_id` en vol), `Budget` ;
    - `on_mail(state, msg, deliveries)` : `wakes` faux → rien ; par boîte : terminal → `arm` ; chat → `ChatSend {
      text: with_header(corps) si ≤ 8 000 sinon pointer_text, mode: QUEUE, sender }` ; boîte de l'humain →
      `OrchChanged.human_unread` monte ;
    - `arm` puis `try_fire` : part seulement si J6 voit l'agent au repos, aucun envoi en attente sur ce terminal
      (`pending_send` vide ou celui du pointeur), et `last_desktop_input` plus vieux que 3 s (sinon nouvel essai à
      l'échéance) ; `AgentSend { text: pointer_text, submit: true, when_idle: true, sender: Nyris }` ; un seul
      pointeur en vol par terminal ; texte recalculé à chaque départ ;
    - réarmement : passage au repos tant que la boîte a du non-lu ; `AgentSendChanged` `EXPIRED` ou `CANCELLED` du
      pointeur ; démarrage du démon, pour chaque boîte `terminal:` non lue ;
    - `pub(crate) struct Budget { … }` : `allow(&mut self, from: &str, to: &str, now: Instant) -> bool` (fenêtre
      glissante d'une heure, 20 par paire d'agents ; humain et `nyris` non comptés) ; refusé → message gardé,
      `woke: false`, `next: ["réveil plafonné : 20 par heure entre deux agents"]`, compteur `capped` (ligne
      d'activité : J10c) ;
    - `--interrupt` : chat → `ChatInterrupt` puis `ChatSend` en `NOW` ; terminal → si J6 voit `working` (jamais
      `blocked`), la touche d'interruption du catalogue (`AgentDef`, Échap à vérifier au plan) par l'écriture interne
      du démon, puis le pointeur au repos ; sinon courrier normal, `interrupted: false`.
  - App `notify.rs` (réveils humains en J10a, §5.4 et §5.5) : `Change::Mail { from: v1::MessageSender, subject:
    String }` quand `human_unread` monte ; `Change::Decision { question: String }` quand `human_gate_id` est posé ;
    notification « <expéditeur> : <sujet> » ou « Décision requise : <question> » (catégorie « a besoin de vous »,
    réglage `agent_needs_you`) ; clic → `reveal_space` de l'espace de l'exécution, sinon fenêtre de devant. Aucun
    texte injecté.
- [ ] **Step 1 : tests rouges** :
  - runtime : `pointer_text_golden` (singulier, pluriel).
  - `wake.rs` : `wake_cap_per_pair` (20 accordés, 21ᵉ refusé, une heure simulée plus tard accordé ; autre paire non
    touchée ; humain jamais compté).
  - `tests/orch.rs` (faux agents en script nommés `claude`) :
    - `orch_wake_when_idle` : agent `working`, message → rien tapé ; passage au repos → le faux lit une seule fois
      le pointeur, qui nomme l'expéditeur ; `status` sans fil → aucun réveil ;
    - `orch_wake_pointer` : envoi `AgentSend` en attente puis courrier → pointeur différé jusqu'à son départ ; attente
      de J6e expirée (30 min simulées) → réarmé ; démon redémarré avec du non-lu → réarmé, un seul pointeur ;
      `TerminalInput` `Desktop` il y a 1 s → différé, parti à 3 s ;
    - `orch_chat_wake` : faux pair JSON-lines : `ChatSend` en `QUEUE`, texte = en-tête + corps ; corps de 9 000 →
      pointeur ;
    - `interrupt_only_when_working` : `blocked` → aucune touche écrite, `interrupted: false`.
  - `notify.rs` : `mail_for_human_notifies` (`human_unread` 0 → 1 → une notification au sujet attendu ; 1 → 1 →
    aucune) ; `human_gate_notifies` (« Décision requise : <question> »).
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
- Consumes : `Confirmations::take`, `action_digest`, `describe` (J8a, `HumanConfirm` 151) ; `Principal` (T3) ;
  `task_transition`, `recompute` (T4) ; `mail::send` (T5, courrier `nyris`) ; `wake::on_mail` (T6).
- Produces :
  - `confirm.rs` : `pub(crate) fn human_gesture(state: &State, conn: &ConnHandle, method: &request::Method) -> bool`
    (`Desktop` effectif, ou `Confirmations::take(conn.id, &action_digest(method))`) ; `describe` gagne :
    `OrchGateResolve` d'une porte `--human` → « Trancher la décision « <question> » de la tâche « <titre> » :
    <résolution> » ; `OrchRunUse` → « Prendre la coordination de l'exécution « <objectif> », tenue par
    <expéditeur> » ; `OrchReset` `ALL` → « Effacer toute la coordination : <n> exécutions, leurs tâches, messages et
    affectations » ; `OrchTaskUpdate` depuis `completed` → « Rouvrir la tâche terminée « <titre> » ».
  - `orch/authority.rs` :
    - `commands(state, p, run_id) -> Result<(), v1::Error>` : `Human` → `Ok` ; coordinateur de l'exécution ou d'une
      ancêtre → `Ok` ; sinon `not_run_coordinator` ;
    - `not_party(state, p, gate)` : l'affectation qui a posé la porte ou celle de la tâche bloquée →
      `not_run_coordinator` ;
    - `run_use(state, conn, p, run_id, method)` : un travailleur ne prend ni sa propre exécution ni une ancêtre →
      `not_run_coordinator` ; coordinateur agent vivant et appelant non humain sans `human_gesture` →
      `confirmation_required` ; sinon `orch_current` mis à jour, l'ancien prévenu par un courrier `nyris`
      « Coordination reprise par <expéditeur> » ;
    - `reset(state, conn, p, scope, run_id, method)` : `ALL` → `human_gesture` exigé ; d'un agent, `MINE`, `TASKS`,
      `MESSAGES` ne touchent que les exécutions qu'il coordonne.
  - `orch/gates.rs` : `create(state, p, req)` (coordinateur ou travailleur de la tâche ; tâche recalculée `blocked`) ;
    `resolve(state, conn, p, req, method)` (`human_only` et `human_gesture` faux → `gate_human_only` ; sinon
    `commands` et `not_party` ; tâche recalculée ; demandeur réveillé par un message `nyris` sur le fil de la
    porte) ; `list(state, req)`. Création d'une porte `human_only` → `OrchChanged.human_gate_id` et `question`.
  - `orch_task_update` avec `status` : `commands` exigé, puis `task_transition(from, to, actor)` ; `completed → *`
    exige `human_gesture` (§15 Q10).
  - `orch/settings.rs` (§15 Q13) : `pub(crate) const KEYS: [&str; 6] = ["orchestration.maxDepth",
    "orchestration.maxLiveWorkers", "orchestration.maxLiveWorkersPerRun", "activity.retentionDays",
    "tasks.lastSource", "tasks.hiddenSources"];` ; `set(state, conn, req) -> Result<v1::OrchReceipt, v1::Error>` :
    clé vide → lecture (`settings_json`, défauts 4, 16, 8, 30, `{}`, `[]`) ; clé hors liste → `invalid_argument` ;
    connexion non `Desktop` effective → `confirmation_required` ; bornes : profondeur 1–8, vivants 1–64, par
    exécution 1–32, rétention 1–365 jours, `lastSource` objet `{projet: source}`, `hiddenSources` tableau de
    chaînes ; écrit dans `daemon_settings`.
    Ruling: ces bornes sont posées au plan — la spec donne les défauts, pas les plafonds ; un plafond évite qu'un
    réglage ôte la garde des bornes — coût si faux : un nombre à changer dans `settings.rs`.
  - `server.rs` : bras 216 (aucune demande pour un humain), 217, 222 (statut), 228–230, 232, 259.
- [ ] **Step 1 : tests rouges** :
  - `authority.rs` : `commands_rules` (humain ; coordinateur ; coordinateur d'une ancêtre ; autre agent →
    `not_run_coordinator`).
  - `settings.rs` : `settings_bounds` (`maxDepth` 9 → `invalid_argument` ; clé `orchestration.foo` →
    `invalid_argument` ; clé vide → défauts).
  - `confirm.rs` : `describe_orch_actions` (quatre résumés, textes exacts).
  - `tests/orch.rs` :
    - `orch_authority` : affectation insérée : `run-use` de sa propre exécution → `not_run_coordinator` ; prise d'un
      coordinateur agent vivant par un autre agent → `confirmation_required` ; après `HumanConfirm` accepté par le
      bureau du test → pris, l'ancien reçoit le courrier `nyris` ; `gate-resolve` par l'affectation bloquée →
      `not_run_coordinator` ; `task-update --status completed` par elle → `not_run_coordinator` ; `reset --all`
      d'un agent → `confirmation_required` ;
    - `human_gate_by_agent` : coordinateur agent → `gate_human_only`, porte `open` ; bureau → résolue, tâche
      recalculée `ready`, demandeur réveillé ;
    - `completed_is_human_only` : coordinateur `completed → pending` → `confirmation_required` ; bureau → permis ;
    - `orch_settings_app_only` : `J10SettingsSet` depuis une CLI (même humaine) → `confirmation_required` ; depuis
      le bureau → écrit ; lecture à clé vide depuis la CLI → permise.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  commands_rules settings_bounds describe_orch orch_authority human_gate completed_is_human orch_settings` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : portes, autorité du coordinateur, gestes humains, réglages de J10 ».

### Task 8 : CLI `nyris orchestration` (verbes J10a), reçus, attentes (voie C)

**Files :** Create `crates/nyris-cli/src/orchestration.rs`, `crates/nyris-cli/tests/orchestration.rs` ; Modify
`crates/nyris-cli/src/{main.rs,output.rs}`, `crates/nyris-cli/tests/fixtures/agent-context.json` ; Test :
`#[cfg(test)]` de `orchestration.rs`, `tests/orchestration.rs`.

**Interfaces :**
- Consumes : `Failure`, `classify`, `exit_for`, `french`, `need_cap`, `within` (J8a) ; `consent::{human, confirm,
  confirm_destructive, YesArg}` (J8a) ; `Caller` (struct CLI de J8a, inchangée) ; client (tâche 1).
- Produces :
  - `orchestration.rs` (en-tête : Orca `src/cli/specs/orchestration*.ts`) :
    - `pub(crate) fn orch_caller(conn: &Connection, json: bool) -> v1::OrchCaller` : `NYRIS_TERMINAL_ID`,
      `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`, `human = consent::human(conn, json)` (le démon décide) ;
    - `#[derive(Args)] pub(crate) struct RetryArg { #[arg(long = "retry-request", value_name = "ID")] pub id:
      Option<String> }` ; `pub(crate) fn request_id(a: &RetryArg) -> String` (fourni, sinon UUID v4) ; un échec d'une
      commande d'écriture ajoute `"request_id"` à l'erreur JSON et, en texte, « Pour relancer sans doubler :
      --retry-request <id> » ;
    - `#[derive(Args)] pub(crate) struct OrchTimeout { #[arg(long, value_name = "SECONDES", default_value_t = 600,
      value_parser = clap::value_parser!(u32).range(1..=1800))] pub timeout: u32 }` ;
    - `#[derive(Subcommand)] pub(crate) enum OrchCommand` : `RunCreate { --objective }`, `RunUse { id }`,
      `RunCurrent`, `RunList { --all }`, `RunShow { id?, --open }`, `TaskCreate { --spec | --spec-file <chemin|->,
      --task-title, --deps <JSON>, --parent, --run, --item }`, `TaskList { --status, --ready, --brief, --run }`,
      `TaskUpdate { --id, --status, --result, --note }`, `Send { --to, --subject, --body | --body-file, --type,
      --thread-id, --task-id, --dispatch-id, --files-modified…, --report-path, --outcome succeeded|failed,
      --interrupt }`, `Check { --peek, --all, --wait, OrchTimeout }`, `Reply { --id, --body }`, `Inbox { --run,
      --terminal, --limit, --full }`, `Ask { --question, --options a,b, --wait, OrchTimeout }`, `GateCreate { --task,
      --question, --options <JSON>, --human }`, `GateResolve { --id, --resolution }`, `GateList { --task, --status,
      --run }`, `RequestShow { --request }`, `Reset { --all | --tasks | --messages, YesArg }` ; les commandes
      d'écriture aplatissent `RetryArg` ;
    - `pub(crate) async fn run(conn, cmd: OrchCommand, json: bool) -> Result<(), Failure>`.
  - Règles :
    - `need_cap(CAP_ORCHESTRATION)` ; `--spec-file -` lit stdin ; `--deps` JSON invalide → `invalid_argument` local ;
    - geste humain : le démon rend `confirmation_required` ou `gate_human_only` et un humain répond →
      `consent::confirm` envoie `HumanConfirm` de la requête **identique** (même `request_id`), puis la relance ;
      `--yes` n'y suffit jamais ; `reset` : destructif de J8 (`confirm_destructive`, sortie 3 sans `--yes` hors
      terminal), puis `confirm` pour `--all` ;
    - `check --wait` : `OrchCheck { wait_ms }` ; `ask --wait` : `OrchAsk`, puis `OrchCheck { thread_id, wait_ms }` ;
      délai → `wait_timeout` (124) ;
    - `run-show --open` : sortie 1, « La vue Exécution arrive avec J10c » (aucun relais) ;
    - `run-current` : `OrchRunList { current_only }` ; aucun `--from`.
  - `output.rs` : `exit_for("gate_human_only") == 3` ; `french` gagne les codes de J10a (« Exécution introuvable »,
    « Tâche introuvable », « Ces dépendances formeraient un cycle », « Tâche pas prête », « Seule l'affectation
    elle-même rend ce compte », « Hors de votre exécution : écrivez à votre coordinateur ou à vos travailleurs »,
    « Seul le coordinateur de l'exécution ou l'humain peut faire cela », « Appelant inconnu », « Un groupe demande une
    exécution courante », « Message trop long (64 Kio au plus) », « Seul l'humain tranche cette décision »).
  - Sorties : JSON nu (`OrchReceipt` → `{"request_id", "state", …, "next": []}` ; `{"runs": […],
    "current_run_id"}`, `{"tasks"}`, `{"messages"}`, `{"gates"}`) ; texte : une ligne par élément, état en mot
    (« en attente », « prête », « affectée », « terminée », « échouée », « bloquée »), expéditeur sur chaque message,
    passé par `printable`.
- [ ] **Step 1 : tests rouges** :
  - `orchestration.rs` : `request_id_generated_or_kept` ; `timeout_bounds` (`--timeout 1801` → sortie 2) ;
    `deps_json_checked` ; `no_from_flag` (`send --from x` → erreur clap, sortie 2).
  - `tests/orchestration.rs` (démon réel) : `orch_verbs_json_shapes` (chaque verbe J10a en texte et en `--json`) ;
    `check_wait_timeout_124` (`--wait --timeout 1` → 124) ; `ask_wait_returns_reply` (une seconde connexion répond →
    `ask --wait` sort avec la réponse) ; `reset_needs_yes_off_tty` (→ 3) ; `gate_resolve_human_from_test_desktop`
    (le bureau du test reçoit `ConfirmHuman` dont le résumé cite la question, oui → résolue) ;
    `retry_hint_on_failure` ; `need_cap_message` (faux démon sans la capacité → phrase de J8a) ;
    `run_show_open_exit_1`.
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
- Consumes : `Projects` (espaces, `linked_review`, `linked_issue`), états de J6, `agent_sessions.transcript_path`,
  historique de chat de J7a, `orch_dispatches`, `Principal`, `mail::reachable` (T3, T5 ; tant que D n'est pas
  fusionnée, un appelant agent ne voit que l'état), `WorkspaceCreate.parent_id` (champ 9), `no_parent` (T1).
- Produces :
  - `orch/ps.rs` :
    - `pub(crate) const TAIL_MAX: u64 = 256 * 1024;` `pub(crate) const TEXT_MAX: usize = 120;` ;
    - `pub(crate) fn last_texts(path: &Path, agent: &str) -> (String, String)` : 256 derniers Kio, lignes JSON depuis
      la fin ; dernier texte de l'utilisateur et de l'agent (Claude : `type: "user" | "assistant"`,
      `message.content` ; Codex : `response_item`, `role`) ; 120 signes, sauts de ligne en espaces ; rien gardé ;
    - `pub(crate) fn parse_since(s: &str) -> Result<i64, String>` (`30m`, `12h`, `7d`, `2w`) ;
    - `pub(crate) async fn ps(state, p: &Principal, req) -> v1::WorkspacePsResult` : espaces actifs depuis `since`
      (défaut 7 j), récents d'abord, `limit` 50 ; exécution et tâche d'une affectation vivante ; un `PsAgent` par
      terminal ou chat ouvert, `waiting` = sorte de `blocked` si `agent_wait` ; **appelant agent : textes lus
      seulement dans son graphe d'exécution, sinon `texts_hidden` et l'état J6 seul** (§15.3 point 9) ; lectures en
      `spawn_blocking`, 8 en parallèle au plus.
  - `projects/create.rs` (§5.10, §15.1 point 8) : `WorkspaceCreate` d'une connexion non `Desktop`, `parent_id` vide et
    `no_parent` faux → `parent_id` = espace du terminal (`ConnHandle.peer`) ou du chat (`peer.chat_id`) de
    l'appelant, s'il est du même projet.
  - `projects/naming.rs` : `pub(crate) async fn ticket_branch(candidate: &str, key: &str) -> String` (§5.6) :
    `candidate` gardé s'il ne commence pas par `-` et que `git check-ref-format --branch` le prend ; sinon tiré de la
    clé (`ABC-123` → `abc-123`, `github:412` → `issue-412`).
  - CLI `workspace.rs` : `ps { --since, --limit, --agent-wait }` (alias `worktree ps`) ; texte : « <projet> / <espace>
    PR #<n>  issue <clé>  exécution <id> · tâche <titre> », puis une ligne indentée par agent (« <Agent> · <état> ·
    demandé : « … » · dit : « … » ») ; JSON `{"workspaces": […]}` ; `create` gagne `--no-parent`.
- [ ] **Step 1 : tests rouges** :
  - `ps.rs` : `since_forms` (`7x` → `Err`) ; `tail_reads_last_texts` (transcription Claude de 300 Kio, textes à la
    fin → trouvés ; ceux du début jamais lus) ; `codex_rollout_texts` ; `text_cut_at_120`.
  - `naming.rs` : `ticket_branch_rules` (`feat/abc` gardé ; `-x`, `a..b`, `x.lock`, `a b` → tirés de la clé).
  - `tests/orch.rs` : `ps_scoped_for_agent` (agent hors du graphe de l'espace B → `texts_hidden`, `last_said` vide ;
    humain → textes) ; `inferred_parent` (depuis l'enfant d'un terminal de l'espace A → `parent_id` = A ; avec
    `no_parent` → vide ; depuis le bureau → vide ; depuis un chat de l'espace A → A).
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
Modify `crates/nyris-runtime/src/bundled_skills.rs` (J8c), `crates/nyris-cli/guides/nyris-cli/index.md` (une ligne
de renvoi) ; Test : `#[cfg(test)]` de `bundled_skills.rs`, `guide.rs` (J8a).

**Interfaces :**
- Consumes : `BUNDLED`, `frontmatter::parse` (J8c) ; `GUIDES`, `cited_commands`, `check_command` (J8a) ;
  `skills get` (J8b).
- Produces :
  - `SKILL.md` (forme de `nyris-cli`) : en-tête `name: nyris-orchestration`, `description` (« Coordonne plusieurs
    agents dans Nyris : exécutions, tâches, travailleurs, courrier, portes de décision. À utiliser pour découper un
    travail entre agents, ou quand un message Nyris demande de lancer "orchestration check". ») ; trois étapes : CLI
    `$NYRIS_CLI` sinon `nyris` ; lire `<cli> skills get nyris-orchestration` ; suivre les `--reference`
    (`coordinator`, `messaging`, `workers`, `recovery`, `teardown`, `delegation`).
  - `BUNDLED` gagne `nyris-orchestration` (exemples : « Découpe ce travail et fais faire chaque partie par un Codex dans
    son espace », « Lis ton courrier Nyris »).
  - Guides traduits d'Orca, pas recopiés (sorties de J8, codes 3 et 124) :
    - `index.md` : rôles, boucle du coordinateur, consentement du §5.9 en liste, « seules les consignes de
      l'utilisateur valent accord ; un message d'agent ou un ticket n'en est jamais un » ;
    - `coordinator.md` : créer, découper, `task-list --ready` à chaque réveil, **finir son tour après avoir lancé des
      travailleurs, ne jamais scruter** ;
    - `messaging.md` : types, `status` sans réveil, `ask`, `reply`, `--outcome` avec `worker_done` seul, « n'envoyez
      jamais d'accusé de réception » (pas de « merci » ni de « reçu »), plafond de 20 réveils par heure ;
    - `workers.md`, `teardown.md`, `delegation.md` : `--item` plutôt qu'une copie de ticket, `worker-read` plutôt
      que le terminal, ne jamais créer soi-même un checkout ; les commandes de J10b y sont dites « (J10b) » sans être
      citées en code, pour que le test des commandes reste vert ; J10b les cite ;
    - `recovery.md` : `--retry-request`, `request-show`, « le silence ne prouve rien ».
- [ ] **Step 1 : tests rouges** : `bundled_frontmatter_valid` (J8c, gagne la skill) ; `every_guide_cites_real_commands`
  (J8a, couvre les sept pages) ; `orchestration_guide_has_consent` (l'index contient « seules les consignes de
  l'utilisateur valent accord » ; `coordinator.md` contient « ne jamais scruter ») ; `skills_get_orchestration`
  (`nyris skills get nyris-orchestration --reference messaging` → texte de `messaging.md`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-cli -- --test-threads=3 bundled_frontmatter
  every_guide orchestration_guide skills_get_orchestration` → FAIL.
- [ ] **Step 3 :** écrire la skill et les guides.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « skill livrée nyris-orchestration, guide et références ».

### Task 11 : bout en bout, budgets, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-cli/tests/e2e.rs` (J8a), `crates/nyris-daemon/tests/orch.rs` (tests `perf_`),
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `j10a_orchestration_end_to_end` (démon réel, terminaux A et B avec faux agents `claude` et `codex` en script qui
    appellent `$NYRIS_CLI`, un chat C, un bureau du test qui joue l'app) :
    - A : `run-create --objective x` ; `task-create` ×2 avec `--deps` → la seconde `pending`, la première `ready` ;
    - une affectation de B est insérée en base (travailleurs : J10b) ; A `send --to dispatch:<id> --type message` →
      B, au repos, lit le pointeur « … dernier de Claude · terminal … », puis `check` rend le message et l'expéditeur ;
    - B `send --to terminal:<hors exécution>` → `not_in_run` ; B `ask` → A réveillé ; A `reply` → B réveillé ;
    - B `send --type worker_done --outcome succeeded --dispatch-id <id>` → accepté ; `--type message --outcome
      succeeded` → `invalid_argument` ;
    - A `gate-create --human` → A `gate-resolve` → 3 ; le bureau confirme pour un humain → résolue ; la notification
      « Décision requise » a été émise ;
    - C (chat) `send` vers A → en-tête « [Nyris] Message de Claude · chat … » ;
    - `workspace ps --json` → les deux espaces, `run_id`, `last_said` du faux agent.
  - Budgets du §6 en `#[ignore]` (`-- --ignored perf_`) : `perf_orch_read_p50` (`check`, `task-list` ≤ 50 ms p50 sur
    démon chaud, 200 appels) ; `perf_wake_latency` (message → pointeur lu par un agent au repos ≤ 500 ms) ;
    `perf_workspace_ps` (100 espaces, 200 agents à transcriptions → ≤ 300 ms).
- [ ] **Step 1 :** écrire les tests ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test e2e
  -- --test-threads=3 j10a` → PASS (sinon corriger la tâche en cause, pas le test) ; `perf_` lancés une fois à la
  main, chiffres notés dans le message de commit.
- [ ] **Step 2 :** accessibilité : la sortie texte de `orchestration` dit chaque état en mot ; la notification de
  décision se lit « Décision requise : <question> » ; aucune surface neuve de l'app hors la puce de chat (nommée
  « Message de <agent> » pour le lecteur d'écran).
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : « modèle exécution, tâche, affectation, porte ; verbes et
  sémantique de `orchestration` ; budgets (600 s, 1 800 s, 64 Kio, 32 000, 500, 24 h) ; règle « le statut ne réveille
  pas » ; pointeur de réveil ; guide `orchestration` traduit ».
- [ ] **Step 4 :** `docs/features.md` (table ci-dessous ; chaque ligne retrouvée **par son texte**, les numéros
  peuvent avoir glissé) ; puis suite complète : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace,
  clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 5 :** commit « J10a : bout en bout, budgets, notices, features.md ».

**`docs/features.md` : lignes de J10a.** Règle : `[x]` seulement si toute la ligne est servie ; sinon `[~]` et une
note écrite « <partie> : J10x » pour chaque reste ; un report hors J10 garde `[ ]` ou `[~]` avec « J11 » ou « J14 ».

| Ligne (texte) | Après J10a | Tâche |
|---|---|---|
| 540 Orchestration Runs… dispatches to supervised workers | `[~]` (exécutions, tâches ; travailleurs : J10b) | 4 |
| 542 Mailbox messaging… wakes the target agent | `[x]` | 5, 6 |
| 543 Decision gates… coordinator approvals | `[~]` (portes ; `approve`/`deny` : J10b, J10c) | 7 |
| 544 Federated workers | note « J11 (appairage, relais) » | 11 |
| 546 `orca worktree ps` | `[x]` (`nyris workspace ps`) | 9 |
| 547 `agent send\|read\|wait` | note « J8b ; en-tête d'expéditeur : J10a » | 3 |
| 548 Runtime agent senders / principals | `[x]` | 3 |
| 549 `agent-context` | note « J8a » | — |
| 484 `orca orchestration …` | `[~]` (verbes J10a ; travailleurs, `approve`, `deny`, `dispatch` : J10b) | 8 |
| 475 `orca worktree … ps` | `[x]` si J8b a coché le reste, sinon `[~]` avec sa note | 9 |
| 427 Bundled Orca skills | `[~]` (`nyris-orchestration` ; `nyris-linear`, `nyris-jira` : J10e) | 10 |
| 146 lignée | note « parent inféré : J10a (`workspace create`), J10b (`new-child`) » | 9 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Affectations, `worker_done` rangé dans l'affectation, `task-update --note` réservé au travailleur, `ask` vers le coordinateur de l'affectation, `parent_run_id` d'un travailleur | J10b |
| `OrchTaskCreate.item_ref` servi (`--item`), ticket encadré, `ticket_branch` | J10b ; J10d |
| Accès complet et adoption par `human_gesture` ; `describe` de `WorkerStart` ; bornes lues dans `orchestration.*` | J10b |
| `dispatch_transition` et `Life` appliqués ; `--on` → `placement_unsupported` | J10b |
| Lignes d'activité (réveils plafonnés, courrier pour l'humain, porte `--human`) ; vue `run` servie par `AppCommand.run_show` ; `run-show --open` relaie | J10c |
| `tasks.lastSource`, `tasks.hiddenSources` écrits par `j10_settings_set` | J10d, J10e |
| `TrackerSourceSet`, `TrackerSourceRemove` par `human_gesture` ; `tracker_sources` sans changement de schéma | J10e |

Règles : aucun plan suivant n'ajoute de migration ; tout geste humain passe par `human_gesture` ; tout texte envoyé à un
agent au nom d'un autre passe par `with_header`.

## Self-review

**(a) Couverture de la spec**

| Section ou exigence | Tâche |
|---|---|
| §3 capacité, protocole additif, sortie CLI, délais | 1, 8 |
| §5.1 vocabulaire, adresses | 5 (`parse_address`) |
| §5.2 preuve, `OrchCaller`, expéditeurs, en-tête, pas de `--from`, `gone` | 3, 8 (`no_from_flag`) |
| §5.3 exécutions, tâches, cycles, idempotence, `reset`, autorité | 4, 7 |
| §5.4 courrier, portée, groupes, réveil, pointeur, plafond, `--interrupt` | 5, 6 |
| §5.5 portes, `--human` | 7 ; notification 6 |
| §5.8 `workspace ps` | 9 |
| §5.9 lignes J10a (portes, portée, encadré, autorité, `reset --all`, bornes app) | 5, 7 |
| §5.10 lignée, `no_parent` | 9 |
| §5.19 `nyris-orchestration` | 10 |
| §5.20 lignes J10a | 8, 9 |
| §5.21 et §15.4 toutes les tables | 2 |
| §5.22 J10a, codes | 1, 8 |
| §6 lignes J10a | 11 (`perf_`) |
| §8 identité, journaux | 3 ; Global Constraints |
| §9 tests J10a (`orch_wake_when_idle`, `orch_wake_pointer`, `orch_retry_request`, `orch_scope`, `orch_authority`, `orch_marked_terminal`, `orch_settings_app_only`) | 3–7 |
| §10.1 table et règles | en-tête, 1 (Step 0) |
| §15.1 points 1–3, 8 | 3, 9 |
| §15 Q5, Q10 (états) ; Q6, Q7 ; Q8 ; Q13 ; Q18 ; Q19 ; Q20 | 4 ; 2, 5 ; 5 ; 7 ; 5 ; 3 ; 8 |
| §15.3 points 1, 7, 9 | 3 ; 5 ; 9 |

`orch_chat_worker`, `orch_consent`, `orch_limits`, `orch_exit_escalates`, `orch_restart_recovery` sont à J10b.

**(b) Types et numéros** : `OrchCaller` (proto, T1) partout côté protocole, `Caller` reste la struct CLI de J8a ;
`MessageSender` (T1) pour `AgentSend.sender`, `ChatSend.sender`, `OrchMessage.from` ; `Principal`, `resolve`, `key`
(T3) repris en T4–T9 ; `task_transition`, `effective`, `recompute` (T4) en T7 ; `Address`, `wakes`, `reachable` (T5)
en T6 et T9 ; `human_gesture` (T7) en T8 par la CLI et dans J10b, J10e ; tous les numéros sont dans le bloc.

**(c) Proportion** : onze tâches de taille voisine ; les plus lourdes (T5 courrier et attentes, T6 réveil) n'ont
qu'un sujet chacune ; T11 ne code que des tests.

**(d) Vérifié au plan (par l'implémenteur)** :
- noms de J6b à J9 listés au Step 0 de la tâche 1 ; si `chat.proto` n'importe pas `agent.proto`, l'import s'ajoute ;
- touche d'interruption de Claude et de Codex (Échap) par leur aide, avant de l'écrire dans le catalogue ;
- formes des transcriptions de Claude et de Codex lues par `last_texts` (fixtures depuis la doc de J6a) ;
- `git check-ref-format` accepte `--end-of-options` à la version minimale de Nyris ;
- `ConnHandle.peer` suffit à trouver le pid d'un chat sous macOS et Linux (sinon : jeton seul, écrit en tête).
