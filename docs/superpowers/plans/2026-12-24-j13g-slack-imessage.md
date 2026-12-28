# J13g — Connecteurs : Slack (Socket Mode) et iMessage (aide dédiée) : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** septième plan de J13 (J13a → (J13b ∥ J13c) → J13d → (J13e ∥ J13f) → (**J13g** ∥ J13h) → (J13i ∥
J13j)), 10 tâches. Part de `j3-projets` **après la fusion de J13e et de J13f**. Voies : tâche 1 ; puis Slack (2–5) ∥
iMessage (6–8) ; puis 9–10. **Dépendances déclarées** (Step 0 de la tâche 1, sinon arrêt) : J11a1 T3
(`tokio-tungstenite` au lock, sans TLS), J11b (`rustls` 0.23.49 et `tokio-rustls` 0.26.6 directs), J12i T2 (paquet
d'aide, canal vérifié, `spawn_durable`, cache de l'aide) et J12i T3 (page Réglages > Autorisations, surveillance de TCC
toutes les 2 s), J12i T4 (`refused_list_frozen`). Plans amont lus : J12h (`net/curl.rs`, `net::fetch`), J12i, J13a,
J13d, J13e (liste blanche `slack find|read|check`), J13f (`Wire`, `inbound`, `deliver`, `ConnectorPairCode`,
`ConnectorSet`, `tokens::open`, `identity`, avatars).

**Goal :** un bot a sa propre application Slack, reçoit ses messages par Socket Mode sans service et agit comme lui par
`nyris slack …` ; sur un Mac, le propriétaire lui écrit dans sa discussion iMessage avec lui-même, lue et servie par une
aide `Nyris Messages.app` qui seule reçoit l'accès complet au disque.

**Architecture :**
- **Amendement (pré-vol J13, C7)** : pas de `connectors.proto` ; la section `// J13g` est celle de `bots.proto`
  (créée par J13a T1) ; `ConnectorConfig` 80–83 inchangés. Partout où ce plan écrit `connectors.proto`, lire
  `bots.proto`.
- **Protocole** : section `// J13g` de `connectors.proto` ; `ConnectorConfig` gagne 80–89 ; capacités
  `connectors.slack.v1` (`CAP_CONNECTORS_SLACK`) et `connectors.imessage.v1` (`CAP_CONNECTORS_IMESSAGE`, macOS
  seulement, et seulement si l'aide est dans le paquet) ; état iMessage publié par `ConnectorsChanged` (J13f) ; Event 118
  laissé en réserve.
- **Runtime** : `nyris_runtime::connectors::slack (pur : manifeste, hôte, enveloppes, opérations)` ;
  `nyris_runtime::helper::{bundle,channel}` (macOS : plomberie d'aide **sortie** de `nyris-computer`, paramétrée par le
  nom de l'aide) ; `nyris_runtime::computer::refused` gagne `com.apple.MobileSMS`.
- **Démon** : `crates/nyris-daemon/src/connectors/slack/{mod.rs,socket.rs,web.rs,replay.rs,call.rs}`,
  `crates/nyris-daemon/src/connectors/imessage/{mod.rs,helper.rs,engine.rs}` ; touche `computer/{helper.rs,peer.rs}`
  (J12i, généralisés), `connectors/{mod.rs,avatars.rs}` (J13f), `server.rs`.
- **Aide** : crate neuf `crates/nyris-messages` (binaire `nyris-messages`, paquet `Nyris Messages.app`,
  `dev.nyris.messages`) ; `crates/nyris-fake-messages` (fausse aide des tests, comme `nyris-fake-computer`).
- **CLI** : `crates/nyris-cli/src/slack.rs`, guide `crates/nyris-cli/guides/nyris-cli/slack.md`.
- **App** : `crates/nyris-app/src/bots/connectors.rs` (cartes Slack, iMessage), `crates/nyris-app/src/
  settings_window/computer.rs` (lignes de l'aide Messages).

**Tech Stack :** Rust 1.100.1, tokio 1.54, `tokio-tungstenite` (J11a1, sans feature TLS), `rustls` 0.23 et
`tokio-rustls` 0.26 (J11b), `rustls-native-certs` 0.8.5 (déjà au lock, devient direct pour `nyris-daemon`), rusqlite
0.44 (aide), `security-framework` (J12i, aide), `curl` ≥ 8.3. **Aucun crate neuf au lock.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` : §5.21 en entier ; §5.22 en entier ;
§5.23 (avatars Slack) ; §5.24 (relecture de 24 h) ; §5.30 (connecter) ; §5.31 ligne `slack` ; §5.33 ligne J13g ; §6
(`slack_socket_mode`, `identity_spoofing` parts Slack et iMessage, `slack read --json` → `"untrusted": true`) ; §7
« J13g » ; §8 l. 748, 752, 468, 722, 696, 738.

**Sources (MIT) :** Orca (`aa011193`) : `src/main/imessage/{verified-chat.ts,chat-db-reader.ts,messages-snapshot.ts,
messages-sender.ts,selfchat-engine.ts,text-codec.ts}` (prédicat de la discussion vérifiée, ouverture en lecture
`query_only` et `trusted_schema = OFF` avec identité du fichier `dev:ino:birthtime`, script d'envoi **AppleScript**
(`use framework "Foundation"`, pas de JXA) qui lit son JSON sur stdin et vérifie discussion, service, compte et
participant avant `send`, appariement des échos par HMAC du texte normalisé sur 3 min ± 1 s, cadre typedstream de
`attributedBody`, 256 Kio par corps), `src/main/external-conversations/slack-mirror*.ts`. Aucun code GPL lu.

**Vérifié pour ce plan (2026-12-25)** : `Cargo.lock` porte `rustls-native-certs` 0.8.5 et `tokio-rustls` 0.26.6.
L'envoi d'Orca est de l'AppleScript (AppleScriptObjC), compatible avec la règle « pas de JavaScript ». À vérifier à
l'exécution (tâches 7, 8) : lecture de `attributedBody` sur macOS 27 ; que le lecteur WAL ne crée aucun fichier dans
`~/Library/Messages/` (test sur une base de fixture, puis vérification manuelle).

**Écart avec la spec §7 :** aucun dans l'ordre (dix tâches). Précisions :
- **Appairage Slack** par `ConnectorPairCode` de J13f (spec : un code `pair NNNNNN` « comme sur Telegram ») ; aucune
  requête neuve ; `IMessageStatus` rend l'état, ses changements partent par `ConnectorsChanged`.
- **Plomberie d'aide partagée** : `bundle.rs` et `channel.rs` de J12i sortent dans `nyris_runtime::helper`, paramétrés
  par `(nom du paquet, binaire, socket)` ; démon : `computer::helper::Helper` devient `helpers::Helper::new(kind)`. Coût
  noté : le binaire `nyris-computer` change une fois, macOS redemande Accessibilité et Enregistrement de l'écran une fois
  en développement ; `scripts/macos-dev-app.sh` ajoute `crates/nyris-runtime/src/helper/**` à l'empreinte du cache de
  l'aide de computer use (sinon une aide périmée resterait en cache).
- **Le serveur vérifié par sa signature** : l'aide Messages contrôle, en plus du chemin de J12i, la validité de la
  signature du processus pair et son identifiant (celui que `macos-dev-app.sh` donne au démon, relu au Step 0 de la
  tâche 6).
- **Réglage de test pour Slack** : l'hôte `ws://127.0.0.1:<port>` n'est admis que sous `debug_assertions` avec
  `NYRIS_TEST_SLACK_WS` (forme de `NYRIS_COMPUTER_FAKE_HELPER` de J12i) ; jamais un réglage qu'un client pose.

## Numéros (bloc J13g de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 612…617 | 612 `slack_manifest`, 613 `slack_call`, 614 `imessage_setup`, 615 `imessage_status`, 616–617 réserve |
| `Response` | 288…291 | 288 `slack_manifest_result`, 289 `slack_result`, 290 `imessage_state`, 291 réserve |
| `Event` | 118 | réserve (l'état iMessage part par `ConnectorsChanged`) |
| Champs de messages J0–J12 | 380…389 | aucun utilisé |
| Champs de messages de J13a–J13f | 80…89 | `ConnectorConfig.imessage_address = 80`, `imessage_account = 81`, `imessage_chat_guid = 82`, `slack_team = 83` |

Portées : `SCOPE_READ` 612, 615 ; `SCOPE_CONTROL` 613 (`mutates()` vrai pour les seules opérations d'écriture) ;
`SCOPE_HUMAN_GESTURE` 614. Code d'erreur (J13a l'attribue à J13g) : `connector_host_refused` → 1.

## Global Constraints

Toutes celles de J13a, J13d et J13f (reprises par renvoi, mot pour mot), plus :
- Slack : « l'hôte de l'URL doit finir en `.slack.com` (sinon `connector_host_refused`), l'URL est tenue en mémoire
  seulement, TLS par `rustls` avec les racines du système, aucun mandataire ni certificat de l'utilisateur hors du
  système » ; enveloppe acquittée en 3 s ; `refresh_requested` : la nouvelle connexion avant de fermer l'ancienne ;
  recul de 1 s à 60 s ; une connexion par bot ; événement qui porte un `bot_id` ou un `subtype` ignoré, sauf l'édition
  d'un message par son auteur ; identité `user` + `team` ; distribution jamais activée.
- iMessage : l'aide « ne lit rien dans `argv` » ; socket fixe `<NYRIS_HOME>/run/messages-helper.sock` ; serveur
  vérifié (chemin et signature) ; protocole « ni chemin ni SQL » ; pièces jointes lues seulement sous `<NYRIS_HOME>` ;
  `chat.db` en `mode=ro` seulement quand `-wal` et `-shm` existent, `query_only`, `trusted_schema = OFF`, identité du
  fichier contrôlée, jamais `immutable=1` ; prédicat complet d'Orca ; « script AppleScript constant, données en JSON sur
  stdin » ; Automatisation demandée pendant l'installation par l'humain ; ni le démon ni l'app ne demandent l'accès
  complet au disque ni l'Automatisation ; `Nyris Messages.app` et Messages toujours refusées au computer use.
- Textes d'interface en français ; accent ambre `#e0a458` au focus et à la pastille seulement.

## Review Focus

1. **Un faux Slack** : `wss://evilslack.com/…`, `wss://slack.com.evil.net/…`, `ws://wss-primary.slack.com/…`,
   `https://` au lieu de `wss://`, un certificat de l'utilisateur ou un mandataire du système, le réglage de test dans
   une version de production. → tâche 3 (`slack_host_check`, `slack_test_ws_debug_only`).
2. **Un expéditeur Slack ou iMessage usurpé** : événement avec `bot_id`, `subtype`, autre `team` (Slack Connect),
   message modifié par un autre ; SMS au numéro du propriétaire, discussion à deux participants, autre compte. →
   tâche 3 (`slack_identity`), tâche 7 (`imessage_verified_chat`).
3. **L'aide Messages détournée** : un processus du même utilisateur qui se fait passer pour le démon ; une requête qui
   porte un chemin ou du SQL ; une pièce jointe hors de `<NYRIS_HOME>` ; un texte de réponse collé dans le script. →
   tâche 6 (`messages_helper_refuses_other_server`, `helper_protocol_no_path`), tâche 7 (`send_text_on_stdin_only`).
4. **`chat.db` abîmée ou écrite** : `-shm` créé, `immutable=1`, base changée pendant la lecture, la boucle relit sa propre
   réponse. → tâche 7 (`wal_reader_creates_nothing`, `snapshot_identity_checked`, `echo_paired`).
5. **Le computer use qui pilote Messages** : `com.apple.MobileSMS` ou `dev.nyris.messages` accordables ? → tâche 8
   (`refused_list_frozen` mis à jour, `messages_always_refused`).

---

### Task 1 : contrat (bloc J13g), capacités Slack et iMessage

**Files :** Modify `proto/nyris/v1/{connectors.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test :
`#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `ConnectorConfig`, `Caller` (J13f).
- Produces :
  - `connectors.proto`, section `// J13g` : `ConnectorConfig.imessage_address = 80`, `imessage_account = 81`,
    `imessage_chat_guid = 82`, `slack_team = 83` ; `SlackManifest { string bot = 1; }` ; `SlackManifestResult { string
    json = 1; string url = 2 /* https://api.slack.com/apps?new_app=1&manifest_json=… */; }` ; `SlackCall { string bot =
    1; string op = 2; repeated string args = 3; bytes body = 4; Caller caller = 5; }` ; `SlackResult { string json = 1;
    bool untrusted = 2; string text = 3; }` ; `IMessageSetup { string bot = 1; string address = 2; string account = 3;
    string chat_guid = 4; Caller caller = 5; }` (champs vides = demander à l'aide la liste des discussions avec
    soi-même) ; `IMessageStatus { string bot = 1; }` ; `SelfChat { string address = 1; string account = 2; string
    chat_guid = 3; }` ; `IMessageState { bool helper_present = 1; bool full_disk = 2; string automation = 3 /*
    granted|denied|not_determined */; bool messages_running = 4; repeated SelfChat candidates = 5; string verified_chat
    = 6; int64 last_contact_ms = 7; string problem = 8; }` ;
  - `daemon.proto` : variantes et portées ; `CAP_CONNECTORS_SLACK`, `CAP_CONNECTORS_IMESSAGE` (cette dernière annoncée
    sous macOS quand `helpers::bundle(Messages)` existe) ; client ; `server.rs` : bras `unsupported` jusqu'à leur
    tâche, `mutates()` (613 selon l'opération, 614), `sensitive_requests_classified`, `confirm::describe` pour 614
    (« Nyris Messages lira la discussion <adresse> et y répondra au nom de <bot> ») ; `output.rs` :
    `connector_host_refused` → 1.
- [ ] **Step 0 : dépendances et numéros.** `grep -n 'tokio-tungstenite' Cargo.lock` (J11a1 T3) ; `grep -n
  'rustls\|tokio-rustls' Cargo.toml` : directs (J11b) ; `ls crates/nyris-computer/src/{bundle,channel}.rs
  crates/nyris-daemon/src/computer/{helper,peer}.rs crates/nyris-app/src/settings_window/computer.rs` (J12i T2, T3) ;
  `grep -n refused_list_frozen crates/nyris-runtime` (J12i T4). **Un manque → arrêt et signalement** au coordinateur.
  Puis numéros 612–617, 288–291, 118 ; champs 80–83 de `ConnectorConfig` libres.
- [ ] **Step 1 : tests rouges** : `j13g_messages_roundtrip` ; `j13g_requests_scoped` (614 → `SCOPE_HUMAN_GESTURE` ;
  `slack_call` `read` non mutant, `post` mutant) ; `hello_ack_announces_slack` ; `imessage_cap_macos_only`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -p nyris-cli --
  --test-threads=3 j13g_ hello_ack_announces_slack imessage_cap` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; `nice -n 10
  cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : Slack et iMessage (bloc J13g) ».

### Task 2 : Slack — manifeste, connexion humaine, deux fichiers de jeton, appairage du propriétaire

**Files :** Create `crates/nyris-runtime/src/connectors/slack.rs`, `crates/nyris-daemon/src/connectors/slack/
{mod.rs,web.rs}` ; Modify `crates/nyris-daemon/src/{connectors/mod.rs,connectors/telegram/pair.rs,server.rs}` ;
Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/slack.rs` (faux `curl` de J13f).

**Interfaces :**
- Consumes : `connector_set`, `tokens::open` (J13f, deux sources : `token` = `xoxb-`, `app_token` = `xapp-`) ;
  `PairCodes`, `ConnectorPairCode` (J13f T8) ; `CurlCall` (J12h, `Json`).
- Produces :
  - runtime `slack.rs` (pur) : `pub fn manifest(bot_name: &str, handle: &str) -> serde_json::Value` (nom, utilisateur
    bot, `socket_mode_enabled`, `app_home.messages_tab_enabled: true`, `messages_tab_read_only_enabled: false`, aucun
    `org_deploy_enabled`, distribution absente, événements `app_mention`, `message.im`, `message.channels`,
    `message.groups`, portées du §5.21 dans l'ordre) ; `pub fn manifest_url(m) -> String` ;
  - `web.rs` : `pub(crate) async fn call(state, conn, method: &str, body: serde_json::Value, app_token: bool) ->
    Result<serde_json::Value, v1::Error>` (`https://slack.com/api/<méthode>`, `Bearer {{NOM:trim}}`, `ok: false` avec
    `invalid_auth`/`not_authed` → `connector_auth_failed` ; 429 → `Retry-After` respecté, `connector_rate_limited` au-delà
    de 60 s) ;
  - `bot_slack_manifest` (bras 612) ; `connector_test` Slack : `auth.test` sur le jeton du bot (`team_id`, `user_id` du
    bot), `apps.connections.open` sur le jeton d'application (sans ouvrir la socket) ; `slack_team` écrit ;
  - appairage : en message direct, `pair NNNNNN` → propriétaire `<team>:<user>` (même `PairCodes`, mêmes essais par
    expéditeur et au total).
- [ ] **Step 1 : tests rouges** : runtime : `manifest_scopes_and_flags` (portées exactes ; onglet Messages ouvert ;
  distribution absente) ; `manifest_url_encoded` ; `tests/slack.rs` : `slack_two_token_files` (deux fichiers `0600`,
  `argv` sans valeur) ; `slack_auth_failed` ; `slack_pair_owner_by_dm` ; `slack_retry_after`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 manifest_ slack_two_token slack_auth slack_pair slack_retry` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Slack : manifeste, connexion, appairage ».

### Task 3 : Socket Mode — `apps.connections.open`, hôte vérifié, rustls, accusés en 3 s, renouvellement, recul

**Files :** Create `crates/nyris-daemon/src/connectors/slack/socket.rs` ; Modify `crates/nyris-daemon/Cargo.toml`
(`tokio-tungstenite`, `tokio-rustls`, `rustls`, `rustls-native-certs` directs, versions du lock), `crates/nyris-runtime/
src/connectors/slack.rs`, `crates/nyris-daemon/src/connectors/slack/mod.rs` ; Test : `#[cfg(test)]` de ces fichiers,
`tests/slack.rs` (faux serveur WebSocket local en `tokio-tungstenite`).

**Interfaces :**
- Consumes : `web::call` (2) ; `engine::inbound`, `identity` (J13f) ; `access::admit`.
- Produces :
  - runtime : `pub fn socket_host_ok(url: &str, allow_test_ws: bool) -> bool` (pur ; schéma `wss`, hôte `slack.com` ou finissant par `.slack.com`,
    port absent ou 443, sans identifiants) ; `pub enum Envelope { Hello, EventsApi { id: String, event: Value },
    Disconnect { reason: String }, Other { id: Option<String> } }` ; `pub fn parse(text) -> Envelope` ; `pub fn
    keep_event(ev: &Value, own_bot_user: &str) -> bool` (`bot_id` ou `subtype` → faux, sauf `message_changed` dont
    `message.user == previous_message.user`) ;
  - `socket.rs` : une tâche par bot : `apps.connections.open` → URL tenue en mémoire seulement ; `socket_host_ok` faux →
    `connector_host_refused`, état `error` ; connexion TCP vers l'hôte, port 443, sans mandataire ; TLS par
    `tokio_rustls::TlsConnector` avec un `RootCertStore` des seules racines de `rustls_native_certs::load_native_certs()`
    ; `tokio_tungstenite::client_async` sur ce flux ; chaque enveloppe à `envelope_id` acquittée **avant** traitement
    (`{"envelope_id": …}`, délai mesuré < 3 s) ; `refresh_requested` → nouvelle connexion ouverte et `hello` reçu, puis
    l'ancienne fermée ; autre `disconnect` ou coupure → recul 1, 2, 4… 60 s ; `last_contact_at` ;
  - événements gardés → `Inbound { identity: "<team>:<user>", place: "<canal>:<thread_ts|ts>", private_candidate:
    canal `D…` }` → `engine::inbound` ; une mention `app_mention` ou un message direct ouvrent un tour ; un message d'un
    fil où le bot est déjà → contexte ; autre `team` que `slack_team` et absent de « qui peut demander » → carte ;
  - `socket_host_ok` a **un seul** appelant (`socket.rs`), qui
    passe `cfg!(debug_assertions) && std::env::var_os("NYRIS_TEST_SLACK_WS").is_some()` ; `allow_test_ws` n'admet que
    `ws://127.0.0.1:<port>` (aucune autre forme).
- [ ] **Step 1 : tests rouges** : runtime : `slack_host_check` (`wss://wss-primary.slack.com/link` admis ;
  `wss://evilslack.com`, `wss://slack.com.evil.net`, `ws://x.slack.com`, `wss://u:p@x.slack.com`, `wss://x.slack.com:8443`
  refusés) ; `slack_identity` (`bot_id`, `subtype`, édition par un autre → ignorés ; édition par l'auteur → gardée) ;
  `tests/slack.rs` : `slack_socket_mode` (URL hors `.slack.com` rendue par le faux `curl` → `connector_host_refused` ;
  enveloppe acquittée avant le tour ; `refresh_requested` → deux connexions se chevauchent, aucune enveloppe perdue ;
  coupure → reconnexion avec recul) ; `slack_test_ws_debug_only` (`socket_host_ok("ws://127.0.0.1:9", false)` → refusé ;
  `true` → admis, `ws://10.0.0.1:9` refusé même à `true` ; un `grep` du test vérifie que l'unique appelant écrit
  `cfg!(debug_assertions) &&`) ; `slack_other_team_card`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 slack_host slack_identity slack_socket slack_test_ws slack_other_team` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `cargo tree -p nyris-daemon -e features -i rustls` : ni `webpki-roots` ni feature TLS de
  `tokio-tungstenite` ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Slack : Socket Mode vérifié ».

### Task 4 : relecture de 24 h, Web API, 429, sortie Slack

**Files :** Create `crates/nyris-daemon/src/connectors/slack/replay.rs` ; Modify `crates/nyris-daemon/src/connectors/
{slack/mod.rs,slack/web.rs,avatars.rs}` ; Test : `#[cfg(test)]` de `replay.rs`, `tests/slack.rs`.

**Interfaces :**
- Consumes : `web::call` (2) ; `engine`, `output::deliver`, `Wire` (J13f) ; `split` (J13f) ; `net::fetch` (J12h) ;
  `conversations`, `conversation_messages` (dernier `ts` vu).
- Produces :
  - `replay.rs` : à la reconnexion après une coupure, pour chaque conversation ouverte et chaque message direct :
    `conversations.replies` (fils) ou `conversations.history` (messages directs), `oldest` = dernier `ts` vu, borné à
    24 h ; chaque message passe `keep_event`, le registre et `inbound` dans l'ordre ; la carte du connecteur dit
    « Mentions dans d'autres canaux pendant l'absence : perdues » avec la durée ;
  - `Wire` Slack : `ack` = `reactions.add` `eyes` ; `send` = `chat.postMessage` (`thread_ts`), texte découpé à 3 000 par
    bloc de section ; chaque `ts` au registre ; note privée à un demandeur refusé par `chat.postEphemeral` ; limite
    40 000 par message ;
  - avatars : clé `slack:<team>:<user>` → `users.info` → `profile.image_72` sur `*.slack-edge.com` seulement, par
    `net::fetch` (sans jeton) ; cache de J13f.
- [ ] **Step 1 : tests rouges** : `slack_replay_24h` (coupure de 10 min : message direct manqué traité une fois ; ts
  plus vieux que 24 h ignoré) ; `slack_reply_in_thread` ; `slack_split_blocks` ; `slack_ephemeral_note_refused` ;
  `slack_avatar_host_checked` (`https://evil.example/a.png` refusé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  slack_replay slack_reply slack_split slack_ephemeral slack_avatar` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Slack : relecture, réponses, avatars ».

### Task 5 : `nyris slack …`

**Files :** Create `crates/nyris-daemon/src/connectors/slack/call.rs`, `crates/nyris-cli/src/slack.rs`,
`crates/nyris-cli/guides/nyris-cli/slack.md` ; Modify `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/
main.rs` ; Test : `#[cfg(test)]` de `call.rs`, `crates/nyris-cli/tests/slack.rs`, `tests/slack.rs`.

**Interfaces :**
- Consumes : `web::call` (2) ; `output::deliver` (filtre, débit) ; `Filter::attachment_refused` (J13a) ;
  `frame_input` (J13a) ; destructives de J8.
- Produces :
  - runtime : `pub const OPS: &[(&str, bool /* écriture */)]` (`find`, `check`, `read`, `list` (lecture),
    `canvas.read`, `scheduled.list` : lecture ; `post`, `attach`, `react`, `pin`, `canvas.create`, `canvas.edit`,
    `list.write`, `scheduled.add`, `scheduled.cancel`, `edit`, `delete` : écriture) ;
  - `call.rs` : `slack_call` : `--bot` par défaut le bot de l'appelant (jeton du chat), sinon obligatoire ; `find`
    (`conversations.list`, `users.list` filtrés par le texte) ; `check` (connexion, portées accordées par
    `auth.test`/`apps.connections.open`) ; `read` (fil ou canal, 200 messages au plus, texte encadré, `untrusted =
    true`) ; écritures : seulement dans un canal dont l'application est membre (`conversations.info.is_member`, sinon
    `access_denied`), texte par `output::deliver` (filtre, débit, registre) ; `attach` : chemin dans le dossier du bot ou
    l'espace de l'exécution, règles de `attachment_refused`, `files.getUploadURLExternal` puis
    `files.completeUploadExternal` ; `canvas` (`canvases.create|edit`, lecture par `files.info`) ; `list`
    (`slackLists.*`) ; `scheduled` (`chat.scheduleMessage`, `chat.scheduledMessages.list`, `chat.deleteScheduledMessage`) ;
    `edit` (`chat.update`) ; `delete` (`chat.delete`, destructive : question ou `--yes`) ;
  - CLI : `nyris slack find|check|read|post|attach|react|pin|canvas|list|scheduled|edit|delete` ; `--bot`, `--json`
    (`"untrusted": true` pour `read`) ; guide `slack.md` ; un chat `look_around` atteint `find|read|check` (non mutants)
    et se voit refuser le reste (`role_read_only`).
- [ ] **Step 1 : tests rouges** : CLI : `slack_read_json_untrusted` ; `slack_delete_needs_yes` ; `slack_verbs_text_json`
  ; `tests/slack.rs` : `slack_post_filtered` (secret → retenu) ; `slack_post_not_member` ; `slack_attach_refused_path`
  (`.env`) ; `slack_read_from_look_around_admitted` ; `slack_post_from_look_around_refused`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon --
  --test-threads=3 slack_read slack_delete slack_verbs slack_post slack_attach` → FAIL.
- [ ] **Step 3 :** implémenter ; si `cli_covers_requests` existe déjà (J13h fusionné avant), y inscrire 612 et 614–615
  dans la liste « app seulement » (raisons : « assistant de connexion humain », « réglage d'une aide macOS par
  l'humain », « état montré par Réglages > Autorisations ») et 613 sous `nyris slack`. **Amendement (pré-vol J13,
  C9)** : les trois lignes vont dans `APP_ONLY` de `coverage.rs` **et** dans `crates/nyris-cli/tests/app_only.txt` (la
  liste figée que le test compare).
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « CLI : nyris slack ».

### Task 6 : aide `Nyris Messages.app`

**Files :** Create `crates/nyris-messages/{Cargo.toml,Info.plist,src/main.rs,src/dispatch.rs}`,
`crates/nyris-fake-messages/{Cargo.toml,src/main.rs}`, `crates/nyris-runtime/src/helper/{mod.rs,bundle.rs,
channel.rs}`, `crates/nyris-daemon/src/connectors/imessage/{mod.rs,helper.rs}` ; Move la logique de
`crates/nyris-computer/src/{bundle.rs,channel.rs}` dans `nyris-runtime/src/helper/` (les deux fichiers deviennent des
appels paramétrés) ; Modify `Cargo.toml` (membres), `scripts/macos-dev-app.sh`, `scripts/check-tcc-symbols.sh`,
`crates/nyris-daemon/src/computer/{helper.rs,peer.rs}`, `crates/nyris-daemon/tests/tcc_symbols.rs`,
`.github/workflows/ci.yml` ; Test : `#[cfg(test)]` de `helper/*.rs`, `crates/nyris-daemon/tests/imessage.rs`.

**Interfaces :**
- Consumes : `spawn_durable` (J12a) ; `verify_peer` (J12i T2 : chemin + `SecStaticCodeCheckValidity`) ; cache de
  `macos-dev-app.sh` (J12i T2).
- Produces :
  - `nyris_runtime::helper` (macOS) : `pub struct HelperKind { pub bundle: &'static str, pub bin: &'static str, pub
    socket: &'static str }` ; `COMPUTER` (« Nyris Computer Use.app », `nyris-computer`, `run/computer.sock`) et
    `MESSAGES` (« Nyris Messages.app », `nyris-messages`, `run/messages-helper.sock`) ; `bundle::{nyris_app_of(exe,
    kind), nyris_home_of(app), socket_of(home, kind)}` ; `channel::connect(sock, expected_daemon, check_signature:
    bool)` (Messages : `true` : `SecCodeCopyGuestWithAttributes` du pid pair, `SecCodeCheckValidity`, identifiant de
    signature attendu) ; les tests de J12i passent sans changement d'attendu ;
  - `nyris-messages/Info.plist` : `dev.nyris.messages`, « Nyris Messages », `LSUIElement`,
    `NSAppleEventsUsageDescription` (« Nyris Messages lit la discussion avec vous-même choisie et y répond au nom du
    bot. ») ; `main.rs` ne lit ni `argv` ni l'environnement ; arrêt 10 min après la dernière requête ;
  - protocole de l'aide (prost, dans `nyris-runtime`) : `MessagesCall { oneof { Probe {}, ListSelfChats {}, Read {
    SelfChat target; int64 after_rowid; uint32 max; }, Send { SelfChat target; string text; }, SendFile { SelfChat
    target; string cache_name /* nom dans <NYRIS_HOME>/cache/connectors/, sans séparateur */; } } }` → `MessagesReply`
    (aucun champ de chemin ni de requête SQL) ;
  - `macos-dev-app.sh` : construit `Nyris Messages.app` dans `Contents/Helpers/` avec son cache par empreinte (entrées :
    `crates/nyris-messages/**`, `crates/nyris-runtime/src/helper/**`, `crates/nyris-runtime/src/connectors/
    imessage*/**`, extrait de `cargo tree`, `rustc -V`), signée ad hoc `--identifier dev.nyris.messages` ; l'empreinte de
    l'aide de computer use gagne `crates/nyris-runtime/src/helper/**` ;
  - démon `helpers::Helper::new(kind)` (un par genre) ; `imessage::helper` : lancement par `open -n -g -j` à la
    première requête ; `verify_peer` sur le paquet Messages ;
  - `tcc_symbols` : aucun symbole TCC, `AEDeterminePermissionToAutomateTarget` ni `osascript` dans le démon et l'app.
- [ ] **Step 0 :** lire `scripts/macos-dev-app.sh` : identifiant de signature donné à `nyris-daemon` (attendu par
  `channel::connect` de l'aide Messages) ; le noter dans le ledger.
- [ ] **Step 1 : tests rouges** : `nyris_app_of_messages` ; `socket_of_kinds` ; `messages_helper_refuses_other_server`
  (macOS, CI : un serveur de test non signé sur le socket → l'aide sort avec 2) ; `helper_protocol_no_path` (le
  descripteur protobuf de `MessagesCall` n'a aucun champ nommé `path`, `sql`, `query`, `db`) ; `computer_helper_tests_unchanged`
  (suite de J12i verte) ; `no_tcc_outside_helper` étendu.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 nyris_app_of socket_of messages_helper helper_protocol tcc_symbols` → FAIL.
- [ ] **Step 3 :** implémenter ; `scripts/macos-dev-app.sh` lancé une fois (`nice -n 10`).
- [ ] **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy Windows du démon.
- [ ] **Step 5 :** commit « iMessage : aide Nyris Messages.app, plomberie d'aide partagée ».

### Task 7 : lecture de `chat.db` et envoi

**Files :** Create `crates/nyris-runtime/src/connectors/imessage/{mod.rs,chatdb.rs,codec.rs,echo.rs}`,
`crates/nyris-messages/src/{read.rs,send.rs}`, `crates/nyris-daemon/src/connectors/imessage/engine.rs`,
`crates/nyris-runtime/tests/fixtures/chatdb/` (script de création d'une base WAL de fixture, aucune donnée réelle) ;
Test : `#[cfg(test)]` de ces fichiers, `tests/imessage.rs`.

**Interfaces :**
- Consumes : rusqlite ; `engine::inbound`, `Wire`, `output::deliver` (J13f) ; `self_writes` ; fausse aide
  `nyris-fake-messages` (Linux et Windows : rend des lignes en script).
- Produces :
  - `chatdb.rs` (pur sur une connexion) : `pub fn open_snapshot(path: &Path) -> Result<Snapshot, Problem>` (refus si
    `chat.db-wal` ou `chat.db-shm` manque → `Problem::MessagesNotRunning` ; `file:<chemin>?mode=ro` ; `PRAGMA query_only
    = ON; PRAGMA trusted_schema = OFF; PRAGMA busy_timeout = 200; BEGIN` ; identité `dev:ino:birthtime` lue avant et
    après, différente → `Problem::DatabaseChanged`) ; `pub fn verify_chat(db, t: &SelfChat) -> Result<i64, Problem>`
    (prédicat d'Orca : `guid`, `service_name = 'iMessage'`, `style = 45`, une seule ligne, `chat_identifier` =
    adresse canonique, `account_login` vérifié, un seul participant de service iMessage à l'adresse) ; `pub fn
    read_after(db, chat_id, t, after, through, max) -> Vec<Row>` (filtres d'Orca : `associated_message_type = 0`,
    `item_type = 0`, `group_action_type = 0`, `date_edited = 0`, `cache_has_attachments = 0`, `balloon_bundle_id IS
    NULL`, une seule discussion par message, `destination_caller_id` et `account` parmi les adresses ; expéditeur
    iMessage à l'adresse) ;
  - `codec.rs` : `pub fn decode_body(plain: Option<&[u8]>, rich: Option<&[u8]>) -> Option<String>` (cadre typedstream
    `NSString` d'Orca, 256 Kio) ;
  - `echo.rs` : `pub fn digest(key: &[u8; 32], text: &str) -> String` (HMAC-SHA-256 de `text:` + texte normalisé) ;
    `pub const ECHO_TTL_MS: i64 = 180_000;` `PAIR_SKEW_MS: i64 = 1_000;` ; clé dans `<NYRIS_HOME>/run/imessage-echo.key`
    (`0600`, créée au premier envoi) ; une réponse envoyée → `self_writes::record("imessage", "echo:<digest>:<ms>")` ;
    une ligne lue dont le digest est au registre dans la fenêtre → ignorée ; les deux lignes d'un message à soi-même
    (envoi et réception) fusionnées par digest à ± 1 s ;
  - aide `read.rs` : `Read` → `open_snapshot(~/Library/Messages/chat.db)` (dossier de l'utilisateur par `getpwuid`, pas
    par l'environnement), `verify_chat`, `read_after`, `decode_body` ; `send.rs` : `/usr/bin/osascript -e <script
    constant>` (forme d'Orca : vérifie discussion, service, compte activé, identifiant, participant unique, écrit
    `NYRIS_SEND_STARTED` sur stderr avant `send`), JSON (`chatGuid`, `accountId`, `handlePattern`, `text` ou
    `filePath`) sur stdin ; `SendFile` → `filePath` = `<NYRIS_HOME>/cache/connectors/<cache_name>` après refus de tout
    séparateur et de `..` ; erreurs `-1743`/`-1744` → `Problem::AutomationDenied` ; délai dépassé après le marqueur →
    `Problem::DeliveryUnknown` (pas de nouvel essai) ;
  - démon `engine.rs` : boucle toutes les 2 s tant que le connecteur est actif ; curseur `ROWID` dans
    `connectors.cursor` ; lignes → `Inbound { identity: adresse, place: chat_guid, private_candidate: true }` ;
    `Wire` iMessage : pas d'accusé ; `send` par `Send`, 20 par minute au plus (Orca), limite 4 000 signes par message.
- [ ] **Step 1 : tests rouges** : runtime (base de fixture WAL créée par le test sous un `HOME` temporaire, aucune
  donnée réelle) : `wal_reader_creates_nothing` (liste des fichiers du dossier identique avant et après) ;
  `no_shm_waits` ; `snapshot_identity_checked` (fichier remplacé pendant la lecture → `DatabaseChanged`) ;
  `imessage_verified_chat` (SMS au même numéro, discussion à deux participants, autre compte, tapback, message modifié,
  pièce jointe → ignorés) ; `decode_attributed_body` (cadre de fixture) ; `echo_paired` (réponse envoyée relue →
  ignorée ; même texte écrit par le propriétaire 5 min après → traité) ; `send_text_on_stdin_only` (le script est une
  constante ; un texte `"; do shell script "x` part sur stdin, l'argument `-e` ne change pas) ; `send_file_outside_cache_refused`
  ; `tests/imessage.rs` (fausse aide) : `imessage_turn_and_reply`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 wal_reader no_shm snapshot_identity imessage_ decode_attributed echo_paired send_text send_file` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (modules iMessage sous `cfg(target_os = "macos")`, fausse aide
  partout).
- [ ] **Step 5 :** commit « iMessage : lecture vérifiée de chat.db, envoi par AppleScript constant ».

### Task 8 : autorisations dans la page de J12i, surveillance de TCC, Messages toujours refusée

**Files :** Modify `crates/nyris-messages/src/{dispatch.rs,main.rs}`, `crates/nyris-daemon/src/connectors/imessage/
mod.rs`, `crates/nyris-app/src/settings_window/computer.rs` (J12i T3), `crates/nyris-app/src/setup_guide.rs`,
`crates/nyris-runtime/src/computer/refused.rs` (J12i T4) et son instantané ; Test : `#[cfg(test)]` de ces fichiers,
`tests/imessage.rs`.

**Interfaces :**
- Consumes : page « Autorisations » (J12i T3 : sondage de 2 s pendant que la page est ouverte, URL « Ouvrir les
  Réglages ») ; `refused` et `refused_list_frozen` (J12i T4 : « un ajout passe par une version »).
- Produces :
  - aide : `Probe` → `full_disk` (ouverture en lecture de `~/Library/Messages/chat.db` : `EPERM` → faux), `automation`
    (`AEDeterminePermissionToAutomateTarget` sur `com.apple.MobileSMS`, sans demander), `messages_running` ;
    `ListSelfChats` (discussions `style = 45` à un participant égal à l'un des comptes iMessage) ;
  - `imessage_setup` (geste humain) : sans discussion choisie → `IMessageState.candidates` ; avec → `verify_chat` par
    l'aide, puis un envoi d'essai d'AppleScript sans message (`tell application "Messages" to get name`) qui fait
    apparaître la demande d'Automatisation pendant que l'humain est là ; écrit `imessage_*` dans `ConnectorConfig` par
    `connector_set` ; `imessage_status` ; changements → `ConnectorsChanged` ;
  - page « Autorisations » : lignes « Nyris Messages : accès complet au disque » (état, « Ouvrir les Réglages » vers
    `x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles`) et « Nyris Messages : automatisation de
    Messages » (`…?Privacy_Automation`) ; le texte « Full Disk Access n'est pas demandé » de J12i devient « L'accès complet
    au disque n'est demandé que pour Nyris Messages, si vous connectez iMessage » ; `setup_guide.rs` : mêmes lignes ;
  - `refused` : `com.apple.MobileSMS` ajouté (`dev.nyris.*` couvre déjà l'aide) ; version de la liste incrémentée,
    instantané de `refused_list_frozen` mis à jour.
    **Amendement (pré-vol J13, C15)** : `refused.rs` de J12i compare l'identifiant, le nom d'exécutable et le nom
    affiché : ajouter `com.apple.MobileSMS` avec l'exécutable `Messages` et le nom « Messages » (raison `messages`),
    et pour l'aide l'exécutable `nyris-messages` et le nom « Nyris Messages » (raison `nyris`) ; `messages_always_refused`
    couvre une copie renommée ou ré-identifiée ; J12i n'a pas de numéro de version de la liste : seul l'instantané
    change. La raison neuve `messages` reçoit son libellé français (« Messages ») là où J12i traduit les raisons.
- [ ] **Step 1 : tests rouges** : `messages_always_refused` (`com.apple.MobileSMS` et `dev.nyris.messages` →
  `app_denied`) ; `refused_list_frozen` (nouvel instantané, version + 1) ; `imessage_setup_human_only` ;
  `imessage_setup_lists_candidates` (fausse aide) ; app : `permissions_page_messages_lines`,
  `full_disk_text_updated`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-app -- --test-threads=3 messages_always_refused refused_list_frozen imessage_setup permissions_page_messages
  full_disk_text` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « iMessage : autorisations, Messages refusée au computer use ».

### Task 9 : cartes Slack et iMessage dans l'app

**Files :** Modify `crates/nyris-app/src/bots/connectors.rs` (J13f), `crates/nyris-daemon/src/bots/connectors.rs`
(J13d : `bot_connectors`), `crates/nyris-app/src/commands.rs` ; Test : `#[cfg(test)]` de `connectors.rs`, `tests/slack.rs`.

**Interfaces :**
- Consumes : requêtes 612–615 ; `connector_set`, `connector_pair_code`, `connector_test` (J13f) ; `avatar_get`.
- Produces :
  - carte Slack : « Créer l'application Slack » (ouvre `SlackManifestResult.url`), étapes numérotées (installer dans
    l'espace, créer un jeton d'application `connections:write`, `umask 077`, deux fichiers proposés
    `<NYRIS_HOME>/secrets/NYRIS_SLACK_<POIGNÉE>_BOT` et `…_APP`), « Connecter » (confirmation qui nomme les deux
    fichiers et `slack.com`), code `pair`, « Vérifier », état, dernier contact, note « mentions perdues pendant
    l'absence », « Télécharger l'image du bot » (icône à poser à la main dans Slack) ;
  - carte iMessage (macOS) : assistant « Connecter iMessage » : 1. accès complet au disque pour Nyris Messages (état
    vivant, bouton Réglages) ; 2. ouvrir Messages ; 3. choisir la discussion avec vous-même (candidats) ; 4. accepter
    la demande d'Automatisation ; état, dernier contact ; absente hors macOS ou sans `CAP_CONNECTORS_IMESSAGE` ;
  - `bot_connectors` gagne Slack (`acts_as` = `@<bot>`) et iMessage (`acts_as` = l'adresse).
- [ ] **Step 1 : tests rouges** : `slack_card_steps` ; `imessage_card_hidden_off_macos` ; `imessage_wizard_order` ;
  `bot_connectors_lists_slack_imessage`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 slack_card imessage_card imessage_wizard bot_connectors_lists` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon. **Amendement (pré-vol J13, C19)** : `every_command_is_wired`
  (J8c) recompté pour les commandes neuves de `commands.rs`.
- [ ] **Step 5 :** commit « app : cartes Slack et iMessage ».

### Task 10 : bout en bout ; goldens de J13 et étiquette pour les téléphones si J13h est déjà fusionné

**Files :** Modify `crates/nyris-daemon/tests/{slack.rs,imessage.rs}`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` ;
si J13h est fusionné : `crates/nyris-daemon/tests/goldens.rs` (J11f), `crates/nyris-link/goldens/*.json`,
`crates/nyris-app/src/approval_cards.rs` (`card_texts_golden`, J12l) ; Test : ces fichiers.

**Interfaces :**
- Consumes : tout ce qui précède ; goldens de J11f et J12l.
- Produces :
  - `slack_end_to_end` (faux serveur WebSocket, faux `curl` : connexion, appairage, mention dans un canal → tour, réponse
    dans le fil ; coupure, message direct manqué relu ; `nyris slack post` d'un secret → retenu) ; `imessage_end_to_end`
    (fausse aide : message du propriétaire → tour avec `MEMORY.md`, réponse envoyée, écho ignoré) ;
  - **goldens et étiquette** (règle : le second fusionné de J13g et J13h les pose) : si `git log --oneline j3-projets`
    contient la fusion de J13h, `goldens.rs` gagne une paire requête et réponse pour **chaque variante consommée par
    les écrans de J13i** (liste des Consumes de ses tâches 2 à 6, relue avant d'écrire : automatisations et leurs
    exécutions, `trigger_options`, `schedule_preview`, `needs_you_*`, `outbound_hold_answer`, accords par preuve
    (`automation_grant`, `bot_grant`, `workflow_grant`, `bot_access_add`, `connector_set`), bots et éléments,
    `avatar_get`, suggestions, mémoire, salles, `bot_import_sources|apply`, connecteurs et `connector_pair_code`,
    workflows et leurs exécutions, `orch_task_list`, `orch_gate_resolve` d'une porte de workflow, triage) et
    `card_texts.json` les genres de carte de J13 ; à la fusion : étiquette annotée `link-v1.4` (« proto/ et goldens de J13 pour les apps mobiles :
    automatisations, bots, salles, connecteurs, workflows, triage »), poussée ; sinon, rien ici (J13h T9 le fait) ;
  - table ci-dessous.
- [ ] **Step 0 :** `git tag -l 'link-v*'` : `link-v1.4` libre (sinon la suivante, notée dans J13i et J13j par un
  amendement) ; J13h fusionné ou non (décide de la deuxième puce).
  **Amendement (pré-vol J13, C8)** : la deuxième puce se décide **à la fusion**, pas seulement ici : après le rebasage
  sur `j3-projets` et avant de fusionner, relire `git log` ; si J13h est fusionné et que les goldens de J13 manquent,
  les écrire (liste ci-dessus), relancer leur test, puis fusionner et poser `link-v1.4`. Les deux plans peuvent
  atteindre leur dernière tâche avant que l'autre fusionne.
- [ ] **Step 1 :** tests rouges `slack_end_to_end`, `imessage_end_to_end` (et goldens écrits par le test, relus par
  `git diff --exit-code` en CI, si la deuxième puce s'applique).
- [ ] **Step 2 :** implémenter les manques ; `features.md` ; notices (Orca : fichiers iMessage et Slack ajoutés).
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-computer -p nyris-fake-messages`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace --
  --test-threads=3`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`, clippy Windows du démon,
  `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13g : bout en bout, features.md » ; à la fusion, si J13h l'est déjà : étiquette `link-v1.4`.

## `docs/features.md` : lignes de J13g

| Ligne | Après J13g | Tâche |
|---|---|---|
| 748 Slack | `[x]` « une application par bot par manifeste, Socket Mode sans service, relecture de 24 h, lire, poster, réagir, épingler, canevas, listes, planifiés (J13g) ; `[cloud]` tranché » | 2–5, 9 |
| 752 iMessage | `[x]` « discussion avec soi-même, aide `Nyris Messages.app`, prédicat d'Orca, échos appariés (J13g) » | 6–9 |
| 468 `slack …` | `[x]` « `find|check|read|post|attach|react|pin|canvas|list|scheduled|edit|delete` (J13g) » | 5 |
| 722 autorisations macOS | `[x]` « accès complet au disque donné à la seule aide `Nyris Messages.app`, Automatisation de Messages, surveillance de TCC (J13g) » (avec J12i) | 8 |
| 696 contrats des connecteurs | `[x]` « `connectors.proto` : Slack, iMessage (J13g) » (avec J13f) (**Amendement (pré-vol J13, C7)** : « `bots.proto`, sections J13f et J13g ») | 1 |
| 738 bots | `[x]` « connecteurs Slack et iMessage (J13g) » (avec J13d, J13e, J13f) | 10 |

## Reports

| Sujet | Plan |
|---|---|
| Goldens de J13 et `link-v1.4`, si J13g fusionne avant J13h | J13h T9 |
| Variantes 612–617 dans `cli_covers_requests`, si J13g fusionne avant J13h | J13h T8 (même liste que la tâche 5 ci-dessus) |
| Cartes Slack et iMessage sur le téléphone : lecture de l'état seulement ; connexion → J14 (assistants sur l'ordinateur) | J13i, J13j T4 |
| Lecture de `attributedBody` sur macOS 27 et absence de fichier créé dans `~/Library/Messages/` : vérification manuelle du propriétaire | propriétaire |

## Self-review

- **Couverture de la spec** : §5.21 manifeste, propriétaire → 2 ; connexion, enveloppes → 3 ; manqué, Web API → 4 ;
  `nyris slack` → 5 ; avatar → 4, 9 ; §5.22 aide, durcissement → 6 ; lecture, discussion vérifiée, échos, envoi → 7 ;
  autorisations, règles → 8 ; §5.23 Slack → 4 ; §5.24 → 4 ; §5.31 `slack` → 5 ; §5.33 J13g → 1 ; §6
  `slack_socket_mode` 3, `identity_spoofing` Slack 3 et iMessage 7, `slack read --json` 5.
- **Scan des étapes** : dépendances vérifiées au Step 0 de la tâche 1 avec arrêt ; chaque tâche a tests rouges,
  commande filtrée, commit.
- **Types** : `SlackManifestResult`, `SlackResult`, `IMessageState`, `SelfChat` (1) ; `manifest` (2) ;
  `socket_host_ok`, `Envelope`, `keep_event` (3) ; `OPS` (5) ; `HelperKind`, `MessagesCall` (6) ; `open_snapshot`,
  `verify_chat`, `read_after`, `decode_body`, `digest` (7) — chacun défini une fois.
- **Review Focus** : 1 → `slack_host_check`, `slack_test_ws_debug_only` (3) ; 2 → `slack_identity` (3),
  `imessage_verified_chat` (7) ; 3 → `messages_helper_refuses_other_server`, `helper_protocol_no_path` (6),
  `send_text_on_stdin_only` (7) ; 4 → `wal_reader_creates_nothing`, `snapshot_identity_checked`, `echo_paired` (7) ; 5 →
  `messages_always_refused`, `refused_list_frozen` (8).
- **Proportion** : dix tâches pour deux services et une aide macOS ; aucun crate neuf au lock ; plomberie d'aide
  partagée plutôt que copiée.
