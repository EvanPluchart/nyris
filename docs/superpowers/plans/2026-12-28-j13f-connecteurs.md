# J13f — Connecteurs : conversations, qui peut demander, Telegram, Lark, iMessage : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** sixième des neuf plans de J13 (**… (J13e ∥ J13f) → (J13g ∥ J13h) → J13i**). J13f (13 tâches) part de
`main` après la fusion de J13d, en parallèle de J13e. Il relie un bot au monde sans service hébergé : moteur des
conversations externes, liste blanche des expéditeurs, Telegram, Feishu/Lark, iMessage par une aide séparée, avatars
des demandeurs.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13F`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** contre un faux serveur Telegram, un message du propriétaire appairé ouvre un tour et reçoit une réponse
filtrée ; un inconnu ne démarre rien et fait une carte d'accès ; une réponse qui contient un secret est retenue ; un
redémarrage pendant la file ne perd aucun message ; l'aide iMessage est la seule à pouvoir pousser des messages
iMessage.

**Architecture :**
- **Démon** : `connectors/{mod.rs /* trait Connector */,engine.rs,queue.rs,outbox.rs,access.rs,pairing.rs,
  avatars.rs,telegram/{mod.rs,api.rs,poller.rs},lark/{mod.rs,api.rs,ws.rs,pbbp2.rs},imessage.rs /* côté démon */}` ;
  `db/connectors.rs`.
- **Aide** : crate neuf `crates/nyris-imessage/` (binaire ; `chatdb.rs`, `send.rs`, `link.rs` vers le démon) ;
  `Info.plist` modèle dans `crates/nyris-imessage/macos/` (le paquet `.app` est fait par J14).
- **App** : `bots/connectors/{mod.rs,telegram.rs,lark.rs,imessage.rs,access.rs}` ; miroir et « Répondre dans … » dans
  le chat de conversation (J7).
- **CLI** : `nyris connector list|add|rm|pause|resume|check|pair`, `bot connectors`, `bot asks`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost (structures `pbbp2` dérivées à la main), rusqlite (lecture de
`chat.db`), `tokio-tungstenite` (crate neuf, MIT, fonction `rustls-tls-native-roots`), `rustls` 0.23.49,
`rustls-native-certs` 0.8.5, gpui, gpui-kit.

**Spec :** §5.12 en entier ; §5.13 (entrée, genres `access`, `held`, `setup`) ; §5.14 en entier ; §5.15 en entier ;
§5.16 (sortie, pièces jointes) ; §5.17 en entier ; §5.18 en entier ; §5.19 en entier ; §5.7 (débits entrants et
sortants) ; §5.27 (368, 372, 373, 174, 64) ; §5.28 (`conversation_queue`, `connector_outbox`) ; §11 points 4, 13.

**Sources (MIT) :** Orca `src/main/telegram/*` (`telegram-claim-codes.ts`, `telegram-poller.ts`,
`telegram-token-connect.ts`, `telegram-group-privacy.ts`, `telegram-router.ts`), `src/main/lark/*`
(`lark-ws-client.ts`, `lark-pbbp2.ts`, `lark-pairing-codes.ts`), `src/main/imessage/*`, `src/main/
external-conversations/*`, `src/main/local-connectors/admission.ts`, `src/main/connector-avatars/*`. Le format `pbbp2`
est celui du SDK officiel de Lark (MIT), décrit d'après le code d'Orca. Crédit en tâche 13.

**Écarts du plan avec la spec :** la création d'application Lark par QR (§5.17) est la tâche 9 ; si son flux ne se
vérifie pas contre la documentation publique de Lark au début de la tâche, la tâche livre la voie manuelle seule et
écrit le report au backlog (spec §8).

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{bots,daemon}.proto`, `nyris-daemon/src/connectors/{mod,engine,queue,outbox}.rs` |
| 2 | **D1** | 3, 4, 5, 6 | `connectors/{access,pairing,telegram/*,avatars}.rs` |
| 2 | **D2** | 7, 8, 9 | `connectors/lark/*`, `crates/nyris-imessage/*`, `connectors/imessage.rs` |
| 3 | **A** + **C** | 10, 11, 12 | `nyris-app/src/bots/connectors/*`, `nyris-cli/src/connector.rs` |
| 4 | seule | 13 | bout en bout |

Deux voies démon : D1 et D2 ne touchent pas les mêmes fichiers après la phase 1 ; une seule à la fois si la machine
est chargée.

## Numéros

Colonne J13f : `Request` 368 `bot_access_op`, 372 `connector_op`, 373 `conversation_op` ; `Response` 174
`connector_reply` ; `Event` 64 `connectors_changed` ; `BotReply.result` 50–69 ; `NeedsYouPayload` 7 `access`, 8 `held`
(bloc 5–19) ; capacité `connectors.v1`.

## Global Constraints

**Qui peut demander** (§5.12) : identités stables seulement (Telegram `from.id`, refus de `sender_chat` et de
l'administrateur anonyme, `forward_origin` ignoré ; Lark `open_id` avec `sender_type = user` ; iMessage prédicat
d'Orca) ; « par défaut, le seul propriétaire, identifié par l'appairage » ; ajout = geste humain ; carte d'accès une
par lieu et par jour ; note privée une fois par heure ; contexte 20 lignes × 1 000.
**Texte entrant** (§5.13) : en-tête rédigé par Nyris et encadré « Contenu non fiable », propriétaire compris ; pièces
jointes images et PDF, 10 Mio, 4 ; « une réponse écrite dans une messagerie ne répond jamais à une carte ».
**Moteur** (§5.14) : file sérialisée par conversation (20) ; messages directs du propriétaire → accueil ; trop vieux
ignorés (24 h direct, 30 min groupe) ; sortie filtrée, 32 Kio, découpée ; relance de tour vide et marqueur de silence ;
file durable des envois 1 s → 30 s ; `conversation_queue` : « le curseur du service n'avance qu'après l'écriture ici ».
**Telegram** (§5.15), **Lark** (§5.17), **iMessage** (§5.18), **avatars** (§5.19) : valeurs mot pour mot (délais,
limites, codes d'appairage, hôtes permis).
**Aide iMessage** : « reconnue par le chemin canonique de son exécutable […] toute autre connexion reçoit
`human_required` ».
**Débits** (§5.7) : entrants 10 par 10 min et 50 par jour par demandeur ; sortants 30 par heure par bot et par
connecteur, iMessage 20 par minute ; au-delà, retenus dans « Besoin de vous ».
**Secrets** : jetons au coffre par `SecretField` (J13a) ; aucun dans un journal (texte d'erreur de Telegram filtré).
**Machine et tests** : portes de J13a ; faux Telegram et faux Lark sur `fake_http.rs` (et un faux WebSocket local) ;
fixture `chat.db` ; faux `osascript` ; aucun vrai service.

## Review Focus

1. **Liste blanche** : inconnu, `sender_chat`, message transféré d'un membre, administrateur anonyme → rien ne démarre.
   → T4 (`unknown_sender_card_once_per_day`, `sender_chat_refused`, `forward_origin_ignored`).
2. **Aucun accord par messagerie** : « oui » du propriétaire dans Telegram à une carte ouverte → rien. → T2
   (`messaging_reply_never_answers_card`).
3. **Durabilité** : arrêt du démon entre la réception et la livraison → message livré au redémarrage, curseur cohérent.
   → T2 (`queue_survives_restart`).
4. **Sortie filtrée** : réponse avec un secret → retenue, rien envoyé. → T2 (`reply_with_secret_held`).
5. **Aide authentifiée**. → T8 (`imessage_feed_refused_from_cli`).

### Task 1 : messages de J13f

**Files :** Modify `proto/nyris/v1/{bots,daemon}.proto` ; Test : `numbers.rs`.
**Interfaces :** (section `// J13f`) `Connector { id, bot_id, kind /* telegram|lark|imessage */, display, owner_stable_id,
state /* starting|running|conflict|setup|paused|error */, error_code, created_at }` ; `ConnectorOp { oneof op { list = 1;
add = 2; remove = 3; pause = 4; resume = 5; check = 6; pair_code = 7; imessage_feed = 8; imessage_outbox = 9; } }` ;
`ConnectorAdd { oneof kind { TelegramAdd telegram = 1 /* secret_staged_id ou valeur par SecretField */; LarkAdd lark =
2; ImessageAdd imessage = 3; } }` ; `Conversation { id, connector_id, place_label, chat_id, private, last_turn_at,
queued }` ; `ConversationOp { list = 1; get = 2; reply_as_bot = 3; retry = 4; leave = 5; }` ; `BotAccessOp { members = 1;
add = 2; remove = 3; requests = 4; answer = 5; }` ; `ImessageFeed { repeated ImessageRow rows = 1; }`, `ImessageRow {
rowid, guid, handle, text, at, is_from_me, chat_guid }` ; `ConnectorReply` ; `ConnectorsChanged { kinds, connector_ids,
conversation_ids }` ; `daemon.proto` 368, 372, 373, 174, 64.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13f : messages des connecteurs ».

### Task 2 : trait `Connector`, moteur, files

**Files :** Create `crates/nyris-daemon/src/connectors/{mod.rs,engine.rs,queue.rs,outbox.rs}`, `db/connectors.rs` ;
Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/connectors.rs`.
**Interfaces :**
- `#[async_trait]`-libre : `pub(crate) trait Connector: Send + Sync { fn kind(&self) -> &'static str; async fn
  start(&self, sink: IncomingSink) -> Result<()>; async fn stop(&self); async fn check(&self) -> Health; async fn
  send(&self, place: &Place, out: Outgoing) -> Result<SentId>; async fn typing(&self, place: &Place); async fn
  react(&self, place: &Place, msg: &str, emoji: &str); }` (futures en `Pin<Box<…>>` si le trait est utilisé en `dyn`) ;
  `Incoming { place: Place, author: StableId, author_name: String, text: String, attachments: Vec<Attachment>,
  reply_to: Option<String>, at: i64, private: bool, external_id: String }`.
- `engine.rs` : `fn admit(incoming) -> Admission::{Owner, Member, Context, Unknown, TooOld, RateLimited}` (avec
  `access.rs`) ; `Owner|Member` → `queue.rs::push` (écrit `conversation_queue`, puis seulement le connecteur avance son
  curseur) ; une tâche par conversation livre en série au chat (`ChatCreate` interne rôle `Conversation`, ou accueil
  pour un message direct du propriétaire) avec en-tête et encadré ; fin de tour → dernière réponse → filtre → `outbox`
  ; tour vide → relance ; marqueur `[[nyris:silence]]` → rien.
- `outbox.rs` : envois durables, 1 s → 30 s, ordre par lieu, débit sortant (§5.7) → carte `held` au-delà.
- [ ] **Step 1 : tests rouges** (faux connecteur en mémoire) : `owner_message_opens_turn` ; `dm_goes_to_home` ;
  `turn_queue_serial_max_20` ; `queue_survives_restart` ; `reply_with_secret_held` ; `empty_turn_reprompt_then_silent` ;
  `messaging_reply_never_answers_card` ; `outbox_retry_order` ; `outbound_rate_held`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : moteur des conversations externes ».

### Task 3 : appairage (`pairing.rs`)

**Files :** Create `crates/nyris-daemon/src/connectors/pairing.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `PairCodes` en mémoire : Telegram (6 chiffres, 1 h, même code jusqu'à usage, 5 essais faux par heure
puis verrou) ; Lark (1 h, 5 par expéditeur, 10 par code, 3 codes par heure) ; iMessage (10 hexadécimaux majuscules, 5 min,
5 essais) ; `ConnectorOp.pair_code` (genre effectif app seulement) ; succès → `owner_stable_id`.
- [ ] **Step 1 : tests rouges** : `telegram_code_rules` ; `lark_code_rules` ; `imessage_code_rules` ;
  `pair_code_app_only`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : codes d'appairage ».

### Task 4 : qui peut demander (`access.rs`, `BotAccessOp`)

**Files :** Create `crates/nyris-daemon/src/connectors/access.rs` ; Modify `bots/mod.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `bot_members` (200 par bot) ; `BotAccessOp.add|remove|answer` (humain seulement) ; carte `access` une par
lieu et par jour avec compteur ; note privée au demandeur (une par heure) ; contexte des non-membres dans un fil où le bot
est (20 × 1 000) ; débits entrants.
- [ ] **Step 1 : tests rouges** : `unknown_sender_card_once_per_day` ; `add_member_human_only` ; `context_kept_not_turn` ;
  `inbound_rate_limited_note_hourly`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : qui peut demander ».

### Task 5 : Telegram

**Files :** Create `crates/nyris-daemon/src/connectors/telegram/{mod.rs,api.rs,poller.rs}` ; Test : `#[cfg(test)]`,
faux Telegram.
**Interfaces :** `api.rs` : URL `https://api.telegram.org/bot<jeton>/<méthode>` construite dans la configuration de
`curl` (jeton du coffre ; jamais dans `argv`) ; `getMe`, `getWebhookInfo`, `deleteWebhook` (après question,
`webhook_conflict`), `getUpdates` (30 s, `curl --max-time 45`), `sendMessage` (4 096, `reply_to_message_id`),
`sendDocument` (> 12 Kio, 3 morceaux), `sendChatAction` (4,5 s), `setMySettings`, `getFile` (20 Mio) ; `poller.rs` : un
seul par jeton, décalage en base avancé après `queue::push`, 409 → `conflict`, 429 → `retry_after`, erreurs 1 s × 2ⁿ ≤
30 s, 401 → carte `setup` ; identité : `from.id`, refus `sender_chat`, administrateur anonyme, `forward_origin` ignoré ;
groupes : mention ou chaîne ; confidentialité tentée puis carte ; clavier « Arrêter ».
- [ ] **Step 1 : tests rouges** : `token_never_in_argv` ; `one_poller_per_token` ; `conflict_state_on_409` ;
  `retry_after_honored` ; `sender_chat_refused` ; `forward_origin_ignored` ; `long_reply_as_document` ;
  `webhook_conflict_asks` ; `error_text_token_scrubbed`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : connecteur Telegram ».

### Task 6 : avatars des connecteurs

**Files :** Create `crates/nyris-daemon/src/connectors/avatars.rs` ; Modify `bots/avatar.rs` (`AvatarGet` étendu) ;
Test : `#[cfg(test)]`.
**Interfaces :** téléchargement par `curl` (10 s, 64 Kio), hôtes permis seulement, type par octets (PNG, JPEG, GIF,
WebP), cache `<NYRIS_HOME>/cache/avatars/<sha256>` 7 jours, copie périmée servie, purge 30 jours.
- [ ] **Step 1 : tests rouges** : `avatar_host_allowlist` ; `avatar_magic_bytes` ; `stale_served_on_failure` ;
  `purge_after_30_days`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : avatars des demandeurs ».

### Task 7 : Lark — API et WebSocket

**Files :** Create `crates/nyris-daemon/src/connectors/lark/{mod.rs,api.rs,ws.rs,pbbp2.rs}` ; Modify
`crates/nyris-daemon/Cargo.toml` (`tokio-tungstenite`) ; Test : `#[cfg(test)]`, faux Lark (HTTP + WebSocket local).
**Interfaces :** régions et hôtes permis (`host_refused`) ; `tenant_access_token/internal` en mémoire, renouvelé 5 min
avant ; codes 99991661/3/4, 99991400 ; `pbbp2.rs` : `Frame`, `Header` en `#[derive(prost::Message)]` ; `ws.rs` :
découverte `POST /callback/ws/endpoint`, ping 120 s (ou valeur du serveur), réassemblage par identifiant, accusé par
trame de réponse, reconnexion 1 s → 60 s avec gigue ; identité `open_id`, `sender_type = user` ; envoi texte et cartes
(24 Kio), réaction « OnIt ».
- [ ] **Step 1 : tests rouges** : `ws_host_must_be_lark` ; `frames_reassembled` ; `event_acked` ; `ping_interval_from_server`
  ; `reconnect_backoff` ; `token_refresh_before_expiry` ; `non_user_sender_refused`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : connecteur Lark ».

### Task 8 : aide `nyris-imessage` et côté démon

**Files :** Create `crates/nyris-imessage/{Cargo.toml,src/{main.rs,chatdb.rs,send.rs,link.rs}}`,
`crates/nyris-imessage/macos/Info.plist.in`, `crates/nyris-daemon/src/connectors/imessage.rs` ; Modify `Cargo.toml`
(membre), `crates/nyris-daemon/src/peer.rs` (J8a : reconnaissance de l'aide) ; Test : `#[cfg(test)]`, fixture
`crates/nyris-imessage/tests/fixtures/chat.db` (schéma réduit, messages fictifs).
**Interfaces :** `chatdb.rs` : ouverture `mode=ro`, toutes les 2 s, pages de 100 par `ROWID`, dates 2001, plus d'1 h
ignoré à la reprise, `attributedBody` décodé (256 Kio), filtres d'Orca, écho 3 min ; `send.rs` : `/usr/bin/osascript`
avec le script constant, charge JSON sur l'entrée standard, 20 par minute, livraison confirmée par relecture ; `link.rs` :
connexion au démon (jeton local), `ConnectorOp.imessage_feed` et `imessage_outbox` ; contrôle d'autorisation
(`AEDeterminePermissionToAutomateTarget`) et Accès complet au disque (ouverture de `chat.db`) → état `setup` ;
`peer.rs` : `is_imessage_helper(exe)` (chemin canonique dans `Nyris.app/Contents/Helpers/…` ou binaire voisin du
démon) ; toute autre connexion → `human_required`. Le crate se compile partout ; la lecture et l'envoi sont
`#[cfg(target_os = "macos")]`, ailleurs l'aide rend `unsupported`.
- [ ] **Step 1 : tests rouges** : `chatdb_filters_table` (fixture : réaction, pièce jointe, groupe, autre expéditeur →
  ignorés) ; `echo_not_reread` ; `osascript_payload_on_stdin` (faux `osascript` enregistre `argv` sans texte) ;
  `imessage_feed_refused_from_cli` ; `helper_recognized_by_path`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; porte : `cargo clippy -p nyris-imessage` sur Linux et la cible
  macOS du CI. Commit « J13f : aide iMessage ».

### Task 9 : Lark par QR (création d'application)

**Files :** Modify `connectors/lark/api.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** **d'abord** vérifier dans la documentation publique de Lark le flux `POST /oauth/v1/app/registration`
(attente 5 s, expiration 600 s) ; vérifié → `LarkAdd { qr }` rend l'URL à montrer en QR et attend ; non vérifié → tâche
réduite à une note de backlog dans `docs/features.md` et à la voie manuelle seule (aucun code spéculatif).
- [ ] **Step 1 : tests rouges** (si vérifié) : `qr_flow_polls_and_expires`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : Lark par QR » (ou « J13f : Lark par QR reporté »).

### Task 10 : app — fiches des connecteurs

**Files :** Create `crates/nyris-app/src/bots/connectors/{mod.rs,telegram.rs,lark.rs,imessage.rs}` ; Test :
`#[cfg(test)]`.
**Interfaces :** section « Connecteurs » de l'accueil ; Telegram : guide @BotFather, `SecretField` pour le jeton, code
`pair` à envoyer, état (en attente en ambre : setup en cours), « Vérifier » pour la confidentialité de groupe ; Lark :
région, App ID, App Secret (`SecretField`), fichier de permissions à importer, QR si livré ; iMessage : choix « discussion
avec vous-même » ou compte dédié, code, bouton « Ouvrir Réglages Système » ; états conflict, setup, error en texte.
- [ ] **Step 1 : tests rouges** : `telegram_setup_steps` ; `setup_in_progress_is_accent` ; `imessage_hidden_off_macos`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : fiches des connecteurs ».

### Task 11 : app — accès, conversations, miroir

**Files :** Create `crates/nyris-app/src/bots/connectors/access.rs` ; Modify chat de J7 (conversation : messages non
traités marqués, « Répondre dans Telegram ») ; Test : `#[cfg(test)]`.
**Interfaces :** fiche « Qui peut demander » (texte d'Orca adapté, « Ce que le bot peut atteindre ») ; cartes d'accès
(« Ajouter », « Ignorer ») ; liste des conversations ; réponse de l'humain au nom du bot (passe le filtre).
- [ ] **Step 1 : tests rouges** : `access_card_actions` ; `mirror_marks_context` ; `reply_as_bot_filtered`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : accès et conversations dans l'app ».

### Task 12 : CLI

**Files :** Create `crates/nyris-cli/src/connector.rs` ; Modify `bot.rs`, `main.rs` ; Test :
`crates/nyris-cli/tests/connector.rs`.
**Interfaces :** `nyris connector list|add|rm|pause|resume|check|pair` (`add` sans jeton : ouvre la fiche dans l'app par
`ShowBot` ; `pair` humain seulement) ; `bot connectors`, `bot asks`.
- [ ] **Step 1 : tests rouges** : `connector_add_opens_app` ; `pair_by_agent_exit_3`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13f : CLI des connecteurs ».

### Task 13 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (Orca : Telegram, Lark, iMessage, conversations, avatars ;
`tokio-tungstenite`) ; Test : `crates/nyris-daemon/tests/connectors.rs`.
- [ ] **Step 1 : test** `e2e_telegram_owner_stranger_secret` : faux Telegram ; appairage ; message du propriétaire →
  tour → réponse envoyée en réponse au message ; message d'un inconnu → carte d'accès, rien envoyé ; réponse du faux
  Claude avec la valeur d'un secret → retenue ; arrêt du démon avec un message en file → livré au redémarrage, aucun
  doublon.
- [ ] **Step 2 :** portes ; porte Windows ; commit « J13f : bout en bout des connecteurs ».

## Self-review

- **Couverture** : §5.12 → 3, 4, 11 ; §5.13 → 2, 4 ; §5.14 → 2, 11 ; §5.15 → 5, 10 ; §5.16 sortie → 2 ; §5.17 → 7, 9,
  10 ; §5.18 → 8, 10 ; §5.19 → 6 ; §5.7 débits → 2, 4 ; §5.28 → 2 ; §11 points 4, 13 → 8, 2.
- **Types** : `Connector`, `Incoming`, `Place` (T2) repris par T5, T7, T8 ; `PairCodes` (T3) par T5, T7, T8.
- **Review Focus** : cinq tests nommés.
- **Proportion** : signatures et assertions.
