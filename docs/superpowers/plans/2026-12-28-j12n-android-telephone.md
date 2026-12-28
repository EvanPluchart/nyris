# J12n — Android : navigateur et appareils sur le téléphone (`nyris-android`) : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Attend que J11 soit construit** (R53), **que J11k2 soit fusionné dans `nyris-android`** et **que J12m ait posé son
> étiquette** dans le dépôt principal. Ce plan vit dans le dépôt **`nyris-android`** (créé par J11k2 T1), **qui n'existe
> pas encore** à la date de ce plan : ses fichiers sont décrits d'après le plan J11k2 du 2026-12-24
> (`2026-12-24-j11d-android-piloter.md`) et l'ancien plan `2026-12-24-j12m-android-telephone.md` (ancien J12m → J12n).
> La tâche 1 vérifie tout cela au Step 0 et s'arrête sinon.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12n** (ce plan,
**6 tâches**, dépôt `nyris-android`) part de **l'étiquette posée par J12m T7** (`link-v1.3` si J11 s'est arrêté à
`link-v1.2`, sinon la suivante ; nom relevé au Step 0), **en parallèle de J12o** (dépôt `nyris-ios`) : un agent par
dépôt, donc un seul agent lourd ici. Ce plan **ne touche pas au protocole du démon** (§7 : « J12n et J12o ne touchent
pas au protocole du démon ») : il lit `proto/` et les goldens à l'étiquette, par le sous-module `core/` de J11k2 ; un
manque découvert se corrige par un amendement au plan du dépôt principal qui possède le message, dans son bloc, avant
une étiquette suivante.

À la date de ce plan (2026-12-28), aucun plan J11 ni J12 n'est fusionné ; les plans J11 du 2026-12-24 sont en
réécriture ; les plans J12a, J12b, J12l et J12m du 2026-12-28 sont écrits et ce plan reprend les noms de leurs
messages. **La tâche 1 relève les noms réels**
(classes et fichiers de J11k2 et J11m, messages de J12 à l'étiquette) et corrige ce plan avant tout le reste.

**Lettres des plans J11 (réconciliation du 2026-12-28).** Ce plan a été écrit sur les lettres des plans J11 du
2026-12-24 ; elles sont remplacées ici par celles du 2026-12-28 : Android piloter **J11k2** (ancien J11d), iOS piloter
**J11l** (ancien J11e), atelier Android **J11m** (ancien J11g), atelier iOS **J11n** (ancien J11h), cœur mobile et faux
hôte `test-host` **J11k1** (ancien J11a1). Les numéros de tâche cités (« T1 », « T11 », …) sont ceux de l'ancien plan :
la tâche 1 les relève dans le plan du 2026-12-28 avant tout le reste.

**Goal :** depuis un téléphone Android, le propriétaire regarde et touche les onglets du navigateur d'un espace (vues
« Mobile » et « Web »), un simulateur ou un émulateur diffusé avec le geste « secouer », l'aperçu d'un serveur de
développement dans un navigateur flottant au-dessus du fil **par la diffusion d'un onglet, jamais par un tunnel**
(R52), règle l'image dans une rubrique « Navigateur » des Réglages, et répond aux cartes d'accord de J12 avec la preuve
humaine de J11 (spec §5.22, « Téléphone » ; §7, « Livré par plan »).

**Architecture** (dépôt `nyris-android` ; chemins relatifs à `app/src/main/kotlin/dev/nyris/android/`, conventions de
J11k2 : `ui/` écrans, `model/` vues-modèles, `store/` données locales, `theme/` jetons) :
- **Modèles** : `model/browser/{BrowserTabsViewModel.kt,BrowserStreamViewModel.kt}`,
  `model/devices/DeviceStreamViewModel.kt`, `model/cards/ConsentCardsViewModel.kt`.
- **Écrans** (Jetpack Compose) : `ui/browser/{TabsScreen.kt,BrowserStreamView.kt,FloatingBrowser.kt}`,
  `ui/devices/{DevicesScreen.kt,DeviceStreamView.kt}`, `ui/cards/ConsentCardSheet.kt`,
  `ui/settings/BrowserSettings.kt` (rubrique ajoutée aux Réglages de J11k2 T11).
- **Média** : `media/{JpegFrames.kt,FrameSurface.kt,H264Decoder.kt,ShakeDetector.kt}`.
- **Données locales** : `store/BrowserPrefs.kt` (préférences de la rubrique Navigateur).
- **Tests** : JVM dans `app/src/test/kotlin/dev/nyris/android/` (`browser/`, `devices/`, `cards/`, `settings/`),
  contrats dans `app/src/test/kotlin/dev/nyris/android/contract/{BrowserContractTest.kt,DevicesContractTest.kt,
  CardsContractTest.kt}` (forme de `ContractTest.kt` de J11k2 T12, faux hôte `test-host`), tests sur émulateur dans
  `app/src/androidTest/kotlin/dev/nyris/android/` (CI seulement).
- **Cœur** : sous-module `core/` (dépôt principal) passé à l'étiquette de J12m ; messages protobuf régénérés par Wire
  dans le module `link/` (J11k2 T1).

**Tech Stack :** Kotlin, Jetpack Compose, Wire (protobuf, Apache-2.0, J11k2), `MediaCodec` (H.264, plateforme),
`BitmapFactory` (JPEG, PNG, plateforme), `SensorManager` (accéléromètre, plateforme), `androidx.biometric` (J11k2,
par `HumanGesture`) ; **aucune bibliothèque neuve** ; versions celles de `gradle/libs.versions.toml` de J11k2. Android 11
(API 30) et plus ; aucun Google Play Services.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées :
§1 ; §2 objectif 12 ; §3 (dépendances : « tout J12 démarre après la fusion de J11 » ; secrets ; licences ; Atelier) ; §5.5
(image diffusée, saisie, accusés, deux images en vol) ; §5.20 (gestes en coordonnées, boutons, appareils physiques
sous carte R49) ; **§5.22 « Téléphone »** (session de navigateur diffusée, l. 646 ; simulateur ou émulateur avec
« secouer », l. 667 ; aperçu flottant, l. 668 ; réglages Navigateur, l. 651 ; R52 ; portées) ; §5.24 (« carte de J12
depuis le téléphone | preuve humaine (J11 §5.10) ») ; §5.28 R40 ; §5.30 (accessibilité) ; §7 ; §8. Rulings : **R52**,
**R53**, R13 (cartes armées après 1 s), R40, R49, R54, R55, R56. Plans amont : `2026-12-24-j11d-android-piloter.md`
(`LinkClient`, `Links`, `HumanGesture.run`, `HumanGestureSheet`, `Outbox`, `ContractTest`, `test-host`,
`theme/Tokens.kt` généré de `tokens.json`, Réglages, notifications), `2026-12-24-j11g-android-atelier.md` (conventions
du dépôt, si fusionné), `2026-12-28-j12m-distant.md` (portées, goldens, étiquette, « secouer », qualité par la taille
de vue), `2026-12-28-j12a-moteur-profils.md` (`BrowserTab`, `BrowserTabAgent`, `StreamChunk`, `BrowserFrame`, `ConsentCard`,
`ConsentChoice`, `ConsentAnswer`, `ConsentRequested`, `may_answer`), `2026-12-28-j12b-onglet-navigateur.md`
(`BrowserView`, `BrowserViewOpened`, `BrowserViewClose`, `BrowserInput`, `BrowserMouse`, `BrowserWheel`, `BrowserKey`,
`BrowserIme`, `BrowserText`, `BrowserPage`, `BrowserEmulate`, `BrowserPageEvent`, `BrowserDialog`,
`BrowserSelectOpen`), `2026-12-28-j12l-emulateurs.md` (`EmulatorList`, `EmulatorDevices`, `EmulatorAct` et ses
verbes, `EmulatorView`, `EmulatorViewOpened`, `EmulatorFrame`, `EmulatorVideoConfig`, `EmulatorResult`,
`EmulatorChanged`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
`mobile/src/browser/` (`MobileBrowserPane.tsx`, `MobileBrowserTabBody.tsx`, `screencast/`, `page-interaction/`,
`tab-navigation/` : session diffusée, vues « Web » et « Mobile ») et `mobile/app/settings.tsx` (rubrique Navigateur) —
lus pour la forme, **aucun code React repris dans du Kotlin**. T3Code (MIT) **n'est pas cloné** :
`apps/mobile/src/features/devices` et `TunnelWebView.tsx` (l. 667, 668) sont conçus d'après `docs/features.md`, et **le
tunnel n'est pas repris** (R52). Notices dans `NOTICE.md` du dépôt (tâche 6). Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés) :
1. **Qualité de l'image sans champ neuf** : la rubrique « Navigateur » (l. 651) règle la qualité par la taille demandée
   (`BrowserView.width`, `height`, `scale` ; `EmulatorView.width`, `height`), la qualité JPEG restant choisie par le
   démon sur le débit (J12m `quality::pick`) ; J12n et J12o ne touchent pas au protocole (§7).
2. **« Secouer »** : §5.20 ne le nomme pas parmi les boutons ; J12l l'a posé en variante `EmulatorAct.shake` (34),
   rendue joignable par le lien par J12m T1 ; sur un simulateur iOS ou un appareil physique, le refus
   `emulator_unavailable` du démon est montré tel quel.
3. **Textes des cartes** : rendus depuis les champs `requester`, `subject`, `detail` de `ConsentCard` (rédigés par le
   démon en français, J12a) ; aucun texte recopié dans l'app ; seuls les libellés des boutons (« Une fois »,
   « Toujours », « Refuser », « Continuer ») sont fixes, par `ConsentChoice`.
4. **Valeurs du plan, que la spec ne fixe pas** : secousse = deux crêtes au-delà de 2,7 g en 500 ms, une secousse par
   seconde au plus ; « Économe » = `scale` 1 et bord ≤ 960 px ; « Haute » = densité de l'écran ; « Automatique » =
   densité de l'écran bornée à 2.

## Numéros de J12n

Ligne de J12n dans la table fixe du §7 de la spec, **recopiée telle quelle** :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12n | Android : navigateur et appareils sur le téléphone (`nyris-android`) | 6 | J12m, **J11k2** | — |

La table des numéros de tout J12 n'a **pas de colonne J12n** : « J12n et J12o ne touchent pas au protocole du démon. »
Ce plan ne prend **aucun** numéro (ni `Request`, ni `Response`, ni `Event`, ni variante imbriquée, ni champ). Règles de
la table (spec §7, recopiées) : « une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ». Un besoin de numéro découvert ici arrête la tâche et passe par un amendement du plan propriétaire du
message (J12a, J12b, J12l ou J12m), dans son bloc.

**Requêtes et messages consommés** (à l'étiquette de J12m ; portées de J12m T1) : `Request` 323 `browser_tab_list`
(`read`), 324 `browser_tab_open` (`control`), 330 `browser_view` (`read`) → `Response` 160 `browser_view_opened {
stream_id, state }`, trames `BrowserFrame` découpées en `StreamChunk` dans `StreamData.data`, 331 `browser_view_close` (`read`), 332 `browser_input`
(`control`, genre humain), 333 `browser_page` (opérations `emulate`, `dialog_answer`, `select_choose`,
`context_action` ; `control`, genre humain), 351 `emulator_list` (`read`), 352 `emulator_act` (`attach`, `detach`,
`tap`, `gesture`, `button`, `shake` ; portées par verbe), 353 `emulator_view` (`read`) → `Response` 169
`emulator_result`, trames `EmulatorFrame`, 328 `consent_list` (`read`), 329 `consent_answer` (geste humain à preuve) ;
`Event` 55 `browser_changed` (onglets, `agent_activity`), 56 `consent_requested`, 57 `browser_page_event` (dialogues,
`<select>`), 60 `emulator_changed` ; `PortsList` (78) → `Ports` (41) de J5e pour l'aperçu. Aucune autre requête.

## Lignes de docs/features.md

Lignes du **dépôt principal**, partagées avec J12o ; la tâche 6 les écrit dans une branche et une fusion à part du
dépôt principal. Une ligne partagée reste `[~]` « Android (J12n) ; iOS : J12o » tant que J12o n'est pas fusionné ;
**le second fusionné de J12n et J12o** la passe à `[x]` (table de J12a : « le second de J12n et J12o »).

| Ligne | Ce qui la sert (J12n) | Tâche qui la coche |
|---|---|---|
| 646 session de navigateur sur le téléphone (vues Web et Mobile) | tâche 1 | J12n T6 : `[~]` « Android (J12n) ; iOS : J12o » si J12o n'est pas fusionné, sinon `[x]` « onglets diffusés, toucher, saisie, vues Mobile et Web (J12n, J12o) » |
| 667 simulateur et émulateur diffusés sur le téléphone, secouer | tâche 2 | J12n T6 : même règle ; `[x]` « flux H.264 et MJPEG, gestes, secouer (simulateur iOS : menu du Simulateur) (J12n, J12o) » |
| 668 aperçu d'un serveur de développement en navigateur flottant | tâche 3 | J12n T6 : même règle ; `[x]` « navigateur flottant au-dessus du fil, par diffusion d'un onglet, jamais par tunnel (R52) (J12n, J12o) » |
| 651 réglages du téléphone (part Navigateur) | tâche 4 ; autres rubriques : J11 | J12n T6 complète la note (« rubrique Navigateur : qualité, vue par défaut (J12n, J12o) ») ; `[x]` si J11 a livré le reste et que J12o est fusionné |
| 612 navigateur distant diffusé, téléphone compris | tâche 1 (part téléphone) ; bureau : J12m | J12n T6 : `[x]` « bureau (J12m) et téléphone (J12n, J12o) » si J12o est fusionné, sinon note « Android (J12n) » |

J12n n'écrit **aucune ligne de report** (§8 ne lui en donne pas).

## Carte du parallélisme

Ordre : **1 → (2 ∥ 3 ∥ 4 ∥ 5 au choix de l'agent, en série) → 6.** Un seul agent pour ce dépôt (J12o a le sien). La
construction lourde se fait en CI ; sur la machine du propriétaire, seuls les tests JVM tournent (si le SDK Android est
installé), **jamais un émulateur**.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 | 1 | `.gitmodules`, `core` (sous-module), `link/build.gradle.kts` (Wire régénéré), `model/browser/*`, `ui/browser/{TabsScreen.kt,BrowserStreamView.kt}`, `media/{JpegFrames.kt,FrameSurface.kt}`, navigation de l'espace (J11k2 T9), tests `browser/`, `contract/BrowserContractTest.kt` |
| 2 | 2 | `model/devices/*`, `ui/devices/*`, `media/{H264Decoder.kt,ShakeDetector.kt}`, tests `devices/`, `contract/DevicesContractTest.kt`, `androidTest/…/H264DecoderTest.kt` |
| 2 | 3 | `ui/browser/FloatingBrowser.kt`, écran du fil (J11k2 T8 `ui/chat/ChatScreen.kt`), `model/browser/BrowserStreamViewModel.kt`, tests `browser/FloatingBrowserTest.kt` |
| 2 | 4 | `ui/settings/BrowserSettings.kt`, liste des Réglages (J11k2 T11), `store/BrowserPrefs.kt`, tests `settings/` |
| 2 | 5 | `model/cards/*`, `ui/cards/*`, notifications (J11k2 T11 `push/`), tests `cards/`, `contract/CardsContractTest.kt` |
| 3 | 6 | `.github/workflows/ci.yml`, `app/src/androidTest/…/J12EndToEndTest.kt`, `NOTICE.md` ; dépôt principal : `docs/features.md` |

- Fichier touché par deux tâches : `model/browser/BrowserStreamViewModel.kt` (tâche 1 le crée, tâche 3 y ajoute
  l'ouverture d'une vue flottante) ; la tâche 3 part de la tâche 1 fusionnée.
- **Plan parallèle** : J12o (dépôt `nyris-ios`) ; aucun fichier commun, sauf `docs/features.md` du dépôt principal
  (règle du « second fusionné » ci-dessus ; le second garde les notes des deux).

**Fichiers que J12n crée** (dépôt `nyris-android`) : `app/src/main/kotlin/dev/nyris/android/{model/browser/
BrowserTabsViewModel.kt,model/browser/BrowserStreamViewModel.kt,model/devices/DeviceStreamViewModel.kt,model/cards/
ConsentCardsViewModel.kt,ui/browser/TabsScreen.kt,ui/browser/BrowserStreamView.kt,ui/browser/FloatingBrowser.kt,
ui/devices/DevicesScreen.kt,ui/devices/DeviceStreamView.kt,ui/cards/ConsentCardSheet.kt,ui/settings/
BrowserSettings.kt,media/JpegFrames.kt,media/FrameSurface.kt,media/H264Decoder.kt,media/ShakeDetector.kt,store/
BrowserPrefs.kt}` ; tests `app/src/test/kotlin/dev/nyris/android/{browser/BrowserStreamViewModelTest.kt,browser/
FloatingBrowserTest.kt,devices/DeviceStreamViewModelTest.kt,devices/ShakeDetectorTest.kt,settings/
BrowserSettingsTest.kt,cards/ConsentCardsViewModelTest.kt,contract/BrowserContractTest.kt,contract/
DevicesContractTest.kt,contract/CardsContractTest.kt}`, `app/src/androidTest/kotlin/dev/nyris/android/
{H264DecoderTest.kt,J12EndToEndTest.kt}`.

## Global Constraints

Celles de J11k2 valent sans changement ; s'y ajoutent, mot pour mot entre guillemets, celles de la spec qui touchent ce
plan.

**Protocole et portées**
- « J12n et J12o ne touchent pas au protocole du démon » (§7) ; aucune requête construite à la main hors de Wire ;
  chaque écran rejoue en contrat le golden de sa requête (étiquette de J12m) contre le faux hôte `test-host`.
- « Portées de J11 : regarder = `read`, toucher et taper = `control` ; répondre à une carte d'accord depuis le
  téléphone = geste humain à preuve humaine (J11 §5.10). » Un téléphone appairé en `read` voit, ne touche pas.
- « carte de J12 depuis le téléphone | preuve humaine (J11 §5.10) » (§5.24) ; « une carte d'accord ne prend jamais le
  focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage, et « Toujours » demande un clic (jamais Entrée) »
  (R13) : sur le téléphone, « Toujours » demande un appui et la biométrie, jamais la touche Entrée d'un clavier.
- R52 : « **l'aperçu du téléphone passe par la diffusion d'un onglet, jamais par un tunnel qui expose le port du
  serveur** — rien n'écoute de plus sur la machine (J11) ».
- R53 : « **J12m, J12n et J12o attendent que J11 soit construit** ».
- « Le téléphone répond aux cartes d'accord » ; il n'a **aucune vue de computer use** (§5.22, J12m écart 3).

**Images et saisie**
- Images : morceaux `StreamChunk` recollés par `item` (J12a) ; aucun accusé du client : le démon garde deux images en
  vol par connexion et saute les autres (`BrowserFrame.dropped`, J12a T11) ; décodage hors du fil principal
  (`Dispatchers.Default`) ; l'image précédente rendue à la mémoire (`Bitmap.recycle`) ; `MediaCodec` libéré à la sortie
  de l'écran ou au passage en arrière-plan (liens fermés 30 s après, J11k2).
- Saisie : jamais mise en file hors ligne (J11k2 : « aucune saisie de terminal en file » vaut ici pour toute entrée de
  navigateur ou d'appareil) ; un toucher pendant une coupure est perdu, pas rejoué.

**Secrets** (§3) : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal […] ou
le dépôt ; les tests utilisent des valeurs factices nommées `factice-…` » ; aucun texte saisi dans un champ d'une page
n'est journalisé (`Log`) ni gardé hors de la requête qui le porte ; aucune image diffusée écrite sur le disque.

**Atelier** (R40) : graphite `#0e0f11`, barre latérale `#121316`, « accent ambre `#e0a458` réservé au focus, au
non-lu, à un setup en cours et à la ligne de dépôt », par les jetons de J11k2 (`theme/Tokens.kt` généré de
`core/crates/nyris-ui/tokens.json`) ; « les cartes d'accord sont neutres […], l'ambre n'y marque que le focus » ; le
badge de l'agent qui pilote un onglet prend « la couleur de l'agent » (ton de `BrowserTabAgent.tone`) et **dit son
nom** (§5.30) ; textes d'interface en français. `zoom::scaled` est la règle de l'app de bureau : ici, toute taille vient
des jetons et suit la taille de texte du système (texte à 200 % sans troncature des actions, J11k2 §5.32).

**Dépendances et licences** : aucune bibliothèque neuve ; licences des dépendances Android de J11k2 (Apache-2.0, MIT,
BSD, OFL ; GPL, LGPL seule, AGPL interdites) ; formes d'Orca et de T3Code créditées dans `NOTICE.md`.

**Machine et tests**
- `nice -n 10 ./gradlew --max-workers=3 …` ; commande des Steps 2 et 4 quand une tâche n'en écrit pas : `nice -n 10
  ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '<classe de test de la tâche>'` (FAIL puis PASS).
- Tests sur émulateur **en CI seulement** ; **aucun émulateur, appareil ni `adb` lancé** par un implémenteur sur la
  machine du propriétaire ; au plus deux agents lourds pour tout le chantier (J12n et J12o en ont un chacun).
- **Pas d'attente fixe** dans les tests : horloge de test de Kotlin (`runTest`, `advanceTimeBy`) pour 1 s, 500 ms,
  30 s ; Compose : `waitUntil` à échéance.
- **Aucune commande réseau** : le faux hôte `test-host` du cœur (J11k1) sert les goldens ; aucun serveur réel.
- **Portes** : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest`, `:app:lintDebug`, `ktlintCheck` (si J11k2
  l'a posé), CI verte (émulateur). Dans le dépôt principal (tâche 6, `features.md` seul) : aucune construction.
- Commits : messages en français, fin selon les lignes d'attribution du dispatch ; `git add <fichiers nommés>`, jamais
  `git add -A` ; actions GitHub épinglées par SHA. Aucun code GPL lu.

## Review Focus

1. **Un tunnel ou un port ouvert pour l'aperçu** : « Aperçu » sur `localhost:5173` vu dans un message, port servi de
   l'espace, URL `http://10.0.2.2:5173` collée : aucune requête d'ouverture de tunnel de J11 (`HostTunnelOpen` ou son
   nom réel), aucune connexion du téléphone vers un port de l'hôte ; seul un onglet ouvert **sur l'hôte** et diffusé. →
   tâche 3 (`preview_never_tunnels`).
2. **Une carte répondue sans preuve** : réponse à `CONSENT_BROWSER_PROFILE` ou `CONSENT_BROWSER_WORKSPACE` sans
   biométrie, preuve rejouée, réponse mise dans l'`Outbox` après la fermeture de la feuille, appui avant 1 s : rien ne
   part sans `HumanGesture.run` ; refus du démon montré tel quel. → tâche 5 (`card_answer_needs_proof`,
   `card_answer_not_queued`, `buttons_armed_after_1s`).
3. **Une saisie qui part en lecture seule ou plus tard** : appareil appairé en `read`, simulateur sans `idb` (lecture
   seule de J12l), coupure du lien pendant un glisser : le toucher ne part pas, bandeau « Lecture seule » ; jamais de
   file de saisies rejouée. → tâche 1 (`read_scope_no_input`, `input_never_queued`), tâche 2
   (`device_read_only_banner`).
4. **Un décodage qui fuit ou se fige** : flux H.264 à 8 Mbit/s, image clé perdue, nouvelle configuration (rotation),
   écran éteint : décodeur relancé à la configuration, images jusqu'à l'image clé jetées, `MediaCodec.release()` à la
   sortie. → tâche 2 (`decoder_reconfig_and_release`).
5. **Une secousse involontaire** : téléphone en poche, marche, secousse sur un autre écran, appareil physique sans
   contrôle : « secouer » ne part que depuis l'écran de l'appareil au premier plan, au-dessus du seuil, une fois par
   seconde au plus. → tâche 2 (`shake_threshold_and_rate`).

---

### Task 1 : onglets de l'espace, image diffusée, toucher et saisie, vues « Mobile » et « Web » (l. 646)

**Files :** Create `model/browser/{BrowserTabsViewModel.kt,BrowserStreamViewModel.kt}`, `ui/browser/{TabsScreen.kt,
BrowserStreamView.kt}`, `media/{JpegFrames.kt,FrameSurface.kt}`, `app/src/test/…/contract/BrowserContractTest.kt`,
`app/src/test/…/browser/BrowserStreamViewModelTest.kt` ; Modify `.gitmodules` et `core` (→ étiquette de J12m),
`link/build.gradle.kts` (Wire régénéré), la navigation de l'espace (J11k2 T9 : `ui/workspace/TabsSheet.kt`, entrée
« Navigateur »).

**Interfaces :**
- Consumes : `LinkClient.request` et `subscribe` (J11k2 T1), `Links` (J11k2 T4) ; `BrowserTabList`, `BrowserTabs`,
  `BrowserTab` (`agent` : `BrowserTabAgent { agent_session_id, label, tone }`), `BrowserTabOpen` (J12a) ; `BrowserView`,
  `BrowserViewOpened { stream_id, state }`, `BrowserViewClose { stream_id }`, `BrowserInput { tab_id, stream_id, oneof
  ev { mouse, wheel, key, ime, text } }` (`BrowserMouse { kind: MOUSE_DOWN|MOUSE_UP|MOUSE_MOVE, x, y, button,
  click_count, modifiers }`), `BrowserPage { emulate: BrowserEmulate, dialog_answer, select_choose, context_action }`,
  `BrowserPageEvent { dialog, select_open, page_state }` (J12b T1) ; `StreamChunk`, `BrowserFrame` (J12a) ; `BrowserChanged { tabs, tab, agent_activity }` (J12a, J12c).
- Produces :
  - `BrowserTabsViewModel` : `fun load(workspaceId: String)` (`browser_tab_list`), mise à jour par `BrowserChanged` ;
    `fun open(url: String)` (`browser_tab_open { show: false }` : l'onglet s'ouvre sur l'hôte sans voler le focus du
    bureau) ; `TabsScreen` : onglets de l'espace (titre, origine, état « Plantée », badge de l'agent qui pilote, nom
    compris) ; « Nouvel onglet » (adresse) ; ouverture → vue ;
  - `BrowserStreamViewModel` : `fun attach(tabId: String, widthPx: Int, heightPx: Int, scale: Float)` (`browser_view`,
    taille de l'écran en points × échelle choisie par la rubrique Navigateur, tâche 4) ; trames recollées
    (`StreamChunk`) et décodées, images sautées par le démon tolérées ; `fun detach()` (`browser_view_close`) ; `JpegFrames.decode(bytes): Bitmap` sur
    `Dispatchers.Default`, bitmap précédent recyclé ; `FrameSurface` (Compose `Canvas`) garde le rapport de
    `BrowserFrame.css_width/css_height` ;
  - saisie : `fun touch(ev: PointerEvent)` → `BrowserInput.mouse` (appui, glisser, relâcher) aux coordonnées CSS de la
    page (bandes ignorées) ; deux doigts → `wheel` (pixels) ; clavier logiciel → `text` et `key` (Entrée, Retour
    arrière, flèches) ; composition (IME) → `ime` ; appui long → menu contextuel (`context_action`) ; dialogues et
    `<select>` de la page (`BrowserPageEvent`) → feuilles natives, réponse par `dialog_answer`, `select_choose` ;
  - bascule « Mobile » / « Web » : `BrowserPage.emulate` (préréglage téléphone de J12b : viewport, toucher, agent
    utilisateur mobile) ou retrait ; vue par défaut lue de `BrowserPrefs` (tâche 4) ;
  - portée `read` seule : vue permise, toucher désactivé, bandeau « Lecture seule » ;
  - curseur de l'agent : si `agent_activity` arrive pour l'onglet, un point à la couleur du ton de l'agent avec son nom
    (R40, jamais l'ambre).
- [ ] **Step 0 :** J11 fusionné dans le dépôt principal ; J11k2 fusionné dans `nyris-android` ; étiquette de J12m
  présente (`git -C core fetch --tags && git -C core tag -l 'link-v*'`) ; sinon arrêt (R53). `git -C core checkout
  <étiquette>` ; régénérer Wire ; `nice -n 10 ./gradlew --max-workers=3 :app:compileDebugKotlin` ; relever les noms
  réels (`LinkClient`, `Links`, `HumanGesture`, `Outbox`, `ContractTest`, écran du fil, Réglages ; messages de J12b
  et J12l à l'étiquette) et corriger ce plan.
- [ ] **Step 1 : tests rouges** : `BrowserContractTest` (`browser_tab_list`, `browser_tab_open`, `browser_view` et trois
  trames, `browser_input` toucher et texte, `browser_page` `emulate` « Mobile » : goldens de J12m rejoués contre
  `test-host`) ; `chunks_reassembled` (une image en quatre `StreamChunk` désordonnés d'un même `item` → un seul
  `BrowserFrame`) ; `dropped_frames_tolerated` ; `touch_maps_to_page` (rapport gardé, appui dans une bande → aucune requête) ;
  `read_scope_no_input` ; `input_never_queued` (lien coupé : un glisser → aucune requête après reconnexion) ;
  `agent_badge_names_agent`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*BrowserContractTest' --tests
  '*BrowserStreamViewModelTest'` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « android : navigateur de l'espace diffusé, vues Mobile et Web ».

### Task 2 : simulateur ou émulateur diffusé, geste « secouer » (l. 667)

**Files :** Create `model/devices/DeviceStreamViewModel.kt`, `ui/devices/{DevicesScreen.kt,DeviceStreamView.kt}`,
`media/{H264Decoder.kt,ShakeDetector.kt}`, `app/src/test/…/contract/DevicesContractTest.kt`,
`app/src/test/…/devices/{DeviceStreamViewModelTest.kt,ShakeDetectorTest.kt}`, `app/src/androidTest/…/
H264DecoderTest.kt` (CI).

**Interfaces :**
- Consumes (J12l T1) : `EmulatorList` → `EmulatorDevices`, `EmulatorAct { device_key, workspace_id, oneof verb { attach,
  detach, tap: EmulatorTap { x, y }, gesture: EmulatorGesture { points }, button: EmulatorButton { name }, shake } }`,
  `EmulatorView { device_key, width, height, close, stream_id, accept_h264 }` → `EmulatorResult { view:
  EmulatorViewOpened { stream_id, video, width, height, read_only } }`, trames `EmulatorFrame { config:
  EmulatorVideoConfig { sps, pps, width, height }, h264, jpeg, png, quarter_turns, ended }` en `StreamChunk`,
  `EmulatorChanged` ; baux et `device_leased`, `device_approval_required` (J12l, J12m T6) ; `JpegFrames`
  (tâche 1).
- Produces :
  - `DevicesScreen` : appareils de chaque hôte joint (nom, OS, état, loué par « <hôte> : <espace> ») ; « Ouvrir » →
    `emulator_act attach` dans l'espace courant ; `device_leased` montré tel quel ; un appareil Android physique
    demande la carte R49 (montrée par la tâche 5) ;
  - `H264Decoder` : `MediaCodec` `video/avc` vers la `Surface` de l'écran ; `csd-0` / `csd-1` depuis la configuration ;
    nouvelle configuration → décodeur relancé ; après une erreur, images jetées jusqu'à la prochaine image clé ; libéré à
    la sortie de l'écran ou au passage en arrière-plan ; MJPEG et PNG par `JpegFrames` ;
  - saisie : toucher → `tap` (coordonnées de 0 à 1, §5.20) ; glisser → `gesture` ; pincer → deux pointeurs ; barre :
    Accueil, Retour, Récents (Android), « Secouer » ;
  - `ShakeDetector` : accéléromètre, seuil 2,7 g, deux crêtes en 500 ms, une secousse par seconde au plus, actif
    seulement quand `DeviceStreamView` est au premier plan → `emulator_act { shake: true }` (écart 2) ; refus
    (`emulator_unavailable`) montré tel quel ;
  - lecture seule (simulateur sans `idb`, R9) → bandeau « Lecture seule : installez idb sur l'hôte ».
- [ ] **Step 1 : tests rouges** : `DevicesContractTest` (`emulator_list`, `emulator_view` + configuration + image clé +
  JPEG, `emulator_act` `tap`, `gesture`, `button` (`home`), `shake` : goldens rejoués) ; `shake_threshold_and_rate`
  (échantillons simulés : marche → rien ; secousse → une action ; deux secousses en 400 ms → une ; écran caché → rien) ;
  `device_read_only_banner` ; `device_leased_shown` ; `decoder_reconfig_and_release` (CI, émulateur : fixture H.264 de
  J12l décodée, nouvelle configuration → relance, sortie → `release()` appelé).
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*DevicesContractTest' --tests
  '*DeviceStreamViewModelTest' --tests '*ShakeDetectorTest'` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS (unitaires ici, `H264DecoderTest` en CI) ; portes.
- [ ] **Step 5 : commit** « android : simulateurs et émulateurs diffusés, secouer ».

### Task 3 : navigateur flottant au-dessus du fil pour le serveur de développement, par diffusion (l. 668)

**Files :** Create `ui/browser/FloatingBrowser.kt`, `app/src/test/…/browser/FloatingBrowserTest.kt` ; Modify l'écran du
fil (J11k2 T8 : `ui/chat/ChatScreen.kt`), `model/browser/BrowserStreamViewModel.kt`.

**Interfaces :**
- Consumes : `PortsList` (78) → `Ports` (41) de J5e par le lien (ports servis de l'espace) ; `BrowserTabList`,
  `BrowserTabOpen { url: "http://localhost:<port>" }` (ouvert **sur l'hôte**, où `localhost` est le serveur) ; vue et
  saisie de la tâche 1.
- Produces :
  - dans le fil, bouton « Aperçu » quand l'espace a un port servi ou qu'un message contient `localhost:<port>` ou
    `127.0.0.1:<port>` ; choix du port ; l'onglet de l'espace à cette URL est repris s'il existe, sinon ouvert sur l'hôte ;
    montré dans une fenêtre flottante au-dessus du fil (déplaçable, réduite en pastille, agrandie en plein écran) ;
  - **aucun tunnel** : ni requête d'ouverture de tunnel de J11, ni connexion du téléphone vers un port de l'hôte ; la
    fenêtre est la vue diffusée de la tâche 1 (R52) ;
  - fermer la fenêtre ferme la vue (`browser_view_close`), pas l'onglet.
- [ ] **Step 1 : tests rouges** : `preview_never_tunnels` (faux `LinkClient` qui note chaque requête : la suite ne
  contient que `ports_list`, `browser_tab_list`, `browser_tab_open`, `browser_view`, `browser_input`,
  `browser_view_close` ; jamais une requête de tunnel ; aucune socket ouverte par l'app hors du lien) ;
  `preview_reuses_tab` ; `close_keeps_tab`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*FloatingBrowserTest'` →
  FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « android : aperçu du serveur de développement en navigateur flottant ».

### Task 4 : réglages « Navigateur » (l. 651)

**Files :** Create `ui/settings/BrowserSettings.kt`, `store/BrowserPrefs.kt`, `app/src/test/…/settings/
BrowserSettingsTest.kt` ; Modify la liste des Réglages (J11k2 T11, `ui/settings/`).

**Interfaces :**
- Consumes : préférences locales de J11k2 (fichier privé de l'app) ; `BrowserStreamViewModel.attach`,
  `DeviceStreamViewModel` (tâches 1, 2).
- Produces : `BrowserPrefs { quality: Quality, defaultView: View, deviceQuality: Quality }` (`Quality` ∈
  `AUTO`, `SAVER`, `HIGH` ; `View` ∈ `MOBILE`, `WEB`) ; `fun viewSize(screen: Size, density: Float, q: Quality):
  Triple<Int, Int, Float>` (pur, écart 1 et 4 : `SAVER` → `scale` 1 et bord ≤ 960 px ; `HIGH` → densité ; `AUTO` →
  densité bornée à 2) ; rubrique « Navigateur » : « Qualité de l'image » (Automatique, Économe, Haute), « Vue par
  défaut » (Mobile, Web), « Appareils : qualité » ; réglages gardés sur le téléphone, appliqués à chaque ouverture de
  vue.
- [ ] **Step 1 : tests rouges** : `view_size_per_quality` (écran 1 080 × 2 400 à densité 2,75 : trois tailles
  attendues) ; `quality_sent_with_view` (requête `browser_view` portant la taille de `viewSize`) ;
  `default_view_applied` (« Web » → aucune `emulate` à l'ouverture ; « Mobile » → `emulate` envoyée).
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*BrowserSettingsTest'` →
  FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « android : réglages Navigateur ».

### Task 5 : cartes d'accord de J12 avec preuve humaine (§5.24)

**Files :** Create `model/cards/ConsentCardsViewModel.kt`, `ui/cards/ConsentCardSheet.kt`,
`app/src/test/…/contract/CardsContractTest.kt`, `app/src/test/…/cards/ConsentCardsViewModelTest.kt` ; Modify les
notifications de J11k2 T11 (`push/`, canal « Accords »).

**Interfaces :**
- Consumes : `ConsentList`, `ConsentCards`, `ConsentCard { id, kind, requester, subject, scope_options, workspace_id,
  detail, created_at_ms, expires_at_ms, requester_tone }`, `ConsentAnswer { card_id, choice }`, `ConsentRequested {
  card, removed_id }` (J12a ; valeurs de `ConsentKind` de J12a, J12c, J12g, J12j, J12l à l'étiquette) ;
  `HumanGesture.run` et `HumanGestureSheet` (J11k2 T9) ; notifications (J11k2 T11).
- Produces :
  - feuille de carte : titre `subject`, corps `requester` (marqué « fourni par <agent> » quand le démon l'a marqué) et
    `detail`, **textes du démon tels quels** (écart 3) ; boutons selon `scope_options` (« Une fois », « Toujours »,
    « Refuser », « Continuer ») ; boutons inactifs pendant 1 s après l'affichage (R13) ; carte neutre, ambre seulement
    sur le focus ; carte retirée à `removed_id` ou à `expires_at_ms` ;
  - réponse → `HumanGesture.run(ConsentAnswer)` : résumé du démon montré tel quel, biométrie, requête prouvée par le
    cœur ; refus ou annulation → rien d'envoyé ; **jamais mise dans l'`Outbox`** (une réponse périmée ne se rejoue pas) ;
    refus du démon (`human_proof_invalid`, carte expirée) montré tel quel ;
  - notification « Accord demandé : <subject> » qui ouvre la feuille (aucune réponse possible depuis la notification).
- [ ] **Step 1 : tests rouges** : `CardsContractTest` (`consent_list`, `consent_answer` avec preuve : goldens rejoués) ;
  `card_texts_from_daemon` (les trois champs rendus à l'identique, aucun texte composé par l'app) ;
  `card_answer_needs_proof` (biométrie refusée → aucune requête ; preuve rejouée → refus montré) ;
  `card_answer_not_queued` (lien coupé → message d'erreur, rien dans l'`Outbox`) ; `buttons_armed_after_1s` (horloge de
  test : 999 ms → inactifs ; 1 000 ms → actifs) ; `notification_opens_sheet_only`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*CardsContractTest' --tests
  '*ConsentCardsViewModelTest'` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « android : cartes d'accord de J12 à preuve humaine ».

### Task 6 : bout en bout en CI, accessibilité, notices, `features.md`

**Files :** Create `app/src/androidTest/…/J12EndToEndTest.kt` ; Modify `.github/workflows/ci.yml`, `NOTICE.md`, les
écrans des tâches 1 à 5 (descriptions TalkBack) ; dépôt principal : `docs/features.md` (branche et fusion à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `test-host` du cœur avec le faux Chrome de J12a et le faux `adb` de J12l (job Linux
  de J11k2 T12).
- Produces :
  - `J12EndToEndTest` (CI, émulateur Android, hôte de test) : onglets → vue → toucher → « Mobile » → appareil → image →
    secouer (simulé) → aperçu flottant → carte répondue avec une biométrie de test ;
  - accessibilité (§5.30, R54) : chaque contrôle a une description TalkBack ; la vue diffusée expose le titre, l'URL et
    le résumé fourni par le démon (pas l'arbre de la page) ; badge de l'agent lu par son nom ; test
    `talkback_labels_present` étendu aux écrans de J12n ;
  - `NOTICE.md` : Orca (formes de `mobile/src/browser`, `mobile/app/settings.tsx`), T3Code (formes des appareils et
    du navigateur flottant, d'après `docs/features.md`) ;
  - `docs/features.md` du dépôt principal : lignes du tableau « Lignes de docs/features.md » de ce plan, selon que J12o
    est fusionné ou non.
- [ ] **Step 1 :** test rouge (`J12EndToEndTest`, CI ; `talkback_labels_present`).
- [ ] **Step 2 :** descriptions TalkBack, notices ; `features.md` du dépôt principal.
- [ ] **Step 3 :** tests JVM complets une fois : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` ; CI
  verte (émulateur).
- [ ] **Step 4 :** commit « J12n : bout en bout, accessibilité, notices » (dépôt `nyris-android`) et commit
  « features.md : J12n » (dépôt principal).

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : sur son téléphone Android, un onglet de
l'espace en vues Mobile et Web, saisie au clavier logiciel, aperçu du serveur de développement au-dessus du fil, un
émulateur du Mac diffusé et secoué, une carte de profil `ask` répondue avec l'empreinte.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Mêmes écrans et mêmes règles sur iOS | J12o (parallèle, dépôt `nyris-ios`) |
| Coche `[x]` des lignes 646, 667, 668, 612 (et 651 si J11 a livré le reste) | le second fusionné de J12n et J12o |
| Un numéro ou un champ manquant découvert ici | amendement du plan propriétaire du message (J12a, J12b, J12l, J12m), puis étiquette suivante |

## Self-review

- **Couverture de la spec** : §5.22 « Téléphone » — session de navigateur diffusée, vues Mobile et Web (l. 646) → 1 ;
  simulateur ou émulateur diffusé avec « secouer » (l. 667) → 2 ; aperçu dans un navigateur flottant au-dessus du fil
  (l. 668, R52) → 3 ; réglages Navigateur (l. 651) → 4 ; portées (regarder `read`, toucher `control`) → 1, 2 ; répondre
  à une carte avec preuve humaine (§5.24) → 5 ; R53 → en-tête et Step 0 de la tâche 1 ; §5.30 → 6. Hors du plan :
  iOS (J12o), protocole et démon (J12m et avant).
- **Types** : aucun message neuf ; consommés à l'étiquette : `BrowserTab`, `BrowserView`, `BrowserInput`,
  `BrowserPage`, `BrowserFrame`, `EmulatorAct`, `EmulatorView`, `ConsentCard`, `ConsentAnswer` ; produits côté app :
  `BrowserStreamViewModel` (1) repris en 3 ; `JpegFrames` (1) repris en 2 ; `BrowserPrefs`, `viewSize` (4) repris en 1,
  2 ; `ConsentCardsViewModel` (5). Mêmes noms d'écrans que J12o (en Kotlin et Compose ici).
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : écrans décrits par leurs requêtes, leurs règles et leurs tests, pas au pixel ; **six tâches**, nombre
  de la table du §7.
