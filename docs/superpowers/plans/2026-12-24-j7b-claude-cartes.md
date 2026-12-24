# J7b — Claude complet et cartes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J7 compte six plans, **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f** (spec §7). **J7b** (ce plan, 12 tâches)
part de `j3-projets` **après la fusion de J7a** et tourne **en parallèle de J7c** (Codex par chat). Il complète le chat
Claude :
- cartes de permission, questions et approbation de plan ;
- niveaux de permission, modèle et effort en direct ;
- pilotage et file ;
- agents secondaires imbriqués ;
- bifurcation et double Échap ;
- résumé de tour, puces de fichiers et cartes de PR ;
- suggestion d'invite, mode zen, avis et objectifs, annonces au lecteur d'écran ;
- attribution depuis le flux.

**Les cartes sont neutres** : `chat/cards.rs` (tâche 1) ne connaît aucun protocole, et Codex s'y branche (décision 26
de la spec, voir « Branchement de Codex »).

**Goal :**
- une demande de permission de Claude devient une carte qu'on accepte une fois, pour la session ou toujours dans ce
  dépôt, ou qu'on refuse avec un message, sans jamais l'accepter par accident en tapant ;
- les questions et le plan de Claude se répondent dans le chat ;
- on change de niveau, de modèle et d'effort en direct ;
- ↩ pilote pendant un tour, Tab met en file, et la file part groupée ;
- on bifurque une conversation, entière ou depuis un message ;
- chaque tour qui touche des fichiers se résume en puces qui ouvrent le diff.

**Architecture :**
- **Démon**, dans `crates/nyris-daemon/src/chat/` :
  - `cards.rs` : cartes neutres, réponses, interruption ;
  - `queue.rs` : pilotage, file, envoi groupé ;
  - `summary.rs` : résumé de tour, liens de PR ;
  - `attribution.rs` ;
  - `claude/cards.rs` : `can_use_tool` ↔ cartes ;
  - `claude/options.rs` : niveaux, modèle, effort, mode Plan ;
  - `claude/fork.rs`.
- **App**, dans `crates/nyris-app/src/chat/` :
  - `cards.rs` : rendu, focus, touches ;
  - `question.rs`, `options.rs`, `queue.rs`, `fork.rs`, `summary.rs`, `announce.rs`.
- Le composer (J7a) gagne pilotage, file, suggestion et double Échap.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, gpui `=0.3.0`, gpui-kit `1.0.0` :
- `questionnaire` avec `with_multiple` et `with_freeform` (gpui-base) ;
- `LiveRegion` ;
- le champ choisi en J7a.

**Aucun crate nouveau.**

**Spec :** `docs/superpowers/specs/2026-12-24-j7-chat-design.md` (commit `8197130`, avec son « Errata (plan J7a) »).
Sections utilisées :
- §5.4 (état `blocked`) ; §5.5 (contrôle, journal d'objectifs, attribution) ;
- §5.8 (agents secondaires, cartes, mode zen, en-tête) ;
- §5.9 en entier ;
- §5.10 (pilotage, file, identifiant par message, Tab, suggestion) ;
- §5.11 en entier ; §5.17 (« Surveiller » laissé à J7f) ; §5.20 (Échap, Tab, priorité) ;
- §5.23 ; §6 (lignes J7b) ; §7 « J7b » ; §8 (lignes J7b) ;
- §9 décisions 7, 8, 14, 21, 22, 26.

Contrôle du constructeur : `.superpowers/sdd/j7-spec-builder-check.md` (Q1 à Q3, Q6, Q7, Q12). Plan précédent et table des
numéros : `2026-12-24-j7a-socle-chat.md`.

**Sources (MIT) :**
- Orca, commit `aa011193` :
  - `src/renderer/src/components/native-chat/` (cartes, file groupée, options, bifurcation, résumé de tour) ;
  - `src/main/claude/claude-kept-agent-query.ts` (`applyFlagSettings`) ;
  - le drapeau `resume-session-at`.
- SDK Python et doc publique de Claude Agent (`CanUseTool` avec `defaultToNo` et `suppressAlwaysAllowRule` ;
  `PermissionUpdate` et ses destinations ; « user-input » pour `AskUserQuestion` ; `ExitPlanMode`).

## Numéros (bloc J7b de la table de J7a, repris tel quel)

| Message | J7b |
|---|---|
| `Request` (oneof) | 134 `chat_respond`, 135 `chat_set_options`, 136 `chat_fork`, 137 `chat_queue_edit` |
| `Response`, `Event` | aucun (`ChatFork` rend `Chat`, 68) |
| Messages et enums créés par J7a (`Chat`, `ChatItem`, `UserItem`, …) | champs et variantes **20–29** seulement |
| Messages et enums créés par J7b | les siens, numérotés depuis 1 |
| Migration | aucune (tables de `0012`) |
| Capacité | aucune nouvelle : `chat.v1` ; les contrôles suivent `ChatCapabilities` |

J7c utilise le bloc 30–34 des mêmes messages. Les deux plans écrivent dans des sections « J7b » et « J7c » distinctes de
`chat.proto`.

## Branchement de Codex sur les cartes (décision 26 de la spec)

- **Côté J7b, la tâche 1 tient l'interface neutre** : `cards::open`, `Answer`, `ChatCmd::Respond`, `Chats::respond`,
  et la réponse de chaque carte ouverte à l'interruption. Elle ne contient aucun mot de Codex.
- **Le second fusionné de J7b et J7c branche les requêtes de Codex** :
  - `item/commandExecution/requestApproval`, l'approbation des modifications et `item/permissions/requestApproval`
    deviennent une `PermissionCard` ;
  - `item/tool/requestUserInput` devient une `QuestionCard` ;
  - `ChatCmd::Respond` est traité dans l'adaptateur Codex.
- **Si J7b fusionne en second**, c'est l'étape 2 de la **tâche 12**. Si J7c fusionne en second, J7c le fait avec
  l'interface de la tâche 1.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12**, un seul agent lourd (J7c tourne à côté).

Chaque tâche porte son côté démon puis son côté app. Elles s'appuient sur la carte (1) ou le composer (5, 7, 9) :
découper en voies ne ferait que déplacer les dépendances.

| Tâches | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/chat.proto` (sections J7b), `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,chat/{mod.rs,cards.rs,state.rs,claude/{mod.rs,cards.rs}},db/chats.rs}`, `nyris-app/src/chat/{cards.rs,rows.rs,composer.rs,view.rs}` |
| 2–4 | `chat/claude/{cards.rs,options.rs,launch.rs,convert.rs}`, `nyris-app/src/{chat/{question.rs,options.rs,view.rs},agents/launch_dialog.rs}` |
| 5–7 | `chat/{queue.rs,mod.rs,model.rs}`, `chat/claude/{mod.rs,fork.rs}`, `nyris-app/src/chat/{queue.rs,composer.rs,fork.rs,model.rs,rows.rs,view.rs}` |
| 8–11 | `chat/{summary.rs,attribution.rs}`, `nyris-runtime/src/agents/hash.rs`, `nyris-cli/src/hook.rs`, `nyris-app/src/{chat/{summary.rs,announce.rs,view.rs,composer.rs},commands.rs,keymap/defaults.rs}` |
| 12 | bout en bout, branchement de Codex si J7c est déjà fusionné, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J7b.

**Cartes**
- **Une carte ne vole jamais le focus :**
  - elle ne prend jamais le focus à un composer qui contient du texte ; sinon, ↩ n'agit sur elle qu'après 400 ms de
    focus ;
  - avec `defaultToNo`, le focus va sur « Non », ↩ n'approuve pas, et 1 n'est pas lié ;
  - avec `suppressAlwaysAllowRule`, le choix 2 est masqué ;
  - le libellé du choix 2 dit où la règle est gardée : « pour cette session » (destination `session`), « toujours dans
    ce dépôt » (`localSettings`) ;
  - les choix 1, 2 et 3 acceptent aussi `&`, `é` et `"`.
- **Trois choix :** « Oui » (1), « Oui, et ne plus demander … » (2), « Non » (3, avec un champ « Dire à l'agent quoi
  faire » qui part en message de refus).
- **Toute requête du serveur est répondue.** À l'interruption, chaque carte ouverte reçoit sa réponse (Claude `deny`).
- **Priorité d'Échap** : liste flottante (J7d), puis carte ouverte (Non), puis interruption.

**Relances et options**
- **Relances** : « seul un envoi tapé par l'utilisateur dans ce chat relance un processus en accès complet ; toute
  relance automatique part au niveau Défaut », avec le bandeau « Accès complet non rejoué ».
- **Jamais `--permission-mode default`**. L'accès complet se lance avec `--allow-dangerously-skip-permissions`.
- **Modèle et effort en direct** : `set_model` ; `apply_flag_settings { settings: { effortLevel } }`, sans relance.

**Composer, file et pilotage**
- **Pendant un tour** : ↩ pilote (`priority` absent, le message est pris dans le tour) ; Tab met en file.
- **La file reste celle du démon** (`chat_queue`), sans `priority: "later"`. Elle part groupée en un seul message à la
  fin du tour.
- **Identifiant par message** (`uuid`, confirmé par `--replay-user-messages`) : une ligne de file ou de pilotage reste
  `sent_unconfirmed` jusqu'à la confirmation.
- **Bifurcation** : `--resume <id> --fork-session --session-id <uuid v4>`, plus `--resume-session-at <uuid du message>`
  pour une bifurcation depuis un message.
- **Double Échap** : pas de chord ; le composer détecte un second Échap dans les 500 ms, champ vide et agent au repos,
  et ouvre « Revenir à un message ». Pendant un tour, Échap interrompt tout de suite.
- **Tab** : liste de mentions ouverte → compléter (J7d) ; sinon file (pendant un tour) ou suggestion (champ vide).

**Accessibilité**
- Une carte qui attend est annoncée dans une région vivante (« Claude demande la permission d'exécuter Bash »).
- La fin d'un tour d'un chat en arrière-plan est annoncée au plus une fois par chat et par minute.
- Le texte en flux n'est pas relu mot à mot : l'élément est annoncé une fois complet.

**Hérité de J7a**
- Les Global Constraints de J7a valent toutes : interdits de lecture, aucun réseau, aucun vrai `claude`, faux
  `fake-claude.sh`, fixtures reconstituées, portes, machine, commits, C6.
- Les fixtures de J7b s'ajoutent à `tests/fixtures/chat/claude/`, et le `README` liste leurs points à vérifier.

## Review Focus

1. **Claude lance deux outils en parallèle, d'où deux cartes ouvertes à la fois.** Chacune se répond seule ; Échap ne
   répond qu'à la carte qui a le focus ; une interruption répond aux deux → `two_cards_answered_separately` (Task 1).
2. **L'utilisateur répond à une carte alors que Claude s'est arrêté** (plantage, arrêt, redémarrage du démon). Le démon
   rend `chat_card_closed`, et la carte affiche « Demande expirée » au lieu de rester ouverte →
   `respond_after_exit_closed` (Task 1).
3. **L'accès complet est choisi pendant un tour, ou avec une carte ouverte.** Rien n'est relancé au milieu du tour ;
   l'en-tête montre « Accès complet au prochain message » ; le relancement a lieu au prochain envoi tapé, une fois
   l'agent au repos → `full_access_waits_for_idle` (Task 3).
4. **Une entrée de file est modifiée au moment où le tour finit.** Si elle est déjà partie, la modification est
   refusée (`queue_entry_sent`) et le texte modifié revient dans le champ ; jamais l'ancien texte envoyé en silence
   → `edit_after_send_refused` (Task 5).
5. **On bifurque depuis un message dont Claude n'a pas encore donné l'`uuid`** (élément encore en flux). La
   bifurcation est refusée avec « Ce message n'est pas encore enregistré », jamais faite au mauvais endroit →
   `fork_unknown_uuid_refused` (Task 7).

---

### Task 1 : contrat J7b ; cartes neutres ; cartes de permission de Claude (démon et app)

**Files :**
- Modify :
  - protocole et client : `proto/nyris/v1/chat.proto`, `crates/nyris-runtime/src/client.rs` ;
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,chat/state.rs,chat/claude/mod.rs,db/chats.rs}` ;
  - app : `crates/nyris-app/src/chat/{rows.rs,composer.rs,view.rs}`.
- Create : `crates/nyris-daemon/src/chat/{cards.rs,claude/cards.rs}`, `crates/nyris-app/src/chat/cards.rs`,
  `crates/nyris-daemon/tests/fixtures/chat/claude/can-use-tool.jsonl`.
- Modify (faux) : `crates/nyris-daemon/tests/fixtures/chat/{fake-claude.sh,README}`. Le faux de J7a sait déjà émettre
  un `control_request` d'un fichier de tour et attendre une ligne de réponse (`got.jsonl`). J7b ajoute :
  - chaque lancement écrit ses arguments dans `$FAKE_DIR/argv-<k>.txt` (`k` = numéro du lancement, 1, 2, …) ;
  - un `control_request` reçu de Nyris (`set_model`, `set_permission_mode`, `apply_flag_settings`) → `control_response`
    `success` avec le `request_id` relu.

  Ces deux réglages servent aux tâches 3 et 7.
- Test : `#[cfg(test)]` de chaque fichier créé, `client.rs`, `server.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes (J7a) : `ChatCmd`, `AdapterCtx`, `ChatModel::apply`, `Peer::respond`, `state::agent_state(open_card)`,
  `tool_summary`, `EditItem` ; `rows.rs`, `composer.rs`.
- Produces :
  - **`chat.proto`, section « J7b »** (messages créés par J7b, numérotés depuis 1) :
    - `enum CardState { CARD_STATE_OPEN = 0; CARD_STATE_ALLOWED = 1; CARD_STATE_ALLOWED_ALWAYS = 2; CARD_STATE_DENIED
      = 3; CARD_STATE_CANCELLED = 4; CARD_STATE_ANSWERED = 5; CARD_STATE_EXPIRED = 6; }` (valeurs préfixées, convention
      des `.proto` du dépôt : noms uniques dans le paquet) ;
    - `PermissionCard { string tool = 1; string summary = 2; string input_json = 3; EditItem edit = 4; string
      always_label = 5; bool default_to_no = 6; CardState state = 7; string note = 8; string blocked_path = 9; }`
      (`always_label` vide = choix 2 masqué ; `note` : message de refus) ;
    - `QuestionOption { string label = 1; string description = 2; }` ; `Question { string header = 1; string text =
      2; repeated QuestionOption options = 3; bool multiple = 4; bool freeform = 5; }` ; `QuestionAnswer { string
      question = 1; repeated string chosen = 2; string text = 3; }` ; `QuestionCard { repeated Question questions =
      1; CardState state = 2; repeated QuestionAnswer answers = 3; }` ;
    - `PlanApproval { string markdown = 1; CardState state = 2; Permission continue_as = 3; }` ;
    - `enum StepState { STEP_STATE_PENDING = 0; STEP_STATE_IN_PROGRESS = 1; STEP_STATE_COMPLETED = 2; }` ; `PlanStep { string text = 1;
      StepState state = 2; }` ; `PlanSteps { repeated PlanStep steps = 1; }` ;
    - `FileChange { string path = 1; uint32 added = 2; uint32 removed = 3; }` ; `TurnSummary { repeated FileChange
      files = 1; uint32 added = 2; uint32 removed = 3; }` ;
    - `PrCard { string url = 1; uint64 number = 2; string project_id = 3; }` ;
    - `QueueEntry { string message_id = 1; string text = 2; double position = 3; bool sent = 4; }` ;
    - `enum Decision { DECISION_UNSPECIFIED = 0; DECISION_ALLOW = 1; DECISION_ALLOW_ALWAYS = 2; DECISION_DENY = 3;
      DECISION_APPROVE_PLAN = 4; DECISION_KEEP_PLANNING = 5; DECISION_ANSWER = 6; }` ;
    - `ChatRespond { string chat_id = 1; string item_id = 2; Decision decision = 3; string message = 4; repeated
      QuestionAnswer answers = 5; Permission continue_as = 6; }` ;
    - `ChatSetOptions { string chat_id = 1; optional string model = 2; optional string effort = 3; optional Permission
      permission = 4; optional bool plan_mode = 5; optional bool zen = 6; }` ;
    - `ChatFork { string chat_id = 1; optional uint64 at_index = 2; bool rewind = 3; }` ;
    - `enum QueueOp { QUEUE_OP_UNSPECIFIED = 0; QUEUE_OP_EDIT = 1; QUEUE_OP_REMOVE = 2; QUEUE_OP_MOVE = 3;
      QUEUE_OP_SEND = 4; }` ; `ChatQueueEdit { string
      chat_id = 1; string message_id = 2; QueueOp op = 3; string text = 4; double position = 5; }`.
  - **Champs J7b dans les messages de J7a** (bloc 20–29) :
    - `ChatItem` : `oneof kind` gagne `PermissionCard permission = 20; QuestionCard question = 21; PlanApproval
      plan_approval = 22; PlanSteps plan = 23; TurnSummary turn_summary = 24; PrCard pr_card = 25;`, et `string
      provider_uuid = 26` ;
    - `Chat` : `bool plan_mode = 20; bool zen = 21; repeated QueueEntry queue = 22; string suggestion = 23; string goal
      = 24; optional Permission pending_permission = 25;` (niveau choisi mais pas encore appliqué ; absent =
      aucun, puisque 0 vaut `PERMISSION_DEFAULT` ; `Permission` vient de J6b, importé) ;
    - `UserItem` : `bool steered = 20; uint32 batched = 21;` (nombre d'entrées de file groupées).
  - **`daemon.proto`** : `Request` 134 `chat_respond`, 135 `chat_set_options`, 136 `chat_fork`, 137 `chat_queue_edit`.
  - **`client.rs`** :
    - `chat_respond(&self, r: v1::ChatRespond) -> Result<(), ClientError>` ;
    - `chat_set_options(&self, o: v1::ChatSetOptions)` ;
    - `chat_fork(&self, f: v1::ChatFork) -> Result<v1::Chat, _>` ;
    - `chat_queue_edit(&self, e: v1::ChatQueueEdit)`.

    Toutes exigent `CAP_CHAT`.
  - **`server.rs`** : bras 134 → `Chats::respond` ; 135 à 137 → `unsupported` jusqu'aux tâches 3, 7 et 5 ; les quatre
    sont dans `mutates()`. Dans le bras 135, `plan_mode` et `zen` restent `unsupported` jusqu'aux tâches 4 et 10 (C6 :
    pas de champ accepté sans effet).
  - **`chat/cards.rs`** (neutre : aucun protocole) :
    - `pub(crate) enum Answer { Allow, AllowAlways, Deny { message: String }, Cancel, Questions(Vec<v1::QuestionAnswer>),
      ApprovePlan { continue_as: v1::Permission }, KeepPlanning { message: String } }` ;
    - `ChatCmd::Respond { item_id: String, answer: Answer }` (variante ajoutée).
    - `pub(crate) fn answer_from(req: &v1::ChatRespond, item: &v1::ChatItem) -> Result<Answer, v1::Error>` :
      - la décision doit convenir à la sorte de carte ;
      - `ALLOW_ALWAYS` sans `always_label` → `invalid_argument` ;
      - carte non `OPEN` → `chat_card_closed`.
    - `pub(crate) fn open(model: &mut ChatModel, item_id: &str, kind: CardBody) -> ()`, avec `pub(crate) enum CardBody
      { Permission(v1::PermissionCard), Question(v1::QuestionCard), Plan(v1::PlanApproval) }` : met la carte et l'état
      `BLOCKED` (`permission`, `question` ; le plan compte comme `permission`).
    - `pub(crate) fn close(model: &mut ChatModel, item_id: &str, state: v1::CardState, note: &str)`.
    - `pub(crate) fn open_cards(model: &ChatModel) -> Vec<String>`.
    - `Chats::respond(&self, req: v1::ChatRespond) -> Result<(), v1::Error>` : carte ouverte et processus vivant, sinon
      `chat_card_closed` et la carte passe `EXPIRED`.
    - `Chats::interrupt` répond d'abord `Answer::Cancel` à chaque carte de `open_cards`, puis interrompt.
    - Les cartes encore ouvertes à la fin d'un processus passent `EXPIRED`.
    - `chat_notices` : `Db::notice_add(&self, chat_id: &str, at: i64, kind: &str, summary: &str)`. Résumés exacts,
      sans commande ni contenu : « Permission accordée : Bash », « Permission accordée pour cette session : Bash »,
      « Permission accordée dans ce dépôt : Bash », « Permission refusée : Bash ».
  - **`claude/cards.rs`** (en-tête : SDK Python `CanUseTool`, `PermissionUpdate`) :
    - `pub(crate) fn permission_card(req: &Value, cwd: &Path) -> v1::PermissionCard` :
      - `tool_name`, `summary` (`tool_summary`), `input`, `edit` pour `Edit`, `Write` et `MultiEdit` ;
      - `default_to_no` et `blocked_path` lus dans la requête ;
      - `always_label` d'après la destination de la première `permission_suggestions` : `session` → « Oui, et ne plus
        demander pour cette session » ; `localSettings` → « Oui, et toujours dans ce dépôt » ; `projectSettings` →
        « Oui, et toujours dans ce dépôt (partagé) » ; `userSettings` → « Oui, et toujours pour moi » ;
      - libellé vide si `suppressAlwaysAllowRule` ou s'il n'y a aucune suggestion.
    - `pub(crate) fn permission_reply(answer: &Answer, req: &Value) -> Value` :
      - `Allow` → `{"behavior":"allow","updatedInput": <input>}` ;
      - `AllowAlways` → la même chose, plus `"updatedPermissions": [<la suggestion>]` ;
      - `Deny` → `{"behavior":"deny","message": "The user denied this. <message>"}` ;
      - `Cancel` → `{"behavior":"deny","message":"Interrupted by the user.","interrupt":true}`.
    - L'adaptateur garde `item_id → RequestId`. `item_id` = `perm:<tool_use_id>`.
    - Le refus de J7a (« Cartes de permission : J7b ») est retiré.
  - **App `chat/cards.rs`** :
    - `pub(crate) enum Choice { Yes, Always, No }` ;
    - `pub(crate) fn may_take_focus(composer_text: &str) -> bool` (vide seulement) ;
    - `pub(crate) const ENTER_ARM: Duration = 400 ms;` ; `pub(crate) fn enter_choice(card: &v1::PermissionCard,
      focused_for: Duration) -> Option<Choice>` (`None` avant 400 ms, ou avec `default_to_no`) ;
    - `pub(crate) fn initial_choice(card) -> Choice` (`No` avec `default_to_no`, sinon `Yes`) ;
    - `pub(crate) fn key_choice(key: &str, card) -> Option<Choice>` : `1` et `&` → `Yes`, sauf avec `default_to_no` ;
      `2` et `é` → `Always` s'il est montré ; `3` et `"` → `No` ;
    - `pub(crate) fn title(agent: &str, card) -> String` : « Claude demande la permission d'exécuter Bash ».
    - Rendu :
      - encadré, bordure ambre tant que `OPEN` ;
      - résumé, entrée dépliable, diff pour une écriture ;
      - boutons « Oui », libellé du choix 2, « Non » ;
      - « Non » ouvre le champ « Dire à l'agent quoi faire » : ↩ envoie `DENY` avec le message, Échap ferme le champ ;
      - carte fermée : une ligne « Accordé », « Accordé pour cette session », « Accordé dans ce dépôt », « Refusé »,
        « Annulé » ou « Demande expirée ».
    - Annonce dans un `LiveRegion` à l'ouverture (titre exact).
  - **Échap dans le chat** (`composer.rs`, `view.rs`) : carte ouverte (celle qui a le focus, sinon la plus ancienne) →
    `DENY` sans message ; sinon interruption (J7a).
- [ ] **Step 1 : tests rouges** :
  - `cards.rs` (démon) : `answer_matches_card_kind` ; `always_without_label_refused` ; `closed_card_refused` ;
    `open_sets_blocked_permission`.
  - `claude/cards.rs` :
    - `card_from_request` (fixture `can-use-tool.jsonl`) ;
    - `always_label_by_destination` (quatre destinations exactes ; `suppressAlwaysAllowRule` → vide) ;
    - `default_to_no_read` ;
    - `replies_exact` (JSON exact des quatre réponses).
  - `tests/chat.rs` :
    - `permission_card_round_trip` (le faux émet `can_use_tool` → carte `OPEN`, état `BLOCKED{PERMISSION}` ;
      `ChatRespond ALLOW_ALWAYS` → `got.jsonl` porte `updatedPermissions` ; notice rangée) ;
    - `two_cards_answered_separately` (Review Focus 1) ;
    - `interrupt_answers_open_cards` (deux cartes ouvertes, `ChatInterrupt` → deux `deny` avec `interrupt` vrai,
      **avant** le `control_request` `interrupt`) ;
    - `respond_after_exit_closed` (Review Focus 2).
  - App `cards.rs` :
    - `never_steals_focus_from_typing` (composer « abc » → focus gardé ; ↩ envoie le message, la carte reste `OPEN`) ;
    - `enter_armed_after_400ms` (`advance_clock` 399 ms → rien ; 400 ms → `ALLOW`) ;
    - `default_to_no_focus_and_keys` (focus sur « Non », ↩ sans approbation, `1` sans effet) ;
    - `azerty_keys` (`&` → `ALLOW`, `é` → `ALLOW_ALWAYS`, `"` → « Non ») ;
    - `deny_with_message` ;
    - `escape_answers_card_before_interrupt` ;
    - `card_announced`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : cartes de permission (démon neutre, Claude, app) ».

### Task 2 : `AskUserQuestion` par `questionnaire`

**Files :**
- Modify : `crates/nyris-daemon/src/chat/claude/{cards.rs,mod.rs}`.
- Create : `crates/nyris-app/src/chat/question.rs`, `crates/nyris-daemon/tests/fixtures/chat/claude/turn-question.jsonl`.
- Test : `#[cfg(test)]` de `claude/cards.rs`, `question.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâche 1 (`cards::open`, `Answer::Questions`, `ChatRespond.answers`).
- Produces :
  - **`claude/cards.rs`** :
    - `pub(crate) fn question_card(input: &Value) -> v1::QuestionCard` : `questions[].{question, header, options[].{label,
      description}, multiSelect}` ; `freeform` toujours vrai (réponse libre de Claude Code) ;
    - `pub(crate) fn question_reply(input: &Value, answers: &[v1::QuestionAnswer]) -> Value` :
      `{"behavior":"allow","updatedInput":{"questions": <questions>, "answers": {<question>: <libellé, ou libellés
      joints par ", ", ou texte libre>}}}` (forme de la doc « user-input », figée sur fixture) ;
    - `Cancel` → le refus de la tâche 1.
    - Un `can_use_tool` dont `tool_name` vaut `AskUserQuestion` ouvre cette carte (`BLOCKED{QUESTION}`).
  - **`question.rs`** (app) : `questionnaire` avec `with_multiple` selon `multiple` et `with_freeform`.
    - « Répondre » → `ChatRespond { decision: ANSWER, answers }`.
    - Échap → `DENY`.
    - Fermée, elle affiche la ligne « Répondu : <réponses> ».
- [ ] **Step 1 : tests rouges** :
  - `claude/cards.rs` : `question_card_from_input` ; `question_reply_exact` (choix simple, multiple joint par « , »,
    texte libre).
  - `tests/chat.rs` : `ask_user_question_round_trip`.
  - `question.rs` : `multiple_choice_answer` ; `freeform_answer` ; `escape_denies`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : questions de Claude par questionnaire ».

### Task 3 : niveaux de permission, modèle, effort en direct (`ChatSetOptions`)

**Files :**
- Create : `crates/nyris-daemon/src/chat/claude/options.rs`, `crates/nyris-app/src/chat/options.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,chat/claude/{mod.rs,launch.rs},db/chats.rs}` ;
  - app : `crates/nyris-app/src/{chat/view.rs,agents/launch_dialog.rs}`.
- Test : `#[cfg(test)]` de `options.rs` (les deux), `launch.rs`, `launch_dialog.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J7a `ClaudeLaunch`, `argv`, la relance au message, `ChatRow`, `Peer::request` ; J6 catalogue (modèles,
  effort).
- Produces :
  - **`launch.rs`** :
    - `ClaudeLaunch` gagne `permission: Level` et `full_access: bool` ; `pub(crate) enum Level { Default, AcceptEdits,
      Full }` ;
    - `argv` : `AcceptEdits` → `--permission-mode acceptEdits` ; `Full` **et** `full_access` → `--permission-mode
      bypassPermissions --allow-dangerously-skip-permissions` ; `Full` sans `full_access` → rien (Défaut) ; jamais
      `--permission-mode default`.
    - `full_access` dépend de **l'origine** du lancement, pas d'un drapeau du protocole : il n'est vrai que pour un
      lancement déclenché par la requête 129 (`ChatSend` de l'utilisateur), par `QUEUE_OP_SEND` (clic « Envoyer »
      sur la file : geste de l'utilisateur dans ce chat) ou par la création. Toute autre relance (restauration,
      message composé par Nyris, bifurcation) le met à faux.
    - **Amendement (pré-vol J7, C2)** : l'origine n'a qu'un porteur, `Outgoing.gesture: bool` (celui de J7c, tâche 2).
      `full_access = (niveau == Full) && o.gesture`. Si J7b fusionne avant J7c, J7b pose `Outgoing.gesture` ici avec
      ces valeurs ; le second fusionné de J7b et J7c retire tout autre porteur. Valeurs (spec §5.9, « envoi tapé ») :
      - vrai : requête 129, première invite de `ChatCreate`, `QUEUE_OP_SEND`, et `flush_after_turn` d'une ligne
        fusionnée dont aucune ligne n'est `composed` (tâche 5) ;
      - faux : tout texte composé par Nyris (restauration, reprise, « Continue. », surveillance de PR, « Envoyer à… »,
        bifurcation) et « Implement the plan. » après « Approuver le plan » (un clic n'est pas un texte tapé).
  - **`options.rs`** (démon) : `pub(crate) async fn apply(peer: &Peer, chat: &mut ChatRow, o: &v1::ChatSetOptions,
    launched_full: bool) -> Result<Applied, v1::Error>`, avec `pub(crate) struct Applied { pub relaunch_on_next_send:
    bool }`.
    - `model` → `set_model { model }` ;
    - `effort` → `apply_flag_settings { settings: { effortLevel } }` ;
    - `permission` :
      - `Default` → `set_permission_mode { mode: "default" }` (valeur du type `PermissionMode` du SDK ; contrôle en
        direct, pas le drapeau de lancement). **À vérifier** : `claude --help` 2.1.357 liste `manual` et pas
        `default` pour le drapeau ; la valeur est figée sur fixture et le `README` ajoute « capturer le retour à
        Défaut en direct, `default` ou `manual` » ;
      - `AcceptEdits` → `"acceptEdits"` ;
      - `Full` → `"bypassPermissions"` si le processus a été lancé avec le drapeau ; sinon `Chat.pending_permission` =
        `PERMISSION_FULL_ACCESS`, bandeau « Accès complet au prochain message », et `relaunch_on_next_send`.
    - Rangés dans `chats.{model, effort, permission_level}`.
  - **`Chats::set_options`** (bras 135) : pendant un tour, le niveau `Full` en attente ne relance qu'au prochain envoi
    tapé **une fois l'agent au repos** (`wait_dead` de J7a).
    - **Amendement (pré-vol J7, C3)** : `ChatCmd` gagne `SetOptions { o: v1::ChatSetOptions, reply:
      oneshot::Sender<Result<Applied, v1::Error>> }`. `Chats::set_options` écrit la ligne, puis envoie la variante à
      l'adaptateur vivant et attend la réponse ; sans processus vivant, il n'écrit que la ligne. L'adaptateur Claude
      appelle `options::apply(&peer, …)`. L'adaptateur Codex (branchement W3) répond `Ok(Applied::default())` :
      J7c applique les options au `turn/start` suivant. J7e traite la variante dans `chat/acp/mod.rs`. Pourquoi : le
      `Peer` appartient à la tâche de l'adaptateur, pas à `Chats`.
  - **Bandeau « Accès complet non rejoué »** : une relance automatique d'un chat au niveau `full` met
    `pending_permission` = `PERMISSION_FULL_ACCESS`.
  - **Capacités Claude** : `permission_levels`, `set_model`, `set_effort_live` vraies.
  - **`options.rs`** (app) : pastilles de l'en-tête.
    - « Modèle » : liste du catalogue, champ libre accepté.
    - « Effort » : masqué si l'agent n'a pas d'effort.
    - « Permission » : « Défaut », « Modifications acceptées », « Accès complet » ; ce dernier montre « L'agent pourra
      tout faire sans demander. ».
    - Chaque pastille est masquée sans sa capacité.
  - **`launch_dialog.rs`** : le champ « Permission » revient en surface Chat (J7a le masquait) ; « Accès complet » à la
    création lance avec le drapeau (création = geste de l'utilisateur).
- [ ] **Step 1 : tests rouges** :
  - `launch.rs` : `argv_levels` (trois niveaux × `full_access`, vecteurs exacts ; aucun `--permission-mode default`).
  - `options.rs` (démon) :
    - `set_model_live` ;
    - `effort_live_payload` (JSON exact de `apply_flag_settings`) ;
    - `full_without_flag_is_pending`.
  - `tests/chat.rs` :
    - `full_access_waits_for_idle` (Review Focus 3) ;
    - `automatic_relaunch_never_full` (chat `full`, processus tué, relance par `restore` puis message composé → pas de
      drapeau, bandeau ; envoi tapé suivant → drapeau) ;
    - `effort_changes_without_relaunch` (un seul `argv-1.txt`, aucun `argv-2.txt`).
  - `options.rs` (app) : `pills_hidden_without_capability` ; `full_access_warns`.
  - `launch_dialog.rs` : `chat_full_access_at_create`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : niveaux, modèle et effort en direct ».

### Task 4 : mode Plan, carte `ExitPlanMode`, étapes du plan

**Files :**
- Modify : `crates/nyris-daemon/src/chat/claude/{cards.rs,options.rs,convert.rs}`, `crates/nyris-app/src/chat/{cards.rs,
  options.rs,rows.rs}`.
- Create : `crates/nyris-daemon/tests/fixtures/chat/claude/{turn-exit-plan.jsonl,turn-todo-write.jsonl}`.
- Test : `#[cfg(test)]` de ces fichiers ; `tests/chat.rs`.

**Interfaces :**
- Consumes : tâches 1 et 3.
- Produces :
  - **`options.rs`** (démon) : `plan_mode` → `set_permission_mode { mode: "plan" }`. En sortie, retour au niveau
    d'avant (Défaut : la valeur vérifiée en tâche 3) ; `chats.plan_mode`, `Chat.plan_mode`, capacité `plan_mode`.
  - **`claude/cards.rs`** : `can_use_tool` dont `tool_name` vaut `ExitPlanMode` → `PlanApproval { markdown: input.plan,
    continue_as: <niveau d'avant le plan> }`.
    - `ApprovePlan { continue_as }` → `allow`, puis `set_permission_mode` du niveau (`Full` suit la règle de la tâche 3).
    - `KeepPlanning { message }` → `deny` avec le message ; le mode Plan reste actif.
  - **`convert.rs`** : un `tool_use` `TodoWrite` → `PlanSteps` (`todos[].{content, status}`), un seul élément `plan:<tour>`
    remplacé à chaque appel.
  - **App** :
    - carte de plan : Markdown, « Approuver et continuer en <niveau> » avec le choix du niveau, et « Continuer à
      planifier » qui ouvre un champ ;
    - rangée des étapes : ✓ fait, ◐ en cours, ○ à faire, avec le texte ;
    - pastille « Plan » de l'en-tête (bascule).
- [ ] **Step 1 : tests rouges** :
  - `claude/cards.rs` : `plan_card_from_exit_plan_mode` ; `approve_sets_mode` (requêtes `allow` puis
    `set_permission_mode acceptEdits`) ; `keep_planning_denies`.
  - `convert.rs` : `todo_write_to_steps`.
  - App : `plan_card_buttons_exact` ; `plan_toggle_hidden_without_capability`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : mode Plan et approbation du plan ».

### Task 5 : pilotage et file — `ChatSend STEER/QUEUE`, `ChatQueueEdit`, envoi groupé, confirmation

**Files :**
- Create : `crates/nyris-daemon/src/chat/queue.rs`, `crates/nyris-app/src/chat/queue.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,chat/claude/mod.rs,db/chats.rs}` ;
  - app : `crates/nyris-app/src/chat/{composer.rs,view.rs}`, `crates/nyris-app/src/keymap/defaults.rs`.
- Test : `#[cfg(test)]` de `queue.rs` (les deux), `composer.rs`, `db/chats.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J7a `queue_put`, `queue_remove`, `queue_unconfirmed`, le rejeu (`Replayed`), `ChatSend.mode`.
- Produces :
  - **`db/chats.rs`** :
    - `Db::queue_pending(&self, chat_id) -> rusqlite::Result<Vec<QueueRow>>` (ordre de `position`) ;
    - `Db::queue_edit(&self, message_id, text: Option<&str>, position: Option<f64>) -> rusqlite::Result<bool>` (faux si
      la ligne n'est plus `pending`) ;
    - `Db::queue_merge(&self, ids: &[String]) -> rusqlite::Result<QueueRow>` : dans une transaction, le texte des
      lignes est joint par `"\n\n"` dans la première, qui passe `sent_unconfirmed` ; les autres sont effacées.
      - **Amendement (pré-vol J7, C1)** : seules les lignes `composed` = 0 **consécutives** depuis la tête de la file
        sont fusionnées. Une ligne `composed` = 1 part seule, avec son `pasted` et `composed: true`, à sa propre fin
        de tour ; elle n'est jamais jointe à une ligne tapée. Test `queue_merge_never_mixes_composed`.
  - **`chat/queue.rs`** :
    - `pub(crate) fn batch_text(rows: &[QueueRow]) -> String` ;
    - `Chats::queue_edit(&self, e: v1::ChatQueueEdit) -> Result<(), v1::Error>` (bras 137) : `EDIT`, `REMOVE`, `MOVE`
      sur une ligne `pending` ; une ligne déjà partie → `queue_entry_sent` (nouveau code) ; `SEND` envoie la file
      groupée tout de suite quand l'agent est au repos.
    - `Chat.queue` est tenu à jour et `ChatsChanged` publié.
  - **Envoi** :
    - `STEER` pendant un tour → ligne `kind steer`, `sent_unconfirmed`, envoyée tout de suite sans `priority`,
      `UserItem.steered` ;
    - `QUEUE` → ligne `kind queue`, `pending` ;
    - `NOW` pendant un tour → `chat_busy` (J7a), sauf sans capacité `steer` : il devient `QUEUE` ;
    - à la fin du tour (`result`), `queue_merge` des lignes `pending`, puis un seul message (`uuid` = celui de la
      première, `UserItem.batched` = nombre d'entrées) ; ce n'est pas un texte composé par Nyris ;
    - au démarrage, les lignes `pending` restent dans la file, montrées avec « Envoyer » (rien ne part seul).
    - un tour fini par interruption n'envoie pas la file : elle reste avec « Envoyer » (l'utilisateur vient d'arrêter
      l'agent).
    - **Amendement (plan J7c)** : la règle de fin de tour ci-dessus vit dans une seule fonction neutre,
      `pub(crate) async fn queue::flush_after_turn(chats: &Chats, chat_id: &str, interrupted: bool)` :
      - `interrupted` → rien ne part ;
      - sinon `queue_pending`, `queue_merge`, puis un seul `ChatCmd::Send` vers le chat vivant ;
      - **Amendement (pré-vol J7, C1, C2)** : l'`Outgoing` envoyé porte `gesture = !composed`, `composed` et `pasted`
        de la ligne envoyée (une ligne fusionnée n'est jamais composée) ;
      - aucun code propre à Claude : l'adaptateur Claude l'appelle à `result`, l'adaptateur Codex de J7c à
        `turn/completed` (`end_turn`, branchement W2 de J7c).
  - **Capacités Claude** : `steer`, `queue` vraies.
  - **App `queue.rs`** : liste au-dessus du champ ; chaque entrée est focalisable, éditable (Entrée valide), avec
    Suppr pour retirer, ⌥↑ / ⌥↓ (`alt-up`, `alt-down`) pour réordonner, et « Envoyer » au repos. Un `queue_entry_sent`
    remet le texte modifié dans le champ.
  - **`composer.rs`** :
    - pendant un tour, ↩ → `STEER` (si `steer`, sinon `QUEUE`) et Tab → `QUEUE` ;
    - l'indication « Échap pour interrompre » devient « ↩ piloter · Tab mettre en file · Échap interrompre » ;
    - l'envoi ramène en bas.
  - **`keymap/defaults.rs`** : `tab` → `ChatQueue` (contexte `ChatComposer`), `alt-up` / `alt-down` (contexte
    `ChatQueue`) ; aucun chord.
- [ ] **Step 1 : tests rouges** :
  - `db/chats.rs` : `queue_merge_atomic` ; `queue_edit_only_pending`.
  - `queue.rs` (démon) : `batch_text_joins`.
  - `tests/chat.rs` :
    - `steer_sent_during_turn` (`in.jsonl` porte le second `user` avant le `result` ; ligne effacée au rejeu) ;
    - `queue_batched_at_turn_end` (trois entrées → un seul `user`, texte joint, `batched` = 3) ;
    - `edit_after_send_refused` (Review Focus 4) ;
    - `pending_queue_survives_restart` (rien n'est envoyé au démarrage ; `SEND` l'envoie).
    - `interrupted_turn_keeps_queue`.
    - **Amendement (plan J7c)** : `flush_after_turn_is_neutral` (appelée directement sur un chat dont la file a deux
      lignes `pending` : un seul envoi, `batched` = 2 ; avec `interrupted` vrai : aucun envoi, lignes gardées).
  - App :
    - `enter_steers_tab_queues_during_turn` ;
    - `queue_reorder_keyboard` ;
    - `queue_entry_sent_restores_text`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : pilotage et file groupée ».

### Task 6 : agents secondaires imbriqués

**Files :**
- Modify : `crates/nyris-daemon/src/chat/claude/convert.rs`, `crates/nyris-app/src/chat/{model.rs,rows.rs,view.rs}`.
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : J7a `ChatItem.parent` (`parent_tool_use_id`), `turn-subagent.jsonl`.
- Produces :
  - **`convert.rs`** : un `tool_use` `Task` → `ToolItem` de `summary` = `description` ; il reste `RUNNING` jusqu'à son
    `tool_result`, qui porte la durée.
  - **App `model.rs`** : `pub(crate) fn visible_rows(items: &[v1::ChatItem], expanded: &HashSet<String>) -> Vec<usize>`.
    Un élément dont un ancêtre `Task` n'est pas déplié est caché ; l'imbrication est récursive.
  - **App `rows.rs`** : en-tête du bloc « Agent : <description> · 12 s · 8 éléments », replié par défaut ; décalage de
    16 px par niveau.
  - **App `view.rs`** : déplier ou replier appelle `MessageScrollerState::splice` sur les rangées visibles.
- [ ] **Step 1 : tests rouges** : `convert.rs` `task_tool_title_and_duration` ; `model.rs` `visible_rows_nested`
  (deux niveaux) ; `rows.rs` `subagent_header_exact` ; `view.rs` `expand_splices_rows`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : agents secondaires imbriqués ».

### Task 7 : bifurcation (`ChatFork`), « Revenir à un message », double Échap

**Files :**
- Create : `crates/nyris-daemon/src/chat/claude/fork.rs`, `crates/nyris-app/src/chat/fork.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,chat/claude/{convert.rs,launch.rs}}` ;
  - app : `crates/nyris-app/src/chat/{composer.rs,view.rs,rows.rs}`.
- Test : `#[cfg(test)]` de `fork.rs` (les deux), `launch.rs`, `composer.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J7a `Chats::create`, `ClaudeLaunch`, `transcript::load`.
- Produces :
  - **`convert.rs`** : chaque élément issu d'un message `assistant` ou `user` reçoit `provider_uuid` = son `uuid`.
  - **`launch.rs`** : `Session` gagne `Fork { from: &str, new_id: &str, at: Option<&str> }` → `--resume <from>
    --fork-session --session-id <new_id>` plus `--resume-session-at <at>`.
  - **`fork.rs`** (démon) : `Chats::fork(&self, f: v1::ChatFork) -> Result<v1::Chat, v1::Error>` (bras 136).
    - Il crée un chat neuf : même espace, agent, modèle, effort ; niveau Défaut (une bifurcation n'est pas un envoi
      tapé) ; nouvelle session v4 ; ligne `agent_sessions`.
    - Sans `at_index` : toute la conversation.
    - Avec `at_index` et sans `rewind` : `at` = `provider_uuid` de l'élément.
    - `rewind` : `at` = `provider_uuid` de l'élément qui précède le message de l'utilisateur, et le texte de ce message
      va dans le brouillon du nouveau chat (`draft_append`).
    - Un `provider_uuid` vide → `invalid_argument` « Ce message n'est pas encore enregistré ».
    - Le modèle du nouveau chat part des éléments `[0, at]` du chat source (mémoire, sinon transcription).
    - Capacités Claude : `fork`, `fork_at_message`.
  - **App `fork.rs`** :
    - menu de l'en-tête « Bifurquer » ;
    - menu contextuel d'un message « Copier » et « Bifurquer depuis ici » ;
    - `pub(crate) fn open_rewind_picker(chat, window, cx)` : liste des messages de l'utilisateur, du plus récent au plus
      ancien ; Entrée → `ChatFork { rewind: true }` ;
    - le nouveau chat s'ouvre dans un onglet (`open_chat`).
  - **`composer.rs`** : `pub(crate) const DOUBLE_ESCAPE: Duration = 500 ms;`. Un second Échap dans ce délai, champ vide,
    agent au repos et `fork_at_message` → `open_rewind_picker`. Pendant un tour, chaque Échap interrompt tout de suite.
    **Aucune liaison `escape escape`.**
- [ ] **Step 1 : tests rouges** :
  - `launch.rs` : `argv_fork_variants` (trois vecteurs exacts).
  - `fork.rs` (démon) : `rewind_puts_text_in_draft` ; `fork_unknown_uuid_refused` (Review Focus 5) ;
    `fork_never_full_access`.
  - `tests/chat.rs` : `fork_at_message_end_to_end` (`argv-2.txt` porte `--fork-session` et
    `--resume-session-at`).
  - App : `double_escape_opens_picker` (`advance_clock` 300 ms) ; `slow_second_escape_does_nothing` (600 ms) ;
    `escape_during_turn_interrupts_immediately` ; `no_escape_chord_bound`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : bifurcation et retour à un message ».

### Task 8 : résumé de tour, puces de fichiers, cartes de PR ouvertes

**Files :**
- Create : `crates/nyris-daemon/src/chat/summary.rs`, `crates/nyris-app/src/chat/summary.rs`.
- Modify : `crates/nyris-daemon/src/chat/{mod.rs,claude/mod.rs}`, `crates/nyris-app/src/chat/{rows.rs,view.rs}`.
- Test : `#[cfg(test)]` de `summary.rs` (les deux) ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J5d `detect::parse_remote` et le forge du projet (hôte, chemin), `Workspace.review`, la méthode du client
  de `ReviewGet` ; J5b `open_diff(DiffSpec)`.
- Produces :
  - **`summary.rs`** (démon) :
    - `pub(crate) fn turn_summary(items: &[v1::ChatItem], cwd: &Path) -> Option<v1::TurnSummary>` :
      - les `ToolItem` `OK` du tour qui portent un `edit` : `Edit` → `added` = lignes de `new_text`, `removed` = lignes
        de `old_text` ; `Write` → `added` = lignes, et `removed` = 0 ;
      - chemins relatifs, fusionnés par fichier ;
      - `None` sans fichier.

      **Comptes approchés** : le vrai diff est celui de J5, ouvert d'un clic.
    - `pub(crate) fn pr_links(text: &str, host: &str, path: &str) -> Vec<(u64, String)>` : `https://<host>/<path>/pull/<n>`
      et `https://<host>/<path>/-/merge_requests/<n>`, dédoublonnés.
    - À la fin du tour, `TurnSummary` est mis, et un `PrCard` par PR nouvelle du chat, cherché dans le texte d'agent et
      les sorties d'outil du tour.
  - **App `summary.rs`** :
    - ligne « 3 fichiers · +42 −7 », une puce par fichier (« nom +a −r ») ;
    - clic → `open_diff(DiffSpec { source: unstaged, path: Some(fichier) })` ; « Tout voir » → `path: None` (diff
      combiné) ;
    - carte de PR : titre, état et vérifications, par `Workspace.review` si c'est la PR de l'espace, sinon par
      `ReviewGet`, avec « Ouvrir la page ». « Surveiller cette PR » arrive avec J7f.
- [ ] **Step 1 : tests rouges** :
  - `summary.rs` (démon) : `summary_counts_and_merges` ; `no_summary_without_edits` ; `pr_links_github_gitlab`
    (autre dépôt ignoré, doublon retiré).
  - `tests/chat.rs` : `turn_summary_after_edit_turn`.
  - App : `summary_line_exact` ; `chip_opens_diff` ; `see_all_opens_combined` ; `pr_card_from_review`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : résumé de tour, puces et cartes de PR ».

### Task 9 : suggestion d'invite

**Files :**
- Modify : `crates/nyris-daemon/src/chat/claude/{launch.rs,convert.rs,mod.rs}`, `crates/nyris-app/src/chat/composer.rs`.
- Create : `crates/nyris-daemon/tests/fixtures/chat/claude/prompt-suggestion.jsonl`.
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : le champ choisi en J7a (en-tête de `composer.rs` : `InlineCompletion` d'`EditorState`, ou calque sur
  `TextareaState`).
- Produces :
  - `argv` gagne `--prompt-suggestions`.
  - `convert.rs` : `prompt_suggestion` → `Out::Suggestion(String)` → `Chat.suggestion`. Elle est effacée à l'envoi et
    au début d'un tour.
  - Capacité `suggestions`.
  - **`composer.rs`** : texte fantôme atténué dans un champ vide ; Tab l'accepte (champ vide, et aucune liste de
    mentions ouverte) ; une frappe le cache.
- [ ] **Step 1 : tests rouges** : `convert.rs` `prompt_suggestion_read` ; `launch.rs` `argv_has_prompt_suggestions` ;
  `composer.rs` `tab_accepts_suggestion_on_empty_field`, `typing_hides_suggestion`, `tab_during_turn_with_text_queues`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : suggestion d'invite ».

### Task 10 : mode zen, avis et objectifs, annonces au lecteur d'écran

**Files :**
- Create : `crates/nyris-app/src/chat/announce.rs`, `crates/nyris-daemon/tests/fixtures/chat/claude/goal-system.jsonl`.
- Modify :
  - démon : `crates/nyris-daemon/src/chat/{mod.rs,claude/{options.rs,convert.rs}}` ;
  - app : `crates/nyris-app/src/{chat/{view.rs,model.rs},commands.rs,shell.rs}`.
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Produces :
  - **Mode zen** : `ChatSetOptions.zen` → `chats.zen`, `Chat.zen`. `visible_rows` (tâche 6) cache alors les outils et
    la réflexion, et garde messages, cartes, erreurs et résumés. Bouton de l'en-tête et commande `ToggleChatZen`
    « Mode zen » (palette, sans raccourci).
  - **Objectifs** (spec §5.5, Orca `claude-goal-journaling.ts`) : les messages `system` d'objectif et d'avancement (forme
    figée sur fixture) → `NoticeItem`, et `Chat.goal` = dernier objectif, montré sous le titre de l'en-tête.
  - **`announce.rs`** :
    - `pub(crate) struct Announcer` ;
    - `item_done(&mut self, item: &v1::ChatItem) -> Option<String>` : un texte d'agent annoncé une seule fois, quand
      `done` ;
    - `turn_end_background(&mut self, chat_id, now) -> Option<String>` : « Claude a fini dans <titre> », au plus une
      fois par chat et par minute, seulement si la feuille n'est pas montrée.

    Les deux sortent par un `LiveRegion`.
- [ ] **Step 1 : tests rouges** :
  - `zen_hides_tools_and_reasoning` ;
  - `goal_system_message_to_notice` (fixture) ;
  - `announce_once_when_done` ;
  - `background_turn_end_once_per_minute` (`advance_clock`) ;
  - `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : mode zen, objectifs, annonces ».

### Task 11 : attribution depuis le flux

**Files :**
- Create : `crates/nyris-daemon/src/chat/attribution.rs`.
- Modify : `crates/nyris-runtime/src/agents/hash.rs` (J6e), `crates/nyris-cli/src/hook.rs`,
  `crates/nyris-daemon/src/chat/claude/mod.rs`.
- Test : `#[cfg(test)]` de `hash.rs`, `attribution.rs` ; `tests/chat.rs`.

**Interfaces :**
- Consumes : J6e `line_hash` ; J6a `Db::agent_lines_add` ; la règle de chemins sûrs de J6e (chemin sous la racine de
  l'espace).
- Produces :
  - **`hash.rs`** : `pub fn tool_line_hashes(tool: &str, input: &Value) -> Vec<(String, Vec<u64>)>`, déplacée depuis
    `line_hashes` du hook (J6a), sans changement de règle ; `hook.rs` l'appelle.
  - **`attribution.rs`** : `pub(crate) fn record(db: &Db, workspace: &str, root: &Path, tool: &str, input: &Value, at:
    i64)`, appelée au `tool_result` réussi d'un `Write`, `Edit` ou `MultiEdit`. Agent `claude` ; un chemin hors de la
    racine est ignoré. Aucun hook n'est nécessaire.
- [ ] **Step 1 : tests rouges** :
  - `hash.rs` : `tool_line_hashes_same_as_hook` (cas de J6a repris) ;
  - `attribution.rs` : `records_relative_paths` ; `outside_root_ignored` ; `failed_tool_not_recorded` ;
  - `tests/chat.rs` : `chat_edit_attributed` (après un tour `Edit`, `AttributionGet` de J6e marque les lignes).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : attribution des lignes écrites par Claude ».

### Task 12 : bout en bout ; branchement de Codex si J7c est fusionné ; notices ; `features.md`

**Files :**
- Modify : `crates/nyris-daemon/tests/chat.rs`, `crates/nyris-app/src/chat/view.rs`, `THIRD_PARTY_NOTICES.md`,
  `docs/features.md`.
- Si J7c est fusionné : son adaptateur Codex (`crates/nyris-daemon/src/chat/codex/*`), à relire avant d'y toucher.
- Test : ceux de la tâche.

**Interfaces :**
- Consumes : tout J7b ; si J7c est fusionné, son adaptateur et ses refus « Cartes de permission : J7b ».
- Produces : le branchement de Codex (Step 2) ; aucun autre code nouveau.
- [ ] **Step 1 : `chat_full_claude_app`** (démon réel, app sans tête, faux Claude) :
  - carte de permission accordée pour la session ;
  - question répondue ;
  - plan approuvé en « Modifications acceptées » ;
  - ↩ pendant un tour (pilotage), puis Tab ×2 (file groupée) ;
  - bifurcation depuis un message ;
  - résumé de tour cliqué → diff ouvert ;
  - mode zen.
- [ ] **Step 2 : branchement de Codex** (seulement si J7c est fusionné avant J7b ; sinon J7c le fait et cette étape est
  sans objet, notée telle dans le rapport).

  **Amendement (plan J7c)** :
  - **Détection**, comme J7c détecte J7b : juste avant de fusionner J7b, fusionner `j3-projets` dans la branche, puis
    `grep -q "string patch = 30" proto/nyris/v1/chat.proto` (le seul champ de J7c, `EditItem.patch`) :
    - absent → étape sans objet ; J7c fera W1–W7 (sa tâche 10, Step 2) ;
    - présent → faire **W1 à W7** de la table « Couture avec J7b » du plan J7c
      (`docs/superpowers/plans/2026-12-24-j7c-codex-chat.md`), avec le détail de sa tâche 10, Step 2, et ses tests :
      - W1 : cartes et questions (détail ci-dessous) ;
      - W2 : capacité `queue`, `end_turn` → `queue::flush_after_turn` (tâche 5) ;
      - W3 : options et mode Plan (`collaborationMode`, `PlanApproval`) ;
      - W4 : `PlanSteps` et `TurnSummary` à la place du `ToolItem` « Plan » et de l'avis ;
      - W5 : `Chat.suggestion` et `Chat.goal` ;
      - W6 : `ChatFork` → `thread/fork { lastTurnId }`, jamais l'accès complet ;
      - W7 : la ligne `STEER` de J7c dans `Chats::send` cède à la règle de la tâche 5, `UserItem.steered`.
  - Les réponses JSON exactes sont celles de la table de la Couture de J7c. Après l'étape,
    `grep -rn "Cartes de permission : J7b" crates/nyris-daemon/src/chat/codex` est vide.

  W1 en détail : dans l'adaptateur Codex, les refus sont remplacés par `cards::open` :
  - `item/commandExecution/requestApproval` et l'approbation des modifications de fichiers → `PermissionCard`
    (`always_label` « Oui, et ne plus demander pour cette session » si le schéma offre `acceptForSession`) ;
  - `item/permissions/requestApproval` → `PermissionCard` ;
  - `item/tool/requestUserInput` → `QuestionCard` ;
  - `ChatCmd::Respond` : `Allow` → `accept`, `AllowAlways` → `acceptForSession`, `Deny` → `decline` (le message part en
    `turn/steer` s'il n'est pas vide), `Cancel` → `cancel`, `Questions` → réponse au format du schéma.

  Tests : `codex_approval_card_round_trip`, `codex_interrupt_cancels_cards` (faux serveur d'app de J7c) ;
  **Amendement (plan J7c)** : plus ceux de la tâche 10, Step 2 de J7c (`codex_question_card_answers`,
  `codex_card_resolved_by_server_expires`, `codex_plan_mode_sends_collaboration_mode`, `codex_fork_at_turn`).
- [ ] **Step 3 : `THIRD_PARTY_NOTICES.md`** : Orca (cartes, file groupée, options en direct, `resume-session-at`,
  journal d'objectifs) ; SDK Python et doc de Claude Agent (formes de `CanUseTool`, `PermissionUpdate`,
  `AskUserQuestion`, `ExitPlanMode`).
- [ ] **Step 4 : `docs/features.md`** :
  - cochées « J7b » : l. 369, 372, 373, 377, 413 ;
  - annotées :
    - l. 267 « sous-agents et journal d'objectifs J7b » ;
    - l. 370 « Claude J7b ; Codex J7c ; ACP J7e » ;
    - l. 371 « Claude J7b ; Codex J7c (cartes au second fusionné) ; ACP J7e » ;
    - l. 405 « Claude J7b ; Codex J7c » ;
    - l. 414 « annonces J7b ; titre J6c ».
- [ ] **Step 5 :** portes complètes, CI verte ; commit « J7b : bout en bout, notices, features.md ».

## Merge notes

J7b part de `j3-projets` après J7a. Chaque implémenteur relit le fichier avant d'y toucher.

- **`chat.proto`** : J7b n'écrit que ses sections « J7b » (fin de fichier, et fin de `Chat`, `ChatItem`, `UserItem`).
  J7c écrit les siennes (bloc 30–34) ; le second fusionné garde les deux.
- **`daemon.proto`** : bras 134–137 seulement. J7c n'en ajoute aucun.
- **`server.rs`**, **`chat/mod.rs`** : J7c y ajoute le choix de son adaptateur (`adapter(CodexAppServer)`) et peut-être
  des codes d'erreur ; J7b ajoute des bras, `respond`, `set_options`, `fork`, `queue_edit`, et la variante
  `ChatCmd::Respond`. Le second fusionné additionne. Un `match` sur `ChatCmd` dans l'adaptateur de J7c gagne son bras
  `Respond` au branchement (tâche 12 ou J7c).
- **`chat/state.rs`** : `open_card` passé par `cards::open`. J7c ne le touche pas avant le branchement.
- **App** : `composer.rs` (J7a, puis J7d plus tard), `keymap/defaults.rs` (lignes `SPEC` additionnées), `commands.rs`.

## Reports : où ils vont

| Report | Où |
|---|---|
| « Surveiller cette PR » sur les cartes de PR, table `pr_watches` | J7f |
| Cartes et questionnaire pour Codex | J7c, ou la tâche 12 Step 2 si J7b fusionne en second |
| Tab pour compléter une mention ; Échap qui ferme la liste flottante | J7d |
| Cartes et options pour les agents ACP | J7e |
| Valeur `default` ou `manual` du retour à Défaut en direct | vérification manuelle du `README` des fixtures |

## Décisions du planificateur

1. **Tâches complètes (démon puis app) dans l'ordre 1 → 12, un seul agent lourd** — pourquoi : la spec donne « démon
   (1–7, 11) puis app », mais chaque morceau d'app dépend de la carte ou du composer ; le relire par tâche garde chaque
   livraison testable. J7c tourne à côté, comme prévu.
2. **Cartes neutres en tâche 1 (`Answer`, `CardBody`, `ChatCmd::Respond`), le branchement de Codex au second fusionné ;
   pour J7b, l'étape 2 de la tâche 12** — pourquoi : décision 26 de la spec ; l'interface ne cite aucun protocole et
   J7c peut s'y brancher sans attendre.
3. **`always_label` porté par la carte ; vide = choix 2 masqué** — pourquoi : l'app n'a pas à connaître les
   destinations de Claude ni `acceptForSession` de Codex. `projectSettings` et `userSettings` reçoivent leurs propres
   libellés, puisque la règle y est écrite ailleurs que dans le dépôt local.
4. **File fusionnée en une seule ligne (`queue_merge`, transaction) avant l'envoi** — pourquoi : l'identifiant du
   message groupé est celui de la première entrée ; un arrêt entre l'envoi et le rejeu retrouve tout le texte, ni
   perdu ni envoyé deux fois.
5. **`queue_entry_sent` (nouveau code) et entrées `pending` jamais envoyées seules au démarrage** (bouton « Envoyer »)
   — pourquoi : règle « jamais renvoyé seul » de J7a ; un envoi automatique relancerait un processus sans geste.
6. **`ChatFork.rewind`** : on reprend avant le message de l'utilisateur, et son texte va dans le brouillon du nouveau
   chat — pourquoi : c'est le sens de « Revenir à un message » (le retouche avant de renvoyer). Bifurquer depuis un
   message d'agent garde ce message.
7. **Une bifurcation part au niveau Défaut** — pourquoi : ce n'est pas un envoi tapé (règle des relances).
8. **Comptes du résumé de tour approchés** (lignes de `new_string` et `old_string`) — pourquoi : le démon n'a pas de
   crate de diff ; le diff exact est celui de J5, à un clic.
9. **`tool_line_hashes` déplacée du hook vers `nyris-runtime`** — pourquoi : une seule règle d'empreinte pour le hook
   et le flux.
10. **« Surveiller cette PR » absent des cartes de PR en J7b** — pourquoi : la surveillance est en J7f ; un bouton sans
    effet serait un contrôle qui échoue.
11. **`full_access` dépend de l'origine du lancement** (requête 129, `QUEUE_OP_SEND`, création), jamais de
    `Outgoing.composed` — pourquoi : un drapeau du protocole mal lu inverserait la règle de sûreté ; le clic
    « Envoyer » sur la file est un geste de l'utilisateur dans ce chat.
12. **Un tour interrompu n'envoie pas la file** — pourquoi : l'utilisateur vient d'arrêter l'agent ; relancer la file
    contredirait son geste.

## Relecture du plan

- **Couverture de la spec** : les 12 lignes de §7 J7b ont chacune une tâche ; les règles des cartes (§5.9), de la
  file (§5.10), de la bifurcation (§5.11) et des annonces (§5.23) sont dans les Global Constraints et les tests.
- **Numéros** : `Request` 134–137 ; champs 20–26 de `ChatItem`, 20–25 de `Chat`, 20–21 de `UserItem` ; les messages
  et enums de J7b sont numérotés depuis 1, avec des valeurs préfixées.
- **Types** : `Answer` et `CardBody` (tâche 1) sont repris tels quels par les tâches 2, 4 et 12 ; `Level` (tâche 3)
  par les tâches 4 et 7 ; `visible_rows` (tâche 6) par la tâche 10 ; `tool_line_hashes` remplace `line_hashes` dans
  `hook.rs`.
- **Review Focus** : chacun des cinq cas a son test dans la tâche qui le possède.
- **Proportion** : 12 tâches comme la spec.

