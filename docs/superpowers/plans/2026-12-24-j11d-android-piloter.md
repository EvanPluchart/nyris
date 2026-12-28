# J11d — Android : piloter : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** cinquième plan de J11 (spec §7), **en parallèle de J11e** (iOS), après la fusion de J11b et J11c. Il vit
dans **son propre dépôt, `nyris-android`**, créé par la tâche 1, et part de l'étiquette **`link-v1.0`** du dépôt
principal (posée à la fusion du second de J11b et J11c : `proto/`, `nyris-link`, capacités `link.v1`, `link.relay.v1`,
`notify.v1`). Sa tâche 1 ajoute aussi, **dans le dépôt principal**, les liaisons UniFFI de `nyris-link` (Kotlin et Swift
générées ensemble) et pose l'étiquette **`link-v1.1`**, dont part l'app et dont J11e part aussi.

**Goal :** à la fin de J11d, un téléphone Android (11 et plus) s'appaire à un hôte par QR, code ou lien, liste les
machines et leurs agents, ouvre un terminal et un chat d'agent, répond aux permissions, lance un agent (accès complet
avec biométrie), garde ses envois hors ligne, reçoit les notifications par UnifiedPush ; l'APK signé est publié sur les
publications GitHub.

**Architecture :**
- **Dépôt principal (tâche 1 seulement)** : `crates/nyris-link/src/ffi.rs` (feature `uniffi`, désactivée par défaut :
  jamais liée au démon ni à l'app de bureau), `crates/nyris-link/src/echo.rs` (écho prédictif pur, partagé par les deux
  apps et J11f), `crates/nyris-link/src/notify.rs` repris de J11c (`seal`/`open`), liaisons générées et committées dans
  `crates/nyris-link/bindings/{kotlin,swift}/`, binaire `uniffi-bindgen` (`crates/nyris-link/src/bin/uniffi-bindgen.rs`,
  même feature), `crates/nyris-ui/tokens.json` (jetons exportés pour les apps), contrôle CI « liaisons à jour ».
- **Dépôt `nyris-android`** (à côté du dépôt principal, même propriétaire GitHub ; licence MIT) :
  - `core/` : sous-module git du dépôt principal **à l'étiquette** ;
  - `link/` (module Gradle Android) : liaisons Kotlin de `core/crates/nyris-link/bindings/kotlin`, bibliothèques
    natives `libnyris_link.so` construites par `cargo-ndk` (`arm64-v8a`, `x86_64`), protobuf décodé par Wire depuis
    `core/proto` ;
  - `app/` (module Gradle, Kotlin + Jetpack Compose, `minSdk 30`) : `ui/` (écrans), `model/` (vues-modèles), `store/`
    (machines, brouillons, files hors ligne), `keys/` (Keystore, biométrie), `push/` (UnifiedPush), `theme/` (jetons) ;
  - `.github/workflows/{ci.yml,release.yml}`.
- **Aucune cryptographie dans l'app** : Noise, preuves, chiffrement des notifications sont dans le cœur ; l'app signe
  par le Keystore quand le cœur le lui demande (trait `Signer`, méthode `suspend`).

**Tech Stack :** Kotlin, Jetpack Compose (BOM), Android Gradle Plugin, Gradle (Kotlin DSL), `minSdk 30`, `targetSdk`
la dernière stable ; Wire (protobuf, Apache-2.0) ; CameraX et ZXing `core` (QR, Apache-2.0, sans Google Play Services) ;
`androidx.biometric` ; Photo Picker et `ActivityResultContracts.TakePicture` ; connecteur UnifiedPush
(`org.unifiedpush.android:connector`, Apache-2.0) ; JNA (choisie sous Apache-2.0, double licence) pour UniFFI ; Rust
`cargo-ndk`. **UniFFI** (MPL-2.0, non modifié, feature `uniffi` de `nyris-link`). Versions : la dernière stable au
moment de la tâche 1, écrites dans `gradle/libs.versions.toml` et notées au rapport ; aucune version écrite de mémoire.

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §3 (dépôts, UniFFI et MPL-2.0) ;
§5.2 (clés du téléphone, signature par rappel) ; §5.7 (appairage, côté appareil) ; §5.10 (preuve humaine) ; §5.13
(chemins, journal de connexion) ; §5.16 (taille, écho prédictif) ; §5.21 (UnifiedPush) ; §5.25 « Socle commun » et
« Piloter » en entier ; §5.30 (apparence) ; §5.31 (budgets mobiles) ; §5.32 (accessibilité) ; §6 « Apps mobiles » ; §7
« J11d » ; §8 l. 577, 621–632, 638, 649, 651, 652, 657, 658, 675, 676, 678, 680, 682, 683, 687. Plans amont (dépôt
principal) : J11a1 (vecteurs, faux hôte `test-host`, `Signer`), J11a2 (`pair`, `HumanChallenge`, `proven_request`),
J11b (`Resilient`, `Connector`, `ConnLog`), J11c (`NotifyRegister`, `seal`/`open`, `AttentionSet`, vecteurs de
notification), J7 (flux du chat), J2 (images de lignes, `TerminalAttach`), J10c (activité, `ApprovalAnswer`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/app/pair.tsx`, `mobile/app/h/[hostId]/index.tsx`,
`mobile/src/{agents,session,drafts,notifications,transport}` (parcours et textes, aucun code React repris dans du
Kotlin). T3Code (MIT, lu seulement d'après le texte de `docs/features.md`, absent de `.refs`) : glisser avec annulation,
approbations des sous-agents, appareil photo. Notices dans `NOTICE.md` du dépôt (tâche 12).

**Écart avec la spec §7 :** aucun dans l'ordre (douze tâches). Précisions :
- L'écho prédictif est une machine à états pure dans `nyris-link` (tâche 1) plutôt que deux fois dans les apps :
  J11e et J11f la reprennent.
- `seal`/`open` des notifications passent du démon (J11c) à `nyris-link::notify` (le démon les réimporte) : le cœur
  déchiffre pour l'app, qui n'a aucune cryptographie à elle (spec §5.25).

## Numéros

**Aucun numéro** (table de J11a1, ligne J11d) : l'app lit `proto/` à l'étiquette. Un manque découvert ici s'ajoute par
un amendement au plan du dépôt principal qui possède la capacité, dans son bloc, avant l'étiquette suivante (règle de
la table de J11a1).

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt de l'app | `nyris-android` (créé par la tâche 1, à côté du dépôt principal, même propriétaire GitHub) |
| Étiquette de départ | `link-v1.0` (dépôt principal, posée par le second fusionné de J11b et J11c) |
| Étiquette posée par ce plan | `link-v1.1` (dépôt principal, tâche 1 : UniFFI, `echo.rs`, `notify.rs`, `tokens.json`) ; J11e part de `link-v1.1` |
| Sous-module | `core/` → dépôt principal à `link-v1.1` ; monté par `git submodule update` ; jamais modifié depuis l'app |

Décision : **`link-v1.1` et non une seconde étiquette par app** — pourquoi : la spec (§7) génère Kotlin et Swift
ensemble ; J11e attend cette étiquette pour sa tâche 1 et n'a rien à ajouter au dépôt principal.

## Écrans et textes communs (contrat partagé avec J11e)

Les deux apps montrent les mêmes écrans et les mêmes textes (français ; anglais par les fichiers de langue). Cette
table est la source ; J11e la reprend telle quelle.

| Écran | Textes et éléments |
|---|---|
| Accueil (premier lancement) | « Pilotez vos agents depuis ce téléphone », « Appairer une machine », « Notifications » ; trois pages, « Passer » |
| Verrou | « Nyris est verrouillé », bouton « Déverrouiller » (biométrie) |
| Appairer | « Scanner le QR », « Coller un code », champ « Nom de ce téléphone » ; confirmation : « <machine> (<OS>) », chemins (« Wi-Fi », « Tailscale », « relais »), portée (« Lecture seule », « Contrôle »), « Code 482 913 — vérifiez qu'il s'affiche sur la machine », « En attente de l'acceptation… » ; refus : « Appairage refusé », « Deux appareils ont utilisé ce code : appairage annulé », « Ce code a expiré », « Ce code est pour un ordinateur » |
| Machines | nom ou surnom, OS, état (« Connectée », « Connexion… », « Hors ligne », « Trop ancienne »), chemin ; menu « ⋯ » : « Modifier », « Connecter », « Retirer » (« Retirer ici ne révoque pas ce téléphone sur la machine ») ; « Journal de connexion » |
| Accueil d'une machine | espaces par projet et groupe, pastilles d'agents |
| Agents | sections « Besoin de vous », « Au travail », « Terminés » ; glisser : « Classer », « Plus tard », « Archiver », barre « Annuler » ; « Marquer comme lu » |
| Terminal | rangée de touches « Échap », « Tab », « ⇧Tab », flèches, « Ctrl », « Alt », « ⇧ » ; rail (« 1 », « 2 », « y », « continue ») ; bascule « En direct » / « Ligne » ; hors ligne : « Hors ligne — la saisie reprendra à la reconnexion » |
| Chat | transcription, outils, cartes de permission (« Oui », « Oui, et ne plus demander », « Non ») ; composer : `@`, `/`, photo, appareil photo ; puce du modèle |
| Onglets | « Besoin de vous », « Au travail », « Au repos » ; « Fermer la sélection » ; « Nouvel onglet » (« Terminal », « Agent ») |
| Geste humain | « <résumé du démon> » (ex. « Lancer Claude en accès complet dans api-fix, sur mac-mini »), « Confirmer avec la biométrie » |
| Nouvel appareil | carte « Nouvel appareil : <nom> (<genre>) — code 482 913 », « Accepter » (biométrie), « Refuser » |
| Réglages | « Apparence » (clair, sombre, système), « Langue », « Vue par défaut » (chat, terminal), « Terminal » (taille, touches, écho prédictif : « Désactivé », « Automatique », « Toujours », autocorrection), « Notifications » (par machine, « Toujours », « Seulement absent », « Jamais »), « Verrou », « À propos » (versions de l'app, du cœur, du protocole), « Journal de connexion », « Dépannage » |

Direction « Atelier » : graphite `#0e0f11`, **un seul accent ambre `#e0a458`** (focus, « Besoin de vous », bouton
principal) ; pastilles de machine dans les huit teintes désaturées de `NyrisTokens` ; police du terminal JetBrains Mono,
interface Geist (fichiers et licences OFL repris de `core/crates/nyris-ui/fonts/`) ; aucune bulle de chat (J7 décision
10) ; état en icône **et** en mot.

## Règles du coordinateur

0. **Le cœur fait la cryptographie, l'app signe.** Aucune primitive cryptographique en Kotlin hors de `Signature`
   (`SHA256withECDSA`) du Keystore et de la clé AES du Keystore qui garde les clés de notification. Propriétaire :
   **tâches 2, 11**.
1. **La clé humaine exige la biométrie forte à chaque usage** (`AUTH_BIOMETRIC_STRONG`, délai 0, `BiometricPrompt`
   lié à l'objet cryptographique) ; le code du téléphone n'est admis que si aucune biométrie n'est enrôlée à
   l'appairage (`key_hw` le dit). Propriétaire : **tâche 2**.
2. **La saisie de terminal ne se met jamais en file.** Hors ligne, la rangée de saisie est grisée. Propriétaire :
   **tâches 7, 10**.
3. **Rien ne se renvoie après une coupure** sauf les envois dédoublonnés (`message_id`, `client_op_id`) ; un résultat
   « inconnu » se montre tel quel. Propriétaire : **tâche 10**.
4. **Liens ouverts au premier plan seulement** : 30 s de grâce en arrière-plan, puis fermeture ; aucun service au
   premier plan. Propriétaire : **tâche 4**.

## Carte du parallélisme

Un agent pour ce dépôt (spec §7 : « un agent par dépôt ; 1–2 d'abord »). Ordre : **1 → 2 → 3 → 4 → 5 → (6 ∥ 7 ∥ 8 au
choix de l'agent, en série) → 9 → 10 → 11 → 12**. La construction se fait en CI ; sur le Mac, seuls les tests JVM
tournent (si le SDK Android est installé), jamais un émulateur.

## Global Constraints

- Dépôt principal (tâche 1) : contraintes de J11a1 (`nice -n 10`, `cargo -j 3`, `--test-threads=3`, licences par
  `cargo tree`, MPL-2.0 seulement pour UniFFI non modifié derrière la feature `uniffi`).
- Dépôt de l'app : `nice -n 10 ./gradlew --max-workers=3 …` ; commande par défaut des Steps 2 et 4 quand une tâche
  n'en écrit pas : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '<classe de test de la tâche>'`
  (FAIL puis PASS), tests d'émulateur en CI ; tests JVM en local (`testDebugUnitTest`), tests
  d'interface sur émulateur **en CI seulement** ; aucun émulateur ni appareil lancé sur le Mac par un implémenteur.
- Licences des dépendances Android : Apache-2.0, MIT, BSD ou OFL (polices) ; GPL, LGPL seule, AGPL interdites ; JNA prise
  sous Apache-2.0. Relevé par `./gradlew dependencies` et la page de licence de chaque artefact ; listé dans `NOTICE.md`.
- Plateformes : Android 11 (API 30) et plus ; aucune dépendance à Google Play Services.
- Verrou : après 5 min en arrière-plan, contenu caché jusqu'à une biométrie ; liens fermés après 30 s en arrière-plan.
- Budgets (spec §5.31) : démarrage à froid jusqu'à la liste des machines ≤ 1 s ; reconnexion au retour au premier plan
  ≤ 1 s ; première image d'un terminal ≤ 300 ms sur Tailscale (relevés à la main par le propriétaire, notés au
  rapport ; pas une porte de CI).
- Aucun secret dans le dépôt : clé de signature Android dans un secret de la CI (`ANDROID_KEYSTORE_B64`,
  `ANDROID_KEYSTORE_PASSWORD`) ; actions GitHub épinglées par SHA de commit.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français. Aucun code
  GPL lu.

## Review Focus

1. **Une clé humaine utilisable sans biométrie** : `setUserAuthenticationParameters(0, AUTH_BIOMETRIC_STRONG)`,
   `setInvalidatedByBiometricEnrollment(true)` ; une signature humaine sans `BiometricPrompt` lié échoue ; une biométrie
   changée mène au réappairage. → tâche 2 (`human_key_requires_strong_biometric`).
2. **Un geste humain dont le texte diffère de l'action** : l'écran montre le résumé rendu par le démon pour les octets
   exacts envoyés ; l'app n'en compose aucun. → tâche 9 (`human_gesture_shows_daemon_summary`).
3. **Une touche rejouée hors ligne** : aucune saisie de terminal en file ; chat et marques dédoublonnés. → tâche 10
   (`terminal_input_never_queued`, `chat_queue_dedup`).
4. **Une notification rejouée ou forgée** : compteur déjà vu rejeté ; corps d'un autre appareil refusé par le cœur. →
   tâche 11 (`notify_replay_rejected`).
5. **Ce qu'un voleur voit en ouvrant l'app** : après 5 min en arrière-plan, rien (ni cache, ni brouillons, ni aperçu
   dans les applications récentes). → tâche 2 (`lock_hides_content`).

---

### Task 1 : projet, CI, cœur et protobuf à l'étiquette, thème ; liaisons UniFFI (dépôt principal), étiquette `link-v1.1`

**Files (dépôt principal) :** Create `crates/nyris-link/src/{ffi.rs,echo.rs,notify.rs,bin/uniffi-bindgen.rs}`,
`crates/nyris-link/bindings/{kotlin,swift}/` (générés), `crates/nyris-link/uniffi.toml`, `crates/nyris-ui/tokens.json`,
`crates/nyris-link/goldens/*.json` (scénarios du démon enregistrés), `crates/nyris-daemon/tests/goldens.rs` ; Modify `crates/nyris-link/{Cargo.toml,src/lib.rs}`, `crates/nyris-daemon/src/notify/android.rs` (réimporte
`nyris_link::notify`), `crates/nyris-ui/src/tokens.rs` (test d'export), `.github/workflows/*` (contrôle des liaisons),
`THIRD_PARTY_NOTICES.md` (UniFFI, MPL-2.0, adresse de la source).
**Files (dépôt `nyris-android`) :** Create `settings.gradle.kts`, `build.gradle.kts`, `gradle/libs.versions.toml`,
`link/build.gradle.kts`, `app/build.gradle.kts`, `app/src/main/AndroidManifest.xml`, `app/src/main/kotlin/dev/nyris/
android/{MainActivity.kt,theme/Tokens.kt}`, `.github/workflows/{ci.yml,release.yml}`, `README.md`, `LICENSE`, `.gitmodules`.

**Interfaces :**
- Produces (dépôt principal, feature `uniffi`) :
  - `ffi.rs` : objets et fonctions exportés (`#[uniffi::export]`) : `parse_offer(url: String) -> FfiOffer` ;
    `sas_display(s: String) -> String` ; `spki_to_sec1(der: Vec<u8>) -> Option<Vec<u8>>` ; trait étranger
    `#[uniffi::export(with_foreign)] #[async_trait] trait FfiSigner { async fn sign_auth(&self, msg: Vec<u8>) ->
    Result<Vec<u8>, FfiError>; async fn sign_human(&self, msg: Vec<u8>) -> Result<Vec<u8>, FfiError>; fn public_key(&self)
    -> Vec<u8>; fn human_key(&self) -> Option<Vec<u8>>; }` (adapté au `Signer` de J11a2) ; `pair(offer: FfiOffer, name:
    String, kind_hw: String, signer: Arc<dyn FfiSigner>, on_sas: Arc<dyn FfiSasSink>) -> FfiPairOutcome` (`async`) ;
    objet `LinkClient` (au-dessus de `Resilient` de J11b) : `connect(host: FfiHost, device_id, signer) -> LinkClient`,
    `request(bytes: Vec<u8>) -> FfiOutcome` (octets d'un `Request` sans `id` ; rend les octets de la `Response` ou
    `Unknown`), `subscribe(listener: Arc<dyn FfiEvents>)` (trames d'événements et de flux en octets, `PathChanged`,
    `Reconnecting`, `ResultUnknown`), `human_request(bytes) -> FfiOutcome` (défi, `sign_human`, requête prouvée),
    `trace_log() -> Vec<FfiTrace>`, `close()` ; `notify_open(key: Vec<u8>, host_id, device_id, sealed: Vec<u8>) ->
    Option<Vec<u8>>` ; `Predictor` (écho prédictif, ci-dessous) ; feature `test-host` en plus : `start_test_host(…)`
    pour les tests de contrat sur JVM et simulateur ;
  - le protobuf traverse en **octets** : l'app décode avec Wire (Kotlin) ou swift-protobuf (Swift) ; UniFFI ne porte
    aucun type de `v1` ;
  - `echo.rs` : `pub struct Predictor` : `typed(&mut self, ch: char, cursor: (u16, u16), alt_screen: bool, echo_off:
    bool) -> Option<Overlay>` (imprimable seulement ; rien en écran alternatif, en écho coupé, ni après une touche de
    contrôle tant que l'image suivante n'est pas venue) ; `frame(&mut self, grid_row: &str, cursor) -> Vec<Overlay>`
    (confirme ou efface) ; `mode(&mut self, m: EchoMode, rtt: Duration)` (`Off`, `Auto` = actif au-delà de 30 ms,
    `Always`) ;
  - `notify.rs` : `seal`, `open` (déplacés de J11c, mêmes signatures ; vecteurs de J11c relus) ; **si le Step 0 de J11c
    T3 a retenu Web Push (RFC 8291)**, `open` déchiffre `aes128gcm` par ECDH P-256 (`ring`) avec la clé privée
    `p256dh` gardée par l'app, et `FfiSigner` n'y sert pas : le cœur expose `webpush_keys() -> (p256dh, auth)` et
    `notify_open` prend la clé privée en octets ;
  - `bin/uniffi-bindgen.rs` : `uniffi::uniffi_bindgen_main()` ; liaisons générées par `nice -n 10 cargo run -j 3 -p
    nyris-link --features uniffi --bin uniffi-bindgen -- generate --library target/debug/libnyris_link.<ext> --language
    kotlin --language swift --out-dir crates/nyris-link/bindings/` ; un job de CI les régénère et échoue sur un écart ;
  - `goldens/` : test `record_goldens` du démon (`NYRIS_REGEN_GOLDENS=1` réécrit, sinon compare) : démon réel, appareil
    de test, `Recorder` de J11a1 ; scénarios `status`, `projects`, `terminal_attach`, `terminal_input`, `chat_attach`,
    `chat_send`, `chat_respond`, `approval_answer`, `activity_list`, `attention_set`, `pair_pending`, `human_challenge`,
    `full_access_with_proof`, `remote_host_list` ; rejoués par les deux apps contre le faux hôte ;
  - `tokens.json` : écrit par le test `export_mobile_tokens` de `nyris-ui` (`NYRIS_REGEN_TOKENS=1`), relu sinon :
    couleurs claires et sombres de `NyrisTokens` et du thème (fond, texte, accent ambre `#e0a458`, graphite
    `#0e0f11`, huit teintes de machine), rayons, espacements, tailles de police.
- Produces (dépôt `nyris-android`) :
  - sous-module `core` à `link-v1.1` ; `link/` : tâche Gradle `buildRust` (`cargo ndk -t arm64-v8a -t x86_64 build -p
    nyris-link --features uniffi --release`, appelée par la CI ; en local, seulement si `ANDROID_NDK_HOME` est posé) ;
    sources Kotlin des liaisons ajoutées au module ; Wire génère les classes depuis `core/proto` ;
  - `theme/Tokens.kt` généré depuis `core/crates/nyris-ui/tokens.json` par une tâche Gradle (`generateTokens`) ;
    `NyrisTheme` (Compose `MaterialTheme` avec ces couleurs ; accent unique) ;
  - `ci.yml` : tests JVM (avec la bibliothèque du cœur construite pour l'hôte Linux, feature `test-host`), construction
    `assembleDebug`, tests d'interface sur émulateur (API 30 et la dernière), `--max-workers=3` ; `release.yml` : sur
    étiquette `v*`, `assembleRelease` signé par les secrets, APK attaché à la publication GitHub, AAB en artefact.
- [ ] **Step 0 :** dépôt principal à `link-v1.0` ; versions d'UniFFI, d'AGP, de Kotlin, de Compose, de Wire, de
  CameraX, de ZXing, du connecteur UnifiedPush relevées (dernières stables) et notées ; licences contrôlées (UniFFI
  MPL-2.0 : seulement sous la feature ; `cargo tree -p nyris-daemon -e normal` ne contient **pas** `uniffi`).
- [ ] **Step 1 : tests rouges (dépôt principal)** : `ffi_roundtrip_offer` ; `predictor_confirms` ; `predictor_erases_on_
  mismatch` ; `predictor_off_in_alt_screen_and_echo_off` ; `predictor_auto_threshold_30ms` ; `notify_vectors_from_core`
  (vecteurs de J11c, ouverts par `nyris_link::notify::open`) ; `uniffi_not_in_daemon_tree` (test qui lit `cargo
  metadata` : `nyris-daemon` et `nyris-app` ne dépendent pas d'`uniffi`) ; `export_mobile_tokens` ; `bindings_up_to_date`
  (CI).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-link --features uniffi,test-host -- --test-threads=3` et
  `nice -n 10 cargo test -j 3 -p nyris-ui -- --test-threads=3 export_mobile_tokens` ; le démon change (`notify/android.rs`,
  `tests/goldens.rs`) : `nice -n 10 cargo build -j 3 -p nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 -p nyris-daemon -- --test-threads=3 record_goldens vectors_notify seal_open` et le clippy Windows du
  démon (commande de J11a1) → FAIL.
- [ ] **Step 3 :** implémenter ; générer les liaisons ; fusion dans le dépôt principal (règle du propriétaire : relu, CI
  verte) ; poser et pousser l'étiquette annotée `link-v1.1`.
- [ ] **Step 4 : dépôt `nyris-android`** : créer le dépôt, le sous-module à `link-v1.1`, les modules, la CI ; tests
  `AppStartsTest` (JVM, Robolectric non requis : vue-modèle d'accueil) et `tokens_generated` ; CI verte sur la
  première branche.
- [ ] **Step 5 :** commits « nyris-link : liaisons UniFFI, écho prédictif, notifications dans le cœur, jetons
  exportés » (dépôt principal) et « android : projet, CI, cœur à link-v1.1, thème » (dépôt de l'app).

### Task 2 : clés (Keystore), biométrie pour la clé humaine, signature `suspend`, « Verrou », preuves `auth` et `human`

**Files :** Create `app/src/main/kotlin/dev/nyris/android/keys/{KeyStoreSigner.kt,Biometric.kt,KeyHw.kt}`,
`app/src/main/kotlin/dev/nyris/android/ui/lock/{LockScreen.kt,AppLock.kt}` ; Test : `app/src/test/…/keys/KeyHwTest.kt`,
`AppLockTest.kt`, `app/src/androidTest/…/keys/KeyStoreSignerTest.kt` (émulateur, CI).

**Interfaces :**
- Consumes : `FfiSigner`, `spki_to_sec1` (tâche 1).
- Produces :
  - `KeyStoreSigner(hostAlias: String) : FfiSigner` : clé de lien `link-<hôte>` (EC `secp256r1`, `PURPOSE_SIGN`,
    `DIGEST_SHA256`, `setUserAuthenticationRequired(false)`, `setIsStrongBoxBacked(true)` si
    `FEATURE_STRONGBOX_KEYSTORE`, sinon TEE) ; clé humaine `human-<hôte>` (`setUserAuthenticationRequired(true)`,
    `setUserAuthenticationParameters(0, AUTH_BIOMETRIC_STRONG)`, `setInvalidatedByBiometricEnrollment(true)` ; aucune
    biométrie enrôlée → `AUTH_BIOMETRIC_STRONG or AUTH_DEVICE_CREDENTIAL`, `key_hw = "code"`) ; `public_key()` =
    `spki_to_sec1(certificate.publicKey.encoded)` ; `sign_auth` sans invite ; `sign_human` : `Signature.initSign`,
    `BiometricPrompt` avec `CryptoObject(signature)`, résultat DER ; `KeyPermanentlyInvalidatedException` →
    `FfiError::HumanKeyInvalidated` (l'app dit « La biométrie a changé : réappairez cette machine »).
  - `KeyHw.describe(): String` : « StrongBox, biométrie », « TEE, biométrie », « TEE, code ».
  - `AppLock` : horodatage de passage en arrière-plan ; au retour après 5 min, `LockScreen` couvre tout jusqu'à une
    biométrie (`BIOMETRIC_STRONG or DEVICE_CREDENTIAL` pour le verrou seul) ; `FLAG_SECURE` posé pendant le verrou
    (aperçu des applications récentes vide) ; réglage « Verrou » activé par défaut.
- [ ] **Step 1 : tests rouges** : JVM `key_hw_labels`, `lock_after_5min` (horloge simulée), `lock_hides_content` ;
  émulateur `human_key_requires_strong_biometric` (signature sans authentification → `UserNotAuthenticatedException`),
  `link_key_signs_without_prompt`, `sec1_public_key_65_bytes`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` → FAIL (tests d'émulateur : CI).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS en local ; CI verte (émulateur).
- [ ] **Step 5 :** commit « android : clés du Keystore, biométrie pour la clé humaine, verrou ».

### Task 3 : appairage — caméra, collage, lien, confirmation ; carte « Nouvel appareil »

**Files :** Create `app/src/main/kotlin/dev/nyris/android/ui/pair/{PairScreen.kt,QrScanner.kt,ConfirmScreen.kt,
NewDeviceCard.kt}`, `model/PairViewModel.kt`, `store/Hosts.kt` ; Modify `AndroidManifest.xml` (filtre d'intention
`nyris://pair`, permission `CAMERA`) ; Test : `PairViewModelTest.kt` (JVM), `PairFlowTest.kt` (Compose UI Test, CI).

**Interfaces :**
- Consumes : `parse_offer`, `pair`, `FfiSasSink` (tâche 1), `KeyStoreSigner` (tâche 2), événement `pair_pending` et
  `human_request` (J11a2).
- Produces :
  - `QrScanner` : CameraX `ImageAnalysis` + ZXing `QRCodeReader` ; un QR dont le texte commence par `nyris://pair?c=`
    passe à la confirmation ; autre chose → « Ce QR n'est pas un code Nyris » ;
  - « Coller un code » (presse-papiers ou saisie) ; lien `nyris://pair?c=…` ouvert par le système (paramètre de
    requête, jamais un fragment) ;
  - `ConfirmScreen` : machine, OS, chemins, portée, nom du téléphone modifiable (défaut : modèle de l'appareil) ;
    « Appairer » → `pair(…)` ; le code s'affiche dès `on_sas` (3 + 3, chasse fixe) avec « En attente de
    l'acceptation… » ; erreurs mappées aux textes de la table commune ;
  - `Hosts` (stockage privé de l'app, JSON) : `host_id`, nom, surnom, OS, `host_static`, routes, `device_id`, alias des
    clés, dernier chemin ;
  - `NewDeviceCard` : à `pair_pending` reçu d'un hôte où ce téléphone est `control`, carte avec le code ; « Accepter »
    → `human_request(PairDecision { accept: true })` (biométrie), « Refuser » → `PairDecision { accept: false }`.
- [ ] **Step 1 : tests rouges** : JVM `offer_from_paste`, `offer_from_deep_link`, `errors_mapped` (chaque code de
  J11a2 → texte de la table) ; contrat `pair_against_test_host` (bibliothèque du cœur pour l'hôte, `start_test_host`,
  appairage accepté, code identique) ; Compose `pair_flow_simulated_qr` (QR simulé → confirmation → code affiché →
  machine ajoutée) ; `new_device_card_requires_biometric`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : appairage par QR, code ou lien, confirmation à code ».

### Task 4 : machines — liste, modifier, retirer, états, journal de connexion ; vie de l'app

**Files :** Create `ui/hosts/{HostsScreen.kt,EditHostSheet.kt,ConnectionLogScreen.kt}`, `model/{HostsViewModel.kt,
Links.kt}` ; Test : `HostsViewModelTest.kt`, `LinksLifecycleTest.kt`, `HostsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `LinkClient` (tâche 1), `Hosts` (tâche 3), `RemoteHostList` (hôtes joints par une machine, J11a2).
- Produces :
  - `Links` : un `LinkClient` par machine, ouvert au premier plan, fermé 30 s après le passage en arrière-plan
    (`ProcessLifecycleOwner`), rouvert au retour (≤ 1 s, budget relevé à la main) ; aucune tâche de fond ;
  - `HostsScreen` : machines appairées et celles qu'elles joignent (`RemoteHostList` de chacune, marquées « par
    <machine> », ouvertes par rebond `HostTunnelOpen`) ; état et chemin (« Wi-Fi » pour une adresse du réseau local,
    « Tailscale », « relais ») ; pastille de pression si `hosts.v1` (J11f) est annoncée, sinon rien ;
  - « Modifier » : surnom, chemins (adresses ajoutées ou retirées ; clé épinglée inchangée ; un chemin faux échoue à la
    poignée de main, montré) ; « Connecter » ; « Retirer » (efface localement, clés du Keystore supprimées ; rappel du
    texte de la table) ;
  - `ConnectionLogScreen` : `trace_log()` (identifiant, chemin, étape, durée, erreur), copiable.
- [ ] **Step 1 : tests rouges** : `links_close_after_30s_background` ; `links_reopen_on_foreground` ;
  `path_label_rules` ; `edit_routes_keeps_pin` ; `remove_deletes_keys` ; contrat `hosts_against_test_host` (golden :
  `GetStatus`, `RemoteHostList`) ; Compose `hosts_list_states`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : machines, chemins, journal de connexion ».

### Task 5 : accueil d'une machine — espaces par projet et groupe

**Files :** Create `ui/host/HostHomeScreen.kt`, `model/HostHomeViewModel.kt` ; Test : `HostHomeViewModelTest.kt`,
`HostHomeScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `ProjectList`, `WorkspaceList`, groupes de J3, états d'agents (J6) par `LinkClient`.
- Produces : liste des projets, leurs groupes et espaces (ordre de la barre de gauche du bureau, J3d), pastilles
  d'agents (au travail, attend, fini) en icône et en mot ; toucher un espace ouvre ses onglets (tâche 9) ; tirer pour
  rafraîchir.
- [ ] **Step 1 : tests rouges** : `projects_grouped_like_sidebar` (golden du démon) ; `agent_badges_text_and_icon`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : accueil d'une machine, espaces par projet et groupe ».

### Task 6 : agents — liste de toutes les machines, glisser, « Besoin de vous »

**Files :** Create `ui/agents/{AgentsScreen.kt,NeedsYouCard.kt,SwipeRow.kt}`, `model/AgentsViewModel.kt` ; Test :
`AgentsViewModelTest.kt`, `AgentsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `ActivityList`, `ActivityChanged`, `ApprovalAnswer` (J10c) ; `AttentionSet` (J11c) ; cartes de
  permission du chat (J7) et terminaux `blocked{permission}` (J6) ; `OrchGateResolve` (portes `--human`, J10) ;
  demandes des sous-agents vues depuis le fil parent (J7, J10c).
- Produces :
  - onglet « Agents » : agents de toutes les machines connectées, sections « Besoin de vous », « Au travail »,
    « Terminés » ; « Marquer comme lu » (`ActivityMark`) ;
  - glisser : « Classer » (`AttentionSet { settle }`), « Plus tard » (1 h, ce soir, demain), « Archiver »
    (`ActivityMark` `CLEAR`) ; barre « Annuler » 5 s avant l'envoi (rien ne part pendant ce délai) ; hors ligne : en
    file (tâche 10) ;
  - `NeedsYouCard` : question ou permission (« Oui », « Non » : réponses ordinaires, sans biométrie ; « Oui, et ne plus
    demander » : geste humain, tâche 9), proposition d'`approve` (`ApprovalAnswer`), porte `--human`, demande d'un
    sous-agent montrée dans la carte du fil parent (l. 678).
- [ ] **Step 1 : tests rouges** : `agents_sorted_needs_you_first` ; `swipe_undo_sends_nothing` ;
  `swipe_settle_sends_client_op_id` ; `yes_once_no_biometric` ; `widen_permission_needs_human` ; `subagent_request_in_
  parent_card` ; contrat `approval_answer_golden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : agents de toutes les machines, glisser avec annulation, besoin de vous ».

### Task 7 : session terminal — rendu, historique, sélection, touches, rail, en direct, écho prédictif, taille

**Files :** Create `ui/terminal/{TerminalScreen.kt,GridCanvas.kt,KeyRow.kt,SmartRail.kt,Selection.kt}`,
`model/TerminalViewModel.kt` ; Test : `TerminalViewModelTest.kt`, `GridModelTest.kt`, `TerminalScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `TerminalAttach` et ses images de lignes (J2), `TerminalScrollback`, `TerminalInput`, `TerminalResize`,
  `DataGap` ; `Predictor` (tâche 1) ; retour de taille à 3 s tenu par le démon (J11a1).
- Produces :
  - `GridCanvas` : grille dessinée en Compose `Canvas` (JetBrains Mono, couleurs et attributs des cellules de J2) ;
    historique : 2 000 lignes à l'ouverture, plus au défilement ; pincer pour zoomer par paliers (50 % à 200 %) ;
  - sélection par appui long, poignées, « Copier » ;
  - `KeyRow` : Échap, Tab, ⇧Tab, flèches, Ctrl, Alt, ⇧ (verrouillables par double appui) ; `SmartRail` : réponses
    fréquentes (`1`, `2`, `y`, `continue`) ;
  - modes « En direct » (chaque touche part) et « Ligne » (envoi à Entrée) ; champ sans autocorrection par défaut
    (`KeyboardOptions(autoCorrect = false)`) ;
  - écho prédictif par `Predictor` (réglage « Désactivé / Automatique / Toujours »), caractère souligné et atténué ;
  - taille : réglage « Adapter le terminal au téléphone » (oui par défaut) → le téléphone envoie sa taille en
    tapant ou en ouvrant (il devient pilote) ; non → grille rognée avec zoom ; un appareil `read` n'envoie jamais de
    taille ni de saisie (rangée de saisie absente) ;
  - hors ligne : rangée grisée « Hors ligne — la saisie reprendra à la reconnexion » (règle 2).
- [ ] **Step 1 : tests rouges** : `grid_applies_line_frames` (goldens de J2 rejoués) ; `scrollback_2000_then_more` ;
  `predictive_echo_overlay` ; `control_key_suspends_prediction` ; `read_scope_no_input_row` ; `offline_input_disabled`
  ; `resize_on_type_when_fit` ; contrat `terminal_attach_golden` (faux hôte) ; Compose `key_row_sends_escape_sequences`
  (Échap `\x1b`, ⇧Tab `\x1b[Z`, flèches `\x1b[A`…).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte ; première image relevée à la
  main (≤ 300 ms sur Tailscale) par le propriétaire.
- [ ] **Step 5 :** commit « android : session terminal native, touches, rail, écho prédictif ».

### Task 8 : session chat — transcription, cartes, composer (`@`, `/`, photo, appareil photo), puce modèle

**Files :** Create `ui/chat/{ChatScreen.kt,Composer.kt,PermissionCard.kt,ModelChip.kt}`, `model/ChatViewModel.kt` ;
Test : `ChatViewModelTest.kt`, `ChatScreenTest.kt` (CI).

**Interfaces :**
- Consumes : flux du chat de J7 (`ChatAttach` avec `after_seq`, transcription, outils, cartes), `ChatSend`
  (`message_id`), `ChatRespond`, `ChatSetOptions`, commandes `/` de l'agent (J7), `FileSearch` (J9) pour `@`.
- Produces : transcription sans bulles (J7 décision 10) ; outils repliés ; cartes de permission (« Oui », « Non » sans
  biométrie ; « Oui, et ne plus demander » → geste humain) ; composer : `@` ouvre la recherche de fichiers et dossiers
  de l'espace, `/` les commandes de l'agent, photo par le Photo Picker, appareil photo par `TakePicture` (l. 680) ;
  puce du modèle et options ; vue par défaut « chat » ou « terminal » par appareil, et par onglet (appui long sur
  l'onglet).
- [ ] **Step 1 : tests rouges** : `transcript_from_after_seq` ; `send_has_message_id` ; `at_opens_file_search` ;
  `slash_lists_agent_commands` ; `photo_attached_as_image_part` ; `view_default_per_tab` ; contrat `chat_golden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : session chat, composer, photo et appareil photo ».

### Task 9 : onglets d'un espace, nouvel onglet, lancer un agent ; gestes humains (accès complet)

**Files :** Create `ui/workspace/{TabsSheet.kt,NewTabSheet.kt}`, `ui/human/HumanGestureSheet.kt`,
`model/{WorkspaceViewModel.kt,HumanGesture.kt}` ; Test : `WorkspaceViewModelTest.kt`, `HumanGestureTest.kt`,
`TabsSheetTest.kt` (CI).

**Interfaces :**
- Consumes : `LayoutGet` (J4), `TerminalCreate`, lancement d'agent (J6, J8b), `HumanChallenge` et `human_request`
  (J11a2 par le cœur), `KeyStoreSigner.sign_human` (tâche 2).
- Produces :
  - `TabsSheet` : onglets groupés « Besoin de vous », « Au travail », « Au repos » ; sélection multiple et « Fermer la
    sélection » (sauf épinglés, confirmé) ;
  - `NewTabSheet` : « Terminal » ou « Agent » (agent, modèle, invite) ; lancer un agent sur l'espace **sans** toucher
    la fenêtre du bureau (l. 638) ;
  - `HumanGesture.run(request)` : `HumanChallenge { request_bytes }` → montre **le résumé du démon** tel quel (« Lancer
    Claude en accès complet dans api-fix, sur mac-mini ») → « Confirmer avec la biométrie » → requête prouvée par le
    cœur ; refus ou échec → rien d'envoyé ; utilisé par l'accès complet, « Oui, et ne plus demander », la confiance
    d'un dépôt, accepter un appareil, révoquer un autre appareil.
- [ ] **Step 1 : tests rouges** : `tabs_grouped` ; `bulk_close_skips_pinned` ; `launch_agent_request_shape` (golden) ;
  `human_gesture_shows_daemon_summary` (le texte affiché est celui de `Challenge.summary`, aucun autre) ;
  `human_gesture_cancel_sends_nothing` ; contrat `full_access_with_proof` (faux hôte qui vérifie la preuve).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : onglets, nouvel onglet, gestes humains par biométrie ».

### Task 10 : hors ligne — file du chat et des marques, brouillons, derniers messages

**Files :** Create `store/{Outbox.kt,Drafts.kt,RecentCache.kt}` ; Modify `model/{ChatViewModel.kt,AgentsViewModel.kt}`
; Test : `OutboxTest.kt`, `DraftsTest.kt`, `RecentCacheTest.kt`.

**Interfaces :**
- Consumes : `LinkClient` (`Outcome::Unknown`, `Connected`), `ChatSend.message_id`, `AttentionSet.client_op_id`.
- Produces :
  - `Outbox` (fichier privé, par machine) : messages de chat et marques d'attention en file, envoyés **dans l'ordre** à
    la reconnexion, avec leur `message_id` ou `client_op_id` d'origine (dédoublonnés par le démon) ; marqués « Envoyé »
    à la réponse ; « résultat inconnu » montré tel quel pour toute autre requête (règle 3) ;
  - `Drafts` : brouillons du chat, des invites, du commit, de la revue, du nouvel espace, gardés sur l'appareil ;
  - `RecentCache` : derniers messages de chaque chat ouvert, montrés au relancement pendant la reconnexion ; effacés
    à « Retirer » une machine ; cachés par le verrou ;
  - saisie de terminal jamais en file (règle 2).
- [ ] **Step 1 : tests rouges** : `chat_queue_in_order` ; `chat_queue_dedup` (reconnexion double → même `message_id`) ;
  `marks_queued_with_op_id` ; `terminal_input_never_queued` ; `drafts_survive_restart` ; `recent_shown_while_
  reconnecting` ; `unknown_result_not_resent`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : file hors ligne, brouillons, derniers messages ».

### Task 11 : notifications UnifiedPush et liens profonds ; réglages, accueil

**Files :** Create `push/{PushReceiver.kt,NotifyKeys.kt,Channels.kt}`, `ui/settings/*.kt`, `ui/onboarding/
OnboardingScreen.kt`, `DeepLinks.kt` ; Modify `AndroidManifest.xml` (récepteur UnifiedPush, liens `nyris://h/…`) ;
Test : `PushReceiverTest.kt`, `NotifyKeysTest.kt`, `DeepLinksTest.kt`, `SettingsTest.kt` (CI).

**Interfaces :**
- Consumes : `NotifyRegister { unifiedpush }`, `NotifyRegistration.key`, `NotifySettingsSet`, `NotifyUnregister`
  (J11c) ; `notify_open` (tâche 1) ; vecteurs de J11c.
- Produces :
  - **Décision du plan (« à préciser au plan », spec §5.21)** : la clé de notification de chaque hôte est chiffrée par
    une clé AES-256-GCM du Keystore **sans authentification de l'utilisateur** (`setUserAuthenticationRequired(false)`,
    StrongBox si présent), le chiffré rangé dans le stockage privé ; le récepteur la déchiffre sans invite — pourquoi :
    le récepteur UnifiedPush tourne app verrouillée et sans l'utilisateur.
  - `PushReceiver` (connecteur UnifiedPush) : nouveau point → `NotifyRegister` sur chaque machine (si J11c a retenu
    Web Push : avec `p256dh` et `auth` du connecteur, champs 3 et 4 de `NotifyRegister`) ; message → corps
    passé à `notify_open` (aucune clé ne correspond → ignoré) ; compteur ≤ dernier vu pour cet hôte → rejeté ;
    `clear` → `NotificationManager.cancel` de la notification de l'activité ; sinon notification dans le canal du type
    (« Agent fini », « Agent en attente », « Messages ») avec le lien profond chiffré `nyris://h/<host>/a/<activity>` ;
    aucun distributeur installé → Réglages explique « Installez ntfy (ou un autre distributeur UnifiedPush) ».
  - `DeepLinks` : `nyris://h/<host>/a/<activity>` ouvre l'agent ou la carte visée ; `nyris://pair?c=…` (tâche 3).
  - Réglages (table commune) : apparence, langue (français, anglais ; langue par app), vue par défaut, terminal,
    notifications (par machine : `NotifySettingsSet { hosts, presence }`), verrou, à propos (`versionName`, version du
    cœur, protocole), journal de connexion, dépannage (pare-feu, Tailscale, relais) ; marges des régions réservées
    respectées (`WindowInsets`, l. 657).
  - Accueil au premier lancement (table commune) ; permission `POST_NOTIFICATIONS` demandée à l'étape « Notifications ».
- [ ] **Step 1 : tests rouges** : `notify_open_vectors` (vecteurs de J11c) ; `notify_replay_rejected` ;
  `clear_cancels_notification` ; `endpoint_registered_on_all_hosts` ; `deep_link_routes` ; `settings_presence_sent` ;
  `onboarding_once` ; émulateur `channels_created`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte. La réception réelle par un
  distributeur (ntfy pour Android) se vérifie à la main (vérification manuelle ci-dessous).
- [ ] **Step 5 :** commit « android : notifications UnifiedPush, liens profonds, réglages, accueil ».

### Task 12 : accessibilité, goldens, construction publiée (APK), bout en bout

**Files :** Create `NOTICE.md`, `app/src/androidTest/…/EndToEndTest.kt`, `docs/verification-manuelle.md` ; Modify les
écrans (descriptions TalkBack), `.github/workflows/release.yml` ; dépôt principal : `docs/features.md`.

- [ ] **Step 1 : accessibilité** (spec §5.32) : chaque contrôle a une description TalkBack ; cibles de 48 dp ; texte à
  200 % sans troncature des actions ; état jamais par la couleur seule ; code d'appairage lu chiffre par chiffre ;
  tests `talkback_labels_present` (Compose : `onAllNodes(hasClickAction()).assertAll(hasContentDescription() or
  hasText())`), `font_scale_200`.
- [ ] **Step 2 : goldens** : chaque scénario enregistré du démon (dossier `goldens/` de `core/crates/nyris-link`) rejoué
  contre le faux hôte en tests JVM (`ContractTest.kt`) ; la CI tourne sur chaque étiquette du protocole.
- [ ] **Step 3 : bout en bout (CI)** : job Linux : démon du sous-module construit, `nyris serve --bind 127.0.0.1
  --no-pairing`, `nyris pair --json` sous un pseudo-terminal (`script -q`) qui répond « o » ; l'émulateur
  (`10.0.2.2`) colle le code, s'appaire, ouvre un terminal, tape `echo nyris`, lit la sortie ; un agent de test qui
  finit, app de bureau absente → le faux `curl` du démon reçoit un corps que l'app de test ouvre.
- [ ] **Step 4 : publication** : `release.yml` sur étiquette `v0.1.0` : APK signé attaché à la publication GitHub, AAB
  en artefact ; l'envoi sur Google Play se fait à la main par le propriétaire depuis l'AAB (outils de boutique, J14) ;
  `NOTICE.md` (licences de chaque dépendance, Orca, polices OFL, UniFFI MPL-2.0 avec l'adresse de sa source).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous, une branche et une fusion à part) ; commit
  « android : accessibilité, goldens, publication, bout en bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : appairage par QR sur un vrai téléphone (même
code), terminal et taille rendue au bureau 3 s après le départ, permission, accès complet avec empreinte, passage
Wi-Fi → 4G → Wi-Fi (Tailscale ou relais, retour au direct), notification réelle par l'app ntfy (distributeur), retrait
quand l'agent est vu sur le Mac, révocation depuis le Mac (déconnecté dans la seconde), TalkBack sur l'appairage et un
terminal.

## `docs/features.md` : lignes de J11d (dépôt principal)

Une ligne partagée avec J11e reste `[~]` « Android (J11d) ; iOS : J11e » ; **le dernier fusionné des deux** la passe à
`[x]`.

| Ligne | Après J11d | Tâche |
|---|---|---|
| 577 écho prédictif | `[~]` « cœur et Android (J11d) ; iOS J11e ; bureau J11f » | 1, 7 |
| 621 appairage LAN, Tailscale, direct | `[~]` → `[x]` au dernier fusionné de J11d, J11e | 3 |
| 622 appairage par le relais | `[~]` → `[x]` idem | 3 |
| 623 taille tenue par le téléphone | `[~]` « téléphones (J11d, J11e) ; puce J11f » | 7 |
| 624 plusieurs hôtes, modifier sans réappairer | `[~]` → `[x]` au dernier de J11d, J11e | 4 |
| 627 agents de toutes les machines | `[~]` → `[x]` idem | 6 |
| 628 espaces de toutes les machines, accueil | `[~]` → `[x]` idem | 5 |
| 629 terminal | `[~]` → `[x]` idem | 7 |
| 630 chat | `[~]` → `[x]` idem | 8 |
| 631 file hors ligne, brouillons | `[~]` → `[x]` idem | 10 |
| 632 onglets | `[~]` → `[x]` idem | 9 |
| 638 lancer un agent, confier | `[~]` « lancer (J11d, J11e) ; confier J11g, J11h » | 9 |
| 649 notifications | `[~]` « Android (J11d) ; iOS J11e ; APNs et FCM J14 » | 11 |
| 651 réglages | `[~]` « téléphones (J11d, J11e) ; navigateur J12 ; voix J14 » | 11 |
| 652 accueil | `[~]` → `[x]` au dernier de J11d, J11e | 11 |
| 657 modules natifs | `[~]` « retrait et marges (J11d, J11e) ; Play Store J14 » | 11 |
| 658 outils de publication | `[~]` « APK sur GitHub (J11d) ; fastlane J14 » | 12 |
| 675 file hors ligne, classer, reporter | `[~]` → `[x]` au dernier de J11d, J11e (démon J11c) | 6, 10 |
| 676 glisser avec annulation | `[~]` → `[x]` idem | 6 |
| 678 demandes des sous-agents | `[~]` → `[x]` idem | 6 |
| 680 appareil photo | `[~]` → `[x]` idem | 8 |
| 682 diagnostic, traces | `[~]` → `[x]` idem (traces J11b) | 4 |
| 683 approuver un appareil depuis le téléphone | `[~]` → `[x]` idem (démon J11a2) | 3 |
| 687 client natif partageant le runtime | `[~]` → `[x]` idem | 1 |

Lignes déplacées hors de J11 (notes ajoutées à la dernière tâche, sans case) : l. 646 (navigateur, J12), 647, 648
(voix, J14), 653, 654, 655, 656 (J14), 662, 663, 664 (J14).

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier Android (fichiers, git, revue, PR, nouvel espace, tâches, historique, commandes rapides, comptes, MCP, machine, liens d'invite) | J11g |
| `Predictor` dans l'app de bureau | J11f T7 |
| Pastille de pression (`hosts.v1`) | J11f, puis cet écran la lit déjà |
| Envoi automatique sur Google Play (fastlane), Live Updates, widgets | J14 |

## Self-review

- **Couverture** : §5.25 « Socle commun » → 1 (cœur, liaisons, tests de contrat), 2 (clés, verrou), 4 (vie de l'app),
  11 (langues), 12 (distribution) ; « Piloter » → 3 à 11, une puce pour une tâche ; §5.16 → 7 ; §5.21 Android → 11 ;
  §6 « Apps mobiles » → tests de chaque tâche, goldens 12 ; §7 : douze tâches, une pour une.
- **Étiquettes** : départ `link-v1.0`, pose `link-v1.1` (tâche 1), J11e part de `link-v1.1`.
- **Types** : `FfiSigner`, `LinkClient`, `Predictor`, `notify_open` (1) repris en 2–11 et par J11e ; `HumanGesture`
  (9) repris en 3, 6, 8 ; `Outbox` (10) repris en 6, 8.
- **Review Focus** : chaque ligne a son test.
