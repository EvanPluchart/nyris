# J7a — Socle chat et Claude de base : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J7 compte six plans, **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f** (spec §7). **J7a** (ce plan, 13 tâches)
part de `j3-projets` **après la fusion des cinq plans J6**. Il pose tout le socle commun aux trois protocoles et un chat
Claude qui écrit, s'interrompt et survit à la fermeture de l'app :
- le contrat `chat.proto` et la table des numéros de tout J7 ;
- la migration `0012` de tout J7 ;
- la supervision des processus ;
- le pair JSON-lines ;
- le modèle commun et son flux ;
- la confiance du dépôt ;
- l'adaptateur Claude ;
- les états et les sessions des chats ;
- la vue `chat` et un composer de base ;
- les surfaces ;
- les erreurs actionnables.

Les permissions de Claude sont refusées avec l'avis « Cartes de permission : J7b ».

**Goal :**
- depuis « Nouvel agent… » (surface Chat) ou « Nouveau chat avec Claude », un chat Claude s'ouvre dans un onglet ;
- il montre la réponse en flux, s'interrompt par Échap, continue quand on ferme et rouvre l'app, et repart sur sa
  session au message suivant s'il a été arrêté ;
- son état apparaît sur l'onglet, dans la section Agents, dans ⌘J et dans les notifications, comme un terminal d'agent ;
- un message envoyé n'est jamais ni perdu ni envoyé deux fois, même si le démon tombe ;
- un dépôt jamais approuvé n'exécute rien sans la question de confiance.

**Architecture :**
- **Démon**, nouveau module `crates/nyris-daemon/src/chat/` :
  - `mod.rs` : registre `Chats`, un acteur par chat vivant ;
  - `model.rs` : éléments, mémoire bornée, deltas ;
  - `stream.rs` : `StreamData`, découpage, pages ;
  - `jsonl.rs` : pair à deux dialectes ;
  - `trust.rs` ;
  - `state.rs` : `AgentState` d'un chat ;
  - `claude/{mod.rs,launch.rs,convert.rs,transcript.rs}`.
- **Supervision des processus** : `crates/nyris-daemon/src/process.rs`, extrait de `projects/git.rs`.
- **Base** : `db/chats.rs`.
- **Runtime** : `nyris-runtime/src/chat.rs` donne le protocole de chat de chaque agent du catalogue, lu par le démon et
  par l'app.
- **App** : module `crates/nyris-app/src/chat/` :
  - `model.rs`, pur ;
  - `view.rs`, `rows.rs`, `text_cache.rs` ;
  - `composer.rs` ;
  - `errors.rs`, `trust_dialog.rs` ;
  - la sorte `"chat"` de `view_slot.rs` (J4b, J5b).
- **États** : ceux des chats entrent dans `AgentStates` de `daemon_link.rs` (J6a). Pastille, section Agents, ⌘J, titre
  et notifications de J6c les lisent donc sans code de plus.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, `sha2` 0.11, `uuid` 1 (v4, v7),
`libc` 0.2, gpui `=0.3.0`, gpui-kit `1.0.0`. Composants :
- `gpui_kit::component::message_scroller::{MessageScroller, MessageScrollerState}` ;
- `gpui_kit::base::{TextViewState, TextViewMotion}` ;
- `TextareaState::auto_grow` ou `EditorState` (gpui-base) ;
- le composant `diff` de gpui-component.

**Aucun crate nouveau** (spec §3). `crates/nyris-protocol/build.rs` gagne `nyris/v1/chat.proto`.

**Spec :** `docs/superpowers/specs/2026-12-24-j7-chat-design.md` (commit `8197130`). Sections utilisées :
- §2 objectifs ; §3 en entier ;
- §5.1 à §5.5 en entier ; §5.8 ;
- §5.9 : relances automatiques, cartes refusées seulement ;
- §5.10 : champ, identifiant par message, Tab non utilisé en J7a ;
- §5.12 : arrêt au repos (relance au message seulement), erreurs actionnables, environnement ;
- §5.13 : surface par défaut, dialogue, menu ▾ ;
- §5.14 : titre initial ; §5.15 ; §5.18 ;
- §5.19 : ligne J7a, codes d'erreur ;
- §5.20 : Échap, ↩ ; §5.21 : valeurs par défaut ;
- §5.22, §5.23 ;
- §6 : lignes J7a ; §7 « J7a » ; §8 : lignes J7a ;
- §9 : décisions 1, 4, 5, 6, 8, 9, 11, 15, 18, 19, 22, 23, 25, 26.

Contrôle du constructeur : `.superpowers/sdd/j7-spec-builder-check.md`. Plans modèles : `2026-12-24-j6a-socle-agents.md`,
`2026-12-24-j6c-attention.md`.

**Sources (MIT) :**
- Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
  - `src/main/jsonl-rpc/` (pair, `peer-oversized-record.ts`) ;
  - `src/main/native-chat/` (surface, environnement, `structured-agent-session-history-adoption.ts`) ;
  - `src/main/claude/` (lancement en `stream-json`, `claude-command-catalog-probe.ts`, `claude-kept-agent-query.ts`).
- SDK Python de Claude Agent (MIT) : `query.py`, `subprocess_cli.py`, types des messages, pour les formes du
  protocole de contrôle, lus en ligne.

Chaque fichier qui reprend une valeur ou une forme le dit dans son en-tête ; notices en tâche 13.

## Numéros de tout J7 (table fixe, reprise telle quelle par J7b à J7f)

Points de départ (en-tête de J6e) : `Request` 126, `Response` 68, `Event` 23, `Workspace` 54, `WorkspaceUpdate` 26,
`WorkspaceCreate` 23, `TerminalCreate` 19, `TerminalInfo` 25, `OperationResult` 9, `AgentHookEvent` 26. `AgentSeen` 2
est réservé à J7a par J6c. `AgentChanged` (J6a : `terminal_ids` = 1) et `AgentLaunch` (J6b : 1–6) sont relus dans les
plans J6.

| Message ou ressource | J7a | J7b | J7c | J7d | J7e | J7f |
|---|---|---|---|---|---|---|
| `Request` (oneof de `daemon.proto`) | 126–133 | 134–137 | — | 138–140 | — | 141–145 |
| `Response` (oneof) | 68–70 | — | — | 71–72 | — | — |
| `Event` (oneof) | 23 | — | — | — | — | — |
| **Chaque message ou enum que J7a crée dans `chat.proto`** (champs, variantes d'un `oneof`, valeurs d'enum) | 1–19 | 20–29 | 30–34 | 35–39 | 40–44 | 45–59 |
| Messages créés par J7b à J7f | — | les siens, en entier | idem | idem | idem | idem |
| `AgentSeen` (`agent.proto`) | 2 `chat_ids` | — | — | — | — | — |
| `AgentChanged` | 2 `chat_ids` | — | — | — | — | — |
| `AgentLaunch` | 7 `surface` | — | — | — | — | — |
| `TerminalCreate` / `TerminalInfo` | — | — | — | — | — | 19–20 / 25–26 |
| `OperationResult` | — | — | — | — | — | 9 `search_hits` |
| `Workspace`, `WorkspaceUpdate`, `WorkspaceCreate`, `AgentHookEvent` | — | — | — | — | — | — (libres après J7 : 54, 26, 23, 26) |
| Migration | `0012_chat.sql`, toutes les tables de J7 | aucune | aucune | aucune | aucune | aucune |
| Capacité | `chat.v1` (`CAP_CHAT`) | — | — | — | — | `chat.history.v1` |

**Requêtes et réponses nommées :**

| Plan | Requêtes | Réponses |
|---|---|---|
| J7a | 126 `ChatCreate`, 127 `ChatList`, 128 `ChatAttach`, 129 `ChatSend`, 130 `ChatInterrupt`, 131 `ChatStop`, 132 `ChatTrust`, 133 `ChatPage` | 68 `Chat`, 69 `Chats`, 70 `ChatTrustState` |
| J7b | 134 `ChatRespond`, 135 `ChatSetOptions`, 136 `ChatFork`, 137 `ChatQueueEdit` | — |
| J7d | 138 `ChatMentionSearch`, 139 `ChatDraftSet`, 140 `ChatStash` | 71 `ChatMentions`, 72 `ChatStashList` |
| J7f | 141 `ChatSwitchSurface`, 142 `ChatUpdate`, 143 `ChatArchive`, 144 `ChatHistorySearch`, 145 `ChatHandoff` | — |

L'événement est 23 `ChatsChanged`.

**Règles de la table :**
- Une colonne vide n'ajoute rien à ce message. Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne
  déborde jamais sur le bloc d'un autre.
- Dans `chat.proto`, chaque plan écrit ses messages et ses champs dans une section commentée « J7x » à la fin du
  fichier ou du message. Deux plans parallèles ne touchent donc pas les mêmes lignes.
- Si un plan J6 a pris l'un de ces numéros à sa fusion, la tâche 1 renumérote à la valeur libre suivante et met à jour
  cette table **avant tout le reste**, dans ce fichier.

**Écarts avec les noms indicatifs du §5.19 de la spec :**
- Pas de `ChatDetach` : le `Detacher` de `mux.rs` envoie déjà `TerminalDetach { stream_id }` pour tout flux, et le
  démon le passe aussi aux chats (tâche 5).
- Pas de `ChatAttached` : `ChatAttach` porte le `stream_id` choisi par le client, comme `TerminalAttach`, et rend `Chat`.
- `ChatPage` est ajouté : les pages anciennes arrivent sur le flux.
- `ChatTrust` rend `ChatTrustState` : liste et empreinte.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 5 → 6 → 7 → 8 → 12d ∥ voie A : 9 → 10 → 11 → 12a) → 13.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{chat.proto,agent.proto,daemon.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/{client.rs,chat.rs,lib.rs}`, `nyris-daemon/src/{server.rs,db.rs,db/chats.rs,db/agents.rs}`, appelants de `SessionRow`, `migrations/0012_chat.sql`, `nyris-app/src/attention/mod.rs` (une ligne) |
| 2 | **D** (démon) | 3–8, 12d | `nyris-daemon/src/{process.rs,projects/git.rs,terminals/mod.rs,chat/*,agents/{mod.rs,sessions.rs,launch.rs},projects/{activity.rs,delete.rs},upkeep/cleanup/evidence.rs,usage/readings.rs,server.rs,main.rs}`, `nyris-runtime/src/proc.rs`, `tests/{chat.rs,fixtures/chat/**}` |
| 2 | **A** (app) | 9–11, 12a | `nyris-app/src/{chat/*,view_slot.rs,tab_bar.rs,daemon_link.rs,attention/mod.rs,sidebar/agents.rs,jump/{model.rs,mod.rs},notify.rs,agents/{launch_dialog.rs,menu.rs},commands.rs,keymap/defaults.rs,menus.rs,shell.rs}` |
| 3 | seule | 13 | bout en bout, bancs, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Plafond machine** : deux agents lourds au plus. Les voies D et A vont ensemble, chacune dans son worktree et son
  `target/`. Fusion de D, puis de A, avant 13.
- **Tâches 1 et 2 seules** : elles figent le contrat (dont le client et `ChatStream`) et le schéma. La voie A travaille
  ensuite sur faux démon (`test_support::fake_daemon_with`) ; la voie D ne touche jamais l'app.

**Fichiers que J7a crée :**
- protocole : `proto/nyris/v1/chat.proto` ;
- runtime : `crates/nyris-runtime/src/chat.rs` ;
- démon :
  - `crates/nyris-daemon/src/process.rs` ;
  - `crates/nyris-daemon/src/chat/{mod.rs,model.rs,stream.rs,jsonl.rs,trust.rs,state.rs}` ;
  - `crates/nyris-daemon/src/chat/claude/{mod.rs,launch.rs,convert.rs,transcript.rs}` ;
  - `crates/nyris-daemon/src/db/chats.rs`, `crates/nyris-daemon/migrations/0012_chat.sql` ;
  - `crates/nyris-daemon/tests/chat.rs`, `crates/nyris-daemon/tests/fixtures/chat/{fake-claude.sh,claude/*.jsonl}` ;
- app : `crates/nyris-app/src/chat/{mod.rs,model.rs,view.rs,rows.rs,text_cache.rs,composer.rs,errors.rs,trust_dialog.rs}`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J7a.

**Protocole et capacités**
- **Numéros** : la table ci-dessus.
- « Protocole additif, nouveau fichier `proto/nyris/v1/chat.proto` (importe `agent.proto` pour `AgentState` et
  `AgentLaunch`) ».
- « Un client sans `chat.v1` ne voit aucun chat ; les états des chats restent visibles dans la section Agents par
  `agent.v1`. Une app J7 face à un démon plus ancien masque « Nouveau chat » et ⌘⇧J, avec le toast « Démon trop ancien »
  de J4 §5.3. »
- **Trame : 16 Mio** : « un état plus gros est découpé en plusieurs trames, un élément seul plus gros est tronqué par le
  démon ». Morceaux de 8 Mio au plus.
- **Codes d'erreur stables de J7a** :
  - `chat_not_found`, `chat_agent_unsupported`, `chat_agent_missing` ;
  - `chat_repo_untrusted`, `session_busy`, `chat_busy` ;
  - `chat_process_failed`, `chat_handshake_timeout`, `chat_version_too_old`, `chat_not_logged_in` ;
  - `invalid_argument`, `unsupported`.

  Messages en anglais (convention du démon), passés par `redact` (J5a).

**Processus**
- **Lancement** : environnement de connexion du démon (J2) **sans aucune variable `NYRIS_*`**, plus
  `CLAUDE_CONFIG_DIR` du compte (J6d `home_of`, seulement hors compte `system`). Dossier = celui de l'espace ; stdin et
  stdout tubés ; stderr gardé dans un anneau de 64 Kio.
- **Arrêt** : fermer stdin, attendre 3 s, SIGTERM au groupe, SIGKILL après 3 s.
- **Orphelins** : `chats.pid` et `chats.pid_started_at` ; au démarrage du démon, le groupe de ceux qui vivent encore
  avec la même heure de démarrage est tué. **Une relance attend que le processus précédent du chat soit mort.**

**Pair JSON-lines**
- Ligne plafonnée à **32 Mio**. Au-delà, elle est lue jusqu'au bout sans être gardée et devient « Élément trop
  volumineux (48 Mio) ignoré ».
- Délais : poignée de main 30 s, requête de contrôle 60 s, aucun sur un tour.
- **Toute requête entrante est répondue** : une requête inconnue reçoit une erreur (JSON-RPC, ou `control_response`
  de sous-type `error`).

**Claude**
- **Lancement** (J7a) :
  `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages
  --replay-user-messages --permission-prompt-tool stdio --forward-subagent-text (--session-id <uuid v4> | --resume <id>)
  [--model m] [--effort e]`.
- Ni `--permission-mode` ni `--allow-dangerously-skip-permissions` en J7a. `--prompt-suggestions` arrive avec J7b.
- **Version minimale : 2.1.248.**
- **Poignée de main** : `control_request {subtype: "initialize"}` dès le lancement, délai 30 s ; `system/init` complète.
- **Envoi** : `{"type":"user","uuid":"<uuid v4 de Nyris>","message":{"role":"user","content":[…]}}`.
  - Tout message composé par Nyris porte `client_composed: true`, et son texte non fiable passe en `pasted_content`.
    En J7a, seul le constructeur existe : J7a n'envoie aucun texte composé.
- **Confirmation** : par `--replay-user-messages`. Une ligne `chat_queue` reste `sent_unconfirmed` jusqu'à la
  confirmation. Au démarrage, Nyris cherche l'identifiant dans la transcription : trouvé, la ligne est effacée ;
  absent, le texte redevient un brouillon, **jamais renvoyé seul**.
- **Reçu d'interruption** (`interrupt_receipt_v1`) : les messages encore en attente reviennent dans le champ.
- **Historique** : la transcription, en suivant la chaîne `parentUuid` depuis la dernière feuille. Une ligne illisible
  devient « Élément illisible ».

**Modèle et mémoire**
- **Mémoire** :
  - chat attaché : 2 000 éléments, 32 Mio au plus ;
  - chat détaché : 200 éléments ;
  - sortie d'outil : ses 256 derniers Kio, avec le libellé « Sortie tronquée — 3,2 Mio ».
- **Flux** :
  - `ChatAttach` envoie les 200 derniers éléments et le total ;
  - `ChatDelta` est regroupé toutes les 50 ms ;
  - le reste arrive par pages (`MessageScrollerState::prepend`).
- **Rendu** : un `TextViewState` seulement pour les rangées rendues, en cache d'environ 200. Un texte d'agent terminé
  est remplacé en bloc.

**Sessions, confiance, accès complet**
- **Un seul écrivain par session** : `agent_sessions.live_owner`.
  - Lancer un chat sur une session tenue ailleurs : `session_busy`, « Ouverte dans <onglet> — Aller ».
  - Un `SessionStart{source: resume}` de hook sur une session tenue par un chat : « Deux processus écrivent cette
    session », avec « Arrêter le chat ».
- **Confiance** : une question par dépôt (racine du checkout principal, `projects`) avant le premier chat.
  - Elle est gardée par l'empreinte des fichiers listés (`projects.chat_trust_hash`), recalculée à chaque lancement de
    processus, et reposée quand ils changent.
  - `agent_trust = pre-trust` (Orca) vaut oui.
- **Accès complet** : jamais en J7a ; toute relance part au niveau Défaut.

**Interface et budgets**
- **Interface** :
  - textes français, libellés exacts donnés par les tâches ;
  - colonne de 820 px au plus, `chat.fontSize` 13, interligne 1,55 ;
  - couleurs par `NyrisTokens` (J1) ; l'ambre seulement pour le travail en cours, le focus, la marque `›` et une carte
    qui attend ; l'état ne passe jamais par la seule couleur.
- **Budgets** :
  - delta de l'agent → texte à l'écran ≤ 80 ms ;
  - ouvrir un chat (200 derniers éléments d'un historique de 2 000) : premier rendu ≤ 150 ms, 60 images par seconde ;
  - délai dur de démarrage : 30 s.
- **Licences** : Orca et le SDK Python crédités dans `THIRD_PARTY_NOTICES.md`. Aucun fichier repris tel quel ; rien du
  schéma Apache-2.0 d'Orca ni d'une crate GPL de Zed.

**Règles du dépôt et de la machine**
- **Jamais ouverts ni lus** :
  - les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane`, `git`, `git_ui`, `agent`, `agent_ui`,
    `acp` de Zed, ni aucune autre crate GPL ;
  - ni Kitty ni Ghostty ;
  - rien sous `~/Library/Application Support/orca`, `~/.claude` ou `~/.codex`, ni aucun fichier d'identifiant ou
    d'usage.

  Aucune commande réseau. `claude` ne se consulte que par `--help` et `--version`. **Aucun vrai `claude` lancé par un
  test** : le faux `fake-claude.sh` y suffit. Le dire à chaque sous-agent.
- **Fixtures** : écrites à la main depuis le SDK Python (MIT) et la doc publique, en-tête « reconstituée ». La capture
  d'une vraie session reste une vérification manuelle du propriétaire (spec §6), listée dans `tests/fixtures/chat/README`.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection`. `ChatCreate`, `ChatSend`,
  `ChatInterrupt`, `ChatStop` et `ChatTrust` passent par la `WriteGate` (`mutates()`). Jamais `projects.db()` tenu
  pendant un `await`.
- **Tests** :
  - `nyris-app` est un binaire : ses tests sont dans le crate ;
  - les tests au démon réel sont `#[cfg(all(test, unix))]`, avec les binaires construits avant
    (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli`) et `NYRIS_REQUIRE_DAEMON_TESTS=1` ;
  - **aucun `sleep` dans un test** : attente d'un état réel avec échéance (`harness::wait`, `test_support::until`), et
    `tokio::time::pause` pour les délais du démon ; le faux agent peut dormir ;
  - délais de test réglables par `ChatTiming` (tâche 5), jamais par une constante changée.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche. Les items
  `pub` de `nyris-runtime` en sont exemptés.
- **Machine** :
  - `uptime` avant un build complet ;
  - `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ;
  - les implémenteurs ne lancent jamais `nyris-app` (tests sans tête) ;
  - aucun processus laissé derrière soi.
- **Portes par tâche** : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS, Linux
  et Windows.
- **Commits** : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **L'app est fermée dix minutes pendant un long tour (3 000 éléments de plus), puis rouverte.** Le démon n'a plus le
   `seq` demandé : le client reçoit les 200 derniers éléments et le total, en morceaux ≤ 8 Mio, jamais une trame de
   32 Mio, et peut remonter par pages → `reattach_after_gap_gets_tail` (Task 5).
2. **La CLI écrit autre chose que du JSON sur stdout** (bannière, avertissement, ligne coupée par un plantage). La ligne
   devient « Élément illisible », le chat continue, aucun tour n'est bloqué → `garbage_line_is_notice` (Task 4),
   `fake_banner_then_stream` (Task 7).
3. **L'espace est supprimé pendant qu'un chat travaille.** Le processus est arrêté (groupe compris) avant que les lignes
   ne partent, et aucun orphelin ne reste → `workspace_delete_stops_chat` (Task 8). Un chat qui travaille bloque aussi le
   nettoyage de J5e → `live_chat_blocks_cleanup` (Task 8).
4. **Claude plante (code 1) et l'utilisateur tape un message.** La puce « Claude s'est arrêté (code 1) » montre la fin de
   stderr ; le message relance le processus sur la même session, au niveau Défaut, après la mort du précédent →
   `send_relaunches_dead_chat` (Task 7).
5. **Deux fenêtres regardent le même chat et l'une se ferme.** Le `TerminalDetach` de l'une n'arrête pas le flux de
   l'autre, et un `TerminalDetach` d'un flux de terminal ne touche aucun chat → `two_clients_one_detaches` (Task 5).

---

### Task 1 : contrat — `chat.proto`, champs d'agent, capacité, client, protocole par agent (seule)

**Files :**
- Create : `proto/nyris/v1/chat.proto`, `crates/nyris-runtime/src/chat.rs`.
- Modify : `proto/nyris/v1/{agent.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
  `crates/nyris-runtime/src/{client.rs,lib.rs}`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-app/src/attention/mod.rs`
  (seul appelant de `agent_seen`, `sync_seen` de J6c : il passe `Vec::new()` pour les chats jusqu'à la tâche 10).
- Test : `#[cfg(test)]` de `client.rs`, `server.rs`, `chat.rs`, `nyris-protocol`.

**Interfaces :**
- Consumes : J6a `agent.proto` (`AgentState`, `AgentChanged`), J6b (`AgentLaunch`, `Permission`), J6c (`AgentSeen`),
  `mux::Detacher` et `Connection::subscribe` (J0).
- Produces :
  - **`chat.proto`** :
    - **En-tête** :
      - capacité `chat.v1` ;
      - chaînes vides = absent ;
      - la règle des blocs de la table des numéros, recopiée ;
      - `import "nyris/v1/agent.proto";`.
    - **Enums** (préfixes complets dans le fichier) :
      - `ChatLife { UNSPECIFIED = 0; LIVE = 1; STOPPED = 2; ARCHIVED = 3; }` ;
      - `TurnEnd { NONE = 0; END_TURN = 1; INTERRUPTED = 2; ERROR = 3; LIMIT = 4; }` ;
      - `SendMode { NOW = 0; STEER = 1; QUEUE = 2; }` ;
      - `ToolState { UNSPECIFIED = 0; RUNNING = 1; OK = 2; FAILED = 3; }`.
    - **`ChatCapabilities`** : `bool steer = 1; queue = 2; interrupt = 3; fork = 4; fork_at_message = 5; plan_mode = 6;
      permission_levels = 7; set_model = 8; set_effort_live = 9; images = 10; slash_commands = 11; suggestions = 12;
      history = 13; switch_to_terminal = 14;`.
    - **`ChatTurn`** : `bool working = 1; int64 started_ms = 2; TurnEnd last_end = 3; uint64 cost_micros = 4; uint64
      input_tokens = 5; uint64 output_tokens = 6;`.
    - **`Chat`** :
      - `string id = 1; string workspace_id = 2; string agent = 3; string account_id = 4; string session_id = 5;
        string title = 6; string title_source = 7; ChatLife life = 8; AgentState agent_state = 9;
        ChatCapabilities capabilities = 10; string model = 11; string effort = 12; Permission permission = 13;
        uint64 total_items = 14; int64 created_at = 15; int64 last_activity_at = 16; ChatTurn turn = 17;
        string draft = 18; string version = 19;` ;
      - `title_source` vaut `prompt`, `agent`, `generated` ou `user` ;
      - `draft` : brouillon rendu par le démon (message non confirmé, reçu d'interruption) ;
      - `version` : version de la CLI.
    - **Éléments** :
      - `ChatItem { uint64 index = 1; string id = 2; int64 at_ms = 3; string parent = 4; oneof kind { UserItem user =
        10; AgentText agent_text = 11; Reasoning reasoning = 12; ToolItem tool = 13; NoticeItem notice = 14; ErrorItem
        error = 15; } }` ;
      - `UserItem { string text = 1; string message_id = 2; bool confirmed = 3; bool by_nyris = 4; }` ;
      - `AgentText { string markdown = 1; bool done = 2; }` ;
      - `Reasoning { string text = 1; bool done = 2; int64 duration_ms = 3; }` ;
      - `ToolItem { string name = 1; string summary = 2; string input_json = 3; string output = 4; ToolState state =
        5; int64 duration_ms = 6; uint64 output_bytes = 7; EditItem edit = 8; }` ;
      - `EditItem { string path = 1; string old_text = 2; string new_text = 3; bool created = 4; bool too_large = 5;
        }` : le diff est calculé par l'app, aucun crate au démon ;
      - `NoticeItem { string text = 1; string action = 2; }` (`action` : `stop_chat`, vide sinon) ;
      - `ErrorItem { string code = 1; string message = 2; string detail = 3; }`.
    - **Flux** :
      - `ChatStreamItem { oneof kind { ChatChunk snapshot = 1; ChatDelta delta = 2; ChatChunk page = 3;
        ChatStreamEnd end = 4; } }` ;
      - `ChatChunk { uint32 index = 1; uint32 total = 2; bytes data = 3; }` : les morceaux concaténés donnent un
        `ChatSnapshot` ou un `ChatPageItems` ;
      - `ChatSnapshot { Chat chat = 1; uint64 seq = 2; uint64 first_index = 3; repeated ChatItem items = 4; }` ;
      - `ChatPageItems { uint64 first_index = 1; repeated ChatItem items = 2; }` ;
      - `ChatDelta { uint64 seq = 1; repeated ChatChange changes = 2; Chat chat = 3; }` (`chat` : en-tête changé,
        sinon absent) ;
      - `ChatChange { oneof kind { ChatItem put = 1; TextAppend append = 2; } }` : `put` ajoute à `index` = total, ou
        remplace ;
      - `TextAppend { uint64 index = 1; string text = 2; }` : ajouté au texte de l'élément (`markdown`, `text` ou
        `output`) ;
      - `ChatStreamEnd { string reason = 1; }` (`lagged`, `deleted`).
    - **Requêtes** :
      - `ChatCreate { string workspace_id = 1; AgentLaunch launch = 2; string resume_session = 3; }` ;
      - `ChatList { string workspace_id = 1; repeated string chat_ids = 2; }` ;
      - `ChatAttach { string chat_id = 1; uint64 stream_id = 2; uint64 after_seq = 3; }` ;
      - `ChatSend { string chat_id = 1; string message_id = 2; string text = 3; SendMode mode = 4; }` ;
      - `ChatInterrupt { string chat_id = 1; }`, `ChatStop { string chat_id = 1; }` ;
      - `ChatTrust { string workspace_id = 1; string accept_hash = 2; }` ;
      - `ChatPage { string chat_id = 1; uint64 stream_id = 2; uint64 before_index = 3; uint32 count = 4; }`.
    - **Réponses** :
      - `Chats { repeated Chat items = 1; }` ;
      - `ChatTrustState { bool trusted = 1; string hash = 2; repeated string items = 3; string project_id = 4;
        string root = 5; }`.
    - **Événement** : `ChatsChanged { repeated string chat_ids = 1; }`.
  - **`agent.proto`** :
    - `AgentSeen.chat_ids = 2` (`repeated string`) ;
    - `AgentChanged.chat_ids = 2` (`repeated string`) ;
    - `enum Surface { SURFACE_TERMINAL = 0; SURFACE_CHAT = 1; }` ;
    - `AgentLaunch.surface = 7`.
  - **`daemon.proto`** :
    - `import "nyris/v1/chat.proto";` ;
    - oneofs aux numéros de la table : `Response` 68 `chat`, 69 `chats`, 70 `chat_trust_state` ; `Event` 23
      `chats_changed`.
  - **`build.rs`** liste `chat.proto`.
  - **`nyris-protocol`** : `pub const CAP_CHAT: &str = "chat.v1";`.
  - **`nyris-runtime/src/chat.rs`** :
    - `pub enum ChatProtocol { ClaudeStream, CodexAppServer, Acp }` ;
    - `pub fn chat_protocol(agent_id: &str) -> Option<ChatProtocol>` : J7a rend `ClaudeStream` pour `claude` et
      `None` sinon ; J7c et J7e y ajoutent leurs lignes.
  - **`client.rs`** :
    - méthodes :
      - `chat_create(&self, workspace_id: &str, launch: v1::AgentLaunch, resume_session: Option<&str>) ->
        Result<v1::Chat, ClientError>` ;
      - `chat_list(&self, workspace_id: Option<&str>, ids: &[String]) -> Result<Vec<v1::Chat>, _>` ;
      - `chat_attach(&self, chat_id: &str, after_seq: u64) -> Result<(v1::Chat, ChatStream), _>` : abonné avant la
        requête, comme `terminal_attach` ;
      - `chat_send(&self, chat_id: &str, message_id: &str, text: &str, mode: v1::SendMode) -> Result<(), _>` ;
      - `chat_interrupt(&self, chat_id)`, `chat_stop(&self, chat_id)` ;
      - `chat_trust(&self, workspace_id: &str, accept_hash: Option<&str>) -> Result<v1::ChatTrustState, _>` ;
      - `chat_page(&self, stream: &ChatStream, chat_id: &str, before_index: u64, count: u32) -> Result<(), _>` ;
      - `agent_seen` de J6c devient `agent_seen(&self, terminal_ids: Vec<String>, chat_ids: Vec<String>)` (ses
        appelants sont mis à jour).
    - Chaque méthode `chat_*` exige `CAP_CHAT` : erreur locale `unsupported`, aucune requête envoyée.
    - `pub struct ChatStream` (même forme que `TerminalStream`) :
      - lâché, il envoie `TerminalDetach` par le `Detacher` ;
      - `pub async fn next(&mut self) -> Option<ChatStreamUpdate>`, avec `pub enum ChatStreamUpdate {
        Snapshot(Box<v1::ChatSnapshot>), Delta(v1::ChatDelta), Page(v1::ChatPageItems), End(String) }` ;
        **Amendement (pré-vol J7, C15)** : nom `ChatStreamUpdate`, et non `ChatUpdate`, que J7f prend pour sa requête
        142 (`v1::ChatUpdate`) ;
      - morceaux recollés ; un trou de `seq` de trame, un morceau illisible ou la fin du canal rendent `None` (se
        réattacher avec le dernier `ChatDelta.seq`).
    - Le `Hello` de l'app **n'annonce pas encore** `CAP_CHAT` (tâche 10).
  - **`server.rs`** :
    - bras 126 à 133 → `unsupported` (« not implemented yet »), remplacés tâche par tâche ;
    - `mutates()` gagne `ChatCreate`, `ChatSend`, `ChatInterrupt`, `ChatStop`, `ChatTrust` ;
    - `ClientCaps.chat` ; `forwards` ne transmet `ChatsChanged` qu'aux clients `chat.v1` ;
    - `CAPABILITIES` est **inchangé** : la tâche 7 annonce `CAP_CHAT`.
- [ ] **Step 1 : tests rouges** :
  - `client.rs` :
    - `chat_methods_need_chat_cap` : faux démon sans `chat.v1` → `chat_list` en `unsupported` local, aucune requête ;
      avec la capacité → requête 127 ;
    - `chat_stream_reassembles_chunks` : faux démon qui envoie un `ChatSnapshot` de 20 Mio en trois morceaux, puis un
      `ChatDelta` → `Snapshot` complet, puis `Delta` ;
    - `chat_stream_gap_ends` : `seq` de trame sauté → `None` ;
    - `chat_stream_drop_detaches` : `TerminalDetach { stream_id }` reçu par le faux démon.
  - `server.rs` : `chat_requests_routed_but_unsupported` (126–133 → `unsupported` ; les cinq écritures passent par
    `mutates`, `ChatList`, `ChatAttach` et `ChatPage` non) ; `chats_changed_only_to_chat_clients`.
  - `nyris-protocol` : `chat_messages_roundtrip` (`ChatItem` de chaque sorte ; `AgentLaunch` d'avant J7 relu avec
    `surface` = `TERMINAL`, `AgentSeen` d'avant J7 avec `chat_ids` vide).
  - `chat.rs` : `claude_is_the_only_chat_agent_in_j7a`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat chat.v1 : chats, flux, envoi, confiance ».

### Task 2 : migration `0012` — toutes les tables de J7 (seule, après 1)

**Files :**
- Create : `crates/nyris-daemon/migrations/0012_chat.sql`, `crates/nyris-daemon/src/db/chats.rs`.
- Modify : `crates/nyris-daemon/src/db.rs` (`MIGRATIONS`, `mod chats`), `crates/nyris-daemon/src/db/agents.rs` (J6b
  `SessionRow`), et chaque constructeur ou lecteur de `SessionRow` (`grep -rn SessionRow crates` : `agents/sessions.rs`,
  `agents/resume.rs` de J6b, `assist/sessions.rs` de J6e).
- Test : `#[cfg(test)]` de `db/chats.rs`, `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Produces :
  - **`0012_chat.sql`** (spec §5.18, avec un écart : décision 3 du planificateur) :
    - `chats` :
      - colonnes : `id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
        agent TEXT NOT NULL, account_id TEXT, session_id TEXT, title TEXT, title_source TEXT NOT NULL DEFAULT
        'prompt', state TEXT NOT NULL DEFAULT 'live', permission_level TEXT NOT NULL DEFAULT 'default', model TEXT,
        effort TEXT, plan_mode INTEGER NOT NULL DEFAULT 0, zen INTEGER NOT NULL DEFAULT 0, turn_working INTEGER NOT
        NULL DEFAULT 0, continuation_id TEXT, pid INTEGER, pid_started_at INTEGER, auto_archive INTEGER NOT NULL
        DEFAULT 1, archived_at INTEGER, archive_reason TEXT, handoff_from TEXT, created_at INTEGER NOT NULL,
        last_activity_at INTEGER NOT NULL` ;
      - index `(workspace_id)`.
    - `chat_queue` :
      - colonnes : `message_id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        position REAL NOT NULL, kind TEXT NOT NULL /* now | steer | queue */, state TEXT NOT NULL /* pending |
        sent_unconfirmed */, text TEXT NOT NULL, attachments TEXT NOT NULL DEFAULT '[]', composed INTEGER NOT NULL
        DEFAULT 0, pasted TEXT, created_at INTEGER NOT NULL` ;
      - index `(chat_id, position)`.
      - **Amendement (pré-vol J7, C1)** : `composed` (1 = texte composé par Nyris : surveillance de PR, « Envoyer à… »,
        reprise) et `pasted` (texte non fiable gardé à part) — pourquoi : la spec §5.17 envoie la surveillance d'un
        chat par sa file, et `0012` est la seule migration de J7 ; sans ces colonnes, la fusion de la file ou la
        restauration ferait passer le texte non fiable pour un envoi tapé.
    - `chat_drafts (chat_id TEXT PRIMARY KEY REFERENCES chats(id) ON DELETE CASCADE, text TEXT NOT NULL, attachments
      TEXT NOT NULL DEFAULT '[]', updated_at INTEGER NOT NULL)`.
    - `chat_stash (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, text
      TEXT NOT NULL, attachments TEXT NOT NULL DEFAULT '[]', created_at INTEGER NOT NULL)`, index `(workspace_id,
      created_at)`.
    - `chat_notices (chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE, at INTEGER NOT NULL, kind TEXT NOT
      NULL, summary TEXT NOT NULL)`, index `(chat_id, at)`.
    - `pr_watches` :
      - colonnes : `target TEXT NOT NULL /* chat:<id> | terminal:<id> */, workspace_id TEXT NOT NULL REFERENCES
        workspaces(id) ON DELETE CASCADE, pr_key TEXT NOT NULL, state TEXT NOT NULL /* on | paused_cycles |
        paused_human | paused_full_access | stopped_<raison> */, cycles INTEGER NOT NULL DEFAULT 0, started_at
        INTEGER NOT NULL /* dernier geste humain */, updated_at INTEGER NOT NULL` ;
      - clé primaire `(target, pr_key)`.
      - **Amendement (pré-vol J7, C9)** : l'état porte la raison et `started_at` le repère humain, comme les écrit
        J7f (tâche 13, décision 2).
    - `pr_watch_sends` :
      - colonnes : `workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, pr_key TEXT NOT NULL,
        head_sha TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, at INTEGER NOT NULL` ;
      - clé primaire `(pr_key, head_sha, kind)`.
    - `ALTER TABLE agent_sessions ADD COLUMN chat_id TEXT` et `ADD COLUMN live_owner TEXT /* terminal:<id> | chat:<id>
      */` ; index `(chat_id)`.
    - `ALTER TABLE projects ADD COLUMN chat_trusted_at INTEGER` et `ADD COLUMN chat_trust_hash TEXT`.
    - Ajoutée à `MIGRATIONS` en `(12, …)`.
  - **`db/chats.rs`** (seules les fonctions dont J7a a l'usage ; aucune pour `chat_stash`, `chat_notices`, `pr_*`) :
    - `pub(crate) struct ChatRow { id, workspace_id, agent, account_id: Option<String>, session_id: Option<String>,
      title: Option<String>, title_source, state, permission_level, model: Option<String>, effort: Option<String>,
      turn_working: bool, pid: Option<u32>, pid_started_at: Option<i64>, created_at: i64, last_activity_at: i64 }`.
      Les autres colonnes gardent leur défaut et sont lues par J7b à J7f.
    - Chats : `Db::chat_insert(&self, row: &ChatRow)` ; `Db::chat(&self, id: &str) -> rusqlite::Result<Option<ChatRow>>` ;
      `Db::chats(&self, workspace_id: Option<&str>) -> rusqlite::Result<Vec<ChatRow>>` (hors `archived`) ;
      `Db::chat_update(&self, row: &ChatRow)` (ligne entière) ; `Db::chat_set_pid(&self, id: &str, pid: Option<(u32,
      i64)>)` ; `Db::chats_with_pid(&self) -> rusqlite::Result<Vec<(String, u32, i64)>>`.
    - File : `pub(crate) struct QueueRow { message_id, chat_id, position: f64, kind, state, text, composed: bool,
      pasted: Option<String>, created_at: i64 }` (**Amendement (pré-vol J7, C1)** : `composed` et `pasted`) ;
      `Db::queue_put(&self, row: &QueueRow)` ; `Db::queue_remove(&self, message_id: &str) -> rusqlite::Result<bool>` ;
      `Db::queue_unconfirmed(&self) -> rusqlite::Result<Vec<QueueRow>>`.
    - Brouillons : `Db::draft(&self, chat_id) -> rusqlite::Result<Option<String>>` ; `Db::draft_append(&self, chat_id,
      text: &str, at: i64)` (séparateur `"\n\n"` si un brouillon existe).
    - Confiance : `Db::chat_trust(&self, project_id) -> rusqlite::Result<Option<(i64, String)>>` ;
      `Db::chat_trust_set(&self, project_id, at: i64, hash: &str)`.
    - Sessions : `Db::session_owner(&self, session_id: &str) -> rusqlite::Result<Option<String>>` ;
      `Db::session_set_owner(&self, session_id: &str, owner: Option<&str>)`.
  - **`db/agents.rs`** (J6b) : `SessionRow.terminal_id: Option<String>`, `SessionRow.chat_id: Option<String>` (les
    appelants de J6b passent `Some(terminal)` et `None`).
- [ ] **Step 1 : tests rouges** :
  - `tests/db.rs` `migration_0012_applies_on_j6_base` :
    - une base au schéma `0011` (un projet, un espace, une ligne `agent_sessions` de terminal) reçoit `0012` ;
    - les sept tables existent ;
    - `agent_sessions.chat_id`, `live_owner`, `projects.chat_trusted_at` et `chat_trust_hash` valent NULL ;
    - une ligne `agent_sessions` de chat (sans `terminal_id`) est acceptée ;
    - supprimer l'espace efface ses `chats` et leur `chat_queue`.
  - `db/chats.rs` :
    - `chat_roundtrip` ;
    - `queue_unconfirmed_lists_only_sent` (`pending` exclu) ;
    - `draft_append_joins` (« a » puis « b » → « a\n\nb ») ;
    - `trust_roundtrip` ;
    - `owner_set_and_clear` ;
    - `chats_with_pid_skips_null`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « base : migration 0012 des chats ».

### Task 3 : `process.rs` — supervision extraite de `git.rs`, arrêt gradué, stderr, orphelins (voie D)

**Files :**
- Create : `crates/nyris-daemon/src/process.rs`.
- Modify : `crates/nyris-daemon/src/{projects/git.rs,lib.rs}`, `crates/nyris-runtime/src/proc.rs` (J6a).
- Test : `#[cfg(test)]` de `process.rs`, `proc.rs` ; tests existants de `git.rs` inchangés.

**Interfaces :**
- Consumes : J6a `scrub_nyris_env` ; les `signal`, `exited` et `mod job` de `git.rs`.
- Produces :
  - **`git.rs`** : `signal`, `exited` et `mod job` passent dans `process.rs` (`pub(crate) fn signal_group(group:
    Option<i32>, sig: i32)`, `pub(crate) fn group_exited(group: i32) -> bool`, `pub(crate) mod job`) ; `Running` les
    appelle, avec un comportement identique.
  - **`proc.rs`** : `pub fn start_time(pid: u32) -> Option<i64>`.
    - Valeur opaque, comparable seulement à elle-même.
    - macOS : `proc_pidinfo(PROC_PIDTBSDINFO)`, `pbi_start_tvsec` × 1 000 000 + `pbi_start_tvusec`.
    - Linux : champ 22 de `/proc/<pid>/stat`, lu après la dernière `)`.
    - Windows : `None`.
  - **`process.rs`** :
    - En-tête : supervision des processus d'agent, Orca `provider-process`, valeurs de la spec.
    - Constantes : `pub(crate) const STDERR_RING: usize = 64 << 10;` ; `pub(crate) struct StopGrace { pub stdin:
      Duration, pub term: Duration }` avec `StopGrace::DEFAULT` = 3 s et 3 s.
    - `pub(crate) struct SpawnSpec<'a> { pub program: &'a Path, pub args: &'a [String], pub cwd: &'a Path, pub env:
      Option<&'a [(String, String)]>, pub extra_env: &'a [(String, String)] }`. `env` est l'environnement de connexion,
      `None` = celui du démon.
    - `pub(crate) fn spawn(spec: &SpawnSpec) -> io::Result<Supervised>` :
      - `env_clear` si `env` est donné, puis `extra_env` ;
      - `scrub_nyris_env` toujours ;
      - `process_group(0)` sous Unix, job `KILL_ON_JOB_CLOSE` sous Windows ;
      - stdin et stdout tubés, stderr lu par une tâche dans l'anneau ;
      - `kill_on_drop(true)`.
    - `pub(crate) struct Supervised` : `pid(&self) -> u32` ; `started_at(&self) -> Option<i64>` (`start_time` lu au
      lancement) ; `take_stdio(&mut self) -> (ChildStdin, ChildStdout)` ; `stderr_tail(&self, max: usize) -> String`
      (fin de l'anneau, UTF-8 avec remplacement) ; `async fn wait(&mut self) -> io::Result<ExitStatus>`.
    - `async fn stop(self, grace: StopGrace) -> Option<ExitStatus>` : stdin fermé ; attente `grace.stdin` ; SIGTERM au
      groupe ; attente `grace.term` ; SIGKILL au groupe. Sous Windows : stdin fermé, attente, puis job fermé.
    - `pub(crate) fn kill_orphan(pid: u32, started_at: i64) -> bool` : SIGKILL au groupe `-pid` **seulement si**
      `start_time(pid) == Some(started_at)` ; faux sinon, et toujours faux sous Windows (le job a tout tué avec le
      démon).
    - `pub(crate) async fn wait_dead(pid: u32, started_at: i64, within: Duration) -> bool` : vrai dès que
      `start_time(pid) != Some(started_at)`.
- [ ] **Step 1 : tests rouges** (`process.rs`, Unix ; enfants en `sh`) :
  - `stop_closes_stdin_first` : un `cat > /dev/null` sort à la fin d'entrée, sans signal, avant 1 s ;
  - `stop_is_graded` : un `trap '' TERM; while :; do sleep 1; done` qui ignore la fin d'entrée et SIGTERM meurt par
    SIGKILL, avec `StopGrace { 100 ms, 100 ms }` ;
  - `stop_kills_grandchildren` : un petit-enfant `sleep 100` a disparu après `stop` ;
  - `stderr_ring_keeps_tail` : 100 Kio écrits → les 64 derniers Kio gardés ;
  - `child_env_has_no_nyris_vars` : le démon de test a `NYRIS_TERMINAL_ID` ; l'enfant fait `env` → absente, et
    `extra_env` présent ;
  - `orphan_killed_only_with_same_start` : mauvaise heure → faux, vivant ; bonne heure → vrai, puis `wait_dead` vrai ;
  - `proc.rs` : `start_time_stable_for_pid` (deux lectures égales ; `None` pour un pid mort).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts (ceux de `git.rs` compris), portes.
- [ ] **Step 5 :** commit « démon : supervision commune des processus, extraite de git ».

### Task 4 : pair JSON-lines — cadrage, plafond, corrélation, deux dialectes (voie D)

**Files :**
- Create : `crates/nyris-daemon/src/chat/jsonl.rs`, `crates/nyris-daemon/src/chat/mod.rs` (déclarations seules).
- Modify : `crates/nyris-daemon/src/lib.rs`.
- Test : `#[cfg(test)]` de `jsonl.rs`.

**Interfaces :**
- Produces (`jsonl.rs`, en-tête : Orca `jsonl-rpc/`, `peer-oversized-record.ts`) :
  - **Constantes et lignes** :
    - `pub(crate) const MAX_LINE: usize = 32 << 20; REQUEST_TIMEOUT: Duration = 60 s; HANDSHAKE_TIMEOUT: Duration =
      30 s;` ;
    - `pub(crate) enum Line { Json(serde_json::Value), Oversized(u64), Invalid(String /* 200 premiers caractères */)
      }` ;
    - `pub(crate) struct LineReader<R: AsyncRead + Unpin>` ; `async fn next(&mut self) -> io::Result<Option<Line>>` :
      lit jusqu'à `\n` ; au-delà de `MAX_LINE`, ne garde plus rien et compte jusqu'à la fin de ligne ; ligne vide
      sautée.
  - **Dialectes et entrées** :
    - `pub(crate) enum Dialect { JsonRpc { header: bool }, ClaudeControl }` ;
    - `pub(crate) enum RequestId { Num(i64), Str(String) }` ;
    - `pub(crate) enum Incoming { Message(Value), Request { id: RequestId, name: String, params: Value },
      Oversized(u64), Invalid(String), Closed }`.
    - Pour Claude :
      - `Request` = `{"type":"control_request"}`, avec `name` = `request.subtype` ;
      - `control_response` est consommé par la corrélation ;
      - tout le reste est un `Message`.
    - Pour JSON-RPC :
      - `Request` = `method` + `id` ;
      - `Message` = notification ;
      - une réponse est corrélée par `id`.
  - **`pub(crate) struct Peer`** :
    - `Peer::start(stdin: ChildStdin, stdout: ChildStdout, dialect: Dialect) -> (Peer, mpsc::Receiver<Incoming>)` :
      une tâche lectrice et une tâche écrivaine. Les lignes ne s'entrelacent jamais.
    - `Peer::send(&self, msg: Value) -> Result<(), PeerError>`.
    - `Peer::request(&self, name: &str, params: Value, within: Duration) -> Result<Value, PeerError>` :
      - Claude : `{"type":"control_request","request_id":"nyris-<n>","request":{"subtype":name,…params}}`, la réponse
        `success` rendant `response.response` ;
      - JSON-RPC : `id` entier croissant, `jsonrpc: "2.0"` si `header`.
    - `Peer::respond(&self, id: &RequestId, result: Result<Value, (i64, String)>)` :
      - Claude : `{"type":"control_response","response":{"subtype":"success","request_id","response"}}`, ou
        `"error"` avec `error: message` ;
      - JSON-RPC : `result`, ou `error {code, message}`.
    - `Peer::reject_unknown(&self, id: &RequestId, name: &str)` : `-32601` « Method not found: <name> », ou Claude
      `error` « unsupported control request: <name> ».
    - `pub(crate) enum PeerError { Timeout, Closed, Remote { code: i64, message: String }, Io(io::Error) }`. Les
      requêtes en attente échouent en `Closed` à la fin de stdout.
- [ ] **Step 1 : tests rouges** (`tokio::io::duplex`) :
  - `split_reads` : une ligne livrée en trois écritures → un seul `Json` ;
  - `oversized_line_skipped` : une ligne de 40 Mio → `Oversized(41_943_040)`, puis la ligne suivante lue ;
  - `garbage_line_is_notice` : `Claude Code starting…` puis du JSON → `Invalid("Claude Code starting…")`, puis
    `Message` ;
  - `jsonrpc_correlation` : deux requêtes répondues dans l'ordre inverse → chacune son résultat ;
    `jsonrpc_header_only_when_asked` ;
  - `claude_control_correlation` : `request_id` relu, `success` → `response`, `error` → `Remote` ;
  - `unknown_request_rejected_both_dialects` : JSON exact des deux réponses d'erreur ;
  - `request_times_out` (`tokio::time::pause`) ;
  - `closed_fails_pending` ;
  - `writes_never_interleave` : 100 `send` concurrents de 64 Kio → 100 lignes valides.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : pair JSON-lines pour les agents structurés (d'après Orca) ».

### Task 5 : modèle commun, registre `Chats`, flux `StreamData`, pages, détachement (voie D)

**Files :**
- Create : `crates/nyris-daemon/src/chat/{model.rs,stream.rs}`.
- Modify : `crates/nyris-daemon/src/{chat/mod.rs,server.rs,main.rs,terminals/mod.rs (detach rend bool)}`.
- Test : `#[cfg(test)]` de `model.rs`, `stream.rs`, `chat/mod.rs`, `server.rs`.

**Interfaces :**
- Consumes : tâche 1 (messages), tâche 2 (`Db::chat*`, `queue_*`, `draft*`), `ConnHandle` et `Envelope` (`server.rs`).
- Produces :
  - **`model.rs`** :
    - Constantes : `pub(crate) const ATTACHED_MAX_ITEMS: usize = 2000; ATTACHED_MAX_BYTES: usize = 32 << 20;
      DETACHED_MAX_ITEMS: usize = 200; TOOL_OUTPUT_TAIL: usize = 256 << 10; ATTACH_TAIL: usize = 200; PAGE_MAX: u32 =
      200; DELTA_RING: usize = 512; DELTA_EVERY: Duration = 50 ms;`.
    - `pub(crate) enum Op` :
      - `Put(v1::ChatItem)` : `index` ignoré, retrouvé par `id` ou attribué à la fin ;
      - `Append { id: String, text: String }` : texte d'agent, réflexion ou sortie d'outil ; la sortie garde ses
        `TOOL_OUTPUT_TAIL` derniers octets et compte `output_bytes`.
    - `pub(crate) struct ChatModel`. Méthodes :
      - `new(header: v1::Chat) -> Self` ;
      - `apply(&mut self, op: Op)` : change en attente, rien n'est publié ;
      - `header_mut(&mut self) -> &mut v1::Chat` : marque l'en-tête changé ;
      - `flush(&mut self) -> Option<v1::ChatDelta>` : `seq` + 1, gardé dans l'anneau de `DELTA_RING` ;
      - `snapshot_tail(&self) -> v1::ChatSnapshot` : `ATTACH_TAIL` derniers, `total_items` dans l'en-tête ;
      - `since(&self, after_seq: u64) -> Option<Vec<v1::ChatDelta>>` : `None` si l'anneau ne remonte pas jusque-là ;
      - `page(&self, before: u64, count: u32) -> Option<Vec<v1::ChatItem>>` : `None` si une partie n'est plus en
        mémoire ;
      - `set_attached(&mut self, attached: bool)` ;
      - `trim(&mut self)` : bornes de mémoire, les plus anciens partent ; détaché → 200.
  - **`stream.rs`** :
    - `pub(crate) const CHUNK: usize = 8 << 20;` ;
    - `pub(crate) fn chunks(bytes: &[u8]) -> Vec<v1::ChatChunk>` ;
    - `pub(crate) async fn serve(conn: ConnHandle, stream_id: u64, first: First, deltas:
      broadcast::Receiver<Arc<v1::ChatDelta>>)`, où `enum First { Snapshot(v1::ChatSnapshot), Replay(Vec<v1::ChatDelta>)
      }`. Chaque `ChatStreamItem` part dans `StreamData { stream_id, seq, data }`, avec un `seq` de trame propre au flux.
      Un abonné en retard (`Lagged`) reçoit `end { reason: "lagged" }` et le flux s'arrête.
    - `pub(crate) async fn send_page(conn: &ConnHandle, stream_id, next_seq: &AtomicU64, page: v1::ChatPageItems)` :
      en morceaux `page`.
  - **`chat/mod.rs`** :
    - `pub(crate) struct ChatTiming { pub handshake: Duration, pub stop: StopGrace, pub deltas: Duration }` :
      `DEFAULT` = 30 s, `StopGrace::DEFAULT`, 50 ms ; plus court en test.
    - `pub(crate) struct Chats` : `Chats::start(db, projects, terminals, agents, usage, events, timing) -> Arc<Chats>`
      (`main.rs`).
    - `pub(crate) struct LiveChat { model: Mutex<ChatModel>, deltas: broadcast::Sender<Arc<v1::ChatDelta>>, cmds:
      Mutex<Option<mpsc::Sender<ChatCmd>>> }`. `None` = processus arrêté ; la tâche de 50 ms appelle `flush`.
    - `pub(crate) enum ChatCmd { Send(Outgoing), Interrupt, Stop }` ; `pub(crate) struct Outgoing { pub message_id:
      String, pub text: String, pub composed: bool }`.
    - `pub(crate) struct AdapterCtx { pub chat: ChatRow, pub live: Arc<LiveChat>, pub chats: Weak<Chats>, pub cwd:
      PathBuf, pub env: Option<Arc<Vec<(String, String)>>>, pub timing: ChatTiming }` ; `pub(crate) type Adapter =
      fn(AdapterCtx, mpsc::Receiver<ChatCmd>) -> BoxFuture<'static, ()>`.
    - Le choix de l'adaptateur passe par `fn adapter(p: ChatProtocol) -> Option<Adapter>` (Claude en tâche 7) ; les
      tests posent un adaptateur scripté par `Chats::set_adapter_for_tests`.
    - Requêtes :
      - `create(&self, req: v1::ChatCreate) -> Result<v1::Chat, v1::Error>` : identifiant `Uuid::now_v7`, ligne
        `chats` (`title` = 48 premiers caractères de l'invite coupés au mot, règle de J6), lancement de l'adaptateur,
        invite envoyée si non vide ;
      - `list(&self, ws: Option<&str>, ids: &[String]) -> Vec<v1::Chat>` ;
      - `attach(&self, conn: &ConnHandle, req: v1::ChatAttach) -> Result<v1::Chat, v1::Error>` : `since` si possible,
        sinon `snapshot_tail` ; chat arrêté sans élément en mémoire → historique du fournisseur, en tâche 7 ;
      - `page(&self, conn, req: v1::ChatPage) -> Result<(), v1::Error>` : mémoire, sinon historique du fournisseur ;
        `count` borné à 200 ;
      - `detach(&self, conn_id: u64, stream_id: u64) -> bool` ; `disconnect(&self, conn_id: u64)` ;
      - `send(&self, req: v1::ChatSend) -> Result<(), v1::Error>` : `message_id` déjà en file → `Ok` sans rien ;
        tour en cours et mode `NOW` → `chat_busy` ; `STEER` et `QUEUE` → `unsupported` jusqu'à J7b ; chat arrêté →
        relance (tâche 7) ;
      - `interrupt(&self, id)`, `stop(&self, id)`.
    - Un `ChatsChanged` est publié à la création, au changement d'en-tête et à la suppression.
  - **`server.rs`** :
    - bras 126 à 129, 131 et 133 → `Chats` ; 130 → `interrupt` ;
    - `TerminalDetach` : `Terminals::detach` rend `bool`, et `Chats::detach` est appelé s'il rend faux ;
    - la fin de connexion appelle `Chats::disconnect`, au même endroit que le nettoyage des flux de terminaux.
- [ ] **Step 1 : tests rouges** :
  - `model.rs` :
    - `put_appends_then_replaces_by_id` ;
    - `append_to_agent_text_and_tool_output` ;
    - `tool_output_keeps_tail` (300 Kio → 256 Kio, `output_bytes` = 300 Kio) ;
    - `attached_bounds` (2 001 éléments → 2 000, `first_index` = 1 ; 33 Mio → sous 32 Mio) ;
    - `detached_keeps_200` ;
    - `flush_batches_and_numbers` ;
    - `since_or_none` ;
    - `page_from_memory_or_none`.
  - `stream.rs` : `chunks_under_8_mib` ; `snapshot_split_across_frames` (25 Mio d'éléments → 4 morceaux, recollés à
    l'identique).
  - `chat/mod.rs` (adaptateur scripté) :
    - `create_lists_and_publishes` ;
    - `send_busy_during_turn` ;
    - `duplicate_message_id_ignored` ;
    - `reattach_after_gap_gets_tail` (Review Focus 1 : 3 000 éléments après `after_seq` → les 200 derniers, `total`
      = 3 000 et plus) ;
    - `page_prepends_older_items` ;
    - `two_clients_one_detaches` (Review Focus 5).
  - `server.rs` : `terminal_detach_reaches_chat_streams_only_when_not_terminal`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : modèle commun des chats, flux et pages ».

### Task 6 : confiance du dépôt pour le chat (voie D)

**Files :**
- Create : `crates/nyris-daemon/src/chat/trust.rs`.
- Modify : `crates/nyris-daemon/src/{chat/mod.rs,server.rs}`.
- Test : `#[cfg(test)]` de `trust.rs`, `chat/mod.rs`.

**Interfaces :**
- Consumes : `Db::chat_trust`, `chat_trust_set` (tâche 2) ; `ProjectRow.agent_trust` ; projet et chemin d'un espace
  (`projects`).
- Produces (`trust.rs`) :
  - **Fichiers suivis** : `pub(crate) const TRUST_FILES: &[&str] = &[".claude/settings.json",
    ".claude/settings.local.json", ".mcp.json", ".gemini/settings.json"]; CODEX_DIR: &str = ".codex"; FILE_CAP: usize
    = 1 << 20;`.
  - **`pub(crate) struct Inventory { pub items: Vec<String>, pub hash: String }`** ; `pub(crate) fn inventory(dir:
    &Path) -> Inventory`.
    - `hash` = SHA-256 hexadécimal de chaque fichier présent, dans l'ordre de `TRUST_FILES` puis des fichiers
      réguliers de `.codex/` triés : chemin relatif, `\0`, au plus `FILE_CAP` octets, `\0`, taille en décimal, `\n`.
    - Libellés exacts de `items` :
      - « Hooks de .claude/settings.json : PreToolUse, Stop » (clés de `hooks`, triées) ;
      - « .claude/settings.local.json (sans hooks) » ;
      - « Serveurs MCP de .mcp.json : github, sentry » ;
      - « Dossier .codex/ : config.toml, hooks.json » ;
      - « Réglages Gemini : .gemini/settings.json » ;
      - un JSON illisible donne « .mcp.json (illisible) » ;
      - aucun fichier donne la seule ligne « Ni hooks, ni serveurs MCP, ni réglages d'agent dans ce dépôt ».
  - **`pub(crate) fn decide(stored: Option<&str>, current: &str, pre_trust: bool) -> Trust`**, avec `enum Trust {
    Trusted, TrustedRecord, Ask }`.
    - L'empreinte rangée égale l'actuelle → `Trusted`.
    - Aucune empreinte rangée et `pre_trust` → `TrustedRecord` : l'empreinte actuelle est rangée sans question.
    - Sinon → `Ask`.
  - **`Chats::check_trust(&self, workspace_id) -> Result<(), v1::Error>`**.
    - Appelé par `create` et par chaque lancement de processus (tâche 7).
    - L'inventaire se lit dans le dossier de l'espace ; la décision se lit sur le projet (racine du checkout principal).
    - `Ask` → `chat_repo_untrusted`. Un espace sans projet (dossier libre) est jugé sur ce seul dossier, rangé sous son
      projet `folder`.
  - **`Chats::trust(&self, req: v1::ChatTrust) -> Result<v1::ChatTrustState, v1::Error>`** (bras 132).
    - `accept_hash` vide : lit seulement.
    - Sinon : il doit égaler l'empreinte actuelle (sinon `invalid_argument` « repository content changed since it was
      shown »), puis `chat_trust_set`.
- [ ] **Step 1 : tests rouges** :
  - `trust.rs` :
    - `inventory_items_exact` (dépôt avec les cinq sortes → cinq libellés exacts) ;
    - `inventory_empty_line` ;
    - `hash_changes_with_hooks` ;
    - `hash_ignores_untracked_names` (un `README` ne change rien) ;
    - `decide_table` (trois cas et `pre_trust` sur empreinte différente → `Ask`).
  - `chat/mod.rs` :
    - `create_refused_until_trusted` (`chat_repo_untrusted`, puis `ChatTrust` avec l'empreinte, puis création
      acceptée) ;
    - `stale_accept_hash_refused` ;
    - `hooks_change_asks_again` (fichier modifié → prochain lancement refusé) ;
    - `pre_trust_records_once`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : confiance du dépôt avant le premier chat ».

### Task 7 : adaptateur Claude — lancement, poignée de main, flux, envoi confirmé, interruption, reprise, historique (voie D)

**Files :**
- Create :
  - `crates/nyris-daemon/src/chat/claude/{mod.rs,launch.rs,convert.rs,transcript.rs}` ;
  - `crates/nyris-daemon/tests/chat.rs` ;
  - `crates/nyris-daemon/tests/fixtures/chat/{README,fake-claude.sh}` ;
  - `crates/nyris-daemon/tests/fixtures/chat/claude/{init.jsonl,turn-text.jsonl,turn-tool.jsonl,turn-subagent.jsonl,
    can-use-tool.jsonl,result-error.jsonl,transcript-branch.jsonl,transcript-same.jsonl}`.
- Modify : `crates/nyris-daemon/src/{chat/mod.rs,server.rs,main.rs,terminals/mod.rs}` (`login_env`).
- Test : `#[cfg(test)]` de `launch.rs`, `convert.rs`, `transcript.rs`, `claude/mod.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâches 3 à 6 ; J6a `agents::find("claude")`, la surcharge `agents.claude.command`, la détection
  (`installed`) ; J6d `home_of` ; `Terminals` pour l'environnement de connexion. Ce dernier sort en
  `Terminals::login_env(&self) -> impl Future<Output = Option<Arc<Vec<(String, String)>>>>`, extrait du code de
  `command`, qui l'appelle.
- Produces :
  - **`launch.rs`** :
    - `pub(crate) const MIN_VERSION: (u32, u32, u32) = (2, 1, 248);` ;
    - `pub(crate) fn parse_version(out: &str) -> Option<(u32, u32, u32)>` : premier `x.y.z`.
    - `pub(crate) async fn version(bin: &Path) -> Option<(u32, u32, u32)>` :
      - `bin --version`, délai 5 s, environnement nettoyé ;
      - gardé en cache par `(chemin, mtime, taille)`.
    - `pub(crate) enum Session<'a> { New(&'a str), Resume(&'a str) }` ; `pub(crate) struct ClaudeLaunch<'a> { pub
      session: Session<'a>, pub model: Option<&'a str>, pub effort: Option<&'a str> }` ;
    - `pub(crate) fn argv(l: &ClaudeLaunch) -> Vec<String>` : arguments du Global Constraint, dans cet ordre, sans le
      programme.
  - **`convert.rs`** (en-tête : formes du SDK Python, fixtures reconstituées) :
    - `pub(crate) struct Converter` ; `Converter::line(&mut self, v: &Value, now_ms: i64) -> Vec<Out>`.
    - `pub(crate) enum Out { Op(model::Op), Init(InitInfo), Replayed(String /* uuid */), Turn(v1::ChatTurn),
      Limits(v1::StatusLineUsage), AuthFailed, Ignored }`.
    - Correspondances, figées sur les fixtures :
      - `system/init` → `Init` : modèle, `claude_code_version`, `slash_commands`, outils, mode de permission ;
      - `stream_event` `content_block_start` / `_delta` → `Put`, puis `Append`, sur l'élément `<message.id>:<bloc>`
        (`AgentText` ou `Reasoning`) ;
      - `assistant` → `Put` final des blocs (`done` = vrai ; `tool_use` → `ToolItem` `RUNNING`, avec `summary` ;
        `Edit`, `Write` et `MultiEdit` → `edit`, chaque texte borné à 256 Kio, sinon `too_large`) ;
      - `user` porteur de `tool_result` → `Put` de l'outil (`OK` ou `FAILED`, sortie, durée) ;
      - `user` rejoué → `Replayed(uuid)` ;
      - `parent_tool_use_id` → `ChatItem.parent` ;
      - `result` → `Turn` : `working` faux ; `success` → `END_TURN`, `error_*` → `ERROR` ; `total_cost_usd` ×
        1 000 000 ; jetons ;
      - `rate_limit_event` → `Limits` ;
      - `assistant.error == "authentication_failed"` → `AuthFailed` ;
      - un `type` inconnu → `Ignored`.
    - `Converter::record(&mut self, v: &Value) -> Vec<model::Op>` : la même correspondance sur une ligne de
      transcription (`assistant`, `user`) ; les lignes `isMeta`, `isSidechain` et `summary` sont sautées.
    - `pub(crate) fn tool_summary(name: &str, input: &Value) -> String` (120 caractères) :
      - `Bash` → première ligne de `command` ;
      - `Read`, `Edit`, `Write`, `MultiEdit` → `file_path` relatif au dossier ;
      - `Grep` et `Glob` → `pattern` ;
      - `WebFetch` → `url` ;
      - `Task` → `description` ;
      - sinon, le premier champ texte.
    - `pub(crate) fn user_line(uuid: &str, text: &str, composed: bool, pasted: Option<&str>) -> Value` :
      `client_composed: true` et `pasted_content` seulement si `composed`.
  - **`transcript.rs`** :
    - `pub(crate) fn path(config_dir: &Path, cwd: &Path, session_id: &str) -> PathBuf` :
      `<config_dir>/projects/<cwd où chaque caractère non alphanumérique ASCII devient `-`>/<session>.jsonl`.
      `agent_sessions.transcript_path`, s'il est connu par un hook, prime.
    - `pub(crate) fn chain(lines: impl Iterator<Item = Value>) -> Vec<Value>` : la dernière feuille (dernière ligne
      porteuse de `uuid` qui n'est le `parentUuid` d'aucune autre), puis ses ancêtres par `parentUuid`, en ordre
      chronologique ; une ligne illisible est gardée en `Invalid`.
    - `pub(crate) async fn load(path: &Path) -> io::Result<Vec<v1::ChatItem>>` : `chain` puis `Converter::record`,
      index de 0 ; une ligne illisible donne la notice « Élément illisible ».
    - `pub(crate) async fn contains_uuid(path: &Path, uuid: &str) -> io::Result<bool>`.
  - **`claude/mod.rs`** : `pub(crate) fn run(ctx: AdapterCtx, cmds: mpsc::Receiver<ChatCmd>) -> BoxFuture<'static, ()>`.
    - **Avant le lancement** :
      - `check_trust` ;
      - binaire absent → `chat_agent_missing` ;
      - version sous `MIN_VERSION` → `chat_version_too_old` (détail = version trouvée).
    - **Lancement** :
      - `process::spawn`, puis `pid` et `started_at` rangés par `chat_set_pid` ;
      - `Peer::start(ClaudeControl)` ;
      - `request("initialize", {"hooks": null}, handshake)` : la réponse donne les commandes et les modèles ; délai →
        `chat_handshake_timeout`, processus arrêté ;
      - capacités J7a : `interrupt`, `history` vraies ; `slash_commands` = liste non vide ; le reste faux, ouvert par
        J7b.
    - **Envoi** :
      - `queue_put(kind "now", state "sent_unconfirmed")`, puis `user_line(uuid = message_id, composed: false)`, puis
        `Put(UserItem confirmed: false)` ;
      - à `Replayed(uuid)` : `queue_remove`, `confirmed` vrai ;
      - `turn_working` rangé vrai à l'envoi, faux à `result`.
    - **Requêtes entrantes** :
      - `can_use_tool` → `respond` `{"behavior":"deny","message":"Nyris cannot answer permission requests yet."}` et
        `NoticeItem` « Permission refusée : <outil> — Cartes de permission : J7b » ;
      - toute autre requête → `reject_unknown`.
    - **Interruption** :
      - `request("interrupt")` ;
      - les `uuid` encore non confirmés que liste le reçu (`interrupt_receipt_v1`, forme figée sur fixture) →
        `draft_append` de leurs textes et `Chat.draft`, lignes retirées.
    - **Fin et relance** :
      - `Stop` → `Supervised::stop(timing.stop)`, `life` = `STOPPED`, pid effacé ;
      - fin imprévue → `ErrorItem { code: "chat_process_failed", message: "Claude s'est arrêté (code 1)", detail:
        stderr_tail(4096) }`, `STOPPED` ;
      - un `ChatSend` vers un chat `STOPPED` → `wait_dead` de l'ancien pid, puis lancement en `Session::Resume`,
        **sans accès complet**, puis envoi.
    - **Historique** : un `attach` ou un `page` sur un chat sans éléments en mémoire passe par `transcript::load`.
  - **`Chats::restore(&self)`**, appelé au démarrage du démon, avant le premier client :
    - `kill_orphan` puis `wait_dead` (5 s) pour chaque `chats_with_pid`, pid effacé ;
    - chaque `queue_unconfirmed` : `contains_uuid` → `queue_remove` ; sinon `draft_append` et notice « Message non
      confirmé avant l'arrêt de Nyris : remis dans le champ » ;
    - **Amendement (pré-vol J7, C1)** : une ligne non confirmée dont `composed` vaut vrai n'est **jamais** remise dans
      le champ : `queue_remove` et notice « Message de Nyris non confirmé avant l'arrêt : abandonné ». Même règle pour
      les `uuid` non confirmés du reçu d'interruption (ci-dessus). Pourquoi : un texte composé (non fiable compris)
      repartirait sinon comme un envoi tapé ;
    - chats `live` → `stopped`, relancés au prochain message (la reprise automatique est en J7f).
  - **`server.rs`** : `CAPABILITIES` gagne `CAP_CHAT`.
  - **`fake-claude.sh`** (POSIX `sh`, `sed` seulement) :
    - `--version` → `${FAKE_CLAUDE_VERSION:-2.1.300} (Claude Code)` ;
    - chaque ligne d'entrée est ajoutée à `$FAKE_DIR/in.jsonl` ;
    - `initialize` → `control_response` avec le `request_id` relu et le contenu de `$FAKE_DIR/init.json` ;
    - `"type":"user"` → la ligne est renvoyée telle quelle (rejeu), puis `$FAKE_DIR/turn-<n>.jsonl` est émis ; une
      ligne `control_request` de ce fichier attend une ligne de réponse, ajoutée à `$FAKE_DIR/got.jsonl` ;
    - `interrupt` → `control_response`, puis `result` `error_during_execution` ;
    - réglages : `FAKE_CLAUDE_HANG_INIT=1`, `FAKE_CLAUDE_EXIT_AFTER=<n>` (sort avec 1 et écrit « boom » sur stderr
      après le tour `n`), `FAKE_CLAUDE_BANNER=1` (une ligne de texte avant tout) ;
    - fin d'entrée → sortie.
  - **`README`** des fixtures : origine (SDK Python, doc publique), et la vérification manuelle à faire (capturer une
    session réelle avec un `CLAUDE_CONFIG_DIR` de test, comparer `initialize`, `interrupt_receipt_v1`,
    `rate_limit_event`, `assistant.error`, le rejeu des messages et le codage du chemin de transcription), plus
    l'adresse `CLAUDE_INSTALL_URL` de la tâche 12, non vérifiée.
- [ ] **Step 1 : tests rouges** :
  - `launch.rs` :
    - `argv_new_chat` (vecteur exact, avec `--session-id`) ;
    - `argv_resume_never_full_access` (`--resume <id>`, ni `--permission-mode` ni `--allow-dangerously-skip-permissions`) ;
    - `version_parse_and_floor` (« 2.1.357 (Claude Code) » → `(2,1,357)` ; `2.1.247` refusée ; `2.1.248` acceptée).
  - `convert.rs` (fixtures) :
    - `init_gives_capabilities` ;
    - `stream_text_appends_then_final_replaces` ;
    - `tool_use_then_result` (`summary`, durée) ;
    - `edit_tool_carries_texts` ;
    - `subagent_items_have_parent` ;
    - `result_ends_turn` (coût en micro-unités) ;
    - `unknown_type_ignored` ;
    - `tool_summary_cases` ;
    - `user_line_composed` (avec et sans `client_composed`).
  - `transcript.rs` :
    - `chain_follows_parent_from_leaf` (`transcript-branch.jsonl` : deux branches → la dernière seule) ;
    - `transcript_same_items_as_stream` (`transcript-same.jsonl` donne la même suite que le flux équivalent : mêmes
      `id`, mêmes sortes, même ordre) ;
    - `path_encodes_cwd` ;
    - `unreadable_line_is_notice`.
  - `tests/chat.rs` (démon réel, Unix ; `agents.claude.command` = `fake-claude.sh` ; `NYRIS_HOME` temporaire ; dépôt
    approuvé par `ChatTrust`) :
    - `chat_claude_end_to_end` :
      - `ChatCreate` avec l'invite « bonjour » → `in.jsonl` commence par `initialize`, puis un `user` dont `uuid` égale
        le `message_id` ;
      - le flux montre le texte par `append` puis l'élément final ;
      - le rejeu efface la ligne `chat_queue` ;
      - `can_use_tool` → réponse `deny` dans `got.jsonl` et notice exacte ;
      - `result` → `turn.working` faux ;
      - `ChatInterrupt` pendant un tour → `control_request` `interrupt` reçu ;
    - `chat_survives_app_close` : client lâché pendant un tour ; un second client avec `after_seq` reçoit la suite ;
    - `chat_children_env` (**Amendement (spec J10)**) : dans l'environnement du faux (`env > $FAKE_DIR/env`), les seules
      `NYRIS_*` sont `NYRIS_CLI` (J8), `NYRIS_CHAT_ID` et `NYRIS_AGENT_TOKEN` (J10a) ; `NYRIS_TERMINAL_ID`,
      `NYRIS_WORKSPACE_ID` et les autres en sont absentes ; tant que J10a n'est pas livré, seule `NYRIS_CLI` y figure ;
    - `chat_unconfirmed_send_restored` : démon tué entre l'envoi et le rejeu (le faux ne rejoue pas) ; au redémarrage,
      la ligne absente de la transcription devient brouillon (`Chat.draft`) et rien n'est renvoyé ; une seconde ligne
      présente dans la transcription est effacée ;
    - `composed_unconfirmed_not_drafted` (**Amendement (pré-vol J7, C1)**) : une ligne `composed` = 1 absente de la
      transcription est retirée avec la notice exacte, le brouillon reste vide ;
    - `orphan_killed_on_restart` ;
    - `send_relaunches_dead_chat` (Review Focus 4 : `FAKE_CLAUDE_EXIT_AFTER=1` → `ErrorItem` avec « boom » ; message
      suivant → second lancement avec `--resume`) ;
    - `fake_banner_then_stream` (Review Focus 2) ;
    - `stopped_chat_history_from_transcript`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : chat Claude par stream-json, envoi confirmé, reprise et historique ».

### Task 8 : états et sessions des chats — `AgentState`, vu, non-lu, un seul écrivain, limites, suppression d'espace (voie D)

**Files :**
- Create : `crates/nyris-daemon/src/chat/state.rs`.
- Modify :
  - `crates/nyris-daemon/src/{chat/mod.rs,chat/claude/mod.rs,agents/mod.rs,agents/sessions.rs}` ;
  - `crates/nyris-daemon/src/{projects/activity.rs,projects/delete.rs,upkeep/cleanup/evidence.rs,server.rs}`.
- Test : `#[cfg(test)]` de `state.rs`, `chat/mod.rs`, `agents/sessions.rs`, `evidence.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes :
  - J6a : publication regroupée de `AgentChanged` (100 ms) ;
  - J6b : `Agents::on_session_event`, `Db::session_open` ;
  - J6c : `Agents::seen`, `SEEN_MAX`, `entered_done`, `activity::mark_unread`, `Agents::live_agent`, `evidence::collect` ;
  - J6d : `Usage::on_statusline` ;
  - J3c : suppression d'espace.
- Produces :
  - **`state.rs`** :
    - `pub(crate) fn agent_state(agent: &str, turn: &v1::ChatTurn, open_card: Option<v1::BlockKind>, failed: bool,
      seen: bool, session_id: &str, title: &str, since_ms: i64) -> v1::AgentState`.
    - Table du §5.4 :
      - tour commencé → `WORKING` ;
      - carte → `BLOCKED{kind}` ;
      - fin de tour → `DONE`, puis `IDLE` une fois vu ;
      - échec ou processus mort sans demande → `ERROR` ;
      - `source` = `STATE_SOURCE_NONE`.
    - J7a ne passe jamais de carte ; J7b le fera.
  - **`agents/mod.rs`** :
    - `Agents::publish_chats(&self, ids: &[String])` : entre dans le même lot de 100 ms que les terminaux, champ
      `chat_ids` ;
    - le bras `AgentSeen` passe aussi `chat_ids` à `Chats::seen`, avec `SEEN_MAX` compté sur les deux listes.
  - **`Chats::seen(&self, ids: &[String])`** : `DONE` → `IDLE`, `seen`.
  - **Fin de tour** : un `DONE` non vu appelle `activity::mark_unread(projects, workspace_id)`, si l'espace n'est pas
    actif.
  - **Sessions** :
    - `create` ouvre la ligne `agent_sessions` du chat (`chat_id`, `session_id`, `cwd`, `agent`, `account_id`) et met
      `live_owner` = `chat:<id>` ; le démarrage du processus le pose, l'arrêt l'efface ;
    - `resume_session` tenue par `terminal:<t>` dont le terminal vit → `session_busy`, détail `terminal:<t>`, message
      « Ouverte dans <titre d'onglet> » ;
    - `on_session_event` (J6b) pose `terminal:<t>` au `SessionStart` et l'efface à la clôture ;
    - un `SessionStart` de `source: resume` sur une session tenue par un chat vivant laisse l'écrivain en place et
      avertit les deux côtés :
      - le chat reçoit `NoticeItem { text: "Deux processus écrivent cette session", action: "stop_chat" }` ;
      - le terminal reçoit `AgentState.line` = « Deux processus écrivent cette session ».
  - **Limites** : `Out::Limits(u)` → `Usage::on_statusline(chat_id, account_id, &u, now)`. Un `AuthFailed` attend la
    tâche 12.
  - **Suppression d'espace** :
    - `Chats::workspace_deleted(&self, ws: &str)` : arrêt (`StopGrace::DEFAULT`) de chaque processus du chat, attente
      de leur mort, puis retrait du registre et `ChatsChanged` ;
    - `delete.rs` l'appelle **avant** de supprimer la ligne de l'espace.
  - **Nettoyage** : `Chats::live_in(&self, ws: &str) -> bool` (un chat `WORKING` ou `BLOCKED`) ; `collect` pousse
    `Blocker::LiveAgent` quand il est vrai.
- [ ] **Step 1 : tests rouges** :
  - `state.rs` : `state_table` (une ligne par ligne de la table §5.4).
  - `chat/mod.rs` :
    - `chat_seen_done_to_idle` ;
    - `agent_changed_carries_chat_ids` (dix changements en 50 ms → un `AgentChanged` avec le chat une fois) ;
    - `entered_done_marks_unread` ;
    - `seen_max_counts_both_lists` (200 + 57 → `invalid_argument`).
  - `agents/sessions.rs` :
    - `resume_held_by_terminal_is_busy` ;
    - `hook_resume_on_chat_session_warns_both` ;
    - `owner_cleared_on_stop`.
  - `tests/chat.rs` :
    - `rate_limit_event_feeds_usage` (le faux émet un `rate_limit_event` → `UsageGet` montre la fenêtre `5h`) ;
    - `workspace_delete_stops_chat` (Review Focus 3 : pid mort, groupe compris, avant la fin de la suppression).
  - `evidence.rs` : `live_chat_blocks_cleanup`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : états et sessions des chats, un seul écrivain ».

### Task 9 : app — vue `chat` (voie A, faux démon)

**Files :**
- Create : `crates/nyris-app/src/chat/{mod.rs,model.rs,view.rs,rows.rs,text_cache.rs}`.
- Modify : `crates/nyris-app/src/{view_slot.rs,tab_bar.rs,main.rs}`.
- Test : `#[cfg(test)]` de `model.rs`, `rows.rs`, `text_cache.rs`, `view.rs`.

**Interfaces :**
- Consumes : `Connection::{chat_attach, chat_page, chat_list}`, `ChatStream`, `ChatStreamUpdate` (tâche 1 ; **Amendement (pré-vol J7, C15)**) ; J4b `Node::View`,
  `view_kind` ; J5b la fabrique `render_view_slot` et l'exemple `open_diff` ; J6a `agent_badge::badge` ; `NyrisTokens`.
- Produces :
  - **`chat/model.rs`** (pur) :
    - `pub(crate) struct Transcript { pub chat: v1::Chat, pub first_index: u64, pub items: Vec<v1::ChatItem>, pub seq:
      u64 }` ;
    - `apply_snapshot(&mut self, s: v1::ChatSnapshot)` ;
    - `apply_delta(&mut self, d: v1::ChatDelta) -> Vec<RowChange>`, avec `pub(crate) enum RowChange { Appended(usize),
      Replaced(usize), Text { row: usize, appended: String } }` ;
    - `apply_page(&mut self, p: v1::ChatPageItems) -> usize` : nombre de rangées ajoutées en tête.
  - **`chat/text_cache.rs`** :
    - `pub(crate) struct TextCache` : jusqu'à 200 `Entity<TextViewState>` par index, le moins récemment rendu sorti ;
    - `entity(&mut self, index: u64, item: &v1::ChatItem, cx) -> Entity<TextViewState>` : crée par
      `TextViewState::markdown` ;
    - `stream(&mut self, index, appended: &str, cx)` : `push_str`, avec le fondu de `TextViewMotion` ;
    - `finish(&mut self, index, full: &str, cx)` : `set_text` une fois, en bloc.
  - **`chat/rows.rs`** :
    - `pub(crate) fn row_label(item: &v1::ChatItem, agent_name: &str) -> String`. Libellés exacts :
      - « Vous : <texte> » ;
      - « Claude : <début> » ;
      - « Réflexion, 12 s » ;
      - « Outil Bash, git status, réussi en 0,4 s » (« en échec », « en cours ») ;
      - « Avis : <texte> » ;
      - « Erreur : <message> ».
    - `pub(crate) fn tool_line(t: &v1::ToolItem) -> String` : `⏺ Bash  git status --short  · 0,4 s`.
    - `pub(crate) fn truncated_label(bytes: u64) -> Option<String>` : « Sortie tronquée — 3,2 Mio » au-delà de 256 Kio,
      Mio en virgule française.
    - Rendu :
      - utilisateur : fond `surface` relevé, `›` ambre atténué ;
      - agent : `TextView` du cache ;
      - réflexion : « Réflexion · 12 s », repliée ;
      - outil : une ligne, dépliée au clic sur 20 lignes monospace puis « Tout afficher » ; `edit` → `diff` de
        gpui-component en mode unifié depuis `old_text` et `new_text`, ou « Trop volumineux pour l'aperçu » ;
      - un `parent` non vide décale la rangée de 16 px (l'imbrication est en J7b) ;
      - notice : centrée, atténuée ;
      - erreur : bordure `danger`, avec actions (tâche 12).
  - **`chat/view.rs`** :
    - `pub(crate) struct ChatTab` (entité par feuille) :
      - en-tête : nom de l'agent et modèle, libellé de l'espace, pastille `agent_badge::badge(chat.agent_state)`,
        menu « Copier l'identifiant de session » ;
      - `MessageScroller` en colonne de 820 px au plus, `jump_button(true)` libellé « Aller en bas » ;
      - en haut, avec `first_index > 0` : `chat_page(before = first_index, count = 200)`, puis
        `MessageScrollerState::prepend(n)` ;
      - un `Text` du flux appelle `TextCache::stream`, un `Replaced` d'un texte `done` appelle `finish` puis
        `remeasure_items` ;
      - un flux fini se rattache avec le dernier `seq`.
  - **`chat/mod.rs`** :
    - `pub(crate) fn open_chat(chat_id: &str, workspace_id: &str, window, cx)` : un onglet de feuille
      `{"view":"chat","id":"v-<12 hexadécimaux>","chat":"<chat_id>"}` par `SpaceDoc::update`, ou l'onglet existant
      activé ;
    - `pub(crate) fn reveal(chat_id: &str, cx: &mut App) -> bool` : fenêtre et espace qui montrent la feuille, sinon
      `open_chat` dans l'espace du chat.
  - **`view_slot.rs`** : `"chat"` → `ChatTab`. `tab_title` d'une feuille chat → `Chat.title`, sinon « Chat ».
  - **`tab_bar.rs`** : point et icône du badge, comme un terminal d'agent ; libellé « <titre>, <libellé du badge> ».
- [ ] **Step 1 : tests rouges** :
  - `model.rs` : `apply_delta_cases` (put en fin, put remplaçant, append) ; `apply_page_prepends`.
  - `rows.rs` : `row_labels_exact` ; `tool_line_exact` ; `truncated_label_cases` (262 144 → `None` ; 3 355 443 →
    « Sortie tronquée — 3,2 Mio »).
  - `text_cache.rs` : `lru_keeps_200` ; `finish_replaces_once`.
  - `view.rs` (faux démon, fenêtre sans tête) :
    - `streaming_text_no_scroll_jump` (append pendant la suite de fin → toujours en bas) ;
    - `scrolled_up_shows_jump_button` ;
    - `page_prepends_without_jump` (`logical_scroll_top` sur le même élément après `prepend`) ;
    - `tool_output_20_lines_then_all` ;
    - `reattach_after_end_uses_last_seq` ;
    - `chat_leaf_round_trips` (la feuille relue par `parse_doc` garde `chat`) ;
    - `tab_shows_chat_badge`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : vue chat, transcription en flux ».

### Task 10 : app — choix du champ, composer de base, chats dans l'attention de J6c (voie A)

**Files :**
- Create : `crates/nyris-app/src/chat/composer.rs`.
- Modify :
  - `crates/nyris-app/src/{chat/view.rs,daemon_link.rs,attention/mod.rs,sidebar/agents.rs,jump/model.rs,jump/mod.rs}` ;
  - `crates/nyris-app/src/{notify.rs,keymap/defaults.rs,commands.rs,shell.rs}` ;
  - `crates/nyris-runtime/src/client.rs` (le `Hello` de l'app annonce `chat.v1`).
- Test : `#[cfg(test)]` de `composer.rs`, `daemon_link.rs`, `attention/mod.rs`, `sidebar/agents.rs`, `notify.rs`,
  `keymap/defaults.rs`, `shell.rs`.

**Interfaces :**
- Consumes :
  - tâche 9 ; `Connection::{chat_send, chat_interrupt, chat_list, agent_seen}` ;
  - J6c : `AgentStates`, `space_of`, `visible_now`, `sync_seen`, `reveal_terminal`, `rows`, `changes`.
- Produces :
  - **Choix du champ** (Step 1, prototype). Deux champs minimaux dans une fenêtre sans tête, jugés sur cinq critères :
    1. grandit de 2 à 12 lignes sans saut ;
    2. ↩, ⇧↩ et ⌘↩ (`PressEnter { secondary }`) se lient dans le contexte `ChatComposer` ;
    3. un texte fantôme est possible (J7b), par l'`InlineCompletion` d'`EditorState` ou par un calque sur le
       `TextareaState` ;
    4. une liste flottante s'ancre au caret (J7d) ;
    5. saisie IME et AZERTY.

    Les deux champs : `TextareaState::auto_grow(2, 12)` et `EditorState` sans gouttière.

    **À égalité, `TextareaState`.** Le choix et ses raisons vont dans l'en-tête de `composer.rs` et dans le rapport de
    la tâche (J7b et J7d le lisent).
  - **`chat/composer.rs`** : `pub(crate) struct Composer`, avec `new(chat_id, draft: &str, window, cx)`.
    - ↩ → `chat_send(message_id = Uuid::new_v4, mode NOW)`, champ vidé, défilement en bas ; ⇧↩ → saut de ligne.
    - Pendant un tour : l'envoi est désactivé et l'indication « Échap pour interrompre » s'affiche.
    - Échap → `chat_interrupt` si `turn.working`, sinon rien.
    - Un `Chat.draft` non vide remplit le champ s'il est vide.
    - Erreur `chat_busy` → le texte reste dans le champ.
  - **`keymap/defaults.rs`** : `enter` → `ChatSend`, `escape` → `ChatInterrupt`, contexte `ChatComposer`, lignes
    `SPEC`. **Aucun chord** (J1b).
  - **`daemon_link.rs`** :
    - `AgentStates` reçoit aussi les chats (`chat_list()` à la connexion, à chaque `ChatsChanged` et à chaque
      `AgentChanged` porteur de `chat_ids`, une relecture en vol à la fois) ;
    - `AgentStates::is_chat(&self, id: &str) -> bool` ; `space_of` est rempli pour les chats depuis `Chat.workspace_id`.
  - **`attention/mod.rs`** :
    - `visible_now` ajoute les chats des feuilles `chat` montrées ;
    - `sync_seen` partage entre `terminal_ids` et `chat_ids` ;
    - `reveal_terminal` → `reveal_target(id, cx)`, qui passe par `chat::reveal` pour un chat ; ses appelants
      (`sidebar/agents.rs`, `jump/mod.rs`, `notify.rs` : `grep -rn reveal_terminal crates`) sont mis à jour.
  - **Libellés** : `sidebar/agents.rs`, `jump/model.rs` et `notify.rs` prennent le titre d'un chat dans `Chat.title`. Ils
    n'ont sinon aucun code propre aux chats.
- [ ] **Step 1 : prototype et choix** ; puis **tests rouges** :
  - `composer.rs` :
    - `enter_sends_shift_enter_newline` (requête `ChatSend` au texte multiligne exact, `message_id` v4) ;
    - `send_disabled_while_working` ;
    - `escape_interrupts_only_when_working` ;
    - `busy_keeps_text` ;
    - `restored_draft_loaded`.
  - `daemon_link.rs` : `chat_states_in_agent_states` ; `no_chats_without_capability`.
  - `attention/mod.rs` : `seen_splits_targets` ; `reveal_chat_opens_leaf`.
  - `sidebar/agents.rs` : `agents_section_lists_chat` (« Claude, espace api, travaille depuis 3 min »).
  - `notify.rs` : `notification_on_chat_done`.
  - `keymap/defaults.rs` : `composer_bindings_no_chord`.
  - `shell.rs` : `every_command_is_wired` (décomptes mis à jour).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : composer de base, chats dans les pastilles, la section Agents et ⌘J ».

### Task 11 : surfaces — « Nouveau chat », surface dans « Nouvel agent… », `agents.<id>.surface`, nouvel espace (voie A, puis bras démon)

**Files :**
- Modify :
  - app : `crates/nyris-app/src/{agents/launch_dialog.rs,agents/menu.rs,commands.rs,menus.rs,settings.rs,shell.rs}` ;
  - démon : `crates/nyris-daemon/src/agents/launch.rs` (J6b, « Nouvel espace » avec agent).
- Test : `#[cfg(test)]` de `launch_dialog.rs`, `menu.rs`, `shell.rs`, `launch.rs`.

**Interfaces :**
- Consumes : `nyris_runtime::chat::chat_protocol` ; `Connection::chat_create` ; `chat::open_chat` ; J6b
  `launch_dialog::open`, menu ▾, `NewAgentTab` ; `Chats::create` (démon).
- Produces :
  - **`settings.rs`** : `pub(crate) fn agent_surface(settings: &Value, agent: &str) -> v1::Surface` (`agents.<id>.surface`,
    `"chat"` ou `"terminal"`, défaut `terminal`, `chat` ignoré sans `chat_protocol`).
  - **Dialogue « Nouvel agent… »** : champ « Surface » (`Terminal`, `Chat`), qui vaut au départ `agent_surface`.
    - Pour un agent sans protocole de chat, « Chat » est désactivé, avec « Pas encore de chat pour <agent> ».
    - Le champ « Permission » est masqué en surface Chat (niveaux du chat : J7b).
    - « Lancer » en Chat → `chat_create(workspace, AgentLaunch { surface: CHAT, … })`, puis `open_chat`.
  - **Menu ▾** : « Nouveau chat avec <agent> » pour chaque agent installé, activé et avec un protocole de chat.
  - **Commande et raccourcis** :
    - `commands.rs` : `NewChat` « Nouveau chat… » (catégorie « Agents ») ouvre le dialogue avec Surface = Chat ;
      aucun raccourci ;
    - ⌘⌥T suit `agent_surface` de l'agent par défaut ;
    - sans `chat.v1`, commandes et entrées sont masquées.
  - **Démon (`launch.rs`)** : un `WorkspaceCreate` dont l'`AgentLaunch.surface` vaut `CHAT` crée un chat par
    `Chats::create` à l'endroit où J6b crée le terminal d'agent, après l'attente du setup.
- [ ] **Step 1 : tests rouges** :
  - `launch_dialog.rs` :
    - `surface_defaults_from_setting` ;
    - `chat_disabled_without_protocol` ;
    - `chat_launch_creates_chat_and_opens_leaf` (requête `ChatCreate` au prompt exact ; feuille insérée) ;
    - `permission_hidden_for_chat`.
  - `menu.rs` : `menu_lists_chat_agents`.
  - `shell.rs` : `cmd_alt_t_follows_surface` ; `hidden_without_chat_cap`.
  - `launch.rs` : `new_workspace_with_chat_surface_creates_chat`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « surfaces : nouveau chat, surface par agent ».

### Task 12 : erreurs actionnables et dialogue de confiance (12d, voie D ; 12a, voie A)

**Files :**
- 12d : Modify `crates/nyris-daemon/src/chat/{mod.rs,claude/mod.rs}`, `tests/chat.rs`.
- 12a : Create `crates/nyris-app/src/chat/{errors.rs,trust_dialog.rs}` ; Modify
  `crates/nyris-app/src/{chat/rows.rs,chat/view.rs,agents/launch_dialog.rs}`.
- Test : `#[cfg(test)]` de `errors.rs`, `trust_dialog.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâches 6, 7, 9, 11 ; J6d le geste « Se connecter » (onglet de connexion du compte, `claude auth login`) ;
  J6b `TerminalCreate.agent` ; J6c `reveal_target`.
- Produces :
  - **12d, démon** : un code par cause, toujours en `ErrorItem` pour un chat existant et en `v1::Error` pour
    `ChatCreate`.
    - Binaire absent (détection, ou `ENOENT` au lancement) → `chat_agent_missing`.
    - `AuthFailed` ou un `initialize` en erreur d'authentification → `chat_not_logged_in`, processus arrêté.
    - Version → `chat_version_too_old`, détail « 2.1.200 ».
    - Délai de poignée de main → `chat_handshake_timeout`.
    - Une méthode absente ne donne aucune erreur : le contrôle est masqué.
    - `detail` passe par `redact` (J5a), 4 Kio au plus.
  - **12a, `errors.rs`** :
    - `pub(crate) enum ErrorAction { OpenInstallPage, Login, Update, ReviewTrust, OpenInTerminal, Goto(String),
      Details }` ;
    - `pub(crate) const CLAUDE_INSTALL_URL: &str = "https://code.claude.com/docs/en/setup";` : une constante, à relire
      une fois par le propriétaire ;
    - `pub(crate) fn surface(code: &str, agent: &str, detail: &str) -> Option<(String, Vec<ErrorAction>)>`. Textes
      exacts (spec §5.12) :

      | Code | Message | Actions |
      |---|---|---|
      | `chat_agent_missing` | « Claude Code n'est pas installé » | `OpenInstallPage` |
      | `chat_not_logged_in` | « Claude n'est pas connecté » | `Login` |
      | `chat_version_too_old` | « Claude Code <detail> ne parle pas le mode chat de Nyris » | `Update` |
      | `chat_repo_untrusted` | « Ce dépôt n'est pas approuvé pour le chat » | `ReviewTrust`, `OpenInTerminal` |
      | `session_busy` | « Session ouverte dans <onglet> » | `Goto(terminal)` |
      | `chat_process_failed` | message du démon | `Details` |
      | `chat_handshake_timeout` | « Claude n'a pas répondu au démarrage » | `Details` |

    - Libellés des boutons :
      - « Ouvrir la page d'installation » ouvre le navigateur du système ;
      - « Se connecter » ;
      - « Mettre à jour » ouvre un onglet de terminal intitulé « Mise à jour de Claude » qui tape `claude update` au
        premier OSC 133 A ;
      - « Examiner » ;
      - « Ouvrir en terminal » lance l'agent en terminal par J6b ;
      - « Aller » ;
      - « Détails » déplie `detail` en monospace.
  - **12a, `trust_dialog.rs`** : `pub(crate) fn open(workspace_id: &str, retry: Box<dyn FnOnce(&mut Window, &mut App)>,
    window, cx)`.
    - Titre : « Ce dépôt peut lancer ses propres commandes dans un chat ».
    - Racine, puis `items`, puis la phrase « Faire confiance vaut aussi pour Codex et Gemini. ».
    - « Faire confiance » → `chat_trust(ws, Some(hash))`, puis `retry`. « Ouvrir en terminal ».
    - Un `invalid_argument` relit l'état et le réaffiche.
  - **Affichage** : une erreur de `ChatCreate` ouvre le dialogue de confiance ou un toast à actions (`launch_dialog.rs`) ;
    un `ErrorItem` dans la transcription montre ses boutons (`rows.rs`).
- [ ] **Step 1 : tests rouges** :
  - 12d, `tests/chat.rs` :
    - `missing_binary_code` (commande inexistante → `chat_agent_missing`) ;
    - `old_version_code` (`FAKE_CLAUDE_VERSION=2.1.200`) ;
    - `not_logged_in_code` (fixture `assistant.error`) ;
    - `handshake_timeout_code` (`FAKE_CLAUDE_HANG_INIT=1`, `ChatTiming.handshake` de 300 ms ; processus arrêté).
  - 12a :
    - `errors.rs` : `error_surface_table` (chaque code → message et actions exacts) ;
    - `trust_dialog.rs` : `trust_dialog_accept_retries` (faux démon : `ChatTrust` porteur de l'empreinte, puis
      `ChatCreate` relancé) ; `stale_hash_reloads`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commits « démon : erreurs actionnables du chat » (12d) et « app : erreurs du chat et confiance du
  dépôt » (12a).

### Task 13 : bout en bout, bancs, notices, `features.md` (après fusion de D et A)

**Files :**
- Modify : `crates/nyris-daemon/tests/chat.rs`, `crates/nyris-app/src/chat/view.rs` (bancs), `THIRD_PARTY_NOTICES.md`,
  `docs/features.md`.
- Test : ceux de la tâche.

**Interfaces :**
- Consumes : tout J7a.
- Produces : aucun code nouveau.
- [ ] **Step 1 : tests** :
  - `chat_end_to_end_app` (démon réel, app sans tête, `fake-claude.sh`) :
    - « Nouveau chat avec Claude » ouvre une feuille chat, qui ouvre d'abord le dialogue de confiance ; on accepte ;
    - « bonjour » ↩ ;
    - le texte s'affiche en flux ;
    - la pastille passe du premier plan neutre avec l'icône d'activité (`working`) à `done`, puis `idle` une fois l'onglet regardé ;
    - la section Agents montre le chat ;
    - Échap pendant un second tour interrompt.
  - Bancs (`#[ignore]`, lancés à la main et rapportés) :
    - `bench_open_2000` : premier rendu ≤ 150 ms, 200 rangées ;
    - `bench_200_deltas_per_s` : delta → texte ≤ 80 ms au p95 ;
    - `bench_detached_memory` : 200 éléments.
- [ ] **Step 2 : `THIRD_PARTY_NOTICES.md`** :
  - section Orca : pair JSON-lines et plafond, surface par défaut par agent, environnement hérité, avertissement de
    double écrivain, lancement de Claude en `stream-json` ;
  - section « Claude Agent SDK (Python), MIT » : formes du protocole de contrôle.
- [ ] **Step 3 : `docs/features.md`** :
  - cochées « J7a » : l. 265, 266, 364, 387 ;
  - annotées :
    - l. 267 « stream-json J7a ; chargeur du SDK remplacé ; journal d'objectifs J7b » ;
    - l. 362 « écarté (J7 §5.7) » ;
    - l. 367 « J7a (Claude) ; Codex J7c ; ACP J7e ; Pi RPC J14 » ;
    - l. 382 « hérité J7a ; variables propres J14 » ;
    - l. 383 « Claude J7a ; Codex J7c ; ACP J7e ; nettoyage J7d ; zstd écarté » ;
    - l. 415 « principe J7a ».
- [ ] **Step 4 :** portes complètes, CI verte.
- [ ] **Step 5 :** commit « J7a : bout en bout, notices, features.md ».

## Merge notes

J7a commence sur `j3-projets` **après** la fusion des cinq plans J6. Chaque implémenteur relit le fichier avant d'y
toucher et ne vise que des fonctions nommées.

- **Protocole** :
  - `agent.proto` : J6a (états), J6b (`AgentLaunch` 1–6, `Permission`), J6c (`AgentSeen` 1, 2 réservé), J6d, J6e ;
  - `daemon.proto` va jusqu'à `Request` 125, `Response` 67, `Event` 22 ;
  - J7a n'ajoute que les numéros de sa table.
- **`server.rs`** : bras, `ClientCaps` et `forwards` de J6a à J6e. J7a ajoute des bras, `ClientCaps.chat`, une
  condition dans `forwards`, le relais de `TerminalDetach` et `Chats::disconnect`.
- **`projects/git.rs`** : `Running` relu entièrement avant l'extraction (tâche 3) ; ses tests ne changent pas.
- **`terminals/mod.rs`** : `command` porte l'identité des terminaux (J6a) et l'historique du shell (J5a). La tâche 7
  n'en extrait que l'attente de l'environnement de connexion (`login_env`), la tâche 5 que le `bool` de `detach`.
- **`agents/*`** (J6a à J6e) : la tâche 8 ne touche que `publish_chats`, le bras `AgentSeen` et `on_session_event` ; la
  tâche 11, que le lancement de « Nouvel espace » de `launch.rs`.
- **App** :
  - `view_slot.rs` : J4b, J5b `diff` et `conflict`, J6d `stats` ;
  - `daemon_link.rs` : J4 à J6 ;
  - `attention/*`, `sidebar/agents.rs`, `jump/*`, `notify.rs` : J6c ;
  - `agents/{launch_dialog.rs,menu.rs}` : J6b.
- **À la fusion de J7b et J7c, puis de J7d et J7e** : chacun écrit dans ses blocs de `chat.proto`. Les entrées de `SPEC`
  (`keymap/defaults.rs`) et de `commands.rs` s'additionnent ; le second fusionné garde les lignes des deux.

## Reports : où ils vont

| Report | Sort |
|---|---|
| Cartes de permission, questions, niveaux, modèle et effort en direct, mode Plan, pilotage et file, double Échap, bifurcation, agents imbriqués, résumé de tour, suggestion, mode zen | J7b |
| Codex par chat (et ses approbations refusées jusqu'à J7b) | J7c |
| Menus flottants, mentions, `/`, images, brouillons éditables (`ChatDraftSet`), réserve, citer, ⌘↩ | J7d |
| ACP (Gemini, OpenCode, omp) | J7e |
| Bascule ⌘⇧J, arrêt au repos (délai), reprise automatique après redémarrage ou limite, nommage généré, archivage, réglages « Chat », panneau Sessions, recherche, relais, surveillance de PR | J7f |

## Décisions du planificateur

1. **Pas de `ChatDetach` ni de `ChatAttached` ; `ChatPage` ajouté ; `ChatTrust` rend `ChatTrustState`** — pourquoi : le
   `Detacher` du client envoie déjà `TerminalDetach` pour tout flux, et le `stream_id` est choisi par le client comme
   pour les terminaux. Les pages (spec révisée, décision 25) demandent une requête, et la question de confiance a
   besoin de la liste. La plage 126–145 et 68–72 tient ainsi sans déborder.
2. **Blocs de champs uniformes** (1–19, 20–29, 30–34, 35–39, 40–44, 45–59) pour tout message ou enum créé par J7a —
   pourquoi : `Chat`, `ChatItem`, `ChatCapabilities`, `ChatSend` et `ChatCreate` seront étendus par des plans
   parallèles ; une règle unique évite qu'ils se disputent un numéro.
3. **Table `pr_watches` (cible chat ou terminal) au lieu de `chats.watch_pr`, `watch_state` et `watch_cycles`** —
   pourquoi : la spec surveille aussi les terminaux d'agent, qui n'ont pas de ligne `chats`. J7a pose toute la
   migration de J7 : sans elle, J7f n'aurait pas où ranger l'état d'un terminal surveillé.
4. **`chat_queue.kind` accepte `now`** — pourquoi : un envoi simple doit aussi rester « envoyé, non confirmé » jusqu'au
   rejeu (spec §5.10), sinon un arrêt du démon perd le message ou l'envoie deux fois.
5. **Le diff d'un `Edit` est calculé par l'app** (`old_text` et `new_text` dans `EditItem`) — pourquoi : le démon n'a
   pas de crate de diff et la spec n'en ajoute aucun ; le composant `diff` de gpui-component est déjà dans l'app.
6. **Version de Claude lue par `claude --version`, gardée en cache par binaire** — pourquoi : `system/init` n'arrive
   qu'avec le premier message ; l'erreur « trop ancienne » doit précéder l'envoi.
7. **Fixtures reconstituées depuis le SDK Python, faux `claude` en `sh`, capture réelle en vérification manuelle** —
   pourquoi : aucune commande réseau ni vrai `claude` dans les tests. `README` liste ce que la capture doit confirmer.
8. **Nouveau code `chat_agent_missing`** — pourquoi : la ligne « binaire absent » du §5.12 n'avait pas de code stable.
9. **Champ du composer : critères écrits, `TextareaState::auto_grow(2, 12)` à égalité** — pourquoi : `auto_grow`
   n'existe que sur `TextareaState`, et l'`InlineCompletion` que sur `EditorState`. Le prototype tranche sur des
   critères fixés ici (texte fantôme pour J7b, ancrage pour J7d).
10. **`agent_seen` du client prend deux listes** — pourquoi : `AgentSeen.chat_ids` (2) est un champ à part ; une seule
    liste mêlée obligerait le démon à deviner la sorte d'un identifiant.
11. **Un espace supprimé arrête ses chats d'abord ; un chat qui travaille bloque le nettoyage** — pourquoi : les lignes
    partent en cascade, et un processus laissé derrière serait un orphelin qui écrit dans un dossier effacé. C'est la
    règle de J6c (« un agent vivant bloque le nettoyage »), étendue aux chats.
