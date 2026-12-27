# J12m — Android : navigateur et appareils sur le téléphone : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **BLOQUÉ jusqu'à ce que J11 soit construit**, et jusqu'à l'étiquette `link-v1.3` posée par J12l (spec §7,
> décision). Ce plan vit dans le dépôt **`nyris-android`** (créé par J11d T1, complété par J11g) ; la tâche 1 vérifie
> au Step 0 que J11d et J11g sont fusionnés dans ce dépôt et que `link-v1.3` existe dans le dépôt principal, et
> s'arrête sinon.

**Découpage :** J12m (6 tâches, dépôt `nyris-android`) part de **`link-v1.3`** (J12l), **en parallèle de J12n** (dépôt
`nyris-ios`, un agent chacun). Ne numérote rien (table de J12a : « J12m et J12n ne numérotent rien ») : il lit `proto/`
et les goldens à l'étiquette ; un manque découvert se corrige par un amendement à J12l, dans son bloc.

**Goal :** depuis le téléphone, le propriétaire regarde et touche les onglets du navigateur d'un espace (vue
« Mobile » ou « Web »), un simulateur ou un émulateur diffusé (avec « secouer »), l'aperçu d'un serveur de
développement dans un navigateur flottant au-dessus du fil, règle la qualité de l'image, et répond aux cartes d'accord
de J12 avec la preuve humaine de J11.

**Architecture** (chemins relatifs à `app/src/main/kotlin/dev/nyris/android/`, comme J11d et J11g) :
- **Modèles** : `model/browser/{BrowserTabsViewModel.kt,BrowserStreamViewModel.kt}`,
  `model/devices/DeviceStreamViewModel.kt`, `model/cards/ApprovalCardsViewModel.kt`.
- **Écrans** : `ui/browser/{TabsScreen.kt,BrowserStreamView.kt,FloatingBrowser.kt}`, `ui/devices/{DevicesScreen.kt,
  DeviceStreamView.kt}`, `ui/cards/ApprovalCardSheet.kt`, `ui/settings/BrowserSettings.kt` (Réglages de J11d).
- **Média** : `media/{H264Decoder.kt,JpegFrames.kt,FrameSurface.kt,ShakeDetector.kt}`.
- **Contrats** : `app/src/test/…/contract/{BrowserContractTest.kt,DevicesContractTest.kt,CardsContractTest.kt}`
  (`ContractTest` de J11d T12, faux hôte `test-host`).

**Tech Stack :** Kotlin, Jetpack Compose, Wire (protobuf, J11d), `MediaCodec` (H.264, plateforme), `BitmapFactory`
(JPEG, plateforme), `SensorManager` (secousse, plateforme) ; aucune bibliothèque neuve ; cœur Rust par le sous-module
`core/` passé à `link-v1.3`.

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.18 « Téléphone » ;
§5.21 (« toute carte de J12 depuis le téléphone : preuve humaine ») ; §5.5 (vue, saisie, accusés d'images) ; §5.17
(gestes, coordonnées 0–1) ; §7 « J12m » ; §8 l. 646, 651, 667, 668. Plans amont : `2026-12-24-j11d-android-piloter.md`
(`LinkClient`, `HumanGesture.run`, `Outbox`, `ContractTest`, `test-host`, thème), `2026-12-24-j11g-android-atelier.md`
(conventions de ce dépôt), `2026-12-24-j12l-distant.md` (portées, goldens, `card_texts.json`, `quality` 120),
`2026-12-24-j12b-onglet-navigateur.md` (`BrowserView`, `BrowserInput`, `BrowserEmulationSet`, accusés),
`2026-12-24-j12k-emulateurs.md` (`EmulatorView`, `EmulatorInput`, `EmulatorAction` `EMULATOR_VERB_SHAKE`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/src/browser/` (session diffusée, vues « Web » et « Mobile »),
`mobile/app/settings.tsx` (rubrique Navigateur) — lus pour la forme, **aucun code React repris**. T3Code (MIT, d'après
le texte de `docs/features.md` seulement) : `apps/mobile/src/features/devices`, `TunnelWebView` (forme du navigateur
flottant ; **le tunnel n'est pas repris**, décision de la spec).

**Écart avec la spec §7 :** aucun (six tâches, dans l'ordre). Numéros : **aucun** ; J12a laisse à J12m et J12n une
queue libre (`Request` 514, `Response` 248, `Event` 102) qui **reste intacte** : un besoin de numéro passe par un
amendement à J12l.

## Global Constraints

- Celles de J11d et J11g valent sans changement : `nice -n 10 ./gradlew --max-workers=3 …` ; commande des Steps 2 et 4
  quand la tâche n'en écrit pas : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '<classe de test
  de la tâche>'` (FAIL puis PASS) ; tests d'interface sur émulateur **en CI seulement** ; licences Apache-2.0, MIT, BSD,
  OFL ; Android 11 et plus ; aucun Google Play Services ; actions GitHub épinglées par SHA.
- Contrats : chaque écran rejoue le golden de sa requête (`link-v1.3`) contre `test-host` ; aucune requête construite à
  la main hors de Wire.
- Portées (§5.18) : regarder = `read` (`BrowserView`, `EmulatorView`) ; toucher et taper = `control`
  (`BrowserInput`, `EmulatorInput`, `EmulatorAction`) ; « accorder un profil `ask`, une app de computer use ou un port
  local depuis le téléphone = geste humain à preuve humaine (J11 §5.10) » → `HumanGesture.run` (J11d T9) ; « Le
  téléphone répond aux cartes d'accord ; il n'a pas de vue de computer use ».
- Aperçu d'un serveur de développement : « **par la diffusion d'un onglet, jamais par un tunnel qui expose le port du
  serveur au téléphone** ».
- Images : accusé de chaque image (deux en vol au plus, J12b) ; décodage hors du fil principal ; l'image précédente
  rendue à la mémoire.
- Textes d'interface en français ; direction Atelier, accent ambre `#e0a458` par les jetons de J11d (`tokens.json`).
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Un tunnel ou un port ouvert pour l'aperçu** : « Aperçu du serveur » sur `localhost:5173` : aucune requête
   `HostTunnelOpen`, aucune connexion du téléphone vers un port de l'hôte ; seul un onglet diffusé. → tâche 3
   (`preview_never_tunnels`).
2. **Une carte répondue sans preuve** : réponse à `computer_app` ou `browser_profile` sans biométrie, preuve rejouée,
   réponse envoyée par l'`Outbox` après la fermeture de la feuille : rien ne part sans `HumanGesture.run` ; refus du
   démon montré tel quel. → tâche 5 (`card_answer_needs_proof`).
3. **Une saisie qui part en lecture seule** : appareil appairé en `read`, simulateur sans `idb` (`read_only`) : le
   toucher ne part pas, bandeau « Lecture seule » ; jamais de file de saisies rejouée plus tard. → tâche 1
   (`read_scope_no_input`), tâche 2 (`device_read_only_banner`).
4. **Un décodage qui fuit ou bloque** : flux H.264 à 8 Mbit/s, image clé perdue, rotation de l'appareil en cours de
   flux, écran mis en veille : décodeur relancé à la configuration, images en attente jetées, `MediaCodec` libéré à la
   sortie de l'écran. → tâche 2 (`decoder_reconfig_and_release`).
5. **Une secousse involontaire** : téléphone posé dans une poche, marche : « secouer » ne part que sur l'écran de
   l'appareil, au-dessus du seuil, une fois par seconde au plus, et jamais vers un appareil physique sans contrôle. →
   tâche 2 (`shake_threshold_and_rate`).

---

### Task 1 : onglets de l'espace, image diffusée, toucher et saisie, vues « Mobile » et « Web » (l. 646)

**Files :** Create `model/browser/{BrowserTabsViewModel.kt,BrowserStreamViewModel.kt}`, `ui/browser/{TabsScreen.kt,
BrowserStreamView.kt}`, `media/{JpegFrames.kt,FrameSurface.kt}`, `app/src/test/…/contract/BrowserContractTest.kt`,
`app/src/test/…/browser/BrowserStreamViewModelTest.kt` ; Modify `.gitmodules`/`core` (→ `link-v1.3`),
`link/build.gradle.kts` (Wire régénéré), navigation de l'espace (J11g).

**Interfaces :**
- Consumes : `LinkClient.request` et `subscribe` (J11d), `BrowserTabList`, `BrowserTabCreate`, `BrowserView`
  (`quality`, champ 120), `BrowserStreamItem`, `BrowserInput`, `BrowserEmulationSet` (J12a, J12b, J12l).
- Produces :
  - `TabsScreen` : onglets de l'espace (titre, origine, favicon) ; « Nouvel onglet » (adresse) ; ouverture → vue ;
  - `BrowserStreamViewModel` : ouvre la vue à la taille de l'écran (points × densité), accuse chaque image, deux en
    vol au plus ; JPEG décodés par `BitmapFactory` sur `Dispatchers.Default` (`JpegFrames`), bitmap précédent recyclé ;
    `FrameSurface` (Compose `Canvas`) garde le rapport ;
  - toucher → `BrowserInput.mouse` (appui, glisser, relâcher) aux coordonnées de la page ; deux doigts → `wheel` ;
    clavier logiciel → `text` et `key` (Entrée, Retour arrière, flèches) ; appui long → menu contextuel de J12b ;
  - bascule « Mobile » / « Web » : `BrowserEmulationSet { preset: "mobile" }` ou retrait ;
  - portée `read` seule (appareil appairé en lecture) : vue permise, toucher désactivé, bandeau « Lecture seule ».
- [ ] **Step 0 :** J11d et J11g fusionnés dans `nyris-android` ; `git -C core fetch --tags && git -C core checkout
  link-v1.3`, régénérer Wire, `nice -n 10 ./gradlew --max-workers=3 :app:compileDebugKotlin`.
- [ ] **Step 1 : tests rouges** : `BrowserContractTest` (`browser_tab_list`, `browser_view` + trois éléments de flux,
  `browser_input` toucher et texte, `browser_emulation_set` « Mobile » : goldens rejoués) ; `acks_two_in_flight` ;
  `touch_maps_to_page` (rapport gardé, bandes ignorées) ; `read_scope_no_input`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*BrowserContractTest'
  --tests '*BrowserStreamViewModelTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : navigateur de l'espace diffusé, vues Mobile et Web ».

### Task 2 : simulateur ou émulateur diffusé, geste « secouer » (l. 667)

**Files :** Create `model/devices/DeviceStreamViewModel.kt`, `ui/devices/{DevicesScreen.kt,DeviceStreamView.kt}`,
`media/{H264Decoder.kt,ShakeDetector.kt}`, `app/src/test/…/contract/DevicesContractTest.kt`,
`app/src/test/…/devices/{DeviceStreamViewModelTest.kt,ShakeDetectorTest.kt}`, `app/src/androidTest/…/
H264DecoderTest.kt` (CI).

**Interfaces :**
- Consumes : `EmulatorDeviceList`, `EmulatorAttach`, `EmulatorView` (`quality`), `EmulatorStreamItem`,
  `EmulatorInput`, `EmulatorAction` (`EMULATOR_VERB_SHAKE`, `EMULATOR_VERB_BUTTON`), `EmulatorDetach` (J12k, J12l).
- Produces :
  - `DevicesScreen` : appareils de chaque hôte joint (nom, OS, état, loué par) ; « Ouvrir » → attache dans l'espace
    courant, `device_leased` montré tel quel ;
  - `H264Decoder` : `MediaCodec` `video/avc` en sortie sur la `Surface` de l'écran ; `csd-0` / `csd-1` depuis
    `EmulatorVideoConfig` (SPS, PPS) ; nouvelle configuration → décodeur relancé ; images jusqu'à la prochaine image
    clé jetées après une erreur ; libéré à la sortie de l'écran ou mise en arrière-plan ; MJPEG d'`idb` par
    `JpegFrames` (tâche 1) ; PNG du repli lecture seule par `BitmapFactory` ;
  - toucher → `EmulatorInput.touch` (0–1) ; glisser → `gesture` ; pincer → deux pointeurs ; barre : Accueil, Retour,
    Récents (Android), « Secouer » ;
  - `ShakeDetector` : accéléromètre, seuil 2,7 g, deux crêtes en 500 ms, une secousse par seconde au plus, actif
    seulement sur l'écran de l'appareil → `EmulatorAction { verb: EMULATOR_VERB_SHAKE }` ; refus (`emulator_unavailable`) montré ;
  - `read_only` → bandeau « Lecture seule : installez idb sur l'hôte ».
- [ ] **Step 1 : tests rouges** : `DevicesContractTest` (`emulator_device_list`, `emulator_view` + config + image clé +
  JPEG, `emulator_input` toucher et geste, `emulator_action` `EMULATOR_VERB_SHAKE` et `EMULATOR_VERB_BUTTON`) ; `shake_threshold_and_rate`
  (échantillons simulés : marche → rien ; secousse → une action ; deux secousses en 400 ms → une) ;
  `device_read_only_banner` ; `decoder_reconfig_and_release` (CI, émulateur : fixture H.264 de J12k décodée, nouvelle
  config → relance, sortie → `release()` appelé).
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*DevicesContractTest'
  --tests '*DeviceStreamViewModelTest' --tests '*ShakeDetectorTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS (unitaires ici, `H264DecoderTest` en CI).
- [ ] **Step 5 :** commit « android : simulateurs et émulateurs diffusés, secouer ».

### Task 3 : navigateur flottant au-dessus du fil pour le serveur de développement, par diffusion (l. 668)

**Files :** Create `ui/browser/FloatingBrowser.kt`, `app/src/test/…/browser/FloatingBrowserTest.kt` ; Modify l'écran du
fil (J11d/J11g, chat), `model/browser/BrowserStreamViewModel.kt`.

**Interfaces :**
- Consumes : liste des ports de l'espace (J5, lue par le lien), `BrowserTabCreate { url: "http://localhost:<port>" }`
  (créé **sur l'hôte**), vue de la tâche 1.
- Produces :
  - dans le fil, bouton « Aperçu » quand l'espace a un port servi (J5) ou qu'un message contient `localhost:<port>` ;
    choix du port ; l'onglet est ouvert sur l'hôte (ou repris s'il existe), puis montré dans une fenêtre flottante
    au-dessus du fil (déplaçable, réduite en pastille, agrandie en plein écran) ;
  - **aucun tunnel** : ni `HostTunnelOpen`, ni connexion du téléphone vers un port de l'hôte ; la fenêtre est la vue
    diffusée de la tâche 1 ;
  - fermer la fenêtre ferme la vue, pas l'onglet.
- [ ] **Step 1 : tests rouges** : `preview_never_tunnels` (faux `LinkClient` : la suite d'appels ne contient que
  `browser_tab_list`, `browser_tab_create`, `browser_view`, jamais `host_tunnel_open`) ; `preview_reuses_tab` ;
  `close_keeps_tab`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*FloatingBrowserTest'` →
  FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : aperçu du serveur de développement en navigateur flottant ».

### Task 4 : réglages Navigateur (l. 651)

**Files :** Create `ui/settings/BrowserSettings.kt`, `app/src/test/…/settings/BrowserSettingsTest.kt` ; Modify
`ui/settings/` (rubrique ajoutée à la liste de J11d), préférences locales de J11d.

**Interfaces :**
- Consumes : `BrowserView.quality`, `EmulatorView.quality` (champ 120, J12l), préférences locales (J11d).
- Produces : rubrique « Navigateur » : « Qualité de l'image » (Automatique, Économe, Haute → `auto`, `low`, `high`) ;
  « Vue par défaut » (Mobile, Web) ; « Appareils : qualité » (même choix) ; réglages gardés sur le téléphone, envoyés
  à chaque ouverture de vue ; « Automatique » laisse le démon choisir sur le débit (J12l T2).
- [ ] **Step 1 : tests rouges** : `quality_sent_with_view` ; `default_view_applied`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*BrowserSettingsTest'` →
  FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : réglages Navigateur ».

### Task 5 : cartes d'accord de J12 avec preuve humaine (J11 §5.10)

**Files :** Create `model/cards/ApprovalCardsViewModel.kt`, `ui/cards/ApprovalCardSheet.kt`,
`app/src/test/…/contract/CardsContractTest.kt`, `app/src/test/…/cards/ApprovalCardsViewModelTest.kt`.

**Interfaces :**
- Consumes : `ApprovalCardList`, `ApprovalCardsChanged`, `ApprovalCardAnswer` (J12a), `HumanGesture.run` (J11d T9),
  `card_texts.json` (golden de J12l T7), notifications de J11c (si une carte arrive téléphone en veille).
- Produces :
  - feuille de carte : titre et corps **pris de `card_texts.json`** pour chaque `kind` (`browser_profile`,
    `browser_port`, `computer_app`, `android_device`, `mcp_app_tool`), boutons selon `choices` (« Une fois »,
    « Toujours », « Refuser ») ; boutons inactifs 1 s après l'affichage (règle de J12b) ;
  - réponse → `HumanGesture.run(ApprovalCardAnswer)` : biométrie, résumé du démon montré tel quel, rien ne part sans
    preuve ; jamais mise dans l'`Outbox` (une réponse périmée ne se rejoue pas) ; refus du démon (`human_proof_invalid`,
    carte expirée) montré ;
  - notification « Accord demandé : <titre> » qui ouvre la feuille.
- [ ] **Step 1 : tests rouges** : `CardsContractTest` (`approval_card_list`, `approval_card_answer` avec preuve) ;
  `card_texts_match_desktop` (chaque `kind` de `card_texts.json` rendu à l'identique) ; `card_answer_needs_proof`
  (biométrie refusée → aucune requête ; preuve rejouée → refus montré) ; `card_answer_not_queued` ;
  `buttons_armed_after_1s`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*CardsContractTest' --tests
  '*ApprovalCardsViewModelTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : cartes d'accord de J12 à preuve humaine ».

### Task 6 : bout en bout en CI (émulateur, faux hôte de J11), `features.md`

**Files :** Modify `.github/workflows/ci.yml`, `app/src/androidTest/…/J12EndToEndTest.kt` (neuf),
`THIRD_PARTY_NOTICES.md` ; dépôt principal : `docs/features.md` (branche et fusion à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `test-host` (feature du cœur, J11d).
- Produces :
  - `J12EndToEndTest` (CI, émulateur Android, `test-host` avec faux Chrome et faux `adb` de J12) : onglets → vue →
    toucher → « Mobile » → appareil → image → secouer (simulé) → aperçu flottant → carte répondue avec une biométrie
    de test ;
  - notices : Orca et T3Code (formes reprises, aucun code) ;
  - `features.md` du dépôt principal : table ci-dessous.
- [ ] **Step 1 :** test rouge (`J12EndToEndTest`, CI).
- [ ] **Step 2 :** notices ; `features.md` du dépôt principal (si J12n n'est pas encore fusionné, lignes en `[~]`
  « Android (J12m) ; iOS : J12n » ; le second fusionné les coche).
- [ ] **Step 3 :** tests JVM complets une fois : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` ; CI
  verte (émulateur).
- [ ] **Step 4 :** commit « J12m : bout en bout, features.md ».

## `docs/features.md` : lignes de J12m (dépôt principal)

| Ligne | Après J12m (et J12n) | Tâche |
|---|---|---|
| 646 session de navigateur sur le téléphone | `[x]` « onglets diffusés, toucher, saisie, vues Mobile et Web (J12m, J12n) » | 1 |
| 667 simulateur et émulateur sur le téléphone, secouer | `[x]` « flux H.264 et MJPEG, gestes, secouer (iOS : menu du Simulateur si aucun verbe public, J12k) (J12m, J12n) » | 2 |
| 668 aperçu du serveur de développement | `[x]` « navigateur flottant au-dessus du fil, par diffusion d'un onglet, jamais par tunnel (J12m, J12n) » | 3 |
| 651 réglages du téléphone | `[~]` « rubrique Navigateur : qualité, vue par défaut (J12m, J12n) ; autres rubriques : J11 » | 4 |
| 612 navigateur distant diffusé | `[x]` « bureau (J12l) et téléphone (J12m, J12n) » | 1 |
| 526 appareils sur des hôtes | `[x]` « baux, hôtes, flux vers le bureau et le téléphone (J12k, J12l, J12m, J12n) » | 2 |

## Self-review

- **Couverture** : §5.18 « Téléphone » : session diffusée et vues (1), appareil et secousse (2), aperçu flottant sans
  tunnel (3), réglages (4), cartes à preuve humaine (5) ; §7 J12m : six tâches, une pour une ; blocage J11 en tête et au
  Step 0 de la tâche 1.
- **Types** : aucun message neuf ; `quality` (champ 120 de J12l) ; goldens de `link-v1.3`.
- **Numéros** : aucun ; la queue libre de J12a (514, 248, 102) n'est pas touchée.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : écrans décrits par leurs requêtes et leurs règles, pas au pixel.
