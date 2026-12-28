# J11k1 — Cœur mobile : `nyris-link-ffi`, JNI, XCFramework, CI des bibliothèques : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** douzième plan de J11 dans l'ordre du §10 de la spec (**J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 →
(J11k2 ∥ J11l) → …**), 6 tâches, dépôt `nyris`. Il part de `main` **après la fusion de J11c et de J11d** (donc de J11a1,
J11a2, J11b) : il consomme le cœur `nyris-link` (Noise, WebSocket, preuves, limites, faux hôte `test-host`, enregistreur
de goldens : J11a1), le canal d'appairage côté client (J11b), les chemins et la bascule (J11c T8) et les contrats
`link.v1`, `link.relay.v1`, `notify.v1`. Il ne sert aucune requête et n'ajoute **aucun numéro** du protocole. Il livre aux
deux dépôts d'apps, à chaque étiquette `link-v*`, les bibliothèques et le « kit » dont J11k2 (Android) et J11l (iOS)
partent, en parallèle, après sa fusion.

**Goal :** « le cœur `nyris-link` s'ouvre aux apps par une petite interface C écrite à la main » (spec §4, §5.28, §15
R6) : `include/nyris_link.h` vérifié par un client C compilé en test ; `io.nyris.link.NativeLink` sous Android (JNI) et
`actor LinkClient` sous iOS (module C dans `NyrisLink.xcframework`) ; à chaque étiquette, la CI publie les bibliothèques
(Android `arm64-v8a`, `x86_64` ; iOS `aarch64-apple-ios`, `aarch64-apple-ios-sim`), leurs variantes de test (faux hôte),
`proto/`, les goldens du démon, les thèmes « Atelier » en Compose et SwiftUI et les vecteurs de l'écho prédictif.

**Architecture :**
- **Crate neuf `crates/nyris-link-ffi`** (`crate-type = ["staticlib", "cdylib", "rlib"]`) : `include/nyris_link.h`
  (écrit à la main, source de vérité de l'interface), `src/lib.rs` (fonctions `extern "C"`, garde `catch_unwind`),
  `src/core.rs` (runtime tokio sur un fil à lui, table des poignées), `src/callbacks.rs` (rappels, copie des octets),
  `src/session.rs` (session de lien d'un hôte, générations), `src/pair.rs` (opération d'appairage), `src/sign.rs`
  (signatures en attente), `src/codes.rs` (codes de retour), `src/test_host.rs` (feature `test-host`), `src/jni.rs`
  (feature `jni`).
- **Contrat de l'interface** : section `// J11k1 (interface C)` de `proto/nyris/v1/link.proto` (paquet `nyris.v1`,
  messages neufs hors `Envelope`, aucun numéro des blocs du coordinateur ; place réservée par J11a1, « Reports »).
- **Android** : bibliothèque Gradle `crates/nyris-link-ffi/android/` (AAR `nyris-link`), Kotlin
  `io.nyris.link.{NativeLink,LinkCore,LinkEvent,Codes}`.
- **iOS** : `crates/nyris-link-ffi/apple/` : `module.modulemap`, script `build-xcframework.sh`, paquet Swift
  `NyrisLinkKit` (`actor LinkClient`).
- **Kit et CI** : `.github/workflows/mobile-libs.yml`, `crates/nyris-link-ffi/scripts/{package-kit.sh,host-testing.sh}`,
  `crates/nyris-daemon/tests/mobile_goldens.rs` (scénarios des apps).
- **Jetons et écho** : `crates/nyris-ui/src/mobile_export.rs`, `crates/nyris-ui/examples/export_mobile_themes.rs` ;
  `crates/nyris-term/src/predict.rs`, `crates/nyris-term/predict_vectors.json`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10 ; `nyris-link` (J11a1, `snow` ≥ 0.9.5,
`tokio-tungstenite`, `ring`) ; **`jni`** (« MIT OR Apache-2.0 », version et licence vérifiées par la tâche 3, seul
crate neuf de ce plan) ; `cargo-ndk` (outil de CI, « MIT OR Apache-2.0 », version vérifiée par la tâche 5) ; Android
Gradle Plugin, Kotlin, Android NDK, JUnit 4, AndroidX Test (Apache-2.0) ; Xcode (dernière stable du runner macOS),
Swift 6, XCTest. Versions des outils non-Rust : la dernière stable au moment de la tâche, écrite dans
`gradle/libs.versions.toml` et dans le workflow, notée au rapport ; aucune écrite de mémoire.

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §3 (crates
neufs : `jni` ; dépôts ; « Machine du propriétaire ») ; §4 « Liaison du cœur aux apps » ; §5.3 (clés P-256, signature
par rappel) ; §5.4 (poignée de main, `DeviceProof`, vie) ; §5.5 gardes 3 et 4 ; §5.8 (appairage côté appareil) ; §5.14
(chemins, reconnexion, traces) ; §5.19 « Écho prédictif » ; §5.28 « Socle commun » ; §5.33 « Apps mobiles » ; §6
(budgets) ; §9 « Pures » (`predict_vectors`, `proof_message_golden`) et « Apps mobiles » ; §10 ligne J11k1 ; §15 R2, R6,
R11, R34, R36.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` :
`src/main/runtime/mobile-cloud-relay/` (course des chemins à 1,5 s, déjà reprise par J11c dans `nyris-link`, rappelée
ici sans code neuf) et `mobile/src/transport` (forme « tuyau d'octets + rappels » : aucun code repris). Rien d'autre :
l'interface C, la JNI et le paquet Swift sont écrits pour Nyris.

**Écarts du plan avec la spec :**
1. Ruling: **les rappels portent un pointeur de contexte `void *ctx` en premier argument, et `NyrisCallbacks` un champ
   `abi_version`** — pourquoi : sans contexte, Swift ne peut pas retrouver son `actor` depuis une fonction
   `@convention(c)` ; `abi_version` refuse une app liée à un en-tête d'une autre version — coût si faux : un argument de
   plus par rappel. La forme de R6 (`on_sign(request_id, purpose, msg_ptr, msg_len)`) est gardée après `ctx`.
2. Ruling: **`nyris_link_human_message` s'ajoute (fonction pure)** : elle construit les octets exacts du message humain
   de R2 (`sha256(method)` compris) que l'app signe avec sa clé humaine native — pourquoi : « aucune cryptographie à
   elles » (§5.28), et le même code que `proof_message_golden` garantit l'égalité des octets — coût si faux : aucun.
   `nyris_link_test_host_stop` s'ajoute aux constructions de test.
3. Ruling: **une clé de lien et une clé humaine par installation, partagées par tous les hôtes** — pourquoi : `on_sign`
   (R6) ne dit pas l'hôte ; l'identifiant d'appareil reste propre à chaque hôte — coût si faux : une biométrie changée
   impose de réappairer chaque hôte (l'app le dit) ; repris par J11k2 et J11l.
4. Ruling: **l'interface ne porte qu'un `Envelope` encodé par appel (sans préfixe de longueur) ; le cœur fait le
   `Hello` lui-même et rend le `HelloAck` (ou `HelloRejected`) dans `LinkStatus` ; chaque nouvelle session du protocole
   (bascule, reconnexion, renouvellement à 24 h) incrémente `generation`, l'app tient alors toute requête en vol pour
   « résultat inconnu » et se rattache à ses flux (R11) ; le cœur ne garde aucune trame à travers une coupure** —
   pourquoi : seul le cœur a l'empreinte Noise que signe `DeviceProof` ; « une requête en vol sur l'ancien chemin n'est
   jamais renvoyée » (§5.14) — coût si faux : aucun.
5. Ruling: **`jni` est une dépendance optionnelle derrière la feature `jni`, activée pour les cibles Android et pour la
   variante « essai sur l'hôte » (Linux, macOS) qui sert les tests JVM des apps** — pourquoi : les goldens se rejouent
   en tests JVM (`testDebugUnitTest`) sans émulateur — coût si faux : `jni` compilé hors Android dans une bibliothèque de
   test jamais livrée.
6. Ruling: **le contrat de l'interface (`KnownHost`, `ClientInfo`, `LinkStatus`, `PairStatus`…) vit dans la section
   `// J11k1 (interface C)` de `link.proto`, en messages neufs jamais portés par `Envelope` ; les goldens des apps
   vont dans `proto/goldens/` (règle de J11a1, écart 8)** — pourquoi : J11a1 a réservé cette section ; « les plans
   mobiles n'ajoutent aucun numéro » au protocole du démon (§10) : aucun `oneof` ni message partagé n'est touché ; les
   apps prennent `proto/` à l'étiquette — coût si faux : aucun. (Les plans J11m et J11n citent
   `crates/nyris-link/goldens/mobile/` : à lire `proto/goldens/`.)
7. Ruling: **l'écho prédictif de référence (`nyris-term/src/predict.rs`) et `predict_vectors.json` sont posés ici ;
   J11e T8 les branche dans l'app au lieu de les écrire** — pourquoi : les apps mobiles (J11k2, J11l) arrivent avant
   J11e et rejouent les vecteurs (§5.19) — coût si faux : aucun, J11e les relit.
8. Ruling: **variantes « release » et « essai » des bibliothèques ; `nyris_link_test_host_start` n'existe que dans
   l'essai** (vérifié par `release_has_no_test_host`) — pourquoi : §5.28 « dans les seules constructions de test » —
   coût si faux : deux artefacts de plus par étiquette.

## Numéros (table fixe du §10, recopiée ; J11k1 n'en prend aucun)

| Ressource | J11a2 | J11b | J11c | J11d | J11e | J11f | J11g | J11h | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | 140–141 | 142–144 | 145 | 146 | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | — | — | 48–50 | 51 | — | — | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | 31–32 | — | — | — | — | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | `TerminalInfo.parked` 39, lancement du pty-host (§3) | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` | — | — | — | — | — | — | — | — | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | `environments.v1` | — |

**Règles** (spec §10) : « un plan qui manque de place prend dans la réserve par un amendement écrit dans ce tableau,
dans son propre plan **et** dans cette spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un
numéro a été pris par un plan amont à sa fusion, la tâche 1 du plan qui le découvre renumérote ». J11k1 : **aucun
numéro** ; les messages neufs de la section `// J11k1 (interface C)` de `link.proto` numérotent leurs propres champs
à partir de 1, hors de cette table.

**Ce que l'interface fait passer** (octets protobuf, décodés par l'app) : `Envelope` entier (`Request` à l'aller ;
`Response`, `Event`, `StreamData` au retour) ; `HelloAck` (avec `link` 18) et `HelloRejected` dans `LinkStatus` ; les
champs `Hello.tunnel` (18, J11b) et `Hello.device_proof` (6, J0) sont remplis par le cœur, jamais par l'app.

## Lignes de `docs/features.md`

J11k1 ne coche aucune ligne (§11) : il sert la l. 687 (« client natif à runtime partagé ») que **J11k2 et J11l**
cochent ; il prépare les l. 577 (vecteurs, cochée par J11e) et 621–632, 649, 675, 683 (bibliothèques). La tâche 6
écrit seulement, sous la l. 687, la note « cœur : `nyris-link-ffi` (J11k1) ».

| Ligne | Ce que J11k1 sert | Tâche | Qui la coche |
|---|---|---|---|
| 577 écho prédictif | `predict.rs`, `predict_vectors.json` | 6 | J11e (`[x]` quand app, Android et iOS sont fusionnés) |
| 687 client natif à runtime partagé | interface C, `NativeLink`, `LinkClient`, kit | 1–5 | dernier fusionné de J11k2, J11l |

## Fusion des fichiers partagés

J11k1 tourne seul dans le dépôt `nyris` (J11c et J11d fusionnés avant lui ; J11k2 et J11l vivent dans d'autres
dépôts). Fichiers que des plans voisins touchent aussi :

| Fichier | J11k1 ajoute | Autres |
|---|---|---|
| `proto/nyris/v1/link.proto` | section `// J11k1 (interface C)` (messages neufs) | J11a2 à J11d (fusionnés avant), J11e à J11j (sections à eux) |
| `crates/nyris-ui/src/tokens.rs` | aucun changement (l'export lit `atelier.json` et `TAB_TONES`) | J11e : `HOST_TONES`, qu'il ajoute à l'export (rapport) |
| `crates/nyris-term/src/lib.rs` | `pub mod predict;` | J11e T8 : branchement dans l'app |
| `.github/workflows/` | `mobile-libs.yml` (neuf) | `ci.yml` inchangé ; J11c peut avoir ajouté le relais |
| `THIRD_PARTY_NOTICES.md` | `jni`, outils de construction mobiles | tous |
| `docs/features.md` | note sous la l. 687 | J11k2, J11l (une branche chacun) |

## Carte du parallélisme

Ordre : **1 → 2 → 3 ∥ 4 → 5 → 6**. Un seul agent lourd ; les tâches 3 (Android) et 4 (iOS) ne compilent rien de lourd
sur la machine du propriétaire : leurs tests tournent en CI, l'agent peut donc les écrire l'une après l'autre sans
attendre la CI de la première.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `crates/nyris-link-ffi/**` (hors `android/`, `apple/`), `proto/nyris/v1/link.proto` (section J11k1), `Cargo.lock` |
| 2 | Android, puis iOS | 3, 4 | `crates/nyris-link-ffi/{src/jni.rs,android/**,apple/**,Cargo.toml}` |
| 3 | seule | 5 | `.github/workflows/mobile-libs.yml`, `crates/nyris-link-ffi/scripts/**`, `crates/nyris-daemon/tests/mobile_goldens.rs` |
| 4 | seule | 6 | `crates/nyris-ui/{src/mobile_export.rs,src/lib.rs,examples/export_mobile_themes.rs}`, `crates/nyris-term/{src/predict.rs,src/lib.rs,predict_vectors.json}`, `crates/nyris-link-ffi/tests/end_to_end.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11k1.

**Interface C et cœur**
- « **Cœur `nyris-link`** (crate de ce dépôt, aussi utilisé par le démon et la CLI) : Noise, WebSocket, TLS vers le
  relais, chemins et bascule, reconnexion, limites, tramage. **`nyris-link-ffi`** l'expose aux apps par une interface C
  (`include/nyris_link.h`, écrit à la main, vérifié par un test qui compile un client C). »
- « Le cœur tient son propre runtime tokio sur un fil à lui ; les rappels arrivent sur ses fils, les apps les renvoient
  sur leur fil principal. Sous Android, une couche JNI (crate `jni`) enveloppe ces fonctions dans
  `io.nyris.link.NativeLink` ; sous iOS, un module C (`NyrisLink.xcframework`, `module.modulemap`) les rend à Swift,
  enveloppées dans un `actor LinkClient`. Compilé pour Android (`cargo-ndk`, `arm64-v8a`, `x86_64`) et iOS
  (`aarch64-apple-ios`, simulateur `aarch64-apple-ios-sim`). »
- R6 : « `nyris_link_open(host_ptr, host_len, client_ptr, client_len)` avec `ClientInfo { version, capabilities, kind
  }` (protobuf) ; `on_sign(request_id, purpose, msg_ptr, msg_len)` donne le message complet (préfixe ‖ empreinte), que
  l'app signe en ECDSA P-256 **avec** hachage SHA-256 (Android `SHA256withECDSA`, iOS
  `.ecdsaSignatureMessageX962SHA256`), signature DER ; `nyris_link_human_challenge` est retiré ».
- « **Ce que les apps ne font jamais** : aucune cryptographie à elles ; le cœur leur demande seulement une **signature**
  d'empreinte avec la clé du Keystore ou du Secure Enclave. »
- « **Signature par rappel** : le cœur demande une signature à l'app par un rappel asynchrone (§5.28) ; aucun fil Rust
  ne reste bloqué pendant l'invite biométrique. »
- « **Vie de l'app** : liens ouverts au premier plan seulement ; 30 s de grâce en arrière-plan ; reprise immédiate au
  retour ». « **Reconnexion** : aucun budget qui abandonne ; délais de 0,5 s à 30 s ».
- « **Tests de contrat** (architecture §6) : les scénarios enregistrés du démon (goldens) sont rejoués par les tests
  Kotlin et Swift contre un faux hôte de `nyris-link` (feature `test-host`, exposé par `nyris_link_test_host_start`
  dans les seules constructions de test) ; la CI de chaque app tourne à chaque étiquette du protocole. »
- **Mémoire** (règle du plan, écrite dans l'en-tête) : un pointeur passé **à** une fonction n'est lu que pendant
  l'appel (le cœur copie) ; un pointeur passé **par** un rappel n'est valide que pendant le rappel (l'app copie) ; le
  cœur ne rend jamais de mémoire à libérer ; aucune fonction ne bloque (toutes postent au runtime) ; toutes peuvent
  être appelées depuis n'importe quel fil, y compris depuis un rappel.

**Licences et dépendances**
- « `jni` (« MIT OR Apache-2.0 ») dans `nyris-link-ffi`, cible Android seulement. » (avec l'écart 5) ; anti-objectif :
  « un crate GPL, LGPL, AGPL ou MPL » ; R36 : « dépendances transitives admises si leur licence est MIT, Apache-2.0, BSD
  ou ISC » ; interface C « sans UniFFI » (§4).

**Interface et jetons**
- « **Apps mobiles** : mêmes jetons (`nyris-ui/themes/atelier.json` exporté par un script de la CI en thèmes Compose et
  SwiftUI) ; police du terminal identique au bureau ; aucune bulle de chat (J7). » Direction « Atelier » : graphite
  `#0e0f11`, barre de gauche `#121316`, un seul accent ambre `#e0a458` réservé au focus, au non-lu, à un setup en cours
  et à la ligne de dépôt. Ce plan n'a pas d'interface GPUI : la règle « toute taille fixe par `nyris_ui::zoom::scaled` »
  ne s'y applique pas ; les thèmes exportés portent des tailles en points logiques (dp, pt) que le système met à
  l'échelle.
- Écho prédictif : « un caractère imprimable tapé s'affiche tout de suite, souligné et atténué ; l'image suivante du
  démon le confirme ou l'efface. Jamais en écran alternatif, en mode sans écho (mot de passe), ni après une touche de
  contrôle tant que l'image n'est pas revenue » ; « automatique au-delà de 30 ms d'aller-retour mesuré ».

**Sécurité**
- `on_log` « (jamais de secret) » ; aucun `psk`, clé, sujet ntfy, point UnifiedPush complet ni octet de contenu dans
  un journal ; identifiants d'appareil et de route tronqués à 8 caractères (§8 « Journalisation »). Aucun secret dans un
  dépôt : clés de signature des apps et de publication = secrets de la CI (§14, Q6).

**Machine et tests**
- « Au plus deux agents lourds pendant la construction ; les apps mobiles se construisent en CI (runners GitHub) ; le
  Mac ne construit l'app iOS que pour l'essai à la main (`nice -n 10`, `-j 3`). »
- Avant toute construction lourde : `uptime` ; si la charge dépasse `sysctl -n hw.ncpu`, attendre et prévenir.
- **Portes Rust** (chaque tâche, une fois au vert) : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` si
  la tâche lance le démon ; `nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo
  clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (tâche 5, qui touche les tests du démon ; et chaque tâche : `nyris-link-ffi` doit compiler sous
  Windows sans `jni`) : faux compilateur C de J9a, puis `CC_x86_64_pc_windows_msvc="$stub"
  AR_x86_64_pc_windows_msvc="$stub" nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon -p
  nyris-link-ffi --all-targets -- -D warnings` (cible absente → noté au rapport, la CI Windows reste le filet).
- **Portes Android** (tâche 3) : local, si le SDK et le NDK sont installés : `nice -n 10 ./gradlew --max-workers=3 lint
  testDebugUnitTest` dans `crates/nyris-link-ffi/android/` ; CI : `./gradlew lint testDebugUnitTest
  connectedDebugAndroidTest` (émulateur API 30 et dernière API). **Portes iOS** (tâche 4) : CI seulement, `xcodebuild
  test -scheme NyrisLinkKit -destination 'platform=iOS Simulator,name=iPhone 16,OS=latest'` ; aucun `xcodebuild` sur la
  machine du propriétaire.
- Aucun processus laissé (faux hôte arrêté, démon de test tué) ; attente d'un état réel avec échéance, jamais de
  `sleep` fixe (tests Rust : `tokio::time::pause` ou `test_support::until` ; Kotlin : `withTimeout` ; Swift :
  `XCTestExpectation` avec délai).
- Aucun code GPL lu (ni les crates `terminal`, `terminal_view`, `settings`, `workspace`, `editor`, `language`, `project`,
  `git`, `git_ui`, `pane`, `remote`, `remote_server`, `rpc`, `collab` de Zed, ni Kitty, ni Ghostty). Aucune commande
  réseau par l'implémenteur hors de la CI.

## Review Focus

1. **Un pointeur gardé après son rappel, ou un rappel appelé après `close`** : l'app reçoit des octets copiés, jamais
   un pointeur du cœur au-delà du rappel ; après `nyris_link_close`, aucun `on_frame` de cette session. → tâche 1
   (`no_frame_after_close`), tâche 2 (`c_client_against_test_host` sous AddressSanitizer).
2. **Une trame renvoyée après une bascule** : le cœur ne garde rien ; la génération monte ; `send` hors ligne rend
   `NYRIS_E_CLOSED`. → tâche 1 (`never_resends_after_reconnect`, `send_offline_closed`).
3. **Une signature humaine forgée par le cœur ou demandée sans contexte** : le cœur ne demande jamais `human` (R6) ;
   `nyris_link_human_message` rend les octets de `proof_message_golden`. → tâche 1 (`human_message_matches_golden`,
   `core_never_asks_human`).
4. **Un `test-host` livré** : la bibliothèque « release » ne porte aucun symbole `nyris_link_test_host_*`. → tâche 5
   (`release_has_no_test_host`).
5. **Un rappel JNI ou Swift qui réordonne les trames** : l'ordre d'arrivée est gardé jusqu'au consommateur (canal non
   borné, `AsyncStream`). → tâche 3 (`frames_keep_order_jvm`), tâche 4 (`frames_keep_order_swift`).
6. **Une panique Rust qui traverse la frontière C** : rendue `NYRIS_E_PANIC`, jamais un abandon du processus. → tâche 1
   (`panic_caught_at_boundary`).

---

### Task 1 : crate `nyris-link-ffi`, en-tête `nyris_link.h`, contrat de l'interface (§15 R6)

**Files :** Create `crates/nyris-link-ffi/{Cargo.toml,include/nyris_link.h,src/{lib.rs,core.rs,callbacks.rs,
session.rs,pair.rs,sign.rs,codes.rs,test_host.rs}}` ; Modify `proto/nyris/v1/link.proto` (section `// J11k1
(interface C)`), `Cargo.lock` ; Test : `#[cfg(test)]` de `core.rs`, `sign.rs`,
`session.rs`, `crates/nyris-link-ffi/tests/abi.rs` (feature `test-host`).

**Interfaces :**
- Consumes (J11a1, plan du 2026-12-28) : `nyris_link::client::{open_session, pair, OpenedSession}` (T4 : session
  `NK`, `DeviceProof` sur l'empreinte, `HelloAck` ou `LinkError::Rejected` ; appairage `NKpsk0`, `on_pending(Sas)`,
  confirmation par `oneshot<bool>`) ; `nyris_link::proof::{Proof, Usage, Signer, DevicePublicKey, ProofError}` (T4 :
  `Signer::sign` asynchrone, signature DER avec SHA-256 du message, R6) ; `nyris_link::kdf::Sas` ; `nyris_link::ws::
  {connect, PATH_LINK}` et `nyris_link::stream::{LinkStream, LinkTimers, CloseReason}` (T3 : pings 15 s, morte à 45 s,
  24 h) ; `nyris_link::pair::parse_offer` (T1, R32) ; `nyris_link::test_host::{TestHost, TestHostConfig, TestPairing,
  Golden, TEST_HOST_SECRET}` (T7) ; `nyris_link::CORE_VERSION` ; messages `LinkRoute`, `PairKind`, `LinkScope`, `KeyHw`,
  `PairOfferPayload`, `PairResult` (`link.proto`, section `// J11a1`) ; course et bascule des chemins
  `nyris_link::paths::{plan, race, Prober, backoff, ConnLog}` (J11c T8 : directs décalés de 250 ms, relais à 1,5 s,
  retour au direct après 3 sondes, délais 0,5 s à 30 s, traces de 8 caractères) et `nyris_link::tls::connect_relay`
  (J11c T7, TLS à clé épinglée vers le relais) ; `HelloAck.link` (18, J11a2), `Hello.tunnel` (18,
  `TunnelRequest { host_id, client_version, capabilities }`, J11b) ; `nyris_protocol::frame`, `MAX_FRAME_LEN` (16 Mio).
- Produces :
  - `Cargo.toml` : `nyris-link` (sa feature `test-host` derrière la feature du même nom de ce crate), `nyris-protocol`,
    `tokio` (`rt`, `sync`, `time`, `net`), `prost`, `tracing`, `zeroize` ; features `test-host`, `jni` (vide en tâche 1,
    remplie en tâche 3) ; `[lib] crate-type = ["staticlib", "cdylib", "rlib"]`.
  - `link.proto`, section `// J11k1 (interface C)` (en tête : « messages de l'interface C de `nyris-link-ffi`, jamais
    dans `Envelope` ») :
    - `KnownHost { string host_id = 1; bytes host_static = 2; repeated LinkRoute routes = 3; string
      device_id = 4; string name = 5; string os = 6; string last_path = 7; }` (`host_static` 32 octets ; `last_path` :
      `label` du `LinkRoute` (`tailscale`, `magicdns`, `lan`, `private`, `relay`), pour la course « relais tout de suite si le dernier lien réussi était relayé ») ;
    - `ClientInfo { string version = 1; repeated string capabilities = 2; ClientKind kind = 3; string
      tunnel_host_id = 4; }` (`tunnel_host_id` non vide → `Hello.tunnel = TunnelRequest { host_id }`, rebond §5.12 ; `ClientKind` vit dans
      `link.proto` depuis J11a2 T1, report de J11a1 : relire ; s'il est resté dans `daemon.proto`, `uint32 kind`) ;
    - `PairDevice { string name = 1; bytes public_key = 2; bytes human_key = 3; KeyHw key_hw = 4; }` (clés P-256 SEC1
      non compressées, 65 octets ; le cœur en fait le `PairRequest` de J11a1 avec `kind = PAIR_KIND_MOBILE`) ;
    - `HumanMessageInput { string host_id = 1; string device_id = 2; bytes challenge = 3; bytes method = 4; }` ;
    - `LinkTraceStep { string trace_id = 1; string path = 2; string step = 3; uint32 duration_ms = 4; string error = 5;
      int64 at_ms = 6; }` (`step` : `tcp`, `ws`, `tls`, `noise`, `proof`, `hello`) ;
    - `LinkStatus { State state = 1; uint64 generation = 2; bytes hello_ack = 3; bytes hello_rejected = 4; string
      path = 5; string trace_id = 6; string error_code = 7; uint32 rtt_ms = 8; repeated LinkTraceStep trace = 9;
      }`, `enum State { STATE_UNSPECIFIED = 0; STATE_CONNECTING = 1; STATE_CONNECTED = 2;
      STATE_RECONNECTING = 3; STATE_SUSPENDED = 4; STATE_CLOSED = 5; }` (`error_code` : codes stables du §5.31,
      plus `sign_timeout`, `sign_refused`, `key_invalidated`, `hello_rejected` ; `hello_ack` et `hello_rejected` sont
      les encodages des messages de `daemon.proto`, qui importe `link.proto` : un champ typé ferait un import circulaire) ;
    - `PairStatus { State state = 1; string sas = 2; KnownHost host = 3; LinkScope scope = 4; string error_code = 5;
      repeated LinkTraceStep trace = 6; }`, `enum State { STATE_UNSPECIFIED = 0; STATE_CONNECTING = 1;
      STATE_SAS = 2; STATE_WAITING = 3; STATE_DONE = 4; STATE_FAILED = 5; }` ;
    - `CoreStatus { oneof kind { LinkStatus link = 1; PairStatus pair = 2; } }` ;
    - messages du faux hôte (servis par les seules constructions `test-host`, définis pour tous) : `FfiTestDevice {
      string device_id = 1; bytes public_key = 2; bool revoked = 3; }` ; `FfiTestHostConfig { repeated FfiTestDevice
      devices = 1; string golden_json = 2; bool offer = 3; bool refuse_pairing = 4; string refuse_code = 5; PairKind
      offer_kind = 6; LinkScope offer_scope = 7; bool accept_any_proof = 8; }` (traduit en `TestHostConfig` et
      `TestPairing` de J11a1 ; `accept_any_proof` : le faux hôte ne vérifie pas la signature, pour le seul client C) ;
      `FfiTestHostInfo { KnownHost host = 1; string pair_url = 2; int64 handle = 3; }`.
  - `include/nyris_link.h` (garde `NYRIS_LINK_H`, `extern "C"` sous `__cplusplus`, `<stdint.h>`, `<stddef.h>`,
    `<stdbool.h>`, commentaires en français ; en tête : règles de mémoire et de fils de la section Global Constraints) :
    - `#define NYRIS_LINK_ABI_VERSION 1` ;
    - codes : `NYRIS_OK 0`, `NYRIS_E_NOT_INIT -1`, `NYRIS_E_ALREADY_INIT -2`, `NYRIS_E_INVALID -3` (pointeur nul,
      protobuf illisible, URL d'offre fausse), `NYRIS_E_UNKNOWN_HANDLE -4`, `NYRIS_E_CLOSED -5` (session hors ligne ou
      fermée), `NYRIS_E_TOO_LARGE -6` (trame > 16 Mio), `NYRIS_E_BUSY -7` (plus de 8 Mio en attente d'envoi), `NYRIS_E_BUFFER
      -8` (tampon de sortie trop petit ; `*out_len` dit la taille), `NYRIS_E_PANIC -9`, `NYRIS_E_ABI -10` ;
    - `typedef enum { NYRIS_SIGN_AUTH = 1, NYRIS_SIGN_REGISTER = 2, NYRIS_SIGN_REGISTER_HUMAN = 3 } NyrisSignPurpose;`
      (`AUTH` et `REGISTER` : clé de lien ; `REGISTER_HUMAN` : clé humaine, biométrie, `PairRequest.human_proof` R38) ;
      `typedef enum { NYRIS_SIGN_DONE = 0, NYRIS_SIGN_CANCELLED = 1, NYRIS_SIGN_KEY_INVALIDATED = 2, NYRIS_SIGN_FAILED = 3
      } NyrisSignResult;` ; `typedef enum { NYRIS_LOG_ERROR = 1, NYRIS_LOG_WARN = 2, NYRIS_LOG_INFO = 3, NYRIS_LOG_DEBUG
      = 4 } NyrisLogLevel;` ;
    - `typedef struct NyrisCallbacks { uint32_t abi_version; void *ctx; void (*on_frame)(void *ctx, int64_t session,
      const uint8_t *ptr, size_t len); void (*on_status)(void *ctx, int64_t handle, const uint8_t *ptr, size_t len);
      void (*on_sign)(void *ctx, uint64_t request_id, uint32_t purpose, const uint8_t *msg, size_t len); void
      (*on_log)(void *ctx, uint32_t level, const uint8_t *ptr, size_t len); } NyrisCallbacks;` (`on_frame` : un
      `Envelope` encodé ; `on_status` : un `CoreStatus` encodé, `handle` = session ou opération ; `on_log` : UTF-8) ;
    - `int32_t nyris_link_init(const NyrisCallbacks *cb);` (une fois par processus ; copie la structure ; second appel →
      `NYRIS_E_ALREADY_INIT` ; `abi_version` différent → `NYRIS_E_ABI`) ;
    - `int64_t nyris_link_open(const uint8_t *host, size_t host_len, const uint8_t *client, size_t client_len);`
      (`KnownHost`, `ClientInfo` ; rend une poignée > 0 ou un code < 0 ; la session vit jusqu'à `close`, à travers
      reconnexions et bascules) ;
    - `int32_t nyris_link_send(int64_t session, const uint8_t *envelope, size_t len);` ;
    - `int32_t nyris_link_close(int64_t session);` (après le retour, plus aucun rappel pour cette poignée, hors un dernier
      `on_status` `STATE_CLOSED` déjà en vol) ;
    - `int32_t nyris_link_foreground(bool foreground);` ;
    - `int64_t nyris_link_pair(const uint8_t *url, size_t url_len, const uint8_t *device, size_t device_len);`
      (`nyris://pair?c=…` ou la seule valeur `c`, `PairDevice`) ;
    - `int32_t nyris_link_pair_confirm(int64_t op, bool accept);` ;
    - `int32_t nyris_link_sign_complete(uint64_t request_id, const uint8_t *sig, size_t sig_len, uint32_t result);` ;
    - `int32_t nyris_link_human_message(const uint8_t *input, size_t input_len, uint8_t *out, size_t out_cap, size_t
      *out_len);` (`HumanMessageInput` → octets de R2) ;
    - `int32_t nyris_link_version(uint8_t *buf, size_t cap, size_t *out_len);` (`core=<x.y.z>;protocol=<n>;abi=1`) ;
    - sous `#ifdef NYRIS_LINK_TEST_HOST` : `int64_t nyris_link_test_host_start(const uint8_t *cfg, size_t cfg_len,
      uint8_t *out, size_t out_cap, size_t *out_len);` (`FfiTestHostConfig` → `FfiTestHostInfo`) ; `int32_t
      nyris_link_test_host_stop(int64_t handle);`.
  - `lib.rs` : chaque fonction `#[unsafe(no_mangle)] pub extern "C"` enveloppe son corps dans `catch_unwind` (panique →
    `NYRIS_E_PANIC`, ligne `on_log` niveau 1) ; pointeurs nuls avec longueur non nulle → `NYRIS_E_INVALID`.
  - `core.rs` : `pub(crate) struct Core { rt: tokio::runtime::Runtime /* current_thread, fil « nyris-link » */, handles:
    Mutex<HashMap<i64, Handle>>, next: AtomicI64, foreground: watch::Sender<bool> }` ; `pub(crate) const GRACE:
    Duration = 30 s;` ; `pub(crate) const SEND_QUEUE_MAX: usize = 8 * 1024 * 1024;` ; `static CORE: OnceLock<Core>`.
  - `callbacks.rs` : `pub(crate) struct Callbacks` (copie de `NyrisCallbacks`, `Send + Sync` par contrat d'en-tête) ;
    `frame(&self, session, bytes: &[u8])`, `status(&self, handle, &CoreStatus)`, `sign(&self, id, purpose, msg)`,
    `log(&self, level, line: &str)` ; un rappel ne reçoit jamais un pointeur sur une donnée gardée par le cœur après son
    retour.
  - `sign.rs` : `pub(crate) struct PendingSigns` (`request_id` → `oneshot::Sender<SignOutcome>`) ; `pub(crate) const
    SIGN_TIMEOUT_AUTH: Duration = 10 s; pub(crate) const SIGN_TIMEOUT_HUMAN: Duration = 120 s;` ; signature non DER
    ou vide avec `DONE` → `sign_refused` ; identifiant inconnu ou tardif → `NYRIS_E_UNKNOWN_HANDLE`, ignoré ; un
    `FfiSigner` (un par usage : clé de lien, clé humaine) qui implémente `nyris_link::proof::Signer` : `public_key()`
    rend la clé de `PairDevice` (ou celle connue de la session), `sign(proof)` poste `on_sign` (purpose selon
    `proof.usage()` et le signataire : `Auth` → `AUTH`, `Register` → `REGISTER` ou `REGISTER_HUMAN`) et attend ce rappel.
  - `session.rs` : `pub(crate) async fn run(host: KnownHost, client: ClientInfo, …)` : `paths::race` sur `paths::plan(routes, last_path)`
    (J11c), `backoff` entre deux essais, `Prober` sur un lien relayé, Noise `NK` et `DeviceProof` par `client::open_session` (son `Signer` poste `on_sign(AUTH, Proof::auth(empreinte))`),
    `Hello { client_kind, client_version, capabilities, device_proof, tunnel? }`, `HelloAck` → `LinkStatus { CONNECTED, generation + 1, hello_ack, path, trace_id }` ;
    ensuite trames copiées dans les deux sens ; `ConnLog` → `LinkStatus.trace` ; coupure → `RECONNECTING`
    (délais 0,5 s à 30 s, aucun abandon), file
    d'envoi vidée (rien ne se renvoie) ; `HelloRejected` → `CLOSED` avec `hello_rejected` (aucune reprise : `device_revoked`,
    `device_unknown`, `UNSUPPORTED_VERSION`) ; arrière-plan depuis `GRACE` → sessions fermées, `SUSPENDED` ; premier
    plan → reprise immédiate.
  - `pair.rs` (sur `client::pair` de J11a1, dans l'ordre de son canal) : `parse_offer` (offre « ordinateur » →
    `FAILED { pairing_kind_mismatch }` sans connexion) ; `CONNECTING` → Noise `NKpsk0`, `on_sign(REGISTER)` puis
    `on_sign(REGISTER_HUMAN)` si `human_key` → `PairRequest` → `PairReply.pending` → `SAS { sas }` →
    `pair_confirm(true)` → `PairDeviceConfirm { accepted: true }`, `WAITING` → `PairReply.result` → `DONE { host }`
    (`KnownHost` fait de l'offre et de `PairResult` : `device_id`, chemins, nom) ; `pair_confirm(false)` →
    `PairDeviceConfirm { accepted: false }`, `FAILED { pairing_refused }` ; `PairReply.refused` : code rendu tel quel
    (`pairing_expired`, `pairing_used`, `pairing_burned`, `pairing_contested`, `pairing_kind_mismatch`,
    `pairing_suspended`, `pairing_refused`).
  - `codes.rs` : constantes Rust identiques à l'en-tête.
- [ ] **Step 1 : tests rouges** (`tests/abi.rs`, faux hôte en processus, clé P-256 logicielle de test qui répond aux
  rappels de signature) :
  - `init_twice_refused` (second `init` → `-2`) ; `abi_mismatch_refused` (`abi_version = 2` → `-10`) ;
    `calls_before_init` (`open` → `-1`) ;
  - `open_invalid_protobuf` (octets `ff ff` → `-3`) ; `send_unknown_session` (`-4`) ; `send_too_large` (16 Mio + 1 →
    `-6`) ;
  - `open_signs_auth_via_callback` (un `on_sign` `AUTH` dont le message commence par `nyris-device-proof/v1\0auth\0` et
    finit par 32 octets ; `sign_complete` → `CoreStatus.link.state == CONNECTED`, `HelloAck` décodé de `hello_ack` : `host_id` du faux hôte,
    `generation == 1`) ;
  - `sign_timeout_closes` (`tokio::time::pause`, aucun `sign_complete` pendant 10 s → `error_code == "sign_timeout"`) ;
    `sign_cancelled_reported` (`NYRIS_SIGN_CANCELLED` → `sign_refused`) ; `sign_complete_unknown_id` (`-4`) ;
  - `frames_in_order` (1 000 requêtes rejouées par le golden → 1 000 `on_frame` dans l'ordre des `Response.id`) ;
  - `no_frame_after_close` (`close` pendant un flux → aucun `on_frame` après le retour de `close`) ;
  - `send_offline_closed` (faux hôte arrêté → `send` rend `-5`) ;
  - `never_resends_after_reconnect` (coupure après une requête envoyée sans réponse ; faux hôte relancé → `generation ==
    2`, le faux hôte n'a reçu la requête qu'une fois) ;
  - `foreground_grace_30s` (`foreground(false)` : à 29 s session vivante, à 30 s `SUSPENDED` ; `foreground(true)` →
    `CONNECTED`, `generation` + 1) ;
  - `hello_rejected_no_retry` (appareil inconnu du faux hôte → `CLOSED`, `HelloRejected` décodé : raison `DEVICE_UNKNOWN`,
    aucune nouvelle tentative en 60 s simulées) ;
  - `tunnel_hello_carries_host` (`ClientInfo.tunnel_host_id = "h2"` → le `Hello` reçu par le faux hôte porte `tunnel.host_id
    == "h2"`) ;
  - `pair_sas_then_confirm` (offre du faux hôte acceptée → `SAS` avec 6 chiffres égaux au code du faux hôte,
    `pair_confirm(true)` → `DONE`, `host.device_id` non vide) ; `pair_confirm_false_cancels` (→ `FAILED`,
    `pairing_refused`, l'offre du faux hôte n'enregistre aucun appareil) ; `pair_human_key_signed` (`human_key` posé →
    un `on_sign` `REGISTER_HUMAN`) ;
  - `human_message_matches_golden` (`nyris_link_human_message` = `Proof::human(host_id, device_id, challenge, sha256(method)).message()` pour les entrées de
    `proof_message_golden`) ; `core_never_asks_human` (sur tout le parcours, aucun `on_sign` d'un autre usage que les
    trois de l'en-tête) ;
  - `version_string` (`core=` version du crate, `protocol=` `PROTOCOL_VERSION`, `abi=1` ; tampon de 4 octets → `-8` et
    `*out_len` exact) ;
  - `panic_caught_at_boundary` (point d'injection `#[cfg(test)]` qui panique dans `send` → `-9`, le processus vit) ;
  - `log_never_secret` (journal complet d'un appairage : ni `psk`, ni clé, ni signature, ni `device_id` entier).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-link-ffi --features nyris-link-ffi/test-host
  -- --test-threads=3` → FAIL (crate absent).
- [ ] **Step 3 :** écrire la section de `link.proto`, l'en-tête, le crate.
- [ ] **Step 4 :** même commande → PASS ; portes Rust ; porte Windows (`-p nyris-link-ffi`).
- [ ] **Step 5 :** commit « nyris-link-ffi : interface C du cœur, contrat de l'interface ».

### Task 2 : client C de test (en-tête compilé, ABI, AddressSanitizer)

**Files :** Create `crates/nyris-link-ffi/tests/c/{client.c,expected_exports.txt}`, `crates/nyris-link-ffi/tests/c_client.rs`
; Test : `tests/c_client.rs` (`#[cfg(unix)]`).

**Interfaces :**
- Consumes : l'en-tête et la bibliothèque statique de la tâche 1 (`target/<profil>/libnyris_link_ffi.a`, construite
  avec `test-host`) ; `cc` et `c++` du système (pas de crate) ; `nm`.
- Produces :
  - `client.c` (C11, sans dépendance) : `main` démarre le faux hôte (`FfiTestHostConfig` encodé à la main en octets
    protobuf constants : un appareil, golden `status`), `init` avec des rappels qui copient dans des tampons, `open`,
    répond aux `on_sign` par une signature DER constante (faux hôte en `accept_any_proof`, le C ne signe rien), envoie `GetStatus`, attend la réponse (boucle à
    échéance de 10 s sur une variable atomique), `close`, `test_host_stop` ; sortie 0 si la réponse a l'`id` envoyé.
  - `expected_exports.txt` : la liste exacte des symboles `nyris_link_*` (release) et `nyris_link_test_host_*` (essai).
- [ ] **Step 1 : tests rouges** :
  - `header_compiles_c11_and_cpp` (`cc -std=c11 -Wall -Wextra -Werror -pedantic -fsyntax-only` et `c++ -std=c++17
    -fsyntax-only` sur l'en-tête, avec et sans `NYRIS_LINK_TEST_HOST`) ;
  - `header_lists_every_export` (`nm -g` de la bibliothèque : chaque `nyris_link_*` exporté est déclaré dans l'en-tête,
    et inversement ; égal à `expected_exports.txt`) ;
  - `c_client_against_test_host` (compile `client.c` avec `-fsanitize=address,undefined` lié à la bibliothèque, le lance
    → sortie 0 en moins de 10 s, aucun rapport du sanitizer) ;
  - `c_client_sizes_match` (le client imprime `sizeof(NyrisCallbacks)` et les décalages des champs ; le test Rust les
    compare à `size_of` et `offset_of!` de la structure Rust).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-link-ffi --features test-host` puis `nice -n 10 cargo test -j 3
  -p nyris-link-ffi --features test-host --test c_client -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire le client et la liste.
- [ ] **Step 4 :** → PASS ; portes Rust (sous Windows, le test est `#[cfg(unix)]` : la porte Windows reste celle du crate).
- [ ] **Step 5 :** commit « nyris-link-ffi : client C de test, en-tête vérifié ».

### Task 3 : couche JNI et `io.nyris.link.NativeLink` (AAR `nyris-link`)

**Files :** Create `crates/nyris-link-ffi/src/jni.rs`, `crates/nyris-link-ffi/android/{settings.gradle.kts,
build.gradle.kts,gradle/libs.versions.toml,gradle/wrapper/*,nyris-link/build.gradle.kts,nyris-link/src/main/
AndroidManifest.xml,nyris-link/src/main/kotlin/io/nyris/link/{NativeLink.kt,LinkCore.kt,LinkEvent.kt,Codes.kt},
nyris-link/src/test/kotlin/io/nyris/link/NativeLinkTest.kt,nyris-link/src/androidTest/kotlin/io/nyris/link/
NativeLinkDeviceTest.kt,nyris-link/consumer-rules.pro}` ; Modify `crates/nyris-link-ffi/{Cargo.toml,src/lib.rs}`,
`Cargo.lock` ; Test : ceux-ci.

**Interfaces :**
- Consumes : fonctions de la tâche 1 (appelées en Rust, pas par le C) ; `jni` (feature `jni`, version vérifiée :
  licence « MIT OR Apache-2.0 » relevée sur crates.io et dans le `Cargo.toml` du crate, notée au rapport).
- Produces :
  - `jni.rs` : symboles `Java_io_nyris_link_NativeLink_<nom>` ; `JNI_OnLoad` garde la `JavaVM` ; `init` garde une
    référence globale à l'objet `Callbacks` et met en cache les `JMethodID` ; chaque rappel attache le fil du cœur une
    fois (`attach_current_thread_as_daemon`), copie les octets dans un `byte[]` neuf, appelle la méthode, puis
    `exception_check` → exception effacée et journalisée (`on_log` niveau 2), jamais propagée au cœur ; `ByteArray`
    reçus copiés par `convert_byte_array`.
  - `NativeLink.kt` (`object NativeLink`, `System.loadLibrary("nyris_link_ffi")`) : `external fun init(callbacks:
    Callbacks): Int` ; `external fun open(knownHost: ByteArray, clientInfo: ByteArray): Long` ; `external fun
    send(session: Long, envelope: ByteArray): Int` ; `external fun close(session: Long): Int` ; `external fun
    foreground(foreground: Boolean): Int` ; `external fun pair(url: ByteArray, device: ByteArray): Long` ; `external fun
    pairConfirm(op: Long, accept: Boolean): Int` ; `external fun signComplete(requestId: Long, signature: ByteArray?,
    result: Int): Int` ; `external fun humanMessage(input: ByteArray): ByteArray?` ; `external fun version(): String` ;
    `external fun testHostStart(config: ByteArray): ByteArray?` ; `external fun testHostStop(handle: Long): Int` ;
    `interface Callbacks { fun onFrame(session: Long, frame: ByteArray); fun onStatus(handle: Long, status: ByteArray);
    fun onSign(requestId: Long, purpose: Int, message: ByteArray); fun onLog(level: Int, line: String) }`.
  - `Codes.kt` : `object Codes { const val OK = 0; … const val E_ABI = -10 }`, `enum class SignPurpose(val code: Int)
    { AUTH(1), REGISTER(2), REGISTER_HUMAN(3) }`, `enum class SignResult(val code: Int) { DONE(0), CANCELLED(1),
    KEY_INVALIDATED(2), FAILED(3) }`.
  - `LinkEvent.kt` : `sealed interface LinkEvent { data class Frame(val session: Long, val bytes: ByteArray); data
    class Status(val handle: Long, val bytes: ByteArray); data class Sign(val requestId: Long, val purpose:
    SignPurpose, val message: ByteArray); data class Log(val level: Int, val line: String) }`.
  - `LinkCore.kt` : `object LinkCore` : `fun start(): ReceiveChannel<LinkEvent>` (un `Channel(UNLIMITED)` rempli par
    `trySend` dans les rappels : ordre gardé, jamais bloquant ; second appel → le même canal) ; fonctions qui lèvent
    `LinkCoreException(code)` sur un code < 0.
  - Variantes de l'AAR : `release` (bibliothèques sans `test-host`) et `testing` (avec), même nom de classe.
- [ ] **Step 1 : tests rouges** :
  - JVM (`NativeLinkTest`, bibliothèque de l'hôte construite avec `jni,test-host`, chemin par `-Djava.library.path`) :
    `version_from_kotlin` ; `open_and_status_connected_jvm` (faux hôte, clé `KeyPairGenerator("EC")` de la JVM,
    `Signature.getInstance("SHA256withECDSA")` → `CONNECTED`) ; `frames_keep_order_jvm` (1 000 réponses dans l'ordre) ;
    `callback_exception_does_not_crash` (un `onFrame` qui lève → trame suivante reçue, une ligne `onLog` niveau 2) ;
    `human_message_jvm_matches_rust` (même vecteur que `human_message_matches_golden`) ; `negative_codes_throw`.
  - Émulateur (`NativeLinkDeviceTest`) : `loads_on_device_abi` (`arm64-v8a` ou `x86_64`) ; `open_and_status_connected_device`
    (faux hôte démarré dans le processus de test par `testHostStart`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-link-ffi --features jni,test-host`, puis, dans
  `crates/nyris-link-ffi/android/`, `nice -n 10 ./gradlew --max-workers=3 lint testDebugUnitTest` → FAIL (local si le
  SDK est installé ; sinon la CI de la tâche 5 tient la porte et l'agent pousse la branche pour lire le résultat).
- [ ] **Step 3 :** écrire `jni.rs`, la bibliothèque Gradle et ses tests.
- [ ] **Step 4 :** → PASS ; portes Rust ; `connectedDebugAndroidTest` vert en CI (émulateur API 30 et dernière).
- [ ] **Step 5 :** commit « nyris-link-ffi : couche JNI, io.nyris.link.NativeLink ».

### Task 4 : module C, `NyrisLink.xcframework`, paquet Swift `NyrisLinkKit` et `actor LinkClient`

**Files :** Create `crates/nyris-link-ffi/apple/{module/module.modulemap,build-xcframework.sh,NyrisLinkKit/Package.swift,
NyrisLinkKit/Sources/NyrisLinkKit/{LinkClient.swift,LinkEvent.swift,Codes.swift},NyrisLinkKit/Tests/NyrisLinkKitTests/
LinkClientTests.swift}` ; Test : `LinkClientTests.swift` (CI macOS, simulateur).

**Interfaces :**
- Consumes : en-tête (tâche 1), bibliothèques statiques `aarch64-apple-ios` et `aarch64-apple-ios-sim` (features
  `release` : aucune ; `testing` : `test-host`).
- Produces :
  - `module.modulemap` : `module NyrisLinkC { header "nyris_link.h" export * }` (variante essai : même module, en-tête
    compilé avec `NYRIS_LINK_TEST_HOST` par un `nyris_link_testing.h` qui le définit puis inclut l'autre).
  - `build-xcframework.sh <release|testing> <dossier de sortie>` : `nice -n 10 cargo build -j 3 --release -p
    nyris-link-ffi --target aarch64-apple-ios` et `…-sim` (features selon la variante), puis `xcodebuild
    -create-xcframework -library … -headers …` → `NyrisLink.xcframework` ; refuse de tourner hors de la CI sauf
    `NYRIS_ALLOW_LOCAL_IOS_BUILD=1` (essai à la main du propriétaire).
  - `Package.swift` (outils Swift 6, plateformes `.iOS(.v17)`) : cible binaire `NyrisLinkC` (chemin
    `NyrisLink.xcframework`), cible `NyrisLinkKit`, produit `NyrisLinkKit`.
  - `LinkEvent.swift` : `public enum LinkEvent: Sendable { case frame(session: Int64, Data); case status(handle:
    Int64, Data); case sign(requestId: UInt64, purpose: SignPurpose, message: Data); case log(level: UInt32, String) }`.
  - `Codes.swift` : `public enum LinkCoreError: Error, Equatable { case code(Int32) }`, `public enum SignPurpose: UInt32
    { case auth = 1, register = 2, registerHuman = 3 }`, `public enum SignResult: UInt32 { case done = 0, cancelled = 1,
    keyInvalidated = 2, failed = 3 }`.
  - `LinkClient.swift` : `public actor LinkClient` ; `public static let shared` ; `public nonisolated let events:
    AsyncStream<LinkEvent>` (continuation gardée dans une boîte globale `Unmanaged` passée en `ctx` ; les fonctions
    `@convention(c)` des rappels copient en `Data` et font `continuation.yield` tout de suite : ordre gardé, aucun saut
    de `Task` entre le rappel et le flux) ; `public func start() throws` ; `public func open(knownHost: Data,
    clientInfo: Data) throws -> Int64` ; `public func send(_ session: Int64, envelope: Data) throws` ; `public func
    close(_ session: Int64)` ; `public nonisolated func foreground(_ on: Bool)` ; `public func pair(url: Data, device:
    Data) throws -> Int64` ; `public func pairConfirm(_ op: Int64, accept: Bool) throws` ; `public nonisolated func
    signComplete(_ requestId: UInt64, signature: Data?, result: SignResult)` ; `public nonisolated func
    humanMessage(_ input: Data) throws -> Data` ; `public nonisolated func version() -> String` ; sous `#if
    NYRIS_LINK_TESTING` : `testHostStart(_ config: Data) throws -> Data`, `testHostStop(_ handle: Int64)`.
- [ ] **Step 1 : tests rouges** (`LinkClientTests`, simulateur, variante `testing`) : `test_version` ;
  `test_open_status_connected` (clé P-256 logicielle `P256.Signing.PrivateKey` de CryptoKit **dans le test seulement**,
  signature DER → `CONNECTED`) ; `frames_keep_order_swift` (1 000 réponses dans l'ordre sur `events`) ;
  `test_human_message_matches_rust` ; `test_negative_code_throws` ; `test_pair_sas_then_done`.
- [ ] **Step 2 :** pousser la branche ; job `apple-lib` de `mobile-libs.yml` (tâche 5, lancé en avance par `workflow_dispatch`
  sur la branche) → FAIL. Aucun `xcodebuild` local.
- [ ] **Step 3 :** écrire le module, le script, le paquet et ses tests.
- [ ] **Step 4 :** job `apple-lib` → PASS ; portes Rust (le crate ne change pas).
- [ ] **Step 5 :** commit « nyris-link-ffi : XCFramework, paquet Swift NyrisLinkKit, actor LinkClient ».

### Task 5 : CI des bibliothèques à chaque étiquette, kit, goldens des apps

**Files :** Create `.github/workflows/mobile-libs.yml`, `crates/nyris-link-ffi/scripts/{package-kit.sh,
host-testing.sh,check-release-symbols.sh}`, `crates/nyris-daemon/tests/mobile_goldens.rs`,
`proto/goldens/*.json` (écrits par le test, à côté de ceux de J11a1) ; Modify `crates/nyris-daemon/Cargo.toml`
(dev-dependency `nyris-link` feature `test-host` si absente) ; Test : `tests/mobile_goldens.rs`, workflow.

**Interfaces :**
- Consumes : `Recorder` et format `Golden` (J11a1 T7) ; démon réel de test avec un appareil `mobile` enregistré (aides
  de test de J11a2/J11b, noms à relire) ; tâches 1 à 4.
- Produces :
  - `mobile_goldens.rs` : test `record_mobile_goldens` (`NYRIS_REGEN_GOLDENS=1` réécrit, sinon compare octet pour
    octet) ; un scénario par fichier, **repris sans doublon** si J11a1 à J11d en ont déjà enregistré un du même nom :
    `status` (`GetStatus`), `projects` (`ProjectList`), `terminal_attach` (`TerminalAttach` en pilote puis
    `observer`), `terminal_input`, `terminal_scrollback`, `chat_attach` (`after_seq`, J7), `chat_send` (deux fois le
    même `message_id` → une seule réponse effective, J7), `chat_respond` (J7), `activity_list` et `approval_answer` (J10,
    version du 2026-12-24, noms à relire), `attention_set` (deux fois le même `client_op_id` → même reçu),
    `human_challenge_full_access` (`HumanChallenge` puis requête prouvée, R2), `pair_pending_decision` (`PairPending`,
    `PairDecision` avec preuve), `remote_host_list`, `notify_register_unifiedpush`, `notify_register_ntfy`,
    `notify_resolve`, `layout_get` (onglets, J4), `agent_launch` (J6/J8, nom à relire). Les octets variables (instants,
    identifiants tirés) sont remplacés par des valeurs fixes de test (horloge et générateur injectés du démon de test).
  - `mobile-libs.yml` : déclenché sur `push` d'étiquette `link-v*`, sur `pull_request` touchant `crates/nyris-link*/**`,
    `proto/**`, `crates/nyris-ui/themes/**`, `crates/nyris-term/src/predict.rs`, et `workflow_dispatch` ; actions
    épinglées par SHA de commit ; jobs :
    - `ffi` (ubuntu) : tests du crate, client C (tâche 2), `record_mobile_goldens` en comparaison ;
    - `android-lib` (ubuntu) : `cargo ndk -t arm64-v8a -t x86_64 -o … build --release -p nyris-link-ffi --features jni`
      (et `jni,test-host` pour l'essai), `./gradlew lint testDebugUnitTest assembleRelease`, puis
      `connectedDebugAndroidTest` sur émulateur API 30 et dernière API (action d'émulateur épinglée) ;
    - `apple-lib` (macos) : `build-xcframework.sh release` et `testing`, `xcodebuild test -scheme NyrisLinkKit
      -destination 'platform=iOS Simulator,name=iPhone 16,OS=latest'` ;
    - `host-testing` (ubuntu, macos) : `host-testing.sh` → `libnyris_link_ffi.{so,dylib}` (`jni,test-host`) pour les
      tests JVM des apps ;
    - `daemon-bin` (ubuntu, macos) : `nyris`, `nyris-daemon`, `nyris-pty-host` en release, pour les bouts en bout des
      apps (émulateur Android sur Linux, simulateur iOS sur macOS) ;
    - `kit` (sur étiquette seulement) : `package-kit.sh` assemble et attache à la publication GitHub de l'étiquette :
      `nyris-link-<tag>.aar`, `nyris-link-testing-<tag>.aar`, `NyrisLinkKit-<tag>.zip`, `NyrisLinkKit-testing-<tag>.zip`
      (paquet Swift avec son XCFramework), `nyris-link-host-testing-<tag>-{linux-x86_64,macos-arm64}.zip`,
      `nyris-mobile-kit-<tag>.zip` (`proto/` complet, `proto/goldens/` compris,
      `predict_vectors.json`, `themes/{AtelierTheme.kt,AtelierTheme.swift}`, `fonts/` (Geist, JetBrains Mono et leurs
      licences OFL), `include/nyris_link.h`, `VERSION`), `nyris-daemon-<tag>-{linux-x86_64,macos-arm64}.tar.gz`, et
      `SHA256SUMS` de tout cela.
  - `check-release-symbols.sh <bibliothèque>` : échoue si `nm` y trouve `nyris_link_test_host`.
  - Étiquette : `link-v<majeur>.<mineur>.<correctif>` posée à la main par le propriétaire (ou par l'agent sur
    demande écrite) sur `main` ; la première de J11 : `link-v1.0.0` à la fusion de ce plan.
- [ ] **Step 1 : tests rouges** : `record_mobile_goldens` (fichiers absents → échec qui liste les scénarios
  manquants) ; `release_has_no_test_host` (job `ffi` : `check-release-symbols.sh` sur la bibliothèque statique
  release → aucun symbole ; sur l'essai → présent) ; `kit_contents` (`package-kit.sh --dry-run` liste exactement les
  entrées ci-dessus ; test Rust qui lit la liste) ; `sha256sums_cover_assets`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon --test mobile_goldens -- --test-threads=3` → FAIL ; workflow sur la
  branche (`workflow_dispatch`) → FAIL.
- [ ] **Step 3 :** écrire le test, les scripts, le workflow ; `NYRIS_REGEN_GOLDENS=1` une fois, relire chaque golden
  (aucun secret, aucun chemin de la machine).
- [ ] **Step 4 :** → PASS ; workflow vert sur la branche (sans `kit`) ; portes Rust ; porte Windows (démon).
- [ ] **Step 5 :** commit « CI : bibliothèques mobiles et kit à chaque étiquette link-v*, goldens des apps ».

### Task 6 : thèmes « Atelier » en Compose et SwiftUI, écho prédictif de référence et ses vecteurs ; bout en bout

**Files :** Create `crates/nyris-ui/src/mobile_export.rs`, `crates/nyris-ui/examples/export_mobile_themes.rs`,
`crates/nyris-term/src/predict.rs`, `crates/nyris-term/predict_vectors.json`, `crates/nyris-link-ffi/tests/end_to_end.rs`
; Modify `crates/nyris-ui/src/lib.rs`, `crates/nyris-term/src/lib.rs`, `crates/nyris-link-ffi/scripts/package-kit.sh`,
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `#[cfg(test)]` de `mobile_export.rs`, `predict.rs`,
`tests/end_to_end.rs`.

**Interfaces :**
- Consumes : `crates/nyris-ui/themes/atelier.json` (thèmes « Atelier Sombre » et « Atelier Clair »), `TAB_TONES`,
  `contrast::{parse_hex, ratio}` ; tout ce qui précède.
- Produces :
  - `mobile_export.rs` : `pub fn compose_theme(atelier_json: &str) -> Result<String, ExportError>` (fichier Kotlin
    `package io.nyris.theme` : `object AtelierDark`, `object AtelierLight` avec une `val` `Color(0xAARRGGBB)` par clé de
    `colors` (clé `a.b.c` → `aBC`), `val Accent = Color(0xFFE0A458)`, `val SidebarDark = Color(0xFF121316)`, tons
    d'onglet, rayons et tailles de police en `dp`/`sp`, noms des familles « Geist » et « JetBrains Mono ») ; `pub fn
    swiftui_theme(atelier_json: &str) -> Result<String, ExportError>` (même contenu, `enum AtelierDark { static let …
    = Color(red:green:blue:opacity:) }`) ; sortie triée et stable (même entrée → mêmes octets).
  - `export_mobile_themes.rs` : `cargo run -p nyris-ui --example export_mobile_themes -- <dossier>` écrit
    `AtelierTheme.kt` et `AtelierTheme.swift` ; appelé par `package-kit.sh`.
  - `predict.rs` (pur, sans dépendance ; en-tête : « forme de mosh, écrit pour Nyris ») : `pub enum EchoMode { Off,
    Auto, Always }` ; `pub const AUTO_RTT_MS: u32 = 30;` ; `pub struct Screen { pub cursor_row: u16, pub cursor_col: u16,
    pub cols: u16, pub alt_screen: bool }` ; `pub enum OverlayState { Pending, Confirmed, Erased }` ; `pub struct
    Overlay { pub row: u16, pub col: u16, pub ch: char, pub state: OverlayState }` ; `pub struct Predictor` ; `pub fn
    new(mode: EchoMode) -> Predictor` ; `pub fn set_rtt(&mut self, rtt_ms: u32)` ; `pub fn typed(&mut self, input: &[u8],
    screen: &Screen) -> Vec<Overlay>` (UTF-8 imprimable seulement ; touche de contrôle, Échap, Retour arrière ou Entrée →
    aucune prédiction jusqu'à la prochaine image) ; `pub fn frame(&mut self, screen: &Screen, row_text: &str) ->
    Vec<Overlay>` (chaque prédiction en attente confirmée si la cellule porte le caractère, sinon effacée ; deux images
    de suite sans confirmation d'une frappe → mode « sans écho » supposé jusqu'à la prochaine Entrée) ; `pub fn active(&self)
    -> bool` (`Off` → faux ; `Auto` → `rtt > AUTO_RTT_MS` ; `Always` → vrai ; jamais en écran alternatif).
  - `predict_vectors.json` : `{"version": 1, "cases": [{"name", "mode", "rtt_ms", "steps": [{"typed": "<hex>",
    "screen": {…}} | {"frame": {"screen": {…}, "row": "<texte>"}}], "expect": [[{"row", "col", "ch", "state"}], …]}]}`
    ; cas : `printable_shown`, `confirmed_by_frame`, `erased_on_mismatch`, `none_in_alt_screen`,
    `control_key_suspends`, `enter_suspends_until_frame`, `auto_below_30ms_off`, `auto_above_30ms_on`, `off_mode`,
    `echo_off_inferred`, `echo_off_cleared_by_enter`, `wraps_at_cols`, `utf8_multibyte`.
  - `end_to_end.rs` : test `j11k1_end_to_end`.
- [ ] **Step 1 : tests rouges** :
  - `mobile_export.rs` : `compose_has_every_color` (79 clés de chaque thème présentes, valeurs égales à
    `atelier.json`) ; `single_amber_accent` (seule `Accent` et les clés `ring`, `caret`, `selection.background` de
    `atelier.json` portent `#e0a458`) ; `swiftui_matches_compose` (mêmes noms, mêmes valeurs) ; `export_stable` (deux
    exports → mêmes octets).
  - `predict.rs` : `predict_vectors` (spec §9 : chaque cas du fichier rejoué → overlays attendus, étape par étape) ;
    `vectors_cover_every_rule` (chaque règle de la Global Constraint « Écho prédictif » a au moins un cas nommé).
  - `end_to_end.rs` : `j11k1_end_to_end` (feature `test-host`) : faux hôte avec golden `human_challenge_full_access` et
    une offre ; `pair` → `SAS` → `pair_confirm(true)` → `DONE` ; `open` avec le `KnownHost` rendu → `CONNECTED` ;
    `GetStatus` → réponse ; `HumanChallenge` → défi ; `human_message` signé par la clé humaine de test → requête
    prouvée acceptée par le faux hôte ; coupure du faux hôte → `RECONNECTING`, puis `CONNECTED` `generation == 2`,
    aucune requête renvoyée ; `foreground(false)` 30 s → `SUSPENDED` ; `close` → plus de rappel.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-ui -p nyris-term -p nyris-link-ffi --features
  nyris-link-ffi/test-host -- --test-threads=3 compose_ single_amber swiftui_ export_stable predict_ vectors_
  j11k1_end_to_end` → FAIL.
- [ ] **Step 3 :** écrire l'export, l'écho, les vecteurs, le bout en bout ; brancher l'export dans `package-kit.sh`.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md` : `jni` (« MIT OR Apache-2.0 ») et ses dépendances transitives relevées
  par `cargo tree -p nyris-link-ffi --features jni -e normal` ; outils de construction (`cargo-ndk`, Gradle, Android
  Gradle Plugin : non livrés, cités) ; polices déjà créditées (rappel du kit). `docs/features.md` : sous la l. 687, la
  note « cœur : `nyris-link-ffi` (J11k1) ; coché par J11k2 et J11l » (aucune case changée).
- [ ] **Step 5 :** suite complète : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo test -j 3
  -p nyris-link-ffi --features test-host -- --test-threads=3`, clippy du workspace, `cargo fmt --all --check`, porte
  Windows ; workflow `mobile-libs.yml` vert sur la branche.
- [ ] **Step 6 :** commit « J11k1 : thèmes mobiles, écho prédictif de référence, bout en bout, notices ».

**Vérification manuelle (propriétaire, non faite par les agents) :** après la fusion, poser l'étiquette
`link-v1.0.0` ; la publication GitHub porte les artefacts de la tâche 5 et `SHA256SUMS` ; `unzip -l` du kit montre `proto/`,
`goldens/`, `predict_vectors.json`, `themes/`, `fonts/`, `include/` ; sur le Mac, essai à la main seulement :
`NYRIS_ALLOW_LOCAL_IOS_BUILD=1 nice -n 10 crates/nyris-link-ffi/apple/build-xcframework.sh release /tmp/x` construit
un XCFramework à deux tranches (`lipo -info` sur chaque `.a` : `arm64`, l'une pour l'appareil, l'autre pour le
simulateur).

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| App Android sur l'AAR `nyris-link` (variante `testing` en debug), kit à l'étiquette, Wire depuis `proto/` du kit, thème `AtelierTheme.kt` | J11k2 T1 |
| App iOS sur `NyrisLinkKit` (variante `testing` en Debug), swift-protobuf depuis `proto/` du kit, `AtelierTheme.swift` | J11l T2 |
| Une clé de lien et une clé humaine par installation (écart 3) ; `human_message` pour la preuve humaine ; génération → « résultat inconnu » et rattachement des flux | J11k2, J11l |
| Écho prédictif natif réécrit en Kotlin et en Swift, tenu égal par `predict_vectors.json` | J11k2 T7, J11l T8 |
| `nyris_term::predict` branché dans l'app de bureau (J11e T8 ne l'écrit plus) ; `HOST_TONES` ajoutés à `mobile_export.rs` | J11e |
| Nouveaux scénarios de goldens (atelier : fichiers, git, revue, PR, tâches, commandes rapides, comptes, MCP) | J11m, J11n (ajoutés à `mobile_goldens.rs` par une branche du dépôt `nyris`) |
| APNs si un compte Apple est pris (§14, Q2) : nouveau `notify_kind`, aucune fonction C neuve | J11l, J11n |

## Self-review

- **Couverture de la spec** : §5.28 table des fonctions → T1 (toutes, avec R6 : `open` à `ClientInfo`, `on_sign` au
  message complet, `human_challenge` retiré) ; en-tête « vérifié par un test qui compile un client C » → T2 ; JNI et
  `NativeLink` → T3 ; `module.modulemap`, `NyrisLink.xcframework`, `actor LinkClient` → T4 ; cibles `cargo-ndk`
  (`arm64-v8a`, `x86_64`) et iOS (`aarch64-apple-ios`, `-sim`) → T3, T4, T5 ; « la CI de chaque app tourne à chaque
  étiquette » → T5 (artefacts) ; tests de contrat et `nyris_link_test_host_start` « dans les seules constructions de
  test » → T1, T5 (`release_has_no_test_host`) ; §5.33 jetons exportés → T6 ; §5.19 vecteurs → T6 ; §5.14 reconnexion
  sans budget, requête jamais renvoyée → T1 ; §5.28 vie de l'app (30 s) → T1 ; §8 journalisation → T1
  (`log_never_secret`). §9 : `predict_vectors`, `proof_message_golden` (relu par `human_message_matches_golden`) → T1,
  T6 ; « Apps mobiles » : la part bibliothèque → T3, T4 ; le reste → J11k2, J11l.
- **Types** : `KnownHost`, `ClientInfo`, `PairDevice`, `HumanMessageInput`, `LinkStatus`, `PairStatus`, `CoreStatus`
  (T1) repris par T3 (`NativeLink`), T4 (`LinkClient`), T5 (kit), J11k2, J11l ; `NyrisSignPurpose` = `SignPurpose`
  Kotlin et Swift (mêmes valeurs) ; codes `NYRIS_E_*` = `Codes.kt` = `LinkCoreError` ; scénarios de T5 nommés tels que
  J11k2 et J11l les rejouent.
- **Review Focus** : six scénarios, chacun avec son test dans la tâche propriétaire.
- **Proportion** : signatures C, Kotlin, Swift, messages protobuf, constantes et assertions ; aucun corps de fonction.
