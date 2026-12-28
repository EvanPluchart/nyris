# J13f — Connecteurs : moteur des conversations, Telegram, GitHub, Linear : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** sixième plan de J13 (J13a → (J13b ∥ J13c) → J13d → (J13e ∥ **J13f**) → (J13g ∥ J13h) → (J13i ∥
J13j)), 12 tâches. Part de `j3-projets` **après la fusion de J13d**. Voies : 1–6 en série ; puis Telegram (7–8) ∥
forges (9–10) ; puis 11–12. Plans amont lus : J5d (`forge/exec.rs`, `Pacer`, `Budget`), J7a (chats, reprise), J10a
(en-tête d'expéditeur), J10e (`Auth`, `Call`, sources Linear, `comment add`), J12h (`net/curl.rs` : `CurlCall`,
`TokenRef`, `run` ; `net::fetch`), J13a, J13b, J13c (`secret_file`, `secret_env_names`, `self_writes`, scrutation des
commentaires GitHub, `linear.rs`), J13d (`ConnectorInfo`, carte d'accès générique, `bot_digest`, `preamble::Place`).

**Goal :** un bot accordé répond dans Telegram, sur une issue ou une PR GitHub et sur une issue Linear, seulement à
son propriétaire ou à qui l'humain a ajouté ; chaque entrée est encadrée, chaque sortie passe le filtre de secrets et
le débit ; le jeton reste dans un fichier `0600` que seul `curl` lit.

**Architecture :**
- **Protocole** : `proto/nyris/v1/connectors.proto` (neuf, créé ici : 1–29) ; `ConnectorInfo` et `NeedsYouCard`
  gagnent 70–79 ; `Chat.conversation_id = 370` (`chat.proto`) ; capacité `connectors.v1` (`CAP_CONNECTORS`).
- **Runtime** : `nyris_runtime::connectors::{command (pur : `/nyris <poignée>`, `bot:<poignée>`), split (pur : découpe
  aux limites), pair (pur : codes, essais)}`.
- **Démon** : module neuf `crates/nyris-daemon/src/connectors/` (`mod.rs`, `tokens.rs`, `access.rs`, `identity.rs`,
  `engine.rs`, `output.rs`, `telegram/{mod.rs,api.rs,poll.rs,pair.rs,groups.rs,files.rs}`, `github.rs`, `linear.rs`,
  `avatars.rs`) ; touche `net/curl.rs` (J12h), `secret_file.rs`, `triggers/{github.rs,linear.rs,self_writes.rs,
  mod.rs}` (J13c), `automations/{filter.rs,outbound.rs,needs_you.rs}` (J13a), `bots/{digest.rs,preamble.rs,
  needs_you.rs}` (J13d), `process/env.rs` (J13c `secret_env_names`), `server.rs`.
- **Amendement (pré-vol J13, C13)** : chemins de J13a et J13c : `automations/filter.rs` → `outbound/filter.rs` ;
  `automations/outbound.rs` → `outbound/{mod.rs,holds.rs}` ; `process/env.rs` → `process.rs` (`secret_env_names`, J13c
  T9). Vaut pour les listes **Files** des tâches 2 et 6.
- **Amendement (pré-vol J13, C7)** : pas de `connectors.proto` ; les messages de J13f vont dans `bots.proto`, section
  `// J13f` (créée par J13a T1), avec la même numérotation (messages créés ici : 1–29) ; `nyris-protocol/build.rs` ne
  gagne aucun fichier. Partout où ce plan écrit `connectors.proto`, lire cette section.
- **Amendement (pré-vol J13, C12)** : `access_denied` : si J13e l'a déjà ajouté à `exit_for`, ne pas doubler la ligne.
- **CLI** : `crates/nyris-cli/src/telegram.rs`, guide `crates/nyris-cli/guides/nyris-cli/telegram.md`.
- **App** : `crates/nyris-app/src/bots/{connectors.rs,access.rs,security.rs}`, `crates/nyris-app/src/chat/mirror.rs`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `curl` ≥ 8.3 (règle de
J10e : `--variable`, `--expand-url`, fonction `trim`), `image` (J6 : avatars), `gh` (J5d). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` : §5.12 (aucune approbation par une
messagerie) ; §5.13 en entier ; §5.17 en entier ; §5.18 (jetons en fichier, valeurs des connecteurs, débits) ; §5.19 ;
§5.20 ; §5.23 (avatars des demandeurs) ; §5.24 ; §5.29 (un connecteur sur l'hôte de son bot) ; §5.30 (connecter,
ajouter, détacher) ; §5.31 ligne `telegram` ; §5.33 ligne J13f ; §6 (`telegram_flow`, `outbound_secret_hold`,
`connector_env_stripped`, `connector_approval_refused`, `token_file_rules`, `identity_spoofing` parts Telegram, GitHub,
Linear, `self_writes_ignored`, `memory_private_only`, commande `/nyris`, étiquette Linear, code `pair`) ; §7 « J13f » ;
§8 l. 743, 744, 747, 749, 750, 753, 754, 305, 696.

**Sources (MIT) :** Orca (`aa011193`) : `src/main/telegram/{telegram-claim-codes.ts,telegram-group-privacy.ts,
telegram-poller*.ts}`, `src/main/external-conversations/*` (tours, file, miroir), `src/main/connector-avatars/{cache,
protocol}.ts`, `src/main/bots/bot-tool-redaction.ts`, textes des fiches « Qui peut demander » et « Sécurité du bot ».
Aucun code GPL lu.

**Vérifié pour ce plan (2026-12-25)** :
- `curl --manual` (8.7.1) : `-w %{json}` rend « all available keys », dont `url_effective` (« The URL that was fetched
  last ») : avec `--expand-url`, l'URL porte le jeton. **Décision** : un appel dont l'URL porte le jeton (Telegram) prend
  un `-w` réduit (`\n%{http_code}`) ; aucun champ d'URL n'est jamais lu ni journalisé (test à faux `curl` qui renvoie
  `url_effective` avec le jeton). `--variable` connaît la fonction `trim` (`{{NOM:trim}}`) : un fichier de jeton
  collé finit souvent par un retour à la ligne.
- Documentation de l'API GraphQL de GitHub (Context7) : `IssueComment.editor` n'est que le **dernier** éditeur ;
  `userContentEdits` liste chaque modification avec son `editor`. **Décision** : la relecture exige que chaque
  `userContentEdits.nodes[].editor.databaseId` soit celui de l'auteur (éditeur nul ou plus de 100 modifications →
  refus) ; Nyris agit sur le corps relu.
- Documentation de l'API des bots de Telegram (Context7) : `getUpdates` et un webhook s'excluent ; mises à jour gardées
  24 h. Que les bots ne voient pas les messages des autres bots dans un groupe n'y est pas dit clairement :
  **décision** : toute mise à jour dont `from.is_bot` est vrai est ignorée, quelle que soit la règle du service.

**Écart avec la spec §7 :** aucun dans l'ordre (douze tâches). Précisions :
- **`TelegramPairCode` devient `ConnectorPairCode { connector }`** : Slack (J13g) appaire son propriétaire par le même
  code en message direct (§5.21) ; une requête sert les deux et économise le petit bloc de J13g. Portée
  `SCOPE_CONTROL_HUMAN_KIND` (la spec ne marque pas `pair` humain) : le code désigne le propriétaire, donc qui commande le
  bot ; un agent qui le lirait pourrait l'appairer à un compte qu'il tient.
- **Requêtes ajoutées au §5.33** : `ConversationGet` (miroir), `ConversationReply` (« Répondre dans … », humain),
  `ConversationResume` (« Reprendre »), `ConnectorDetachWebhook` (« Détacher », humain).
- **Jeton par descripteur** : sous Unix, Nyris ouvre le fichier (`O_NOFOLLOW`), le vérifie par `fstat` (règles de
  `secret_file::check`), et le passe à `curl` en descripteur 3 : `--variable NOM@/dev/fd/3`. Le fichier lu par `curl`
  est donc celui vérifié (pas de course entre contrôle et lecture). Windows : règle de l'en-tête de J13c (chemin
  vérifié puis passé tel quel).
- **Lieu privé** : un message direct dont l'expéditeur est le propriétaire (Telegram, Slack) ou la discussion avec
  soi-même (iMessage, J13g) ; un message direct d'une personne ajoutée n'est **pas** privé (pas de `MEMORY.md`) ;
  GitHub et Linear ne sont jamais privés.

## Numéros (bloc J13f de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 598…611 | 598 `connector_list`, 599 `connector_set`, 600 `connector_test`, 601 `connector_remove`, 602 `bot_access_add`, 603 `bot_access_remove`, 604 `connector_pair_code`, 605 `conversation_get`, 606 `conversation_reply`, 607 `conversation_resume`, 608 `connector_detach_webhook`, 609–611 réserve |
| `Response` | 282…287 | 282 `connectors`, 283 `connector_test_result`, 284 `conversation`, 285 `pair_code`, 286–287 réserve |
| `Event` | 115…117 | 115 `connectors_changed`, 116 `conversation_changed`, 117 réserve |
| Champs de messages J0–J12 | 370…379 | `Chat.conversation_id = 370` |
| Champs de messages de J13a–J13d | 70…79 | `ConnectorInfo.connector_id = 70`, `ConnectorInfo.state = 71`, `ConnectorInfo.last_contact_ms = 72` ; `NeedsYouCard.requester = 70`, `NeedsYouCard.requester_avatar_key = 71`, `NeedsYouCard.place = 72`, `NeedsYouCard.repeat_count = 73` |

Portées : `SCOPE_READ` 598, 605 ; `SCOPE_CONTROL` 600, 603, 607 ; `SCOPE_CONTROL_HUMAN_KIND` 604, 606 ;
`SCOPE_HUMAN_GESTURE` 599, 601, 602, 608. Codes d'erreur (J13a les attribue à J13f) : `access_denied`,
`connector_not_found`, `connector_env_missing`, `connector_auth_failed`, `connector_conflict`,
`connector_rate_limited` → 1 dans `exit_for`.

## Global Constraints

Toutes celles de J13a et de J13d (reprises par renvoi, mot pour mot), plus :
- « par défaut, seul le propriétaire » ; « ajouter quelqu'un est un geste humain » ; « une seule carte d'accès par
  lieu et par jour, qui compte les demandes suivantes » ; « aucune réponse publique sur GitHub ni Linear à un demandeur
  refusé ».
- Identité : « Telegram `from.id` seul, jamais `forward_origin`, et refus de `sender_chat` et de l'administrateur
  anonyme ; GitHub l'`id` numérique ; Linear un acteur utilisateur, jamais une intégration (acteur nul) » ; plus
  `from.is_bot` ignoré (Telegram).
- « tout message entrant arrive à l'agent sous l'en-tête d'expéditeur de J10 et dans l'encadré « Contenu non fiable »
  de J5, propriétaire compris » ; pièces jointes : 10 Mio, images et PDF, 7 jours, passées par chemin.
- Jetons : fichier `0600`, du même propriétaire, jamais un lien symbolique, lu par `curl --variable`, jamais tenu par
  Nyris au-delà de l'appel, jamais dans `argv` ni l'environnement d'un enfant ; variable nommée possible, retirée des
  enfants.
- Sorties : filtre de secrets sur le texte entier avant découpe ; 30 messages par heure par bot et par connecteur ;
  au-delà, retenus dans « Besoin de vous ».
- « ne répond jamais à une carte » : un « oui » écrit dans une messagerie n'est jamais une approbation.
- Connecter, modifier, retirer un connecteur, détacher un webhook Telegram, ajouter à « qui peut demander » : humain
  seulement ; la confirmation nomme le fichier ou la variable et l'hôte.
- Textes d'interface en français ; accent ambre `#e0a458` au focus et à la pastille seulement.

## Review Focus

1. **Le jeton qui fuit** : dans `argv` (`ps eww`), dans l'environnement d'un chat, dans `url_effective` du `-w`, dans
   une erreur de `curl` journalisée, dans un `file_path` Telegram qui contient `{{`, par un fichier `0644` ou un lien
   symbolique échangé entre contrôle et lecture. → tâche 2 (`token_file_rules`, `token_fd_not_path`,
   `connector_env_stripped`), tâche 7 (`telegram_token_not_in_writeout`, `telegram_file_path_refused`).
2. **Quelqu'un d'autre qui commande le bot** : `forward_origin` du propriétaire, `sender_chat`, un autre bot du groupe,
   un commentaire `/nyris` du propriétaire modifié par un tiers, une étiquette Linear posée par une intégration, un 6ᵉ
   code faux d'un inconnu qui bloquerait le propriétaire. → tâche 4 (`identity_spoofing`), tâche 8
   (`pair_attempts_per_sender`), tâche 9 (`github_comment_edited_by_other`).
3. **Le blanchiment par l'identité du propriétaire** : la réponse d'un bot contient `/nyris autre` sous le nom de `gh` ;
   un bot pose `bot:autre` sur une issue Linear avec la clé du propriétaire. → tâche 4 (`laundering_via_owner_identity`).
4. **La mémoire dans un lieu qui n'est pas privé** : message direct d'une personne ajoutée ; groupe Telegram ; issue
   GitHub. → tâche 4 (`memory_private_only`).
5. **Un accès ajouté sans nouvel accord, ou un oui par la messagerie** : `BotAccessAdd` ou `ConnectorSet` sans geste
   humain ; après l'ajout, le bot répond-il sans accord renouvelé ? « oui » écrit dans Telegram par le propriétaire.
   → tâche 3 (`access_add_human_only`, `access_add_clears_grant`), tâche 12 (`connector_approval_refused`).

---

### Task 1 : contrat `connectors.proto`, capacité `connectors.v1`

**Files :** Create `proto/nyris/v1/connectors.proto` ; Modify `proto/nyris/v1/{daemon.proto,bots.proto,
automations.proto,chat.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `Caller`, `ConnectorInfo` (J13d), `NeedsYouCard` (J13a).
- Produces :
  - `connectors.proto` : `TokenSource { oneof src { string file = 1; string env = 2; } }` ; `ConnectorConfig {
    TokenSource token = 1; TokenSource app_token = 2 /* Slack, J13g */; repeated string places = 3 /* dépôts o/r,
    équipes Linear, canaux */; bool open_in_nyris_link = 4; bool memory_in_private = 5 /* défaut vrai */; string
    linear_source_id = 6; }` (J13g ajoute 80–89) ; `AccessEntry { string identity = 1; string display = 2; int64
    added_at_ms = 3; string added_by = 4; bool owner = 5; }` ; `Connector { string id = 1; string bot_id = 2; string
    kind = 3 /* telegram|slack|github|linear|imessage */; string state = 4 /* off|connecting|ok|conflict|webhook_set|
    auth_failed|rate_limited|error */; string last_error = 5; string owner_display = 6; bool owner_paired = 7; int64
    last_contact_ms = 8; ConnectorConfig config = 9; repeated AccessEntry access = 10; string hint = 11; }` ;
    `ConnectorList { string bot = 1; }` ; `Connectors { repeated Connector items = 1; }` ; `ConnectorSet { string bot =
    1; string kind = 2; ConnectorConfig config = 3; Caller caller = 4; }` (rend `Connectors`) ; `ConnectorTest { string
    connector = 1; }` ; `ConnectorTestResult { bool ok = 1; string identity = 2 /* @scoutbot */; repeated string notes =
    3 /* confidentialité de groupe, portées */; string error_code = 4; }` ; `ConnectorRemove { string connector = 1;
    Caller caller = 2; }` ; `BotAccessAdd { string connector = 1; string identity = 2; string display = 3; string
    card_id = 4; Caller caller = 5; }` ; `BotAccessRemove { string connector = 1; string identity = 2; Caller caller =
    3; }` ; `ConnectorPairCode { string connector = 1; Caller caller = 2; }` ; `PairCode { string code = 1 /* pair
    NNNNNN */; int64 expires_at_ms = 2; }` ; `ConversationMsg { string id = 1; string direction = 2; string author = 3;
    string body = 4; bool handled = 5; int64 at_ms = 6; }` ; `ConversationGet { string conversation = 1; }` ;
    `Conversation { string id = 1; string connector_id = 2; string place = 3; bool private = 4; string chat_id = 5;
    repeated ConversationMsg messages = 6; string state = 7 /* idle|turn|queued|failed */; uint32 queued = 8; }` ;
    `ConversationReply { string conversation = 1; string text = 2; Caller caller = 3; }` ; `ConversationResume { string
    conversation = 1; Caller caller = 2; }` ; `ConnectorDetachWebhook { string connector = 1; Caller caller = 2; }` ;
    événements `ConnectorsChanged { repeated string ids = 1; }`, `ConversationChanged { string id = 1; }` ;
  - `bots.proto` : `ConnectorInfo.connector_id = 70`, `state = 71`, `last_contact_ms = 72` ; `automations.proto` :
    `NeedsYouCard.requester = 70`, `requester_avatar_key = 71`, `place = 72`, `repeat_count = 73` ; `chat.proto` :
    `Chat.conversation_id = 370` (dérivé à la lecture par jointure sur `conversations.chat_id` : aucune colonne neuve) ;
  - `daemon.proto` : variantes et portées ; `pub const CAP_CONNECTORS: &str = "connectors.v1";` ; client ; `server.rs` :
    capacité annoncée seulement si `curl` ≥ 8.3 (règle de J10e), bras `unsupported` jusqu'à leur tâche, `mutates()`,
    `sensitive_requests_classified`, `confirm::describe` pour 599, 601, 602, 608 (« Nyris enverra le jeton de
    <chemin ou $NOM> à <hôte> », « <nom> (<service>) pourra demander à <bot> avec vos accès ») ; `output.rs` : codes du
    tableau → 1.
- [ ] **Step 0 :** numéros 598–611, 282–287, 115–117 ; champ 370 du message de chat de J7a (nom réel relu : `Chat` ou
  `ChatInfo`) ; champs 70–79 de `ConnectorInfo` et `NeedsYouCard` libres et non déjà portés par J13d (sinon on garde le
  sien et on le note) ; `connectors.proto` absent.
- [ ] **Step 1 : tests rouges** : `connectors_messages_roundtrip` ; `j13f_requests_scoped` (599, 601, 602, 608 →
  `SCOPE_HUMAN_GESTURE` ; 604, 606 → `SCOPE_CONTROL_HUMAN_KIND`) ; `hello_ack_announces_connectors` (et absent avec un
  faux `curl` 8.2) ; `j13f_exit_codes` ; `connector_set_describe_names_file_and_host`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 connectors_messages j13f_ hello_ack_announces_connectors connector_set_describe` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; `nice -n 10
  cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : connectors.proto, capacité connectors.v1 ».

### Task 2 : connecteurs — connexion humaine, fichiers de jeton ou variables, test, enfants sans jeton

**Files :** Create `crates/nyris-daemon/src/connectors/{mod.rs,tokens.rs}`, `crates/nyris-daemon/src/db/connectors.rs` ;
Modify `crates/nyris-daemon/src/{net/curl.rs,secret_file.rs,process/env.rs,automations/filter.rs,bots/digest.rs,
server.rs}` ; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/connectors.rs`.

**Interfaces :**
- Consumes : `CurlCall`, `TokenRef`, `run`, `CurlOut` (J12h) ; `secret_file::check` (J13c) ; `secret_env_names`
  (J13c) ; `Filter::build` (J13a : valeurs exactes) ; `bot_digest` (J13d : « connecteurs, lieux, qui peut demander ») ;
  table `connectors`.
- Produces :
  - `net/curl.rs` : `TokenRef` devient `pub(crate) struct TokenRef<'a> { pub name: &'a str, pub source: TokenFrom<'a>,
    pub auth: Auth }` avec `pub(crate) enum TokenFrom<'a> { Env(&'a str), Fd(std::os::fd::BorrowedFd<'a>) /* Unix */,
    Path(&'a Path) /* Windows */ }` ; `CurlCall` gagne `pub expand_url: bool` et `pub write_out: WriteOut` (`Json` de
    J12h ou `StatusOnly` → `-w "\n%{http_code}"`) ; `args` : `--variable %NOM` (variable), `--variable NOM@/dev/fd/3`
    (descripteur, passé à l'enfant en fd 3 seulement), `--expand-header "Authorization: Bearer {{NOM:trim}}"`,
    `--expand-url <url>` quand `expand_url` ; les tests de J10e et J12h restent verts (variante `Env` inchangée) ;
  - `tokens.rs` : `pub(crate) struct Held { file: Option<std::fs::File>, … }` ; `pub(crate) fn open(src:
    &v1::TokenSource, env: &Env) -> Result<Held, v1::Error>` (fichier : `O_NOFOLLOW`, `fstat` aux règles de
    `secret_file::check` → `token_file_unsafe` ; variable absente ou vide → `connector_env_missing`) ; `Held::token_ref`
    ; le descripteur est fermé après l'appel, la valeur n'est jamais lue par Nyris ;
  - `connectors/mod.rs` : `connector_list` ; `connector_set` (geste humain ; un connecteur par bot et par genre ;
    hôte du bot = ce démon, sinon `invalid_argument` ; écrit `config` JSON, `state = 'connecting'` ; l'empreinte du bot
    change, donc son accord tombe : carte « Accord du bot requis » de J13d) ; `connector_test` (par genre : Telegram en
    tâche 7, GitHub `gh api user`, Linear `viewer` par J10e ; ici : contrôle du fichier ou de la variable) ;
    `connector_remove` (geste humain ; conversations gardées 30 jours) ; `ConnectorsChanged` ;
  - `secret_env_names` gagne les variables des connecteurs tenus en variable ; `Filter::build` gagne leurs valeurs
    (couche 1) ; les jetons en fichier restent connus par leur forme (couche 2) ;
  - les arguments de `curl` ne contiennent jamais la valeur du jeton (fichier : `/dev/fd/3` ; variable : son nom) ; un
    `{{` dans une donnée venue d'un service et destinée à `--expand-*` est refusé par `pub(crate) fn expand_safe(s:
    &str) -> bool`.
- [ ] **Step 1 : tests rouges** :
  - `curl.rs` : `args_token_fd` (`--variable NOM@/dev/fd/3`, `{{NOM:trim}}`) ; `args_expand_url` ;
    `write_out_status_only`.
  - `tests/connectors.rs` : `token_file_rules` (`0644`, autre propriétaire (test ignoré hors racine, noté), lien
    symbolique → `token_file_unsafe` ; faux `curl` qui enregistre `argv`, environnement et le contenu de fd 3 : valeur
    absente d'`argv` et de l'environnement) ; `token_fd_not_path` (le fichier est remplacé par un lien après
    l'ouverture : `curl` lit encore l'ancien contenu) ; `connector_env_missing` ; `connector_env_stripped` (variable
    d'un connecteur absente de l'environnement d'un chat, d'un travailleur, d'une prévérification) ;
    `connector_set_human_only` (connexion `Cli` d'agent → `confirmation_required`) ; `connector_set_clears_bot_grant` ;
    `connector_value_in_filter` (valeur d'une variable de connecteur → retenue).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  args_token args_expand write_out_status token_file token_fd connector_env connector_set connector_value` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10e et J12h verts ; clippy Windows du démon (variante `Path`).
- [ ] **Step 5 :** commit « connecteurs : jetons en fichier par descripteur, connexion humaine ».

### Task 3 : qui peut demander — propriétaire par défaut, carte d'accès, note privée, ajout humain

**Files :** Create `crates/nyris-daemon/src/connectors/access.rs` ; Modify `crates/nyris-daemon/src/{bots/needs_you.rs,
automations/needs_you.rs,bots/digest.rs,server.rs}` ; Test : `#[cfg(test)]` de `access.rs`, `tests/connectors.rs`.

**Interfaces :**
- Consumes : `bot_access` (J13a) ; carte d'accès générique de J13d (`needs_you::access_card`, une par lieu et par jour) ;
  `needs_you::answer` (J13a) ; `confirm::human_gesture`.
- Produces :
  - `access.rs` : `pub(crate) enum Admit { Owner, Allowed, Refused }` ; `pub(crate) fn admit(state, connector:
    &Connector, identity: &str) -> Admit` (propriétaire = `connectors.owner_identity` ; sinon ligne `bot_access`) ;
    `pub(crate) fn refused(state, connector, identity, display, place, text)` : carte d'accès (`requester`, `place`,
    `repeat_count` incrémenté pour le même lieu et le même jour, extrait de 300 signes encadré) ; note privée au
    demandeur si le service le permet (Telegram en message direct : « Je ne réponds qu'aux personnes que mon
    propriétaire a ajoutées. ») — jamais sur GitHub ni Linear ;
  - réponses de la carte (`needs_you_answer`) : « Répondre une fois » (le message passe au moteur comme admis, une
    fois) ; « Ajouter à qui peut demander » → `bot_access_add` (geste humain : de l'app ou du téléphone par preuve) ;
    « Ignorer » ;
  - `bot_access_add` (geste humain ; ligne `bot_access` ; l'empreinte du bot change → accord tombé, l'app ouvre la
    modale d'accord) ; `bot_access_remove` (`control` : retirer n'élargit rien ; l'empreinte change aussi).
- [ ] **Step 1 : tests rouges** : `owner_only_by_default` ; `access_card_once_per_place_per_day` (trois messages →
  une carte, `repeat_count` 3 ; le lendemain → une nouvelle) ; `access_add_human_only` ; `access_add_clears_grant` ;
  `answer_once_runs_one_turn` ; `no_public_reply_on_forges`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  owner_only access_card_once access_add answer_once no_public_reply` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : qui peut demander, carte d'accès ».

### Task 4 : identité par service, registre des écritures, profondeur, mémoire des seuls lieux privés

**Files :** Create `crates/nyris-daemon/src/connectors/identity.rs` ; Modify `crates/nyris-daemon/src/{triggers/
self_writes.rs,bots/preamble.rs,bots/mail.rs}` ; Test : `#[cfg(test)]` de `identity.rs`, `tests/connectors.rs`.

**Interfaces :**
- Consumes : `self_writes::{record, is_self}` (J13c) ; `preamble::{build, memory_for, Place}` (J13d) ;
  `mail::admit` (profondeur ≤ 3).
- Produces :
  - `identity.rs` (pur) : `pub(crate) struct Inbound { pub kind: Kind, pub identity: String, pub display: String, pub
    place: String, pub private_candidate: bool, pub external_id: String, pub text: String }` ;
    `pub(crate) fn telegram(update: &serde_json::Value) -> Option<Inbound>` (`from.id` ; `None` si `sender_chat`
    présent, `from.is_bot` vrai, `from` absent ; `forward_origin` laissé au texte, jamais à l'identité) ;
    `pub(crate) fn github(comment) -> Option<Inbound>` (`user.id` numérique) ; `pub(crate) fn linear(actor) ->
    Option<Inbound>` (acteur utilisateur seulement) ; `pub(crate) fn is_private(inbound, owner: &str) -> bool`
    (message direct **et** identité = propriétaire) ;
  - registre : chaque écriture externe de Nyris (message Telegram, commentaire GitHub, commentaire et étiquette Linear,
    ts Slack en J13g) passe `self_writes::record` ; une entrée dont l'identifiant est au registre est ignorée avant
    toute autre règle ; étiquette Linear : clé `label:<issue>:<étiquette>` posée par `nyris linear …` d'un bot ;
  - préambule : `MEMORY.md` seulement si `is_private` et `config.memory_in_private` ;
  - courrier issu d'un tour de conversation : profondeur héritée (`relay_depth`), refus au-delà de 3 (J13d).
- [ ] **Step 1 : tests rouges** : `identity_spoofing` (Telegram : `forward_origin` d'un message du propriétaire
  transféré par un inconnu → identité de l'inconnu ; `sender_chat` → ignoré ; `from.is_bot` → ignoré ; GitHub : même
  nom, autre `id` → refusé ; Linear : acteur nul → ignoré) ; `laundering_via_owner_identity` (réponse de bot postée sous
  `gh` avec une ligne `/nyris autre` → au registre, aucun tour ; étiquette `bot:autre` posée par un bot → aucun tour) ;
  `memory_private_only` (message direct du propriétaire → `MEMORY.md` présente ; message direct d'une personne ajoutée
  → absente ; groupe → absente ; issue → absente) ; `conversation_mail_depth`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  identity_spoofing laundering memory_private_only conversation_mail_depth` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `self_writes_ignored` (J13c) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : identités, registre, mémoire des lieux privés ».

### Task 5 : moteur — lieu, conversation, encadrement, file, accusé, miroir, échec

**Files :** Create `crates/nyris-daemon/src/connectors/engine.rs`, `crates/nyris-daemon/src/db/conversations.rs` ;
Modify `crates/nyris-daemon/src/{connectors/mod.rs,chat/mod.rs,bots/digest.rs,server.rs}` ; Test : `#[cfg(test)]` de
`engine.rs`, `tests/connectors.rs`.

**Interfaces :**
- Consumes : `Chats::create_unattended` rôle `Conversation` avec `bot_id` (J13a) ; reprise de chat (J7a) ;
  `frame_input`, `ThirdParty` (J13a) ; `sender_header` (J10a) ; `digest::skip` (J13d : sans accord, aucune
  conversation) ; `caps::admit`, `charge` (J13a : compteurs `bot`, `requester`) ; tables `conversations`,
  `conversation_messages` ; `access::admit` (3) ; `identity` (4).
- Produces :
  - `engine.rs` : `pub(crate) trait Wire { async fn ack(&self, place: &str, external_id: &str); async fn send(&self,
    place: &str, reply_to: &str, parts: &[String]) -> Result<Vec<String>, v1::Error>; fn limit(&self) -> usize; }`
    (implémenté par Telegram 7, GitHub 9, Linear 10, Slack et iMessage en J13g) ; `pub(crate) async fn inbound(state,
    connector: &Connector, wire: &dyn Wire, msg: Inbound)` :
    1. registre (`is_self`) → rien ; 2. `access::admit` → `Refused` : carte, rien ne démarre ; 3. bot sans accord ou en
    pause → message gardé, carte « <bot> attend votre accord » (une par jour) ; 4. conversation du lieu (nouveau lieu →
    nouveau chat, préambule avec `Place`) ; 5. tour en cours → file (20 au plus, le 21ᵉ refusé avec une note dans le
    chat) ; 6. sinon tour : texte sous l'en-tête (« [Nyris] Message de Maya · Telegram · Groupe X ») et encadré,
    pièces jointes par chemin ; `wire.ack` ; messages de contexte d'autres personnes dans un fil où le bot est déjà :
    gardés (`conversation_messages`, `handled` faux) et montrés au tour suivant, encadrés, sans démarrer de tour ;
  - fin de tour : dernière réponse → `output::deliver` (tâche 6) ; aucune réponse → « (pas de réponse) » dans le chat
    seulement ; échec → « Je n'ai pas pu finir : <raison courte> » dans le lieu, `state = 'failed'`, « Reprendre »
    (`conversation_resume`) ; chat arrêté au repos repris au message suivant ;
  - `conversation_get` (miroir : entrées gardées 30 jours, sorties par identifiant et instant) ; `ConversationChanged` ;
  - « Ouvrir dans Nyris » : lien `nyris://chat/<id>` ajouté à la réponse si `open_in_nyris_link` (défaut coupé sur
    GitHub et Linear).
- [ ] **Step 1 : tests rouges** (faux `Wire` en mémoire) : `new_place_new_chat` ; `known_place_continues_chat` ;
  `owner_message_framed` ; `queue_twenty_then_refused` ; `queued_messages_batched_next_turn` ;
  `context_messages_no_turn` ; `ungranted_bot_no_turn` ; `failed_turn_says_so` ; `no_reply_stays_in_chat` ;
  `conversation_messages_purged_30_days`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  new_place known_place owner_message_framed queue_ queued_messages context_messages ungranted_bot failed_turn
  no_reply conversation_messages_purged` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : moteur des conversations ».

### Task 6 : sortie — filtre, découpe, débits, messages retenus

**Files :** Create `crates/nyris-runtime/src/connectors/split.rs`, `crates/nyris-daemon/src/connectors/output.rs` ;
Modify `crates/nyris-daemon/src/{automations/outbound.rs,automations/needs_you.rs,server.rs}` ; Test : `#[cfg(test)]` de
ces fichiers, `tests/connectors.rs`.

**Interfaces :**
- Consumes : `outbound::guard`, `OutboundTarget` (J13a, J13d) ; `Filter::scan`, `mask`, `attachment_refused` ;
  `holds` (J13a : `outbound_holds` avec `bot_id`) ; `outbound_hold_answer` (J13a) ; compteurs `outbound`.
- Produces :
  - runtime `split.rs` (pur) : `pub fn split(text: &str, limit: usize) -> Vec<String>` (coupe aux paragraphes, puis
    aux lignes, puis aux mots, jamais au milieu d'un caractère ni d'un bloc de code ouvert sans le refermer) ;
  - `OutboundTarget::Connector { connector_id, place }` ; `output.rs` : `pub(crate) async fn deliver(state, connector,
    wire, conv, text, attachments)` : filtre sur le texte entier (correspondance → retenu, carte « Message retenu : il
    contenait la valeur de $NOM » ou « une forme de jeton », « Envoyer la version masquée » / « Jeter », base sans la
    valeur) ; débit 30 par heure par bot et par connecteur (`automation_counters` portée `outbound`, `<bot>:<connecteur>`)
    → au-delà, retenu avec la raison « débit » ; sinon `split(text, wire.limit())` puis `wire.send` ; chaque
    identifiant rendu → `self_writes::record` et `conversation_messages (out)` ;
  - « Envoyer la version masquée » rejoue `deliver` avec le texte masqué, sans nouveau filtre de valeur ;
  - `conversation_reply` (humain, depuis le miroir) passe par `deliver` aussi.
- [ ] **Step 1 : tests rouges** : runtime : `split_limits` (4 096 ; bloc de code refermé ; emoji non coupé) ;
  `tests/connectors.rs` : `outbound_secret_hold` (réponse qui contient la valeur d'une variable de jeton → rien envoyé,
  carte, `outbound_holds.masked_body` sans la valeur ; « Envoyer la version masquée » → texte masqué envoyé) ;
  `filter_before_split` (valeur à cheval sur la limite de 4 096 → retenue) ; `outbound_rate_31st_held` ;
  `human_reply_filtered`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 split_limits outbound_secret_hold filter_before_split outbound_rate human_reply_filtered` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `filter_encodings` (J13a) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : sortie filtrée, découpe, débits ».

### Task 7 : Telegram — appels gardés, `getUpdates`, décalage, `getWebhookInfo`, conflit, webhook détaché

**Files :** Create `crates/nyris-daemon/src/connectors/telegram/{mod.rs,api.rs,poll.rs}` ; Modify
`crates/nyris-daemon/src/{connectors/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de ces fichiers, `tests/connectors.rs`
(faux `curl` qui enregistre `argv`, environnement, stdin et fd 3, et rend des réponses de Telegram en script).

**Interfaces :**
- Consumes : `tokens::open` (2) ; `CurlCall { expand_url: true, write_out: StatusOnly, … }` ; `engine::{inbound,
  Wire}` (5) ; `output::deliver` (6) ; `connectors.cursor`.
- Produces :
  - `api.rs` : `pub(crate) async fn call(state, conn: &Connector, method: &str, body: serde_json::Value, max_time_s:
    u32) -> Result<serde_json::Value, v1::Error>` : `--expand-url "https://api.telegram.org/bot{{NOM:trim}}/<méthode>"`,
    corps JSON sur stdin, `-w` réduit ; `ok: false` avec 401 → `connector_auth_failed` ; 429 → `connector_rate_limited`
    avec `retry_after` respecté ; 409 → `connector_conflict` ; message d'erreur de `curl` passé par le filtre avant
    journal ; `method` parmi une liste fixe (`getMe`, `getUpdates`, `getWebhookInfo`, `deleteWebhook`, `sendMessage`,
    `sendChatAction`, `getFile`, `getUserProfilePhotos`) ;
  - `poll.rs` : une boucle par connecteur : `getUpdates` (`timeout=30`, `--max-time 45`, `allowed_updates =
    ["message","edited_message"]`, `offset = cursor + 1`), décalage écrit avant de traiter (une mise à jour n'est
    livrée qu'une fois) ; recul de 1 s à 60 s sur erreur ; 409 → `getWebhookInfo` : URL posée → `state =
    'webhook_set'`, carte « Ce bot envoie ses messages à <hôte> : le détacher ? » ; aucune URL → `state = 'conflict'`,
    « Arrêtez l'autre programme puis Réessayer » ; boucle arrêtée jusqu'à `connector_test` ou `connector_detach_webhook` ;
    `last_contact_at` à chaque réponse ;
  - message modifié (`edited_message`) : remplace le message en file s'il n'est pas encore parti, sinon note « message
    modifié après coup » dans le chat, sans tour ;
  - `connector_test` Telegram : `getMe` → identité `@…bot`, notes (`can_read_all_group_messages` faux → texte de
    confidentialité de groupe d'Orca traduit, `can_join_groups`, `has_topics_enabled`) ;
    `connector_detach_webhook` (geste humain) : `deleteWebhook` ;
  - `Wire` Telegram : `ack` = `sendChatAction typing` ; `send` = `sendMessage` (`reply_parameters.message_id`,
    `message_thread_id` du sujet), limite 4 096.
- [ ] **Step 1 : tests rouges** : `telegram_flow` part réception (jeton absent d'`argv`, `--expand-url` présent, offset
  avancé, une mise à jour livrée une fois après redémarrage) ; `telegram_token_not_in_writeout` (le faux `curl` ajoute
  `url_effective` avec le jeton à sa sortie : rien de lui dans les journaux, la base, l'erreur) ;
  `telegram_409_webhook_set` ; `telegram_409_conflict` ; `telegram_detach_human_only` ; `telegram_auth_failed` ;
  `telegram_retry_after`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  telegram_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Telegram : appels gardés, réception, conflits ».

### Task 8 : Telegram — code d'appairage, groupes, sujets, confidentialité, fichiers

**Files :** Create `crates/nyris-runtime/src/connectors/pair.rs`, `crates/nyris-daemon/src/connectors/telegram/
{pair.rs,groups.rs,files.rs}` ; Modify `crates/nyris-daemon/src/{connectors/telegram/poll.rs,server.rs}` ; Test :
`#[cfg(test)]` de ces fichiers, `tests/connectors.rs`.

**Interfaces :**
- Consumes : `api::call` (7) ; `engine::inbound` (5) ; `identity::telegram` (4) ; `net/curl.rs` (téléchargement).
- Produces :
  - runtime `pair.rs` (pur, forme d'Orca `telegram-claim-codes.ts`) : `pub struct PairCodes` (en mémoire) ; `issue(now)
    -> String` (`pair NNNNNN` aléatoire, une heure, l'ancien code invalidé) ; `try_claim(sender, text, now) ->
    Claim::{Ok, Wrong, Locked, Expired}` (5 essais faux par expéditeur et 20 en tout par heure glissante ; un nouveau code
    ne remet pas les essais à zéro ; comparaison en temps constant) ; réutilisé par Slack (J13g) ;
  - `pair.rs` (démon) : `connector_pair_code` (portée humaine) ; en message direct seulement, le premier qui envoie
    le bon code devient propriétaire (`owner_identity = from.id`, `owner_display`) ; refus d'un appairage quand un
    propriétaire existe (il faut « Changer de propriétaire » : nouveau `connector_set`) ;
  - `groups.rs` : dans un groupe, tour seulement sur mention du bot (`entities` `mention`/`text_mention` qui le
    désigne) ou réponse à l'un de ses messages ; un sujet de forum = une conversation (`message_thread_id`) ; « Vérifier »
    relit `getMe` et explique la confidentialité de groupe (couper par `/setprivacy` ou nommer le bot administrateur,
    puis le retirer et le rajouter) ;
  - `files.rs` : `getFile` → `file_path` restreint à `[A-Za-z0-9_./-]`, sans `..` ni `{{` (sinon refusé) ;
    téléchargement par l'appel gardé (`--expand-url`, `--max-filesize 10M`) dans `<NYRIS_HOME>/cache/connectors/`
    (purge à 7 jours) ; images et PDF seulement (signature des premiers octets), sinon note « pièce jointe ignorée ».
- [ ] **Step 1 : tests rouges** : runtime : `pair_code_one_hour` ; `pair_attempts_per_sender` (5 faux d'un inconnu →
  verrouillé pour lui, le propriétaire réussit encore ; 20 en tout → verrouillé) ; `new_code_keeps_attempts` ;
  `tests/connectors.rs` : `telegram_flow` part appairage et groupe (code en message direct → propriétaire ; en groupe →
  ignoré ; message d'un inconnu → carte, aucun tour ; mention en groupe → tour ; message sans mention → contexte) ;
  `forum_topic_own_conversation` ; `telegram_file_path_refused` (`{{X}}`, `../a`) ; `telegram_file_types`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 pair_ new_code_keeps telegram_flow forum_topic telegram_file` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Telegram : appairage, groupes, fichiers ».

### Task 9 : GitHub — commentaires scrutés, `/nyris <poignée>`, relecture des modifications, lieux, réponses sous `gh`

**Files :** Create `crates/nyris-runtime/src/connectors/command.rs`, `crates/nyris-daemon/src/connectors/github.rs` ;
Modify `crates/nyris-daemon/src/{triggers/github.rs,connectors/mod.rs}` ; Test : `#[cfg(test)]` de ces fichiers,
`tests/connectors.rs` (faux `gh` qui rend des commentaires et des réponses GraphQL en script).

**Interfaces :**
- Consumes : scrutation des commentaires de J13c (`issues/comments?since` sous ETag, 60 s, file de J5d) ;
  `forge/exec.rs` (J5d : `gh` sous la connexion de l'utilisateur) ; `engine` (5), `output` (6), `identity::github` (4).
- Produces :
  - runtime `command.rs` (pur) : `pub fn nyris_command(body: &str) -> Option<(String /*poignée*/, String /*reste*/)>`
    (première ligne seulement, `/nyris <poignée>` puis texte ; poignée au format de J13d) ; `pub fn linear_label(name:
    &str) -> Option<String>` (`bot:<poignée>`) ;
  - `triggers/github.rs` : un dépôt listé dans `config.places` d'un connecteur GitHub d'un bot accordé est scruté pour
    les commentaires (règle de J13c « ou une commande `/nyris` ») ;
  - `github.rs` : commentaire dont `nyris_command` vise un bot dont le connecteur liste le dépôt → relecture
    `gh api graphql` (`node(id)` : `author { … on User { databaseId } }`, `body`, `userContentEdits(first: 100) {
    totalCount nodes { editor { … on User { databaseId } } } }`) ; refus si un éditeur n'est pas l'auteur, si un éditeur
    est nul, ou si `totalCount > 100` ; corps relu utilisé ; auteur (`databaseId`) passé à `access::admit` (propriétaire
    par défaut = `gh api user` → `id`, fixé à `connector_set`) ; conversation = l'issue ou la PR ;
  - `Wire` GitHub : `send` = `gh issue comment <n> --repo <o/r> --body-file -` (PR comprises), première ligne
    « **<Nom>** (bot Nyris), à la demande de @<login> » ; quand le demandeur n'est pas le propriétaire, toute autre
    écriture du bot (issue, brouillon) porte « à la demande de <nom> par <bot> » (règle du préambule et de `bot reply`) ;
    `ack` = réaction `eyes` sur le commentaire ; limite 65 000 ; identifiant du commentaire au registre ; lien « Ouvrir
    dans Nyris » coupé par défaut ;
  - `ConnectorSet` GitHub : `places` = dépôts `o/r` de `github.com` ou de l'hôte de `gh` ; `connector_test` → `gh api
    user`.
- [ ] **Step 0 :** relire la sortie du Step 0 de J13c T2 (`ready_for_review` dans l'API d'événements) : sans effet ici
  hors de la file partagée ; noter dans le ledger que la scrutation des commentaires suit la même file.
- [ ] **Step 1 : tests rouges** : runtime : `nyris_command_first_line_only` (deuxième ligne ignorée ; poignée inconnue →
  rien) ; `tests/connectors.rs` : `github_command_runs_turn` ; `github_comment_edited_by_other` (une modification par un
  autre `databaseId` → refus, aucun tour) ; `github_body_reread` (le corps scruté diffère du corps relu → le relu
  sert) ; `github_author_not_allowed` (carte, aucun commentaire public) ; `github_reply_header` ;
  `github_unwatched_repo_ignored`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 nyris_command github_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `github_events_single_queue` (J13c) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « GitHub : commandes /nyris, réponses sous gh ».

### Task 10 : Linear — une requête par clé, étiquette, commande, réponses

**Files :** Create `crates/nyris-daemon/src/connectors/linear.rs` ; Modify `crates/nyris-daemon/src/{triggers/
linear.rs,connectors/mod.rs,trackers/linear.rs}` ; Test : `#[cfg(test)]` de `linear.rs`, `tests/connectors.rs` (faux
`nyris-fake-tracker` de J10e).

**Interfaces :**
- Consumes : `triggers::linear::{poll, diff}` (J13c : une requête par clé, acteur nul jamais une personne) ; source
  Linear de J10e (`linear_source_id`) ; `comment add` (J10e) ; `command::{nyris_command, linear_label}` (9).
- Produces :
  - la scrutation de J13c, toujours une par clé, ajoute aux équipes suivies celles des connecteurs Linear (`places`) ;
    `diff` rend aussi les ajouts d'étiquette avec leur acteur (historique de l'issue) et les commentaires ;
  - `linear.rs` : étiquette `bot:<poignée>` ajoutée par un acteur utilisateur admis, ou commentaire `/nyris <poignée>`
    → tour ; propriétaire par défaut = l'utilisateur de la clé de la source (`viewer.id`) ; conversation = l'issue ;
  - `Wire` Linear : `send` = `comment add` de J10e sous le compte de la source, première ligne comme GitHub ;
    identifiant au registre ; étiquette posée par `nyris linear …` depuis un chat de bot → registre `label:…`.
- [ ] **Step 1 : tests rouges** : `linear_label_runs_turn` ; `linear_null_actor_ignored` ; `linear_one_request_per_key`
  (deux bots, une clé → une requête par intervalle) ; `linear_reply_registered` ; `linear_command_comment`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  linear_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `linear_self_writes_ignored` (J13c) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Linear : étiquette et commande, réponses ».

### Task 11 : avatars des fils ; app (cartes des connecteurs, qui peut demander, miroir) ; CLI `nyris telegram`

**Files :** Create `crates/nyris-daemon/src/connectors/avatars.rs`, `crates/nyris-app/src/bots/{connectors.rs,
access.rs,security.rs}`, `crates/nyris-app/src/chat/mirror.rs`, `crates/nyris-cli/src/telegram.rs`,
`crates/nyris-cli/guides/nyris-cli/telegram.md` ; Modify `crates/nyris-daemon/src/bots/avatar.rs` (J13d :
`avatar_get`), `crates/nyris-app/src/{bots/{home.rs,settings.rs},chat/mod.rs,commands.rs}`, `crates/nyris-cli/src/
{main.rs,bot.rs}` ; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-cli/tests/telegram.rs`.

**Interfaces :**
- Consumes : `avatar_get` (J13d) ; `net::fetch` (J12h : sans jeton, garde de destination) ; `api::call` (7) ; `image`
  (J6) ; requêtes 598–608 ; `bot_connectors` (J13d).
- Produces :
  - `avatars.rs` : clés `github:<id>` (`avatars.githubusercontent.com/u/<id>?s=64` par `net::fetch`) et
    `telegram:<connecteur>:<id>` (`getUserProfilePhotos` puis `getFile` par l'appel gardé) ; cache
    `<NYRIS_HOME>/cache/avatars/` : 7 jours, 64 Mio au total (plus ancien d'abord), 256 Kio par image, décodée et
    réencodée en PNG 64 px par `image` (rien d'autre n'est servi) ; `AvatarGet` les sert ; `NeedsYouCard.
    requester_avatar_key` posé par la carte d'accès ;
  - `bot_connectors` (J13d) gagne Telegram et les lieux ;
  - app `connectors.rs` : carte par service : Telegram (guide `@BotFather` pas à pas avec le lien
    `https://t.me/BotFather`, commande `umask 077` et chemin proposé `<NYRIS_HOME>/secrets/NYRIS_TELEGRAM_<POIGNÉE>`,
    « Connecter » → confirmation qui nomme fichier et hôte, « Vérifier », code `pair` affiché avec son heure de fin,
    état en icône et mot, « dernier contact », « Détacher » si `webhook_set`) ; GitHub (dépôts) ; Linear (source, équipes) ;
    `access.rs` : fiche « Qui peut demander » (texte d'Orca adapté : « Leurs demandes utilisent vos accès ; ajoutez
    seulement des personnes à qui vous laisseriez votre clavier. », « Ce que le bot peut atteindre ») ; `security.rs` :
    fiche « Sécurité du bot » (§5.13) ; `mirror.rs` : dans un chat de conversation, messages non traités marqués
    « contexte », « Répondre dans Telegram » (ou le service) → `conversation_reply`, « Reprendre » ; avatars 20 px dans
    les fils ;
  - après `bot_access_add` ou `connector_set` depuis l'app, la modale d'accord du bot s'ouvre (`open_grant_modal`) ;
  - CLI (une variante de 598–608 = un verbe ou une raison « app seulement », pour `cli_covers_requests` de J13h) :
    `nyris telegram connect --bot <b> --token-file <chemin>|--token-env <NOM>` (599 ; humain : sortie 3 pour un agent),
    `check` (598, 600), `pair` (604, portée humaine), `disconnect` (601, humain), `detach-webhook` (608, humain) ;
    `nyris bot access list|add|rm` (602 humain, 603) ; `nyris bot conversation show|resume <id>` (605, 607) ; 606
    « app seulement » (« l'humain répond lui-même au nom du bot depuis le miroir du chat ») ; `--json` ; guides
    `telegram.md` et `bot.md`.
- [ ] **Step 1 : tests rouges** : démon : `avatar_cache_limits` (257 Kio refusé ; 64 Mio : le plus ancien purgé) ;
  `avatar_reencoded_png` ; CLI : `telegram_connect_agent_exits_3`, `telegram_check_json`, `telegram_pair_agent_exits_3`,
  `telegram_detach_agent_exits_3`, `bot_access_add_agent_exits_3`, `bot_conversation_show_json` ;
  app : `connector_card_guide`, `access_sheet_text`, `mirror_marks_context`, `grant_modal_after_access_add`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app
  -- --test-threads=3 avatar_ telegram_ bot_access_add bot_conversation connector_card access_sheet mirror_marks
  grant_modal_after` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `every_command_is_wired` recompté ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : avatars, cartes, miroir, nyris telegram ».

### Task 12 : bout en bout

**Files :** Modify `crates/nyris-daemon/tests/connectors.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test :
`tests/connectors.rs`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : `connectors_end_to_end` (bot accordé ; Telegram : connexion par fichier `0600`, code d'appairage, message
  du propriétaire → tour encadré, réponse filtrée et découpée ; inconnu → carte ; « Ajouter à qui peut demander » →
  accord tombé, accordé de nouveau → l'ajouté est servi sans `MEMORY.md` ; GitHub `/nyris scout` → réponse sous `gh` avec
  la ligne de tête ; Linear `bot:scout` → réponse ; secret dans une réponse → retenu) ;
  `connector_approval_refused` (le propriétaire écrit « oui » dans Telegram pendant qu'une carte de permission
  attend → la carte reste sans réponse, le message devient un tour ordinaire) ; table ci-dessous.
- [ ] **Step 1 :** tests rouges `connectors_end_to_end`, `connector_approval_refused`.
- [ ] **Step 2 :** implémenter les manques ; `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13f : bout en bout, features.md ».

## `docs/features.md` : lignes de J13f

| Ligne | Après J13f | Tâche |
|---|---|---|
| 743 « Besoin de vous » | `[x]` « accès par service, une carte par lieu et par jour, « Répondre une fois », « Ajouter » (J13f) » | 3 |
| 744 qui peut demander, sécurité | `[x]` « liste par bot et par connecteur, propriétaire par défaut, identités stables, fiche « Sécurité du bot » (J13f) » | 3, 4, 11 |
| 747 Telegram | `[x]` « guide BotFather au lieu du geste d'Orca Cloud, jeton en fichier `0600`, appairage par code, groupes, sujets, confidentialité, fichiers (J13f) » | 7, 8, 11 |
| 749 GitHub | `[x]` « commande `/nyris <poignée>`, réponses sous la connexion de `gh` ; application GitHub d'Orca remplacée (J13f) » | 9 |
| 750 Linear | `[x]` « étiquette `bot:<poignée>` et `/nyris <poignée>`, une requête par clé (J13f) » | 10 |
| 753 moteur des conversations | `[x]` « lieux, tours, file, accusé, miroir, échec (J13f) » | 5, 6 |
| 754 avatars des connecteurs | `[x]` « cache local, `AvatarGet` (J13f ; Slack : J13g) » | 11 |
| 305 avatars | `[x]` « avatars des demandeurs (J13f) » (avec J13d) | 11 |
| 696 contrats des connecteurs | `[~]` « `connectors.proto` (J13f) ; Slack, iMessage : J13g » (**Amendement (pré-vol J13, C7)** : « `bots.proto`, section J13f » au lieu de `connectors.proto`) | 1 |
| 738 bots | note « connecteurs Telegram, GitHub, Linear (J13f) » (reste `[~]` : J13g) | 12 |

## Reports

| Sujet | Plan |
|---|---|
| `Wire` Slack et iMessage ; `ConnectorConfig` 80–89 (iMessage) ; `ConnectorPairCode` pour Slack ; `bot_connectors` gagne Slack et iMessage ; avatars Slack (`*.slack-edge.com`) | J13g |
| Variantes 598–608 dans `cli_covers_requests` : verbes de la tâche 11, 606 « app seulement » avec sa raison | J13h T8 |
| Connecteurs, « qui peut demander » et accès sur le téléphone (lecture, preuve humaine pour ajouter) | J13i, J13j T4 |

## Self-review

- **Couverture de la spec** : §5.13 → 3, 4, 11 ; §5.17 → 5, 6, 11 ; §5.18 jetons → 2, valeurs et débits → 2, 6 ;
  §5.19 → 7, 8 ; §5.20 → 9, 10 ; §5.23 demandeurs → 11 ; §5.24 dernier contact → 7, 11 ; §5.30 lignes connecteurs → 1,
  2, 3, 7 ; §5.31 `telegram` → 11 ; §5.33 J13f → 1 ; §6 : `telegram_flow` 7, 8 ; `outbound_secret_hold` 6 ;
  `connector_env_stripped`, `token_file_rules` 2 ; `connector_approval_refused` 12 ; `identity_spoofing`,
  `memory_private_only`, `self_writes_ignored` 4 ; commande `/nyris` 9 ; étiquette 10 ; code `pair` 8.
- **Scan des étapes** : chaque tâche a ses tests rouges nommés, sa commande filtrée, son commit ; Step 0 de J13c T2
  repris (tâche 9) sans nouvelle décision.
- **Types** : `TokenSource`, `ConnectorConfig`, `Connector`, `PairCode`, `Conversation` (1) ; `TokenFrom`, `Held` (2) ;
  `Admit` (3) ; `Inbound`, `is_private` (4) ; `Wire`, `inbound` (5) ; `deliver`, `split` (6) ; `api::call` (7) ;
  `PairCodes` (8) ; `nyris_command`, `linear_label` (9) — chacun défini une fois.
- **Review Focus** : 1 → `token_file_rules`, `token_fd_not_path`, `connector_env_stripped` (2),
  `telegram_token_not_in_writeout`, `telegram_file_path_refused` (7, 8) ; 2 → `identity_spoofing` (4),
  `pair_attempts_per_sender` (8), `github_comment_edited_by_other` (9) ; 3 → `laundering_via_owner_identity` (4) ; 4 →
  `memory_private_only` (4) ; 5 → `access_add_human_only`, `access_add_clears_grant` (3), `connector_approval_refused`
  (12).
- **Proportion** : douze tâches pour un moteur et trois services ; aucune table neuve (codes d'appairage en mémoire,
  comme la spec le dit).
