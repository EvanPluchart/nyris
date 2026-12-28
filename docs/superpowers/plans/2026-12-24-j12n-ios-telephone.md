# J12n — iOS : navigateur et appareils sur le téléphone : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **BLOQUÉ jusqu'à ce que J11 soit construit**, et jusqu'à l'étiquette `link-v1.3` posée par J12l (spec §7,
> décision). Ce plan vit dans le dépôt **`nyris-ios`** (créé par J11e T1, complété par J11h) ; la tâche 1 vérifie au
> Step 0 que J11e et J11h sont fusionnés dans ce dépôt et que `link-v1.3` existe dans le dépôt principal, et s'arrête
> sinon.

**Découpage :** J12n (6 tâches, dépôt `nyris-ios`) part de **`link-v1.3`** (J12l), **en parallèle de J12m** (dépôt
`nyris-android`, un agent chacun). Les six tâches sont celles de J12m, écrites ici pour SwiftUI ; ce plan se lit seul.
Il ne numérote rien (table de J12a) : il lit `proto/` et les goldens à l'étiquette ; un manque se corrige par un
amendement à J12l, dans son bloc.

**Goal :** depuis l'iPhone, le propriétaire regarde et touche les onglets du navigateur d'un espace (vue « Mobile »
ou « Web »), un simulateur ou un émulateur diffusé (avec « secouer »), l'aperçu d'un serveur de développement dans un
navigateur flottant au-dessus du fil, règle la qualité de l'image, et répond aux cartes d'accord de J12 avec la preuve
humaine de J11.

**Architecture** (dépôt `nyris-ios`, conventions de J11e et J11h) :
- **Modèles** (Observation) : `Nyris/Model/Browser/{BrowserTabsModel.swift,BrowserStreamModel.swift}`,
  `Nyris/Model/Devices/DeviceStreamModel.swift`, `Nyris/Model/Cards/ApprovalCardsModel.swift`.
- **Vues** (SwiftUI) : `Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift,FloatingBrowser.swift}`,
  `Nyris/UI/Devices/{DevicesView.swift,DeviceStreamView.swift}`, `Nyris/UI/Cards/ApprovalCardSheet.swift`,
  `Nyris/UI/Settings/BrowserSettingsView.swift` (Réglages de J11e).
- **Média** : `Nyris/Media/{H264Layer.swift,JpegFrames.swift,FrameView.swift,ShakeRelay.swift}`.
- **Tests** : `NyrisTests/{BrowserStreamModelTests.swift,DeviceStreamModelTests.swift,ShakeRelayTests.swift,
  FloatingBrowserTests.swift,BrowserSettingsTests.swift,ApprovalCardsModelTests.swift,H264LayerTests.swift}` ; contrats
  dans `NyrisLink/Tests/NyrisLinkTests/{BrowserContractTests.swift,DevicesContractTests.swift,CardsContractTests.swift}`
  (`ContractTests` de J11e, faux hôte `test-host`) ; `NyrisUITests/J12EndToEndUITests.swift`.

**Tech Stack :** Swift, SwiftUI, Observation, iOS 17 ; swift-protobuf (J11e) ; `AVSampleBufferDisplayLayer` et
`CMVideoFormatDescriptionCreateFromH264ParameterSets` (AVFoundation, CoreMedia : décodage matériel H.264, plateforme) ;
`UIImage(data:)` (JPEG, PNG) ; secousse par `motionEnded(_:with:)` d'UIKit (plateforme, aucun accord) ; aucune
bibliothèque neuve ; cœur Rust par le sous-module `core/` passé à `link-v1.3`.

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.18 « Téléphone » ;
§5.21 (« toute carte de J12 depuis le téléphone : preuve humaine ») ; §5.5 (vue, saisie, accusés d'images) ; §5.17
(gestes, coordonnées 0–1) ; §7 « J12n » ; §8 l. 646, 651, 667, 668. Plans amont : `2026-12-24-j11e-ios-piloter.md`
(`LinkClient`, `Links`, `HumanGestureSheet` et `HumanGesture`, `ContractTests`, `test-host`, `Tokens.swift`),
`2026-12-24-j11h-ios-atelier.md` (conventions de ce dépôt), `2026-12-24-j12l-distant.md` (portées, goldens,
`card_texts.json`, `quality` 120), `2026-12-24-j12b-onglet-navigateur.md` (`BrowserView`, `BrowserInput`,
`BrowserEmulationSet`, accusés), `2026-12-24-j12k-emulateurs.md` (`EmulatorView`, `EmulatorInput`,
`EmulatorAction` `EMULATOR_VERB_SHAKE`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/src/browser/` (session diffusée, vues « Web » et « Mobile »),
`mobile/app/settings.tsx` (rubrique Navigateur) — lus pour la forme, **aucun code React repris**. T3Code (MIT, d'après
le texte de `docs/features.md` seulement) : `apps/mobile/src/features/devices`, `TunnelWebView` (forme du navigateur
flottant ; **le tunnel n'est pas repris**, décision de la spec).

**Écart avec la spec §7 :** aucun (six tâches, dans l'ordre de J12m). Numéros : **aucun** ; la queue libre de J12a
(`Request` 514, `Response` 248, `Event` 102) **reste intacte**. Précision : le décodage H.264 passe par
`AVSampleBufferDisplayLayer` (décodage matériel et affichage en une couche) plutôt qu'une `VTDecompressionSession`
tenue à la main : moins de code, même décodeur matériel.

## Global Constraints

- Celles de J11e et J11h valent sans changement : commande des Steps 2 et 4 quand la tâche n'en écrit pas : en CI,
  `nice -n 10 xcodebuild test -jobs 3 -scheme Nyris -destination 'platform=iOS Simulator,name=<iPhone de la CI>'
  -only-testing:NyrisTests/<classe de la tâche>` (FAIL puis PASS) ; en local, `cd NyrisLink && nice -n 10 swift test`
  pour les tests de contrat ; un seul simulateur à la fois ; licences Apache-2.0, MIT, BSD, OFL ; iOS 17 et plus ;
  actions GitHub épinglées par SHA ; projet Xcode généré par XcodeGen (`project.yml`), jamais committé.
- Contrats : chaque vue rejoue le golden de sa requête (`link-v1.3`) contre `test-host` ; aucune requête construite à la
  main hors de swift-protobuf.
- Portées (§5.18) : regarder = `read` (`BrowserView`, `EmulatorView`) ; toucher et taper = `control`
  (`BrowserInput`, `EmulatorInput`, `EmulatorAction`) ; « accorder un profil `ask`, une app de computer use ou un port
  local depuis le téléphone = geste humain à preuve humaine (J11 §5.10) » → `HumanGesture` (J11e) ; « Le téléphone
  répond aux cartes d'accord ; il n'a pas de vue de computer use ».
- Aperçu d'un serveur de développement : « **par la diffusion d'un onglet, jamais par un tunnel qui expose le port du
  serveur au téléphone** ».
- Images : accusé de chaque image (deux en vol au plus, J12b) ; décodage hors du fil principal (`Task.detached` ou la
  couche) ; l'image précédente rendue.
- Textes d'interface en français ; direction Atelier, accent ambre `#e0a458` par `Nyris/Theme/Tokens.swift` (J11e).
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Un tunnel ou un port ouvert pour l'aperçu** : « Aperçu du serveur » sur `localhost:5173` : aucune requête
   `HostTunnelOpen`, aucune connexion de l'iPhone vers un port de l'hôte ; seul un onglet diffusé. → tâche 3
   (`testPreviewNeverTunnels`).
2. **Une carte répondue sans preuve** : réponse à `computer_app` ou `browser_profile` sans Face ID, preuve rejouée,
   réponse gardée pour plus tard après la fermeture de la feuille : rien ne part sans `HumanGesture` ; refus du démon
   montré tel quel. → tâche 5 (`testCardAnswerNeedsProof`).
3. **Une saisie qui part en lecture seule** : iPhone appairé en `read`, simulateur sans `idb` (`read_only`) : le
   toucher ne part pas, bandeau « Lecture seule » ; jamais de file de saisies rejouée. → tâche 1
   (`testReadScopeNoInput`), tâche 2 (`testDeviceReadOnlyBanner`).
4. **Un décodage qui fuit ou se fige** : flux H.264 à 8 Mbit/s, image clé perdue, nouvelle configuration (rotation de
   l'appareil), app en arrière-plan : couche vidée (`flush`) et reconfigurée, images jusqu'à l'image clé jetées, couche
   rendue à la sortie de la vue ; `status == .failed` → relance à la prochaine image clé. → tâche 2
   (`testDecoderReconfigAndRelease`).
5. **Une secousse involontaire** : « secouer » ne part que depuis la vue de l'appareil au premier plan, une fois par
   seconde au plus ; la secousse système « Annuler la saisie » n'est pas volée ailleurs dans l'app. → tâche 2
   (`testShakeOnlyOnDeviceViewAndRate`).

---

### Task 1 : onglets de l'espace, image diffusée, toucher et saisie, vues « Mobile » et « Web » (l. 646)

**Files :** Create `Nyris/Model/Browser/{BrowserTabsModel.swift,BrowserStreamModel.swift}`,
`Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift}`, `Nyris/Media/{JpegFrames.swift,FrameView.swift}`,
`NyrisLink/Tests/NyrisLinkTests/BrowserContractTests.swift`, `NyrisTests/BrowserStreamModelTests.swift` ; Modify
`.gitmodules`/`core` (→ `link-v1.3`), `NyrisLink/Sources/Proto/*` (régénérés), navigation de l'espace (J11h),
`project.yml`.

**Interfaces :**
- Consumes : `LinkClient` (requêtes et flux, J11e), `BrowserTabList`, `BrowserTabCreate`, `BrowserView` (`quality`,
  champ 120), `BrowserStreamItem`, `BrowserInput`, `BrowserEmulationSet` (J12a, J12b, J12l).
- Produces :
  - `TabsView` : onglets de l'espace (titre, origine, favicon) ; « Nouvel onglet » (adresse) ; ouverture → vue ;
  - `BrowserStreamModel` (`@Observable`) : ouvre la vue à la taille de l'écran (points × échelle), accuse chaque image,
    deux en vol au plus ; JPEG décodés hors du fil principal (`JpegFrames` : `UIImage(data:)` puis
    `preparingForDisplay()`) ; image précédente lâchée ; `FrameView` garde le rapport ;
  - toucher → `BrowserInput.mouse` (appui, glisser, relâcher) aux coordonnées de la page ; deux doigts → `wheel` ;
    clavier (`UIKeyInput` dans un `UIViewRepresentable`) → `text` et `key` (Retour, Effacer, flèches d'un clavier
    matériel) ; appui long → menu contextuel de J12b ;
  - bascule « Mobile » / « Web » : `BrowserEmulationSet { preset: "mobile" }` ou retrait ;
  - portée `read` seule : vue permise, toucher désactivé, bandeau « Lecture seule ».
- [ ] **Step 0 :** J11e et J11h fusionnés dans `nyris-ios` ; `git -C core fetch --tags && git -C core checkout
  link-v1.3`, `nice -n 10 scripts/gen-proto.sh`, `nice -n 10 scripts/build-core.sh`, `xcodegen generate`.
- [ ] **Step 1 : tests rouges** : `BrowserContractTests` (`browser_tab_list`, `browser_view` + trois éléments de flux,
  `browser_input` toucher et texte, `browser_emulation_set` « Mobile » : goldens rejoués contre `test-host`) ;
  `testAcksTwoInFlight` ; `testTouchMapsToPage` (rapport gardé, bandes ignorées) ; `testReadScopeNoInput`.
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter BrowserContractTests` → FAIL ; en CI, `xcodebuild test
  … -only-testing:NyrisTests/BrowserStreamModelTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : navigateur de l'espace diffusé, vues Mobile et Web ».

### Task 2 : simulateur ou émulateur diffusé, geste « secouer » (l. 667)

**Files :** Create `Nyris/Model/Devices/DeviceStreamModel.swift`, `Nyris/UI/Devices/{DevicesView.swift,
DeviceStreamView.swift}`, `Nyris/Media/{H264Layer.swift,ShakeRelay.swift}`, `NyrisLink/Tests/NyrisLinkTests/
DevicesContractTests.swift`, `NyrisTests/{DeviceStreamModelTests.swift,ShakeRelayTests.swift,H264LayerTests.swift}`.

**Interfaces :**
- Consumes : `EmulatorDeviceList`, `EmulatorAttach`, `EmulatorView` (`quality`), `EmulatorStreamItem`,
  `EmulatorInput`, `EmulatorAction` (`EMULATOR_VERB_SHAKE`, `EMULATOR_VERB_BUTTON`), `EmulatorDetach` (J12k, J12l).
- Produces :
  - `DevicesView` : appareils de chaque hôte joint (nom, OS, état, loué par) ; « Ouvrir » → attache dans l'espace
    courant ; `device_leased` montré tel quel ;
  - `H264Layer` : `AVSampleBufferDisplayLayer` dans un `UIViewRepresentable` ; `EmulatorVideoConfig` (SPS, PPS) →
    `CMVideoFormatDescriptionCreateFromH264ParameterSets` ; chaque NAL en AVCC (longueur 4 octets) →
    `CMSampleBuffer` (`kCMSampleAttachmentKey_DisplayImmediately`) ; nouvelle configuration → `flush()` et nouvelle
    description ; `status == .failed` → `flush()` et attente d'une image clé ; vue quittée ou app en arrière-plan →
    `flushAndRemoveImage()` et fermeture du flux ; MJPEG d'`idb` par `JpegFrames` (tâche 1) ; PNG du repli lecture seule
    par `UIImage(data:)` ;
  - toucher → `EmulatorInput.touch` (0–1) ; glisser → `gesture` ; pincer → deux pointeurs ; barre : Accueil, Retour,
    Récents (Android), « Secouer » ;
  - `ShakeRelay` : `motionEnded(.motionShake, with:)` reçu par un contrôleur hôte de `DeviceStreamView` seulement
    (premier répondeur tant que la vue est visible) → `EmulatorAction { verb: EMULATOR_VERB_SHAKE }`, une fois par seconde au plus ;
    ailleurs dans l'app, la secousse garde son sens système ; refus (`emulator_unavailable`) montré ;
  - `read_only` → bandeau « Lecture seule : installez idb sur l'hôte ».
- [ ] **Step 1 : tests rouges** : `DevicesContractTests` (`emulator_device_list`, `emulator_view` + config + image clé +
  JPEG, `emulator_input` toucher et geste, `emulator_action` `EMULATOR_VERB_SHAKE` et `EMULATOR_VERB_BUTTON`) ; `testShakeOnlyOnDeviceViewAndRate`
  (deux secousses en 400 ms → une action ; vue cachée → aucune) ; `testDeviceReadOnlyBanner` ;
  `testDecoderReconfigAndRelease` (fixture H.264 de J12k : couche en `.rendering`, nouvelle config → `flush`, sortie →
  `flushAndRemoveImage`).
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter DevicesContractTests` → FAIL ; en CI, `xcodebuild test
  … -only-testing:NyrisTests/DeviceStreamModelTests -only-testing:NyrisTests/ShakeRelayTests
  -only-testing:NyrisTests/H264LayerTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : simulateurs et émulateurs diffusés, secouer ».

### Task 3 : navigateur flottant au-dessus du fil pour le serveur de développement, par diffusion (l. 668)

**Files :** Create `Nyris/UI/Browser/FloatingBrowser.swift`, `NyrisTests/FloatingBrowserTests.swift` ; Modify la vue du
fil (J11e/J11h, chat), `Nyris/Model/Browser/BrowserStreamModel.swift`.

**Interfaces :**
- Consumes : liste des ports de l'espace (J5, par le lien), `BrowserTabCreate { url: "http://localhost:<port>" }`
  (créé **sur l'hôte**), vue de la tâche 1.
- Produces :
  - dans le fil, bouton « Aperçu » quand l'espace a un port servi (J5) ou qu'un message contient `localhost:<port>` ;
    choix du port ; onglet ouvert sur l'hôte (ou repris), montré dans une fenêtre flottante au-dessus du fil
    (`overlay`, déplaçable, réduite en pastille, plein écran) ;
  - **aucun tunnel** : ni `HostTunnelOpen`, ni connexion de l'iPhone vers un port de l'hôte ; la fenêtre est la vue
    diffusée de la tâche 1 ;
  - fermer la fenêtre ferme la vue, pas l'onglet.
- [ ] **Step 1 : tests rouges** : `testPreviewNeverTunnels` (faux `LinkClient` : seulement `browser_tab_list`,
  `browser_tab_create`, `browser_view`, jamais `host_tunnel_open`) ; `testPreviewReusesTab` ; `testCloseKeepsTab`.
- [ ] **Step 2 :** en CI, `xcodebuild test … -only-testing:NyrisTests/FloatingBrowserTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : aperçu du serveur de développement en navigateur flottant ».

### Task 4 : réglages Navigateur (l. 651)

**Files :** Create `Nyris/UI/Settings/BrowserSettingsView.swift`, `NyrisTests/BrowserSettingsTests.swift` ; Modify la
liste des Réglages de J11e, `Nyris/Store/` (préférences locales de J11e).

**Interfaces :**
- Consumes : `BrowserView.quality`, `EmulatorView.quality` (champ 120, J12l), préférences locales (J11e).
- Produces : rubrique « Navigateur » : « Qualité de l'image » (Automatique, Économe, Haute → `auto`, `low`, `high`) ;
  « Vue par défaut » (Mobile, Web) ; « Appareils : qualité » ; gardés sur l'iPhone, envoyés à chaque ouverture de vue ;
  « Automatique » laisse le démon choisir sur le débit (J12l T2).
- [ ] **Step 1 : tests rouges** : `testQualitySentWithView` ; `testDefaultViewApplied`.
- [ ] **Step 2 :** en CI, `xcodebuild test … -only-testing:NyrisTests/BrowserSettingsTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : réglages Navigateur ».

### Task 5 : cartes d'accord de J12 avec preuve humaine (J11 §5.10)

**Files :** Create `Nyris/Model/Cards/ApprovalCardsModel.swift`, `Nyris/UI/Cards/ApprovalCardSheet.swift`,
`NyrisLink/Tests/NyrisLinkTests/CardsContractTests.swift`, `NyrisTests/ApprovalCardsModelTests.swift`.

**Interfaces :**
- Consumes : `ApprovalCardList`, `ApprovalCardsChanged`, `ApprovalCardAnswer` (J12a), `HumanGesture` et
  `HumanGestureSheet` (J11e), `card_texts.json` (golden de J12l T7), notifications de J11c.
- Produces :
  - feuille de carte : titre et corps **pris de `card_texts.json`** pour chaque `kind` (`browser_profile`,
    `browser_port`, `computer_app`, `android_device`, `mcp_app_tool`) ; boutons selon `choices` (« Une fois »,
    « Toujours », « Refuser ») inactifs 1 s après l'affichage (règle de J12b) ;
  - réponse → `HumanGesture` : Face ID ou Touch ID, résumé du démon montré tel quel, rien ne part sans preuve ;
    jamais gardée pour un envoi plus tard ; refus du démon (`human_proof_invalid`, carte expirée) montré ;
  - notification « Accord demandé : <titre> » qui ouvre la feuille.
- [ ] **Step 1 : tests rouges** : `CardsContractTests` (`approval_card_list`, `approval_card_answer` avec preuve) ;
  `testCardTextsMatchDesktop` ; `testCardAnswerNeedsProof` (biométrie refusée → aucune requête ; preuve rejouée → refus
  montré) ; `testCardAnswerNotQueued` ; `testButtonsArmedAfter1s`.
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter CardsContractTests` → FAIL ; en CI, `xcodebuild test
  … -only-testing:NyrisTests/ApprovalCardsModelTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : cartes d'accord de J12 à preuve humaine ».

### Task 6 : bout en bout en CI (simulateur, faux hôte de J11), `features.md`

**Files :** Create `NyrisUITests/J12EndToEndUITests.swift` ; Modify `.github/workflows/ci.yml`,
`THIRD_PARTY_NOTICES.md` ; dépôt principal : `docs/features.md` (branche et fusion à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `test-host` (feature du cœur, J11e).
- Produces :
  - `J12EndToEndUITests` (CI, simulateur iPhone, `test-host` avec faux Chrome et faux `adb` de J12) : onglets → vue →
    toucher → « Mobile » → appareil → image → secouer (événement simulé) → aperçu flottant → carte répondue avec une
    biométrie de test (`LAContext` simulé par J11e) ;
  - notices : Orca et T3Code (formes reprises, aucun code) ;
  - `features.md` du dépôt principal : table ci-dessous.
- [ ] **Step 1 :** test rouge (`J12EndToEndUITests`, CI).
- [ ] **Step 2 :** notices ; `features.md` du dépôt principal (si J12m n'est pas encore fusionné, lignes en `[~]`
  « iOS (J12n) ; Android : J12m » ; le second fusionné les coche).
- [ ] **Step 3 :** `cd NyrisLink && nice -n 10 swift test` une fois ; CI verte (simulateur).
- [ ] **Step 4 :** commit « J12n : bout en bout, features.md ».

## `docs/features.md` : lignes de J12n (dépôt principal)

| Ligne | Après J12n (et J12m) | Tâche |
|---|---|---|
| 646 session de navigateur sur le téléphone | `[x]` « onglets diffusés, toucher, saisie, vues Mobile et Web (J12m, J12n) » | 1 |
| 667 simulateur et émulateur sur le téléphone, secouer | `[x]` « flux H.264 et MJPEG, gestes, secouer (J12m, J12n) » | 2 |
| 668 aperçu du serveur de développement | `[x]` « navigateur flottant au-dessus du fil, par diffusion d'un onglet, jamais par tunnel (J12m, J12n) » | 3 |
| 651 réglages du téléphone | `[~]` « rubrique Navigateur : qualité, vue par défaut (J12m, J12n) ; autres rubriques : J11 » | 4 |
| 612 navigateur distant diffusé | `[x]` « bureau (J12l) et téléphone (J12m, J12n) » | 1 |
| 526 appareils sur des hôtes | `[x]` « baux, hôtes, flux vers le bureau et le téléphone (J12k, J12l, J12m, J12n) » | 2 |

> **Amendement (pré-vol J12, C20)** : la ligne 667 prend le texte de J12m : `[x]` « flux H.264 et MJPEG, gestes, secouer (iOS :
> menu du Simulateur si aucun verbe public, J12k) (J12m, J12n) ».

## Self-review

- **Couverture** : §5.18 « Téléphone » : session diffusée et vues (1), appareil et secousse (2), aperçu flottant sans
  tunnel (3), réglages (4), cartes à preuve humaine (5) ; §7 J12n : six tâches, les mêmes que J12m, en SwiftUI ;
  blocage J11 en tête et au Step 0 de la tâche 1 ; le plan se lit sans J12m.
- **Types** : aucun message neuf ; `quality` (champ 120 de J12l) ; goldens de `link-v1.3`.
- **Numéros** : aucun ; la queue libre de J12a (514, 248, 102) n'est pas touchée.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : vues décrites par leurs requêtes et leurs règles, pas au pixel.
