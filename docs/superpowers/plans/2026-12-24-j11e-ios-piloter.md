# J11e — iOS : piloter : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** sixième plan de J11 (spec §7), **en parallèle de J11d** (Android), mêmes tâches. Il vit dans **son
propre dépôt, `nyris-ios`**, créé par la tâche 1, et part de l'étiquette **`link-v1.1`** du dépôt principal, posée par
la tâche 1 de J11d (liaisons UniFFI Kotlin **et Swift** générées ensemble, écho prédictif et déchiffrement dans le
cœur, jetons exportés, scénarios enregistrés du démon). **La tâche 1 de J11e attend cette étiquette** ; elle n'ajoute
rien au dépôt principal.

**Goal :** à la fin de J11e, un iPhone (iOS 17 et plus) s'appaire à un hôte par QR, code ou lien, liste les machines et
leurs agents, ouvre un terminal et un chat d'agent, répond aux permissions, lance un agent (accès complet avec Face ID
ou Touch ID), garde ses envois hors ligne, reçoit des notifications génériques par l'app ntfy ; l'IPA non signée et la
source AltStore Classic / SideStore sont publiées sur les publications GitHub, sans compte Apple payant.

**Architecture :**
- **Dépôt `nyris-ios`** (à côté du dépôt principal, même propriétaire GitHub ; licence MIT) :
  - `core/` : sous-module git du dépôt principal **à `link-v1.1`** ;
  - `NyrisLink/` (paquet Swift) : liaisons Swift de `core/crates/nyris-link/bindings/swift` et `NyrisLinkCore.xcframework`
    (tranches `aarch64-apple-ios`, `aarch64-apple-ios-sim`, et `aarch64-apple-darwin` pour les tests de contrat sur
    macOS) construite par `scripts/build-core.sh` ; messages protobuf générés par `protoc-gen-swift` depuis `core/proto`
    dans `NyrisLink/Sources/Proto/` (committés, contrôlés à jour en CI) ;
  - `Nyris/` (app SwiftUI, Observation, iOS 17) : `UI/` (écrans), `Model/` (vues-modèles), `Store/` (machines,
    brouillons, files), `Keys/` (Secure Enclave, LocalAuthentication), `Notify/` (assistant ntfy), `Theme/` (jetons) ;
  - `project.yml` (XcodeGen ; le projet Xcode est généré, jamais committé) ; `scripts/{build-core.sh,gen-proto.sh,
    gen-tokens.swift}` ; `.github/workflows/{ci.yml,release.yml}` ; `altstore-source.json`.
- **Aucune cryptographie dans l'app** hors de la signature par le Secure Enclave : Noise, preuves et déchiffrement sont
  dans le cœur (`FfiSigner`, méthodes `async` du trait étranger).

**Tech Stack :** Swift, SwiftUI, Observation, iOS 17 ; XcodeGen (MIT, outil de construction) ; swift-protobuf
(Apache-2.0) et `protoc` (BSD-3, outil) ; AVFoundation (QR), PhotosUI, LocalAuthentication, Security (Secure Enclave),
UserNotifications non requis (notifications par l'app ntfy) ; Rust (cibles iOS) ; **UniFFI** (MPL-2.0, non modifié,
feature `uniffi` du cœur, liaisons prises à l'étiquette). Versions : les dernières stables à la tâche 1, notées dans
`README.md` et au rapport ; aucune version écrite de mémoire.

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §3 ; §5.2 (clés du téléphone :
`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, `.biometryCurrentSet`, contexte neuf) ; §5.7 ; §5.10 ; §5.13 ;
§5.16 ; §5.21 (iOS : app ntfy, sujet, texte générique, lien `nyris://n/<jeton>`, serveur auto-hébergé) ; §5.25
« Socle commun » et « Piloter » en entier (identifiant d'équipe de SideStore) ; §5.30 ; §5.31 ; §5.32 ; §6 « Apps
mobiles » ; §7 « J11e » ; §8 l. 577, 621–632, 638, 649, 651, 652, 657, 675, 676, 678, 680, 682, 683, 687. Plans amont :
**`2026-12-24-j11d-android-piloter.md`** (section « Écrans et textes communs », contrat partagé : mêmes écrans, mêmes
textes ; `FfiSigner`, `LinkClient`, `Predictor`, `notify_open`, `goldens/` de la tâche 1), J11a1, J11a2, J11b, J11c
(`NotifyRegister { ntfy }`, `NotifyResolve`, `AttentionSet`), J7, J2, J10c.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/app/*`, `mobile/src/*` (parcours et textes, aucun code repris).
Documentation publique de ntfy (abonnement par lien sur iOS, Step 0 de la tâche 11). Notices dans `NOTICE.md` (tâche 12).

**Écart avec la spec §7 :** aucun dans l'ordre (douze tâches). Précision : l'app Swift décode le protobuf par
swift-protobuf, généré depuis `core/proto` à l'étiquette et committé (régénéré par `scripts/gen-proto.sh` à chaque
montée d'étiquette) — pourquoi : la construction ne dépend pas de `protoc` sur la machine qui construit l'app, seulement
la CI qui contrôle l'écart.

## Numéros

**Aucun numéro** (table de J11a1) ; l'app lit `proto/` à l'étiquette ; un manque s'ajoute par un amendement au plan du
dépôt principal qui possède la capacité.

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt de l'app | `nyris-ios` (créé par la tâche 1, à côté du dépôt principal, même propriétaire GitHub) |
| Étiquette de départ | `link-v1.1` (dépôt principal, posée par J11d tâche 1) ; avant elle, la tâche 1 attend |
| Étiquette posée par ce plan | aucune dans le dépôt principal ; `v0.1.0` dans `nyris-ios` (publication) |
| Sous-module | `core/` → dépôt principal à `link-v1.1`, jamais modifié depuis l'app |

## Écrans et textes

Section « Écrans et textes communs » de J11d, **reprise telle quelle** (mêmes écrans, mêmes libellés, même direction
« Atelier » : graphite `#0e0f11`, un seul accent ambre `#e0a458`, pastilles de machine de `NyrisTokens`, JetBrains Mono
pour le terminal, Geist pour l'interface, aucune bulle). Différences propres à iOS :
- Verrou : « Déverrouiller avec Face ID » (ou « Touch ID », selon `LAContext.biometryType`).
- Notifications : assistant « S'abonner dans ntfy » (tâche 11) au lieu d'UnifiedPush ; réglage « Notifications
  détaillées » avec l'avertissement « Ce texte passe en clair par le serveur ntfy et par le service de notification
  d'Apple ».
- Aide : « Les clés de cet iPhone suivent l'identifiant d'équipe de la signature SideStore : changer d'identifiant Apple
  impose de réappairer vos machines. »

## Règles du coordinateur

0. **Le cœur fait la cryptographie, l'app signe** par le Secure Enclave (`SecKeyCreateSignature`,
   `.ecdsaSignatureMessageX962SHA256`, DER). Propriétaire : **tâche 2**.
1. **La clé humaine exige la biométrie à chaque usage** (`.privateKeyUsage` + `.biometryCurrentSet`, `LAContext`
   neuf à chaque signature) ; le code de l'iPhone n'est admis que si aucune biométrie n'est enrôlée à l'appairage
   (`key_hw` le dit). Propriétaire : **tâche 2**.
2. **La saisie de terminal ne se met jamais en file.** Propriétaire : **tâches 7, 10**.
3. **Rien ne se renvoie après une coupure** sauf les envois dédoublonnés ; « résultat inconnu » montré tel quel.
   Propriétaire : **tâche 10**.
4. **Rien de lisible ne sort par ntfy par défaut** : le sujet est la seule capacité ; le texte vient du démon
   (générique) ; l'app n'active le détail que par un choix explicite. Propriétaire : **tâche 11**.
5. **Liens au premier plan seulement** : 30 s de grâce (`beginBackgroundTask`), puis fermeture ; aucune tâche de
   fond. Propriétaire : **tâche 4**.

## Carte du parallélisme

Un agent pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → (6, 7, 8 en série) → 9 → 10 → 11 → 12**. La construction et les
tests sur simulateur se font en CI (exécuteur macOS) ; sur le Mac du propriétaire, seuls `swift test` du paquet
`NyrisLink` et **une** construction pour le test manuel (`xcodebuild -jobs 3`), jamais en boucle.

## Global Constraints

- Commande par défaut des Steps 2 et 4 quand une tâche n'en écrit pas : en CI, `nice -n 10 xcodebuild test -jobs 3
  -scheme Nyris -destination 'platform=iOS Simulator,name=<iPhone de la CI>' -only-testing:NyrisTests/<classe de la
  tâche>` (FAIL puis PASS) ; en local, `cd NyrisLink && nice -n 10 swift test` pour les tests de contrat seulement.
- `nice -n 10` pour toute construction ; `xcodebuild … -jobs 3` ; `cargo … -j 3` ; un seul simulateur à la fois, fermé
  (`xcrun simctl shutdown all`) à la fin ; `uptime` avant une construction neuve.
- Licences : MIT, Apache-2.0, BSD, OFL (polices) ; GPL, LGPL, AGPL interdites ; UniFFI MPL-2.0 non modifié ; listé dans
  `NOTICE.md`.
- Plateforme : iOS 17 et plus ; aucun compte Apple payant ; aucune APNs (J14).
- Verrou : après 5 min en arrière-plan, contenu caché jusqu'à une biométrie ; instantané du sélecteur d'apps caché
  (voile posé dès `scenePhase == .inactive`).
- Budgets (spec §5.31) relevés à la main par le propriétaire (démarrage ≤ 1 s, reconnexion ≤ 1 s, première image ≤
  300 ms sur Tailscale).
- Aucun secret dans le dépôt ; actions GitHub épinglées par SHA de commit.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français. Aucun code
  GPL lu.

## Review Focus

1. **Clé humaine sans biométrie** : signature humaine sans `LAContext` authentifié → échec ; biométrie changée →
   réappairage. → tâche 2 (`human_key_requires_biometry`).
2. **Geste humain dont le texte diffère de l'action** : l'écran montre `Challenge.summary` du démon, rien d'autre. →
   tâche 9 (`human_gesture_shows_daemon_summary`).
3. **Fuite par ntfy** : l'app ne demande jamais un texte détaillé sans le réglage ; le jeton de clic se résout par le
   lien, jamais en local. → tâche 11 (`ntfy_detail_off_by_default`, `click_token_resolved_over_link`).
4. **Une touche rejouée hors ligne** → aucune. → tâche 10 (`terminal_input_never_queued`).
5. **Ce qu'un voleur voit** : app verrouillée après 5 min, instantané caché. → tâche 2 (`lock_hides_content`).

---

### Task 1 : projet, CI, cœur et protobuf à l'étiquette, thème ; XCFramework

**Files :** Create `project.yml`, `NyrisLink/Package.swift`, `NyrisLink/Sources/NyrisLink/*.swift` (liaisons copiées de
`core/crates/nyris-link/bindings/swift` par `build-core.sh`), `NyrisLink/Sources/Proto/*.pb.swift`,
`NyrisLink/Tests/NyrisLinkTests/{SmokeTests.swift,ContractTests.swift}`, `Nyris/App.swift`, `Nyris/Theme/Tokens.swift`
(généré), `scripts/{build-core.sh,gen-proto.sh,gen-tokens.swift}`, `.github/workflows/{ci.yml,release.yml}`,
`README.md`, `LICENSE`, `.gitmodules`.

**Interfaces :**
- Consumes : `link-v1.1` (liaisons Swift, `goldens/`, `tokens.json`, feature `test-host`).
- Produces :
  - `build-core.sh` : `cargo build -j 3 -p nyris-link --features uniffi --release` pour `aarch64-apple-ios`,
    `aarch64-apple-ios-sim` et `aarch64-apple-darwin` (cette dernière avec `test-host`) ; `xcodebuild
    -create-xcframework` → `NyrisLink/NyrisLinkCore.xcframework` ;
  - `gen-proto.sh` : `protoc --swift_out=NyrisLink/Sources/Proto -I core/proto …` ; la CI le relance et échoue sur un
    écart ;
  - `gen-tokens.swift` : `core/crates/nyris-ui/tokens.json` → `Nyris/Theme/Tokens.swift` (couleurs claires et sombres,
    rayons, espacements) ; `NyrisTheme` (environnement SwiftUI, accent unique) ;
  - `ci.yml` (exécuteur macOS) : `build-core.sh`, `swift test` du paquet (contrat contre le faux hôte), `xcodegen
    generate`, `xcodebuild test -jobs 3` sur un simulateur iOS 17 et le dernier ; `release.yml` : sur étiquette `v*`,
    archive sans signature (`CODE_SIGNING_ALLOWED=NO`), IPA (`Payload/Nyris.app` zippé) attachée à la publication,
    `altstore-source.json` mis à jour (version, URL, taille, date, note « publication iOS sans compte Apple payant »).
- [ ] **Step 0 :** attendre `link-v1.1` (`git ls-remote --tags <dépôt principal> link-v1.1`) ; versions de XcodeGen,
  swift-protobuf, `protoc` relevées ; licences.
- [ ] **Step 1 : tests rouges** : `SmokeTests.parse_offer_from_core` (fonction du cœur appelée par les liaisons) ;
  `tokens_generated` ; `proto_up_to_date` (CI).
- [ ] **Step 2 :** `nice -n 10 scripts/build-core.sh && cd NyrisLink && nice -n 10 swift test` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : projet, CI, cœur à link-v1.1, XCFramework, thème ».

### Task 2 : clés (Secure Enclave), biométrie pour la clé humaine, signature `async`, « Verrou », preuves

**Files :** Create `Nyris/Keys/{EnclaveSigner.swift,KeyHw.swift}`, `Nyris/UI/Lock/{LockView.swift,AppLock.swift}` ;
Test : `NyrisTests/{KeyHwTests.swift,AppLockTests.swift}`, `NyrisUITests/LockUITests.swift` (simulateur, CI).

**Interfaces :**
- Consumes : `FfiSigner` (liaisons de J11d tâche 1).
- Produces :
  - `EnclaveSigner: FfiSigner` : clé de lien (`SecKeyCreateRandomKey`, `kSecAttrTokenIDSecureEnclave`,
    `kSecAttrKeyTypeECSECPrimeRandom`, 256 bits, `SecAccessControlCreateWithFlags(…,
    kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, .privateKeyUsage, …)`) ; clé humaine (`.privateKeyUsage` et
    `.biometryCurrentSet` ; aucune biométrie enrôlée → `.devicePasscode`, `key_hw = "code"`) ; `public_key()` =
    `SecKeyCopyExternalRepresentation` (X9.63, déjà SEC1 `04‖X‖Y`) ; `sign_auth` sans invite ; `sign_human` : `LAContext`
    **neuf**, `localizedReason` = « Confirmer : <résumé du démon> », passé par `kSecUseAuthenticationContext` ;
    signature DER ; biométrie changée (clé introuvable ou inutilisable) → `FfiError::HumanKeyInvalidated` (« La
    biométrie a changé : réappairez cette machine ») ; simulateur sans Secure Enclave → clés logicielles marquées
    `key_hw = "simulateur"` (tests seulement).
  - `AppLock` : verrou après 5 min en arrière-plan ; `LockView` couvre tout (cache et brouillons compris) jusqu'à
    `evaluatePolicy(.deviceOwnerAuthentication…)` ; voile posé dès `.inactive` (instantané du sélecteur d'apps vide) ;
    réglage « Verrou » activé par défaut ; aide sur l'identifiant d'équipe SideStore.
- [ ] **Step 1 : tests rouges** : `key_hw_labels` ; `lock_after_5min` ; `lock_hides_content` ;
  `human_key_requires_biometry` (appareil réel seulement : `XCTSkip` sur simulateur, noté dans la vérification
  manuelle) ; `sec1_public_key_65_bytes`.
- [ ] **Step 2 :** `nice -n 10 xcodebuild test -jobs 3 -scheme Nyris -destination 'platform=iOS Simulator,name=<iPhone de
  la CI>' -only-testing:NyrisTests` (CI ; en local seulement si demandé) → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : clés du Secure Enclave, biométrie pour la clé humaine, verrou ».

### Task 3 : appairage — caméra, collage, lien, confirmation ; carte « Nouvel appareil »

**Files :** Create `Nyris/UI/Pair/{PairView.swift,QRScannerView.swift,ConfirmView.swift,NewDeviceCard.swift}`,
`Nyris/Model/PairModel.swift`, `Nyris/Store/Hosts.swift` ; Modify `project.yml` (`CFBundleURLTypes` `nyris`,
`NSCameraUsageDescription` « Scanner le code d'appairage d'une machine ») ; Test : `NyrisTests/PairModelTests.swift`,
`NyrisLink/Tests/…/ContractTests.swift` (`pair_against_test_host`), `NyrisUITests/PairFlowUITests.swift`.

**Interfaces :**
- Consumes : `parse_offer`, `pair`, `FfiSasSink`, `human_request` (cœur) ; `EnclaveSigner`.
- Produces : `QRScannerView` (`AVCaptureMetadataOutput`, type `.qr`, texte `nyris://pair?c=…`) ; collage ; lien
  `nyris://pair?c=` (`onOpenURL`) ; `ConfirmView` (machine, OS, chemins, portée, nom de l'iPhone modifiable — défaut
  `UIDevice.current.name` quand l'app y a droit, sinon « iPhone » ; code 3 + 3 en chasse fixe dès `on_sas`) ; `Hosts`
  (fichier JSON dans `Application Support`, protection `completeUntilFirstUserAuthentication` ; clés dans le Secure
  Enclave, sujets ntfy dans le trousseau) ; `NewDeviceCard` (accepter par `human_request`, refuser sans preuve) ;
  erreurs mappées aux textes communs.
- [ ] **Step 1 : tests rouges** : `offer_from_paste`, `offer_from_deep_link`, `errors_mapped`, `pair_against_test_host`,
  `pair_flow_simulated_qr` (XCUITest : QR simulé injecté par un argument de lancement de test), `new_device_card_
  requires_biometric`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : appairage par QR, code ou lien, confirmation à code ».

### Task 4 : machines — liste, modifier, retirer, états, journal de connexion ; vie de l'app

**Files :** Create `Nyris/UI/Hosts/{HostsView.swift,EditHostSheet.swift,ConnectionLogView.swift}`,
`Nyris/Model/{HostsModel.swift,Links.swift}` ; Test : `NyrisTests/{HostsModelTests.swift,LinksLifecycleTests.swift}`,
`NyrisUITests/HostsUITests.swift`.

**Interfaces :**
- Consumes : `LinkClient`, `trace_log` (cœur) ; `RemoteHostList`.
- Produces : `Links` (un `LinkClient` par machine ; `scenePhase == .background` → `beginBackgroundTask` et fermeture
  après 30 s ; retour au premier plan → reconnexion) ; `HostsView` (machines et machines jointes, état, chemin, pastille
  de pression si `hosts.v1`) ; « Modifier » (surnom, chemins ; clé épinglée inchangée) ; « Connecter » ; « Retirer »
  (clés supprimées du Secure Enclave, sujet du trousseau) ; `ConnectionLogView` (traces copiables).
- [ ] **Step 1 : tests rouges** : `links_close_after_30s_background`, `links_reopen_on_foreground`, `path_label_rules`,
  `edit_routes_keeps_pin`, `remove_deletes_keys`, contrat `hosts_against_test_host`, XCUITest `hosts_list_states`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : machines, chemins, journal de connexion ».

### Task 5 : accueil d'une machine — espaces par projet et groupe

**Files :** Create `Nyris/UI/Host/HostHomeView.swift`, `Nyris/Model/HostHomeModel.swift` ; Test :
`NyrisTests/HostHomeModelTests.swift`.

- Produces : projets, groupes et espaces dans l'ordre de la barre de gauche du bureau (J3d), pastilles d'agents en
  icône et en mot, tirer pour rafraîchir ; toucher un espace ouvre ses onglets (tâche 9).
- [ ] **Step 1 : tests rouges** : `projects_grouped_like_sidebar` (golden), `agent_badges_text_and_icon`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : accueil d'une machine ».

### Task 6 : agents — liste de toutes les machines, glisser, « Besoin de vous »

**Files :** Create `Nyris/UI/Agents/{AgentsView.swift,NeedsYouCard.swift}`, `Nyris/Model/AgentsModel.swift` ; Test :
`NyrisTests/AgentsModelTests.swift`, `NyrisUITests/AgentsUITests.swift`.

- Consumes : `ActivityList`, `ActivityChanged`, `ApprovalAnswer`, `AttentionSet`, `OrchGateResolve`, cartes de J7.
- Produces : sections « Besoin de vous », « Au travail », « Terminés » ; `swipeActions` « Classer », « Plus tard »
  (1 h, ce soir, demain), « Archiver », avec la barre « Annuler » 5 s avant l'envoi ; « Marquer comme lu » ; carte
  « Besoin de vous » (questions, permissions, propositions d'`approve`, portes `--human`, demandes des sous-agents dans
  la carte du fil parent) ; « Oui » une fois et « Non » sans biométrie, élargir une permission par geste humain.
- [ ] **Step 1 : tests rouges** : `agents_sorted_needs_you_first`, `swipe_undo_sends_nothing`,
  `swipe_settle_sends_client_op_id`, `yes_once_no_biometric`, `widen_permission_needs_human`,
  `subagent_request_in_parent_card`, contrat `approval_answer_golden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : agents de toutes les machines, glisser avec annulation, besoin de vous ».

### Task 7 : session terminal — rendu, historique, sélection, touches, rail, en direct, écho prédictif, taille

**Files :** Create `Nyris/UI/Terminal/{TerminalView.swift,GridView.swift,KeyRow.swift,SmartRail.swift}`,
`Nyris/Model/TerminalModel.swift` ; Test : `NyrisTests/{TerminalModelTests.swift,GridModelTests.swift}`,
`NyrisUITests/TerminalUITests.swift`.

- Consumes : `TerminalAttach` et images de lignes (J2), `TerminalScrollback`, `TerminalInput`, `TerminalResize`,
  `DataGap` ; `Predictor` (cœur).
- Produces : `GridView` (SwiftUI `Canvas` avec Core Text, JetBrains Mono, attributs de J2) ; 2 000 lignes d'historique
  puis plus au défilement ; pincer par paliers (50 % à 200 %) ; sélection par appui long et « Copier » ; `KeyRow`
  (Échap, Tab, ⇧Tab, flèches, Ctrl, Alt, ⇧ verrouillables) en `inputAccessoryView` ; rail (`1`, `2`, `y`,
  `continue`) ; « En direct » et « Ligne » ; champ sans autocorrection ni majuscule automatique
  (`.autocorrectionDisabled()`, `.textInputAutocapitalization(.never)`) ; écho prédictif ; taille : « Adapter le
  terminal au téléphone » (oui par défaut) ou grille rognée avec zoom ; appareil `read` sans saisie ; hors ligne :
  rangée grisée.
- [ ] **Step 1 : tests rouges** : `grid_applies_line_frames`, `scrollback_2000_then_more`, `predictive_echo_overlay`,
  `control_key_suspends_prediction`, `read_scope_no_input_row`, `offline_input_disabled`, `resize_on_type_when_fit`,
  contrat `terminal_attach_golden`, XCUITest `key_row_sends_escape_sequences`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : session terminal native, touches, rail, écho prédictif ».

### Task 8 : session chat — transcription, cartes, composer (`@`, `/`, photo, appareil photo), puce modèle

**Files :** Create `Nyris/UI/Chat/{ChatView.swift,Composer.swift,PermissionCard.swift,ModelChip.swift,CameraPicker.swift}`,
`Nyris/Model/ChatModel.swift` ; Modify `project.yml` (`NSPhotoLibraryUsageDescription` non requis avec
`PhotosPicker` ; `NSCameraUsageDescription` déjà posé) ; Test : `NyrisTests/ChatModelTests.swift`.

- Produces : transcription sans bulles, outils repliés, cartes de permission ; composer : `@` (recherche de fichiers et
  dossiers de l'espace), `/` (commandes de l'agent), `PhotosPicker`, appareil photo (`UIImagePickerController`
  `.camera` enveloppé), puce du modèle et options ; vue par défaut chat ou terminal par appareil et par onglet.
- [ ] **Step 1 : tests rouges** : `transcript_from_after_seq`, `send_has_message_id`, `at_opens_file_search`,
  `slash_lists_agent_commands`, `photo_attached_as_image_part`, `view_default_per_tab`, contrat `chat_golden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : session chat, composer, photo et appareil photo ».

### Task 9 : onglets d'un espace, nouvel onglet, lancer un agent ; gestes humains

**Files :** Create `Nyris/UI/Workspace/{TabsSheet.swift,NewTabSheet.swift}`, `Nyris/UI/Human/HumanGestureSheet.swift`,
`Nyris/Model/{WorkspaceModel.swift,HumanGesture.swift}` ; Test : `NyrisTests/{WorkspaceModelTests.swift,
HumanGestureTests.swift}`.

- Produces : onglets groupés, « Fermer la sélection » (sauf épinglés), « Nouvel onglet » (terminal ou agent : agent,
  modèle, invite), lancer un agent sans toucher la fenêtre du bureau ; `HumanGesture.run(request)` : `HumanChallenge`
  → feuille qui montre **`Challenge.summary`** tel quel → `sign_human` (Face ID) → requête prouvée ; annuler → rien.
- [ ] **Step 1 : tests rouges** : `tabs_grouped`, `bulk_close_skips_pinned`, `launch_agent_request_shape`,
  `human_gesture_shows_daemon_summary`, `human_gesture_cancel_sends_nothing`, contrat `full_access_with_proof`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : onglets, nouvel onglet, gestes humains par Face ID ».

### Task 10 : hors ligne — file du chat et des marques, brouillons, derniers messages

**Files :** Create `Nyris/Store/{Outbox.swift,Drafts.swift,RecentCache.swift}` ; Test : `NyrisTests/{OutboxTests.swift,
DraftsTests.swift,RecentCacheTests.swift}`.

- Produces : `Outbox` (chat et marques en file, envoyés dans l'ordre avec leurs `message_id` et `client_op_id`
  d'origine) ; `Drafts` (chat, invites, commit, revue, nouvel espace) ; `RecentCache` (derniers messages au
  relancement, cachés par le verrou, effacés à « Retirer ») ; saisie de terminal jamais en file ; « résultat inconnu »
  montré tel quel.
- [ ] **Step 1 : tests rouges** : `chat_queue_in_order`, `chat_queue_dedup`, `marks_queued_with_op_id`,
  `terminal_input_never_queued`, `drafts_survive_restart`, `recent_shown_while_reconnecting`, `unknown_result_not_resent`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : file hors ligne, brouillons, derniers messages ».

### Task 11 : notifications par l'app ntfy et liens profonds ; réglages, accueil

**Files :** Create `Nyris/Notify/{NtfyWizard.swift,NotifyModel.swift}`, `Nyris/UI/Settings/*.swift`,
`Nyris/UI/Onboarding/OnboardingView.swift`, `Nyris/DeepLinks.swift` ; Test : `NyrisTests/{NotifyModelTests.swift,
DeepLinksTests.swift,SettingsTests.swift}`.

**Interfaces :**
- Consumes : `NotifyRegister { ntfy: true }`, `NotifyRegistration { topic, server }`, `NotifySettingsSet { presence,
  hosts, detailed }`, `NotifyResolve` (J11c).
- Produces :
  - **Step 0 (à vérifier au plan, spec §5.21)** : lire la documentation de ntfy : forme du lien d'abonnement de l'app
    iOS (`ntfy://<serveur>/<sujet>` ou autre), comportement d'un serveur auto-hébergé sans `upstream-base-url`, et si
    l'app ntfy d'iOS retire une notification après `DELETE` ; noter le résultat au rapport et dans l'aide.
  - `NtfyWizard` : pour chaque machine, `NotifyRegister { ntfy }` → sujet (26 caractères) gardé dans le trousseau
    (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`) ; « S'abonner dans ntfy » ouvre le lien relevé au Step 0 ;
    app ntfy absente → lien vers l'App Store de ntfy ; « Tester » → `NotifyTest` ;
  - `DeepLinks` : `nyris://n/<jeton>` → `NotifyResolve` sur chaque machine connectée jusqu'à une réponse → ouvre
    l'agent ou la carte ; jeton inconnu partout → « Cette notification a expiré » ; `nyris://pair?c=…` (tâche 3) ;
  - Réglages (table commune de J11d) ; « Notifications détaillées » désactivé par défaut, avec l'avertissement ;
    présence « Toujours / Seulement absent / Jamais » ; filtres par machine ; marges des zones sûres respectées
    (`safeAreaInset`, l. 657) ;
  - accueil au premier lancement (table commune).
- [ ] **Step 1 : tests rouges** : `ntfy_detail_off_by_default` ; `topic_stored_in_keychain` ;
  `click_token_resolved_over_link` (le jeton n'est jamais interprété localement) ; `expired_token_message` ;
  `deep_link_routes` ; `settings_presence_sent` ; `onboarding_once`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte ; réception réelle par l'app
  ntfy vérifiée à la main.
- [ ] **Step 5 :** commit « ios : notifications par ntfy, liens profonds, réglages, accueil ».

### Task 12 : accessibilité, goldens, construction publiée (IPA SideStore), bout en bout

**Files :** Create `NOTICE.md`, `NyrisUITests/EndToEndUITests.swift`, `docs/verification-manuelle.md` ; Modify les vues
(étiquettes VoiceOver), `altstore-source.json`, `.github/workflows/release.yml` ; dépôt principal : `docs/features.md`.

- [ ] **Step 1 : accessibilité** : étiquettes VoiceOver sur chaque contrôle (`accessibilityLabel`), Dynamic Type
  jusqu'à `accessibility3` sans perte d'action, cibles de 44 pt, état jamais par la couleur seule, code lu chiffre par
  chiffre ; tests `voiceover_labels_present` (XCUITest : chaque bouton a une étiquette), `dynamic_type_xxl`.
- [ ] **Step 2 : goldens** : chaque scénario de `core/crates/nyris-link/goldens/` rejoué contre le faux hôte
  (`ContractTests`, `swift test` sur macOS) ; CI sur chaque étiquette du protocole.
- [ ] **Step 3 : bout en bout (CI macOS)** : démon du sous-module construit, `nyris serve --bind 127.0.0.1
  --no-pairing`, `nyris pair --json` sous `script -q` qui répond « o » ; le simulateur colle le code, s'appaire, ouvre
  un terminal, tape `echo nyris`, lit la sortie ; un agent de test qui finit → le faux `curl` du démon reçoit un `POST`
  ntfy au texte générique.
- [ ] **Step 4 : publication** : étiquette `v0.1.0` → IPA non signée et `altstore-source.json` sur la publication
  GitHub (« publication iOS sans compte Apple payant ») ; `NOTICE.md` (licences, Orca, polices OFL, UniFFI MPL-2.0 avec
  l'adresse de sa source).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous) ; commit « ios : accessibilité, goldens,
  publication SideStore, bout en bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : IPA installée par SideStore ; appairage par QR
(même code) ; terminal et taille rendue au bureau 3 s après le départ ; accès complet avec Face ID ; Wi-Fi → 4G → Wi-Fi ;
notification ntfy réelle, texte générique, ouverture de l'agent par `nyris://n/…` ; révocation depuis le Mac ;
`human_key_requires_biometry` sur l'iPhone ; VoiceOver sur l'appairage et un terminal.

## `docs/features.md` : lignes de J11e (dépôt principal)

Règle de J11d : une ligne partagée reste `[~]` « iOS (J11e) ; Android : J11d » ; **le dernier fusionné des deux** la
passe à `[x]`.

| Ligne | Après J11e | Tâche |
|---|---|---|
| 577 écho prédictif | `[~]` « iOS (J11e) ; bureau J11f » (ou « Android J11d » s'il n'est pas fusionné) | 7 |
| 621, 622, 624, 627, 628, 629, 630, 631, 632, 652, 675, 676, 678, 680, 682, 683, 687 | `[x]` si J11d est fusionné, sinon `[~]` « iOS (J11e) ; Android : J11d » | 3–11 |
| 623 taille tenue par le téléphone | `[~]` « téléphones (J11d, J11e) ; puce J11f » | 7 |
| 638 lancer un agent | `[~]` « lancer (J11d, J11e) ; confier J11g, J11h » | 9 |
| 649 notifications | `[~]` « Android et iOS par UnifiedPush et ntfy (J11c, J11d, J11e) ; APNs et FCM J14 » | 11 |
| 651 réglages | `[~]` « téléphones ; navigateur J12 ; voix J14 » | 11 |
| 657 modules natifs | `[~]` « retrait et marges (J11d, J11e) ; Play Store J14 » | 11 |

Lignes déplacées hors de J11 (notes, sans case) : l. 654 (iPad), 662 (Live Activities), 663 (widgets), 664 (lecture à
voix haute) → J14.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier iOS (fichiers et Quick Look, git, revue, PR, nouvel espace, tâches, historique, commandes rapides, comptes, MCP, machine, liens d'invite) | J11h |
| APNs (compte Apple), Live Activities, widgets, iPad | J14 |

## Self-review

- **Couverture** : mêmes douze tâches que J11d (§7), avec les API d'iOS : Secure Enclave et `LAContext` (2),
  AVFoundation (3), `beginBackgroundTask` (4), `Canvas` et Core Text (7), `PhotosPicker` (8), ntfy et `NotifyResolve`
  (11), SideStore (12) ; §5.21 iOS → 11 ; §5.25 → 1–12 ; §6 « Apps mobiles » → tests de chaque tâche, goldens 12.
- **Étiquettes** : départ `link-v1.1` (attendue au Step 0 de la tâche 1) ; aucune étiquette posée dans le dépôt
  principal.
- **Types** : liaisons et `goldens/` de J11d tâche 1 ; `EnclaveSigner` (2) repris en 3, 9 ; `HumanGesture` (9) repris en
  3, 6, 8 ; `Outbox` (10) repris en 6, 8.
- **Review Focus** : chaque ligne a son test (la biométrie sur appareil réel est dans la vérification manuelle).
