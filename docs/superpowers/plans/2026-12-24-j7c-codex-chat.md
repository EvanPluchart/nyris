# J7c — Codex par chat : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J7 compte six plans, **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f** (spec §7). **J7c** (ce plan, 10 tâches)
part de `j3-projets` **après la fusion de J7a**, à côté de J7b. Il branche Codex sur le socle de J7a, derrière les
mêmes requêtes :
- un `codex app-server` par chat, sur stdio ;
- fils, tours, pilotage ;
- éléments vers le modèle commun ;
- requêtes du serveur, toutes répondues ;
- politique explicite à chaque reprise et à chaque tour ;
- historique, limites, titre, attribution.

Tant que J7b n'est pas sur la branche, toute approbation est refusée et toute question répondue vide, avec l'avis de
J7a « Cartes de permission : J7b ». Le second fusionné de J7b et J7c branche Codex sur les cartes : voir
« Couture avec J7b ».

**Goal :**
- « Nouveau chat avec Codex » ouvre un chat Codex qui répond en flux, montre commandes, modifications et outils MCP ;
- il s'interrompt par Échap et reprend sa session au message suivant après un arrêt ;
- un message envoyé n'est jamais ni perdu ni envoyé deux fois ;
- un chat relancé sans geste de l'utilisateur ne tourne jamais en accès complet ;
- Nyris n'écrit jamais dans la configuration de Codex une confiance que l'utilisateur n'a pas donnée.

**Architecture :**
- **Démon**, nouveau module `crates/nyris-daemon/src/chat/codex/` :
  - `mod.rs` : l'adaptateur (`run`), un acteur par chat vivant ;
  - `launch.rs` : lancement, poignée de main, sondes, capacités ;
  - `policy.rs` : approbation et bac à sable (pur) ;
  - `convert.rs` : notifications et `ThreadItem` vers `model::Op` (pur) ;
  - `requests.rs` : requêtes du serveur, refus provisoires, **la couture avec J7b** ;
  - `history.rs` : lecteur à usage unique (`thread/read`), historique et confirmation au démarrage.
- Le client `CodexRpc` de J6b passe sur `Peer` et `process::spawn` de J7a (spec §5.3 : « un seul code pour tous les
  tubes JSON »), sans changer son interface.
- **App** : deux retouches seulement (voir décision 2 du planificateur).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, `uuid` 1, gpui `=0.3.0`,
gpui-kit `1.0.0`. **Aucun crate nouveau.** Protocole : `codex app-server` v2 de codex-cli **0.179.0** (version
installée, `codex app-server --help`).

**Spec :** `docs/superpowers/specs/2026-12-24-j7-chat-design.md` (commit `1009f58`, errata compris). Sections utilisées :
- §2 objectif 3 ; §3 (protocole, pas de crate) ;
- §5.2 ; §5.3 (dialecte JSON-RPC sans en-tête, requêtes toujours répondues) ;
- §5.4 (éléments, états, sessions et `session_id` obligatoire) ;
- §5.6 en entier ;
- §5.9 : niveaux pour Codex, relances automatiques ;
- §5.10 : identifiant par message, `/compact`, skills ;
- §5.11 : résumé de tour par `turn/diff/updated` ;
- §5.12 : erreurs actionnables ; §5.15 : confiance de Codex ;
- §6 : lignes Codex ; §7 « J7c » ; §8 l. 269 ;
- §9 : décisions 2, 7, 9, 22, 26.

Contrôle du constructeur : `.superpowers/sdd/j7-spec-builder-check.md` (Q2, Q3, Q5, Q6, Q12). Plans lus :
- `2026-12-24-j7a-socle-chat.md` (interfaces, table des numéros) ;
- `2026-12-24-j7b-claude-cartes.md` (cartes neutres, tâche 12 Step 2) ;
- `2026-12-24-j6b-integrations.md` (`CodexRpc`) ;
- `2026-12-24-j6d-limites.md` (`parse_rate_limits`, `home_of`) ;
- `2026-12-24-j6e-revue-agents.md` (`line_hash`).

**Sources :**
- Documentation publique de Codex (Apache-2.0) : `codex-rs/app-server/README.md` et `app-server-protocol` v2 :
  - `thread.rs` : `ThreadStartParams`, `ThreadResumeParams`, `ThreadForkParams`, `ThreadSettings`,
    `ThreadCompactStartParams` ;
  - `turn.rs` : `TurnStartParams`, `TurnSteerParams`, `TurnInterruptParams`, `TurnCompletedNotification` ;
  - `item.rs` : approbations, `ToolRequestUserInput*` ;
  - `permissions.rs`, `mcp.rs`, `config.rs`, `account.rs`, `common.rs` ;
  - `ServerNotification.ts`.
- Orca, MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` :
  - `src/main/codex/structured/prompts/codex-server-request-disposition.ts` (formes des refus) ;
  - `src/main/codex/structured/turns/codex-structured-turn-start.ts` (forme de `collaborationMode`).

Chaque fichier qui reprend une forme le dit dans son en-tête ; notices en tâche 10.

## Numéros (bloc J7c de la table de J7a, repris tel quel)

| Message | J7c |
|---|---|
| `Request`, `Response`, `Event` (oneofs de `daemon.proto`) | **aucun** : Codex passe par les requêtes de J7a |
| Messages et enums créés par J7a (`Chat`, `ChatItem`, `EditItem`, …) | bloc **30–34** seulement ; J7c n'en prend qu'un : **`EditItem.patch = 30`** (`string`, patch unifié d'un fichier). 31–34 restent libres. |
| Messages créés par J7c | aucun |
| Migration | aucune (tables de `0012`) |
| Capacité | aucune nouvelle : `chat.v1` |

- `chat.proto` : le champ va dans une section commentée « J7c » à la fin d'`EditItem`. J7b écrit ses sections
  « J7b » ailleurs ; le second fusionné garde les deux.
- J7c ne crée **aucun** type que J7b possède : `PlanSteps` (23), `TurnSummary` (24), `Chat.suggestion` (23),
  `Chat.goal` (24), `Chat.plan_mode` (20), `ChatItem.provider_uuid` (26), cartes. Jusqu'au branchement, Codex montre
  ces choses avec les sortes de J7a (tâches 6 et 8).

## Couture avec J7b

J7b et J7c partent tous deux de J7a. Aucun des deux ne voit l'autre pendant son exécution. **Le second fusionné
branche.** Si J7b fusionne en second, c'est sa tâche 12, Step 2. Si J7c fusionne en second, c'est la tâche 10,
Step 2 de ce plan.

**La tâche 4 possède le côté Codex des cartes** (`chat/codex/requests.rs`). Ce côté se branche en remplaçant le corps
d'une seule fonction, `on_ask` : aujourd'hui elle répond le refus provisoire, au branchement elle appelle
`cards::open`. J7c seul ne livre que les formes de refus (C6 : aucune variante sans appelant). Les réponses complètes
sont données ici, comme données de W1, pour celui des deux plans qui l'écrit :

| Requête | `Allow` | `AllowAlways` | `Deny` | `Cancel` |
|---|---|---|---|---|
| `item/commandExecution/requestApproval`, `item/fileChange/requestApproval` | `{"decision":"accept"}` | `{"decision":"acceptForSession"}` (seulement si `availableDecisions` le contient, ou si le champ manque) | `{"decision":"decline"}` | `{"decision":"cancel"}` |
| `item/permissions/requestApproval` | `{"permissions":<params.permissions>,"scope":"turn"}` | idem, `"scope":"session"` | `{"permissions":{},"scope":"turn"}` | idem |
| `item/tool/requestUserInput` | — | — | — | `{"answers":{}}` ; `Questions(a)` → `{"answers":{"<question.id>":{"answers":[<choix…>, <texte libre si non vide>]}}}`, dans l'ordre des `questions` |

L'interface neutre de J7b (tâche 1 de J7b) :
- `cards::open(model, item_id, CardBody)`, `cards::close`, `Answer`, `ChatCmd::Respond { item_id, answer }`,
  `Chats::respond` ;
- les messages `PermissionCard` (un `always_label` vide masque le choix 2) et `QuestionCard`.

Correspondance : `Allow` → `accept`, `AllowAlways` → `acceptForSession`, `Deny` → `decline`, `Cancel` → `cancel`.

**Ce qui se branche : W1 à W7, dans les deux ordres.**
- Tant qu'une ligne n'est pas branchée, sa fonction reste masquée par sa capacité (fausse) ou montrée avec une sorte
  de J7a : rien ne casse entre les deux fusions.
- Mais toutes doivent arriver. La tâche 12 Step 2 de J7b ne cite aujourd'hui que W1 : **elle doit faire W1 à W7 de
  cette table** quand J7b fusionne en second (amendement demandé au plan J7b).
- W2 a besoin d'une fonction neutre de fin de tour de la file. **La tâche 5 de J7b doit l'exposer** :
  `pub(crate) async fn queue::flush_after_turn(chats: &Chats, chat_id: &str, interrupted: bool)`. Claude l'appelle à
  `result`, Codex à `turn/completed`. C'est le second amendement demandé.

| # | Branchement | Côté J7c (tâche) | Côté J7b |
|---|---|---|---|
| W1 | approbations de commande et de fichiers, `item/permissions/requestApproval` → `PermissionCard` ; `item/tool/requestUserInput` → `QuestionCard` ; bras `ChatCmd::Respond` dans l'adaptateur ; `serverRequest/resolved` → `cards::close(…, EXPIRED)` | `on_ask` (4) ; réponses de la table ci-dessus | `cards::*`, `Answer` (1) |
| W2 | capacité `queue` vraie ; `end_turn` appelle `queue::flush_after_turn` | `end_turn` (2) | `flush_after_turn` (5, amendement) |
| W3 | `ChatSetOptions` sur un chat Codex : la ligne `chats` est écrite, sans contrôle Claude ; `plan_mode` → `collaborationMode` à chaque `turn/start` ; capacité `plan_mode` par la sonde `collaborationMode/list` ; élément `plan` d'un tour en mode Plan → `PlanApproval` | `turn_params` (5) | options et plan (3, 4) |
| W4 | `turn/plan/updated` → `PlanSteps` (23) ; `turn/diff/updated` → `TurnSummary` (24), à la place de la ligne « Plan » et de l'avis | `plan_steps`, `diff_stats` (6) | (4, 8) |
| W5 | `thread/prediction/updated` → `Chat.suggestion`, effacée au début d'un tour ; capacité `suggestions` ; `thread/goal/updated` → `Chat.goal` en plus de l'avis | `Out` (8) | (9, 10) |
| W6 | `ChatFork` sur un chat Codex → chat neuf démarré par `thread/fork { threadId, lastTurnId? }` ; `provider_uuid` = identifiant du tour ; capacités `fork`, `fork_at_message` par sonde | `Start::Fork` absent jusque-là (7) | `Chats::fork` (7) |
| W7 | `STEER` : la règle générique de J7b remplace la ligne de J7c dans `Chats::send` ; `UserItem.steered` posé | pilotage (5) | file (5) |

Le détail de chaque ligne est dans la tâche 10, Step 2. **Après le branchement, `grep -rn "Cartes de permission :
J7b" crates/nyris-daemon/src/chat/codex` est vide.**

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10**, une seule voie (démon), un seul agent lourd ; J7b tourne à côté.
Les tâches 2 à 9 enrichissent toutes la même boucle de l'adaptateur (`codex/mod.rs`) : les découper en voies ne ferait
que déplacer les conflits.

| Tâches | Fichiers touchés |
|---|---|
| 1 | `chat/codex/{mod.rs,launch.rs}`, `chat/mod.rs`, `agents/codex_rpc.rs`, `nyris-runtime/src/chat.rs`, fixtures |
| 2 | `chat/codex/{mod.rs,policy.rs}`, `chat/mod.rs`, `tests/chat.rs` |
| 3 | `chat/codex/{convert.rs,history.rs,mod.rs}`, `chat/mod.rs`, `proto/nyris/v1/chat.proto`, `nyris-app/src/chat/rows.rs` |
| 4 | `chat/codex/{requests.rs,mod.rs}` |
| 5–9 | `chat/codex/*`, `chat/mod.rs` (5), `usage/codex_limits.rs` (8) |
| 10 | `tests/chat.rs`, `nyris-app/src/chat/errors.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, la couture si J7b est là |

**Fichiers que J7c crée :**
- démon : `crates/nyris-daemon/src/chat/codex/{mod.rs,launch.rs,policy.rs,convert.rs,requests.rs,history.rs}` ;
- fixtures : `crates/nyris-daemon/tests/fixtures/chat/fake-codex.sh`, `crates/nyris-daemon/tests/fixtures/chat/codex/*`.

## Global Constraints

Toutes les Global Constraints de J7a valent : interdits de lecture, aucun réseau, portes, machine, commits, C6,
tests sans `sleep`, `ChatTiming`. S'y ajoutent, mot pour mot de la spec pour ce qui touche Codex :

**Lancement et poignée de main**
- « `codex app-server --listen stdio://` (comme J6b), `CODEX_HOME` du compte, sans `NYRIS_*`. Pas de `--no-daemon` ».
  `CODEX_HOME` = J6d `home_of("codex", account_id)`, seulement hors compte `system`. Dossier = celui de l'espace.
- « `initialize` avec `clientInfo` Nyris et `experimentalApi: true` […], puis `initialized`. La version est lue dans la
  réponse ; une méthode absente (`-32601`) masque sa capacité. »
  - `experimentalApi` va dans `capabilities` : `{"clientInfo":{"name":"nyris","title":"Nyris","version":<version>},
    "capabilities":{"experimentalApi":true}}`.
  - **Jamais `requiredHumanApproval`** : les points de contrôle `humanCommand` sont alors refusés par le serveur
    lui-même (README).
- Dialecte `Dialect::JsonRpc { header: false }` de J7a ; délais de J7a (poignée de main 30 s, requête 60 s, aucun sur
  un tour).

**Confiance**
- « **Aucun `thread/start` avant le oui de Nyris pour ce dépôt** (§5.15) ; après, `thread/start` normal ».
  `Chats::check_trust` (J7a) est appelé avant chaque lancement de processus et juste avant chaque `thread/start`,
  `thread/resume` et `thread/fork`.
- Le lecteur d'historique (tâche 3) tourne dans un dossier neutre (`$NYRIS_HOME/run/codex-reader`) et n'envoie que
  `thread/read` : il ne crée ni ne reprend aucun fil.

**Politique (spec §5.6, §5.9)**
- « Nyris envoie toujours `approvalPolicy` et `sandbox` explicites à `thread/resume` et au premier `turn/start` ; le
  niveau « Défaut » prend les valeurs lues par `config/read` du compte ». **J7c les envoie à chaque `thread/start`,
  `thread/resume` et `turn/start`** (décision 3 du planificateur).
- « Si le `ThreadSettings` rendu vaut accès complet sans choix de l'utilisateur dans ce lancement, Nyris renvoie
  `on-request` + `workspace-write` et affiche « Accès complet non rejoué » ».
- « Seul un envoi tapé par l'utilisateur dans ce chat relance un processus en accès complet ; toute relance
  automatique part au niveau Défaut. » Pour Codex, l'accès complet ne part **que** dans le `turn/start` d'un envoi
  porteur d'un geste (`Outgoing.gesture`, tâche 2), jamais dans `thread/start`, `thread/resume` ni `thread/fork`.
- Valeurs du §5.9 :

  | Niveau | `approvalPolicy` | `sandbox` (fils) / `sandboxPolicy` (tour) |
  |---|---|---|
  | Défaut | `config/read` du compte, sinon `on-request` | `config/read`, sinon `workspace-write` ; un accès complet lu y devient `workspace-write` |
  | Modifications acceptées | `on-request` | `workspace-write` / `{"type":"workspaceWrite"}` |
  | Accès complet (geste seulement) | `never` | `danger-full-access` / `{"type":"dangerFullAccess"}` |

**Envois**
- « Chaque envoi porte un identifiant de Nyris (Codex : `clientUserMessageId` de `turn/start` et `turn/steer`) ».
  Il revient comme `clientId` de l'élément `userMessage` d'`item/started` : c'est la confirmation.
- Une ligne `chat_queue` reste `sent_unconfirmed` jusqu'à la confirmation ; au démarrage, absente du fil, elle
  redevient un brouillon, **jamais renvoyée seule**.

**Requêtes du serveur**
- « Toute requête entrante est répondue : une requête connue par sa carte, une requête inconnue par une erreur ».
- Jusqu'au branchement de J7b, réponses provisoires exactes (Orca `codex-server-request-disposition.ts`) :

  | Requête | Réponse |
  |---|---|
  | `item/commandExecution/requestApproval` | `{"decision":"decline"}` |
  | `item/fileChange/requestApproval` | `{"decision":"decline"}` |
  | `item/permissions/requestApproval` | `{"permissions":{},"scope":"turn"}` (aucun champ de refus : une autorisation vide refuse) |
  | `item/tool/requestUserInput` | `{"answers":{}}` |
  | `mcpServer/elicitation/request` | `{"action":"decline","content":null,"_meta":null}` — **pour tout J7**, branchement compris |
  | toute autre | `Peer::reject_unknown` (`-32601`) |

  `decline` et pas `cancel` : `cancel` arrête le tour.
- Avis exacts (`NoticeItem`, texte de J7a) :
  - « Permission refusée : Shell — Cartes de permission : J7b » ;
  - « Permission refusée : apply_patch — Cartes de permission : J7b » ;
  - « Permission refusée : permissions supplémentaires — Cartes de permission : J7b » ;
  - « Question sans réponse : <header> — Cartes de permission : J7b » ;
  - « Un serveur MCP demande une saisie : non pris en charge dans le chat » ;
  - « Requête de Codex non prise en charge : <méthode> ».

**Codes d'erreur** : ceux de J7a, sans code nouveau.
- Binaire absent → `chat_agent_missing`.
- Non connecté (`account/read` : `account` nul et `requiresOpenaiAuth` vrai) → `chat_not_logged_in`.
- `thread/start`, `thread/resume` ou `turn/start` en `-32601` → `chat_version_too_old`, détail = version lue.
- Délai de poignée de main → `chat_handshake_timeout`.
- `chat_server_request_unsupported` de la spec reste inutilisé : le refus part vers Codex en `-32601` et vers
  l'utilisateur en avis.

**Interdits et fixtures**
- Jamais lus : `~/.codex`, `~/.claude`, `~/Library/Application Support/orca`, aucun fichier d'identifiant ; crates GPL
  de Zed (`agent`, `acp`, `terminal`, `settings`, …), Kitty, Ghostty.
- **Aucun vrai `codex` lancé par un test** : le faux `fake-codex.sh` y suffit. La seule exécution de `codex` du plan
  est celle de la tâche 1, Step 1 : `codex app-server generate-json-schema`, locale, avec un `CODEX_HOME` vide. Le
  dire à chaque sous-agent.
- **Faits à figer sur le schéma au Step 1 de la tâche 1**, absents de la documentation lue, chacun avec son repli :
  - `thread/read { threadId, includeTurns }` : la documentation dit l'hydratation complète dépréciée pour les fils
    paginés ; repli : `thread/turns/list` puis `thread/items/list` avec curseur, même sortie `Vec<ChatItem>` ;
  - `skills/list { cwds }` : repli sur le nom de paramètre du schéma ; méthode absente → aucune entrée `skill` ;
  - la variante d'authentification de `codexErrorInfo` : absente → `ERROR` simple ;
  - les valeurs de `StepMark` et la forme de `sandboxPolicy` d'un tour.
  `methods-0.179.0.txt` garde aussi, pour ces requêtes, leurs noms de paramètres (`thread/read includeTurns`, …), et
  `methods_used_exist` les vérifie.
- Fixtures écrites à la main depuis le schéma généré et la documentation publique, en-tête « reconstituée ». La
  capture d'une vraie session reste une vérification manuelle du propriétaire, listée dans le `README` des fixtures.

## Review Focus

1. **Un Codex plus récent envoie au milieu d'un tour une requête que Nyris ne connaît pas.** Elle reçoit `-32601`
   tout de suite, un avis l'indique, et le tour continue jusqu'à `turn/completed` → `unknown_server_request_answered`
   (Task 4).
2. **Le `config.toml` du compte dit `sandbox_mode = "danger-full-access"`, et le chat est relancé sans geste.**
   `thread/resume` et le `turn/start` portent `on-request` + `workspace-write` explicites, l'avis « Accès complet non
   rejoué » s'affiche, et aucun `dangerFullAccess` ne part → `config_full_access_never_replayed` (Task 2).
3. **L'utilisateur envoie pendant que le serveur démarre encore** (poignée de main, `config/read`, `thread/start` en
   cours). Le message part une seule fois, après `thread/start`, avec son identifiant, et il est confirmé →
   `send_during_startup_sent_once` (Task 2).
4. **Échap arrive avant que la réponse de `turn/start` ait donné l'identifiant du tour.** L'interruption part dès que
   cet identifiant est connu, et le tour finit `INTERRUPTED`, jamais bloqué → `interrupt_before_turn_id` (Task 2).
5. **Un très long fil Codex dépasse 32 Mio en une ligne à `thread/read`.** L'historique devient l'avis « Historique
   trop volumineux pour être affiché (48 Mio) », et le chat reste utilisable (un envoi reprend la session) →
   `oversized_history_is_notice` (Task 3).

---

### Task 1 : client `codex app-server` par chat — lancement, poignée de main, connexion, schéma en fixture

**Files :**
- Create :
  - `crates/nyris-daemon/src/chat/codex/{mod.rs,launch.rs}` ;
  - `crates/nyris-daemon/tests/fixtures/chat/fake-codex.sh` ;
  - `crates/nyris-daemon/tests/fixtures/chat/codex/{methods-0.179.0.txt,init.json,account.json,account-logged-out.json,config-default.json,config-full.json,config-empty.json}`.
- Modify :
  - `crates/nyris-daemon/src/chat/mod.rs` (`adapter`, `mod codex`) ;
  - `crates/nyris-daemon/src/agents/codex_rpc.rs` (J6b, sur `Peer`) ;
  - `crates/nyris-runtime/src/chat.rs` ;
  - `crates/nyris-daemon/tests/fixtures/chat/README`.
- Test : `#[cfg(test)]` de `launch.rs`, `codex/mod.rs`, `codex_rpc.rs`, `nyris-runtime/src/chat.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes :
  - J7a : `AdapterCtx`, `Adapter`, `adapter(p)`, `ChatCmd`, `process::{spawn, SpawnSpec, Supervised}`,
    `Peer::{start, request, send, respond, reject_unknown}`, `PeerError`, `Chats::check_trust`, `chat_set_pid` ;
  - J6a : `agents::find("codex")`, surcharge `agents.codex.command`, détection `installed` ;
  - J6d : `home_of`.
- Produces :
  - **`nyris-runtime/src/chat.rs`** : `chat_protocol("codex") == Some(ChatProtocol::CodexAppServer)`. Le test de J7a
    `claude_is_the_only_chat_agent_in_j7a` devient `chat_agents_j7c` (claude, codex ; gemini → `None`).
  - **`launch.rs`** (en-tête : README et `v2/*.rs` de Codex, Apache-2.0, formes seulement) :
    - `pub(crate) fn argv() -> Vec<String>` → `["app-server", "--listen", "stdio://"]` ;
    - `pub(crate) fn initialize_params(version: &str) -> Value` (JSON exact du Global Constraint) ;
    - `pub(crate) async fn handshake(peer: &Peer, within: Duration) -> Result<Hello, PeerError>` : `initialize`,
      puis la notification `initialized` ; `pub(crate) struct Hello { pub version: String }` (premier `x.y.z` de
      `userAgent`, vide sinon) ;
    - `pub(crate) async fn probe(peer: &Peer, method: &str) -> bool` : requête avec `{}` ; `Remote { code: -32601 }`
      → faux, toute autre réponse ou erreur → vrai (des paramètres vides sont invalides pour chaque méthode sondée) ;
    - `pub(crate) fn capabilities() -> v1::ChatCapabilities` : `steer`, `interrupt`, `history`, `set_model`,
      `set_effort_live` (appliqué au tour suivant, sans relance), `permission_levels` vraies ; `queue`, `fork`,
      `fork_at_message`, `plan_mode`, `suggestions` fausses jusqu'au branchement (W2, W3, W5, W6) ; `images` et
      `slash_commands` fausses jusqu'à J7d (aucun envoi d'image ni liste `/` exposée en J7c) ; `switch_to_terminal`
      fausse (J7f).
  - **`codex/mod.rs`** : `pub(crate) fn run(ctx: AdapterCtx, cmds: mpsc::Receiver<ChatCmd>) -> BoxFuture<'static, ()>`.
    En tâche 1, la séquence s'arrête après le compte et la configuration ; les tâches suivantes la prolongent.
    - **Avant le lancement** : `check_trust` ; binaire absent → `chat_agent_missing`.
    - **Lancement** :
      - `process::spawn` avec `argv()` et `extra_env` = `CODEX_HOME` du compte ;
      - `chat_set_pid` ;
      - `Peer::start(JsonRpc { header: false })` ;
      - `handshake(ctx.timing.handshake)` : délai → `chat_handshake_timeout`, processus arrêté.
    - **Compte et configuration** :
      - `account/read { "refreshToken": false }` → `chat_not_logged_in` si `account` est nul et `requiresOpenaiAuth`
        vrai ; processus arrêté ;
      - `config/read { "cwd": <dossier de l'espace> }`, gardé pour la tâche 2.
    - **Version et capacités** : `Chat.version` = `Hello.version` ; `capabilities()` dans l'en-tête.
    - **Fin et relance** (même règle que Claude en J7a) :
      - `Stop` → `Supervised::stop(timing.stop)`, `STOPPED` ;
      - fin imprévue → `ErrorItem { code: "chat_process_failed", message: "Codex s'est arrêté (code 1)", detail:
        stderr_tail(4096) }` ;
      - un `ChatSend` vers un chat `STOPPED` → `wait_dead` de l'ancien pid, puis relance.
  - **`chat/mod.rs`** : `adapter(ChatProtocol::CodexAppServer) → Some(codex::run)`.
  - **`agents/codex_rpc.rs`** (J6b) : `CodexRpc::spawn` et `call` gardent leur signature et leurs tests. L'intérieur
    passe par `process::spawn`, `Peer` et `launch::handshake` ; `RpcError` vient de `PeerError` ; délai de 10 s
    inchangé.
  - **`fake-codex.sh`** (POSIX `sh`, `sed` seulement ; même forme que `fake-claude.sh`) :
    - lancé comme `codex` ; écrit ses arguments dans `$FAKE_DIR/argv-<k>.txt` et son `env` dans `$FAKE_DIR/env-<k>` ;
    - chaque ligne reçue est ajoutée à `$FAKE_DIR/in.jsonl` ; l'`id` est relu par `sed` ;
    - méthodes listées dans `$FAKE_DIR/absent` → erreur `-32601` ; toute requête de sonde (`{}`) → erreur `-32602` ;
    - `initialize` → `$FAKE_DIR/init.json` ; `account/read` → `account.json` ; `config/read` → `config.json` ;
    - `thread/start` et `thread/resume` → `$FAKE_DIR/thread.json` (`thread.id` = `thr_fake`, réglages) ;
    - `thread/read` → `$FAKE_DIR/thread-read.json` ;
    - `turn/start` → `{"turn":{"id":"turn-<n>"}}`, puis `$FAKE_DIR/turn-<n>.jsonl` émis ligne à ligne, où
      `@CLIENT_ID@` est remplacé par le `clientUserMessageId` relu ; une ligne qui est une requête du serveur attend
      une ligne de réponse, ajoutée à `$FAKE_DIR/got.jsonl` ;
    - `turn/steer` → `{"turnId":<actif>}` ; `turn/interrupt` → `{}`, puis `turn/completed` `interrupted` ;
    - `thread/compact/start`, `skills/list` → réponses des fichiers du même nom ;
    - réglages :
      - `FAKE_CODEX_HANG_INIT=1` ;
      - `FAKE_CODEX_EXIT_AFTER=<n>` : sort avec 1 et écrit « boom » sur stderr après le tour `n` ;
      - `FAKE_CODEX_SLOW_THREAD=1` : `thread/start` ne répond qu'après une ligne `go` dans `$FAKE_DIR/gate` ;
      - `FAKE_CODEX_TURN_REPLY_LATE=1` : la réponse de `turn/start` part après les deux premières notifications ;
    - fin d'entrée → sortie.
- [ ] **Step 1 : schéma de référence** (aucun réseau ; le dossier temporaire est effacé ensuite) :

  ```bash
  tmp=$(mktemp -d) && CODEX_HOME="$tmp/home" codex app-server generate-json-schema --experimental --out "$tmp/schema"
  ```

  - `methods-0.179.0.txt` reçoit, une par ligne et triées, les méthodes des unions `ClientRequest`,
    `ServerNotification` et `ServerRequest` du schéma ; rien d'autre du schéma n'est commité.
  - Les fixtures JSON des tâches 1 à 9 sont écrites depuis le schéma laissé dans `$tmp` le temps de la tâche, puis
    depuis la documentation publique.
  - Si la commande échoue hors ligne ou lit autre chose que son `CODEX_HOME`, s'arrêter et le signaler.
- [ ] **Step 2 : tests rouges** :
  - `launch.rs` :
    - `argv_exact` (ni `--no-daemon`, ni `proxy`) ;
    - `initialize_params_exact` (`experimentalApi` sous `capabilities`, aucun `requiredHumanApproval`) ;
    - `version_from_user_agent` ;
    - `probe_absent_vs_invalid` (`-32601` → faux ; `-32602` → vrai).
  - `codex/mod.rs` : `capabilities_j7c` (table exacte).
  - `methods_used_exist` : chaque méthode envoyée ou traitée par `chat/codex/` figure dans `methods-0.179.0.txt`
    (liste tenue par une constante `METHODS` de `launch.rs`, complétée par les tâches 2 à 8).
  - `codex_rpc.rs` : tests de J6b inchangés, verts sur la nouvelle base.
  - `tests/chat.rs` (démon réel, Unix ; `agents.codex.command` = `fake-codex.sh` ; dépôt approuvé) :
    - `codex_handshake_order` : `in.jsonl` = `initialize`, `initialized`, `account/read`, `config/read` ;
    - `codex_env_and_home` : aucune `NYRIS_*` dans `env-1`, `CODEX_HOME` du compte de test présent ;
    - `codex_not_logged_in` ;
    - `codex_handshake_timeout` (`FAKE_CODEX_HANG_INIT=1`, délai de 300 ms, processus arrêté) ;
    - `codex_missing_binary`.
- [ ] **Step 3 :** rouge ; **Step 4 :** implémenter ; **Step 5 :** verts, portes.
- [ ] **Step 6 :** commit « démon : serveur d'app Codex par chat, poignée de main et sondes ».

### Task 2 : fils et tours — `thread/start` après la confiance, `thread/resume`, politique explicite, `turn/start`, confirmation, `turn/interrupt`

**Files :**
- Create : `crates/nyris-daemon/src/chat/codex/policy.rs`,
  `crates/nyris-daemon/tests/fixtures/chat/codex/{thread-default.json,thread-full.json,turn-text.jsonl,turn-limit.jsonl}`.
- Modify : `crates/nyris-daemon/src/chat/{codex/mod.rs,mod.rs}`.
- Test : `#[cfg(test)]` de `policy.rs`, `codex/mod.rs`, `chat/mod.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâche 1 ; J7a `Db::{queue_put, queue_remove, chat_update, session_owner, session_set_owner}`,
  `state::agent_state`, J6b `Db::session_open`.
- Produces :
  - **`policy.rs`** (pur ; en-tête : §5.6 et §5.9 de la spec) :
    - `pub(crate) struct Policy { pub approval: Value /* "on-request", "never", … ou l'objet granulaire */, pub
      sandbox: Sandbox }` ; `pub(crate) enum Sandbox { ReadOnly, WorkspaceWrite, FullAccess }` ;
    - `Policy::thread_json(&self) -> (Value, &'static str)` (`sandbox` en chaîne kebab) et `Policy::turn_json(&self)
      -> (Value, Value)` (`sandboxPolicy` en objet `{"type": …}`) ; formes figées sur le schéma ;
    - `pub(crate) fn permission_of(level: &str) -> v1::Permission` :
      - `"default"` → `DEFAULT` ;
      - `"accept_edits"` ou `"acceptEdits"` → `ACCEPT_EDITS` ;
      - `"full_access"` ou `"full"` → `FULL_ACCESS` ;
      - tout autre texte → `DEFAULT`.
    - `pub(crate) fn default_policy(config_read: &Value) -> (Policy, bool /* accès complet ramené */)` :
      - lit `config.approval_policy` et `config.sandbox_mode` (snake_case) ;
      - absents → `on-request` + `workspace-write` ;
      - `sandbox_mode` qui n'est ni `read-only` ni `workspace-write` → `workspace-write`, et vrai ; avec `never`, la
        politique devient `on-request`.
    - `pub(crate) fn choose(level: v1::Permission, default: &Policy, gesture: bool) -> (Policy, bool /* accès
      complet non rejoué */)` :
      - `DEFAULT` → `default` ;
      - `ACCEPT_EDITS` → `on-request` + `workspace-write` ;
      - `FULL_ACCESS` avec `gesture` → `never` + `FullAccess` ;
      - `FULL_ACCESS` sans `gesture` → `default`, et vrai.
    - `pub(crate) fn thread_policy(level, default) -> Policy` : `choose(level, default, false)` sans jamais
      `FullAccess`.
    - `pub(crate) fn is_full(sandbox_policy: &Value) -> bool` : vrai pour tout `type` autre que `readOnly` et
      `workspaceWrite` (inconnu compris : on ferme).
  - **`chat/mod.rs`** (J7a) :
    - `Outgoing` gagne `pub gesture: bool`. Il vaut vrai pour un envoi de la requête 129 et pour l'invite de
      `create` ; tout autre envoi le met à faux (J7b, décision 11 : l'origine, jamais `composed`).
      **Amendement (pré-vol J7, C2)** : `Outgoing.gesture` est le **seul** porteur de l'origine pour tout J7 (le
      `ClaudeLaunch.full_access` de J7b en dérive : `niveau == Full && gesture`). Vrai aussi pour `QUEUE_OP_SEND` et
      pour `queue::flush_after_turn` d'une ligne non composée ; faux pour « Implement the plan. » (W3) et pour tout
      texte composé par Nyris. Le second fusionné de J7b et J7c retire tout autre porteur.
    - `create` n'ouvre la ligne `agent_sessions` que si `session_id` est connu (Claude, ou `resume_session`) ;
    - `pub(crate) fn Chats::session_started(&self, chat_id: &str, session_id: &str) -> Result<(), v1::Error>` :
      `chats.session_id`, ligne `agent_sessions` (`chat_id`, `cwd`, `agent`, `account_id`), `live_owner` =
      `chat:<id>`. Une session déjà tenue → `session_busy`. Appelée par l'adaptateur après `thread/start` ; J7e la
      reprend pour `session/new`.
  - **`codex/mod.rs`**, suite de la séquence :
    - **Fil** (après `check_trust`) :
      - sans `session_id` → `thread/start { cwd, model?, approvalPolicy, sandbox }` (`thread_policy`), puis
        `session_started(thread.id)` ;
      - avec → `thread/resume { threadId, cwd, model?, approvalPolicy, sandbox, excludeTurns: true }` ;
      - les deux en `-32601` → `chat_version_too_old`.
    - **Réglages rendus** : si `is_full(response.sandbox)`, la politique du prochain `turn/start` est forcée à
      `on-request` + `workspace-write`, avec l'avis « Accès complet non rejoué ». La même règle s'applique quand
      `default_policy` a ramené un accès complet lu dans `config/read`.
    - **Envoi**, `pub(crate) fn turn_params(thread: &str, out: &Outgoing, row: &ChatRow, default: &Policy) -> (Value,
      bool)` :
      - `{ threadId, clientUserMessageId: message_id, input: [{"type":"text","text":…,"text_elements":[]}],
        approvalPolicy, sandboxPolicy, model?, effort? }` ;
      - `row` est relu en base **à chaque tour** (modèle, effort, niveau) ; le bool est l'avis « Accès complet non
        rejoué » ;
      - avant l'envoi : `queue_put(kind "now", state "sent_unconfirmed")` et `Put(UserItem { id: message_id,
        confirmed: false })`.
    - **Confirmation** : `item/started` d'un `userMessage` dont `clientId` = `message_id` → `queue_remove`, et
      `UserItem.confirmed` vrai, sur le **même** élément (id = `message_id`).
    - **Tour** :
      - `turn/started` ou la réponse de `turn/start` → `active_turn`, `working`, `turn_working` = 1 ;
      - `pub(crate) fn end_turn(ctx, turn: &Value)`, appelée à `turn/completed`, pose `ChatTurn.last_end` :
        `completed` → `END_TURN` ; `interrupted` → `INTERRUPTED` ; `failed` → `LIMIT` si `error.codexErrorInfo`
        vaut `usageLimitExceeded` ou `rateLimitExceeded`, `ERROR` sinon (avec `ErrorItem`, code `chat_not_logged_in`
        si la variante d'authentification du schéma — nom figé au Step 1 de la tâche 1 — est présente) ;
      - `end_turn` remet aussi `turn_working` = 0, range les jetons du dernier `Out::Tokens` dans `ChatTurn` (tâche 3)
        et met l'état `DONE`. W2 y branche la file.
    - **Interruption** : `turn/interrupt { threadId, turnId }`. Sans `active_turn`, elle attend la réponse de
      `turn/start`. À `turn/completed` interrompu, les lignes `sent_unconfirmed` de type `steer` du chat passent dans
      le brouillon (`draft_append`, `Chat.draft`), comme le reçu de Claude.
    - **Envois pendant le démarrage** : les commandes ne sont lues qu'après le fil prêt ; l'ordre est gardé.
    - **Relance** : un `ChatSend` sur un chat `STOPPED` relance avec `thread/resume`. Politique du fil : `thread_policy` ;
      l'accès complet ne revient qu'au `turn/start` d'un envoi porteur d'un geste.
    - `METHODS` gagne `thread/start`, `thread/resume`, `turn/start`, `turn/interrupt`, `turn/started`,
      `turn/completed`, `item/started`.
- [ ] **Step 1 : tests rouges** :
  - `policy.rs` :
    - `default_policy_cases` (absent ; `never` + `workspace-write` gardé ; `danger-full-access` ramené avec vrai ;
      inconnu ramené) ;
    - `choose_table` (3 niveaux × geste) ;
    - `thread_policy_never_full` ;
    - `is_full_fail_closed` (`dangerFullAccess`, `externalSandbox`, `{}` → vrai) ;
    - `json_forms_exact` ;
    - `permission_of_cases`.
  - `codex/mod.rs` : `turn_params_exact` (identifiant, politique explicite, ligne relue).
  - `chat/mod.rs` : `gesture_only_from_send_and_create` ; `codex_create_opens_session_after_thread_start`.
  - `tests/chat.rs` :
    - `codex_end_to_end_text` :
      - `ChatCreate` « bonjour » → `thread/start` puis `turn/start` avec `clientUserMessageId` = `message_id` et
        `approvalPolicy` explicite ;
      - `userMessage` → ligne `chat_queue` effacée, un seul `UserItem` (le texte de l'agent arrive en tâche 3 ;
        l'adaptateur de la tâche 2 ne lit que `item/started` d'un `userMessage` et les notifications de tour) ;
      - `turn/completed` → `DONE`.
    - `untrusted_repo_never_starts_thread` : dépôt non approuvé → `chat_repo_untrusted`, et `in.jsonl` ne contient
      aucun `thread/start` ; après `ChatTrust`, un seul. Un hook ajouté ensuite → la relance est refusée avant
      `thread/resume`.
    - `config_full_access_never_replayed` (Review Focus 2) : `config-full.json`, chat arrêté puis relancé par un
      envoi composé par Nyris (`gesture` faux) → `thread/resume` et `turn/start` en `on-request` +
      `workspace-write`, avis exact, aucun `dangerFullAccess` dans `in.jsonl`.
    - `full_access_only_on_gesture` : ligne `chats.permission_level = "full_access"` ; un envoi tapé →
      `dangerFullAccess` sur ce tour ; l'envoi composé suivant → `workspaceWrite` et l'avis.
    - `returned_full_settings_forced_down` (`thread-full.json`).
    - `send_during_startup_sent_once` (Review Focus 3, `FAKE_CODEX_SLOW_THREAD=1`).
    - `interrupt_before_turn_id` (Review Focus 4, `FAKE_CODEX_TURN_REPLY_LATE=1`).
    - `usage_limit_ends_with_limit` (`turn-limit.jsonl` → `LIMIT`).
    - `codex_send_relaunches_dead_chat` (`FAKE_CODEX_EXIT_AFTER=1` → `ErrorItem` avec « boom » ; message suivant →
      `argv-2.txt`, puis `thread/resume` sur `thr_fake`).
    - `codex_old_server_too_old` (`thread/start` dans `absent` → `chat_version_too_old`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : fils et tours Codex, politique explicite, envoi confirmé ».

### Task 3 : éléments vers le modèle commun, historique par `thread/read`, confirmation au démarrage

**Files :**
- Create :
  - `crates/nyris-daemon/src/chat/codex/{convert.rs,history.rs}` ;
  - `crates/nyris-daemon/tests/fixtures/chat/codex/{turn-command.jsonl,turn-patch.jsonl,turn-mcp.jsonl,turn-children.jsonl,thread-read.json}`.
- Modify :
  - `crates/nyris-daemon/src/chat/{codex/mod.rs,mod.rs}` ;
  - `proto/nyris/v1/chat.proto` (section « J7c » d'`EditItem`) ;
  - `crates/nyris-app/src/chat/rows.rs`.
- Test : `#[cfg(test)]` de `convert.rs`, `history.rs`, `rows.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J7a `model::Op`, `TOOL_OUTPUT_TAIL`, `Chats::{attach, page, restore}` ; côté app, gpui-kit
  `DiffFile::parse_with(text, DiffParseOptions::new())` et `Diff::new(&state)`, comme `DiffTab` de J5b le fait pour
  `DiffPatch.text` (aucun découpage en blocs côté démon).
- Produces :
  - **`chat.proto`** : `EditItem { … // J7c
    string patch = 30; }`. Un patch non vide remplace `old_text` et `new_text`.
  - **`convert.rs`** (en-tête : `item.rs`, `ServerNotification.ts` de Codex) :
    - `pub(crate) struct Converter { cwd: PathBuf, main_thread: String, children: HashMap<String /* fil */, String /*
      élément parent */> }` ;
    - `Converter::notification(&mut self, method: &str, params: &Value, now_ms: i64) -> Vec<Out>`, avec
      `pub(crate) enum Out { Op(model::Op), Confirmed(String), TurnStarted(String), TurnCompleted(Value),
      Tokens(u64, u64), Ignored }`. Les tâches 6 et 8 y ajoutent leurs variantes.
    - `Converter::item(&mut self, item: &Value, done: bool) -> Vec<model::Op>` : la même correspondance pour un élément
      d'`item/started`, d'`item/completed` ou d'un tour de `thread/read`.

      | `ThreadItem.type` | Élément | Règle |
      |---|---|---|
      | `userMessage` | `UserItem` | id = `clientId` s'il existe, sinon l'id de l'élément ; texte = parties `text` jointes ; `confirmed` vrai |
      | `agentMessage` | `AgentText` | `item/agentMessage/delta` → `Append` ; terminé → `Put` `done` |
      | `reasoning` | `Reasoning` | `item/reasoning/summaryTextDelta` → `Append` ; durée à la fin |
      | `commandExecution` | `ToolItem` `Shell` | `summary` = première ligne de `command` ; `item/commandExecution/outputDelta` → `Append` ; `completed` et code 0 → `OK`, sinon `FAILED` (`declined` compris) ; `durationMs` |
      | `fileChange` | un `ToolItem` `apply_patch` par fichier, id `<item>:<n>` | `summary` = chemin relatif ; `edit { path, patch, created: kind add }` ; `item/fileChange/patchUpdated` remplace ; patch de plus de 256 Kio → `too_large` |
      | `mcpToolCall` | `ToolItem` `<serveur>.<outil>` | `summary` = premier argument texte ; `item/mcpToolCall/progress` → `Append` ; sortie = contenus texte |
      | `webSearch` | `ToolItem` `WebSearch` | `summary` = requête |
      | `collabAgentToolCall` | `ToolItem` `Agent` | `summary` = invite (120 caractères) ; ses fils receveurs entrent dans `children` |
      | `plan` | `AgentText` | `item/plan/delta` → `Append` (W3 en fait une carte) |
      | `contextCompaction` | `NoticeItem` « Conversation compactée » | — |
      | autre | ignoré | — |

    - Une notification dont `threadId` n'est pas le fil principal reçoit `parent` = `children[threadId]`, sinon
      `thread:<id>`.
    - `thread/tokenUsage/updated` → `Tokens`.
    - `error`, quand `willRetry` est faux → `ErrorItem` (message du serveur, passé par `redact`).
  - **`history.rs`** :
    - `pub(crate) const READER_DIR: &str = "run/codex-reader";` ;
    - `pub(crate) async fn read_thread(ctx: &ReaderCtx, thread_id: &str) -> Result<Vec<v1::ChatItem>, ReadError>`,
      avec `pub(crate) struct ReaderCtx { pub bin: PathBuf, pub codex_home: Option<PathBuf>, pub nyris_home: PathBuf,
      pub env: Option<Arc<Vec<(String, String)>>>, pub timing: ChatTiming }` et `pub(crate) enum ReadError {
      Oversized(u64), Failed(String) }`.
      - Processus à usage unique : `handshake`, `thread/read { threadId, includeTurns: true }`, `Converter::item` sur
        chaque élément, index depuis 0, arrêt.
      - Pas de `check_trust` : dossier neutre, ni création ni reprise de fil.
      - Ligne trop grande → `Oversized`.
    - `pub(crate) fn delivered(items: &[v1::ChatItem], message_id: &str) -> bool`.
  - **`chat/mod.rs`** (J7a), deux points de choix par protocole, que J7e complétera :
    - `async fn provider_history(&self, chat: &ChatRow) -> Result<Vec<v1::ChatItem>, v1::Error>` : Claude → J7a
      `transcript::load` ; Codex → `read_thread`. `Oversized(n)` → le seul avis « Historique trop volumineux pour
      être affiché (48 Mio) ».
      - `attach` et `page` d'un chat sans élément en mémoire l'appellent.
      - Pour Codex, `page` relit tout le fil puis découpe. *ponytail* : un processus par page manquante ; passer à
        `thread/turns/list` avec curseur si l'on remonte souvent au-delà de 2 000 éléments.
    - `async fn was_delivered(&self, chat: &ChatRow, message_id: &str) -> bool` : Claude → `contains_uuid` ; Codex →
      `read_thread` puis `delivered`, et faux sur erreur (le message redevient brouillon : le côté sûr).
      `restore` l'appelle à la place de `contains_uuid`.
    - **Amendement (pré-vol J7, C4)** : `ChatProtocol` de J7a a déjà la variante `Acp`. Les deux `match` l'écrivent
      en bras explicites, **sans joker** : `ChatProtocol::Acp => Ok(Vec::new())` dans `provider_history` (ACP n'a pas
      d'historique chez le fournisseur en J7) et `ChatProtocol::Acp => false` dans `was_delivered` (la ligne revient
      au brouillon : le côté sûr). J7e n'a donc pas à toucher ces `match`.
  - **App `rows.rs`** : un `edit` dont `patch` n'est pas vide est passé à `DiffFile::parse_with` puis rendu par `Diff`
    en mode unifié, sans barre d'outils (numéros de ligne vrais) ; sinon le diff de J7a.
  - `METHODS` gagne les notifications et `thread/read`.
- [ ] **Step 1 : tests rouges** :
  - `convert.rs` (fixtures) :
    - `agent_text_deltas_then_final` ;
    - `command_output_and_status` (code 1 → `FAILED` ; `declined` → `FAILED`) ;
    - `patch_one_tool_per_file` (deux fichiers → deux éléments, chemins relatifs, `created`) ;
    - `mcp_progress_appends` ;
    - `user_message_uses_client_id` ;
    - `child_thread_items_have_parent` ;
    - `unknown_item_ignored` ;
    - `history_same_items_as_stream` (un tour de `thread-read.json` donne les mêmes `id`, sortes et ordre que
      `turn-patch.jsonl`).
  - `history.rs` : `delivered_by_client_id`.
  - `tests/chat.rs` :
    - `stopped_codex_history_from_thread_read` (le lecteur tourne dans `run/codex-reader`, `in.jsonl` du lecteur
      sans `thread/start` ni `thread/resume`) ;
    - `oversized_history_is_notice` (Review Focus 5 : `thread-read.json` de 40 Mio → avis exact ; un envoi
      relance et le tour se fait) ;
    - `codex_unconfirmed_send_restored` (démon tué entre l'envoi et `item/started` ; au démarrage, un
      `clientId` présent dans `thread-read.json` efface la ligne ; un absent devient brouillon ; aucun `turn/start`).
  - App `rows.rs` : `patch_edit_rendered_with_line_numbers`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : éléments et historique Codex, confirmation au démarrage ».

### Task 4 : requêtes du serveur — refus provisoires, élicitation refusée, inconnues en erreur ; côté Codex de la couture

**Files :**
- Create : `crates/nyris-daemon/src/chat/codex/requests.rs`,
  `crates/nyris-daemon/tests/fixtures/chat/codex/turn-requests.jsonl`.
- Modify : `crates/nyris-daemon/src/chat/codex/mod.rs`.
- Test : `#[cfg(test)]` de `requests.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J7a `Incoming::Request`, `Peer::{respond, reject_unknown}`, `RequestId`.
- Produces (`requests.rs` ; en-tête : `common.rs`, `item.rs`, `permissions.rs`, `mcp.rs` de Codex ; Orca
  `codex-server-request-disposition.ts`) :
  - `pub(crate) enum CodexAsk { Command, FileChange, Permissions, UserInput { header: String /* première question */
    }, Elicitation, Unknown(String /* méthode */) }` : seulement ce que les refus et leurs avis lisent. W1 y ajoute
    les champs des cartes.
  - `CodexAsk::parse(method: &str, params: &Value) -> CodexAsk`.
  - `pub(crate) fn interim(ask: &CodexAsk) -> (Option<Value> /* None = rejet par erreur */, String /* avis */)` :
    réponses et avis exacts du Global Constraint.
  - **Point de branchement unique** : `pub(crate) fn on_ask(ctx: &AdapterCtx, peer: &Peer, id: RequestId, method:
    &str, params: &Value)`. Jusqu'à W1 : `parse`, puis `interim` → `Peer::respond` (ou `reject_unknown`), et l'avis.
  - **`codex/mod.rs`** : chaque `Incoming::Request` passe par `CodexAsk::parse`, puis `on_ask` ; aucun chemin ne
    laisse une requête sans réponse.
  - `METHODS` gagne les cinq requêtes et `serverRequest/resolved`.
- [ ] **Step 1 : tests rouges** :
  - `requests.rs` :
    - `parse_each_request` (fixtures du schéma) ;
    - `interim_table` (réponses JSON et avis exacts pour les six sortes ; `decline`, jamais `cancel`).
  - `tests/chat.rs` :
    - `codex_requests_answered_interim` : `turn-requests.jsonl` émet les cinq requêtes connues ; `got.jsonl` porte
      les cinq réponses exactes, dans l'ordre ; cinq avis ; le tour finit `END_TURN` ;
    - `unknown_server_request_answered` (Review Focus 1 : `item/tool/call` puis `x/new` → deux `-32601`, avis
      « Requête de Codex non prise en charge : x/new », tour fini).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : requêtes du serveur Codex toujours répondues ».

### Task 5 : pilotage (`turn/steer`), options par tour

**Files :**
- Modify : `crates/nyris-daemon/src/chat/{codex/mod.rs,mod.rs}`.
- Create : `crates/nyris-daemon/tests/fixtures/chat/codex/turn-long.jsonl` (un tour qui attend une ligne de
  `$FAKE_DIR/gate`).
- Test : `#[cfg(test)]` de `codex/mod.rs`, `chat/mod.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâches 2 et 3 ; J7a `SendMode::STEER`.
- Produces :
  - **`chat/mod.rs`** : `send` en mode `STEER` pendant un tour est accepté quand `Chat.capabilities.steer` est vrai ;
    sinon `unsupported`, comme en J7a. La ligne est `kind steer`, `sent_unconfirmed`. Claude a `steer` faux jusqu'à
    J7b : rien ne change pour lui. W7 remplace cette ligne par la règle de J7b.
  - **`codex/mod.rs`** :
    - un `Send` pendant un tour actif → `turn/steer { threadId, input, expectedTurnId: active_turn,
      clientUserMessageId }` ; confirmation par le `userMessage` du même `clientId` (tâche 2) ;
    - steer refusé (le tour actif a changé, ou est fini) → le message part en `turn/start` au tour suivant, avec le
      même identifiant : jamais deux envois, jamais perdu ;
    - **options par tour** : `turn_params` (tâche 2) relit `chats.{model, effort, permission_level}` à chaque
      `turn/start`. `ChatSetOptions` de J7b n'a donc qu'à écrire la ligne (W3).
  - `METHODS` gagne `turn/steer`.
- [ ] **Step 1 : tests rouges** :
  - `chat/mod.rs` : `steer_needs_capability` (Claude → `unsupported` ; capacité vraie → accepté, ligne `steer`).
  - `tests/chat.rs` :
    - `codex_steer_during_turn` (`turn-long.jsonl` : `turn/steer` avec `expectedTurnId` = `turn-1` et
      `clientUserMessageId` ; ligne effacée à son `userMessage`) ;
    - `steer_after_turn_end_becomes_turn_start` (le faux refuse le steer → un seul `turn/start` porteur du même
      identifiant) ;
    - `model_change_applies_next_turn` (ligne `chats.model` changée entre deux tours → `model` du second
      `turn/start`, un seul `argv`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : pilotage et options par tour pour Codex ».

### Task 6 : diff de tour, étapes du plan, plan proposé

**Files :**
- Modify : `crates/nyris-daemon/src/chat/codex/{convert.rs,mod.rs}`.
- Create : `crates/nyris-daemon/tests/fixtures/chat/codex/turn-plan.jsonl`.
- Test : `#[cfg(test)]` de `convert.rs` ; `tests/chat.rs`.

**Interfaces :**
- Produces (`convert.rs`) :
  - `turn/diff/updated` → `Out::TurnDiff(String)`. L'adaptateur garde le dernier diff du tour.
  - `pub(crate) fn diff_stats(unified: &str) -> Vec<(String /* chemin relatif */, u32 /* + */, u32 /* − */)>` : en-têtes
    `+++ b/…` ; lignes `+` et `-` hors en-têtes ; `/dev/null` géré.
  - À `end_turn`, s'il y a au moins un fichier, `NoticeItem` « 3 fichiers · +42 −7 » (singulier « 1 fichier »). W4 le
    remplace par `TurnSummary`.
  - `turn/plan/updated` → un seul `ToolItem` `Plan` par tour (id `plan:<turn>`), remplacé à chaque mise à jour :
    - `summary` = « 2/5 étapes » ;
    - `output` = une ligne par étape, `✓` fait, `◐` en cours, `○` à faire ;
    - `pub(crate) enum StepMark { Pending, InProgress, Completed }` (valeurs `pending`, `inProgress`, `completed` du
      schéma ; inconnue → `Pending`) ;
    - `pub(crate) fn plan_steps(params: &Value) -> Vec<(String, StepMark)>`, que W4 reprend pour `PlanSteps`.
  - `item/plan/delta` : tâche 3 (`AgentText`).
  - `METHODS` gagne `turn/diff/updated`, `turn/plan/updated`, `item/plan/delta`.
- [ ] **Step 1 : tests rouges** :
  - `convert.rs` :
    - `diff_stats_cases` (ajout, suppression, renommage, deux fichiers) ;
    - `plan_steps_marks` ;
    - `plan_item_replaced_not_duplicated`.
  - `tests/chat.rs` : `codex_turn_summary_notice` (avis exact après un tour `turn-patch.jsonl`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : diff de tour et étapes du plan de Codex ».

### Task 7 : compactage, skills

**Files :**
- Modify : `crates/nyris-daemon/src/chat/codex/{mod.rs,launch.rs}`.
- Create : `crates/nyris-daemon/tests/fixtures/chat/codex/skills-list.json`.
- Test : `#[cfg(test)]` de `codex/mod.rs` ; `tests/chat.rs`.

**Interfaces :**
- Produces :
  - **`/compact`** : un envoi dont le texte, sans espaces autour, vaut exactement `/compact` →
    `thread/compact/start { threadId }`. Il n'y a pas de `turn/start`, la ligne `chat_queue` est effacée à la
    réponse, et `thread/compacted` donne l'avis « Conversation compactée ». Pendant un tour → `chat_busy`.
  - **Skills** :
    - `skills/list { cwds: [cwd] }` est lu à la poignée de main et rafraîchi sur `skills/changed` ; il est gardé dans
      l'adaptateur. J7d le montrera dans le menu `/`.
    - `pub(crate) fn skill_inputs(text: &str, skills: &[(String, PathBuf)]) -> Vec<Value>` : chaque `$nom` connu du
      texte ajoute `{"type":"skill","name":…,"path":…}` à `input` (le texte reste tel quel), comme la TUI de Codex.
  - **Bifurcation** : rien en J7c seul. `thread/fork { threadId, lastTurnId }` (documenté) couvre « depuis un
    message » sans `thread/revert`, et arrive par W6 avec `ChatFork`.
  - `METHODS` gagne `thread/compact/start`, `thread/compacted`, `skills/list`, `skills/changed`.
- [ ] **Step 1 : tests rouges** :
  - `codex/mod.rs` : `skill_inputs_known_only` (`$review` connu → un élément ; `$inconnu` → aucun).
  - `tests/chat.rs` :
    - `compact_command` (`in.jsonl` : `thread/compact/start`, aucun `turn/start` ; avis) ;
    - `skill_input_sent`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : compactage et skills de Codex ».

### Task 8 : limites, titre, objectif

**Files :**
- Modify : `crates/nyris-daemon/src/chat/codex/{convert.rs,mod.rs}`, `crates/nyris-daemon/src/usage/codex_limits.rs`
  (J6d).
- Create : `crates/nyris-daemon/tests/fixtures/chat/codex/{turn-rate-limits.jsonl,turn-name-goal.jsonl}`.
- Test : `#[cfg(test)]` de `convert.rs`, `codex_limits.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J6d `parse_rate_limits`, `Db::reading_put`, publication `UsageChanged`.
- Produces :
  - **`codex_limits.rs`** : `pub(crate) fn Usage::on_codex_limits(&self, account_id: &str, update: &Value, now_ms:
    i64)`.
    - `update` = `params` d'`account/rateLimits/updated` (`{ rateLimits }`, mise à jour **partielle**).
    - Passé par `parse_rate_limits` ; seules les fenêtres présentes sont rangées : un champ nul n'efface rien.
    - Même rangement et même `UsageChanged` que la lecture de J6d.
  - **`convert.rs`** : `Out` gagne `Limits(Value)`, `Title(String)`, `Goal(String)`.
    - `thread/name/updated` → `Title` : `Chat.title`, `title_source = "agent"`, sauf si `title_source` vaut `user`.
      La génération de titre de J7f s'en dispense.
    - `thread/goal/updated` → `Goal` : `NoticeItem` « Objectif : <objectif> ». W5 y ajoute `Chat.goal`.
    - `thread/prediction/updated` → ignoré jusqu'à W5 (aucun champ où la montrer).
  - `METHODS` gagne `account/rateLimits/updated`, `thread/name/updated`, `thread/goal/updated`.
- [ ] **Step 1 : tests rouges** :
  - `codex_limits.rs` : `sparse_update_keeps_other_window` (secondaire absente → l'ancienne lecture reste).
  - `convert.rs` : `title_from_agent_not_over_user` ; `goal_notice_exact`.
  - `tests/chat.rs` : `codex_rate_limits_feed_usage` (`UsageGet` montre la fenêtre du compte du chat) ;
    `codex_title_updates_chat`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : limites, titre et objectif depuis Codex ».

### Task 9 : attribution depuis les modifications de fichiers

**Files :**
- Modify : `crates/nyris-daemon/src/chat/codex/{convert.rs,mod.rs}`.
- Test : `#[cfg(test)]` de `convert.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes :
  - J6e `nyris_runtime::agents::hash::line_hash` ;
  - J6a `Db::agent_lines_add` ;
  - la règle de chemins sûrs de J6e (chemin sous la racine de l'espace), la même que J7b tâche 11.
- Produces :
  - `pub(crate) fn added_line_hashes(patch: &str) -> Vec<u64>` : lignes `+` hors `+++`, passées par `line_hash`
    (les lignes courtes sont ignorées par `line_hash` lui-même).
  - Au `item/completed` d'un `fileChange` dont `status` vaut `completed` : pour chaque fichier sous la racine,
    `agent_lines_add(workspace, chemin relatif, hashes, "codex", now)`. Un chemin hors de la racine, ou un échec,
    n'est pas rangé.
  - Merge note : J7b déplace `line_hashes` du hook dans `nyris-runtime` (`tool_line_hashes`). J7c ne s'en sert pas :
    le patch du serveur d'app suffit, sans conflit.
- [ ] **Step 1 : tests rouges** :
  - `convert.rs` : `added_lines_only` (en-têtes et lignes `-` exclus) ;
  - `tests/chat.rs` :
    - `codex_patch_attributed` (`AttributionGet` de J6e marque les lignes ajoutées par `turn-patch.jsonl`) ;
    - `failed_patch_not_attributed` ;
    - `outside_root_ignored`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : attribution des lignes écrites par Codex ».

### Task 10 : bout en bout, erreurs de Codex dans l'app, branchement de J7b s'il est là, notices, `features.md`

**Files :**
- Modify :
  - `crates/nyris-daemon/tests/chat.rs` ;
  - `crates/nyris-app/src/chat/errors.rs` ;
  - `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `crates/nyris-daemon/tests/fixtures/chat/README`.
- Si J7b est fusionné : `crates/nyris-daemon/src/chat/{codex/*,mod.rs}`, relus avant d'y toucher.
- Test : ceux de la tâche ; `#[cfg(test)]` de `errors.rs`.

**Interfaces :**
- Consumes : tout J7c ; J7a `errors::surface` ; si J7b est là, sa tâche 1 (`cards::*`, `Answer`, `CardBody`,
  `ChatCmd::Respond`), sa tâche 3 (`set_options`), sa tâche 5 (fin de tour de la file) et sa tâche 7 (`Chats::fork`).
- Produces :
  - **`errors.rs`** (J7a) :
    - `surface(code, agent, detail)` tire ses noms de `fn names(agent) -> (&str /* produit */, &str /* court */)`
      (`claude` → « Claude Code », « Claude » ; `codex` → « Codex », « Codex ») ;
    - `pub(crate) const CODEX_INSTALL_URL: &str = "https://github.com/openai/codex";` (à relire une fois par le
      propriétaire) ;
    - « Mettre à jour » tape `codex update` dans un onglet intitulé « Mise à jour de Codex » ;
    - « Se connecter » passe par l'onglet de connexion de J6d (`codex login`).
    - Textes Codex : « Codex n'est pas installé », « Codex n'est pas connecté », « Codex <detail> ne parle pas le
      mode chat de Nyris », « Codex n'a pas répondu au démarrage ».
- [ ] **Step 1 : tests** :
  - `chat_codex_end_to_end` (démon réel, faux serveur, dépôt d'abord non approuvé) :
    - « Nouveau chat avec Codex » (`ChatCreate`) → `chat_repo_untrusted`, aucun processus ; `ChatTrust` ; nouvel
      essai ;
    - « bonjour » : texte en flux, une commande, un patch (diff avec numéros), un outil MCP ;
    - une approbation refusée avec l'avis (ou, après le branchement, une carte) ;
    - avis du résumé de tour, `DONE` puis `IDLE` une fois vu ;
    - Échap pendant un second tour → `INTERRUPTED` ;
    - `ChatStop`, puis un message → `thread/resume` explicite, puis tour.
  - `errors.rs` : `codex_error_texts_exact` (chaque code de la table de J7a pour `codex`).
- [ ] **Step 2 : branchement de J7b** (Couture). Juste avant de fusionner J7c, fusionner `j3-projets` dans la
  branche, puis `grep -q "message ChatRespond" proto/nyris/v1/chat.proto` :
  - **absent** : rien à faire ici ; le noter dans le rapport. La tâche 12 Step 2 de J7b fera **W1 à W7** depuis la
    table de la Couture (amendement du plan J7b), et sa tâche 5 expose `queue::flush_after_turn` ;
  - **présent** : faire W1 à W7, relire la tâche 1 de J7b pour les signatures exactes, puis ajouter les tests.

  Les sept branchements :
  - **W1** (réponses : la table de la Couture) :
    - `CodexAsk` gagne les champs des cartes (commande, `availableDecisions`, chemins, `permissions` demandées,
      `reason`, questions avec `id`, `header`, `question`, options, `isOther`) ;
    - `on_ask` appelle `cards::open(model, "ask:<id JSON-RPC>", body)` et garde `item_id → (RequestId, CodexAsk)` ;
    - `Command` et `FileChange` → `PermissionCard` (`tool` = « Shell » ou « apply_patch », `summary`, `edit` avec
      `patch` pour un fichier) ; `always_label` = « Oui, et ne plus demander pour cette session » si
      `acceptForSession` est dans `available`, vide sinon ;
    - `Permissions` → `PermissionCard { tool: "Permissions", summary: reason }`, même libellé ;
    - `UserInput` → `QuestionCard` (une `Question` par question ; `freeform` = `is_other`) ;
    - bras `ChatCmd::Respond { item_id, answer }` : `Allow` → `accept`, `AllowAlways` → `acceptForSession`,
      `Deny { message }` → `decline` (puis, si `message` n'est pas vide, un `turn/steer` avec ce texte, composé par
      Nyris), `Cancel` → `cancel`, `Questions(a)` → la carte de réponses, dans l'ordre des identifiants gardés ;
      réponse, puis `cards::close` ;
    - **Amendement (pré-vol J7, C2)** : le texte du `Deny { message }` est celui de l'utilisateur, tapé dans la
      carte : `composed` faux, quelle que soit l'amorce que Nyris y ajoute (cela remplace « composé par Nyris »
      ci-dessus). `turn/steer` ne porte pas de politique ;
    - `serverRequest/resolved` d'une carte ouverte → `cards::close(…, CARD_STATE_EXPIRED, "")` ;
    - les refus provisoires et leurs avis « Cartes de permission : J7b » sont retirés, sauf l'élicitation ;
    - l'interruption répond déjà `Cancel` à chaque carte, par `Chats::interrupt` de J7b.
  - **W2** : capacité `queue` vraie ; `end_turn` appelle la fonction de fin de tour de la file de J7b.
  - **W3** :
    - `Chats::set_options` sur un chat Codex écrit la ligne et `Chat` sans appeler `claude::options::apply` ;
      **Amendement (pré-vol J7, C3)** : l'adaptateur Codex gagne le bras `ChatCmd::SetOptions { reply, .. }` (variante
      de J7b, tâche 3), qui répond `Ok(Applied::default())` : les options partent au `turn/start` suivant ;
    - `pending_permission` suit la règle de J7b ;
    - sonde `collaborationMode/list` → capacité `plan_mode` ;
    - `turn_params` ajoute à chaque tour `collaborationMode { mode: "plan" | "default", settings: { model,
      reasoning_effort, developer_instructions: null } }`, toujours rempli ;
    - à la fin d'un tour en mode Plan, l'élément `plan` → `PlanApproval { markdown, continue_as }` ;
      `ApprovePlan` → `plan_mode` faux, niveau `continue_as`, puis un envoi composé par Nyris, **`gesture` faux**
      (**Amendement (pré-vol J7, C2)** : un clic n'est pas un « envoi tapé » de la spec §5.9 ; ce tour part au niveau
      Défaut même en accès complet) : « Implement the plan. » (**non vérifié**, à figer sur une capture) ; `KeepPlanning { message }` →
      envoi de `message` en mode Plan.
  - **W4** : `plan_steps` → `PlanSteps` (élément `plan:<turn>`) à la place du `ToolItem` `Plan` ; `diff_stats` →
    `TurnSummary` à la place de l'avis.
  - **W5** : `thread/prediction/updated` → `Chat.suggestion`, effacée à `turn/started` ; capacité `suggestions` ;
    `Goal` → `Chat.goal` en plus de l'avis.
  - **W6** :
    - `Chats::fork` d'un chat Codex → chat neuf dont l'adaptateur démarre par `thread/fork { threadId, lastTurnId?,
      cwd, approvalPolicy, sandbox }` (`thread_policy`, jamais l'accès complet), puis `session_started` ;
    - `provider_uuid` de chaque élément = identifiant de son tour ; `rewind` → `lastTurnId` = le tour d'avant ;
    - capacités `fork` et `fork_at_message` par sonde de `thread/fork` ; `check_trust` avant.
  - **W7** : la ligne `STEER` de la tâche 5 dans `Chats::send` est retirée au profit de la règle de J7b ;
    `UserItem.steered` est posé pour un `turn/steer`.

  Tests du branchement :
  - `codex_approval_card_round_trip` : carte `OPEN`, `ALLOW_ALWAYS` → `acceptForSession` dans `got.jsonl` ;
  - `codex_question_card_answers` ;
  - `codex_interrupt_cancels_cards` : `cancel` avant `turn/interrupt` ;
  - `codex_card_resolved_by_server_expires` ;
  - `codex_plan_mode_sends_collaboration_mode` ;
  - `codex_fork_at_turn` (`thread/fork` porte `lastTurnId`, sans accès complet) ;
  - `grep -rn "Cartes de permission : J7b" crates/nyris-daemon/src/chat/codex` est vide.
- [ ] **Step 3 : `THIRD_PARTY_NOTICES.md`** :
  - section Orca : formes des refus des requêtes du serveur d'app et forme de `collaborationMode` ;
  - section « OpenAI Codex (Apache-2.0) » : formes du protocole du serveur d'app, liste des méthodes du schéma 0.179.0
    en fixture.
- [ ] **Step 4 : `docs/features.md`** (lignes repérées par leur texte : les numéros du §8 de la spec sont décalés d'une
  ligne dans le fichier actuel) :
  - annotées :
    - « Codex: app-server per terminal… » : « serveur d'app par chat J7c ; historique bifurqué : J7c, branché avec
      J7b ; copie de conversation J14 » ;
    - « JSON-lines RPC peer… » : ajouter « Codex J7c » ;
    - « Transcript reading/streaming… » : ajouter « Codex J7c (`thread/read`) » ;
    - « Permission modes… » et « Fork a response; Plan mode » : « Codex J7c (cartes au second fusionné de J7b et
      J7c) » ;
    - « Suggested next prompt… » : « Codex J7c, au branchement de J7b ».
  - Aucune ligne cochée par J7c seul : chacune attend aussi J7b ou J7e.
- [ ] **Step 5 : `README` des fixtures**, vérifications manuelles du propriétaire, avec un `CODEX_HOME` de test :
  - le `clientId` d'un `userMessage` revient-il dans `thread/read` ?
  - `ThreadSettings` est-il gardé dans le rollout ?
  - formes réelles de `item/fileChange/patchUpdated` et des `changes[].diff` ;
  - `thread/read` sur un fil jamais chargé dans ce processus ;
  - texte envoyé après l'approbation d'un plan (W3) ;
  - le serveur sort-il à la fin d'entrée ?
- [ ] **Step 6 :** portes complètes, CI verte ; commit « J7c : bout en bout, erreurs de Codex, notices, features.md »
  (et « J7c : branchement de Codex sur les cartes de J7b » si le Step 2 a eu lieu).

## Merge notes

J7c part de `j3-projets` après J7a, à côté de J7b. Chaque implémenteur relit le fichier avant d'y toucher et ne vise que
des fonctions nommées.

- **`chat.proto`** : J7c n'écrit que `EditItem.patch = 30`, dans une section « J7c ». J7b écrit ses sections « J7b ».
  Le second fusionné garde les deux.
- **`chat/mod.rs`** : J7c y touche :
  - le bras `adapter(CodexAppServer)` ;
  - `Outgoing.gesture` ;
  - `create` (ligne de session différée) et `session_started` ;
  - `provider_history` et `was_delivered` ;
  - la ligne `STEER` de `send`.

  J7b y ajoute `respond`, `set_options`, `fork`, `queue_edit` et `ChatCmd::Respond`. Le second fusionné additionne ;
  la ligne `STEER` de J7c cède à la règle de J7b (W7). Si J7b passe l'origine d'un envoi autrement qu'`Outgoing.gesture`
  (`full_access` au lancement, décision 11 de J7b), le second fusionné garde un seul mécanisme, et `QUEUE_OP_SEND`
  compte comme geste.
- **`ChatCmd`** : le `match` de l'adaptateur Codex gagne le bras `Respond` au branchement (W1). Avant, J7b ne l'a pas :
  aucun bras mort.
- **`chats.permission_level`** : `permission_of` accepte les deux graphies possibles. Au branchement, garder celle que
  J7b écrit et retirer l'autre.
- **`tests/chat.rs`** : J7b et J7c ajoutent tous deux des tests en fin de fichier, dans des sections « J7b » et
  « J7c » ; le second fusionné garde les deux.
- **`agents/codex_rpc.rs`** (J6b) et **`usage/codex_limits.rs`** (J6d) : J7c seul y touche dans J7.
- **`nyris-runtime/src/chat.rs`**, `provider_history`, `was_delivered` : J7e y ajoutera ses bras ACP.
- **App** : `chat/rows.rs` (le rendu du patch, une branche) et `chat/errors.rs` (les noms par agent). J7b touche aussi
  `rows.rs` (cartes) : le second fusionné additionne.

## Reports : où ils vont

| Report | Où |
|---|---|
| Cartes, questions, file, options, mode Plan, étapes, résumé, suggestion, objectif, bifurcation de Codex (W1–W7) | second fusionné de J7b et J7c |
| Élicitation MCP (dont les approbations d'outils MCP en `on-request`) | refusée pour tout J7 (spec décision 22) |
| Menu `/` avec les skills de Codex, images (`localImage`) | J7d |
| Bascule ⌘⇧J, arrêt au repos, reprise après redémarrage ou limite (`LIMIT` est posé dès J7c), nommage | J7f |
| Pages d'historique au-delà de 2 000 éléments par `thread/turns/list` | quand le besoin se mesure (*ponytail* de la tâche 3) |

## Décisions du planificateur

1. **Le second fusionné branche, et le côté Codex vit dans la tâche 4 (`on_ask`, `reply`, `CodexAsk`)** — pourquoi :
   décision 26 de la spec. J7b et J7c ne se voient pas pendant leur exécution. Une seule fonction à remplacer rend le
   branchement identique dans les deux ordres. W2 à W7 restent masqués par capacité ou montrés avec les sortes de J7a
   jusque-là : rien ne casse si l'un d'eux tarde.
2. **J7c n'est pas « démon seul » : deux retouches d'app** — `rows.rs` rend `EditItem.patch`, `errors.rs` nomme Codex.
   Pourquoi : sans elles, un patch Codex n'aurait pas de diff (spec §5.8), et un chat Codex en erreur dirait « Claude
   Code n'est pas installé ».
3. **Politique explicite à chaque `thread/*` et à chaque `turn/start`, pas seulement au premier** — pourquoi : la
   politique d'un tour vaut aussi pour les tours suivants (`TurnStartParams`) ; un envoi automatique après un tour en
   accès complet doit redescendre sans relancer le processus.
4. **L'accès complet ne part que dans le `turn/start` d'un envoi porteur d'un geste ; jamais dans `thread/start`,
   `thread/resume` ni `thread/fork`** — pourquoi : c'est la forme Codex de « seul un envoi tapé relance en accès
   complet ». Le geste est l'origine de l'envoi (requête 129, création), comme la décision 11 de J7b, jamais un champ
   du protocole.
5. **Un accès complet lu dans `config/read` est ramené à `workspace-write`, avec l'avis ; `is_full` ferme sur tout bac
   à sable inconnu** — pourquoi : sinon le niveau Défaut rejouerait l'accès complet du `config.toml` sans choix dans
   Nyris, ce que §5.6 interdit au retour de `ThreadSettings`. Mieux vaut l'empêcher avant l'envoi.
6. **`EditItem.patch = 30`, seul numéro du bloc J7c** — pourquoi : Codex donne un patch unifié, pas un ancien et un
   nouveau texte. Reconstruire ces textes perdrait les numéros de ligne, alors que le rendu de patch de J5b existe déjà.
7. **Aucun type de J7b recréé** (`PlanSteps`, `TurnSummary`, `suggestion`, `goal`, cartes) — pourquoi : deux types
   pour une même chose survivraient à la fusion. Jusque-là, Codex montre les étapes en `ToolItem` « Plan », le
   résumé et l'objectif en avis, et sa prédiction est ignorée.
8. **Historique et confirmation au démarrage par un lecteur `thread/read` à usage unique, dans un dossier neutre** —
   pourquoi : `thread/resume` ferait de Nyris l'écrivain de la session, juste pour la lire ; un dossier neutre ne charge
   aucune configuration de dépôt et n'accorde aucune confiance. `thread/resume` part avec `excludeTurns: true` : un
   long fil ne peut pas bloquer la reprise sur une ligne de plus de 32 Mio.
9. **Le `clientId` d'un `userMessage` confirme un envoi ; absent du fil au démarrage, le message redevient brouillon**
   — pourquoi : c'est l'écho documenté de `clientUserMessageId`. Si `thread/read` ne le garde pas (à vérifier), le
   côté sûr est le brouillon, jamais un second envoi.
10. **Bifurcation « depuis un message » par `thread/fork { lastTurnId }`, sans `thread/revert`** — pourquoi :
    `ThreadForkParams` porte `lastTurnId` (« fork through, inclusive ») ; une seule requête au lieu de bifurquer puis
    revenir en arrière.
11. **Capacités honnêtes en J7c seul** : `queue`, `fork`, `fork_at_message`, `plan_mode`, `suggestions` fausses jusqu'au
    branchement, `images` et `slash_commands` fausses jusqu'à J7d, et aucune sonde dont le résultat n'aurait pas de
    lecteur (C6) — pourquoi : la spec interdit un
    contrôle affiché qu'un agent ne sait pas faire.
12. **`CodexRpc` de J6b passe sur `Peer`** — pourquoi : la spec §5.3 veut un seul code pour tous les tubes JSON ; J7c est
    le plan de Codex. L'interface et les tests de J6b ne changent pas.
13. **Le schéma de 0.179.0 n'est commité que comme liste de méthodes**, et le test `methods_used_exist` vérifie chaque
    méthode utilisée — pourquoi : le schéma entier est gros et généré ; la liste suffit pour détecter un renommage à
    la prochaine version.
14. **`/compact` exact devient `thread/compact/start`** — pourquoi : spec §5.10. C'est aussi le seul appelant de la
    méthode en J7c seul.

## Relecture du plan

- **Couverture de la spec** : chacune des 10 lignes du §7 J7c a sa tâche. Les règles suivantes sont toutes dans les
  Global Constraints et les tests :
  - §5.6 : lancement, poignée de main, politique explicite, requêtes, confiance ;
  - §5.9 : relances au niveau Défaut ;
  - §5.10 : `clientUserMessageId` ;
  - §5.15 : aucun `thread/start` avant le oui.

  `thread/revert` est remplacé par `lastTurnId` (décision 10). Le mode Plan, la bifurcation et la suggestion
  arrivent au branchement (W3, W5, W6).
- **Numéros** : aucun `Request`, `Response` ni `Event` ; `EditItem.patch = 30` seul ; 31–34 libres.
- **Types** : les noms suivants sont repris tels quels de tâche en tâche et dans la couture :
  - `Outgoing.gesture`, `turn_params`, `end_turn`, `session_started` (tâche 2) ;
  - `Converter`, `Out`, `read_thread` (tâche 3) ;
  - `CodexAsk`, `interim`, `on_ask` (tâche 4) ;
  - `diff_stats`, `plan_steps` (tâche 6).
- **Review Focus** : chacun des cinq cas a son test dans la tâche qui le possède (4, 2, 2, 2, 3).
- **C6** : `requests.rs` ne livre que les formes de refus ; les réponses d'acceptation sont des données de la Couture,
  écrites par W1. `StepMark`, `Out::Tokens` (lu par `end_turn`) et `skills` (lu par `skill_inputs`) ont un appelant.
- **Les deux ordres** : J7c second → tâche 10 Step 2 fait W1–W7 ; J7b second → sa tâche 12 Step 2 doit faire W1–W7
  (amendement demandé) et sa tâche 5 exposer `queue::flush_after_turn`.
- **Proportion** : 10 tâches comme la spec ; signatures et tests, sans corps.
