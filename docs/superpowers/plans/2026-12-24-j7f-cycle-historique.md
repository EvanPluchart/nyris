# J7f — Cycle de vie, historique, surveillance de PR : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J7 compte six plans, **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f** (spec §7). **J7f** (ce plan, 13 tâches)
part de `j3-projets` **après la fusion de J7a à J7e** ; il est le dernier de J7. Il ajoute :
- la bascule ⌘⇧J entre chat et terminal ;
- l'arrêt au repos ;
- la reprise après un redémarrage ou une limite, et la puce de reprise ;
- le nommage généré et l'archivage ;
- la section « Chat » des réglages ;
- les chats dans le panneau Sessions ;
- la recherche dans les sessions et le passage de relais ;
- la surveillance de PR, pour les chats et les terminaux d'agent.

**Goal :**
- ⌘⇧J fait passer un agent du terminal au chat et retour, sur la même session, sans deux écrivains ;
- un chat au repos libère son processus ;
- un tour coupé par un redémarrage ou une limite reprend une fois, seul ;
- on retrouve une phrase dans toutes ses sessions ;
- on passe une session à un autre agent avec un résumé à relire ;
- une PR surveillée renvoie ses échecs à l'agent sans boucler ni écrire à un agent en accès complet.

**Architecture :**
- **Démon**, dans `crates/nyris-daemon/src/chat/` :
  - `switch.rs` : bascule ;
  - `lifecycle.rs` : arrêt au repos, reprise au démarrage, reprise après limite, puce de reprise ;
  - `naming.rs`, `archive.rs`, `search.rs`, `handoff.rs` ;
  - `watch/{mod.rs,policy.rs,inject.rs}` : surveillance de PR ; `policy.rs` est pur.

  Les réglages `chat.*` sont lus dans `settings.json` par `chat/settings.rs`, comme `AgentSettings::read` (J6a).
- **App** :
  - dans `crates/nyris-app/src/chat/` : `switch.rs`, `archive.rs`, `watch.rs`, `search.rs`, `handoff.rs` ;
  - `settings_window/chat.rs` ;
  - le panneau Sessions de J6e.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, gpui `=0.3.0`, gpui-kit
`1.0.0`. **Aucun crate nouveau**, **aucune migration** : tout loge dans les tables de `0012`.

**Spec :** `docs/superpowers/specs/2026-12-24-j7-chat-design.md` (avec son « Errata (plan J7a) »). Sections utilisées :
- §5.12, §5.13, §5.14, §5.16, §5.17 en entier ;
- §5.18 (avec l'errata `pr_watches`), §5.19 (ligne J7f), §5.20 (⌘⇧J, `ctrl-shift-f11`, palette) ;
- §5.21, §5.22 (bascule ≤ 5 s, recherche sur 1 Gio), §5.23 ;
- §6 (`chat_resume_after_daemon_restart`, `chat_idle_stop`, `chat_switch_terminal`, `pr_watch_sends_once`, banc de
  recherche) ; §7 « J7f » ; §8 (l. 239, 364, 365, 379–381, 385–387, 391–393, 401, 403) ;
- §9 décisions 7, 13, 14, 18.

Plans lus :
- `2026-12-24-j7a-socle-chat.md` : table des numéros, `Chats`, `restore`, `transcript`, `Outgoing` ;
- `2026-12-24-j7b-claude-cartes.md` : règle des relances au niveau Défaut, cartes de PR ;
- `2026-12-24-j7c-codex-chat.md` : `provider_history`, `read_thread`, `end_turn` avec `LIMIT`, `Out::Title` ;
- `2026-12-24-j7d-composeur.md` : brouillons, `Outgoing.attachments`, `neutralize`.

Le plan J7e (ACP) n'était pas publié à l'écriture. On s'appuie donc sur la spec : la reprise passe par `session/load`
ou `session/resume`, aucune bascule pour ACP, et l'historique d'ACP entre dans `provider_history`.

**Sources (MIT) :** Orca, commit `aa011193` (copie locale `~/projects/perso/.refs/orca`) :
- `src/main/bots/bot-pr-watch-{policy,triggers,tables}.ts` : bornes, `human_takeover`, `humanAt` ;
- `pr-checks-fix-prompt.ts` ;
- reprise au redémarrage : `nativeChatResumeWorkOnRestart`, `passOverAutomatic`, `interruptedContinuationId` ;
- `nativeChatIdleStopMinutes`, `nativeChatAutoContinueAfterUsageLimit` ;
- `terminal.toggleNativeChat`.

T3Code : « Settled » (archivage) et passage de relais.

## Numéros (bloc J7f de la table de J7a, repris tel quel)

| Message | J7f |
|---|---|
| `Request` (oneof) | 141 `chat_switch_surface`, 142 `chat_update`, 143 `chat_archive`, 144 `chat_history_search`, 145 `chat_handoff` |
| `Response`, `Event` | aucun (réponses existantes : `Chat` 68, `TerminalCreated` 5, `Empty` 3, `OperationStarted` 16) |
| Messages et enums créés par J7a | champs **45–59** seulement |
| `TerminalInfo` | 25 `pr_watch`, 26 `switch_pending` (`TerminalCreate` 19–20 restent inutilisés) |
| `OperationResult` | 9 `search_hits` |
| Messages créés par J7f | les siens, numérotés depuis 1, valeurs préfixées |
| Migration | aucune |
| Capacité | `chat.history.v1` (`CAP_CHAT_HISTORY`) |

## Le point ouvert de la spec : ce qui compte comme une poussée humaine

Lu dans Orca (`bot-pr-watch-policy.ts`, `evaluateBotPrWatchEvent`) :
- une tête nouvelle (événement `pr_pushed`, ou sha différent de `headSha`) arrivée **alors que la surveillance
  n'attend pas de poussée** (`!awaitingPush`) met en pause avec `human_takeover` (« new commits were pushed directly to
  the branch outside this bot ») ;
- `awaitingPush` passe à vrai à chaque réveil (échec de vérification, conflit, commentaire) et revient à faux à la
  première tête nouvelle ; armer la surveillance le laisse à faux ;
- l'arrêt après 3 jours (`PR_WATCH_INACTIVITY_CUTOFF_MS`) se compte depuis `humanAt`, c'est-à-dire l'armement ou le
  dernier message d'une personne au bot. Ce n'est pas l'activité de la PR. Un message d'une personne lève aussi une
  pause de sécurité (« Reply here to resume »).

**Décision de ce plan** (`watch/policy.rs::is_human_push`). Une tête nouvelle N, qui remplace la tête connue O, est
**humaine** sauf dans trois cas :
1. **Attente d'Orca** : le dernier envoi de la surveillance a été fait sur la tête O (`pr_watch_sends.head_sha = O`).
   L'agent a été réveillé, et N est sa correction.
2. **Ajout de Nyris** : l'agent cible a travaillé (tour en cours, ou tour fini) depuis la lecture de O. Dans Orca, le
   bot ne pousse qu'après un réveil ; dans Nyris, l'agent surveillé est aussi celui qui travaille sur la branche.
   C'est la règle de repli de la spec, « hors d'un tour d'agent de l'espace ».
3. Sauf si la poussée vient du geste « Pousser » de Nyris dans l'espace (J5a `GitRemoteOp`) : celle-ci est toujours
   humaine.

Le repère humain (`humanAt` d'Orca) est rangé dans `pr_watches.started_at`. Il est mis à jour à l'armement, à
« Reprendre la surveillance » et à chaque message **tapé** par l'utilisateur à la cible (requête 129 pour un chat,
`UserPromptSubmit` hors Nyris pour un terminal). L'arrêt survient 3 jours après ce repère.

## Carte du parallélisme

Ordre : **1 → 2 → … → 13**, un seul agent lourd. Chaque tâche porte son côté démon puis son côté app, et toutes
dépendent du contrat de la tâche 1. Les tâches 3 à 6 touchent toutes `lifecycle.rs` ; les découper en voies ne
gagnerait rien.

| Tâches | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{chat.proto,daemon.proto,terminal.proto,worktree.proto}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,chat/mod.rs,chat/settings.rs}` |
| 2 | `chat/switch.rs`, `agents/sessions.rs` (J6b), `terminals/mod.rs`, `nyris-app/src/chat/switch.rs`, `keymap/defaults.rs`, `commands.rs` |
| 3–6 | `chat/lifecycle.rs`, `chat/mod.rs`, `chat/claude/mod.rs`, adaptateurs Codex et ACP (une ligne chacun), `nyris-app/src/chat/{view.rs,rows.rs}` |
| 7–8 | `chat/{naming.rs,archive.rs}`, `nyris-app/src/chat/archive.rs`, `daemon_link.rs`, renommage d'onglet (J4) |
| 9–10 | `nyris-app/src/{settings_window/chat.rs,chat/view.rs}`, panneau Sessions de J6e |
| 11–12 | `chat/{search.rs,handoff.rs}`, `nyris-app/src/chat/{search.rs,handoff.rs}` |
| 13 | `chat/watch/*`, appel dans l'écriture de `review_cache` (J5d), `assist/send.rs` (J6e), `nyris-app/src/{chat/watch.rs,diff/send.rs}`, `tests/chat_history.rs`, `features.md` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J7f.

**Bascule**
- **⌘⇧J** (`cmd-shift-j` ; `ctrl-shift-f11` hors macOS) : Claude et Codex seulement en J7.
- **Terminal → chat**, dans cet ordre :
  1. noter la session `switched` **avant** tout envoi ;
  2. effacer la ligne de saisie de la TUI (Ctrl-U) ;
  3. taper la commande de sortie (`/exit` pour Claude, `/quit` pour Codex ; **non vérifiées**, fixées ici) ;
  4. attendre que le groupe de processus de l'agent soit mort, 5 s au plus ;
  5. fermer le terminal et lancer le chat avec la reprise.

  **Délai dépassé = bascule annulée** (« La bascule a échoué — l'agent ne s'est pas arrêté », raison `switched`
  retirée) ; **le chat ne part jamais tant que le groupe du terminal vit**.
- **Chat → terminal** : chat au repos ; arrêt du processus, terminal à la même place, commande de reprise de J6 avec
  modèle et effort.
- Un brouillon non envoyé reste dans le chat et est retrouvé au retour.

**Relances**
- **Toute relance automatique part au niveau Défaut**, avec le bandeau « Accès complet non rejoué » (J7b).
- **Une continuation par coupure** :
  - `turn_working` est remis à 0 avant d'envoyer « Reprends » ;
  - la continuation porte un identifiant lié au tour coupé ;
  - un seul envoi automatique par coupure ;
  - un message de l'utilisateur avant la relance l'annule.
- Message fixe : « Le tour précédent a été interrompu par un redémarrage. Reprends là où tu en étais. », marqué
  « Envoyé par Nyris ».
- **Limite** : « Continue. » une minute après la remise, une seule fois par limite, avec « Reprise à 14:05 — Annuler ».
- Tout message composé par Nyris porte `client_composed: true` (Claude), et le texte non fiable passe en
  `pasted_content`.
- Un message non confirmé au démarrage redevient un brouillon (J7a), jamais renvoyé seul.

**Historique et recherche**
- L'historique vient du fournisseur (transcription de Claude, `thread/read` de Codex, `session/load` d'ACP).
- **Recherche** : balayage sans index, à la demande, en opération longue. Elle porte sur les textes de l'utilisateur
  et de l'agent seulement, sans tenir compte de la casse, avec un extrait de 160 caractères.
- **Passage de relais** : résumé (200 000 octets pris de la fin) **en brouillon, non envoyé** ; aucune bascule
  automatique quand le contexte est plein.

**Surveillance de PR**
- Désactivée par défaut ; une PR en brouillon est ignorée.
- **Jamais vers l'accès complet** : pause avec « Surveillance de la PR #412 en pause : l'agent est en accès complet ».
- Bornes : un envoi par (PR, sha de tête, sorte) ; pause après 3 cycles sans humain ; pause à une poussée humaine
  (règle ci-dessus) ; arrêt 3 jours après le dernier geste humain ; arrêt à la fusion ou à la fermeture.
- Bloc non fiable encodé en JSON sous l'en-tête de J5 (`UNTRUSTED_HEAD`).
- Trace `pr_watch_sends` écrite **à la livraison**.

**Hérité**
- Les Global Constraints de J7a valent toutes : interdits de lecture, aucun réseau, faux agents, fixtures
  reconstituées, portes, machine, commits, C6.
- Les codes d'erreur stables du §5.19 : `switch_unsupported`, `switch_agent_busy`, `switch_timeout`,
  `pr_watch_paused`, `pr_watch_full_access`.

## Review Focus

1. **L'agent du terminal ne sort pas dans les 5 s après `/exit`** : il travaille encore, ou il demande une
   confirmation. La bascule est annulée, la raison `switched` retirée, le terminal reste intact, et aucun processus de
   chat n'a jamais été lancé → `switch_timeout_cancels_cleanly` (Task 2).
2. **`SessionEnd { prompt_input_exit }` arrive pendant la bascule.** La session reste ouverte, et la marque `switched`
   est écrite avant l'envoi de Ctrl-U. L'ordre exact est vérifié dans le journal du faux terminal →
   `switched_marked_before_exit_typed` (Task 2).
3. **Le démon plante pendant le tour de continuation.** Au second démarrage, aucun « Reprends » n'est renvoyé. Un
   message de l'utilisateur arrivé avant la relance annule la continuation →
   `second_restart_no_second_continue`, `user_message_cancels_continuation` (Task 4).
4. **Une poussée suit un réveil, ou arrive sans réveil.** Les trois cas sont vérifiés : poussée de l'agent après un
   envoi, poussée pendant un tour de l'agent, poussée seule (humaine). Une cible en accès complet ne reçoit rien. La
   trace n'est écrite qu'à la livraison → `push_attribution_table`, `full_access_never_sent`,
   `send_recorded_on_delivery_only` (Task 13).
5. **Une recherche sur une transcription énorme ou annulée.** La lecture se fait ligne à ligne, une ligne de plus de
   8 Mio est sautée et comptée, et `OperationCancel` arrête le balayage en moins d'une ligne en rendant les résultats
   partiels → `search_cancel_and_line_cap` (Task 11).

---

### Task 1 : contrat `chat.history.v1`, réglages `chat.*`

**Files :**
- Modify : `proto/nyris/v1/{chat.proto,daemon.proto,terminal.proto,worktree.proto}`, `crates/nyris-runtime/src/client.rs`,
  `crates/nyris-daemon/src/{server.rs,chat/mod.rs}`.
- Create : `crates/nyris-daemon/src/chat/settings.rs`.
- Test : `#[cfg(test)]` de `settings.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes : J7a `Surface`, `Chat`, `ChatList`, `ChatCapabilities.switch_to_terminal` ; `AgentSettings::read` (J6a)
  comme modèle de lecture de `settings.json`.
- Produces :
  - **`chat.proto`, section « J7f »** (messages de J7f, numérotés depuis 1) :
    - `ChatSwitchSurface { string chat_id = 1; string terminal_id = 2; Surface target = 3; bool at_turn_end = 4; }`.
      Depuis un terminal : `terminal_id` et `target = CHAT` ; depuis un chat : `chat_id` et `target = TERMINAL`.
      Réponse : `Chat`, `TerminalCreated`, ou `Empty` si la bascule attend la fin du tour.
    - `enum PrWatchOp { PR_WATCH_OP_NONE = 0; PR_WATCH_OP_START = 1; PR_WATCH_OP_RESUME = 2; PR_WATCH_OP_STOP = 3; }`.
    - `ChatUpdate { string chat_id = 1; string terminal_id = 2; optional string title = 3; optional bool auto_archive
      = 4; PrWatchOp watch = 5; bool restart = 6; bool cancel_resume = 7; }`. `terminal_id` seul n'accepte que
      `watch` ; `restart` : « Reprendre » de la puce ; `cancel_resume` : « Annuler » de la reprise après limite.
    - `ChatArchive { string chat_id = 1; bool archived = 2; }`.
    - `ChatHistorySearch { string workspace_id = 1; string query = 2; }` → `OperationStarted`.
    - `ChatHandoff { string chat_id = 1; string session_key = 2; string agent = 3; string model = 4; string account_id
      = 5; }` → `Chat` (le nouveau). `session_key` est la clé d'`AgentSessionItem` de J6e, pour un relais depuis le
      panneau Sessions.
  - **`worktree.proto`** : `SearchHit { string workspace_id = 1; string agent = 2; string session_id = 3; string
    chat_id = 4; string title = 5; int64 at = 6; string snippet = 7; string session_key = 8; }`, posé à côté
    d'`OperationResult` pour éviter un import circulaire ; `OperationResult` gagne `repeated SearchHit search_hits =
    9;`.
  - **Champs J7f dans les messages de J7a** (bloc 45–59) :
    - `Chat` : `string pr_watch = 45; int64 resume_at = 46; bool auto_archive = 47; int64 archived_at = 48; string
      archive_reason = 49; string handoff_from = 50; bool switch_pending = 51;` ;
    - `ChatList` : `bool include_archived = 45;`.
  - **`terminal.proto`** : `TerminalInfo` gagne `string pr_watch = 25; bool switch_pending = 26;`.
  - **`pr_watch`** est l'état de surveillance sous forme de texte :
    - vide (aucune) ;
    - `on` ;
    - `paused_cycles`, `paused_human`, `paused_full_access` ;
    - `stopped_inactive`, `stopped_merged`, `stopped_closed`, `stopped_user`.

    C'est la valeur de `pr_watches.state` (décision 2).
  - **`daemon.proto`** : `Request` 141–145.
  - **`client.rs`** : `chat_switch_surface`, `chat_update`, `chat_archive`, `chat_history_search` (→ `op_id`),
    `chat_handoff`. Toutes exigent `CAP_CHAT_HISTORY`.
  - **`server.rs`** : `CAPABILITIES` gagne `chat.history.v1` ; bras 141–145 → `unsupported` jusqu'à leurs tâches ; 141,
    142, 143 et 145 sont dans `mutates()`.
  - **`chat/settings.rs`** : `pub(crate) struct ChatSettings { idle_stop_minutes: Option<u32> /* None = jamais */,
    resume_work_on_restart: bool, auto_name: bool }`, lu dans `settings.json`. Défauts : 30, vrai, vrai. Valeurs
    permises pour `idle_stop_minutes` : 15, 30, 60, 120, 240, 480, 1 440 ou `"never"` ; toute autre valeur → défaut.
- [ ] **Step 1 : tests rouges** :
  - `settings.rs` : `defaults_and_allowed_values`.
  - `client.rs` : `history_requests_need_cap`.
  - `server.rs` : `history_cap_advertised`, `j7f_arms_unsupported_until_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : contrat de l'historique et réglages ».

### Task 2 : bascule ⌘⇧J dans les deux sens (`ChatSwitchSurface`)

**Files :**
- Create : `crates/nyris-daemon/src/chat/switch.rs`, `crates/nyris-app/src/chat/switch.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,agents/sessions.rs,terminals/mod.rs}` ;
  - app : `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,shell.rs}` ;
  - `crates/nyris-daemon/tests/fixtures/chat/README`.
- Test : `#[cfg(test)]` de `switch.rs` (les deux), `sessions.rs`, `keymap/defaults.rs`, `shell.rs` ;
  `tests/chat_history.rs` (créé).

**Interfaces :**
- Consumes :
  - J6a : `Tracker` / `AgentState` (`idle`, `done`, `working`), la sonde `IDLE`, `scrub_nyris_env` ;
  - J6b : `EndReason`, `closes`, `on_session_event`, `Db::session_current`, `resume::plan`, `resume_argv`, la
    création d'un terminal avec agent ;
  - J7a : `Chats::create { resume_session }`, `agent_sessions.chat_id` et `live_owner`, `Supervised::stop`,
    `wait_dead` ;
  - écriture au PTY (J2) ; J4b feuilles de vue (`Node::View`), `view_slot`.
- Produces :
  - **`switch.rs`** (démon) :
    - `pub(crate) fn exit_command(agent: &str) -> Option<&'static str>` : `claude` → `/exit`, `codex` → `/quit`, sinon
      `None` → `switch_unsupported` ;
    - `pub(crate) const CLEAR_LINE: &[u8] = b"\x15";` (Ctrl-U) ;
    - `pub(crate) const SWITCH_TIMEOUT: Duration = 5 s;`.
    - `Chats::switch(&self, r: v1::ChatSwitchSurface) -> Result<Switched, v1::Error>`, avec `pub(crate) enum Switched
      { Chat(v1::Chat), Terminal(v1::TerminalCreated), Pending }`.
    - **Terminal → chat** :
      - l'agent doit être `idle` ou `done`. S'il travaille : avec `at_turn_end`, `TerminalInfo.switch_pending` vaut
        vrai et la bascule part au passage à `idle` ; sans `at_turn_end` → `switch_agent_busy` ;
      - suivent les étapes 1 à 5 des Global Constraints. L'étape 1 est `Db::session_mark_switched(id, true)`, écrite
        et relue **avant** l'écriture de `CLEAR_LINE`. L'étape 4 attend la mort du groupe : `SessionEnd`, ou la
        sonde `IDLE` revenue à l'invite du shell, avec `SWITCH_TIMEOUT` ;
      - le chat réutilise la ligne `chats` liée à la session (`agent_sessions.chat_id`) s'il en existe une, sinon il est
        créé avec `resume_session`. Le brouillon d'une bascule précédente revient avec lui.
    - **Chat → terminal** :
      - chat au repos, sinon `switch_agent_busy` (ou `Pending` avec `at_turn_end`) ;
      - `Supervised::stop`, `wait_dead` ;
      - terminal créé dans l'espace avec `resume_argv`, modèle et effort du chat ;
      - le chat passe `STOPPED`, avec `live_owner` = `terminal:<id>`.
    - Capacité `switch_to_terminal` vraie pour Claude et Codex.
  - **`agents/sessions.rs`** (J6b) :
    - `Db::session_mark_switched(&self, id, on: bool)` : `end_reason` = `switched` (marque) ou vide ;
    - `on_session_event` : un `SessionEnd` dont la session porte la marque `switched` ne la clôt pas, quelle que soit
      la raison ;
    - `closes("switched")` vaut faux.
  - **App `switch.rs`** :
    - commande `ToggleChatSurface` « Basculer chat / terminal » : `cmd-shift-j` sous macOS, `ctrl-shift-f11`
      ailleurs, contextes chat et terminal d'agent ;
    - agent occupé → toast « L'agent travaille » avec « Basculer à la fin du tour » ;
    - au succès, la feuille de l'onglet est remplacée **à la même place** (`Node::View` du chat ↔ feuille du terminal) ;
    - échec → toast avec le message du démon.
- [ ] **Step 1 : tests rouges** :
  - `switch.rs` (démon) : `exit_command_by_agent` ; `unsupported_for_acp`.
  - `sessions.rs` : `switched_session_not_closed` (`SessionEnd { prompt_input_exit }` après la marque → ouverte).
  - `tests/chat_history.rs` (démon réel, faux `claude` en terminal qui journalise ses entrées) :
    - `switch_terminal_to_chat` (Ctrl-U puis `/exit` reçus, terminal fermé, chat lancé avec `--resume <id>`) ;
    - `switched_marked_before_exit_typed` (Review Focus 2) ;
    - `switch_timeout_cancels_cleanly` (Review Focus 1, faux agent qui ignore `/exit`, horloge en pause) ;
    - `switch_chat_to_terminal` (argv de reprise, modèle et effort) ;
    - `switch_at_turn_end`.
  - App : `cmd_shift_j_azerty` ; `leaf_replaced_in_place` ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : bascule entre chat et terminal ».

### Task 3 : arrêt au repos

**Files :**
- Create : `crates/nyris-daemon/src/chat/lifecycle.rs`.
- Modify : `crates/nyris-daemon/src/chat/mod.rs`.
- Test : `#[cfg(test)]` de `lifecycle.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes : J7a `LiveChat`, `Chats::stop`, `queue_unconfirmed` ; J7b `open_cards`, `queue_pending` ; `ChatSettings`.
- Produces :
  - `pub(crate) fn may_idle_stop(state: v1::AgentState, has_queue: bool, has_card: bool, has_unconfirmed: bool) ->
    bool` (pur).
  - Minuterie par chat, réarmée à chaque fin de tour ou envoi. Au terme, si `may_idle_stop` est vrai → `stop`,
    `life = STOPPED`, et la notice « Arrêté après 30 min au repos ; le prochain message le relance ».
  - `None` (jamais) : aucune minuterie.
- [ ] **Step 1 : tests rouges** :
  - `may_idle_stop_rules` (carte, file, non confirmé → faux) ;
  - `tests/chat_history.rs` `chat_idle_stop` (horloge en pause : 30 min → arrêté ; message → relancé sur la session) ;
  - `idle_stop_skips_busy_chats`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : arrêt au repos ».

### Task 4 : reprise après redémarrage du démon ou de la machine

**Files :**
- Modify : `crates/nyris-daemon/src/chat/{lifecycle.rs,mod.rs,claude/mod.rs}`, `crates/nyris-daemon/src/db/chats.rs`,
  et les adaptateurs Codex et ACP (une ligne : l'identifiant du tour en cours).
- Test : `#[cfg(test)]` de `lifecycle.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - J7a : `Chats::restore` (orphelins, non confirmés → brouillon), `turn_working`, `chats.continuation_id`,
    `UserItem.by_nyris`, `Outgoing.composed` ;
  - J7b : règle des relances au niveau Défaut ;
  - J7d : `Outgoing.attachments`.
- Produces :
  - **`Outgoing`** gagne `pasted: Option<String>`. Chaque constructeur est mis à jour (`grep -rn 'Outgoing {'
    crates`), et l'adaptateur Claude le passe à `user_line(…, pasted)`.
    - **Amendement (pré-vol J7, C1)** : quand `Chats::send` range un envoi composé dans la file (chat occupé), la
      ligne `chat_queue` porte `composed` = 1 et `pasted` (colonnes de `0012`, J7a) ; `queue::flush_after_turn` la
      renvoie seule avec les deux. Une ligne composée non confirmée au redémarrage est abandonnée, jamais remise au
      brouillon (J7a, `restore`) : la continuation ne compte que sur `turn_working` et `continuation_id`.
    - **Amendement (pré-vol J7, C8)** : la ligne ACP est dans `chat/acp/mod.rs`, à l'envoi de `session/prompt` :
      `Db::turn_start(chat_id, message_id)`. Celle de Codex est à `turn/start`.
  - **`db/chats.rs`** : `Db::turn_start(&self, chat_id, message_id)` range `turn_working` = 1, et retient le
    `message_id` qui ouvre le tour dans la mémoire du chat et dans `chats.continuation_id` (préfixé `turn:`).
  - `pub(crate) const RESUME_TEXT: &str = "Le tour précédent a été interrompu par un redémarrage. Reprends là où tu en
    étais.";`
  - `pub(crate) fn continuation(cut_turn: &str, last_continuation: Option<&str>) -> Option<String>` (pur) :
    - rend l'identifiant de la continuation (`cont:<cut_turn>`) ;
    - `None` si le tour coupé était lui-même une continuation (`cut_turn` commence par `cont:`) ou si elle a déjà été
      faite.
  - **`restore`** (après le travail de J7a), si `resume_work_on_restart` :
    - pour chaque chat dont `turn_working` vaut 1 : remet d'abord `turn_working` = 0, **écrit**, puis calcule
      `continuation` ;
    - s'il y a lieu : relance au niveau Défaut, et le bandeau « Accès complet non rejoué » si le chat était en accès
      complet ;
    - envoie `RESUME_TEXT` en `message_id` = `cont:<cut_turn>`, `composed` vrai, `by_nyris` ;
    - un `ChatSend` de l'utilisateur reçu avant cet envoi l'annule (la continuation est marquée faite) ;
    - les autres chats vivants se relancent au prochain message (J7a).
- [ ] **Step 1 : tests rouges** :
  - `continuation_once_rules`.
  - `tests/chat_history.rs` :
    - `chat_resume_after_daemon_restart` (démon tué pendant un tour → orphelin tué, relance avec `--resume`, message
      fixe, `client_composed`, aucun drapeau d'accès complet) ;
    - `second_restart_no_second_continue` (Review Focus 3) ;
    - `user_message_cancels_continuation` (Review Focus 3).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : reprise du travail après un redémarrage ».

### Task 5 : reprise après limite

**Files :**
- Modify : `crates/nyris-daemon/src/chat/{lifecycle.rs,mod.rs,claude/mod.rs}`, `crates/nyris-app/src/chat/view.rs`.
- Test : `#[cfg(test)]` de `lifecycle.rs`, `view.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - `TurnEnd::LIMIT` (Claude : `Out::Limits` de J7a ; Codex : `end_turn` de J7c) ;
  - J6d : l'heure de remise (`resets_at` de la fenêtre atteinte, dans `Usage`).
- Produces :
  - `pub(crate) fn limit_resume_at(resets_at_ms: Option<i64>, now_ms: i64) -> Option<i64>` (pur) : remise + 60 s ;
    `None` sans heure connue (la notice dit alors « Reprise impossible : heure de remise inconnue »).
  - Un tour fini par `LIMIT` arme une minuterie et met `Chat.resume_at`. À l'heure dite :
    - envoi de « Continue. », `composed` vrai, `by_nyris`, au niveau Défaut ;
    - `message_id` = `limit:<chat>:<resets_at>`, ce qui fait **un seul envoi par limite** : un second `LIMIT` sur la
      même remise n'arme rien.
  - `ChatUpdate.cancel_resume` → minuterie levée, `resume_at` = 0. Un message de l'utilisateur la lève aussi.
  - Minuterie en mémoire : un redémarrage du démon la perd, et la notice « Reprise après limite annulée par le
    redémarrage » le dit (ponytail : rangement en base si le besoin se montre).
  - **App** : l'en-tête montre « Reprise à 14:05 — Annuler ».
- [ ] **Step 1 : tests rouges** :
  - `limit_resume_at_rules` ;
  - `tests/chat_history.rs` `limit_continue_once` (deux `LIMIT` sur la même remise → un seul « Continue. ») ;
  - `cancel_resume_clears` ;
  - `view.rs` : `resume_banner_exact`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : reprise après une limite ».

### Task 6 : puce de reprise après plantage ou changement de compte

**Files :**
- Modify : `crates/nyris-daemon/src/chat/{lifecycle.rs,mod.rs}`, `crates/nyris-app/src/chat/{rows.rs,view.rs}`.
- Test : `#[cfg(test)]` de `lifecycle.rs`, `rows.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes : J7a `ErrorItem { chat_process_failed }`, `NoticeItem.action` ; J6d `Accounts::home_of(provider,
  account_id)`.
- Produces :
  - Fin imprévue : `ErrorItem` de J7a, plus `NoticeItem { text: "Claude s'est arrêté (code 1)", action: "restart" }`.
  - `ChatUpdate.restart` → relance sur la session, au niveau Défaut, sans message.
  - **Compte disparu** : à la relance, si `home_of(agent, chat.account_id)` est `None` → pas de relance, et
    `NoticeItem { text: "Le compte <ancien> n'est plus disponible", action: "handoff:<compte actif>" }`. L'action
    ouvre le passage de relais (tâche 12) vers le compte actif ; jamais de reprise d'une session sur un autre compte.
  - **App `rows.rs`** : une notice d'action `restart` montre « Reprendre » et « Détails » (le `detail` de l'erreur
    voisine) ; une action `handoff:` montre « Continuer avec <compte> ».
- [ ] **Step 1 : tests rouges** :
  - `tests/chat_history.rs` `crash_chip_restarts` (`FAKE_CLAUDE_EXIT_AFTER=1` → notice ; `restart` → relancé avec
    `--resume`) ;
  - `account_gone_offers_handoff` ;
  - `rows.rs` : `restart_and_details_buttons`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : puce de reprise ».

### Task 7 : nommage généré, renommage

**Files :**
- Create : `crates/nyris-daemon/src/chat/naming.rs`.
- Modify : `crates/nyris-daemon/src/{server.rs,chat/mod.rs}`, le renommage d'onglet de J4
  (`grep -rn 'RenameTab' crates/nyris-app/src`).
- Test : `#[cfg(test)]` de `naming.rs` ; `tests/chat_history.rs` ; test du renommage d'onglet.

**Interfaces :**
- Consumes :
  - J6e : `generate::run(GenSpec, cancel)` et `AgentSettings.generation` (agent et modèle de génération) ;
  - J7c : `Out::Title` (`title_source = agent`) ; `ChatSettings.auto_name`.
- Produces :
  - `pub(crate) fn title_prompt(first_prompt: &str, first_answer: &str) -> String` : six mots au plus, en français,
    sans ponctuation finale. Les deux textes sont coupés à 4 000 caractères et passés par `wrap_untrusted`.
  - `pub(crate) fn clean_title(out: &str) -> Option<String>` : première ligne, guillemets retirés, 6 mots et 60
    caractères au plus ; vide → `None`.
  - Après le premier tour fini (`END_TURN`), si `auto_name` est vrai et que `title_source` vaut `prompt` : génération
    en tâche de fond (file `Background`), puis `title_source = generated`.
    - Un titre `user` ou `agent` n'est jamais remplacé.
    - Un échec laisse le titre de l'invite, sans avis.

    **Aucun `GenKind` nouveau** : la génération reste interne au démon (décision 4).
  - **Bras 142** `ChatUpdate.title` → `title_source = user`, et `ChatsChanged` publié.
  - **App** : renommer l'onglet d'un chat (J4) envoie `ChatUpdate.title`.
- [ ] **Step 1 : tests rouges** :
  - `naming.rs` : `clean_title_rules` ; `prompt_wraps_untrusted`.
  - `tests/chat_history.rs` :
    - `title_generated_after_first_turn` (faux générateur) ;
    - `user_title_never_replaced` ;
    - `codex_title_skips_generation`.
  - App : `tab_rename_updates_chat`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : nommage et renommage ».

### Task 8 : archivage manuel et automatique

**Files :**
- Create : `crates/nyris-daemon/src/chat/archive.rs`, `crates/nyris-app/src/chat/archive.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,db/chats.rs}` ;
  - app : `crates/nyris-app/src/{daemon_link.rs,commands.rs,shell.rs,chat/view.rs}`.
- Test : `#[cfg(test)]` de `archive.rs` (les deux), `daemon_link.rs`, `shell.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes : J5d `Workspace.review` (états `merged`, `closed`) et `ProjectsChanged` ; J7a `ChatLife::ARCHIVED`,
  `chats.{auto_archive, archived_at, archive_reason}`.
- Produces :
  - `pub(crate) const INACTIVE_ARCHIVE: Duration = 7 jours;` ;
  - `pub(crate) fn auto_reason(review_state: Option<&str>, last_activity_ms: i64, now_ms: i64, auto: bool, life) ->
    Option<&'static str>` (pur) :
    - `pr_merged`, `pr_closed`, `inactive` ;
    - `None` si `auto` est faux, si le chat travaille ou a une carte ouverte, ou s'il est déjà archivé.
  - **Bras 143** `Chats::archive` :
    - `archived` vrai → arrêt du processus, `ARCHIVED`, `archived_at`, `archive_reason = manual` ;
    - faux → `STOPPED`, champs vidés.
  - Balayage au démarrage, à chaque `ProjectsChanged` qui change un `review.state`, et toutes les heures.
  - `ChatList.include_archived` : J7a les exclut par défaut.
  - **Bras 142** `ChatUpdate.auto_archive` (« Ne jamais archiver »).
  - **App** :
    - `daemon_link.rs` : les chats archivés sortent d'`AgentStates`, donc de la section Agents et de ⌘J ;
    - un onglet ouvert montre « Archivé — Désarchiver » ;
    - commande `ArchiveChat` « Archiver le chat » (palette, menu du chat).
- [ ] **Step 1 : tests rouges** :
  - `archive.rs` (démon) : `auto_reason_table`.
  - `tests/chat_history.rs` : `archive_on_pr_merged` ; `never_archive_respected` ; `unarchive_restores_stopped`.
  - App : `archived_hidden_from_agents_and_jump` ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : archivage ».

### Task 9 : apparence, section « Chat » des réglages

**Files :**
- Create : `crates/nyris-app/src/settings_window/chat.rs`.
- Modify : `crates/nyris-app/src/{settings_window/mod.rs,settings.rs,chat/view.rs,chat/rows.rs}`.
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `NyrisTokens` (J1), le modèle de `settings_window/appearance.rs`, la police du terminal (J2).
- Produces :
  - `settings.rs` : `pub(crate) struct ChatLook { font: FontChoice /* Interface | Terminal | Family(String) */,
    size: f32, line_height: f32, max_width: f32, high_contrast: bool }` et `chat_look(&Value) -> ChatLook`. Défauts :
    interface, 13, 1,55, 820 px, normal ; valeurs hors bornes ramenées (taille 10–24, interligne 1,2–2,0, largeur
    560–1 400).
  - Section « Chat » de la fenêtre de réglages :
    - police (« Interface », « Comme le terminal », famille), taille, interligne, largeur, contraste ;
    - « Arrêter un chat au repos après » ;
    - « Reprendre le travail après un redémarrage » ;
    - « Nommer les chats automatiquement ».
  - La vue `chat` relit `ChatLook` à chaque changement de réglages ; les thèmes clair et sombre restent ceux de
    `NyrisTokens`.
- [ ] **Step 1 : tests rouges** : `chat_look_defaults_and_clamps` ; `section_lists_all_settings` ;
  `view_applies_max_width_and_font`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « réglages : section Chat ».

### Task 10 : panneau Sessions, « Ouvrir en chat » et « Ouvrir en terminal »

**Files :**
- Modify : le panneau Sessions de J6e (`grep -rn 'Panel::Sessions' crates/nyris-app/src`), `crates/nyris-app/src/chat/mod.rs`.
- Test : `#[cfg(test)]` du panneau ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - J6e : `AgentSessions`, `AgentSessionItem { key, agent, session_id, … }`, `AgentSessionOpen` (terminal) ;
  - J7a : `chat_list`, `chat_create { resume_session }`, `open_chat` ; erreur `session_busy`.
- Produces :
  - **Rangs** : l'app joint `AgentSessionItem.session_id` aux chats de l'espace (`Chat.session_id`) ; un rang lié à un
    chat montre « Chat » et son titre. Les chats sans session (pas encore lancés) sont ajoutés en tête. Aucun champ
    n'est ajouté au message de J6e.
  - Filtre « Archivés » (`include_archived`).
  - Actions sur une session de Claude ou de Codex :
    - « Ouvrir en chat » : le chat lié s'il existe, sinon `chat_create { resume_session }` ;
    - « Ouvrir en terminal » (J6e).

    Une session tenue par un écrivain → `session_busy`, avec le toast « Session ouverte dans <onglet> — Aller ».
- [ ] **Step 1 : tests rouges** : `sessions_rows_join_chats` ; `archived_filter` ;
  `open_in_chat_resumes_session` (`tests/chat_history.rs` : `--resume <id>`) ; `busy_session_offers_go`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « sessions : chats dans le panneau ».

### Task 11 : recherche dans les sessions (balayage, opération longue, banc)

**Files :**
- Create : `crates/nyris-daemon/src/chat/search.rs`, `crates/nyris-app/src/chat/search.rs`,
  `crates/nyris-daemon/benches/chat_search.rs`.
- Modify : `crates/nyris-daemon/src/{server.rs,chat/mod.rs}`, `crates/nyris-app/src/{commands.rs,shell.rs}`, le panneau
  Sessions.
- Test : `#[cfg(test)]` de `search.rs` (les deux), `shell.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - J3 et J5a : `operations::start`, `OperationCancel`, `admission::Queue::Background` ;
  - J6d : `Db::transcripts_for_dir` (`TranscriptRow`) ; J6b : `agent_sessions` ;
  - J7a : le format de transcription de Claude, `Converter::record` ; J6d `scan/codex.rs` pour la forme des fichiers
    de Codex.
- Produces :
  - `pub(crate) const MAX_LINE: usize = 8 << 20;` ; `pub(crate) const SNIPPET: usize = 160;` ;
    `pub(crate) const MAX_HITS: usize = 200;`.
  - `pub(crate) fn texts(provider: &str, line: &str) -> Vec<(Role, String)>` (pur) :
    - Claude : `user` (hors `tool_result`) et `assistant` (blocs `text` seulement) ;
    - Codex : messages de l'utilisateur et de l'agent ;
    - sorties d'outil et réflexion ignorées.
  - `pub(crate) fn find(haystack: &str, needle_folded: &str) -> Option<usize>` : sans casse, par repli Unicode
    simple.
  - `pub(crate) fn snippet(text: &str, at: usize) -> String` : 160 caractères centrés sur la trouvaille, coupés au
    mot, avec « … ».
  - **Bras 144** :
    - `OperationStarted`, puis balayage en tâche de fond des transcriptions de l'espace (ou de tous les espaces) :
      `agent_sessions`, puis les `TranscriptRow` absentes ;
    - lecture ligne à ligne par `BufReader` ; une ligne > `MAX_LINE` est sautée et comptée ;
    - une trouvaille par session (la plus récente), `MAX_HITS` au plus ;
    - `OperationProgress` : `percent` = fichiers lus, `message` = « 12 résultats » ;
    - `OperationResult.search_hits` à la fin, ou à l'annulation avec les résultats partiels.
  - **App** :
    - commande `SearchSessions` « Chercher dans les sessions » (palette) et champ du panneau Sessions ;
    - résultats : titre, agent, date, extrait ;
    - clic → le chat s'il existe, sinon « Ouvrir en chat » si l'agent le permet, sinon « Ouvrir en terminal ».
  - **Banc** `chat_search` : 1 Gio synthétique (Claude et Codex mêlés), temps mesuré et rapporté dans le rapport de la
    tâche. Au-delà de 3 s, la décision d'un index est notée pour J14, sans rien changer ici.
- [ ] **Step 1 : tests rouges** :
  - `search.rs` :
    - `texts_skip_tools_and_reasoning` (fixtures Claude et Codex) ;
    - `find_ignores_case` ;
    - `snippet_160_word_cut`.
  - `tests/chat_history.rs` :
    - `search_cancel_and_line_cap` (Review Focus 5) ;
    - `search_one_hit_per_session`.
  - App : `search_result_opens_chat_else_terminal` ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes ; banc lancé une fois, sous `nice -n 10`.
- [ ] **Step 5 :** commit « chat : recherche dans les sessions ».

### Task 12 : passage de relais (`ChatHandoff`)

**Files :**
- Create : `crates/nyris-daemon/src/chat/handoff.rs`, `crates/nyris-app/src/chat/handoff.rs`.
- Modify : `crates/nyris-daemon/src/{server.rs,chat/mod.rs}`, `crates/nyris-app/src/{commands.rs,shell.rs,chat/view.rs}`,
  le panneau Sessions.
- Test : `#[cfg(test)]` de `handoff.rs` (les deux), `shell.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - J6e : `generate::run`, `budget::clip`, `DIFF_BUDGET` (200 000) ;
  - J7a, J7c, J7e : `provider_history` (chat ou session du panneau) ;
  - J7d : `Db::draft_set` ; J7a `Chats::create`.
- Produces :
  - `pub(crate) fn history_text(items: &[v1::ChatItem]) -> String` : « Vous : … », « Agent : … », et une ligne
    « Outil : <résumé> » par outil ; réflexion ignorée.
  - `pub(crate) fn handoff_prompt(history_tail: &str) -> String` : but, état, fichiers touchés, prochaines étapes,
    sans outils. Le texte d'historique est passé par `wrap_untrusted`.
  - **Bras 145** :
    - historique de la source, dont on garde les 200 000 derniers octets (`clip` depuis la fin) ;
    - génération par l'agent de génération de J6e ; échec → `generation_failed`, et aucun chat créé ;
    - nouveau chat (agent, modèle, compte demandés) dans le même espace, sans invite ;
    - brouillon : « Reprise d'une session de <agent> (<titre>) », une ligne vide, puis le résumé. **Il n'est pas
      envoyé** ;
    - `chats.handoff_from` = la source ; rend le nouveau `Chat`.
    - **Amendement (pré-vol J7, C8)** : J7e ne lit pas d'historique ACP chez le fournisseur (`provider_history` rend
      une liste vide pour `Acp`, bras écrit par J7c). Pour une source ACP, le relais résume les éléments du chat vivant
      en mémoire (`ChatModel`) ; sans élément en mémoire, il est refusé avec `unsupported` et le texte « Historique
      indisponible pour <agent> : relais impossible », et aucun chat n'est créé. Test `acp_handoff_needs_live_items`.
  - **App** :
    - « Passer à… » dans le menu du chat, le panneau Sessions et la puce de changement de compte (tâche 6) ;
    - dialogue agent et modèle ;
    - le nouveau chat s'ouvre ;
    - en-tête « Suite de <titre> » (lien vers la source).
- [ ] **Step 1 : tests rouges** :
  - `handoff.rs` (démon) : `history_text_roles` ; `tail_budget_from_end`.
  - `tests/chat_history.rs` :
    - `handoff_draft_not_sent` (faux générateur → brouillon exact, `in.jsonl` du nouveau chat sans message) ;
    - `generation_failure_creates_nothing`.
  - App : `handoff_dialog_opens_new_chat` ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : passage de relais ».

### Task 13 : surveillance de PR, « Envoyer à… » vers les chats, bout en bout, `features.md`

**Files :**
- Create : `crates/nyris-daemon/src/chat/watch/{mod.rs,policy.rs,inject.rs}`, `crates/nyris-app/src/chat/watch.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,db/chats.rs}` ;
  - J5d : l'écriture de `review_cache` (`db/forge.rs` ou son appelant : une ligne qui appelle `Watches::on_review`) ;
  - J5a : `GitRemoteOp` push (une ligne : `Watches::human_push_gesture`) ;
  - J6e : `assist/send.rs` (lecture de `DELIVERED`, déjà publiée) ;
  - app : `crates/nyris-app/src/{diff/send.rs,chat/view.rs,chat/summary.rs,notify.rs}`, menu de l'onglet d'agent ;
  - `THIRD_PARTY_NOTICES.md`, `docs/features.md`.
- Test : `#[cfg(test)]` de `policy.rs`, `inject.rs`, `watch.rs` ; `tests/chat_history.rs`.

**Interfaces :**
- Consumes :
  - J5d :
    - `review_cache` (tête, état, vérifications) ;
    - les fonctions des bras `ChecksGet` et `CheckLogGet` (150 dernières lignes masquées) ;
    - la fonction du bras `ReviewGet` (fils) ;
    - `nyris-runtime/src/review.rs::{UNTRUSTED_HEAD, UNTRUSTED_END, wrap_untrusted, format_failures}` ;
  - J6e : `Sender::send` (`AgentSend { untrusted, when_idle }`), `AgentSendChanged` ;
  - J6a : `Tracker` (état et `since` d'un terminal d'agent ; permission rapportée par les hooks) ;
  - J7a et J7b : `Chats::send` avec `composed` et `pasted` (tâche 4), la confirmation au rejeu, le niveau du chat ;
  - J7d : `chips::neutralize`.
- Produces :
  - **`policy.rs`** (pur ; en-tête : Orca `bot-pr-watch-policy.ts`, `bot-pr-watch-triggers.ts`) :
    - `pub(crate) const MAX_CYCLES: u32 = 3;` ; `pub(crate) const INACTIVE: Duration = 3 jours;` ;
    - `pub(crate) enum Event { Head { old: String, new: String }, ChecksFailed { head: String }, BotThreads { head:
      String, ids: Vec<String> }, Merged, Closed, Draft }` ;
    - `pub(crate) struct WatchView { state: String, cycles: u32, human_at: i64, last_send_head: Option<String>,
      target_worked_since_old_head: bool, nyris_push: bool, full_access: bool }` ;
    - `pub(crate) fn is_human_push(v: &WatchView) -> bool` (règle de la section dédiée) ;
    - `pub(crate) fn decide(v: &WatchView, e: &Event, now_ms: i64, already_sent: bool) -> Decision`, avec `pub(crate)
      enum Decision { Send { kind: &'static str }, Pause(&'static str), Stop(&'static str), Ignore }`. Dans l'ordre :
      1. état `stopped_*` → `Ignore` ;
      2. `Merged` ou `Closed` → `Stop` ;
      3. `now - human_at > INACTIVE` → `Stop("stopped_inactive")` ;
      4. en pause → `Ignore` ;
      5. `Draft` → `Ignore` ;
      6. `Head`, avec `is_human_push` → `Pause("paused_human")`, sinon `Ignore` (l'agent a poussé) ;
      7. `ChecksFailed`, avec `cycles >= MAX_CYCLES` → `Pause("paused_cycles")` ;
      8. `full_access` → `Pause("paused_full_access")` ;
      9. `already_sent` (même PR, tête et sorte) → `Ignore` ;
      10. sinon → `Send`.
  - **`inject.rs`** :
    - `pub(crate) fn checks_block(pr: u32, failures: &[(&str, &str)]) -> (String /*consigne*/, String /*non fiable*/)` :
      la consigne de correction d'Orca en français, puis `format_failures` encodé en chaîne JSON sous `UNTRUSTED_HEAD`
      (5 vérifications, 150 lignes chacune) ;
    - `pub(crate) fn threads_block(threads: &[v1::ReviewThread]) -> (String, String)` : fils non résolus dont l'auteur
      est un robot (GitHub : `[bot]` ou type `Bot` ; GitLab : `bot: true`), 10 au plus, 2 000 caractères chacun, avec
      chemin et ligne ;
      **Amendement (pré-vol J7, C14)** : `ReviewComment` de J5d ne porte que `author` (ni type `Bot`, ni `bot:
      true`) : un robot est reconnu au seul identifiant finissant par `[bot]`. Les fils de robots GitLab ne sont pas
      repris (côté sûr). Écart noté dans l'Errata du pré-vol de la spec (§5.17) ;
    - chat Claude : `Outgoing { text: consigne, pasted: Some(non fiable), composed: true, gesture: false }` ;
    - Codex et ACP : un seul texte, consigne puis bloc JSON passé par `neutralize`, `composed: true`, `gesture: false` ;
    - **Amendement (pré-vol J7, C1)** : chat occupé → la ligne de file garde `composed` = 1 et `pasted` ; elle part
      seule, jamais fusionnée à une ligne tapée, et le contrôle « jamais vers l'accès complet » est refait à son envoi ;
    - terminal : `AgentSend { untrusted: true, when_idle: true, submit: true, kind: CHECKS ou COMMENTS }`.
  - **`watch/mod.rs`** : `pub(crate) struct Watches`.
    - `on_review(&self, ws: &str, old: Option<&CacheRow>, new: &CacheRow)` est appelée là où J5d écrit `review_cache`.
      Elle en déduit `Head`, `ChecksFailed`, `Merged`, `Closed` et `Draft`.
    - Les fils de robots sont lus par la fonction de `ReviewGet` **seulement pour une PR surveillée, à une tête nouvelle
      ou une heure au plus après la dernière lecture** (décision 6).
    - `human_push_gesture(ws)` est appelée par le push de J5a.
    - `human_message(target)` est appelée par `Chats::send` (requête 129) et à un `UserPromptSubmit` d'un terminal
      d'agent hors Nyris.
    - **Livraison** : la ligne `pr_watch_sends` est écrite quand le message du chat est confirmé (rejeu), ou à
      `AgentSendChanged { DELIVERED }`. Un envoi expiré ou annulé n'écrit rien ; `cycles` est incrémenté à la même
      écriture.
    - Pause et arrêt → `Chat.pr_watch` ou `TerminalInfo.pr_watch`, un `NoticeItem` dans le chat, et la notification
      exacte « Surveillance de la PR #412 en pause : 3 cycles sans vous », « … : l'agent est en accès complet », « … :
      quelqu'un a poussé sur la branche ».
  - **Bras 142** `ChatUpdate.watch`, pour un chat ou un terminal :
    - `START` : la PR de l'espace doit exister et ne pas être en brouillon (sinon `pr_watch_paused`), la cible ne doit
      pas être en accès complet (sinon `pr_watch_full_access`) ; `started_at` = maintenant, `cycles` = 0 ;
    - `RESUME` : même contrôle, compteur remis à zéro ;
    - `STOP` → `stopped_user`.
  - **App** :
    - « Surveiller la PR #412 » dans l'en-tête du chat, dans le menu contextuel de l'onglet d'agent, et sur la carte de
      PR de J7b (`summary.rs`, le bouton reporté) ;
    - « Reprendre la surveillance » en pause ;
    - `notify.rs` : un passage à `paused_*` ou `stopped_*` notifie ;
    - « Envoyer à… » (`diff/send.rs`, J6e) liste aussi les chats de l'espace : l'envoi passe par `chat_send`, et le
      texte non fiable est rangé en `pasted` côté démon par le même `inject.rs`.
- [ ] **Step 1 : tests rouges** :
  - `policy.rs` :
    - `push_attribution_table` (Review Focus 4 : envoi sur O puis N → agent ; tour de la cible depuis O → agent ; sans
      les deux → humaine ; geste « Pousser » de Nyris → humaine) ;
    - `decide_order` (chaque branche) ;
    - `cycles_cap_pauses_fourth` ;
    - `inactive_from_human_at`.
  - `inject.rs` :
    - `checks_block_json_encoded` (un journal qui contient `"`, `UNTRUSTED_END` et `@~/.ssh/id` reste dans la chaîne
      JSON) ;
    - `bot_threads_only` ;
    - `claude_uses_pasted_content`.
  - `tests/chat_history.rs` :
    - `pr_watch_sends_once` (faux rafraîchissement J5d en échec → un envoi ; même tête → aucun second) ;
    - `full_access_never_sent` (Review Focus 4) ;
    - `send_recorded_on_delivery_only` (Review Focus 4 : `AgentSend` expiré → aucune trace, tête non consommée) ;
    - `terminal_target_via_agent_send`.
  - App : `watch_button_states` ; `pause_notification_exact` ; `send_to_lists_chats`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 : `chat_lifecycle_app`** (démon réel, app sans tête, faux Claude) :
  - ⌘⇧J dans les deux sens ;
  - arrêt au repos puis relance ;
  - démon tué pendant un tour, puis continuation unique ;
  - titre généré ;
  - archivage ;
  - recherche ;
  - relais en brouillon ;
  - surveillance qui envoie une fois puis se met en pause à une poussée humaine.
- [ ] **Step 6 : `README` des fixtures** : vérifications manuelles :
  - `/exit` de Claude et `/quit` de Codex ;
  - Ctrl-U dans les deux TUI ;
  - forme de `pasted_content` d'un envoi composé ;
  - forme des fichiers de Codex lus par la recherche.
- [ ] **Step 7 : `THIRD_PARTY_NOTICES.md`** : Orca (bornes et politique de surveillance, consigne de correction,
  reprise au redémarrage, arrêt au repos, bascule) ; T3Code (archivage, relais).
- [ ] **Step 8 : `docs/features.md`** :
  - cochées « J7f » : l. 239 (surveillance), 364, 365, 379, 380, 381, 385, 386, 387, 391, 392, 393, 401, 403 (chacune
    relue avant d'être cochée ; une ligne couverte en partie est annotée au lieu d'être cochée) ;
  - « J7 fini » dans l'en-tête de la section du mode chat.
- [ ] **Step 9 :** portes complètes, CI verte ; commit « J7f : surveillance de PR, bout en bout, features.md ».

## Merge notes

J7f part de `j3-projets` après J7a à J7e. Chaque implémenteur relit le fichier avant d'y toucher.

- **`Outgoing.pasted`** (tâche 4) change un type que lisent les adaptateurs Claude, Codex et ACP : chaque constructeur
  et chaque adaptateur est mis à jour, et rien d'autre.
- **`agents/sessions.rs`** (J6b) : la marque `switched` et `closes` seulement.
- **J5d et J5a** : une ligne d'appel chacun (`Watches::on_review`, `human_push_gesture`) ; aucune autre retouche.
- **`diff/send.rs`** (J5b, J6e) : la liste des cibles gagne les chats ; l'envoi aux terminaux ne change pas.
- **J7e** (**Amendement (pré-vol J7, C8)**, à la place de « Plan J7e absent à l'écriture ») : la tâche 4 ajoute
  `Db::turn_start` dans `chat/acp/mod.rs`, à l'envoi de `session/prompt` ; la tâche 12 résume pour ACP les éléments
  du chat vivant en mémoire, car `provider_history` rend une liste vide pour `Acp`, et refuse sans eux. Les deux se
  relisent sur le code fusionné de J7e.

## Reports : où ils vont

| Report | Où |
|---|---|
| Bascule ⌘⇧J pour les agents ACP | quand la reprise en terminal d'ACP sera vérifiée (J14) |
| Index de recherche, si le banc dépasse 3 s | décision à prendre en J14 |
| Minuterie de reprise après limite rangée en base | si le besoin se montre (ponytail de la tâche 5) |
| Effacement des images d'un chat archivé seul | non fait : les fichiers sont par espace (J7d) et servent aussi à la réserve ; effacés avec l'espace |
| `nyris search` | J8 |
| Texte tapé dans la TUI avant ⌘⇧J | non repris (ligne effacée par Ctrl-U) ; noté dans le toast « Ligne de saisie effacée » si le terminal n'était pas à l'invite vide |

## Décisions du planificateur

1. **Poussée humaine = tête nouvelle hors de l'attente d'Orca et hors d'un tour de l'agent cible, ou poussée par le
   geste de Nyris** ; **arrêt 3 jours après le dernier geste humain** (`humanAt` d'Orca), et non après l'activité de la
   PR — pourquoi : c'est ce que fait `bot-pr-watch-policy.ts`. L'ajout du tour de l'agent couvre le cas de Nyris, où
   l'agent surveillé travaille aussi sur la branche.
2. **`pr_watches.state` porte la raison** (`paused_human`, …) et `started_at` le repère humain ; l'attente de poussée
   se déduit de `pr_watch_sends` — pourquoi : la table des numéros ne donne aucune migration à J7f, et ces colonnes
   suffisent sans en ajouter.
3. **Pas de plafond de réveils par commentaires** (Orca : 10) — pourquoi : la clé (PR, tête, sorte) limite déjà les
   commentaires à un envoi par tête, et toute tête nouvelle hors attente met en pause.
4. **Titre et résumé de relais générés en interne par `generate::run`, sans `GenKind` nouveau** — pourquoi : aucun
   client ne les demande ; ajouter des valeurs à l'enum de J6e sortirait de la table des numéros.
5. **La bascule réutilise la ligne `chats` liée à la session** — pourquoi : le brouillon resté dans le chat est
   retrouvé au retour (spec §5.13), sans copie.
6. **Fils de robots lus par `ReviewGet` pour les seules PR surveillées, au plus une fois par heure ou à une tête
   nouvelle** — pourquoi : le résumé de J5d ne porte pas les fils ; c'est le seul écart avec « aucun appel de plus »,
   borné et limité aux surveillances actives.
7. **Résultats de recherche à la fin (ou à l'annulation), compte au fil de l'eau** — pourquoi : `OperationProgress` n'a
   pas de champ libre pour J7f ; `search_hits` (9) est le seul champ donné.
8. **`Outgoing.pasted` ajouté en tâche 4** — pourquoi : J7a ne portait que `composed` ; la reprise, la limite et la
   surveillance ont besoin du texte non fiable à part.

## Relecture du plan

- **Couverture de la spec** : les 13 lignes de §7 J7f ont chacune une tâche. Chaque point du coordinateur est couvert :
  - bornes d'Orca (13) ; `client_composed` (4, 5, 13) ;
  - jamais vers l'accès complet (13) ;
  - historique du fournisseur (10, 12) ; balayage à la demande (11) ;
  - bascule avec annulation au délai, Ctrl-U, `switched` d'abord (2) ;
  - non confirmés en brouillon (J7a, repris en 4) ; une continuation par coupure (4) ;
  - poussée humaine tranchée (section dédiée).
- **Numéros** :
  - `Request` 141–145 ; champs 45–51 de `Chat`, 45 de `ChatList` ;
  - `TerminalInfo` 25–26, `OperationResult` 9 ;
  - messages de J7f numérotés depuis 1 ;
  - aucun champ dans un message de J7b à J7e ; aucune migration.
- **Types** :
  - `Outgoing.pasted` (4) est repris par les tâches 5 et 13 ;
  - `ChatSettings` (1) par les tâches 3, 4 et 7 ;
  - `provider_history` par les tâches 10 et 12 ;
  - `Watches` (13) par J5d et J5a, une ligne chacun.
- **Review Focus** : chacun des cinq cas a son test dans la tâche qui le possède.
- **Proportion** : 13 tâches, comme la spec.
