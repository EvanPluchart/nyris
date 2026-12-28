# J10a — Socle de l'orchestration : exécutions, tâches, courrier, expéditeurs — plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j10*.md` et la spec
> `2026-12-28-j10-orchestration-taches-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)**, 49 tâches (spec §7). **J10a** (ce plan,
11 tâches) part de `j3-projets` **après la fusion des plans J9** (donc de J3 à J9). Il pose :
- le contrat `orchestration.proto`, la table des numéros de tout J10 et la migration de tout J10 ;
- l'identité de l'appelant pour l'orchestration (jeton des terminaux de J6, jeton neuf des chats), l'expéditeur de tout
  texte qu'un agent reçoit au nom d'un autre ;
- les exécutions, les tâches en graphe, le courrier et son réveil, les portes de décision et l'autorité du
  coordinateur ;
- `nyris orchestration` (verbes J10a), `nyris workspace ps`, la lignée inférée de `workspace create` ;
- la skill livrée `nyris-orchestration`.

**Goal :** à la fin de J10a, un agent crée une exécution et des tâches, écrit à un autre agent de son exécution, et
celui-ci est réveillé au repos avec l'en-tête de l'expéditeur ; une porte `--human` ne se résout que par l'humain ; un
travailleur ne peut ni lever sa propre porte ni prendre la main sur l'exécution.

**Architecture :**
- **Protocole** : `proto/nyris/v1/orchestration.proto` (neuf, sections `// J10a`, `// J10b`, `// J10c`), importé par
  `daemon.proto` ; capacité `orchestration.v1` (`CAP_ORCHESTRATION`).
- **Runtime** (pur) : `nyris-runtime/src/orch.rs` (adresses, graphe, en-tête d'expéditeur, texte du pointeur de réveil,
  budgets d'Orca).
- **Démon** : module `orch/` (`mod.rs`, `caller.rs`, `runs.rs`, `mail.rs`, `wake.rs`, `gates.rs`, `authority.rs`,
  `receipts.rs`, `ps.rs`), `db/orch.rs` ; touche `assist/send.rs` (J6e), `agents/message.rs` (J8b), `chat/` (J7a),
  `confirm.rs` (J8a), `projects/create.rs` (lignée).
- **CLI** : `crates/nyris-cli/src/orchestration.rs`, `workspace.rs` (J8b) gagne `ps` et `--no-parent` ; guides
  `crates/nyris-cli/guides/nyris-orchestration/`.
- **App** : une seule touche, `notify.rs` (J6c) pour le courrier destiné à l'humain (spec §5.4, contrôle Q10).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `clap` 4.6.10, `serde_json`, `sha2` 0.11,
`uuid` 1, gpui `=0.3.0`. **Aucun crate nouveau** (spec §3).

**Spec :** `docs/superpowers/specs/2026-12-24-j10-orchestration-design.md`. Sections utilisées : §1 ; §2 objectifs 1, 2
et 7 ; §2 anti-objectifs ; §3 ; §4 « Comment réveiller un agent », « Chats travailleurs » ; §5.1 à §5.5 ; §5.8 ;
§5.9 (lignes J10a) ; §5.10 ; §5.19 (`nyris-orchestration`) ; §5.20 lignes J10a ; §5.21 ; §5.22 ligne J10a et codes ;
§5.25 ; §6 lignes J10a ; §7 « J10a » ; §8 l. 540, 542, 543, 546–549, 484, 427, 475, J3 §8 ; §9 décisions 1–4, 8–10, 23,
26–28, 31, 32. Contrôle du constructeur : `.superpowers/sdd/j10-spec-builder-check.md` (Q1, Q2, Q3, Q6, Q7, Q10 ; erreurs
de fait §5.4, §5.22). Plans amont : `2026-12-24-j8a-socle-cli.md` (identité du pair, `consent`, `Confirmations`,
`describe`, guides), `2026-12-24-j8b-commandes.md` (`agents::message`, `workspace create`, `TimeoutArg`),
`2026-12-24-j8c-skills-rail.md` (`bundled_skills.rs`), `2026-12-24-j6a-socle-agents.md` (jeton des terminaux),
`2026-12-24-j6e-revue-agents.md` (`Sender::send`), `2026-12-24-j7a-socle-chat.md` (`ChatSend`, `ChatInterrupt`,
environnement des chats), `2026-12-24-j6c-attention.md` (`notify.rs`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/cli/specs/{orchestration,orchestration-send-spec,orchestration-send-flags,orchestration-gate-specs}.ts` (verbes,
options), `src/cli/skills/guides/orchestration.md` et `orchestration/references/*.md` (guide), `src/shared/orchestration/
{orchestration-timing-budgets,mailbox/agent-status-rule,mailbox/agent-sender-resolution,mailbox/orchestration-party-
identity,mailbox/orchestration-ask-timeout}.ts`, `src/main/runtime/orchestration/mailbox/terminal-pointer/` (noms des
tests du pointeur), `src/cli/specs/core.ts` (`worktree ps`). Chaque fichier qui reprend une forme le dit dans son en-tête ;
notices en tâche 11.

**Écart avec la spec §7 :** aucun dans l'ordre ; onze tâches, une pour une. Précisions :
- `run-show --open` est servi par l'app en J10c (vue `run`) ; en J10a, l'app répond `unsupported` et la CLI dit « La
  vue Exécution arrive avec J10c » (sortie 1). La variante `AppCommand.run_show` est posée ici pour que J10c n'ait rien à
  numéroter.
- Le plafond de réveils écrit sa « ligne d'activité » en J10c (T1) ; J10a en donne le fait (`OrchReceipt.woke` faux,
  `next` explique) et le compteur.
- **Amendement (J10) aux plans J8a et J8b :** `agent send` n'est **pas** borné par `not_in_run` (spec décision 26,
  coût : « `agent send` reste ») ; J10a n'y ajoute que l'en-tête d'expéditeur. Les deux plans le disent à l'endroit
  qui promettait l'inverse.

## Numéros de tout J10 (table fixe, reprise telle quelle par J10b à J10e)

**Numéros réels** (Amendement (pré-vol J9/J10, C2)) : relevés dans la colonne « Libre après J9 » de J9a (les blocs de J9
finissent là, jamais repris) : `Request` 216, `Response` 109, `Event` 35, `AppCommand` 25, migration `0015`. La tâche 1
vérifie qu'aucun n'est pris (Step 0).

| Message ou ressource | J10a | J10b | J10c | J10d | J10e | Libre après J10 |
|---|---|---|---|---|---|---|
| `Request` (oneof de `daemon.proto`) | 216…235 | 236…253 | 254…259 | 260…267 | 268…275 | 276 |
| `Response` (oneof) | 109…116 | 117…121 | 122…123 | 124…127 | 128…131 | 132 |
| `Event` (oneof) | 35 `orch_changed`, 36 réserve | — | 37 `activity_changed` | — | 38 `trackers_changed` | 39 |
| `AppCommand` (`cli.proto`, variantes du `oneof kind`) | 25 `run_show` | — | 26 réserve | — (page `tasks` par `PageOpen` de J8a) | — | 27 |
| `AgentSend` (`agent.proto`, J6e : 1–8) | 9 `sender` | — | — | — | — | 10 |
| `ChatSend` (`chat.proto`, J7a : 1–4) | 5 `sender` | — | — | — | — | 6 |
| `WorkspaceCreate` (`worktree.proto`) | 23 `no_parent` | — | — | — | — | 24 |
| `Workspace` (`project.proto`) | — | 54 `created_by_dispatch` | — | — | — | 55 |
| `OperationResult` (`worktree.proto`) | — | 11 `dispatch_id` | — | — | — | 12 |
| `CleanupPolicy` (`upkeep.proto`, J5e : 1–8) | — | 9 `orchestration_worker_days` (Amendement (pré-vol J9/J10, C9)) | — | — | — | 10 |
| Messages de `orchestration.proto` | crée les siens, champs 1–19 | crée les siens ; champs 20–29 des messages J10a | crée les siens ; champs 30–39 des messages J10a/J10b | — | — | — |
| Messages de `tasks.proto` | — | — | — | crée le fichier et les siens, champs 1–19 | crée les siens ; champs 20–29 des messages J10d | — |
| Migration | `crates/nyris-daemon/migrations/0015_orchestration.sql`, **toutes** les tables de J10 | aucune | aucune | aucune | aucune | `0016` |
| Capacité | `orchestration.v1` (`CAP_ORCHESTRATION`) | `orchestration.workers.v1` (`CAP_ORCH_WORKERS`) | `activity.v1` (`CAP_ACTIVITY`) | `tasks.v1` (`CAP_TASKS`) | `trackers.v1` (`CAP_TRACKERS`) | — |

**Requêtes, réponses et événement de J10a** : `Request` 216 `orch_run_create`, 217 `orch_run_use`, 218 `orch_run_list`,
219 `orch_run_get`, 220 `orch_task_create`, 221 `orch_task_list`, 222 `orch_task_update`, 223 `orch_send`, 224
`orch_check`, 225 `orch_reply`, 226 `orch_inbox`, 227 `orch_ask`, 228 `orch_gate_create`, 229 `orch_gate_resolve`, 230
`orch_gate_list`, 231 `orch_request_get`, 232 `orch_reset`, 233 `workspace_ps` (234, 235 libres) ; `Response` 109
`orch_receipt`, 110 `orch_runs`, 111 `orch_tasks`, 112 `orch_messages`, 113 `orch_gates`, 114 `workspace_ps_result`
(115, 116 libres) ; `Event` 35 `orch_changed`.

**Règles de la table** (celles de J8a) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le
signale, il ne déborde jamais sur le bloc d'un autre ; chaque plan écrit ses messages dans sa section commentée ; si un
numéro est pris à une fusion, la tâche 1 du plan renumérote dans son bloc et met à jour **cette** table avant tout le
reste. À la fusion de deux plans parallèles (J10b ∥ J10d, J10c ∥ J10e), le second fusionné garde les lignes des deux
dans `daemon.proto`, `crates/nyris-cli/src/main.rs`, `rail.rs` et `commands.rs` (règle de J6, spec §7).

## Règles du coordinateur (identité, consentement)

0. **L'identité vient du démon, le jeton la confirme.** J8a (règle 0) trouve le terminal du pair par l'ascendance ;
   J10a y ajoute le chat (pid du processus du chat parmi les ancêtres du pair, départ comparé). `Caller.terminal_id` ou
   `Caller.chat_id` différent de ce que voit le démon, ou jeton dont l'empreinte n'est pas celle de ce terminal ou de ce
   chat → `bad_agent_token`. Jeton absent → `external`. Propriétaire : **tâche 3**.
1. **Humain = déclaré par la CLI et permis par le démon.** `Caller.human` ne compte qu'avec `caller_human_possible`
   (J8a) ; il est tenu pour faux pour un chat et dans un terminal marqué. Une connexion `Desktop` effective est humaine.
   Propriétaire : **tâche 3**.
2. **Gestes « humain seulement » liés à une empreinte.** Venus d'une connexion non `Desktop`, ils exigent
   `Confirmations::take(conn.id, &method)` (J8a T9 : `ConfirmHuman` dans l'app, oui lié à l'empreinte de la requête
   exacte, usage unique). La CLI y arrive par `consent::confirm`. `--yes` n'y suffit jamais. En J10a : résoudre une porte
   `--human`, prendre une exécution dont le coordinateur est un agent vivant, `reset --all`. `describe` (J8a) rédige leur
   résumé. Propriétaire : **tâche 7**. J10b (accès complet, adoption) et J10e (sources) suivent la même règle.
3. **Aucun texte d'agent n'arrive sans son expéditeur.** Courrier, réveil, `agent send` (J8b) : en-tête d'expéditeur ;
   vers un agent en accès complet ou `bypassPermissions` (règle 7 de J8b, `message::is_full_access`), l'encadré
   « Contenu non fiable (autre agent) » sous l'en-tête. Propriétaire : **tâches 3 et 5**.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 5 → 6 → 7 ∥ voie C : 8 → 9 → 10) → 11.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{orchestration.proto,daemon.proto,agent.proto,chat.proto,worktree.proto,cli.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, migration, `tests/db.rs` |
| 2 | **D** (démon, runtime) | 3–7 | `nyris-runtime/src/{orch.rs,lib.rs}`, `nyris-daemon/src/{orch/*,db/orch.rs,peer.rs,assist/send.rs,agents/message.rs,chat/*,confirm.rs,server.rs,lib.rs}`, `nyris-app/src/notify.rs` (T6), `tests/orch.rs` |
| 2 | **C** (CLI) | 8–10 | `nyris-cli/src/{orchestration.rs,workspace.rs,main.rs,output.rs}`, `nyris-cli/guides/nyris-orchestration/`, `nyris-runtime/{src/bundled_skills.rs,skills/nyris-orchestration/SKILL.md}`, `nyris-cli/tests/*`, `nyris-daemon/src/{orch/ps.rs,projects/create.rs}` (T9) |
| 3 | seule | 11 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- La voie C se teste sur faux démon jusqu'à la fusion de D ; T9 touche le démon (`ps.rs`, lignée) mais aucun fichier
  de la voie D. Deux agents lourds au plus ; en série, l'ordre 1 à 11 vaut tel quel.

**Fichiers que J10a crée :** `proto/nyris/v1/orchestration.proto` ; `crates/nyris-runtime/src/orch.rs`,
`crates/nyris-runtime/skills/nyris-orchestration/SKILL.md` ; `crates/nyris-daemon/src/orch/{mod.rs,caller.rs,runs.rs,
mail.rs,wake.rs,gates.rs,authority.rs,receipts.rs,ps.rs}`, `crates/nyris-daemon/src/db/orch.rs`,
`crates/nyris-daemon/migrations/0015_orchestration.sql`, `crates/nyris-daemon/tests/orch.rs` ;
`crates/nyris-cli/src/orchestration.rs`, `crates/nyris-cli/guides/nyris-orchestration/{index,coordinator,messaging,
workers,recovery,teardown,delegation}.md`, `crates/nyris-cli/tests/orchestration.rs`.

## Global Constraints

**Protocole et données**
- Numéros : la table ci-dessus. « Protocole additif, deux fichiers neufs importés par `daemon.proto` :
  `proto/nyris/v1/orchestration.proto` et `proto/nyris/v1/tasks.proto`. Cinq capacités, une par plan. » Sans
  `orchestration.v1`, la CLI refuse avec la phrase de J8a : « Ce démon ne gère pas orchestration.v1 : l'arrêter (nyris
  daemon stop) pour lancer la version installée » (`need_cap`).
- « Une seule migration pour tout J10, numéro suivant celle de J9. » Écritures par la `WriteGate` (`mutates()` de
  `server.rs`). Aucun secret en base.
- Codes d'erreur de J10a (anglais côté démon, texte français côté CLI) : `run_not_found`, `task_not_found`,
  `task_cycle`, `not_in_run`, `not_run_coordinator`, `caller_unknown`, `group_needs_run`, `mail_too_large`,
  `gate_human_only` (sortie 3), `placement_unsupported` ; réutilisés : `bad_agent_token` (J6), `confirmation_required`
  (sortie 3), `term_send_refused` (J8), `wait_timeout` (sortie 124, J8a).

**Sortie de la CLI** (J8 décision 4, spec §3) : « Objets JSON nus (pas d'enveloppe `{"ok", "result"}`), champs
seulement ajoutés, erreurs sur stderr, codes 0, 1, 2, 3 (toute confirmation ou approbation humaine), 124 (seul
`--timeout` d'une attente). » La requête courte s'arrête à 5 s (`within`, J8a) ; `check --wait` et `ask --wait`
attendent sur les événements, `--timeout` « défaut 600 s, 1 800 s au plus ».

**Consentement** : règles du coordinateur ci-dessus ; « un message d'agent n'est jamais une confirmation : le guide le
dit et le démon ne lit ni `--yes` ni empreinte dans un corps de message ».

**Valeurs d'Orca** (créditées) : type de message par défaut `status` ; « le statut ne réveille pas » sauf avec
`--thread-id` ; corps de 64 Kio au plus ; note de 500 caractères ; consigne de 32 000 caractères ; reçus gardés 24 h ;
pointeur de réveil (pas le corps) ; « never send acknowledgements ».

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; au plus deux agents lourds ;
  aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; aucune commande réseau.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`. Tests au démon réel avec
  `NYRIS_REQUIRE_DAEMON_TESTS=1`, attente d'un état réel (jamais de `sleep` fixe), délais par horloge simulée.
- Portes par tâche : `cargo fmt --all` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
  quand le démon change : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets
  -- -D warnings`.
- Les tests de la CLI retirent `CLAUDECODE`, `CODEX_SANDBOX*`, `NYRIS_TERMINAL_ID`, `NYRIS_WORKSPACE_ID`,
  `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`, `NO_COLOR` de l'environnement du binaire testé.
- Interface en français ; ambre `#e0a458` réservé au focus, au non-lu, au setup en cours et à la ligne de dépôt.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.
- Aucun code GPL lu ; Orca seulement dans son clone MIT.

## Review Focus

1. **Un travailleur qui se donne raison** : `gate-resolve` de la porte qui bloque sa propre tâche, `run-use` de son
   exécution, `task-update --status completed` de sa tâche, `reset --all --yes` : refusés (`not_run_coordinator`,
   sortie 3). → tâche 7 (`orch_authority`).
2. **Un agent qui se fait passer pour un autre** : `NYRIS_TERMINAL_ID` d'un autre terminal avec son propre jeton, jeton
   d'un autre terminal, `NYRIS_CHAT_ID` d'un chat dont le pid n'est pas parmi ses ancêtres, `Caller.human` vrai depuis
   un terminal marqué : `bad_agent_token` ou principal non humain. → tâche 3 (`caller_rules`, `forged_caller_refused`).
3. **Le réveil qui colle dans l'invite que l'humain écrit, ou se perd** : frappe dans les 3 s, autre envoi en attente
   (J5b, J7f), attente de J6e expirée à 30 min, démon redémarré avec du non-lu : pointeur différé ou réarmé, jamais
   doublé. → tâche 6 (`orch_wake_pointer`).
4. **Deux agents qui se remercient sans fin** : 21ᵉ message d'une même paire dans l'heure → gardé sans réveil. → tâche 6
   (`wake_cap_per_pair`).
5. **Une relance après délai qui double l'effet** : même `--retry-request` deux fois, l'une pendant que l'autre tourne →
   un seul effet, même reçu ; reçu `pending` après un redémarrage → `outcome_unknown`. → tâche 5 (`orch_retry_request`,
   `receipt_pending_after_restart`).

---

### Task 1 : contrat `orchestration.proto` (blocs J10a), capacité, codes, `Caller`, champs partagés, client (seule)

**Files :** Create `proto/nyris/v1/orchestration.proto` ; Modify `proto/nyris/v1/{daemon.proto,agent.proto,chat.proto,
worktree.proto,cli.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes : `Error` (`worktree.proto`), `require` du client, `ClientCaps`, `CAPABILITIES`, `dispatch`, `mutates`.
- Produces :
  - `orchestration.proto` (`package nyris.v1` ; en-tête : capacités des trois sections, crédit Orca, règle des blocs) :
    - `Caller { string terminal_id = 1; string chat_id = 2; string token = 3; bool human = 4; }` ;
    - `enum PrincipalKind { PRINCIPAL_KIND_UNSPECIFIED = 0; PRINCIPAL_HUMAN = 1; PRINCIPAL_AGENT = 2;
      PRINCIPAL_PROCESS = 3; PRINCIPAL_EXTERNAL = 4; PRINCIPAL_NYRIS = 5; }` ; `Sender { PrincipalKind kind = 1; string
      agent = 2; string terminal_id = 3; string chat_id = 4; string label = 5; string workspace_name = 6; bool gone =
      7; }` (`label` : titre de l'onglet, sinon 6 premiers signes de l'identifiant) ;
    - `enum OrchTaskStatus { ORCH_TASK_STATUS_UNSPECIFIED = 0; ORCH_PENDING = 1; ORCH_READY = 2; ORCH_DISPATCHED = 3;
      ORCH_COMPLETED = 4; ORCH_FAILED = 5; ORCH_BLOCKED = 6; }` ;
    - `OrchRun { string id = 1; string objective = 2; Sender coordinator = 3; string workspace_id = 4; int64
      created_at = 5; int64 closed_at = 6; uint32 open_tasks = 7; }` ;
    - `OrchTask { string id = 1; string run_id = 2; string title = 3; string spec = 4; repeated string deps = 5; string
      parent_id = 6; OrchTaskStatus status = 7; string result = 8; string note = 9; int64 note_at = 10; int64
      created_at = 11; int64 updated_at = 12; string item_ref = 13; }` ;
    - `OrchMessage { string id = 1; string run_id = 2; Sender from = 3; string to = 4; string type = 5; string subject
      = 6; string body = 7; string thread_id = 8; string task_id = 9; string dispatch_id = 10; int64 created_at = 11;
      int64 handled_at = 12; repeated string files_modified = 13; string report_path = 14; string outcome = 15; }` ;
    - `OrchGate { string id = 1; string task_id = 2; string run_id = 3; string question = 4; repeated string options =
      5; bool human_only = 6; string status = 7 /* open | resolved */; string resolution = 8; Sender resolved_by = 9;
      int64 created_at = 10; int64 resolved_at = 11; }` ;
    - requêtes (chacune `Caller caller = 1;`, et `string request_id = 2;` pour celles qui changent l'état) :
      `OrchRunCreate { …; string objective = 3; }`, `OrchRunUse { …; string run_id = 3; }`, `OrchRunList { Caller caller
      = 1; bool current_only = 2; bool include_closed = 3; }`, `OrchRunGet { Caller caller = 1; string run_id = 2; }`,
      `OrchTaskCreate { …; string run_id = 3; string title = 4; string spec = 5; repeated string deps = 6; string
      parent_id = 7; string item_ref = 8; }`, `OrchTaskList { Caller caller = 1; string run_id = 2; repeated
      OrchTaskStatus statuses = 3; bool ready = 4; }`, `OrchTaskUpdate { …; string task_id = 3; OrchTaskStatus status = 4;
      optional string result = 5; optional string note = 6; }`, `OrchSend { …; string to = 3; string type = 4; string
      subject = 5; string body = 6; string thread_id = 7; string task_id = 8; string dispatch_id = 9; repeated string
      files_modified = 10; string report_path = 11; bool interrupt = 12; Delivery delivery = 13; string outcome = 14; }`
      (`enum Delivery { DELIVERY_QUEUE = 0; DELIVERY_IMMEDIATE = 1; }`), `OrchCheck { Caller caller = 1; bool peek = 2;
      bool all = 3; }`, `OrchReply { …; string message_id = 3; string body = 4; }`, `OrchInbox { Caller caller = 1; string
      run_id = 2; string terminal_id = 3; uint32 limit = 4; bool full = 5; }`, `OrchAsk { …; string question = 3;
      repeated string options = 4; string task_id = 5; string dispatch_id = 6; }`, `OrchGateCreate { …; string task_id =
      3; string question = 4; repeated string options = 5; bool human_only = 6; }`, `OrchGateResolve { …; string gate_id
      = 3; string resolution = 4; }`, `OrchGateList { Caller caller = 1; string task_id = 2; string status = 3; string
      run_id = 4; }`, `OrchRequestGet { Caller caller = 1; string request_id = 2; }`, `OrchReset { …; ResetScope scope =
      3; }` (`enum ResetScope { RESET_MINE = 0; RESET_TASKS = 1; RESET_MESSAGES = 2; RESET_ALL = 3; }`),
      `WorkspacePs { Caller caller = 1; int64 since_ms = 2; uint32 limit = 3; bool agent_wait = 4; }` ;
    - réponses : `enum ReceiptState { RECEIPT_STATE_UNSPECIFIED = 0; RECEIPT_COMPLETED = 1; RECEIPT_PENDING = 2;
      RECEIPT_OUTCOME_UNKNOWN = 3; RECEIPT_ABSENT = 4; }` ; `OrchReceipt { string request_id = 1; ReceiptState state = 2;
      string run_id = 3; string task_id = 4; string message_id = 5; string gate_id = 6; string dispatch_id = 7;
      repeated string next = 8; bool woke = 9; bool interrupted = 10; string command = 11; }` ; `OrchRuns { repeated
      OrchRun runs = 1; string current_run_id = 2; }` ; `OrchTasks { repeated OrchTask tasks = 1; }` ; `OrchMessages {
      repeated OrchMessage messages = 1; }` ; `OrchGates { repeated OrchGate gates = 1; }` ; `PsAgent { string
      terminal_id = 1; string chat_id = 2; string agent = 3; string state = 4; string last_asked = 5; string last_said
      = 6; string waiting = 7; }` ; `PsWorkspace { string workspace_id = 1; string name = 2; string project_name = 3;
      string linked_review = 4; string linked_issue = 5; string run_id = 6; string task_id = 7; int64 last_active_at =
      8; repeated PsAgent agents = 9; }` ; `WorkspacePsResult { repeated PsWorkspace workspaces = 1; }` ;
    - événement : `OrchChanged { repeated string run_ids = 1; repeated string mailboxes = 2; uint32 human_unread = 3;
      Sender latest_from = 4; string latest_subject = 5; }`.
  - `daemon.proto` : `import "nyris/v1/orchestration.proto";` ; oneofs aux numéros de la table.
  - `agent.proto` : `AgentSend.sender = 9` (`Sender`) ; `chat.proto` : `ChatSend.sender = 5` ; `worktree.proto` :
    `WorkspaceCreate.no_parent` (`bool`, numéro de la table) ; `cli.proto` : `AppCommand` gagne `RunShow run_show`
    (`RunShow { string run_id = 1; }`) au numéro de la table. Imports ajoutés en tête, par ordre alphabétique.
  - `nyris-protocol/src/lib.rs` : `pub const CAP_ORCHESTRATION: &str = "orchestration.v1";`.
  - `client.rs` : une méthode par requête, nom en snake_case de la requête (`orch_run_create(&self, req:
    v1::OrchRunCreate) -> Result<v1::OrchReceipt, ClientError>`, … `workspace_ps(&self, req: v1::WorkspacePs) ->
    Result<v1::WorkspacePsResult, ClientError>`), chacune `require(CAP_ORCHESTRATION)` (`unsupported` local sinon,
    rien envoyé). Un client `Cli` annonce la capacité (il s'abonne à `OrchChanged` pour les attentes).
  - `server.rs` : `CAPABILITIES` gagne `CAP_ORCHESTRATION` ; `mutates()` gagne les requêtes qui portent `request_id` ;
    bras du bloc J10a qui rendent `unsupported` (« not yet ») jusqu'aux tâches 3 à 9.
- [ ] **Step 0 : numéros libres.** (Amendement (pré-vol J9/J10, C2) : la table porte déjà les nombres.) `grep -n` de
  chaque numéro J10 dans `daemon.proto`, `agent.proto` (`AgentSend` 9), `chat.proto` (`ChatSend` 5), `worktree.proto`
  (`WorkspaceCreate` 23), `cli.proto` (`AppCommand` 25) → aucun pris. Sinon : renuméroter dans le bloc, réécrire la
  table de ce fichier, puis continuer.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `orch_messages_roundtrip` (`OrchSend` avec `files_modified` à deux chemins et `Caller {
    terminal_id: "t1", token: "x", human: false }` ; `OrchReceipt` à `next` de deux lignes ; `WorkspacePsResult` à
    deux agents → décodés à l'identique) ; `agent_send_without_sender_reads` (un `AgentSend` de J6e encodé →
    `sender == None`).
  - `client.rs` : `orch_methods_need_cap` (faux démon sans la capacité → `unsupported`, aucune trame reçue).
  - `server.rs` : `hello_ack_announces_orchestration` ; `orch_writes_go_through_gate` (`mutates` vrai pour `OrchSend`,
    faux pour `OrchCheck` avec `peek`… et pour `OrchCheck` sans `peek` : vrai, il marque).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  orch_ agent_send_without hello_ack_announces` → FAIL.
- [ ] **Step 3 :** écrire le proto, la constante, les méthodes et les bras.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace et clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : orchestration.proto, blocs de J10a, table des numéros de J10 ».

### Task 2 : migration de J10 (toutes les tables) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0015_orchestration.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(15, include_str!(…))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `chats` (J7a), `workspaces` (J3a), `terminals` (J2a) ; `PRAGMA foreign_keys = ON`.
- Produces (spec §5.21 ; dates en millisecondes Unix ; identifiants préfixés : `run_`, `task_`, `d-`, `msg_`, `gate_`,
  `appr_`, `act_`, `src_`) :
  - `orch_runs (id TEXT PRIMARY KEY, objective TEXT NOT NULL, coordinator_kind TEXT NOT NULL CHECK (coordinator_kind IN
    ('human','agent','process','external')), coordinator_id TEXT NOT NULL, workspace_id TEXT REFERENCES workspaces(id)
    ON DELETE SET NULL, created_at INTEGER NOT NULL, closed_at INTEGER)` (`coordinator_id` : `terminal:<id>`,
    `chat:<id>` ou `human`) ;
  - `orch_tasks (id TEXT PRIMARY KEY, run_id TEXT NOT NULL REFERENCES orch_runs(id) ON DELETE CASCADE, title TEXT NOT
    NULL, spec TEXT NOT NULL, deps TEXT NOT NULL DEFAULT '[]', parent_id TEXT REFERENCES orch_tasks(id) ON DELETE SET
    NULL, status TEXT NOT NULL, result TEXT, note TEXT, note_at INTEGER, item_ref TEXT, created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL)` + index `(run_id, status)` ;
  - `orch_dispatches (id TEXT PRIMARY KEY, task_id TEXT NOT NULL REFERENCES orch_tasks(id) ON DELETE CASCADE, run_id
    TEXT NOT NULL REFERENCES orch_runs(id) ON DELETE CASCADE, retry_of TEXT, chain_failures INTEGER NOT NULL DEFAULT 0,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('terminal','chat')), target_id TEXT NOT NULL, workspace_id TEXT,
    agent TEXT NOT NULL, model TEXT, effort TEXT, permission TEXT NOT NULL, surface TEXT, preamble TEXT, depth INTEGER NOT NULL, keep_open INTEGER
    NOT NULL DEFAULT 0, state TEXT NOT NULL, stop_reason TEXT, outcome TEXT, report TEXT, report_path TEXT,
    files_modified TEXT, auto_release_at INTEGER, released_at INTEGER, started_at INTEGER NOT NULL, settled_at
    INTEGER)` + index `(run_id, state)`, `(target_kind, target_id)` (`surface`, `preamble` : Amendement (pré-vol J9/J10,
    C11), écrits par J10b T2/T3, lus par `OrchBrief` et `resume_after_trust`) ;
  - `orch_messages (id TEXT PRIMARY KEY, run_id TEXT REFERENCES orch_runs(id) ON DELETE CASCADE, from_kind TEXT NOT
    NULL, from_id TEXT NOT NULL, to_address TEXT NOT NULL, type TEXT NOT NULL, subject TEXT NOT NULL, body TEXT NOT NULL,
    thread_id TEXT, task_id TEXT, dispatch_id TEXT, files_modified TEXT, report_path TEXT, outcome TEXT, created_at
    INTEGER NOT NULL, handled_at INTEGER)` + index `(to_address, handled_at, created_at)` ;
  - `orch_gates (id, task_id → orch_tasks CASCADE, run_id → orch_runs CASCADE, question, options DEFAULT '[]',
    human_only INTEGER NOT NULL, status TEXT NOT NULL, resolution, resolved_by, created_at, resolved_at)` ;
  - `orch_approvals (id, dispatch_id → orch_dispatches CASCADE, prompt_ref TEXT NOT NULL, summary TEXT NOT NULL,
    reason TEXT NOT NULL, state TEXT NOT NULL CHECK (state IN ('proposed','allowed','denied','expired')), created_at,
    answered_at)` ;
  - `orch_requests (request_id TEXT PRIMARY KEY, caller TEXT NOT NULL, command TEXT NOT NULL, result TEXT, created_at
    INTEGER NOT NULL)` (`result` NULL = `pending`) ;
  - `activity_events (id TEXT PRIMARY KEY, kind TEXT NOT NULL, workspace_id TEXT, terminal_id TEXT, chat_id TEXT,
    run_id TEXT, dispatch_id TEXT, approval_id TEXT, gate_id TEXT, agent TEXT, title TEXT NOT NULL, needs_human
    INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, read_at INTEGER, cleared_at INTEGER)` + index
    `(created_at)` (colonnes lues par J10c T1) ;
  - `tracker_sources (id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('linear','jira_cloud','jira_dc')), label
    TEXT NOT NULL, base_url TEXT, email TEXT, token_env TEXT NOT NULL CHECK (token_env GLOB '[A-Z_]*'), cloud_id TEXT,
    hidden INTEGER NOT NULL DEFAULT 0, status_sync TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL)` ;
  - `ALTER TABLE chats ADD COLUMN agent_token_hash BLOB` ; `ALTER TABLE workspaces ADD COLUMN created_by_dispatch TEXT`.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j10_tables` (`PRAGMA table_info` de chaque table → colonnes
  exactement celles ci-dessus, dans l'ordre ; `chats.agent_token_hash` et `workspaces.created_by_dispatch` NULL pour une
  ligne d'avant) ; `migration_from_j9_upgrades` (base à la version de J9 avec un chat et un espace → ouverte → version
  J10, lignes intactes) ; `run_delete_cascades` (exécution supprimée → tâches, affectations, messages, portes partis) ;
  `tracker_token_env_checked` (`token_env = 'lower'` → refusé).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire la migration, l'enregistrer.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : migration de J10, toutes les tables ».

### Task 3 : expéditeurs — jeton des chats, appelant, en-tête sur `AgentSend`, `ChatSend` et `agent send` (voie D)

**Files :** Create `crates/nyris-runtime/src/orch.rs` (partie « expéditeur »), `crates/nyris-daemon/src/orch/{mod.rs,
caller.rs}` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{peer.rs,assist/send.rs,
agents/message.rs,chat/mod.rs,db.rs,server.rs,lib.rs}`, les trois adaptateurs de chat (`process::spawn` de J7a, J7c,
J7e), `crates/nyris-app/src/chat/` (puce d'expéditeur) ; Test : `#[cfg(test)]` de `orch.rs`, `caller.rs`,
`crates/nyris-daemon/tests/orch.rs`, `tests/chat.rs` (J7a), `tests/agent_message.rs` (J8b).

**Interfaces :**
- Consumes : `ConnHandle.{kind, peer}`, `PeerIdentity`, `proc::ancestry` (J8a T4) ; `guard::human_possible`,
  `Terminals::is_marked` (J8a T3) ; `Db::agent_token_hash` (J6a) ; `token.rs` (aléa du jeton) ; `SpawnSpec.extra_env`
  (J7a) ; `Sender::send` (J6e), `message::{deliver, screen, frame, is_full_access}` (J8b) ; `wrap_untrusted_as` (J8b).
- Produces :
  - runtime `orch.rs` : `pub fn sender_header(s: &v1::Sender) -> Option<String>` (pur) : agent → « [Nyris] Message de
    <Agent> · <terminal|chat> <label> · espace <nom> » ; `process` → « [Nyris] Message d'un processus · terminal <label> » ;
    `external` → « [Nyris] Message d'un processus externe » ; `nyris` → « [Nyris] Message de Nyris » ; `human` → `None`.
    `<Agent>` = nom d'affichage du catalogue de J6a (`Claude`, `Codex`…). `pub fn with_header(s: &v1::Sender, text:
    &str) -> String` (en-tête, saut de ligne, texte ; inchangé pour `human`).
  - `db.rs` : `Db::chat_set_token_hash(&self, chat_id: &str, hash: &[u8; 32])`, `Db::chat_token_hash(&self, chat_id) ->
    rusqlite::Result<Option<[u8; 32]>>`.
  - chats : chaque lancement de processus de chat pose `NYRIS_CHAT_ID=<id>` et `NYRIS_AGENT_TOKEN=<32 hex>` (128 bits,
    neuf à chaque processus) dans `extra_env`, empreinte SHA-256 rangée ; le registre `Chats` garde `(pid, départ)` du
    processus (`Chats::hosted(&self) -> HashMap<u32, (u64, String)>`). Les autres `NYRIS_*` restent retirées.
  - `peer.rs` : `PeerIdentity` gagne `chat_id: Option<String>` ; `classify` reçoit aussi les chats hébergés (premier
    maillon d'un chat → `chat_id`, remontée arrêtée).
  - `orch/caller.rs` :
    - `pub(crate) enum Principal { Human, Agent { target: Target, agent: String }, Process { terminal: String },
      External, Nyris }` ; `pub(crate) enum Target { Terminal(String), Chat(String) }` ;
    - `pub(crate) fn resolve(state: &State, conn: &ConnHandle, c: &v1::Caller) -> Result<Principal, v1::Error>` (règles
      0 et 1 du coordinateur) : `Desktop` effectif → `Human` ; `c.human` et `human_possible` et pair hors chat et
      terminal non marqué → `Human` ; terminal ou chat du pair connu : `c.terminal_id`/`c.chat_id` non vides et
      différents → `bad_agent_token` ; `c.token` vide → `External` ; empreinte différente → `bad_agent_token` ; chat →
      `Agent` (agent du chat) ; terminal → `Agent` si J6 y voit un agent ou `peer.agent_ancestor`, sinon `Process` ; pair
      hors de tout terminal et chat avec un jeton → `bad_agent_token` ;
    - `pub(crate) fn sender_of(state: &State, p: &Principal) -> v1::Sender` (libellé, espace, `gone` si fermé) ;
    - `pub(crate) fn key(p: &Principal) -> String` (`human`, `terminal:<id>`, `chat:<id>`, `external`, `nyris`).
  - `assist/send.rs` : `compose` met `with_header(sender, …)` en tête du texte collé quand `AgentSend.sender` est posé
    (l'encadré non fiable, s'il y en a un, vient sous l'en-tête) ; `Sender::send` refuse un `sender` posé par une
    connexion non `Desktop` hors du démon lui-même (champ effacé : le démon le pose, jamais le client).
  - `agents/message.rs` (J8b) : `deliver` résout l'appelant par `resolve` et pose `sender` sur l'`AgentSend` ou le
    `ChatSend` ; **aucun `not_in_run`** (spec décision 26, coût) ; l'encadré de J8b reste tel quel (règle 3).
  - chat : `ChatSend.sender` posé → texte envoyé = `with_header(…)` ; l'app (vue `chat` de J7a) rend une ligne d'en-tête
    `[Nyris] Message …` en tête d'un message utilisateur comme une puce d'expéditeur (icône d'agent + texte), pas en
    texte brut. `// ponytail:` puce tirée du texte ; un champ d'historique si un faux en-tête tapé par l'humain gêne.
  - J8b `note reply` : l'auteur d'un chat devient `agent:chat:<id>` (report de J8b, règle 8).
- [ ] **Step 1 : tests rouges** :
  - runtime `orch.rs` : `sender_header_texts` (golden des cinq sortes, exactement les textes ci-dessus).
  - `caller.rs` : `caller_rules` (table : `Desktop` → `Human` ; humain déclaré et possible → `Human` ; humain déclaré
    dans un terminal marqué → pas `Human` ; humain déclaré depuis un chat → pas `Human` ; jeton juste, agent vu →
    `Agent` ; sans agent → `Process` ; jeton absent → `External` ; jeton faux → `bad_agent_token` ; `terminal_id`
    déclaré ≠ ascendance → `bad_agent_token`).
  - `tests/orch.rs` (démon réel) : `forged_caller_refused` (enfant lancé dans le terminal A qui présente le jeton de B
    et `terminal_id` B → `bad_agent_token`) ; `chat_identity_by_ancestry` (faux pair JSON-lines de J7a dont l'enfant
    appelle avec `NYRIS_CHAT_ID` et son jeton → `Agent { Chat }` ; même jeton depuis un processus hors du chat →
    `bad_agent_token`).
  - `tests/chat.rs` : `chat_children_env` (J7a, amendé) — `NYRIS_CHAT_ID` égal à l'identifiant, `NYRIS_AGENT_TOKEN` de 32
    hexadécimaux, empreinte égale à `chats.agent_token_hash`, deux lancements → deux jetons ; aucune autre `NYRIS_*` que
    `NYRIS_CLI`, `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`.
  - `tests/agent_message.rs` (J8b) : `agent_send_carries_header` (agent Codex du terminal A → `agent send` vers B : le
    faux agent de B lit d'abord la ligne « [Nyris] Message de Codex · terminal … ») ; `agent_send_not_scoped` (vers un
    agent hors de toute exécution → livré).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 sender_header caller_rules
  forged_caller chat_identity chat_children_env agent_send_carries agent_send_not_scoped` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; J6d `no_nyris_env_in_server`, J6e `generation_cannot_act`, J7a
  `child_env_has_no_nyris_vars` verts sans changement ; clippy Windows du démon.
- [ ] **Step 5 :** commit « expéditeurs : jeton des chats, appelant prouvé, en-tête des messages d'agent ».

### Task 4 : exécutions et tâches — graphe, prêtes, cycles, notes, clôture à 30 jours (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/runs.rs`, `crates/nyris-daemon/src/db/orch.rs` ; Modify
`crates/nyris-runtime/src/orch.rs` (partie « graphe »), `crates/nyris-daemon/src/{orch/mod.rs,server.rs}` ; Test :
`#[cfg(test)]` de `orch.rs` (runtime), `runs.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : `Principal`, `resolve`, `key` (tâche 3) ; tables (tâche 2) ; `WriteGate`.
- Produces :
  - runtime `orch.rs` : `pub const SPEC_MAX: usize = 32_000;` `pub const NOTE_MAX: usize = 500;` ;
    `pub struct Node { pub id: String, pub deps: Vec<String>, pub status: Status, pub open_gate: bool }` (`Status` :
    miroir pur de `OrchTaskStatus`) ; `pub fn has_cycle(nodes: &[Node], new: &Node) -> bool` (le nouveau nœud fermerait
    un cycle, dépendance inconnue comprise comme absente) ; `pub fn effective(nodes: &[Node]) -> Vec<(String, Status)>`
    (une passe en ordre topologique : `pending` → `ready` quand toutes les dépendances sont `completed` et aucune porte
    ouverte ; porte ouverte → `blocked` ; une dépendance `failed` laisse la tâche `pending`, Orca).
  - `db/orch.rs` : lectures et écritures des tables `orch_*` (`run_insert`, `run_get`, `runs_of(coordinator_id)`,
    `task_insert`, `tasks_of(run_id)`, `task_set_status`, `task_set_note`, `runs_close_idle(before_ms) -> usize`) ; une
    transaction par mutation.
  - `orch/runs.rs` :
    - `run_create(state, p: &Principal, objective: &str) -> Result<v1::OrchRun, v1::Error>` (coordinateur = appelant,
      `workspace_id` = espace de son terminal ou chat ; la rend courante : courante = la plus récente non close qu'il
      coordonne) ;
    - `run_current(state, p) -> Option<String>` (coordinateur : sa plus récente ; travailleur : l'exécution de son
      affectation vivante, J10b) ; `run_list(state, p, include_closed) -> v1::OrchRuns` ; `run_get(state, id)` ;
    - `task_create(state, p, req: &v1::OrchTaskCreate) -> Result<v1::OrchTask, v1::Error>` : exécution vide → courante
      de l'appelant, sinon `run_not_found` ; consigne > 32 000 → `invalid_argument` ; dépendance hors de l'exécution →
      `task_not_found` ; `has_cycle` → `task_cycle` ; `item_ref` non vide → `unsupported` (« J10b ») ;
    - `task_list(state, req) -> v1::OrchTasks` (statut effectif, `ready` filtre) ; `task_note(state, p, id, note)` (le
      travailleur de la tâche seulement, J10b ; d'ici là le coordinateur ; > 500 → tronquée ; jamais de réveil) ;
    - `close_idle_runs(state, now_ms)` au démarrage : exécutions sans tâche ouverte depuis 30 jours → `closed_at` ; une
      exécution close refuse toute écriture (`run_not_found`, « run is closed »).
  - `server.rs` : bras `orch_run_create`, `orch_run_list`, `orch_run_get`, `orch_task_create`, `orch_task_list` ;
    `orch_task_update` pour `note` seulement (le statut passe par la tâche 7) ; chaque écriture publie `OrchChanged {
    run_ids }`.
- [ ] **Step 1 : tests rouges** :
  - runtime : `ready_when_deps_completed` ; `cycle_refused` (`a→b`, `b→c`, nouveau `c→a` → vrai ; auto-dépendance →
    vrai) ; `gate_blocks` ; `failed_dep_stays_pending` ; `diamond_one_pass`.
  - `runs.rs` : `current_is_latest_open` ; `closed_after_30_days` (horloge passée en argument : 30 j + 1 ms sans tâche
    ouverte → close ; une tâche `pending` → reste ouverte).
  - `tests/orch.rs` : `task_create_cycle_is_task_cycle` ; `spec_too_long` (32 001 → `invalid_argument`) ;
    `run_create_by_agent_binds_terminal` (`coordinator.terminal_id` = terminal du pair).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 ready_when cycle_refused gate_blocks failed_dep diamond current_is closed_after task_create_cycle
  spec_too_long run_create_by` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : exécutions et tâches en graphe ».

### Task 5 : courrier — `send`, `check`, `reply`, `inbox`, `ask`, groupes, portée, encadré, reçus (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{mail.rs,receipts.rs}` ; Modify `crates/nyris-runtime/src/orch.rs`
(partie « adresses »), `crates/nyris-daemon/src/{orch/mod.rs,db/orch.rs,server.rs}` ; Test : `#[cfg(test)]` de
`orch.rs`, `mail.rs`, `receipts.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : tâches 3 et 4 ; `message::{is_full_access, frame}` et `wrap_untrusted_as` (J8b) ; `Db::session_current`
  (J6b) ; états de J6 (`AgentStatesGet` en mémoire).
- Produces :
  - runtime `orch.rs` : `pub enum Address { Run(String), Dispatch(String), Terminal(String), Chat(String), All, Idle,
    Agent(String) /* @claude, @codex */, Workspace(String) }` ; `pub fn parse_address(s: &str) -> Result<Address,
    String>` (`run:`, `dispatch:`, `terminal:`, `chat:`, `@all`, `@idle`, `@claude`, `@codex`, `@workspace:<id>` ;
    autre → `Err`) ; `pub const BODY_MAX: usize = 64 * 1024;` ; `pub const TYPES: [&str; 5] = ["status", "message",
    "question", "escalation", "worker_done"];` ; `pub fn wakes(kind: &str, thread_id: &str) -> bool` (`status` sans
    `thread_id` → faux ; le reste → vrai).
  - `orch/receipts.rs` : `pub(crate) async fn once<F>(state, caller_key: &str, request_id: &str, command: &str, run: F)
    -> Result<v1::OrchReceipt, v1::Error>` : reçu `completed` → rejoué tel quel ; `pending` → `RECEIPT_PENDING`
    (rien relancé) ; absent → ligne `pending` posée **avant** l'effet, puis résultat JSON écrit ; même `request_id`
    d'un autre appelant → `invalid_argument` ; Amendement (pré-vol J9/J10, C7) : `run` reçoit un
    marqueur `effect_started()` qu'il appelle juste avant son premier effet (écriture, réveil, création) ; `run` en `Err`
    **avant** ce marqueur (refus, validation, bornes, `confirmation_required`) → la ligne `pending` est retirée et le même
    `request_id` relance la commande ; `Err` **après** → l'échec est rangé comme résultat du reçu et rejoué tel quel
    (jamais un second effet) ; `get(state, caller_key, request_id) -> v1::OrchReceipt` (`absent` si
    inconnu) ; au démarrage : `pending` → `outcome_unknown` ; purge des reçus de plus de 24 h au démarrage et chaque
    heure.
  - `orch/mail.rs` :
    - `send(state, p, req) -> Result<v1::OrchReceipt, v1::Error>` : type vide → `status` ; inconnu → `invalid_argument` ;
      corps > 64 Kio → `mail_too_large` ; `--files-modified`, `--report-path`, `outcome` seulement avec `worker_done`
      (rangés aussi dans l'affectation par J10b) ; groupe sans exécution courante → `group_needs_run` ; groupe = les
      affectations vivantes de l'exécution de l'expéditeur, jamais son coordinateur ; **portée** (non humain) :
      `reachable(state, p, &addr)` faux → `not_in_run` ; `interrupt` d'un non-coordinateur, ou vers une cible qui n'est
      pas une de ses affectations → `not_run_coordinator` ; corps rangé tel quel, `Sender` de l'appelant ; réveil par
      `wake::on_mail` (tâche 6) ;
    - `pub(crate) fn reachable(state, p: &Principal, addr: &v1::…) -> bool` : le graphe de l'exécution de l'appelant
      (son coordinateur, ses affectations et leurs descendants, coordinateurs des exécutions ancêtres) ;
    - `check(state, p, peek, all) -> v1::OrchMessages` : boîte de l'appelant (`terminal:`/`chat:` + `dispatch:` de ses
      affectations vivantes + `run:` des exécutions qu'il coordonne ; humain : `run:` de ses exécutions) ; sans `all`,
      le plus ancien lot non lu (même `thread_id` consécutifs) ; marque `handled_at` sauf `peek` et `all` ;
    - `reply(state, p, message_id, body)` : au `from` du message, même `thread_id` (son `id` s'il n'en avait pas), type
      `message` ; `ask(state, p, req)` : vers le coordinateur de l'affectation de l'appelant (J10b), sinon de son
      exécution courante ; type `question`, `thread_id` neuf, rend tout de suite ;
    - `inbox(state, p, req) -> v1::OrchMessages` (traités, les plus récents d'abord, `limit` défaut 20 ; sans `full`,
      corps coupé à 200 signes) ;
    - texte arrivant à un agent (pointeur ou chat, tâche 6) : vers un agent en accès complet et expéditeur non humain →
      `wrap_untrusted_as("autre agent", …)` sous l'en-tête.
  - `server.rs` : bras `orch_send`, `orch_check`, `orch_reply`, `orch_inbox`, `orch_ask`, `orch_request_get` ; toute
    requête à `request_id` passe par `receipts::once`.
- [ ] **Step 1 : tests rouges** :
  - runtime : `address_forms` (chaque forme ; `@worktree:x` → `Err`) ; `status_rule` (`status` sans fil → faux, avec fil
    → vrai, `question` → vrai).
  - `receipts.rs` : `replay_same_result` ; `other_caller_same_id_refused`.
  - `tests/orch.rs` : `orch_scope` (travailleur simulé par une affectation insérée en base → `send` vers un terminal
    hors de son exécution → `not_in_run` ; vers son coordinateur → livré ; `--interrupt` du travailleur →
    `not_run_coordinator`) ; `group_excludes_coordinator` ; `group_without_run` ; `mail_too_large` (65 537 octets) ;
    `orch_retry_request` (deux `send` de même `request_id`, l'un pendant l'autre → un seul message en base, deux reçus
    égaux) ; `receipt_pending_after_restart` (ligne `pending` posée, démon redémarré → `request-show` rend
    `outcome_unknown`) ; `full_access_target_framed` (destinataire dont `permission_mode` = `bypassPermissions` →
    corps livré sous « Contenu non fiable (autre agent) » ; même message vers un agent par défaut → non encadré).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 address_forms status_rule replay_same other_caller orch_scope group_ mail_too_large orch_retry
  receipt_pending full_access_target` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : courrier, portée, reçus d'idempotence ».

### Task 6 : réveil — pointeur de terminal, chat en file, humain notifié, plafond, `--interrupt` (voie D, touche l'app)

**Files :** Create `crates/nyris-daemon/src/orch/wake.rs` ; Modify `crates/nyris-runtime/src/orch.rs` (texte du
pointeur), `crates/nyris-daemon/src/{orch/{mod.rs,mail.rs},assist/send.rs,terminals/mod.rs,server.rs}`,
`crates/nyris-app/src/{notify.rs,daemon_link.rs}` ; Test : `#[cfg(test)]` de `orch.rs`, `wake.rs`, `notify.rs`,
`tests/orch.rs`.

**Interfaces :**
- Consumes : `Sender::send`, `AgentSendChanged`, `TerminalInfo.pending_send` (J6e) ; `AgentChanged` (J6a) ;
  `ChatSend`, `ChatInterrupt`, `SendMode::{NOW, QUEUE}` (J7a) ; `Change`, `Prefs` de `notify.rs`, `reveal_space`
  (J6c) ; `mail::*` (tâche 5).
- Produces :
  - runtime `orch.rs` : `pub fn pointer_text(unread: u32, last: &v1::Sender) -> String` → « [Nyris] 2 messages non lus,
    dernier de Codex · terminal 3 : lancez "$NYRIS_CLI" orchestration check » (« 1 message non lu » au singulier) ;
    `pub const CHAT_WAKE_MAX: usize = 8_000;` ; `pub const WAKES_PER_HOUR: u32 = 20;` ; `pub const TYPING_QUIET:
    Duration = Duration::from_secs(3);`.
  - `terminals/mod.rs` : `Terminals::last_desktop_input(&self, id: &str) -> Option<Instant>` (posé à chaque
    `TerminalInput` d'une connexion `Desktop` effective).
  - `orch/wake.rs` :
    - `pub(crate) struct Wakes` (dans `Orch`) : pointeurs par terminal (`armed`, `send_id` en vol), budget par paire ;
    - `pub(crate) fn on_mail(state, msg: &v1::OrchMessage)` : `wakes(type, thread)` faux → rien ; destinataire terminal
      → `arm(terminal)` ; chat → `ChatSend { text: with_header(corps) si ≤ 8 000, sinon pointer_text ; mode: QUEUE ;
      sender }` ; humain → `OrchChanged.human_unread` monte ;
    - `pub(crate) fn arm(state, terminal)` puis `try_fire` : part seulement si J6 voit l'agent au repos, aucun envoi en
      attente sur ce terminal (`pending_send` vide ou celui du pointeur), et `last_desktop_input` plus vieux que 3 s
      (sinon nouvel essai à l'échéance) ; envoi `AgentSend { text: pointer_text, submit: true, when_idle: true, kind:
      OTHER, sender: Nyris }` ; un seul pointeur en vol par terminal ; texte recalculé à chaque départ ;
    - réarmement : passage au repos (`AgentChanged`) tant que la boîte a du non-lu ; `AgentSendChanged` `EXPIRED` ou
      `CANCELLED` du pointeur ; démarrage du démon, pour chaque boîte `terminal:` non lue ;
    - `pub(crate) struct Budget` : `allow(&mut self, from: &str, to: &str, now: Instant) -> bool` (fenêtre glissante
      d'une heure, 20 par paire d'agents ; l'humain et `nyris` ne comptent pas) ; refusé → message gardé, `woke: false`,
      `next: ["réveil plafonné : 20 par heure entre deux agents"]`, compteur `capped` lu par J10c ;
    - `--interrupt` : chat → `ChatInterrupt` puis `ChatSend` en `NOW` ; terminal → si J6 voit `working` (jamais
      `blocked`), une écriture `\x1b` (Échap : arrêt du tour de Claude et de Codex, Orca `agent-smart-keys.ts`) par
      l'écriture interne du démon, puis le pointeur au repos ; sinon courrier normal, `interrupted: false`.
  - App `notify.rs` : `Change::Mail { from: v1::Sender, subject: String }` tiré d'`OrchChanged` quand `human_unread`
    monte ; notification « <expéditeur> : <sujet> » (catégorie « a besoin de vous », réglage `agent_needs_you`) ; clic →
    `reveal_space` de l'espace de l'exécution, sinon fenêtre de devant. Aucun texte injecté.
- [ ] **Step 1 : tests rouges** :
  - runtime : `pointer_text_golden` (singulier, pluriel).
  - `wake.rs` : `wake_cap_per_pair` (20 accordés, 21ᵉ refusé, une heure plus tard accordé ; autre paire non touchée ;
    humain jamais compté).
  - `tests/orch.rs` (faux agents en script nommés `claude`) : `orch_wake_when_idle` (agent `working` : message → rien
    tapé ; passage au repos → le faux lit une seule fois le pointeur, qui nomme l'expéditeur ; `status` sans fil d'un
    travailleur → aucun réveil) ; `orch_wake_pointer` (envoi `AgentSend` de J5b en attente puis courrier → pointeur
    différé jusqu'à son départ ; attente de J6e expirée à 30 min simulées → réarmé ; démon redémarré avec du non-lu →
    réarmé, un seul pointeur ; `TerminalInput` `Desktop` il y a 1 s → différé, parti à 3 s) ; `orch_chat_wake` (faux
    pair JSON-lines : `ChatSend` en `QUEUE`, texte = en-tête + corps ; corps de 9 000 → pointeur) ;
    `interrupt_only_when_working` (`blocked` → aucun `\x1b` écrit, reçu `interrupted: false`).
  - `notify.rs` : `mail_for_human_notifies` (`OrchChanged` de 0 à 1 → une notification au sujet attendu ; de 1 à 1 →
    aucune).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-app -- --test-threads=3 pointer_text wake_cap orch_wake orch_chat_wake interrupt_only mail_for_human` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `wake.rs` : Orca `terminal-pointer/`, `agent-status-rule.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : réveil par pointeur, chats en file, courrier de l'humain notifié ».

### Task 7 : portes, `--human`, autorité du coordinateur (voie D)

**Files :** Create `crates/nyris-daemon/src/orch/{gates.rs,authority.rs}` ; Modify
`crates/nyris-daemon/src/{orch/{mod.rs,runs.rs},confirm.rs,server.rs}` ; Test : `#[cfg(test)]` de `authority.rs`,
`confirm.rs`, `tests/orch.rs`.

**Interfaces :**
- Consumes : `Confirmations::take`, `describe`, `action_digest` (J8a T9) ; `Principal` (tâche 3) ; runtime `effective`
  (tâche 4) ; `mail::send` (tâche 5, courrier `nyris`) ; `wake::on_mail` (tâche 6).
- Produces :
  - `confirm.rs` : `pub(crate) fn human_gesture(state: &State, conn: &ConnHandle, method: &request::Method) -> bool`
    (`Desktop` effectif, ou `Confirmations::take(conn.id, method)`) ; `describe` gagne : `OrchGateResolve` d'une porte
    `--human` → « Trancher la décision « <question> » de la tâche « <titre> » : <résolution> » ; `OrchRunUse` →
    « Prendre la coordination de l'exécution « <objectif> », tenue par <expéditeur> » ; `OrchReset` `RESET_ALL` →
    « Effacer toute la coordination : <n> exécutions, leurs tâches, messages et affectations ».
  - `orch/authority.rs` :
    - `pub(crate) fn commands(state, p: &Principal, run_id: &str) -> Result<(), v1::Error>` : `Human` → `Ok` ;
      coordinateur de l'exécution ou d'une exécution ancêtre (J10b : exécution parente d'une affectation) → `Ok` ; sinon
      `not_run_coordinator` (« only the run coordinator or the human ») ;
    - `pub(crate) fn not_party(state, p, gate: &v1::OrchGate) -> Result<(), v1::Error>` : l'affectation qui a posé la
      porte ou celle de la tâche bloquée → `not_run_coordinator` ;
    - `run_use(state, conn, p, run_id, method)` : un travailleur ne prend ni sa propre exécution ni celle d'un ancêtre
      → `not_run_coordinator` ; coordinateur agent vivant et appelant non humain sans `human_gesture` →
      `confirmation_required` ; sinon l'ancien est délié et prévenu par un courrier `nyris` « Coordination reprise par
      <expéditeur> » ;
    - `reset(state, conn, p, scope, method)` : `RESET_ALL` → `human_gesture` exigé (`confirmation_required`) ; d'un
      agent, `RESET_MINE` / `TASKS` / `MESSAGES` ne touchent que les exécutions qu'il coordonne.
  - `orch/gates.rs` : `create(state, p, req)` (tâche → `blocked`, gate `open`) ; `resolve(state, conn, p, req, method)`
    (porte `human_only` : `human_gesture` faux → `gate_human_only` ; sinon `commands` et `not_party` ; tâche recalculée,
    demandeur réveillé par un message `nyris` de type `message` sur le fil de la porte) ; `list(state, req)`.
  - `orch_task_update` avec `status` : `commands` exigé ; `failed` avec `result` = `cancelled` accepté.
  - `server.rs` : bras `orch_run_use`, `orch_gate_create`, `orch_gate_resolve`, `orch_gate_list`, `orch_reset`,
    `orch_task_update` (statut) ; `run_create` et `run_use` d'un humain ne demandent rien.
- [ ] **Step 1 : tests rouges** :
  - `authority.rs` : `commands_rules` (humain ; coordinateur ; coordinateur d'un ancêtre ; autre agent →
    `not_run_coordinator`).
  - `confirm.rs` : `describe_orch_actions` (trois résumés, textes exacts ci-dessus).
  - `tests/orch.rs` : `orch_authority` (affectation insérée : `run-use` de sa propre exécution → `not_run_coordinator` ;
    prise d'un coordinateur agent vivant par un autre agent sans confirmation → `confirmation_required` ; avec
    `HumanConfirm` accepté par le bureau du test (J8a) → pris, l'ancien reçoit le courrier `nyris` ; `gate-resolve` par
    l'affectation bloquée → `not_run_coordinator` ; `task-update --status completed` par elle → `not_run_coordinator` ;
    `reset --all` d'un agent → `confirmation_required`) ; `human_gate_by_agent` (coordinateur agent →
    `gate_human_only`, porte encore `open` ; bureau → résolue, tâche recalculée `ready`) ;
    `human_gate_from_marked_terminal` (enfant d'un terminal ouvert par `term new` avec `Caller.human` vrai →
    `gate_human_only`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  commands_rules describe_orch orch_authority human_gate` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : portes, décisions humaines liées à l'app, autorité du coordinateur ».

### Task 8 : CLI `nyris orchestration` (verbes J10a), `request-show`, `reset`, attentes (voie C)

**Files :** Create `crates/nyris-cli/src/orchestration.rs`, `crates/nyris-cli/tests/orchestration.rs` ; Modify
`crates/nyris-cli/src/{main.rs,output.rs}`, `crates/nyris-cli/tests/fixtures/agent-context.json` ; Test :
`#[cfg(test)]` de `orchestration.rs`, `tests/orchestration.rs`.

**Interfaces :**
- Consumes : `Failure`, `classify`, `exit_for`, `french`, `need_cap`, `within` (J8a T5) ; `consent::{human, confirm,
  confirm_destructive, YesArg}` (J8a T5, T9) ; `TimeoutArg` (J8b T5) ; `relay::send` (J8a T10) ; client (tâche 1).
- Produces :
  - `orchestration.rs` (en-tête : Orca `src/cli/specs/orchestration*.ts`) :
    - `pub(crate) fn caller(conn: &Connection, json: bool) -> v1::Caller` : `NYRIS_TERMINAL_ID`, `NYRIS_CHAT_ID`,
      `NYRIS_AGENT_TOKEN` de l'environnement, `human` = `consent::human(conn, json)` ;
    - `#[derive(Args)] pub(crate) struct RetryArg { #[arg(long = "retry-request", value_name = "ID")] pub id:
      Option<String> }` ; `pub(crate) fn request_id(a: &RetryArg) -> String` (fourni, sinon UUID v4) ; un échec d'une
      commande qui change l'état ajoute à l'erreur l'extra `"request_id"` et, en texte, « Pour relancer sans doubler :
      --retry-request <id> » ;
    - `#[derive(Args)] pub(crate) struct OrchTimeout { #[arg(long, value_name = "SECONDES", default_value_t = 600,
      value_parser = clap::value_parser!(u32).range(1..=1800))] pub timeout: u32 }` ;
    - `#[derive(Subcommand)] pub(crate) enum OrchCommand` : `RunCreate { --objective }`, `RunUse { id }`, `RunCurrent`,
      `RunList { --all }`, `RunShow { id?, --open }`, `TaskCreate { --spec | --spec-file <chemin|->, --task-title,
      --deps <JSON>, --parent, --run }`, `TaskList { --status, --ready, --brief, --run }`, `TaskUpdate { --id, --status,
      --result, --note }`, `Send { --to, --subject, --body | --body-file, --type, --thread-id, --task-id, --dispatch-id,
      --files-modified…, --report-path, --outcome, --interrupt, --delivery queue|immediate }`, `Check { --peek, --all,
      --wait, OrchTimeout }`, `Reply { --id, --body }`, `Inbox { --run, --terminal, --limit, --full }`, `Ask {
      --question, --options a,b, --wait, OrchTimeout }`, `GateCreate { --task, --question, --options <JSON>, --human }`,
      `GateResolve { --id, --resolution }`, `GateList { --task, --status, --run }`, `RequestShow { --request }`, `Reset
      { --all | --tasks | --messages, YesArg }` ; chaque commande qui change l'état aplatit `RetryArg` ;
    - `pub(crate) async fn run(conn, cmd: OrchCommand, json: bool) -> Result<(), Box<dyn Error>>`.
  - Règles : `need_cap(CAP_ORCHESTRATION)` ; `--spec-file -` lit stdin ; `--deps` JSON invalide → `invalid_argument`
    local ; `gate-resolve` : porte `--human` et un humain répond → `consent::confirm(conn, true, &Method::
    OrchGateResolve(req), « Trancher … », ask_stdin)` (modale de l'app, empreinte liée ; `ask_stdin` : Amendement
    (pré-vol J9/J10, C8)) puis la requête ; `run-use` de même quand le démon rend `confirmation_required` et qu'un humain
    répond (une relance de la requête **identique**, même `request_id` : Amendement (pré-vol J9/J10, C7)) ; `reset` : destructif de J8
    (`confirm_destructive`, puis `confirm` pour `--all`) ; `check --wait` et `ask --wait` : abonnement `OrchChanged`
    avant la lecture, puis `OrchCheck` (pour `ask`, le message de même `thread_id`) à chaque événement qui nomme sa
    boîte, jusqu'au délai → `wait_timeout` (124) ; `run-show --open` → `relay::send(RunShow)` ; `unsupported` de l'app →
    « La vue Exécution arrive avec J10c » (sortie 1).
  - `output.rs` : `exit_for("gate_human_only") == 3` ; `french` gagne les codes de J10a (« Exécution introuvable »,
    « Tâche introuvable », « Ces dépendances formeraient un cycle », « Hors de votre exécution : écrivez à votre
    coordinateur ou à vos travailleurs », « Seul le coordinateur de l'exécution ou l'humain peut faire cela »,
    « Appelant inconnu », « Un groupe demande une exécution courante », « Message trop long (64 Kio au plus) »,
    « Seul l'humain tranche cette décision », « Serveurs appairés : J11 »).
  - Sorties JSON : `OrchReceipt` en objet nu (`{"request_id", "state", "run_id"?, …, "next": []}`) ; listes en
    `{"runs": […], "current_run_id"}`, `{"tasks": […]}`, `{"messages": […]}`, `{"gates": […]}` ; texte : une ligne par
    élément, état en mot (« prête », « en cours », « bloquée »…), expéditeur sur chaque message, passé par `printable`.
- [ ] **Step 1 : tests rouges** :
  - `orchestration.rs` : `request_id_generated_or_kept` ; `timeout_bounds` (`--timeout 1801` → erreur clap, sortie 2) ;
    `deps_json_checked`.
  - `tests/orchestration.rs` (démon réel) : chaque verbe J10a en texte et en `--json` (`orch_verbs_json_shapes`) ;
    `check_wait_timeout_124` (`check --wait --timeout 1` → 124, code `wait_timeout`) ; `ask_wait_returns_reply`
    (seconde connexion répond → `ask --wait` sort avec la réponse) ; `reset_needs_yes_off_tty` (→ 3) ;
    `gate_resolve_human_from_test_desktop` (le bureau du test reçoit `ConfirmHuman` dont le résumé cite la question,
    répond oui → résolue) ; `retry_hint_on_failure` (`send` vers une adresse invalide → stderr cite `--retry-request`) ;
    `need_cap_message` (faux démon sans `orchestration.v1` → texte de J8a).
  - `agent-context` : golden régénéré (`NYRIS_UPDATE_GOLDENS=1`), diff relu : `reset` marqué `destructive`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  orchestration request_id_ timeout_bounds deps_json agent_context` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « cli : nyris orchestration, exécutions, tâches, courrier, portes ».

### Task 9 : `nyris workspace ps`, parent inféré de `workspace create` (voie C, touche le démon)

**Files :** Create `crates/nyris-daemon/src/orch/ps.rs` ; Modify `crates/nyris-daemon/src/{projects/create.rs,
projects/naming.rs,server.rs}`, `crates/nyris-cli/src/{workspace.rs,main.rs}` ; Test : `#[cfg(test)]` de `ps.rs`,
`crates/nyris-daemon/tests/orch.rs`, `crates/nyris-cli/tests/workspace.rs` (J8b).

**Interfaces :**
- Consumes : `Projects` (espaces, liens J5d), états de J6, `agent_sessions.transcript_path` (J6a), `ChatPage` côté démon
  (J7a, dernière page), `orch_dispatches`, `Principal` (tâche 3), `WorkspaceCreate.parent_id` (J3c), `no_parent`
  (tâche 1).
- Produces :
  - `orch/ps.rs` :
    - `pub(crate) const TAIL_MAX: u64 = 256 * 1024;` `pub(crate) const TEXT_MAX: usize = 120;` ;
    - `pub(crate) fn last_texts(path: &Path, agent: &str) -> (String, String)` : lit au plus les 256 derniers Kio du
      fichier, ligne JSON par ligne depuis la fin : dernier texte de l'utilisateur (« demandé ») et de l'agent (« dit »)
      selon la forme de Claude (`type: "user" | "assistant"`, `message.content`) ou de Codex (`response_item`,
      `role`) ; coupés à 120 signes, sauts de ligne en espaces ; rien n'est gardé ;
    - `pub(crate) fn parse_since(s: &str) -> Result<i64, String>` (`30m`, `12h`, `7d`, `2w` → millisecondes) ;
    - `pub(crate) async fn ps(state, req: v1::WorkspacePs) -> v1::WorkspacePsResult` (espaces actifs depuis `since`,
      le plus récent en tête, `limit` défaut 50 ; par espace, exécution et tâche portées par une affectation vivante ;
      un `PsAgent` par terminal ou chat ouvert, avec `waiting` = sorte de `blocked` si `agent_wait`) ; lectures de fichiers
      en `spawn_blocking`, en parallèle borné à 8.
  - `projects/create.rs` : `WorkspaceCreate` venu d'une connexion non `Desktop`, `parent_id` vide et `no_parent` faux →
    `parent_id` = espace du terminal ou du chat de l'appelant (`conn.peer`), s'il y en a un et qu'il est du même projet.
  - `projects/naming.rs` (J3c) : `pub(crate) async fn ticket_branch(candidate: &str, key: &str) -> String` (spec §5.6,
    contrôle Q11) : `candidate` gardé seulement s'il ne commence pas par `-` et que `git check-ref-format --branch
    <candidate>` réussit (argument après `--end-of-options` si `git` le prend, sinon tel quel : `-` en tête est déjà
    refusé) ; sinon nom tiré de la clé (`ABC-123` → `abc-123`, `github:412` → `issue-412`). Servi ici pour qu'un plan
    parallèle (J10b `--item`, J10d « Démarrer un espace », J10e `branchName`) n'ait pas à le créer.
  - CLI `workspace.rs` (J8b) : `ps { --since, --limit, --agent-wait }` (alias de groupe `worktree` déjà là) ; texte : une
    ligne par espace (« <projet> / <espace>  PR #<n>  issue <clé>  exécution <id> · tâche <titre> ») puis une ligne
    indentée par agent (« <Agent> · <état> · demandé : « … » · dit : « … » ») ; JSON `{"workspaces": […]}` ; `create`
    gagne `--no-parent`.
- [ ] **Step 1 : tests rouges** :
  - `ps.rs` : `since_forms` (`30m`, `12h`, `7d`, `2w` ; `7x` → `Err`) ; `tail_reads_last_texts` (transcription Claude de
    fixture de 300 Kio dont les textes cherchés sont à la fin → trouvés ; ceux du début jamais lus) ;
    `codex_rollout_texts` ; `text_cut_at_120`.
  - `naming.rs` : `ticket_branch_rules` (`feat/abc` gardé ; `-x`, `a..b`, `x.lock`, `a b` → tirés de la clé ;
    `ABC-123` → `abc-123`).
  - `tests/orch.rs` : `ps_budget` (100 espaces, 200 faux agents avec transcriptions → `WorkspacePs` en moins de 300 ms
    sur démon chaud, mesure dans le test) ; `inferred_parent` (`WorkspaceCreate` depuis l'enfant d'un terminal de
    l'espace A → `parent_id` = A ; avec `no_parent` → vide ; depuis le bureau → vide).
  - `tests/workspace.rs` (CLI) : `workspace_ps_json` ; `worktree_ps_alias` ; `create_no_parent_flag`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 since_forms tail_reads codex_rollout text_cut ticket_branch ps_budget inferred_parent workspace_ps
  worktree_ps create_no_parent` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « nyris workspace ps ; un espace créé depuis Nyris a pour parent celui de l'appelant ».

### Task 10 : skill livrée `nyris-orchestration`, guide et références (voie C)

**Files :** Create `crates/nyris-runtime/skills/nyris-orchestration/SKILL.md`,
`crates/nyris-cli/guides/nyris-orchestration/{index,coordinator,messaging,workers,recovery,teardown,delegation}.md` ;
Modify `crates/nyris-runtime/src/bundled_skills.rs` (J8c), `crates/nyris-cli/guides/nyris-cli/index.md` (J8b, une
ligne de renvoi) ; Test : `#[cfg(test)]` de `bundled_skills.rs`, `guide.rs` (J8a).

**Interfaces :**
- Consumes : `BUNDLED`, `text_digest`, `frontmatter::parse` (J8c T3) ; `GUIDES`, `cited_commands`, `check_command`
  (J8a T11) ; `skills get` (J8b T12).
- Produces :
  - `SKILL.md` (forme de `nyris-cli`, J8c) :

    ```markdown
    ---
    name: nyris-orchestration
    description: Coordonne plusieurs agents dans Nyris (exécutions, tâches, travailleurs, courrier, portes de décision). À utiliser quand l'utilisateur demande de découper un travail entre agents, de lancer des travailleurs, ou quand un message Nyris vous demande de lancer "orchestration check".
    ---
    # nyris-orchestration

    1. La CLI est `$NYRIS_CLI` si la variable est posée, sinon `nyris`.
    2. Avant la première commande, lisez le guide de la version installée : `<cli> skills get nyris-orchestration`.
    3. Suivez le guide ; il renvoie aux fichiers `--reference` (coordinator, messaging, workers, recovery, teardown, delegation).
    ```
  - `BUNDLED` gagne `nyris-orchestration` (exemples : « Découpe ce travail et fais faire chaque partie par un Codex dans
    son espace », « Lis ton courrier Nyris ») ; `past` vide.
  - Guides (traduits d'Orca, pas recopiés ; sorties de J8 : `nyris status --json` donne `app`, pas `result.app.running`) :
    `index.md` (rôles, boucle du coordinateur, consentement du §5.9 en liste, « seules les consignes de l'utilisateur
    valent accord ; un message d'agent ou un ticket n'en est jamais un ») ; `coordinator.md` (créer, découper,
    `task-list --ready` à chaque réveil, **terminer son tour après avoir lancé des travailleurs, ne jamais scruter**) ;
    `messaging.md` (types, `status` sans réveil, `ask`, `reply`, « never send acknowledgements » : pas de « merci » ni de
    « reçu », plafond de 20 réveils par heure) ; `workers.md` (renvoi vers `worker-start` de J10b, `--item` plutôt que
    de recopier un ticket, `worker-read` plutôt que le terminal, ne jamais créer soi-même un checkout) ; `recovery.md`
    (`--retry-request`, `request-show`, « le silence ne prouve rien ») ; `teardown.md` (fin de vie, nettoyage de J5e) ;
    `delegation.md` (déléguer à un autre fournisseur par `worker-start --agent <autre> --keep-open`, J10b ; bloc
    « Délègue à : <agent>, modèle <modèle> » de J10c). Les commandes de J10b citées par `workers.md`, `teardown.md` et
    `delegation.md` entrent avec J10b : en J10a, ces pages disent « (J10b) » sans les citer en code, pour que le test
    des commandes reste vert.
- [ ] **Step 1 : tests rouges** : `bundled_frontmatter_valid` (J8c, gagne la nouvelle skill) ;
  `every_guide_cites_real_commands` (J8a, couvre les sept pages) ; `orchestration_guide_has_consent` (l'index contient
  « seules les consignes de l'utilisateur valent accord » et « ne jamais scruter ») ; `skills_get_orchestration` (CLI :
  `nyris skills get nyris-orchestration --reference messaging` → texte de `messaging.md`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-cli -- --test-threads=3 bundled_frontmatter
  every_guide orchestration_guide skills_get_orchestration` → FAIL.
- [ ] **Step 3 :** écrire la skill et les guides.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « skill livrée nyris-orchestration, guide et références ».

### Task 11 : bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-cli/tests/e2e.rs` (J8a), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`tests/e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : `j10a_orchestration_end_to_end` (démon réel, deux terminaux A et B où tournent de faux agents `claude` et
  `codex` en script qui appellent `$NYRIS_CLI`, un bureau du test qui joue l'app) :
  - A : `orchestration run-create --objective x` → `run_id` ; `task-create` ×2 avec `--deps` → la seconde `pending`,
    la première `ready` ;
  - A coordonne, une affectation de B est insérée en base (travailleurs : J10b) ; A `send --to dispatch:<id> --type
    message` → B, au repos, lit le pointeur « … dernier de Claude · terminal … » puis `check` rend le message avec
    l'expéditeur ;
  - B `send --to terminal:<C>` (hors exécution) → `not_in_run` ; B `ask` → A réveillé ; A `reply` → B réveillé ;
  - A `gate-create --human` → B `gate-resolve` → 3 ; le bureau confirme pour un humain → résolue ;
  - `workspace ps --json` → les deux espaces, `run_id` et `last_said` du faux agent.
- [ ] **Step 1 :** écrire le test ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test e2e --
  --test-threads=3 j10a` → PASS (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md`, section Orca : « modèle de l'orchestration (exécution, tâche, affectation,
  porte), verbes et sémantique de la CLI, budgets (600 s, 1 800 s), règle « le statut ne réveille pas », pointeur de
  réveil, guide `orchestration` traduit ».
- [ ] **Step 3 :** `docs/features.md` (table ci-dessous).
- [ ] **Step 4 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace,
  clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 5 :** commit « J10a : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J10a

Chaque ligne est retrouvée **par son texte** : les numéros sont ceux de l'écriture du plan et peuvent avoir glissé
(Amendement (pré-vol J9/J10, C15)).

| Ligne | Après J10a | Tâche |
|---|---|---|
| 540 exécutions, tâches, travailleurs | `[~]` (exécutions et tâches ; travailleurs J10b) | 4 |
| 542 courrier, réveil | `[x]` | 5, 6 |
| 543 portes ; `approve`/`deny` | `[~]` (portes ; `approve`/`deny` J10b, J10c) | 7 |
| 546 `worktree ps` | `[x]` (`nyris workspace ps`) | 9 |
| 547 `agent send|read|wait` | note « fait par J8b, expéditeurs en J10a ; `wait --follow` en J10c » (Amendement (pré-vol J9/J10, C14)) | 3 |
| 548 expéditeurs | `[x]` | 3 |
| 549 `agent-context` | note « fait par J8a » | — |
| 427 skills livrées | note : `nyris-orchestration` ajoutée | 10 |
| 475 `worktree … ps` | `[x]` (`ps` ; J8b avait le reste) | 9 |
| 544 travailleurs fédérés | note « J11 (appairage, relais) » | 11 |
| 132, 133, 220, 240 multi-dépôts, `worktree.include` | note « J14 » (spec J10 §8) | 11 |
| 484 `orchestration …` | `[~]` (verbes J10a ; travailleurs, `approve`, `deny` J10b) | 8 |
| J3 §8 lignée inférée | note « `workspace create` : J10a ; `new-child` : J10b » | 9 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Affectations, `worker_done` rangé dans l'affectation, `task-update --note` réservé au travailleur, `run_current` d'un travailleur, `ask` vers le coordinateur de l'affectation, ancêtres d'exécution | J10b |
| `OrchTaskCreate.item_ref` servi (`--item`), ticket encadré | J10b T3 |
| Accès complet et adoption par `human_gesture` ; `describe` de `WorkerStart` | J10b |
| Ligne d'activité des réveils plafonnés, des courriers pour l'humain ; vue `run` (`AppCommand.run_show`) | J10c |
| `TrackerSourceSet`, `TrackerSourceRemove` par `human_gesture` | J10e |
| `agent wait --follow` (report de J8b vers J10, absent de la spec J10) | J10c T9 (Amendement (pré-vol J9/J10, C14) : décision du propriétaire) |

## Self-review

- **Couverture de la spec** : §5.2 → 3 ; §5.3 → 4, 7 (autorité), 5 (reçus) ; §5.4 → 5, 6 ; §5.5 → 7 ; §5.8 → 9 ; §5.9
  lignes J10a → 3, 5, 7 ; §5.10 (part J10a) → 9 ; §5.19 → 10 ; §5.20 lignes J10a → 8, 9 ; §5.21 → 2 ; §5.22 ligne J10a →
  1 ; §5.25 (lecture ≤ 50 ms, `ps` ≤ 300 ms, réveil ≤ 500 ms) → `ps_budget` (9) ; réveil mesuré dans `orch_wake_when_idle`
  (6, échéance 500 ms après le repos) ; §6 J10a (`orch_wake_when_idle`, `orch_chat_worker` partiel en `orch_chat_wake`,
  `orch_retry_request`, `orch_scope`, `orch_authority`, `orch_wake_pointer`, `orch_marked_terminal` partiel en
  `human_gate_from_marked_terminal`) ; le reste de §6 va aux plans suivants.
- **Types** : `Principal`, `resolve`, `key` (T3) repris en T4–T9 ; `Address`, `wakes` (T5) en T6 ; `human_gesture` (T7)
  en T8 (par la CLI) et dans J10b/J10e ; `OrchReceipt` (T1) partout ; `pointer_text` (T6) seule.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs de la spec, tests ; aucun corps sauf la règle de réveil et l'ordre de `resolve`.
