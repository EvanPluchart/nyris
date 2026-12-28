# J12o — iOS : navigateur et appareils sur le téléphone (`nyris-ios`) : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Attend que J11 soit construit** (R53), **que J11l soit fusionné dans `nyris-ios`** et **que J12m ait posé son
> étiquette** dans le dépôt principal. Ce plan vit dans le dépôt **`nyris-ios`** (créé par J11l T1), **qui n'existe pas
> encore** à la date de ce plan : ses fichiers sont décrits d'après le plan J11l du 2026-12-24
> (`2026-12-24-j11e-ios-piloter.md`) et l'ancien plan `2026-12-24-j12n-ios-telephone.md` (ancien J12n → J12o). La tâche 1
> vérifie tout cela au Step 0 et s'arrête sinon.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12o** (ce plan,
**6 tâches**, dépôt `nyris-ios`) part de **l'étiquette posée par J12m T7** (`link-v1.3` si J11 s'est arrêté à
`link-v1.2`, sinon la suivante ; nom relevé au Step 0), **en parallèle de J12n** (dépôt `nyris-android`) : un agent par
dépôt (R56 : « un plan par dépôt mobile comme J11k2 et J11l »). Les six tâches sont celles de J12n, écrites ici pour
SwiftUI ; ce plan se lit seul. Il **ne touche pas au protocole du démon** (§7) : il lit `proto/` et les goldens à
l'étiquette par le sous-module `core/` de J11l ; un manque découvert se corrige par un amendement au plan du dépôt
principal qui possède le message, avant une étiquette suivante.

À la date de ce plan (2026-12-28), aucun plan J11 ni J12 n'est fusionné ; les plans J11 du 2026-12-24 sont en
réécriture ; les plans J12a, J12b, J12l et J12m du 2026-12-28 sont écrits et ce plan reprend les noms de leurs
messages. **La tâche 1 relève les noms réels**
(types et fichiers de J11l et J11n, messages de J12 à l'étiquette) et corrige ce plan avant tout le reste.

**Lettres des plans J11 (réconciliation du 2026-12-28).** Ce plan a été écrit sur les lettres des plans J11 du
2026-12-24 ; elles sont remplacées ici par celles du 2026-12-28 : Android piloter **J11k2** (ancien J11d), iOS piloter
**J11l** (ancien J11e), atelier Android **J11m** (ancien J11g), atelier iOS **J11n** (ancien J11h), cœur mobile et faux
hôte `test-host` **J11k1** (ancien J11a1). Les numéros de tâche cités (« T1 », « T11 », …) sont ceux de l'ancien plan :
la tâche 1 les relève dans le plan du 2026-12-28 avant tout le reste.

**Goal :** depuis un iPhone, le propriétaire regarde et touche les onglets du navigateur d'un espace (vues « Mobile »
et « Web »), un simulateur ou un émulateur diffusé avec le geste « secouer », l'aperçu d'un serveur de développement
dans un navigateur flottant au-dessus du fil **par la diffusion d'un onglet, jamais par un tunnel** (R52), règle
l'image dans une rubrique « Navigateur » des Réglages, et répond aux cartes d'accord de J12 avec la preuve humaine de
J11 (Face ID ou Touch ID) (spec §5.22, « Téléphone » ; §7, « Livré par plan »).

**Architecture** (dépôt `nyris-ios`, conventions de J11l : `Nyris/UI/` vues, `Nyris/Model/` modèles Observation,
`Nyris/Store/` données locales, `Nyris/Theme/` jetons ; paquet `NyrisLink/` pour le cœur et le protobuf) :
- **Modèles** (`@Observable`) : `Nyris/Model/Browser/{BrowserTabsModel.swift,BrowserStreamModel.swift}`,
  `Nyris/Model/Devices/DeviceStreamModel.swift`, `Nyris/Model/Cards/ConsentCardsModel.swift`.
- **Vues** (SwiftUI) : `Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift,FloatingBrowser.swift}`,
  `Nyris/UI/Devices/{DevicesView.swift,DeviceStreamView.swift}`, `Nyris/UI/Cards/ConsentCardSheet.swift`,
  `Nyris/UI/Settings/BrowserSettingsView.swift` (rubrique ajoutée aux Réglages de J11l T11).
- **Média** : `Nyris/Media/{JpegFrames.swift,FrameView.swift,H264Layer.swift,ShakeRelay.swift}`.
- **Données locales** : `Nyris/Store/BrowserPrefs.swift`.
- **Tests** : `NyrisTests/{BrowserStreamModelTests.swift,DeviceStreamModelTests.swift,ShakeRelayTests.swift,
  FloatingBrowserTests.swift,BrowserSettingsTests.swift,ConsentCardsModelTests.swift,H264LayerTests.swift}` ; contrats
  dans `NyrisLink/Tests/NyrisLinkTests/{BrowserContractTests.swift,DevicesContractTests.swift,CardsContractTests.swift}`
  (forme de `ContractTests.swift` de J11l, faux hôte `test-host`) ; `NyrisUITests/J12EndToEndUITests.swift`.
- **Cœur** : sous-module `core/` passé à l'étiquette de J12m ; messages régénérés par `scripts/gen-proto.sh`
  (`protoc-gen-swift`) dans `NyrisLink/Sources/Proto/` ; XCFramework par `scripts/build-core.sh` (J11l T1) ; projet
  Xcode généré par XcodeGen (`project.yml`), jamais committé.

**Tech Stack :** Swift, SwiftUI, Observation, iOS 17 et plus ; swift-protobuf (Apache-2.0, J11l) ;
`AVSampleBufferDisplayLayer` et `CMVideoFormatDescriptionCreateFromH264ParameterSets` (AVFoundation, CoreMedia :
décodage matériel H.264, plateforme) ; `UIImage(data:)` (JPEG, PNG) ; secousse par `motionEnded(_:with:)` d'UIKit
(plateforme, aucun accord) ; LocalAuthentication par `HumanGesture` (J11l) ; **aucune bibliothèque neuve** ; versions
celles de J11l.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées :
§1 ; §2 objectif 12 ; §3 (dépendances : « tout J12 démarre après la fusion de J11 » ; secrets ; licences ; Atelier) ; §5.5
(image diffusée, saisie, accusés, deux images en vol) ; §5.20 (gestes en coordonnées, boutons, R47 : pas de rotation
iOS, R49) ; **§5.22 « Téléphone »** (l. 646, 667, 668, 651 ; R52 ; portées) ; §5.24 (« carte de J12 depuis le
téléphone | preuve humaine (J11 §5.10) ») ; §5.28 R40 ; §5.30 ; §7 ; §8. Rulings : **R52**, **R53**, R13, R40, R47,
R49, R54, R55, R56. Plans amont : `2026-12-24-j11e-ios-piloter.md` (`LinkClient`, `Links`, `HumanGesture`,
`HumanGestureSheet`, `Outbox`, `ContractTests`, `test-host`, `Nyris/Theme/Tokens.swift` généré de `tokens.json`,
Réglages, notifications par l'app ntfy), `2026-12-24-j11h-ios-atelier.md` (conventions du dépôt, si fusionné),
`2026-12-28-j12m-distant.md` (portées, goldens, étiquette, « secouer », qualité par la taille de vue),
`2026-12-28-j12a-moteur-profils.md` (`BrowserTab`, `BrowserTabAgent`, `StreamChunk`, `BrowserFrame`, `ConsentCard`,
`ConsentChoice`, `ConsentAnswer`, `ConsentRequested`, `may_answer`), `2026-12-28-j12b-onglet-navigateur.md`
(`BrowserView`, `BrowserViewOpened`, `BrowserViewClose`, `BrowserInput`, `BrowserMouse`, `BrowserWheel`, `BrowserKey`,
`BrowserIme`, `BrowserText`, `BrowserPage`, `BrowserEmulate`, `BrowserPageEvent`, `BrowserDialog`,
`BrowserSelectOpen`), `2026-12-28-j12l-emulateurs.md` (`EmulatorList`, `EmulatorDevices`, `EmulatorAct` et ses
verbes, `EmulatorView`, `EmulatorViewOpened`, `EmulatorFrame`, `EmulatorVideoConfig`, `EmulatorResult`,
`EmulatorChanged`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
`mobile/src/browser/` (`MobileBrowserPane.tsx`, `MobileBrowserTabBody.tsx`, `screencast/`, `page-interaction/`,
`tab-navigation/`) et `mobile/app/settings.tsx` (rubrique Navigateur) — lus pour la forme, **aucun code React repris
dans du Swift**. T3Code (MIT) **n'est pas cloné** : `apps/mobile/src/features/devices` et `TunnelWebView.tsx` sont
conçus d'après `docs/features.md`, et **le tunnel n'est pas repris** (R52). Notices dans `NOTICE.md` du dépôt
(tâche 6). Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés) :
1. **Qualité de l'image sans champ neuf** : la rubrique « Navigateur » règle la qualité par la taille demandée
   (`BrowserView.width`, `height`, `scale` ; `EmulatorView.width`, `height`) ; la qualité JPEG reste choisie par le
   démon (J12m) ; aucun champ de protocole (§7).
2. **« Secouer »** : variante `EmulatorAct.shake` (34) de J12l, joignable par le lien (J12m T1) ; sur un simulateur
   iOS, le démon répond
   `emulator_unavailable` (« Secouer : menu Appareil du Simulateur », même raison que R47) et l'app le montre ; vers un
   émulateur Android, la secousse part.
3. **Textes des cartes** : rendus depuis `requester`, `subject`, `detail` de `ConsentCard` (démon, en français) ; seuls
   les libellés des boutons sont fixes, par `ConsentChoice`.
4. **Décodage H.264** par `AVSampleBufferDisplayLayer` (décodeur matériel et affichage en une couche) plutôt qu'une
   `VTDecompressionSession` tenue à la main : même décodeur, moins de code (déjà retenu par l'ancien plan iOS).
5. **Valeurs du plan, que la spec ne fixe pas** : une secousse par seconde au plus ; « Économe » = `scale` 1 et bord
   ≤ 960 px ; « Haute » = échelle de l'écran ; « Automatique » = échelle de l'écran bornée à 2.

## Numéros de J12o

Ligne de J12o dans la table fixe du §7 de la spec, **recopiée telle quelle** :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12o | iOS : navigateur et appareils sur le téléphone (`nyris-ios`) | 6 | J12m, **J11l** | — |

La table des numéros de tout J12 n'a **pas de colonne J12o** : « J12n et J12o ne touchent pas au protocole du démon. »
Ce plan ne prend **aucun** numéro. Règles de la table (spec §7, recopiées) : « une case vide n'ajoute rien ; un plan qui
manque de place s'arrête et le signale, sans déborder ». Un besoin de numéro découvert ici arrête la tâche et passe par
un amendement du plan propriétaire du message (J12a, J12b, J12l ou J12m), dans son bloc.

**Requêtes et messages consommés** (à l'étiquette de J12m ; portées de J12m T1) : `Request` 323 `browser_tab_list`
(`read`), 324 `browser_tab_open` (`control`), 330 `browser_view` (`read`) → `Response` 160 `browser_view_opened {
stream_id, state }`, trames `BrowserFrame` découpées en `StreamChunk` dans `StreamData.data`, 331 `browser_view_close`, 332 `browser_input` (`control`,
genre humain), 333 `browser_page` (`emulate`, `dialog_answer`, `select_choose`, `context_action`), 351 `emulator_list`
(`read`), 352 `emulator_act` (`attach`, `detach`, `tap`, `gesture`, `button`, `shake`), 353 `emulator_view` (`read`) →
`Response` 169 `emulator_result`, trames `EmulatorFrame`, 328 `consent_list` (`read`), 329 `consent_answer` (geste
humain à preuve) ; `Event` 55 `browser_changed`, 56 `consent_requested`, 57 `browser_page_event`, 60
`emulator_changed` ; `PortsList` (78) → `Ports` (41) de J5e pour l'aperçu. Aucune autre requête.

## Lignes de docs/features.md

Lignes du **dépôt principal**, partagées avec J12n ; la tâche 6 les écrit dans une branche et une fusion à part du
dépôt principal. Une ligne partagée reste `[~]` « iOS (J12o) ; Android : J12n » tant que J12n n'est pas fusionné ;
**le second fusionné de J12n et J12o** la passe à `[x]`.

| Ligne | Ce qui la sert (J12o) | Tâche qui la coche |
|---|---|---|
| 646 session de navigateur sur le téléphone (vues Web et Mobile) | tâche 1 | J12o T6 : `[~]` « iOS (J12o) ; Android : J12n » si J12n n'est pas fusionné, sinon `[x]` « onglets diffusés, toucher, saisie, vues Mobile et Web (J12n, J12o) » |
| 667 simulateur et émulateur diffusés sur le téléphone, secouer | tâche 2 | J12o T6 : même règle ; `[x]` « flux H.264 et MJPEG, gestes, secouer (simulateur iOS : menu du Simulateur) (J12n, J12o) » |
| 668 aperçu d'un serveur de développement en navigateur flottant | tâche 3 | J12o T6 : même règle ; `[x]` « navigateur flottant au-dessus du fil, par diffusion d'un onglet, jamais par tunnel (R52) (J12n, J12o) » |
| 651 réglages du téléphone (part Navigateur) | tâche 4 ; autres rubriques : J11 | J12o T6 complète la note (« rubrique Navigateur : qualité, vue par défaut (J12n, J12o) ») ; `[x]` si J11 a livré le reste et que J12n est fusionné |
| 612 navigateur distant diffusé, téléphone compris | tâche 1 (part téléphone) ; bureau : J12m | J12o T6 : `[x]` « bureau (J12m) et téléphone (J12n, J12o) » si J12n est fusionné, sinon note « iOS (J12o) » |

J12o n'écrit **aucune ligne de report** (§8 ne lui en donne pas).

## Carte du parallélisme

Ordre : **1 → (2 ∥ 3 ∥ 4 ∥ 5 au choix de l'agent, en série) → 6.** Un seul agent pour ce dépôt (J12n a le sien). Les
tests sur simulateur se font en CI (exécuteur macOS) ; sur la machine du propriétaire, seuls `swift test` du paquet
`NyrisLink` tournent, **jamais un simulateur ni `simctl`** lancé par un implémenteur.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 | 1 | `.gitmodules`, `core`, `NyrisLink/Sources/Proto/*` (régénérés), `project.yml`, `Nyris/Model/Browser/*`, `Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift}`, `Nyris/Media/{JpegFrames.swift,FrameView.swift}`, navigation de l'espace (J11l T9), `NyrisTests/BrowserStreamModelTests.swift`, `NyrisLink/Tests/NyrisLinkTests/BrowserContractTests.swift` |
| 2 | 2 | `Nyris/Model/Devices/*`, `Nyris/UI/Devices/*`, `Nyris/Media/{H264Layer.swift,ShakeRelay.swift}`, `NyrisTests/{DeviceStreamModelTests.swift,ShakeRelayTests.swift,H264LayerTests.swift}`, `NyrisLink/Tests/NyrisLinkTests/DevicesContractTests.swift` |
| 2 | 3 | `Nyris/UI/Browser/FloatingBrowser.swift`, vue du fil (J11l T8 `Nyris/UI/Chat/ChatView.swift`), `Nyris/Model/Browser/BrowserStreamModel.swift`, `NyrisTests/FloatingBrowserTests.swift` |
| 2 | 4 | `Nyris/UI/Settings/BrowserSettingsView.swift`, liste des Réglages (J11l T11), `Nyris/Store/BrowserPrefs.swift`, `NyrisTests/BrowserSettingsTests.swift` |
| 2 | 5 | `Nyris/Model/Cards/*`, `Nyris/UI/Cards/*`, `NyrisTests/ConsentCardsModelTests.swift`, `NyrisLink/Tests/NyrisLinkTests/CardsContractTests.swift` |
| 3 | 6 | `.github/workflows/ci.yml`, `NyrisUITests/J12EndToEndUITests.swift`, `NOTICE.md` ; dépôt principal : `docs/features.md` |

- Fichier touché par deux tâches : `Nyris/Model/Browser/BrowserStreamModel.swift` (créé en 1, étendu en 3, après la
  fusion de 1).
- **Plan parallèle** : J12n (dépôt `nyris-android`) ; aucun fichier commun, sauf `docs/features.md` du dépôt principal
  (règle du « second fusionné » ; le second garde les notes des deux).

**Fichiers que J12o crée** (dépôt `nyris-ios`) : `Nyris/Model/Browser/{BrowserTabsModel.swift,BrowserStreamModel.swift}`,
`Nyris/Model/Devices/DeviceStreamModel.swift`, `Nyris/Model/Cards/ConsentCardsModel.swift`,
`Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift,FloatingBrowser.swift}`, `Nyris/UI/Devices/{DevicesView.swift,
DeviceStreamView.swift}`, `Nyris/UI/Cards/ConsentCardSheet.swift`, `Nyris/UI/Settings/BrowserSettingsView.swift`,
`Nyris/Media/{JpegFrames.swift,FrameView.swift,H264Layer.swift,ShakeRelay.swift}`, `Nyris/Store/BrowserPrefs.swift` ;
tests : `NyrisTests/{BrowserStreamModelTests.swift,DeviceStreamModelTests.swift,ShakeRelayTests.swift,
FloatingBrowserTests.swift,BrowserSettingsTests.swift,ConsentCardsModelTests.swift,H264LayerTests.swift}`,
`NyrisLink/Tests/NyrisLinkTests/{BrowserContractTests.swift,DevicesContractTests.swift,CardsContractTests.swift}`,
`NyrisUITests/J12EndToEndUITests.swift`.

## Global Constraints

Celles de J11l valent sans changement ; s'y ajoutent, mot pour mot entre guillemets, celles de la spec qui touchent ce
plan.

**Protocole et portées**
- « J12n et J12o ne touchent pas au protocole du démon » (§7) ; aucune requête construite à la main hors de
  swift-protobuf ; chaque vue rejoue en contrat le golden de sa requête (étiquette de J12m) contre `test-host`.
- « Portées de J11 : regarder = `read`, toucher et taper = `control` ; répondre à une carte d'accord depuis le
  téléphone = geste humain à preuve humaine (J11 §5.10). »
- « carte de J12 depuis le téléphone | preuve humaine (J11 §5.10) » (§5.24) ; R13 : « une carte d'accord ne prend
  jamais le focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage, et « Toujours » demande un clic (jamais
  Entrée) » : sur l'iPhone, « Toujours » demande un appui et Face ID ou Touch ID, jamais la touche Retour d'un clavier.
- R52 : « **l'aperçu du téléphone passe par la diffusion d'un onglet, jamais par un tunnel qui expose le port du
  serveur** — rien n'écoute de plus sur la machine (J11) ».
- R53 : « **J12m, J12n et J12o attendent que J11 soit construit** ».
- Le téléphone répond aux cartes ; il n'a **aucune vue de computer use** (§5.22, J12m écart 3).

**Images et saisie**
- Images : morceaux `StreamChunk` recollés par `item` (J12a) ; aucun accusé du client : le démon garde deux images en
  vol par connexion et saute les autres (`BrowserFrame.dropped`, J12a T11) ; décodage hors du fil principal (`Task.detached` pour le
  JPEG, la couche pour le H.264) ; image précédente lâchée ; couche vidée (`flushAndRemoveImage`) à la sortie de la vue
  ou au passage en arrière-plan.
- Saisie : jamais gardée pour un envoi plus tard ; un toucher pendant une coupure est perdu.

**Secrets** (§3) : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal […] ou
le dépôt ; les tests utilisent des valeurs factices nommées `factice-…` » ; aucun texte saisi journalisé (`os_log`,
`Logger`) ; aucune image diffusée écrite sur le disque.

**Atelier** (R40) : graphite `#0e0f11`, barre latérale `#121316`, « accent ambre `#e0a458` réservé au focus, au
non-lu, à un setup en cours et à la ligne de dépôt », par `Nyris/Theme/Tokens.swift` (J11l) ; cartes d'accord neutres,
« l'ambre n'y marque que le focus » ; le badge de l'agent prend la couleur de l'agent (ton de `BrowserTabAgent.tone`)
et dit son nom (§5.30) ; textes d'interface en français. `zoom::scaled` est la règle de l'app de bureau : ici, les
tailles viennent des jetons et suivent Dynamic Type (texte agrandi sans troncature des actions, J11l).

**Dépendances et licences** : aucune bibliothèque neuve ; licences de J11l (Apache-2.0, MIT, BSD, OFL ; GPL, LGPL
seule, AGPL interdites) ; formes d'Orca et de T3Code créditées dans `NOTICE.md`.

**Machine et tests**
- Commande des Steps 2 et 4 quand une tâche n'en écrit pas : en CI, `nice -n 10 xcodebuild test -jobs 3 -scheme Nyris
  -destination 'platform=iOS Simulator,name=<iPhone de la CI>' -only-testing:NyrisTests/<classe de la tâche>` (FAIL
  puis PASS) ; en local, `cd NyrisLink && nice -n 10 swift test --filter <classe de contrat>` seulement.
- Un seul simulateur à la fois, **en CI** ; aucun simulateur, `simctl`, `idb` ni appareil lancé par un implémenteur
  sur la machine du propriétaire ; au plus deux agents lourds pour tout le chantier (J12n et J12o en ont un chacun).
- **Pas d'attente fixe** dans les tests : horloge injectée (`Clock` de Swift, `ContinuousClock` remplacée par une
  horloge de test) pour 1 s et 30 s ; UI tests : `waitForExistence(timeout:)`.
- **Aucune commande réseau** : faux hôte `test-host` du cœur (J11k1).
- **Portes** : `swift test` du paquet `NyrisLink`, `xcodebuild test` en CI, `swiftformat --lint` ou l'outil de format de
  J11l s'il est posé, CI verte. Dans le dépôt principal (tâche 6, `features.md` seul) : aucune construction.
- Commits : messages en français, fin selon les lignes d'attribution du dispatch ; `git add <fichiers nommés>`, jamais
  `git add -A` ; projet Xcode jamais committé ; actions GitHub épinglées par SHA. Aucun code GPL lu.

## Review Focus

1. **Un tunnel ou un port ouvert pour l'aperçu** : « Aperçu » sur `localhost:5173` vu dans un message, port servi,
   URL collée : aucune requête d'ouverture de tunnel de J11, aucune connexion de l'iPhone vers un port de l'hôte ; seul
   un onglet ouvert **sur l'hôte** et diffusé. → tâche 3 (`testPreviewNeverTunnels`).
2. **Une carte répondue sans preuve** : réponse sans Face ID, preuve rejouée, réponse gardée après la fermeture de la
   feuille, appui avant 1 s : rien ne part sans `HumanGesture` ; refus du démon montré tel quel. → tâche 5
   (`testCardAnswerNeedsProof`, `testCardAnswerNotQueued`, `testButtonsArmedAfter1s`).
3. **Une saisie qui part en lecture seule ou plus tard** : iPhone appairé en `read`, simulateur sans `idb`, coupure du
   lien pendant un glisser : le toucher ne part pas, bandeau « Lecture seule » ; jamais de file rejouée. → tâche 1
   (`testReadScopeNoInput`, `testInputNeverQueued`), tâche 2 (`testDeviceReadOnlyBanner`).
4. **Un décodage qui fuit ou se fige** : flux H.264 à 8 Mbit/s, image clé perdue, nouvelle configuration (rotation
   Android), app en arrière-plan : couche vidée (`flush`) et reconfigurée, images jusqu'à l'image clé jetées, `status
   == .failed` → relance à la prochaine image clé, `flushAndRemoveImage` à la sortie. → tâche 2
   (`testDecoderReconfigAndRelease`).
5. **Une secousse volée** : « secouer » ne part que depuis la vue de l'appareil au premier plan, une fois par seconde au
   plus ; ailleurs dans l'app, la secousse garde son sens système (« Annuler la saisie »). → tâche 2
   (`testShakeOnlyOnDeviceViewAndRate`).

---

### Task 1 : onglets de l'espace, image diffusée, toucher et saisie, vues « Mobile » et « Web » (l. 646)

**Files :** Create `Nyris/Model/Browser/{BrowserTabsModel.swift,BrowserStreamModel.swift}`,
`Nyris/UI/Browser/{TabsView.swift,BrowserStreamView.swift}`, `Nyris/Media/{JpegFrames.swift,FrameView.swift}`,
`NyrisLink/Tests/NyrisLinkTests/BrowserContractTests.swift`, `NyrisTests/BrowserStreamModelTests.swift` ; Modify
`.gitmodules` et `core` (→ étiquette de J12m), `NyrisLink/Sources/Proto/*` (régénérés), `project.yml`, la navigation
de l'espace (J11l T9 : `Nyris/UI/Workspace/TabsSheet.swift`, entrée « Navigateur »).

**Interfaces :**
- Consumes : `LinkClient` (requêtes et flux, J11l T1), `Links` (J11l T4) ; `BrowserTabList`, `BrowserTabs`,
  `BrowserTab` (`agent` : `BrowserTabAgent { agent_session_id, label, tone }`), `BrowserTabOpen` (J12a) ; `BrowserView`,
  `BrowserViewOpened { stream_id, state }`, `BrowserViewClose { stream_id }`, `BrowserInput { tab_id, stream_id, oneof
  ev { mouse, wheel, key, ime, text } }` (`BrowserMouse { kind: MOUSE_DOWN|MOUSE_UP|MOUSE_MOVE, x, y, button,
  click_count, modifiers }`), `BrowserPage { emulate: BrowserEmulate, dialog_answer, select_choose, context_action }`,
  `BrowserPageEvent { dialog, select_open, page_state }` (J12b T1) ; `StreamChunk`, `BrowserFrame` (J12a) ; `BrowserChanged { tabs, tab, agent_activity }` (J12a, J12c).
- Produces :
  - `BrowserTabsModel` : `func load(workspaceId: String) async` (`browser_tab_list`), mis à jour par `BrowserChanged` ;
    `func open(url: String) async` (`browser_tab_open { show: false }`) ; `TabsView` : onglets de l'espace (titre,
    origine, état « Plantée », badge de l'agent qui pilote, nom compris) ; « Nouvel onglet » ; ouverture → vue ;
  - `BrowserStreamModel` : `func attach(tabId: String, size: CGSize, scale: CGFloat) async` (`browser_view` à la taille
    de l'écran en points × échelle de la rubrique Navigateur, tâche 4) ; trames recollées (`StreamChunk`) et
    décodées, images sautées par le démon tolérées ;
    `func detach() async` ; `JpegFrames.decode(_:) -> UIImage` hors du fil principal (`UIImage(data:)` puis
    `preparingForDisplay()`) ; image précédente lâchée ; `FrameView` garde le rapport de `css_width/css_height` ;
  - saisie : toucher → `BrowserInput.mouse` (appui, glisser, relâcher) aux coordonnées CSS de la page (bandes
    ignorées) ; deux doigts → `wheel` ; clavier (`UIKeyInput` dans un `UIViewRepresentable`) → `text` et `key` (Retour,
    Effacer, flèches d'un clavier matériel) ; texte marqué (IME) → `ime` ; appui long → menu contextuel
    (`context_action`) ; dialogues et `<select>` de la page → feuilles natives, réponse par `dialog_answer`,
    `select_choose` ;
  - bascule « Mobile » / « Web » : `BrowserPage.emulate` (préréglage téléphone de J12b) ou retrait ; vue par défaut de
    `BrowserPrefs` (tâche 4) ;
  - portée `read` seule : vue permise, toucher désactivé, bandeau « Lecture seule » ;
  - curseur de l'agent : point à la couleur du ton de l'agent avec son nom (R40, jamais l'ambre).
- [ ] **Step 0 :** J11 fusionné dans le dépôt principal ; J11l fusionné dans `nyris-ios` ; étiquette de J12m présente
  (`git -C core fetch --tags && git -C core tag -l 'link-v*'`) ; sinon arrêt (R53). `git -C core checkout
  <étiquette>`, `nice -n 10 scripts/gen-proto.sh`, `nice -n 10 scripts/build-core.sh`, `xcodegen generate` ; relever
  les noms réels (`LinkClient`, `Links`, `HumanGesture`, `Outbox`, `ContractTests`, vue du fil, Réglages ; messages de
  J12b et J12l à l'étiquette) et corriger ce plan.
- [ ] **Step 1 : tests rouges** : `BrowserContractTests` (`browser_tab_list`, `browser_tab_open`, `browser_view` et trois
  trames, `browser_input` toucher et texte, `browser_page` `emulate` « Mobile » : goldens rejoués contre `test-host`) ;
  `testChunksReassembled` ; `testDroppedFramesTolerated` ; `testTouchMapsToPage` ; `testReadScopeNoInput` ; `testInputNeverQueued` ;
  `testAgentBadgeNamesAgent`.
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter BrowserContractTests` → FAIL ; en CI, `xcodebuild
  test … -only-testing:NyrisTests/BrowserStreamModelTests` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « ios : navigateur de l'espace diffusé, vues Mobile et Web ».

### Task 2 : simulateur ou émulateur diffusé, geste « secouer » (l. 667)

**Files :** Create `Nyris/Model/Devices/DeviceStreamModel.swift`, `Nyris/UI/Devices/{DevicesView.swift,
DeviceStreamView.swift}`, `Nyris/Media/{H264Layer.swift,ShakeRelay.swift}`, `NyrisLink/Tests/NyrisLinkTests/
DevicesContractTests.swift`, `NyrisTests/{DeviceStreamModelTests.swift,ShakeRelayTests.swift,H264LayerTests.swift}`.

**Interfaces :**
- Consumes (J12l T1) : `EmulatorList` → `EmulatorDevices`, `EmulatorAct { device_key, workspace_id, oneof verb { attach,
  detach, tap: EmulatorTap { x, y }, gesture: EmulatorGesture { points }, button: EmulatorButton { name }, shake } }`,
  `EmulatorView { device_key, width, height, close, stream_id, accept_h264 }` → `EmulatorResult { view:
  EmulatorViewOpened { stream_id, video, width, height, read_only } }`, trames `EmulatorFrame { config:
  EmulatorVideoConfig { sps, pps, width, height }, h264, jpeg, png, quarter_turns, ended }` en `StreamChunk`,
  `EmulatorChanged` ; baux, `device_leased`, `device_approval_required` (J12l, J12m T6) ; `JpegFrames` (tâche 1).
- Produces :
  - `DevicesView` : appareils de chaque hôte joint (nom, OS, état, loué par « <hôte> : <espace> ») ; « Ouvrir » →
    `emulator_act attach` dans l'espace courant ; `device_leased` montré tel quel ; carte R49 d'un appareil Android
    physique montrée par la tâche 5 ; pas de bouton de rotation pour un simulateur iOS (R47 : bandeau « Rotation : menu
    Appareil du Simulateur ») ;
  - `H264Layer` : `AVSampleBufferDisplayLayer` dans un `UIViewRepresentable` ; configuration (SPS, PPS) →
    `CMVideoFormatDescriptionCreateFromH264ParameterSets` ; chaque NAL en AVCC (longueur sur 4 octets) →
    `CMSampleBuffer` (`kCMSampleAttachmentKey_DisplayImmediately`) ; nouvelle configuration → `flush()` et nouvelle
    description ; `status == .failed` → `flush()` et attente d'une image clé ; vue quittée ou app en arrière-plan →
    `flushAndRemoveImage()` et fermeture du flux ; MJPEG et PNG par `JpegFrames` ;
  - saisie : toucher → `tap` (coordonnées de 0 à 1, §5.20) ; glisser → `gesture` ; pincer → deux pointeurs ; barre :
    Accueil, Retour, Récents (Android), « Secouer » ;
  - `ShakeRelay` : `motionEnded(.motionShake, with:)` reçu par un contrôleur hôte de `DeviceStreamView` seulement
    (premier répondeur tant que la vue est visible) → `emulator_act { shake: true }` (écart 2), une fois par seconde au
    plus ; ailleurs dans l'app, la secousse garde son sens système ; refus (`emulator_unavailable`) montré tel quel ;
  - lecture seule (simulateur sans `idb`, R9) → bandeau « Lecture seule : installez idb sur l'hôte ».
- [ ] **Step 1 : tests rouges** : `DevicesContractTests` (`emulator_list`, `emulator_view` + configuration + image clé +
  JPEG, `emulator_act` `tap`, `gesture`, `button` (`home`), `shake` : goldens rejoués) ;
  `testShakeOnlyOnDeviceViewAndRate` (deux secousses en 400 ms → une action ; vue cachée → aucune) ;
  `testDeviceReadOnlyBanner` ; `testDeviceLeasedShown` ; `testNoRotateOnIOSSimulator` ; `testDecoderReconfigAndRelease`
  (fixture H.264 de J12l : couche en `.rendering`, nouvelle configuration → `flush`, sortie → `flushAndRemoveImage`).
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter DevicesContractTests` → FAIL ; en CI, `xcodebuild test
  … -only-testing:NyrisTests/DeviceStreamModelTests -only-testing:NyrisTests/ShakeRelayTests
  -only-testing:NyrisTests/H264LayerTests` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « ios : simulateurs et émulateurs diffusés, secouer ».

### Task 3 : navigateur flottant au-dessus du fil pour le serveur de développement, par diffusion (l. 668)

**Files :** Create `Nyris/UI/Browser/FloatingBrowser.swift`, `NyrisTests/FloatingBrowserTests.swift` ; Modify la vue du
fil (J11l T8 : `Nyris/UI/Chat/ChatView.swift`), `Nyris/Model/Browser/BrowserStreamModel.swift`.

**Interfaces :**
- Consumes : `PortsList` (78) → `Ports` (41) de J5e par le lien ; `BrowserTabList`, `BrowserTabOpen { url:
  "http://localhost:<port>" }` (ouvert **sur l'hôte**) ; vue et saisie de la tâche 1.
- Produces :
  - dans le fil, bouton « Aperçu » quand l'espace a un port servi ou qu'un message contient `localhost:<port>` ou
    `127.0.0.1:<port>` ; choix du port ; onglet repris s'il existe, sinon ouvert sur l'hôte ; montré dans une fenêtre
    flottante au-dessus du fil (`overlay`, déplaçable, réduite en pastille, plein écran) ;
  - **aucun tunnel** : ni requête d'ouverture de tunnel de J11, ni connexion de l'iPhone vers un port de l'hôte (R52) ;
  - fermer la fenêtre ferme la vue, pas l'onglet.
- [ ] **Step 1 : tests rouges** : `testPreviewNeverTunnels` (faux `LinkClient` qui note chaque requête : seulement
  `ports_list`, `browser_tab_list`, `browser_tab_open`, `browser_view`, `browser_input`, `browser_view_close` ; jamais
  une requête de tunnel ; aucune connexion `URLSession` ni `NWConnection` ouverte hors du lien) ;
  `testPreviewReusesTab` ; `testCloseKeepsTab`.
- [ ] **Step 2 :** en CI, `xcodebuild test … -only-testing:NyrisTests/FloatingBrowserTests` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « ios : aperçu du serveur de développement en navigateur flottant ».

### Task 4 : réglages « Navigateur » (l. 651)

**Files :** Create `Nyris/UI/Settings/BrowserSettingsView.swift`, `Nyris/Store/BrowserPrefs.swift`,
`NyrisTests/BrowserSettingsTests.swift` ; Modify la liste des Réglages (J11l T11).

**Interfaces :**
- Consumes : préférences locales de J11l (`Nyris/Store/`) ; `BrowserStreamModel.attach`, `DeviceStreamModel`
  (tâches 1, 2).
- Produces : `struct BrowserPrefs { var quality: Quality; var defaultView: View; var deviceQuality: Quality }`
  (`Quality` : `.auto`, `.saver`, `.high` ; `View` : `.mobile`, `.web`) ; `func viewSize(screen: CGSize, scale: CGFloat,
  quality: Quality) -> (CGSize, CGFloat)` (pur, écarts 1 et 5) ; rubrique « Navigateur » : « Qualité de l'image »
  (Automatique, Économe, Haute), « Vue par défaut » (Mobile, Web), « Appareils : qualité » ; gardés sur l'iPhone,
  appliqués à chaque ouverture de vue.
- [ ] **Step 1 : tests rouges** : `testViewSizePerQuality` (écran 393 × 852 points à l'échelle 3 : trois tailles
  attendues) ; `testQualitySentWithView` ; `testDefaultViewApplied`.
- [ ] **Step 2 :** en CI, `xcodebuild test … -only-testing:NyrisTests/BrowserSettingsTests` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « ios : réglages Navigateur ».

### Task 5 : cartes d'accord de J12 avec preuve humaine (§5.24)

**Files :** Create `Nyris/Model/Cards/ConsentCardsModel.swift`, `Nyris/UI/Cards/ConsentCardSheet.swift`,
`NyrisLink/Tests/NyrisLinkTests/CardsContractTests.swift`, `NyrisTests/ConsentCardsModelTests.swift` ; Modify les liens
profonds de J11l (`Nyris/DeepLinks.swift` : ouverture d'une carte).

**Interfaces :**
- Consumes : `ConsentList`, `ConsentCards`, `ConsentCard { id, kind, requester, subject, scope_options, workspace_id,
  detail, created_at_ms, expires_at_ms, requester_tone }`, `ConsentAnswer { card_id, choice }`, `ConsentRequested {
  card, removed_id }` (J12a ; valeurs de `ConsentKind` à l'étiquette) ; `HumanGesture` et `HumanGestureSheet` (J11l
  T9) ; notifications par l'app ntfy et liens `nyris://` (J11l T11).
- Produces :
  - feuille de carte : titre `subject`, corps `requester` et `detail`, **textes du démon tels quels** (écart 3) ;
    boutons selon `scope_options` (« Une fois », « Toujours », « Refuser », « Continuer ») inactifs pendant 1 s après
    l'affichage (R13) ; carte neutre, ambre seulement sur le focus ; retirée à `removed_id` ou à `expires_at_ms` ;
  - réponse → `HumanGesture` : résumé du démon montré tel quel, Face ID ou Touch ID, requête prouvée par le cœur ; refus
    ou annulation → rien d'envoyé ; **jamais gardée pour un envoi plus tard** ; refus du démon (`human_proof_invalid`,
    carte expirée) montré ;
  - lien profond d'une notification générique (J11l : texte générique, aucun détail) qui ouvre la feuille ; aucune
    réponse possible depuis la notification.
- [ ] **Step 1 : tests rouges** : `CardsContractTests` (`consent_list`, `consent_answer` avec preuve) ;
  `testCardTextsFromDaemon` ; `testCardAnswerNeedsProof` (biométrie refusée → aucune requête ; preuve rejouée → refus
  montré) ; `testCardAnswerNotQueued` ; `testButtonsArmedAfter1s` (horloge de test : 999 ms → inactifs ; 1 000 ms →
  actifs) ; `testDeepLinkOpensSheetOnly`.
- [ ] **Step 2 :** `cd NyrisLink && nice -n 10 swift test --filter CardsContractTests` → FAIL ; en CI, `xcodebuild test
  … -only-testing:NyrisTests/ConsentCardsModelTests` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « ios : cartes d'accord de J12 à preuve humaine ».

### Task 6 : bout en bout en CI, accessibilité, notices, `features.md`

**Files :** Create `NyrisUITests/J12EndToEndUITests.swift` ; Modify `.github/workflows/ci.yml`, `NOTICE.md`, les vues
des tâches 1 à 5 (libellés VoiceOver) ; dépôt principal : `docs/features.md` (branche et fusion à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `test-host` du cœur avec le faux Chrome de J12a et le faux `adb` de J12l (exécuteur
  macOS de J11l T12).
- Produces :
  - `J12EndToEndUITests` (CI, simulateur iPhone, hôte de test) : onglets → vue → toucher → « Mobile » → appareil →
    image → secouer (événement simulé) → aperçu flottant → carte répondue avec une biométrie de test (`LAContext`
    simulé par J11l) ;
  - accessibilité (§5.30, R54) : chaque contrôle a un libellé VoiceOver ; la vue diffusée expose le titre, l'URL et le
    résumé fourni par le démon (pas l'arbre de la page) ; badge de l'agent lu par son nom ; test d'accessibilité de J11l
    étendu aux vues de J12o ;
  - `NOTICE.md` : Orca (formes de `mobile/src/browser`, `mobile/app/settings.tsx`), T3Code (formes des appareils et du
    navigateur flottant, d'après `docs/features.md`) ;
  - `docs/features.md` du dépôt principal : lignes du tableau « Lignes de docs/features.md » de ce plan, selon que J12n
    est fusionné ou non.
- [ ] **Step 1 :** test rouge (`J12EndToEndUITests`, CI).
- [ ] **Step 2 :** libellés VoiceOver, notices ; `features.md` du dépôt principal.
- [ ] **Step 3 :** `cd NyrisLink && nice -n 10 swift test` une fois ; CI verte (simulateur).
- [ ] **Step 4 :** commit « J12o : bout en bout, accessibilité, notices » (dépôt `nyris-ios`) et commit « features.md :
  J12o » (dépôt principal).

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : sur son iPhone, un onglet de l'espace en vues
Mobile et Web, saisie au clavier, aperçu du serveur de développement au-dessus du fil, un simulateur du Mac diffusé
(« Secouer » refusé avec le bandeau du Simulateur) et un émulateur Android secoué, une carte de profil `ask` répondue
avec Face ID.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Mêmes écrans et mêmes règles sur Android | J12n (parallèle, dépôt `nyris-android`) |
| Coche `[x]` des lignes 646, 667, 668, 612 (et 651 si J11 a livré le reste) | le second fusionné de J12n et J12o |
| Secousse d'un simulateur iOS par une API publique, si Apple en ouvre une | à rouvrir par une spec (aujourd'hui : refus du démon, R47) |
| Un numéro ou un champ manquant découvert ici | amendement du plan propriétaire du message (J12a, J12b, J12l, J12m), puis étiquette suivante |

## Self-review

- **Couverture de la spec** : §5.22 « Téléphone » — session diffusée, vues Mobile et Web (l. 646) → 1 ; simulateur ou
  émulateur diffusé avec « secouer » (l. 667) → 2 ; aperçu flottant (l. 668, R52) → 3 ; réglages Navigateur (l. 651)
  → 4 ; portées → 1, 2 ; carte à preuve humaine (§5.24) → 5 ; R53 → en-tête et Step 0 de la tâche 1 ; R47 → 2 ; §5.30
  → 6. Hors du plan : Android (J12n), protocole et démon (J12m et avant).
- **Types** : aucun message neuf ; consommés à l'étiquette : `BrowserTab`, `BrowserView`, `BrowserInput`,
  `BrowserPage`, `BrowserFrame`, `EmulatorAct`, `EmulatorView`, `ConsentCard`, `ConsentAnswer` ; produits côté app :
  `BrowserStreamModel` (1) repris en 3 ; `JpegFrames` (1) repris en 2 ; `BrowserPrefs`, `viewSize` (4) repris en 1, 2 ;
  `ConsentCardsModel` (5). Mêmes tâches et mêmes tests que J12n (noms Swift ici).
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : vues décrites par leurs requêtes, leurs règles et leurs tests, pas au pixel ; **six tâches**, nombre
  de la table du §7.
