# J11c — Notifications et présence : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** quatrième plan de J11 (spec §7), **après la fusion de J11a2, en parallèle de J11b** (un agent lourd
chacun). Il pose l'envoi de notifications du démon vers les téléphones sans compte ni passerelle : UnifiedPush chiffré
pour Android, sujet ntfy générique pour iOS, par l'appel `curl` gardé de J10 ; la présence de l'app de bureau ; les
filtres par machine ; le retrait synchronisé ; « Classer » et « Plus tard ». Ensuite : J11d ∥ J11e.

**Goal :** à la fin de J11c, un appareil enregistré reçoit, par le faux `curl` des tests, une notification chiffrée
déchiffrable par sa seule clé (Android) ou un texte générique sans nom de machine avec un lien opaque (iOS) quand un
agent finit ou attend, seulement si aucune app de bureau n'est présente ; la notification est retirée quand
l'attention est levée ailleurs ; « Classer » et « Plus tard » sont idempotents et partagés.

**Architecture :**
- **Protocole** : section `// J11c` de `link.proto` ; capacité `notify.v1` (`CAP_NOTIFY`) ; champs 20–24 de `Device`
  et 120–121 d'`ActivityEvent` (table de J11a1).
- **Démon** : module neuf `crates/nyris-daemon/src/notify/{mod.rs,register.rs,queue.rs,android.rs,ntfy.rs,presence.rs,
  attention.rs}` ; `trackers/curl.rs` (J10e) gagne un appel sans jeton ; `link/devices.rs` (J11a2) efface les `notify_*`
  à la révocation (déjà) et arrête la file de l'appareil.
- **App** : `crates/nyris-app/src/presence.rs` (présence de la fenêtre), page Activité de J10c (« Classés », « Plus
  tard »), colonne « Notifications » de Réglages > Appareils.
- **Pas de nouveau client HTTP** : la première requête HTTP sortante du démon hors des tickets passe par le même `curl`
  (spec §5.21).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0` ; `chacha20poly1305` (déjà au
lock par `snow` ; devient direct, feature `alloc` — XChaCha20-Poly1305), `hkdf`, `sha2`, `getrandom` ; commande système
`curl` ≥ 8.3 (J10e). **Aucun crate neuf.** Licences contrôlées par `cargo tree` (J11a1).

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.4 garde 5 (compteur) ; §5.8
(révocation : `notify_*` effacés) ; §5.9 (`NotifyRegister` en `read`, HTTPS seulement) ; §5.21 en entier ; §5.27
(`devices.notify_*`, `activity_events`, `client_ops`) ; §5.28 ligne J11c ; §5.31 (≤ 5 s après la fin d'un agent) ; §6
« notifications », `notify_unifiedpush` ; §7 « J11c » et sa décision ; §8 l. 338, 339, 395, 606, 649, 675, 694, 696,
697. Plans amont : `2026-12-24-j11a1-lien-portees.md` (numéros, `keys::derive`, portées), `2026-12-24-j11a2-appairage-
tunnels.md` (`devices`), `2026-12-24-j10e-linear-jira.md` (`trackers/curl.rs`, faux `curl` `crates/nyris-fake-tracker`),
`2026-12-24-j10c-activite-execution.md` (`ActivityEvent`, `ActivityChanged`, page Activité, `activity/feed.rs`),
`2026-12-24-j6c-attention.md` (`notify.rs`, sourdine `workspaces.muted`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/notifications` (présence : focus, absence),
`src/renderer/src/components/notifications*` (filtres par machine). La passerelle d'Orca (`cloud/apps/push`) n'est pas
reprise (remplacée). Documentation publique de ntfy et d'UnifiedPush (lues au Step 0 des tâches 3 et 5, aucun code
repris).

**Écart avec la spec §7 :** aucun dans l'ordre (six tâches). Précisions :
- **Résolution du lien opaque iOS** : `nyris://n/<jeton>` se résout par une requête neuve `NotifyResolve { token }`
  (`Request` 310, `Response` 150 `notify_target`, dans le bloc de J11c) — la spec dit « que l'app résout par le lien »
  sans nommer la requête.
- `ActivityChanged` garde sa forme (identifiants touchés) ; les champs neufs vivent dans `ActivityEvent` (120
  `snoozed_until`, 121 `settled_at`), relus par les clients.

## Numéros

Table de J11a1, ligne J11c (nombres réels) : `Request` **304…311** (304 `notify_register`, 305 `notify_unregister`, 306
`notify_test`, 307 `notify_settings_set`, 308 `presence_report`, 309 `attention_set`, 310 `notify_resolve`, 311
réserve), `Response` **149…151** (149 `notify_registration`, 150 `notify_target`, 151 réserve), `Event` **47**
(réserve). `Device` (`daemon.proto`) champs **20–24** ; `ActivityEvent` (J10c) champs **120–121** ; messages de
`link.proto` créés par J11a1 : dizaine **40–49**. Aucune migration (colonnes de `0016_link.sql`). Capacité `notify.v1`.
Code d'erreur : `notify_failed`. Portées (J11a1 T6) : `NotifyRegister`, `NotifyUnregister`, `NotifyTest`,
`NotifySettingsSet`, `NotifyResolve` en `SCOPE_READ` (réglages de l'appareil appelant lui-même) ; `AttentionSet` en
`SCOPE_CONTROL` ; `PresenceReport` en `SCOPE_LOCAL_ONLY` (table de J11a1 T6, `NotifyResolve` compris).

## Règles du coordinateur

0. **Rien de lisible ne sort par défaut sous iOS** : ni nom de machine, ni `host_id`, ni identifiant d'espace ; texte
   générique et lien opaque ; le détail est un choix explicite de l'appareil. Propriétaire : **tâche 3**.
1. **Le compteur n'est jamais un nonce** : nonce aléatoire de 24 octets par message ; le compteur ne sert qu'au rejeu
   côté app. Propriétaire : **tâche 3**.
2. **Un seul chemin HTTP sortant** : `trackers::curl` (J10e), HTTPS seul, aucune redirection, corps sur stdin, 10 s,
   3 essais. Propriétaire : **tâche 2**.
3. **Un appareil ne règle que lui-même** : chaque requête `Notify*` agit sur l'appareil de la connexion du lien
   (`conn.link.device_id`), jamais sur un autre ; en local, ces requêtes sont refusées sauf `PresenceReport`.
   Propriétaire : **tâche 1**.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6**, une voie (un agent lourd ; J11b tourne à côté).

| Tâche | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{link.proto,daemon.proto,activity.proto ou fichier de J10c}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{notify/{mod.rs,register.rs},server.rs,link/scope.rs}` |
| 2 | `nyris-daemon/src/{notify/queue.rs,trackers/curl.rs,activity/*}` |
| 3 | `nyris-daemon/src/notify/{android.rs,ntfy.rs}`, `Cargo.toml` (`chacha20poly1305` direct) |
| 4 | `nyris-daemon/src/notify/presence.rs`, `server.rs`, `nyris-app/src/{presence.rs,main.rs,settings_window/devices.rs}` |
| 5 | `nyris-daemon/src/notify/attention.rs`, `activity/*`, `nyris-app/src/activity/feed.rs` |
| 6 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

- Celles de J11a1 valent sans changement (`nice -n 10`, `cargo -j 3`, `--test-threads=3`, `nyris-pty-host` construit
  avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon ; licences ; aucun code GPL lu).
- **Aucun envoi réel** : tous les tests passent par le faux `curl` de J10e (`crates/nyris-fake-tracker`), en tête du
  `PATH` de l'environnement de connexion simulé ; aucun test ne joint ntfy.sh ni un distributeur.
- Spec §5.21, mot pour mot : « HTTPS seul, aucune redirection, corps sur stdin, délai 10 s, 3 essais espacés » ;
  « XChaCha20-Poly1305 […], nonce aléatoire de 24 octets, données associées `host_id‖device_id`, clé dérivée du secret
  d'hôte et de l'identifiant d'appareil (HKDF, `nyris-notify/v1`) » ; sujet ntfy « 26 caractères base32, 130 bits » ;
  « regroupés par agent sur 30 s ; 20 par heure et par appareil au plus (le reste en résumé) » ; présence « pas de
  saisie depuis 2 min, fenêtre sans focus, écran verrouillé ou mise en veille » ; défaut « seulement absent ».
- Serveur ntfy : `notify.ntfyServer` (`daemon_settings`), défaut `https://ntfy.sh`, HTTPS seul.
- Textes en français ; direction « Atelier », un seul accent ambre `#e0a458`.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Une notification iOS qui trahit** : le corps envoyé à ntfy (argv, en-têtes, stdin relevés par le faux `curl`) ne
   contient ni nom de machine, ni `host_id`, ni identifiant d'espace, ni titre d'agent, sauf réglage « détaillé ». →
   tâche 3 (`ntfy_generic_by_default`).
2. **Rejeu et nonce** : deux envois de même compteur (base restaurée) → nonces différents ; le compteur ne sert jamais
   de nonce. → tâche 3 (`nonce_random_per_message`).
3. **Une adresse de livraison qui vise le réseau interne** : `NotifyRegister { unifiedpush: "http://…" }`,
   `https://192.168.1.10/…`, `https://localhost`, redirection → refusés ; le faux `curl` ne reçoit jamais `-L`. →
   tâches 1, 2 (`register_https_public_only`, `curl_no_redirect`).
4. **Un appareil révoqué qui reçoit encore** : révoqué pendant une file d'attente → aucun envoi de plus. → tâche 2
   (`revoked_device_queue_dropped`).
5. **Un appareil qui règle un autre** : `NotifySettingsSet` ou `NotifyUnregister` n'atteignent que l'appareil de la
   connexion. → tâche 1 (`notify_requests_self_only`).

---

### Task 1 : contrat, capacité `notify.v1`, enregistrement des appareils, dérivation des clés et sujets

> **Amendement (pré-vol J14, C10)** : demandé par J14u T5 : `NotifySettingsSet` gagne `bool follow_running = 4;` («
> Suivre les agents en cours », faux par défaut) ; `Device` gagne `bool notify_follow_running = 24;` (sa réserve) ; la
> colonne `devices.notify_follow_running INTEGER NOT NULL DEFAULT 0` s'ajoute à `0016_link.sql` (aucune version
> portant 0016 n'est distribuée avant la première Nightly de J14b ; même place que `notify_detailed`, pré-vol J11 C4).
> Test : `notify_settings_follow_running_stored`.

**Files :** Create `crates/nyris-daemon/src/notify/{mod.rs,register.rs}` ; Modify `proto/nyris/v1/{link.proto,
daemon.proto}` et le fichier de J10c qui porte `ActivityEvent`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,link/scope.rs}` ; Test :
`#[cfg(test)]` de `register.rs`, `nyris-protocol`, `crates/nyris-daemon/tests/notify.rs`.

**Interfaces :**
- Consumes : `keys::derive` (J11a1 T5), `LinkSession` (`device_id`), colonnes `devices.notify_*`.
- Produces :
  - `link.proto`, section `// J11c` : `enum NotifyPresence { NOTIFY_PRESENCE_UNSPECIFIED = 0; NOTIFY_ALWAYS = 1;
    NOTIFY_AWAY = 2; NOTIFY_NEVER = 3; }` ; `NotifyRegister { oneof target { string unifiedpush = 1; bool ntfy = 2; }
    }` ; `NotifyRegistration { bytes key = 1; string topic = 2; string server = 3; }` (`key` : 32 octets pour
    UnifiedPush ; `topic` et `server` pour ntfy) ; `NotifyUnregister {}` ; `NotifyTest {}` ; `NotifySettingsSet {
    NotifyPresence presence = 1; repeated string hosts = 2; bool detailed = 3; }` ; `PresenceReport { bool present = 1;
    }` ; `AttentionSet { string client_op_id = 1; repeated string activity_ids = 2; oneof action { bool settle = 3;
    int64 snooze_until_ms = 4; bool unsettle = 5; bool read = 6; } }` ; `NotifyResolve { string token = 1; }` ;
    `NotifyTarget { string activity_id = 1; string workspace_id = 2; string terminal_id = 3; string chat_id = 4; }`.
  - `daemon.proto` : variantes 304–310, 149–150 ; `Device` : `string notify_kind = 20; NotifyPresence notify_presence =
    21; repeated string notify_hosts = 22; bool notify_detailed = 23;` (24 réserve) ; `ActivityEvent` : `int64
    snoozed_until = 120; int64 settled_at = 121;`.
  - `lib.rs` : `CAP_NOTIFY = "notify.v1"` ; client : une méthode par requête, `require(CAP_NOTIFY)`.
  - `register.rs` :
    - `pub(crate) fn device_key(secret: &[u8; 32], device_id: &str) -> [u8; 32]` (`derive(…, "nyris-notify/v1", …)`) ;
      `pub(crate) fn device_topic(secret, device_id) -> String` (`derive(…, "nyris-notify-topic/v1", …)`, base32
      RFC 4648 minuscule sans remplissage, 26 premiers caractères = 130 bits) ;
    - `pub(crate) fn check_endpoint(url: &str) -> Result<(), v1::Error>` (pur : `https://` seulement ; hôte qui n'est
      ni une IP privée, de bouclage, de lien local, CGNAT, ni `localhost`, ni un nom sans point ; port libre ; sinon
      `invalid_argument` « adresse de livraison refusée ») ;
      **Amendement (pré-vol J11, C5)** : à chaque envoi, le nom est résolu (résolveur injectable) ; une adresse résolue privée, de
      bouclage, de lien local, CGNAT ou ULA → envoi refusé ; l'adresse vérifiée est passée à `curl --resolve
      <hôte>:<port>:<ip>` (aucune seconde résolution) ; test `endpoint_resolving_private_refused` ;
    - bras `notify_register` (lien seulement, appareil de la connexion) : UnifiedPush → `check_endpoint`, `notify_kind =
      'unifiedpush'`, `notify_endpoint`, rend `key` ; ntfy → `notify_kind = 'ntfy'`, `notify_endpoint = <serveur>/<sujet>`,
      rend `topic`, `server` ; `notify_unregister` (efface) ; `notify_settings_set` ; `notify_test` (une notification
      « Test de Nyris » par la file, tâche 2) ; en local → `local_only`.
  - **Amendement (pré-vol J11, C3)** : la table de J11a1 T6 donne la valeur (`Notify*` en `SCOPE_READ`, `AttentionSet` en `SCOPE_CONTROL`,
    `PresenceReport` en `SCOPE_LOCAL_ONLY`), mais J11a1 ne peut pas annoter des variantes encore absentes : cette tâche
    écrit l'option `(nyris.scope)` de chacune de ses variantes, ajoute ses lignes à `sensitive_requests_classified` et
    `every_request_has_explicit_scope` au Step 1 ; la variante neuve compile dans `scope_of` (aucun bras `_`).
- [ ] **Step 0 : numéros libres** : 304–311, 149–151, 47 dans `daemon.proto` ; `Device` 20–24 ; `ActivityEvent`
  120–121 → aucun pris.
- [ ] **Step 1 : tests rouges** : `notify_messages_roundtrip` ; `device_key_label_separated` (clé et sujet d'un même
  appareil différents, stables) ; `topic_26_base32` ; `register_https_public_only` (`http://`, `https://10.0.0.2`,
  `https://[::1]`, `https://100.64.1.1`, `https://localhost`, `https://intranet` → refusés ; `https://ntfy.example.org/x`
  → admis) ; `tests/notify.rs` : `notify_requests_self_only` (appareil A règle, l'appareil B n'a rien) ;
  `notify_local_refused` ; `notify_read_scope_allowed` (appareil `read` s'enregistre).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon --
  --test-threads=3 notify_ device_key topic_26 register_https` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : notify.v1, enregistrement des appareils, clés et sujets dérivés ».

### Task 2 : envoi par `curl` gardé, file, regroupement, plafonds

**Files :** Create `crates/nyris-daemon/src/notify/queue.rs` ; Modify `crates/nyris-daemon/src/{trackers/curl.rs,
notify/mod.rs,link/devices.rs}` et le point où J10c crée une ligne d'activité ; Test : `#[cfg(test)]` de `queue.rs`,
`curl.rs`, `crates/nyris-daemon/tests/notify.rs`.

**Interfaces :**
- Consumes : `trackers::curl::{locate, call, args}` (J10e T1) ; création d'une ligne `activity_events` (J10c) ;
  sourdine `workspaces.muted` (J6c).
- Produces :
  - `curl.rs` (J10e) : `Auth::None` et `Provider::Notify` (aucune variable de jeton, aucun en-tête d'autorisation) ;
    `Call.headers: Vec<(String, String)>` (noms validés `^[A-Za-z-]{1,40}$`, valeurs sans `\r` ni `\n`) ; délai 10 s
    pour `Notify` ; 3 essais espacés (1 s, 4 s) sur échec réseau ou 5xx, jamais sur 4xx ; jamais `-L`.
  - `queue.rs` :
    - `pub(crate) enum NotifyKind { AgentDone, AgentBlocked, Question, ApproveProposal, HumanGate, MailForHuman, Test,
      Clear }` (d'après `ActivityEvent.kind` et `needs_human`) ;
    - `pub(crate) struct Item { device_id, kind, activity_id, agent: Option<String>, title, body, at }` ;
    - `pub(crate) struct Queue` : `push(&self, ev: &v1::ActivityEvent)` → un `Item` par appareil routé (tâche 4 :
      `route`) ; regroupement par `(appareil, agent)` sur 30 s (le dernier état l'emporte, « 3 nouvelles » au corps) ;
      plafond de 20 par heure et par appareil, au-delà un seul résumé par heure (« 12 notifications de plus ») ;
      espace en sourdine → rien ; envoi par `android::send` ou `ntfy::send` (tâche 3) ; `notify_failed` journalisé
      (sans l'adresse), jamais remonté à l'agent ;
    - `drop_device(&self, id)` (appelé par `devices::revoke`, J11a2) ;
    - budget §5.31 : de la ligne d'activité à l'appel `curl` ≤ 5 s hors regroupement (`AgentDone` part sans attendre
      les 30 s si aucun autre élément du même agent n'est en file).
- [ ] **Step 1 : tests rouges** : `curl_notify_args_golden` (pas de `-L`, `--proto =https`, corps sur stdin,
  `--max-time 10`) ; `curl_retries_5xx_not_4xx` ; `queue_groups_per_agent_30s` (horloge simulée) ;
  `queue_cap_20_per_hour_then_summary` ; `muted_workspace_silent` ; `revoked_device_queue_dropped` ; `done_sent_fast`
  (≤ 5 s, horloge simulée) ; `header_injection_refused`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  curl_notify curl_retries queue_ muted_workspace revoked_device_queue done_sent header_injection` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10e verts sans changement.
- [ ] **Step 5 :** commit « démon : file de notifications, regroupement, plafonds, curl gardé ».

### Task 3 : UnifiedPush chiffré et ntfy générique, liens de clic

**Files :** Create `crates/nyris-daemon/src/notify/{android.rs,ntfy.rs}` ; Modify `crates/nyris-daemon/src/{notify/mod.rs,
server.rs}`, `Cargo.toml`, `crates/nyris-daemon/Cargo.toml` (`chacha20poly1305`) ; Test : `#[cfg(test)]` de
`android.rs`, `ntfy.rs`.

**Interfaces :**
- Consumes : `device_key`, `device_topic` (tâche 1), `Queue` (tâche 2), `devices.last_notify_counter`.
- Produces :
  - **Step 0 (à vérifier au plan, spec §5.21)** : lire la documentation d'UnifiedPush (spécification du distributeur et
    du connecteur Android) et dire si un corps binaire brut `application/octet-stream` est accepté par les
    distributeurs courants (ntfy, NextPush) ; noter le résultat dans le rapport et dans `docs/notifications.md`. **Si
    oui**, ce qui suit vaut ; **sinon**, `android.rs` chiffre en Web Push (RFC 8291, `aes128gcm`) par `ring`
    (`agreement::ECDH_P256`, `aead::AES_128_GCM`, `hkdf`) avec la clé publique `p256dh` et le secret `auth` que l'app
    donne à `NotifyRegister` (champs `bytes p256dh = 3; bytes auth = 4;`, message créé par ce plan), et le reste de la tâche (compteur, clair, retrait)
    est inchangé.
  - `android.rs` :
    - `pub(crate) struct Clear { host_id, counter: u64, at_ms: i64, kind: &'static str, title, body, link }` (JSON) ;
      `link` = `nyris://h/<host_id>/a/<activity_id>` (chiffré, donc lisible par l'app seulement) ;
    - `pub(crate) fn seal(key: &[u8; 32], host_id: &str, device_id: &str, clear: &[u8]) -> Vec<u8>` (XChaCha20-Poly1305,
      nonce `getrandom` de 24 octets en tête, données associées `host_id‖device_id`) ; `pub(crate) fn open(…)` pour les
      tests et pour J11d (vecteurs) ;
    - `pub(crate) async fn send(state, device: &DeviceRow, item: &Item)` : compteur `last_notify_counter + 1` écrit
      **avant** l'envoi ; `POST` du corps scellé à `notify_endpoint` ; type `clear` pour un retrait (tâche 5).
  - `ntfy.rs` :
    - `pub(crate) fn generic_text(kind: NotifyKind) -> (&'static str, &'static str)` : `AgentDone` → (« Nyris », « Un
      agent a fini ») ; `AgentBlocked`, `Question`, `HumanGate`, `ApproveProposal` → (« Nyris », « Un agent attend une
      réponse ») ; `MailForHuman` → (« Nyris », « Un message vous attend ») ; `Test` → (« Nyris », « Test de
      notification ») ;
    - `pub(crate) struct Tokens` : `issue(&self, device_id, target: v1::NotifyTarget) -> String` (16 octets aléatoires,
      base32, 24 h en mémoire) ; bras `notify_resolve` (appareil de la connexion seulement ; inconnu ou expiré →
      `invalid_argument`) ;
    - `pub(crate) async fn send(state, device, item)` : `POST <serveur>/<sujet>` avec en-têtes `Title`, `Click:
      nyris://n/<jeton>`, `X-Sequence-ID` ou équivalent relevé au Step 0 de la tâche 5 ; corps = texte générique, ou,
      si `notify_detailed`, « <agent> — <espace> sur <machine> : <titre> » ; aucun `host_id`, aucun identifiant
      d'espace dans l'URL, les en-têtes ou le corps générique.
- [ ] **Step 1 : tests rouges** : `seal_open_roundtrip` ; `ad_binds_device` (ouvert avec un autre `device_id` → échec)
  ; `nonce_random_per_message` (même clair, même compteur → chiffrés différents) ; `counter_increments_before_send` ;
  `vectors_notify` (clé, clair et nonce fixes injectés en test → chiffré égal au fichier
  `crates/nyris-daemon/tests/vectors/notify.json`, relu par J11d) ; `ntfy_generic_by_default` (argv, en-têtes et stdin
  du faux `curl` : ni nom de machine, ni `host_id`, ni identifiant d'espace) ; `ntfy_detailed_opt_in` ;
  `click_token_resolves_once_device` (jeton d'un autre appareil → refusé) ; `token_expires_24h`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  seal_open ad_binds nonce_random counter_increments vectors_notify ntfy_ click_token token_expires` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; contrôle de licence (`chacha20poly1305` devenu direct).
- [ ] **Step 5 :** commit « démon : UnifiedPush chiffré, ntfy générique, liens de clic opaques ».

### Task 4 : présence de l'app, routage, filtres par machine, sourdine

**Files :** Create `crates/nyris-daemon/src/notify/presence.rs`, `crates/nyris-app/src/presence.rs` ; Modify
`crates/nyris-daemon/src/{server.rs,notify/queue.rs}`, `crates/nyris-app/src/{main.rs,settings_window/devices.rs}` ;
Test : `#[cfg(test)]` de `presence.rs` (démon et app), `crates/nyris-daemon/tests/notify.rs`.

**Interfaces :**
- Consumes : connexions locales `Desktop` (J8a : genre prouvé), `Queue::push` (tâche 2).
- Produces :
  - `notify/presence.rs` : `pub(crate) struct Presence` (par connexion locale `Desktop` : `present: bool`, oubliée à la
    déconnexion) ; bras `presence_report` (`LOCAL_ONLY`, connexion `Desktop` seulement, sinon `scope_denied`) ;
    `pub(crate) fn any_present(&self) -> bool` ; `pub(crate) fn route(device: &DeviceRow, present: bool, host_id: &str)
    -> bool` (pur : `NEVER` → faux ; `AWAY` (défaut) → `!present` ; `ALWAYS` → vrai ; `notify_hosts` non vide et sans
    `host_id` → faux).
  - App `presence.rs` : `present` vrai quand une fenêtre de Nyris a le focus et qu'une saisie (clavier, souris) a eu
    lieu dans les 2 dernières minutes ; faux à la perte de focus, à la veille ou au verrouillage de l'écran (événements
    de gpui quand il les expose ; sinon la perte de focus et les 2 min suffisent, noté dans le rapport) ;
    `PresenceReport` envoyé à chaque changement, au plus une fois par seconde.
  - Réglages > Appareils (`devices.rs`, J11a2) : colonne « Notifications » par appareil (« ntfy, si absent »,
    « UnifiedPush, toujours », « aucune ») ; la présence se règle sur l'appareil (J11d, J11e).
- [ ] **Step 1 : tests rouges** : `route_rules` (table des cas) ; `presence_desktop_only` (`PresenceReport` par la CLI →
  `scope_denied`) ; `presence_forgotten_on_disconnect` ; `tests/notify.rs` `notify_unifiedpush` (spec §6 : démon réel,
  appareil enregistré en UnifiedPush, agent de test qui finit → corps envoyé à `curl` déchiffrable avec la clé de
  l'appareil ; app de test `present` → aucun envoi ; `away` → envoi ; ntfy : sujet sans détail) ; app
  `presence_idle_2min` (horloge simulée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 route_rules presence_ notify_unifiedpush` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « présence de l'app, routage des notifications, filtres par machine ».

### Task 5 : retrait synchronisé, `AttentionSet` (classer, plus tard), activité partagée

**Files :** Create `crates/nyris-daemon/src/notify/attention.rs` ; Modify `crates/nyris-daemon/src/{notify/{android.rs,
ntfy.rs,queue.rs},server.rs}` et les requêtes d'activité de J10c, `crates/nyris-app/src/activity/feed.rs` ; Test :
`#[cfg(test)]` de `attention.rs`, `feed.rs`, `crates/nyris-daemon/tests/notify.rs`.

**Interfaces :**
- Consumes : `activity_events` (`read_at`, `cleared_at`, J10a ; `snoozed_until`, `settled_at`, migration 0016),
  `client_ops` (migration 0016), `ActivityChanged` (J10c).
- Produces :
  - **Step 0 (à vérifier au plan, spec §5.21)** : lire la documentation de ntfy sur le retrait d'un message
    (`DELETE /<sujet>/<identifiant de séquence>`, `…/clear`, en-tête de séquence à la publication) et dire si l'app ntfy
    d'iOS retire la notification affichée ; noter le résultat (rapport, `docs/notifications.md`) ; sans retrait côté
    iOS, la notification reste jusqu'à son ouverture (spec).
  - `attention.rs` :
    - bras `attention_set` : `client_op_id` déjà vu pour cet appareil → même reçu rendu (`client_ops`, purge à 24 h) ;
      sinon `settle` → `settled_at = now` ; `snooze_until_ms` → `snoozed_until` (au plus 7 jours ; passé → refus) ;
      `unsettle` → `settled_at = NULL` ; `read` → `read_at` ; `ActivityChanged` publié ; une marque venue d'une connexion
      locale passe aussi (l'app de bureau classe) ; **Amendement (pré-vol J11, C8)** : son reçu va dans `client_ops` avec `device_id =
      'local'` (colonne `NOT NULL` ; aucun appareil n'a cet identifiant) ;
    - réveil : quand `snoozed_until` passe, la ligne redevient visible, `ActivityChanged`, et une notification repart
      (une fois) ;
    - retrait : quand une ligne qui a donné une notification passe lue, classée ou effacée (sur le bureau ou un
      appareil), `Queue` envoie à chaque appareil notifié : Android → message `clear` scellé (`activity_id`) ; ntfy →
      `DELETE` relevé au Step 0 (identifiants de séquence gardés 24 h en mémoire).
  - Requêtes d'activité de J10c : `ActivityList` cache les lignes `snoozed_until > now` et range les `settled_at` sous
    « Classés » (paramètre `settled` de `ActivityList`, champ 120) ; les apps et téléphones lisent l'état du démon : lu,
    classé, reporté sont partagés entre appareils.
  - App `activity/feed.rs` (J10c) : actions « Classer » et « Plus tard » (1 h, ce soir 19 h, demain 9 h, heure locale)
    par `AttentionSet` avec un `client_op_id` neuf ; section « Classés » repliée ; ligne reportée montrée « jusqu'à
    <heure> » dans « Plus tard ».
- [ ] **Step 1 : tests rouges** : `attention_idempotent` (même `client_op_id` → même reçu, une seule écriture) ;
  `snooze_hides_until` (horloge simulée : cachée puis visible, une notification de plus) ; `settle_moves_to_settled` ;
  `clear_sent_on_read` (lue sur le bureau → message `clear` scellé envoyé à l'appareil Android ; `DELETE` pour ntfy) ;
  `client_ops_per_device` (même `op_id` d'un autre appareil → nouvelle opération) ; app `feed_settle_and_snooze`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 attention_ snooze_ settle_ clear_sent client_ops_per feed_settle` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10c verts.
- [ ] **Step 5 :** commit « attention partagée : classer, plus tard, retrait synchronisé ».

### Task 6 : bout en bout, notices, `features.md`, étiquette `link-v1.0`

**Files :** Create `docs/notifications.md` ; Modify `crates/nyris-daemon/tests/notify.rs`, `THIRD_PARTY_NOTICES.md`,
`docs/features.md`.

- [ ] **Step 1 : `j11c_end_to_end`** (démon réel, faux `curl`, deux appareils de test : Android UnifiedPush et iOS
  ntfy ; app de test) : agent qui finit, app absente → deux envois (scellé déchiffrable ; texte générique) ; app
  présente → aucun ; « Classer » depuis l'appareil Android → retrait envoyé aux deux ; `NotifyTest` → un envoi chacun ;
  appareil révoqué → plus rien. **Décision de la spec §7** : J11c se livre vérifié seul ainsi ; la vérification réelle
  (distributeur UnifiedPush, app ntfy) se fait en J11d et J11e.
- [ ] **Step 2 :** `docs/notifications.md` (français) : ce qui part et où, ce que voit ntfy.sh (et APNs, Firebase :
  résultat du Step 0 de la tâche 3), le réglage « détaillé » et son avertissement « ce texte passe en clair par le
  serveur ntfy et par le service de notification d'Apple », serveur ntfy auto-hébergé et `upstream-base-url` ;
  `THIRD_PARTY_NOTICES.md` (Orca : présence, filtres ; `chacha20poly1305` et sa licence) ; `docs/features.md`.
- [ ] **Step 3 :** suite complète une fois : build `nyris-daemon` et `nyris-pty-host`, `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace et Windows du démon, `cargo fmt
  --all --check`.
- [ ] **Step 4 :** commit « J11c : bout en bout, documentation des notifications, features.md ».
- [ ] **Step 5 : étiquette du cœur** (règle de J11b tâche 10) : après la fusion de J11c, si J11b est **déjà**
  fusionné, poser l'étiquette annotée `link-v1.0` sur le commit de fusion et la pousser ; sinon J11b la pose.

## `docs/features.md` : lignes de J11c

| Ligne | Après J11c | Tâche |
|---|---|---|
| 338 présence | `[x]` (bureau ; téléphones par leur réglage, J11d, J11e) | 4 |
| 339 sourdine, filtres par machine | `[~]` « filtres par machine et sourdine dans le démon (J11c) ; cloche et non-lu : J6c » | 4 |
| 395 fil d'activité | note « activité partagée entre appareils (J11c) » | 5 |
| 606 environnements liés | `[~]` « activité partagée (J11c) ; lire les fils J11f ; déléguer J11j ; poursuivre J14 » | 5 |
| 649 notifications de fin, retrait | `[~]` « démon (J11c) ; apps J11d, J11e ; APNs et FCM J14 » | 2, 3, 5 |
| 675 file hors ligne, classer et reporter | `[~]` « classer et reporter idempotents dans le démon (J11c) ; files des téléphones J11d, J11e » | 5 |
| 694 passerelle de notifications | `[x]` « remplacée par ntfy et UnifiedPush » | 3 |
| 696 contrats | `[~]` → la ligne passe à `[x]` si J11b est fusionné (`link.proto`, `relay.proto`, `notify.v1` ; connecteurs J13 notés) | 1 |
| 697 services privés d'Orca | `[~]` « déploiement des notifications : ntfy et UnifiedPush (J11c) ; artefacts J14 ; connecteurs J13 » | 6 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Récepteur UnifiedPush, clé gardée par une clé AES du Keystore sans authentification, canaux par type, retrait | J11d T11 |
| Assistant « S'abonner dans ntfy », lien `ntfy://`, résolution de `nyris://n/<jeton>` | J11e T11 |
| Présence par appareil (« toujours / seulement absent / jamais »), filtres par machine | J11d T11, J11e T11 |
| Glisser « Classer », « Plus tard », « Archiver » avec « Annuler » | J11d T6, J11e T6 |
| Notifications des machines jointes par une autre (tunnels, fédération) | J11f, J11j |
| APNs, FCM | J14 |

## Self-review

- **Couverture** : §5.21 → 1 (enregistrement, sujets), 2 (envoi, quoi, regroupement), 3 (Android, iOS, serveur), 4
  (présence, filtres), 5 (retrait, classer, activité partagée) ; révocation → 2 ; §5.4 garde 5 → 3 ; §6
  `notify_unifiedpush` → 4 ; notifications (nonce, données associées, texte iOS, lien) → 3. §7 : six tâches, une pour
  une ; la vérification réelle est reportée à J11d et J11e comme la spec le décide.
- **Types** : `device_key`, `device_topic`, `seal`/`open`, vecteurs (1, 3) repris par J11d, J11e ; `NotifyResolve`
  (3) repris par J11e ; `AttentionSet` (5) repris par J11d, J11e.
- **Review Focus** : chaque ligne a son test.
