# J12l — Émulateurs : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12l** (ce plan, **14
tâches**, table du §7, capacité `emulator.v1`) part de **J12j fusionné** (dont il reprend la disposition du clavier,
`crates/nyris-keyboard`), **en parallèle de J12k**, un agent lourd chacun ; J12m (distant) part ensuite de J12k et
J12l fusionnés.

Dépendances (spec §7 : J12b, J12j ; par eux : J12a, J6a, J7d, J8a à J8e, J9a, J10a ; J12d pour l'export MP4).
Branche de départ : `main` **après la fusion de J12j**. **À la date de ce plan (2026-12-28), rien de cela n'est
fusionné** : `main` porte J0 à J5 ; J6a est poussé sur `origin/j6a` sans être fusionné ; J6b à J11 n'existent qu'en
plans du 2026-12-24 ; les plans J12 du 2026-12-28
sont écrits mais aucun n'est construit (J12a, J12b et J12j relus pour leurs noms). Chaque nom repris
est cité avec son plan ; **la tâche 1 relève les noms réels** (Step 0) et corrige ce plan avant tout le reste si l'un
a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12L`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** un simulateur iOS (macOS) ou un émulateur Android tourne sans fenêtre, piloté par un pont qui vit dans le
démon ; l'humain le voit et le touche dans un panneau à côté de l'agent (image, gestes, clavier, boutons, rotation
Android, `logcat`, arbre, capture, enregistrement) ; un agent le pilote par `nyris emulator …` dans son espace, sous un
bail qui empêche deux espaces de se marcher dessus ; un appareil Android physique demande l'accord de l'humain (spec
§7, « Livré par plan » : « simulateur iOS et émulateur Android dans un panneau, baux, `nyris emulator` »).

**Architecture :**
- **Protocole** : fichier neuf `proto/nyris/v1/emulator.proto` (section `// J12l (emulator.v1)` remplie, section
  `// J12m (browser.remote.v1)` vide pour les appareils d'un hôte), importé par `daemon.proto` (ordre alphabétique) ;
  `AppCommand` 36 `emulator_show` dans `cli.proto` (J8a) ; `ConsentKind` 40 dans `browser.proto` (J12a). Capacité
  `emulator.v1` (`CAP_EMULATOR`).
- **Démon** : module neuf `crates/nyris-daemon/src/emulator/{mod.rs,tools.rs,sessions.rs,ios.rs,idb.rs,android.rs,
  avd.rs,scrcpy.rs,tunnel.rs,scrcpy_control.rs,screencap.rs,logcat.rs,tree.rs,apps.rs,media.rs,leases.rs,grants.rs}` ;
  ressource `crates/nyris-daemon/assets/scrcpy/{scrcpy-server,VERSION,SHA256,NOTICE,LICENSE}` ; faux outils
  `crates/nyris-daemon/tests/support/fake_emulator.rs` (binaire de test `nyris-fake-emulator` à plusieurs noms :
  `xcrun`, `idb`, `idb_companion`, `adb`, `emulator`, choisi par `argv[0]`, sur le modèle de `nyris-fake-chrome` de
  J12a) ; touche `server.rs`, `lib.rs`, `consent_cards.rs` (J12a).
- **Clavier** : `crates/nyris-keyboard/src/hid.rs` (neuf, pur : codes de touche → usages HID pour `idb ui key`) ;
  reprend `us()`, `keystrokes`, `named_key` de J12j.
- **App** : module neuf `crates/nyris-app/src/emulator/{mod.rs,leaf.rs,decode.rs,decode_macos.rs,decode_windows.rs,
  decode_linux.rs,input.rs,bar.rs,logcat.rs,tree.rs}` ; touche `view_slot.rs` (sorte `emulator`), `app_command.rs`
  (J8a : variante `EmulatorShow`), `consent_cards.rs` et `setup_guide.rs` (J12b), `commands.rs`, `main.rs`,
  `Cargo.toml`.
- **CLI** : `crates/nyris-cli/src/emulator.rs` (neuf) ; touche `main.rs`, `output.rs`, `agent_context.rs` (J8a).
- **Skill** : `crates/nyris-runtime/skills/nyris-emulator/SKILL.md` ; `bundled_skills.rs` (J8c).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, rusqlite 0.44, `serde_json` 1, `sha2` 0.11.3
(empreinte de `scrcpy-server`), `getrandom` 0.4 (port, `scid`), `zune-jpeg` 0.5.17 (au lock : MJPEG d'`idb`), `url`
2.5.9 (au lock). App, par OS : macOS : `objc2-video-toolbox` et `objc2-core-media` (neufs, nommés au §3, Zlib OR
Apache-2.0 OR MIT ; posés par J12b pour le JPEG, version reprise), `objc2-core-video` 0.3.2 (au lock) ; Windows :
`windows` **0.62.2** (au lock, celui de gpui) avec la feature `Win32_Media_MediaFoundation` (et `Win32_System_Com`,
`Foundation`), nommée au §3 ; Linux : **`openh264` et `openh264-sys2`** (BSD-2-Clause, compilés depuis les sources,
neufs nommés au §3, Ruling R33), derrière la feature `h264-openh264` de `nyris-app`, active par défaut, dépendance
déclarée **sous `cfg(target_os = "linux")` seulement** ; version arrêtée au Step 0 de la tâche 8. Outils du système
(architecture §3, jamais installés par Nyris) : `xcrun simctl` (Xcode), `idb` et `idb_companion` (facultatifs),
`adb` et `emulator` du SDK Android, `ffmpeg` (facultatif, export MP4). **Ressource livrée** : `scrcpy-server`
(Genymobile, Apache-2.0, fichier `NOTICE` joint), version épinglée, SHA-256 vérifié avant chaque `adb push` (R10).

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées :
§1 (« Les apps natives et les téléphones… ») ; §2 objectif 11 ; §3 (numéros, capacité, outils du système, crates de
décodage, ressource `scrcpy-server`, R33) ; §4 « Simulateur iOS » (R9), « Émulateur Android » (R10) ; **§5.20 en
entier** (R47, R48, R33, R49) ; §5.18 (« le pont d'émulateur s'en sert » : disposition du clavier) ; §5.8
(enregistrements, `ffmpeg`) ; §5.21 (lignes des émulateurs) ; §5.22 (« Appareils sur un hôte » : préparé, fait par
J12m) ; §5.24 (« piloter un appareil Android physique | carte par appareil (R49) », « texte d'arbre d'appareil » encadré)
; §5.25 (CLI, codes, `agent-context`, skill `nyris-emulator`) ; §5.26 (`emulator_groups`, `emulator_leases`,
`emulator_device_grants`) ; §5.27 (`emulator.proto`, flux `logcat` et images par `StreamData`) ; §5.28 (palette
« Ouvrir un simulateur… », Atelier) ; §5.29 (image ≤ 100 ms) ; §5.30 (R54 : « Même règle pour l'émulateur ») ; §6
(émulateurs ; vérification manuelle) ; §7 (J12l, tables) ; §10 Q2, Q3, Q4. Rulings : R9, R10, R13, R33, R40, R47,
R48, R49, R54, R55. Plans amont cités : `2026-12-28-j12a-moteur-profils.md` (`daemon::spawn::isolated`,
`IsolatedSpec`, `StdioMode`, `base_env`, `Actor`, magasin `consent_cards.rs`, `ConsentKind`, `ConsentChoice`, flux
`StreamData` de l'onglet comme modèle, trames de 256 Kio entrelacées) ; `2026-12-28-j12j-computer-use-macos.md`
(`nyris_keyboard::{us, keystrokes, named_key}`, `cargo xtask check-tcc`) ; `2026-12-28-j12b-onglet-navigateur.md` (feuille `browser` comme modèle, `browser/frames.rs` : `FrameSlot`,
`Decoded`, `decode_jpeg`, `DecodeStats` ; `frames_macos.rs` : `VtDecoder` ; `consent_cards.rs` de l'app et
`card_text` ; `setup_guide.rs` : `SetupLine`, `SetupSource`, `register`) ; J12d (`ffmpeg_args`, bornes des enregistrements :
noms de l'ancien `2026-12-24-j12d-design-mode.md`) ; `2026-12-24-j9a-socle-fichiers.md` (`files::guard`, `FileRef`,
`outside_workspace`) ; `2026-12-24-j8a-socle-cli.md` (`AppCommand`, `app_command.rs`, `exit_for`, `agent-context`,
`consent::human`) ; `2026-12-24-j8b-commandes.md` (`wrap_untrusted_as`) ; `2026-12-24-j8c-skills-rail.md`
(`BUNDLED`) ; `2026-12-24-j6a-socle-agents.md` (fin de session) ; J3 (fermeture d'un espace).

**Sources :** Orca (MIT), « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (le dispatch donne le chemin à
l'implémenteur), **listes de fichiers et en-têtes seulement** : `src/main/emulator/` : `emulator-bridge.ts`,
`emulator-session-registry.ts`, `emulator-device-inventory.ts`, `simctl-simulator-devices.ts`,
`mjpeg-frame-parser.ts`, `avcc-frame-parser.ts`, `emulator-text-input-plan.ts` (texte U.S. par touches, le reste par
le presse-papiers de l'invité), `simulator-hardware-keyboard-layout.ts`, `emulator-gesture-sender.ts`,
`android/{adb-devices,android-sdk-discovery,android-avd-boot,scrcpy-server-deploy,scrcpy-stream-session,
scrcpy-control-protocol,scrcpy-video-frame-parser,scrcpy-device-clipboard,uiautomator-tree,android-logcat,
android-permissions,android-app-control,h264-sps-picture-size}.ts` ; `skills/orca-emulator/`,
`skills/orca-emulator-android/` ; `docs/site/content/docs/cli/reference.mdx` (section `emulator` : verbes, coordonnées
0–1, `gesture` en JSON). **Non repris** : `serve-sim-*` (paquet npm sur des API privées de CoreSimulator, R9) et
`android/scrcpy-server-download.ts` (téléchargement au premier usage, R10). **Protocole de `scrcpy`** : documentation
de la version épinglée (Genymobile, Apache-2.0, `doc/develop.md`), lue pour le format des trames ; le serveur est livré
tel quel, rien n'est recopié dans Nyris. Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Verbes ajoutés à `EmulatorAct.verb`** (message créé par J12l, hors des `oneof` partagés de la table) : la spec
   nomme `attach, detach, tap, type, gesture, button, rotate, install, launch, permissions, open_url, logcat, ax,
   shutdown, lease` ; le panneau et la CLI demandent aussi `key`, `scroll`, `paste` (humain seulement), `capture`,
   `record`, `grant`, `kill`, `appearance`, `status_bar`, `group`. `EmulatorView` gagne `close` et `accept_h264`
   (fermer le flux, repli `screencap` de R33 quand l'app ne décode pas le H.264) : aucune requête neuve.
2. **Disposition du clavier pour le simulateur** (§5.18 « le pont d'émulateur s'en sert ») : le pont tape par
   **caractères**, pas par touches physiques ; il se sert de `nyris_keyboard::us()` et `keystrokes` (J12j) pour savoir
   si un texte se tape en touches U.S. (`idb ui text`, `idb ui key` par usage HID) ; tout autre texte passe par le
   presse-papiers **du simulateur** (`simctl pbcopy`, puis ⌘V au simulateur), jamais celui du Mac (forme d'Orca
   `emulator-text-input-plan.ts`). Le clavier matériel du simulateur reste U.S. : Nyris ne réécrit pas ses
   préférences (Orca le fait par `simulator-hardware-keyboard-layout.ts` pour le Simulator.app fenêtré, absent ici).
   Le module `hid.rs` s'ajoute au crate `nyris-keyboard` de J12j.
3. **`scrcpy-server` fourni par le propriétaire.** Les agents ne lancent aucune commande réseau : le fichier de la
   version épinglée, son SHA-256 (page de publication de Genymobile), `NOTICE` et `LICENSE` sont posés dans
   `crates/nyris-daemon/assets/scrcpy/` par le propriétaire ou le coordinateur avant la tâche 5 ; absents au Step 0 →
   la tâche s'arrête et le demande. De même la fixture H.264 de test (`blue-320x240.h264`) est produite par `ffmpeg`
   local si présent, sinon fournie.
4. **Enregistrements d'émulateur sans table** : le §5.26 n'a pas de table pour eux (`browser_recordings` porte
   `tab_id`) ; ils vivent en fichiers sous `<NYRIS_HOME>/emulator/recordings/<id>/` (manifeste JSON à côté), listés
   par le démon, bornes de J12d (10 min ou 500 Mio).
5. **Tables du §5.26** : `0017_browser.sql` (J12a T2) porte `emulator_groups (name, platform, device_type, count
   1–16)`, `emulator_leases (device_key, workspace_id, group_name, leased_at_ms, last_session_ms)` et
   `emulator_device_grants (device_key, serial_hash, scope, agent_session_id, granted_at_ms)`, aux colonnes de la spec ;
   le modèle de l'appareil d'un accord (montré dans Réglages) va dans `emulator_device_grants_extra (id, json)` (règle du
   §5.26), jamais dans une migration de plus.
6. **Contrôle du pair de `scrcpy`** : R48 dit « n'accepte qu'exactement deux connexions venues de l'appareil » ; une
   connexion TCP sur `127.0.0.1` ne dit pas d'où elle vient. Ce plan l'établit par l'en-tête (nom de l'appareil égal à
   `ro.product.model` lu par `adb`, méta du codec H.264, ordre vidéo puis commandes) et par le compte (une troisième
   connexion, ou une connexion avant `adb reverse`, abandonne la session) — c'est la lecture que fait la spec.

## Numéros de J12l

Ligne de J12l dans la table des plans (spec §7, recopiée telle quelle) :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12l | Émulateurs | 14 | J12b, J12j (disposition du clavier) | `emulator.v1` |

**Numéros de tout J12 (table fixe, reprise telle quelle par chaque plan)** :

| Ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | J12m |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 320–329, 334 | 330–333 | 335 (et verbes de 334) | 336–337 | 338 | 340–341 | 342 | 343 | 344–345 | 346–350 | — | 351–353 | 354 |
| `Response` | 155–159, 161 | 160 | (variantes de 161) | 162 | 163 | 164 | 165 | 166 | 167 | 168 | — | 169 | — |
| `Event` | 55–56 | 57 | — | — | — | — | — | 58 | — | 59 | — | 60 | — |
| `AppCommand` | — | 35 | — | — | — | — | — | — | — | — | — | 36 | — |
| `ProjectSettings` / `Set` | 43 / 32 | 44 / 33 | — | — | — | — | — | — | — | — | — | — | — |
| `Status` | 32 | — | — | — | — | — | — | — | — | 33 | — | — | — |
| `Error` | 26 | — | — | — | — | — | — | — | — | — | — | — | — |
| Migration | `0017_browser.sql` (toutes les tables) | — | — | — | — | — | — | — | — | — | — | — | — |

Réserve du jalon, prise seulement par un amendement de cette table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35. J12n et J12o ne touchent pas au
protocole du démon.

Noms (part de J12l) : `Request` 351 `emulator_list`, 352 `emulator_act`, 353 `emulator_view` ; `Response` 169
`emulator_result` ; `Event` 60 `emulator_changed` ; `AppCommand` 36 `emulator_show`.

**Variantes imbriquées** (numéros des `oneof` et des énumérations dans les fichiers de J12) :

| `oneof` ou énumération | Plages par plan |
|---|---|
| `BrowserChanged.kind` | J12a 1–19, J12b 20–29, J12c 30–39, J12d 40–49, J12e 50–59, J12m 60–69 |
| `BrowserPageEvent.kind` | J12b 1–29, J12d 30–39, J12e 40–49 |
| `BrowserPage.op` | J12b 1–39, J12d 40–49, J12e 50–59 |
| `BrowserAct.verb` | J12a 1–9, J12c 10–119, J12d 120–129, J12m 140–149 |
| `BrowserActResult.result` | J12a 1–9, J12c 10–29, J12d 30–39 |
| `BrowserData.op` | J12e 1–29 (import), 30–59 (coffre) |
| `ConsentKind` (valeurs) | J12a 1–9, J12c 10–19 (dont `workspace_access`), J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 |
| `ComputerAct.verb` | J12j 1–49, J12k 50–59 |
| `ComputerCapabilities` (champs) | J12j 1–19, J12k 20–29 |

Règles de la table : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale, sans déborder ;
si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son bloc et met à
jour cette table avant tout le reste, dans la spec et dans son plan.

**En clair pour J12l** : `ConsentKind` 40 `CONSENT_ANDROID_DEVICE` pris, 41–49 réserve de J12l ; aucun champ de
message partagé (`ProjectSettings`, `Status`, `Error`) ; aucune migration. Les messages créés par J12l
(`EmulatorAct`, `EmulatorResult`, `EmulatorChanged`, `EmulatorFrame`…) ont leurs champs et variantes au seul J12l,
sauf la section `// J12m` réservée à J12m.

**Codes d'erreur de J12l** (§5.25 ; sortie 1 sauf mention) : `emulator_unavailable`, `idb_missing`,
`rotation_unavailable`, `device_leased`, `device_approval_required` (3). Réutilisés : `outside_workspace` (J9a),
`invalid_argument`, `not_found`, `confirmation_required` (3, J8a).

## Lignes de docs/features.md

La tâche qui coche est la **tâche 14** (dernière du plan). Une note déjà posée par un plan amont est **complétée**,
jamais effacée.

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 488 `emulator list|attach|…` (+ verbes cachés) | T13 | T14 `[x]` « verbes et verbes cachés d'Orca, coordonnées 0–1, `exec` (J12l) » |
| 719 panneau simulateur et émulateur | T2–T11 | T14 `[x]` « simulateur par `simctl` et `idb`, Android par `scrcpy-server` livré et vérifié ; image, touches, saisie, rotation Android (iOS : menu du Simulateur, R47), `logcat`, arbre (J12l) » |
| 526 hôtes d'appareils par SSH, Simlock, flux vers tout client | T12 (baux, groupes), T6 et T9 (flux vers tout client local) ; hôtes SSH : J12m | T14 `[~]` « baux par espace et groupes (Simlock), flux vers tout client local (J12l) ; appareils d'un hôte par SSH : J12m » |
| 723 guide de mise en place | T13 (lignes des émulateurs) | T14 `[x]` si J12k a fusionné ses lignes, sinon complète la note (« émulateurs : J12l ») et reste `[~]` |
| 427 skills livrées d'Orca | T13 (`nyris-emulator`) | T14 complète la note (« `nyris-emulator` (J12l) ») ; `[x]` si toutes les skills de la ligne sont livrées |

J12l n'écrit aucune ligne de report (§8 : aucun report [J12l]) ; l. 667 (téléphone) est servie par J12n et J12o.

## Carte du parallélisme

Ordre : **1 → (voie I : 2 → 3 ∥ voie A : 4 → 5 → 6 → 7) → (voie D : 8 → 9 ∥ voie S : 10 → 11) → 12 → 13 → 14.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{emulator.proto,daemon.proto,cli.proto,browser.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,emulator/mod.rs}`, `crates/nyris-cli/src/output.rs` |
| 2 | **I** (iOS) | 2, 3 | `crates/nyris-daemon/src/emulator/{tools.rs,sessions.rs,ios.rs,idb.rs}`, `crates/nyris-keyboard/src/hid.rs`, `crates/nyris-daemon/tests/{support/fake_emulator.rs,emulator.rs}` |
| 2 | **A** (Android) | 4–7 | `crates/nyris-daemon/src/emulator/{android.rs,avd.rs,scrcpy.rs,tunnel.rs,scrcpy_control.rs,screencap.rs}`, `crates/nyris-daemon/assets/scrcpy/*`, `crates/nyris-daemon/tests/fixtures/emulator/*` |
| 3 | **D** (app) | 8, 9 | `crates/nyris-app/{Cargo.toml,src/emulator/**,src/view_slot.rs,src/app_command.rs,src/commands.rs,src/main.rs}` |
| 3 | **S** (démon) | 10, 11 | `crates/nyris-daemon/src/emulator/{logcat.rs,tree.rs,apps.rs,media.rs}` |
| 4 | seule | 12 | `crates/nyris-daemon/src/emulator/{leases.rs,grants.rs,sessions.rs}`, `crates/nyris-daemon/src/consent_cards.rs`, `crates/nyris-app/src/consent_cards.rs` |
| 5 | seule | 13, 14 | `crates/nyris-cli/{src/emulator.rs,src/main.rs,src/agent_context.rs,tests/emulator.rs}`, `crates/nyris-runtime/{skills/nyris-emulator/SKILL.md,src/bundled_skills.rs}`, `crates/nyris-app/src/setup_guide.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `.github/workflows/ci.yml` |

- **Un agent lourd en pratique** : J12k tourne en parallèle de J12l avec son propre agent lourd ; les voies internes
  (I ∥ A, D ∥ S) ne tournent ensemble que si J12k est en pause. En série, l'ordre 1 à 14 vaut tel quel.
- **Fichiers partagés entre voies** : `crates/nyris-daemon/src/emulator/{mod.rs,sessions.rs}` (I et A ajoutent leur
  plateforme ; S ses verbes) et `crates/nyris-daemon/tests/support/fake_emulator.rs` (I : `xcrun`, `idb` ; A : `adb`,
  `emulator`, faux serveur `scrcpy`). Règle de J6 : chaque voie n'ajoute que ses bras et sa branche de `argv[0]` ; le
  second fusionné garde les lignes des deux.
- **Plan parallèle J12k** : fichiers communs `proto/nyris/v1/daemon.proto` (J12k n'y touche pas),
  `crates/nyris-daemon/src/server.rs` (J12k : `CAP_COMPUTER` sur trois OS ; J12l : bras 351–353, `CAP_EMULATOR`),
  `crates/nyris-protocol/src/lib.rs`, `crates/nyris-app/src/{setup_guide.rs,commands.rs}`, `Cargo.toml`,
  `Cargo.lock`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `.github/workflows/ci.yml` (jobs disjoints). Le second
  fusionné des deux garde les lignes des deux.

**Fichiers que J12l crée :**
- protocole : `proto/nyris/v1/emulator.proto` ;
- démon : `crates/nyris-daemon/src/emulator/{mod.rs,tools.rs,sessions.rs,ios.rs,idb.rs,android.rs,avd.rs,scrcpy.rs,
  tunnel.rs,scrcpy_control.rs,screencap.rs,logcat.rs,tree.rs,apps.rs,media.rs,leases.rs,grants.rs}`,
  `crates/nyris-daemon/assets/scrcpy/{scrcpy-server,VERSION,SHA256,NOTICE,LICENSE}` (fournis, écart 3),
  `crates/nyris-daemon/tests/{emulator.rs,emulator_live.rs}`, `crates/nyris-daemon/tests/support/fake_emulator.rs`,
  `crates/nyris-daemon/tests/fixtures/emulator/{blue-320x240.h264,simctl-devices.json,adb-devices.txt,
  uiautomator.xml,describe-all.json}` ;
- clavier : `crates/nyris-keyboard/src/hid.rs` ;
- app : `crates/nyris-app/src/emulator/{mod.rs,leaf.rs,decode.rs,decode_macos.rs,decode_windows.rs,decode_linux.rs,
  input.rs,bar.rs,logcat.rs,tree.rs}` ;
- CLI : `crates/nyris-cli/src/emulator.rs`, `crates/nyris-cli/tests/emulator.rs` ;
- skill : `crates/nyris-runtime/skills/nyris-emulator/SKILL.md`.

## Global Constraints

Celles de J12a valent toutes ; voici, **mot pour mot entre guillemets**, ce que la spec dit de ce qui touche J12l.

**Protocole et données**
- Numéros : la table ci-dessus, « fixés par le coordinateur ; J12 n'en sort pas ». « **Protocole additif**, derrière
  une capacité par sous-plan du démon » ; « Sans la capacité, l'app masque la page et la CLI refuse avec la phrase de
  J8a ». « une requête par domaine et par sens, dont le message porte un `oneof op` des opérations » (R1).
- « Flux : images de l'onglet, `pdf` et `logcat`, images d'émulateur passent par `StreamData` (même voie que le
  terminal, trames de 16 Mio au plus) » ; « les images de navigateur et d'émulateur sont découpées en trames
  `StreamData` de 256 Kio au plus, entrelacées avec les terminaux, qui passent en priorité dans la file d'envoi de la
  connexion ».
- « Une seule migration pour tout J12, écrite en entier par J12a : les plans suivants n'ajoutent aucune table ni
  colonne » (écart 5). Écritures sous la `WriteGate` : `emulator_act` (bail, accords, installation).

**Pont et appareils** (§5.20)
- « **Pont dans le démon** (`daemon::emulator`), sessions rattachées à un espace ; feuille `emulator` dans un panneau à
  côté de l'agent (`view_slot.rs`). »
- R9 : « `xcrun simctl` pour le cycle de vie, `idb` et `idb_companion` (Meta, MIT) pour l'image MJPEG, les touches, le
  texte et l'arbre, s'ils sont installés ; sinon captures `simctl io screenshot` à 2 images/s, lecture seule, avec le
  guide ». « Un simulateur démarré par Nyris tourne sans fenêtre ; Nyris n'éteint que ceux qu'il a démarrés. »
- R47 : « pas de rotation iOS : le bouton est masqué, un bandeau dit « Rotation : menu Appareil du Simulateur »,
  `emulator rotate` sur iOS sort avec 1 (`rotation_unavailable`) ».
- R10 : « `adb` plus `scrcpy-server` (Apache-2.0) livré avec Nyris, version épinglée, SHA-256 vérifié avant chaque
  `adb push` ; jamais téléchargé ».
- R48 : « `tunnel_forward=false` (le défaut de scrcpy) : `adb reverse localabstract:scrcpy_<scid> tcp:<port>`, port
  local aléatoire (jamais 27183), `scid` aléatoire de 31 bits ; c'est Nyris qui écoute, n'accepte qu'exactement deux
  connexions venues de l'appareil et vérifie leur en-tête (`audio=false`, ordre vidéo puis commandes) ; `adb forward`
  seulement en repli (`reverse` refusé), avec vérification de l'en-tête à la première connexion ; à la moindre
  différence, session abandonnée, serveur tué, tunnel retiré ».
- R33 : « H.264 par VideoToolbox sous macOS, par le décodeur de Media Foundation sous Windows, par `openh264` compilé
  depuis les sources sous Linux ; MJPEG d'`idb` par `zune-jpeg` ; le démon ne décode rien, il relaie (8 Mbit/s au plus
  par session) ; décodeur de Media Foundation absent (Windows N, Server sans Media Feature Pack) → repli
  `screencap` ». §10 Q2 : « compiler `openh264` sous une feature `h264-openh264` active par défaut sous Linux, et le
  dire dans les notices ; si une distribution commerciale arrive, couper la feature (repli `screencap`, R33) ».
- « **Panneau** : image au rapport de l'appareil ; clic = touche, glisser = geste, molette = défilement, ⌥-glisser =
  pincer ; frappe transmise (disposition du §5.18 pour le simulateur) ; barre : rotation (Android), boutons, capture,
  enregistrement (§5.8), Logcat, Arbre ; plusieurs panneaux pour plusieurs appareils. »
- « **Baux par espace** (« Simlock », l. 526) : un appareil est loué à un espace à l'attache (`emulator_leases`) ; un
  autre espace reçoit `device_leased` avec l'espace qui le tient ; groupes (« iPhone 16 × 3 ») dont chaque espace
  reçoit un membre libre, clonés à la demande ; bail rendu au détachement, à la fermeture de l'espace, ou après 30 min
  sans session. »
- R49 : « simulateur et AVD pilotés par l'agent de l'espace sans accord ; un appareil Android physique demande une
  carte par appareil (`device_approval_required`, `emulator_device_grants`) ».
- « **CLI** (l. 488) : `nyris emulator list|attach|tap|type|gesture|button|rotate|exec|kill`, cachées
  `devices|launch|install|logcat|ax|permissions|shutdown` ; coordonnées de 0 à 1 ; `--device`, `--emulator`,
  `--workspace` ; `exec` lit une ligne des mêmes verbes. Arbre et `logcat` encadrés « Contenu non fiable ». »
- Processus : « `daemon::spawn::isolated` […] réutilisée par l'aide, les workers et les ponts » : `xcrun`, `idb`,
  `idb_companion`, `adb`, `emulator`, `ffmpeg` sont tous lancés par elle (environnement par liste blanche ; aucune
  variable `NYRIS_*` ; aucun descripteur hérité hors des stdio demandés) ; chaque argument par `Command::arg`, jamais
  un shell local.

**Consentement et texte non fiable** : « piloter un appareil Android physique | carte par appareil (R49) » ; « texte
de page, d'app, d'arbre d'appareil, de MCP App rendu à un agent | encadré « Contenu non fiable » » ; R13 pour la carte
(« ne prend jamais le focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage, et « Toujours » demande un
clic ») ; « Tout consentement demandé par un agent sort avec 3 » avec `Error.consent_id`.

**Secrets** : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal […] ; les
tests utilisent des valeurs factices nommées `factice-…` » ; `skip_debug` de `EmulatorAct` (§3) avec un `Debug` écrit
à la main (texte de `type` et `paste` → `<n octets>`) ; le texte d'un agent passe à l'appareil par `idb ui text` ou
`INJECT_TEXT`, jamais par un journal ni un fichier.

**Accessibilité** (R54) : « la feuille `browser` expose à AccessKit le titre, l'URL et un résumé […] Même règle pour
l'émulateur » : nom de l'appareil, état, résumé de l'arbre.

**Atelier** (R40) : graphite `#0e0f11`, ambre `#e0a458` réservé au focus, au non-lu, à un setup en cours et à la
ligne de dépôt ; la carte d'accord est neutre ; textes d'interface en français ; tailles par `zoom::scaled` ; barre du
panneau de 28 px avant zoom (densité Atelier), icônes Lucide.

**Dépendances et licences** : aucun crate hors de ceux que la spec nomme (§3 : `openh264`, `openh264-sys2`,
`objc2-video-toolbox`, `objc2-core-media`, features de `windows` 0.62.2) ou déjà au lock à la même version ; un crate
neuf est récupéré par cargo à sa tâche (seule sortie réseau permise, celle de la construction ; sans accès : arrêt et
rapport) ; licences contrôlées par `nice -n 10 cargo tree -p nyris-app -e normal --prefix none --format '{p} {l}'
--target <triple> | sort -u` ; pas de GPL ; LGPL seulement en liaison dynamique et signalée (aucune ici).
`scrcpy-server` (Apache-2.0) et `NOTICE` dans `THIRD_PARTY_NOTICES.md` ; `openh264` compilé par nous, sans la licence
de brevets de Cisco : dit dans les notices (§10 Q2).

**Machine et tests**
- Au plus deux agents lourds (J12k compte) ; `uptime` avant une construction lourde ; `nice -n 10 cargo … -j 3` ;
  tests `-- --test-threads=3`.
- Les **faux outils** (`nyris-fake-emulator`, en tête du `PATH` des tests par des liens nommés `xcrun`, `idb`,
  `idb_companion`, `adb`, `emulator`) servent partout ; simulateurs, AVD et appareils réels seulement derrière la
  feature `live-engines` (CI macOS pour iOS une fois par jour, CI Linux avec KVM pour Android, §10 Q3) en
  `--test-threads=1` : `nice -n 10 cargo test -j 3 -p nyris-daemon --features live-engines --test emulator_live --
  --test-threads=1`. Aucun implémenteur ne lance `simctl`, `adb` ni `idb` réels sur sa machine.
- **Pas de `sleep` fixe** (attente par `until` à échéance ; horloge simulée par `tokio::time::pause` et `advance` pour
  les 2 images/s, les 30 min de bail, les 120 s de démarrage d'un AVD) ; **aucune commande réseau** (le faux `adb`
  parle au démon sur `127.0.0.1` seulement).
- **Portes** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (construit aussi `nyris-fake-emulator`)
  ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10
  cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check` ; sous macOS `cargo xtask
  check-tcc` (J12j : le démon dépend désormais de `nyris-keyboard`, l'app de VideoToolbox) ; **porte Windows** du
  démon (faux compilateur C de J9a, puis `nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon
  --all-targets -- -D warnings`) et, aux tâches 8 et 9, `clippy` de `nyris-app` pour cette cible (cible absente → noté
  au rapport, la CI Windows reste le filet).
- Commits : `git add <fichiers nommés>`, message en français, lignes d'attribution du dispatch ; jamais `git add -A`.

## Review Focus

1. **Un intrus sur le port de `scrcpy`** : un processus local se connecte au port d'écoute de Nyris avant l'appareil,
   envoie un faux nom d'appareil, ouvre la connexion de commandes avant la vidéo, ou une troisième connexion arrive ;
   `adb reverse` refusé et un intrus sur le port de `adb forward` : session abandonnée, serveur tué, tunnel retiré
   (`reverse --remove` ou `forward --remove`), jamais une image servie ni une commande acceptée ; port jamais 27183.
   → tâche 6 (`scrcpy_header_mismatch_aborts`, `third_connection_aborts`, `forward_fallback_checks_header`,
   `port_never_27183`).
2. **Un `scrcpy-server` altéré** : fichier livré modifié d'un octet, remplacé entre la vérification et le `push`, lien
   symbolique : jamais poussé ; la vérification porte sur les octets envoyés. → tâche 5 (`scrcpy_hash_checked_on_push`,
   `scrcpy_never_downloaded`).
3. **Le téléphone de l'humain piloté sans lui** : appareil physique branché dont la série ressemble à `emulator-5554`
   mais sans `ro.kernel.qemu`, accord forgé pour une autre série, carte répondue par la CLI d'un agent : carte
   « Claude veut piloter <modèle> », sortie 3 ; rien sans réponse de l'humain. → tâche 4 (`physical_by_qemu_prop`),
   tâche 12 (`physical_android_needs_card`).
4. **Deux espaces sur un appareil** : l'espace B vise l'iPhone loué par A, le groupe « iPhone 16 × 3 » plein, A ferme
   pendant que B attend, bail oublié 30 min : `device_leased` (nom de l'espace A), clone à la demande, bail rendu. →
   tâche 12 (`device_leased_other_workspace`, `group_clone_on_demand`, `lease_expires_30min`,
   `lease_released_on_close`).
5. **Le presse-papiers et le texte** : un agent qui `type` `factice-motdepasse`, un message `CLIPBOARD` venu de
   l'appareil, un `paste` envoyé par la CLI d'un agent : l'agent passe par `INJECT_TEXT` ou `idb ui text`, jamais par
   `SET_CLIPBOARD` ; le presse-papiers de l'appareil n'arrive jamais sur le Mac ; aucun texte dans un journal. → tâche
   7 (`no_clipboard_autosync`, `agent_text_not_clipboard`), tâche 3 (`idb_text_as_arg`).
6. **Une commande d'appareil injectée** : paquet `com.x; rm -rf /`, URL `javascript:` ou `file:///`, fichier `.apk`
   hors de l'espace par `../`, permission avec espace : refus avant tout appel d'outil. → tâche 11
   (`package_name_validated`, `openurl_validated`, `install_outside_workspace`).

---

### Task 1 : contrat `emulator.proto`, capacité `emulator.v1`, `AppCommand` 36, `ConsentKind` 40, codes (seule)

**Files :** Create `proto/nyris/v1/emulator.proto`, `crates/nyris-daemon/src/emulator/mod.rs` ; Modify
`proto/nyris/v1/{daemon.proto,cli.proto,browser.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-cli/src/output.rs`
(J8a) ; Test : `#[cfg(test)]` de `crates/nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`.

**Interfaces :**
- Consumes : `Caller` (`orchestration.proto`, J10a), `FileRef` (`files.proto`, J9a), `Error` (`worktree.proto`),
  `AppCommand` (`cli.proto`, J8a), `ConsentKind` (`browser.proto`, J12a), `require` du client (J5a), `CAPABILITIES`,
  `dispatch`, `mutates`, `exit_for` (J8a), `skip_debug` de `build.rs`.
- Produces :
  - `emulator.proto` (`syntax = "proto3"; package nyris.v1; import "nyris/v1/orchestration.proto"; import
    "nyris/v1/files.proto";` ; en-tête : capacité `emulator.v1`, crédit Orca, règle des sections ; section vide
    `// J12m (browser.remote.v1)`) ; section `// J12l (emulator.v1)` :
    - `enum EmulatorPlatform { EMULATOR_PLATFORM_UNSPECIFIED = 0; EMULATOR_PLATFORM_IOS = 1; EMULATOR_PLATFORM_ANDROID =
      2; }` ; `EmulatorDevice { string key = 1; EmulatorPlatform platform = 2; string name = 3; string model = 4; string
      os_version = 5; string state = 6; bool physical = 7; bool started_by_nyris = 8; string leased_by = 9; string
      leased_by_name = 10; string group = 11; bool can_drive = 12; string limits = 13; }` (`key` : UDID ou série ;
      `state` : `shutdown`, `booting`, `booted`, `offline`, `unauthorized` ; `limits` : « Installer idb pour piloter ») ;
    - `EmulatorList { Caller caller = 1; string workspace_id = 2; bool include_avds = 3; }` ; `EmulatorDevices {
      repeated EmulatorDevice devices = 1; repeated string avds = 2; repeated string missing_tools = 3; }` ;
    - verbes : `EmulatorAttach { string group = 1; bool boot = 2; string avd = 3; }`, `EmulatorTap { float x = 1; float
      y = 2; }` (0–1), `EmulatorType { string text = 1; }`, `EmulatorGesturePoint { string type = 1; float x = 2; float
      y = 3; uint32 pointer = 4; uint32 delay_ms = 5; }` (`type` : `begin`, `move`, `end`), `EmulatorGesture { repeated
      EmulatorGesturePoint points = 1; }`, `EmulatorButton { string name = 1; }` (`home`, `back`, `recents`, `power`,
      `lock`, `siri`), `EmulatorRotate { string orientation = 1; }` (`portrait`, `landscape_left`, `landscape_right`,
      `portrait_upside_down`), `EmulatorInstall { FileRef file = 1; }`, `EmulatorLaunch { string app = 1; }`,
      `EmulatorPermission { string app = 1; string permission = 2; bool grant = 3; }`, `EmulatorOpenUrl { string url =
      1; }`, `EmulatorLogcat { string package = 1; string level = 2; }`, `EmulatorKey { string key = 1; bool down = 2;
      bool up = 3; uint32 meta = 4; }`, `EmulatorScroll { float x = 1; float y = 2; float dx = 3; float dy = 4; }`,
      `EmulatorRecord { bool start = 1; bool export_mp4 = 2; string id = 3; }`, `EmulatorGrantOp { bool list = 1;
      string revoke = 2; }`, `EmulatorGroup { string name = 1; EmulatorPlatform platform = 2; string device_type = 3;
      uint32 count = 4; bool remove = 5; }`, `EmulatorLeaseOp { bool list = 1; string release = 2; }` ;
    - `EmulatorAct { Caller caller = 1; string device_key = 2; string workspace_id = 3; oneof verb { EmulatorAttach
      attach = 10; bool detach = 11; EmulatorTap tap = 12; EmulatorType type = 13; EmulatorGesture gesture = 14;
      EmulatorButton button = 15; EmulatorRotate rotate = 16; EmulatorInstall install = 17; EmulatorLaunch launch = 18;
      EmulatorPermission permissions = 19; EmulatorOpenUrl open_url = 20; EmulatorLogcat logcat = 21; bool ax = 22; bool
      shutdown = 23; EmulatorLeaseOp lease = 24; EmulatorKey key = 25; EmulatorScroll scroll = 26; string paste = 27;
      bool capture = 28; EmulatorRecord record = 29; EmulatorGrantOp grant = 30; bool kill = 31; string appearance = 32;
      bool status_bar = 33; bool shake = 34; EmulatorGroup group = 35; } }` (`paste` : humain seulement ;
      `appearance` : `dark`, `light`) ;
    - `EmulatorView { Caller caller = 1; string device_key = 2; uint32 width = 3; uint32 height = 4; bool close = 5;
      uint64 stream_id = 6; bool accept_h264 = 7; }` (`close` avec `stream_id` : ferme le flux ; `accept_h264` faux →
      images PNG par `screencap` sous Android, R33) ;
    - `EmulatorSession { string session_id = 1; EmulatorDevice device = 2; uint32 width = 3; uint32 height = 4; string
      video = 5; bool read_only = 6; string workspace_id = 7; }` (`video` : `h264`, `mjpeg`, `png`) ;
      `EmulatorViewOpened { uint64 stream_id = 1; string video = 2; uint32 width = 3; uint32 height = 4; bool read_only
      = 5; }` ;
    - contenu de `StreamData.data` d'un flux d'appareil : `EmulatorVideoConfig { bytes sps = 1; bytes pps = 2; uint32
      width = 3; uint32 height = 4; }` ; `EmulatorFrame { oneof item { EmulatorVideoConfig config = 1; bytes h264 = 2;
      bytes jpeg = 3; bytes png = 4; uint32 quarter_turns = 5; string ended = 6; } int64 pts_us = 7; bool keyframe = 8;
      int64 captured_at_ms = 9; }` ; d'un flux `logcat` : `EmulatorLogLines { repeated string lines = 1; }` ; d'une
      capture pour la CLI : octets PNG bruts en morceaux de 4 Mio ;
    - `EmulatorActionResult { string output = 1; string untrusted_source = 2; uint64 stream_id = 3; string path = 4; }`
      (`output` : 4 Kio au plus ; `path` : fichier écrit par le démon dans `<NYRIS_HOME>/emulator/`) ; `EmulatorAx {
      string tree_text = 1; string untrusted_source = 2; uint32 nodes = 3; }` ; `EmulatorLease { string device_key = 1;
      string workspace_id = 2; string group = 3; int64 leased_at_ms = 4; int64 last_session_ms = 5; }` ;
      `EmulatorLeases { repeated EmulatorLease leases = 1; repeated EmulatorGroup groups = 2; }` ;
      `EmulatorDeviceGrant { string device_key = 1; string model = 2; string scope = 3; int64 granted_at_ms = 4; }` ;
      `EmulatorDeviceGrants { repeated EmulatorDeviceGrant grants = 1; }` ;
    - `EmulatorResult { oneof result { EmulatorDevices devices = 1; EmulatorSession session = 2; EmulatorViewOpened
      view = 3; EmulatorActionResult action = 4; EmulatorAx ax = 5; EmulatorLeases leases = 6; EmulatorDeviceGrants
      grants = 7; } }` ;
    - `EmulatorChanged { oneof kind { bool devices = 1; bool leases = 2; EmulatorSessionsChanged sessions = 3; } }` ;
      `EmulatorSessionsChanged { string workspace_id = 1; repeated EmulatorSession sessions = 2; }`.
  - `daemon.proto` : `import "nyris/v1/emulator.proto";` ; `Request` 351 `EmulatorList emulator_list`, 352
    `EmulatorAct emulator_act`, 353 `EmulatorView emulator_view` ; `Response` 169 `EmulatorResult emulator_result` ;
    `Event` 60 `EmulatorChanged emulator_changed`.
  - `cli.proto` (J8a) : `import "nyris/v1/emulator.proto";` ; `AppCommand.kind` gagne `EmulatorShow emulator_show =
    36;` sous un commentaire `// J12l` ; `EmulatorShow { string device_key = 1; string workspace_id = 2; string
    session_id = 3; }`.
  - `browser.proto` (section J12a, commentaire de plage J12l) : `CONSENT_ANDROID_DEVICE = 40` (41–49 réserve).
  - `nyris-protocol` : `pub const CAP_EMULATOR: &str = "emulator.v1";` ; `build.rs` compile `emulator.proto` ;
    `skip_debug` de `.nyris.v1.EmulatorAct`, `.nyris.v1.EmulatorType` avec `Debug` écrit à la main.
  - `client.rs` : `emulator_list(&self, req: v1::EmulatorList) -> Result<v1::EmulatorDevices, ClientError>`,
    `emulator_act(&self, req: v1::EmulatorAct) -> Result<v1::EmulatorResult, _>`, `emulator_view(&self, req:
    v1::EmulatorView) -> Result<v1::EmulatorViewOpened, _>`, chacune `require(CAP_EMULATOR)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_EMULATOR` (toujours ; les outils manquants sortent par
    `missing_tools`) ; bras 351–353 « not yet » jusqu'à leur tâche ; `mutates()` gagne `EmulatorAct` (sauf `ax`,
    `logcat`, `capture`, `lease.list`, `grant.list`, filtrés dans le bras).
  - `output.rs` (J8a) : `exit_for` → 3 pour `device_approval_required` ; 1 pour `emulator_unavailable`, `idb_missing`,
    `rotation_unavailable`, `device_leased`.
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; pour chaque nom repris (« Spec »
  de l'en-tête : `daemon::spawn::isolated`, `IsolatedSpec`, `StdioMode`, `base_env`, `Actor`, API du magasin
  `consent_cards.rs`, `ConsentKind`, `ConsentChoice`, flux `StreamData` et découpe de 256 Kio de J12a ou J12b,
  `nyris_keyboard::{us, keystrokes, named_key}`, `FrameSlot`, `Decoded`, `decode_jpeg`, `DecodeStats`, `VtDecoder`,
  `consent_cards.rs`/`card_text` de l'app, `setup_guide.rs`/`SetupLine`, `ffmpeg_args`, `files::guard`, `FileRef`,
  `AppCommand`, `app_command.rs`, `exit_for`, `agent_context.rs`, `wrap_untrusted_as`, `BUNDLED`, fin de session de
  J6, fermeture d'un espace de J3, versions de `objc2-video-toolbox` et `objc2-core-media` prises par J12b), `grep -rn`
  dans `crates/` et `proto/` → nom et chemin réels ; un nom changé est corrigé **dans ce plan** (et signalé) ; un
  manque arrête la tâche. `grep -nE "= (35[1-3]);"`, `= 169;`, `= 60;` dans les `oneof` de `daemon.proto`, `= 36;`
  dans `AppCommand`, `= 4[0-9];` dans `ConsentKind` → libres (sinon : règle de la table). Tables et colonnes réelles
  de `emulator_groups`, `emulator_leases`, `emulator_device_grants` dans `0017_browser.sql` (écart 5).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `emulator_messages_roundtrip` (`EmulatorAct { gesture }` à trois points, `EmulatorFrame {
    config }`, `EmulatorResult { session }`, `AppCommand { emulator_show }` → identiques) ; `emulator_debug_hides_text`
    (`EmulatorAct { type: "factice-motdepasse" }` et `{ paste: … }` → absents du `Debug`) ; `j12l_numbers`
    (descripteurs : `Request` 351–353, `Response` 169, `Event` 60, `AppCommand` 36, `ConsentKind` 40 aux noms de la
    table).
  - `client.rs` : `emulator_methods_need_cap`.
  - `server.rs` : `hello_ack_announces_emulator` ; `emulator_writes_go_through_gate` (`attach` vrai ; `ax` faux).
  - `output.rs` : `j12l_exit_codes` (`device_approval_required` → 3 ; `device_leased`, `rotation_unavailable` → 1).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 emulator_ j12l_ hello_ack_announces_emulator` → FAIL.
- [ ] **Step 3 : implémenter** le proto, la constante, `build.rs`, le `Debug`, les méthodes, les bras « not yet »,
  `mutates`, `exit_for`.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : contrat emulator.v1, AppCommand emulator_show, carte d'appareil ».

### Task 2 : outils, faux outils, sessions ; iOS : inventaire et cycle de vie par `simctl` (voie I)

**Files :** Create `crates/nyris-daemon/src/emulator/{tools.rs,sessions.rs,ios.rs}`,
`crates/nyris-daemon/tests/support/fake_emulator.rs`, `crates/nyris-daemon/tests/emulator.rs`,
`crates/nyris-daemon/tests/fixtures/emulator/simctl-devices.json` ; Modify `crates/nyris-daemon/{Cargo.toml,
src/emulator/mod.rs,src/server.rs}` (`[[bin]] nyris-fake-emulator`, `test = false`) ; Test : `#[cfg(test)]` de
`tools.rs`, `ios.rs`, `sessions.rs`, `tests/emulator.rs`.

**Interfaces :**
- Consumes : `daemon::spawn::isolated` et `base_env` (J12a), `Actor` (J12a), espaces (J3 : `Db::workspace`).
- Produces :
  - `tools.rs` : `pub(crate) struct Tools { pub xcrun: Option<PathBuf>, pub idb: Option<PathBuf>, pub idb_companion:
    Option<PathBuf>, pub adb: Option<PathBuf>, pub emulator: Option<PathBuf>, pub sdk: Option<PathBuf>, pub ffmpeg:
    Option<PathBuf> }` ; `pub(crate) fn locate(os: Os, env: &dyn Fn(&str) -> Option<OsString>, exists: &dyn Fn(&Path)
    -> bool) -> Tools` (pur ; iOS seulement sous macOS ; `PATH` de connexion de J2, puis `/opt/homebrew/bin`,
    `/usr/local/bin` pour `idb`) ; relu toutes les 30 s au plus ; `pub(crate) async fn run(tool: &Path, args:
    &[OsString], stdin: Option<&[u8]>, timeout: Duration) -> Result<Output, v1::Error>` (commande courte par
    `spawn::isolated`, sortie bornée à 16 Mio, échéance) ; `pub(crate) fn durable(tool: &Path, args: &[OsString],
    stdout: StdioMode) -> io::Result<IsolatedChild>`.
  - `ios.rs` : `pub(crate) fn parse_devices(json: &str) -> Vec<v1::EmulatorDevice>` (pur : `xcrun simctl list -j
    devices`, appareils `isAvailable` seulement) ; `boot(udid)` (`simctl boot`, **sans** ouvrir Simulator.app, ni
    `open -a Simulator`) ; `shutdown(udid)` (seulement si `started_by_nyris`) ; `clone(udid, name)` ; `install`,
    `launch`, `openurl`, `privacy grant|revoke`, `ui appearance`, `status_bar override`, `pbcopy` (branchés en tâches 3
    et 11).
  - `sessions.rs` : `pub(crate) struct Sessions` (mémoire : `session_id` → appareil, espace, acteur, flux, outils
    vivants) ; `pub(crate) fn attach(&self, state, actor: &Actor, device: &str, workspace_id: &str) ->
    Result<v1::EmulatorSession, v1::Error>` (espace de l'agent par l'ascendance du pair, J12a ; un humain donne
    `workspace_id`) ; `detach`, `kill` (outils vivants tués, simulateur éteint s'il est à Nyris) ;
    `EmulatorChanged { sessions }` ; un agent attaché depuis un terminal → `AppCommand.emulator_show` (36) relayé à
    l'app de l'espace, **sans voler le focus** (J8 §5.4).
  - bras `emulator_list` (iOS ; `missing_tools` : `xcrun`, `idb`) ; `attach` sans `xcrun` ni `adb` →
    `emulator_unavailable` « Aucun outil d'émulateur trouvé : voir Mise en place ».
  - faux outils (`tests/support/fake_emulator.rs`, en-tête « faux outils de test, jamais livrés ») : nom pris de
    `argv[0]` ; état JSON dans `$HOME/fake-emulator/state.json` (le `HOME` temporaire du test) ; journal des appels
    (`argv` sans les textes : longueur seule pour `ui text` et `pbcopy`) dans `$HOME/fake-emulator/calls.log` ;
    `xcrun simctl list -j devices|boot|shutdown|clone|install|launch|openurl|privacy|ui|status_bar|io screenshot|
    pbcopy`.
- [ ] **Step 1 : tests rouges** : `tools_locate_per_os` ; `simctl_json_parse` (sortie de Xcode en fichier de test,
  appareils indisponibles écartés) ; `shutdown_only_ours` ; `simulator_app_not_opened` (aucun appel à `open`) ;
  `emulator_list_no_tools` (`missing_tools` complet, aucun appareil) ; `agent_attach_sends_emulator_show` (connexion
  d'app de test : `AppCommand.emulator_show` reçu, focus non demandé) ; `children_env_whitelist` (journal du faux
  outil : aucune variable `NYRIS_*`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 tools_locate simctl_json shutdown_only
  simulator_app_not emulator_list_no agent_attach_sends children_env_whitelist` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : outils, sessions, simulateurs iOS par simctl ».

### Task 3 : iOS — image, saisie et arbre par `idb` ; repli lecture seule (R9) ; pas de rotation (R47) ; texte U.S. (voie I)

**Files :** Create `crates/nyris-daemon/src/emulator/idb.rs`, `crates/nyris-keyboard/src/hid.rs` ; Modify
`crates/nyris-daemon/{Cargo.toml,src/emulator/{ios.rs,sessions.rs,mod.rs},src/server.rs,tests/support/
fake_emulator.rs}`, `crates/nyris-keyboard/src/lib.rs` ; Test : `#[cfg(test)]` de `idb.rs`, `hid.rs`,
`tests/emulator.rs`, `tests/emulator_live.rs` (`#![cfg(feature = "live-engines")]`).

**Interfaces :**
- Consumes : `Tools::durable` (tâche 2), `nyris_keyboard::{us, keystrokes, named_key}` (J12j T11), `zune-jpeg`
  (découpe seulement ; le démon ne décode rien).
- Produces :
  - `idb.rs` (en-tête : formes d'Orca `mjpeg-frame-parser.ts`, `emulator-text-input-plan.ts`) : `pub(crate) fn
    split_mjpeg(buf: &mut BytesMut) -> Vec<Bytes>` (pur : marqueurs SOI/EOI, JPEG coupé entre deux lectures gardé) ;
    `idb_companion --udid <udid>` durable (un par simulateur piloté, arrêté au détachement) ; `idb video-stream --udid
    <udid> --format mjpeg --fps 30` durable → `EmulatorFrame.jpeg` ; `ui tap x y`, `ui swipe`, `ui text <t>`
    (argument passé par `Command::arg`, jamais un shell ; texte jamais journalisé), `ui button HOME|LOCK|SIDE_BUTTON|
    SIRI`, `ui key <usage HID>`, `ui describe-all` (tâche 10) ; coordonnées 0–1 converties en points de l'écran ;
    `pub(crate) enum TextPlan { Keys, Paste { text: String, enters: usize } }` ; `pub(crate) fn plan_text(text: &str) ->
    TextPlan` (pur : tout caractère tapable par `us()` → `Keys` (`idb ui text`) ; sinon le texte sans ses fins de ligne
    par le presse-papiers **du simulateur** (`simctl pbcopy <udid>` sur stdin, puis ⌘V au simulateur par `ui key`),
    puis une touche Entrée par fin de ligne ; écart 2).
  - `hid.rs` (pur) : `pub fn hid_usage(macos_keycode: u16) -> Option<u16>` (table des usages HID du clavier : `KeyA`
    0x04 … `Return` 0x28, `Escape` 0x29, `Backspace` 0x2A, `Tab` 0x2B, `Space` 0x2C, flèches 0x4F–0x52) ; `pub fn
    named_usage(name: &str) -> Option<u16>`.
  - sans `idb` (ou version incompatible relevée par `idb --version`) : `read_only = true`, `simctl io <udid>
    screenshot --type=png -` deux fois par seconde (horloge du démon) → `EmulatorFrame.png` ; toute saisie →
    `idb_missing` « Installez idb pour piloter : brew install facebook/fb/idb-companion et pipx install fb-idb » ;
    `EmulatorDevice.limits` posé.
  - `rotate` sur iOS → `rotation_unavailable` « Rotation : menu Appareil du Simulateur » (R47) ; `shake` sur iOS →
    `emulator_unavailable` « Secouer : menu Appareil du Simulateur » (aucun verbe public, comme la rotation).
- [ ] **Step 1 : tests rouges** : `mjpeg_split` (flux concaténé, JPEG coupé entre deux lectures) ; `idb_text_as_arg`
  (faux `idb` : texte reçu en un argument, absent du journal du démon et des appels journalisés) ;
  `text_plan_us_or_paste` (`"hello\n"` → `Keys` ; `"café\n"` → `Paste { "café", 1 }`) ; `hid_usage_table` ;
  `idb_missing_read_only` (horloge simulée : `png` deux fois par seconde ; `tap` → `idb_missing`) ;
  `ios_rotate_unavailable` ; `companion_stopped_on_detach` ; `ios_live` (`live-engines`, CI macOS : simulateur iPhone
  démarré sans fenêtre, une image reçue, éteint au détachement).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-keyboard --
  --test-threads=3 mjpeg_split idb_text text_plan hid_usage idb_missing_read_only ios_rotate companion_stopped` →
  FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `cargo xtask check-tcc` (macOS : le démon dépend de `nyris-keyboard`) ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : simulateur piloté par idb, repli lecture seule, pas de rotation iOS ».

### Task 4 : Android — SDK, inventaire, AVD sans fenêtre, appareils physiques (voie A)

**Files :** Create `crates/nyris-daemon/src/emulator/{android.rs,avd.rs}`,
`crates/nyris-daemon/tests/fixtures/emulator/adb-devices.txt` ; Modify `crates/nyris-daemon/src/emulator/{tools.rs,
mod.rs}`, `crates/nyris-daemon/tests/support/fake_emulator.rs` ; Test : `#[cfg(test)]` de `android.rs`, `avd.rs`,
`tests/emulator.rs`.

**Interfaces :**
- Consumes : `Tools`, `run`, `durable` (tâche 2).
- Produces :
  - `tools.rs` : SDK par `ANDROID_HOME`, `ANDROID_SDK_ROOT`, puis `~/Library/Android/sdk` (macOS),
    `%LOCALAPPDATA%\Android\Sdk` (Windows), `~/Android/Sdk` (Linux) ; `adb` = `<sdk>/platform-tools/adb`, `emulator` =
    `<sdk>/emulator/emulator` (en-tête : Orca `android-sdk-discovery.ts`).
  - `android.rs` : `pub(crate) fn parse_adb_devices(out: &str) -> Vec<v1::EmulatorDevice>` (pur : `adb devices -l` ;
    états `device`, `offline`, `unauthorized` ; `model:`, `transport_id:`) ; `pub(crate) async fn physical(serial) ->
    bool` (vrai sauf si `adb -s <s> shell getprop ro.kernel.qemu` rend `1` ; la série seule ne prouve rien) ;
    `pub(crate) async fn model(serial) -> String` (`getprop ro.product.model`).
  - `avd.rs` : `pub(crate) fn parse_avds(out: &str) -> Vec<String>` (pur : `emulator -list-avds`) ; démarrage
    `emulator -avd <nom> -no-window -no-audio -no-boot-anim` par `durable` ; attente `adb -s <s> wait-for-device` puis
    `getprop sys.boot_completed` = 1 (échéance 120 s) ; arrêt `adb -s <s> emu kill` seulement si démarré par Nyris.
- [ ] **Step 1 : tests rouges** : `adb_devices_parse` (émulateur, physique USB, `unauthorized`) ;
  `physical_by_qemu_prop` (série `emulator-5554` mais `ro.kernel.qemu` absent → physique) ; `avd_boot_no_window` (faux
  `emulator` : arguments attendus) ; `avd_boot_timeout_120s` (horloge simulée) ; `avd_shutdown_only_ours` ;
  `sdk_locations`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  adb_devices physical_by_qemu avd_boot avd_shutdown sdk_locations` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : SDK Android, appareils, AVD sans fenêtre ».

### Task 5 : `scrcpy-server` livré, vérifié avant chaque `push`, lancé (R10) (voie A)

**Files :** Create `crates/nyris-daemon/src/emulator/scrcpy.rs`, `crates/nyris-daemon/assets/scrcpy/{scrcpy-server,
VERSION,SHA256,NOTICE,LICENSE}` (fournis, écart 3) ; Modify `crates/nyris-daemon/src/emulator/{android.rs,mod.rs}`,
`crates/nyris-daemon/tests/support/fake_emulator.rs` ; Test : `#[cfg(test)]` de `scrcpy.rs`, `tests/emulator.rs`.

**Interfaces :**
- Consumes : `Tools::run` et `durable`, `sha2`, `getrandom`.
- Produces :
  - `scrcpy.rs` (en-tête : version épinglée, `doc/develop.md` de Genymobile lu pour les arguments ; Orca
    `scrcpy-server-deploy.ts` pour la forme, **pas** `scrcpy-server-download.ts`) : `pub(crate) const SERVER_VERSION:
    &str = include_str!("../../assets/scrcpy/VERSION");` ; `pub(crate) const SERVER_SHA256: &str =
    include_str!("../../assets/scrcpy/SHA256");` ; `pub(crate) static SERVER: &[u8] =
    include_bytes!("../../assets/scrcpy/scrcpy-server");` ; `pub(crate) fn verified() -> Result<&'static [u8],
    v1::Error>` (empreinte recalculée sur **les octets qui seront poussés**, à chaque `push` ; différence →
    `emulator_unavailable` « scrcpy-server altéré ») ; push par `adb -s <s> push - /data/local/tmp/nyris-scrcpy-<8 hex
    aléatoires>.jar` depuis stdin (aucun fichier intermédiaire, aucun lien suivi) ; `pub(crate) fn scid() -> u32` (31
    bits aléatoires, jamais 0) ; `pub(crate) fn server_args(scid: u32, max_size: u32, bit_rate: u32, tunnel_forward:
    bool) -> Vec<String>` (pur : `<SERVER_VERSION> scid=<8 hex> tunnel_forward=<bool> audio=false control=true
    clipboard_autosync=false video_codec=h264 max_size=<n> video_bit_rate=<≤ 8 000 000> send_device_meta=true
    send_codec_meta=true send_frame_meta=true send_dummy_byte=<= tunnel_forward> cleanup=true`) ; lancement durable
    `adb -s <s> shell CLASSPATH=<jar> app_process / com.genymobile.scrcpy.Server <args>` (arguments déjà validés,
    aucune donnée d'agent dedans).
- [ ] **Step 0 :** `crates/nyris-daemon/assets/scrcpy/` contient le serveur, `VERSION`, `SHA256`, `NOTICE`, `LICENSE`
  (écart 3) ; `sha256sum scrcpy-server` = `SHA256` ; sinon la tâche s'arrête et le demande.
- [ ] **Step 1 : tests rouges** : `scrcpy_hash_checked_on_push` (octets altérés d'un bit par une fonction de test →
  jamais poussés, faux `adb push` jamais appelé) ; `scrcpy_never_downloaded` (aucune chaîne `http` dans `scrcpy.rs`,
  aucun appel réseau du démon pendant `attach`) ; `server_args_shape` (`audio=false`, `clipboard_autosync=false`,
  `tunnel_forward=false` par défaut, débit ≤ 8 000 000) ; `scid_31_bits` (dix tirages : < 2^31, non nuls, distincts) ;
  `push_from_stdin` (faux `adb` : `push -` et octets reçus égaux à `SERVER`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  scrcpy_hash scrcpy_never server_args scid_31 push_from_stdin` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : scrcpy-server livré et vérifié avant chaque push ».

### Task 6 : tunnel `adb reverse`, connexions gardées (R48), repli `adb forward`, flux H.264 relayé (voie A)

**Files :** Create `crates/nyris-daemon/src/emulator/tunnel.rs`,
`crates/nyris-daemon/tests/fixtures/emulator/blue-320x240.h264` (écart 3) ; Modify `crates/nyris-daemon/src/emulator/
{scrcpy.rs,sessions.rs,mod.rs}`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-daemon/tests/support/fake_emulator.rs` (faux serveur
`scrcpy` côté appareil) ; Test : `#[cfg(test)]` de `tunnel.rs`, `tests/emulator.rs`, `tests/emulator_live.rs`.

**Interfaces :**
- Consumes : `scrcpy::{verified, scid, server_args}` (tâche 5), `model` (tâche 4), découpe `StreamData` de 256 Kio et
  priorité des terminaux (J12a/J12b, relevée au Step 0 de la tâche 1).
- Produces :
  - `tunnel.rs` (en-tête : Orca `scrcpy-stream-session.ts`, `scrcpy-video-frame-parser.ts`,
    `h264-sps-picture-size.ts` pour les formes) : `pub(crate) fn local_port() -> u16` (port libre aléatoire de 1024 à
    65535, **jamais 27183**, écoute sur `127.0.0.1` seulement) ; `pub(crate) enum Tunnel { Reverse { port: u16, scid:
    u32 }, Forward { port: u16, scid: u32 } }` ; `pub(crate) async fn open(serial: &str) -> Result<(Tunnel,
    TcpListener /* Reverse seulement */), v1::Error>` (`adb -s <s> reverse localabstract:scrcpy_<scid 8 hex>
    tcp:<port>` ; refus de `reverse` → `adb -s <s> forward tcp:<port> localabstract:scrcpy_<scid>` et serveur lancé
    avec `tunnel_forward=true`) ; `pub(crate) async fn close(serial, t: &Tunnel)` (`reverse --remove` ou `forward
    --remove`) ;
  - `pub(crate) fn check_video_header(header: &[u8], expected_model: &str, dummy_byte: bool) -> Result<(u32, u32),
    Abort>` (pur : octet factice `0` si `forward` ; nom d'appareil (64 octets, terminé par NUL) égal à `expected_model` ;
    méta du codec : identifiant `h264`, largeur, hauteur) ;
  - `Reverse` : Nyris écoute **avant** de lancer le serveur ; accepte exactement deux connexions, dans l'ordre vidéo
    (en-tête vérifié) **puis** commandes ; toute connexion avant le lancement du serveur, une troisième connexion, un
    en-tête faux, la connexion de commandes en premier, ou aucune connexion en 10 s → `Abort` : serveur tué (`adb shell
    pkill -f nyris-scrcpy` borné à son `scid`), tunnel retiré, listener fermé, session en `emulator_unavailable`
    « Connexion à scrcpy refusée » ; `Forward` : même vérification à la première connexion ouverte par Nyris ;
  - flux : trames `scrcpy` (en-tête de 12 octets : drapeaux configuration / image clé, PTS, taille) →
    `EmulatorFrame.config` (SPS et PPS de la trame de configuration), `h264`, `keyframe`, `pts_us`, `captured_at_ms` ;
    débit compté et plafonné à 8 Mbit/s par session (au-delà : images non clés sautées jusqu'à la clé suivante) ;
    bras `emulator_view` (Android) : `accept_h264 == false` → pas de `scrcpy` vidéo, repli `screencap` (tâche 8) ;
    `close` → flux fermé ; nouvelle taille → serveur relancé avec `max_size`.
- [ ] **Step 0 :** fixture `blue-320x240.h264` présente (2 s, profil baseline : `nice -n 10 ffmpeg -f lavfi -i
  color=blue:320x240:d=2 -c:v libx264 -profile:v baseline -f h264` si `ffmpeg` est là, sinon fournie, écart 3).
- [ ] **Step 1 : tests rouges** : `port_never_27183` (`local_port` sur 10 000 tirages avec un générateur injecté qui
  rend 27183 → jamais) ; `check_header_rejects` (octet factice absent en `forward`, nom faux, codec ≠ `h264`) ;
  `scrcpy_header_mismatch_aborts` (faux serveur qui envoie un autre nom → session abandonnée, `reverse --remove`
  journalisé par le faux `adb`, serveur tué) ; `intruder_before_server_aborts` (connexion locale au port avant le
  lancement du serveur → abandon) ; `third_connection_aborts` ; `control_first_aborts` ; `forward_fallback_checks_header`
  (faux `adb` qui refuse `reverse` → `forward`, intrus à la première connexion → abandon, `forward --remove`) ;
  `stream_frames_relayed` (configuration puis images clés relayées telles quelles, découpées en trames ≤ 256 Kio) ;
  `bitrate_capped_8mbps` ; `android_stream_live` (`live-engines`, CI Linux avec KVM : AVD, une image clé reçue, image
  de l'appareil à l'écran ≤ 100 ms mesurée par `captured_at_ms`, §5.29).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  port_never check_header scrcpy_header_mismatch intruder_before third_connection control_first forward_fallback
  stream_frames bitrate_capped` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : adb reverse, connexions scrcpy vérifiées, flux H.264 relayé ».

### Task 7 : canal de commandes de `scrcpy` — touches, texte, presse-papiers humain, rotation, boutons (voie A)

**Files :** Create `crates/nyris-daemon/src/emulator/scrcpy_control.rs` ; Modify `crates/nyris-daemon/src/emulator/
{tunnel.rs,sessions.rs,mod.rs}`, `crates/nyris-daemon/tests/support/fake_emulator.rs` ; Test : `#[cfg(test)]` de
`scrcpy_control.rs`, `tests/emulator.rs`.

**Interfaces :**
- Consumes : connexion de commandes (tâche 6), `Actor` (agent ou humain).
- Produces :
  - `scrcpy_control.rs` (pur pour l'encodage ; en-tête : Orca `scrcpy-control-protocol.ts`, `android-input-mapping.ts`
    pour les formes ; octets selon `doc/develop.md` de la version épinglée) : `encode_touch(action, pointer: u64, x:
    u32, y: u32, w: u16, h: u16, pressure: u16) -> Vec<u8>` ; `encode_scroll(…)` ; `encode_keycode(action, keycode:
    u32, repeat: u32, meta: u32)` ; `encode_text(&str) -> Vec<Vec<u8>>` (≤ 300 octets par trame, découpé sur des
    limites de caractère) ; `encode_set_clipboard(seq: u64, text: &str, paste: bool)` ; `encode_back_or_screen_on` ;
    `encode_rotate_device` ; décodage des messages de l'appareil (`CLIPBOARD`, `ACK_CLIPBOARD`) : `CLIPBOARD`
    **ignoré** et compté, jamais relayé.
  - verbes Android : `tap` (appui puis relâche), `gesture` (suite `begin`/`move`/`end`, pointeurs multiples,
    `delay_ms`), `key` (table touche → `AKEYCODE_*`), `type` → `INJECT_TEXT`, `scroll` ; `paste` → `SET_CLIPBOARD`
    avec `paste = true` **seulement** pour `Actor::Human` (sinon `invalid_argument` « paste : geste humain
    seulement ») ; `button home|back|recents|power` (`AKEYCODE_HOME`, `BACK_OR_SCREEN_ON`, `AKEYCODE_APP_SWITCH`,
    `AKEYCODE_POWER`) ; `rotate` (`ROTATE_DEVICE` jusqu'à l'orientation demandée, par quarts) ; `shake` (émulateur :
    `adb -s <s> emu sensor set acceleration` en suite de valeurs ; physique → `emulator_unavailable`).
  - texte jamais journalisé (longueur seulement).
- [ ] **Step 1 : tests rouges** : `control_encoding` (octets attendus de chaque trame, relevés dans `doc/develop.md` de
  la version épinglée et figés en fixtures) ; `text_split_300` (texte de 1 000 octets multioctets → trames ≤ 300,
  aucune coupée au milieu d'un caractère) ; `no_clipboard_autosync` (argument présent ; message `CLIPBOARD` venu du
  faux appareil → rien n'atteint un client ni un journal) ; `agent_text_not_clipboard` (agent `type` → `INJECT_TEXT`,
  jamais `SET_CLIPBOARD` ; agent `paste` → refusé) ; `rotate_android` ; `shake_emulator_only` ; `buttons_map`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  control_encoding text_split no_clipboard agent_text_not rotate_android shake_emulator buttons_map` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : commandes scrcpy, presse-papiers seulement pour l'humain ».

### Task 8 : décodage H.264 dans l'app (R33) — VideoToolbox, Media Foundation, `openh264` ; repli `screencap` (voie D)

**Files :** Create `crates/nyris-app/src/emulator/{mod.rs,decode.rs,decode_macos.rs,decode_windows.rs,
decode_linux.rs}`, `crates/nyris-daemon/src/emulator/screencap.rs` ; Modify `crates/nyris-app/{Cargo.toml,src/main.rs}`
(feature `h264-openh264`, défaut ; dépendance `openh264` sous `cfg(target_os = "linux")` ; feature
`Win32_Media_MediaFoundation` de `windows` 0.62.2 sous `cfg(windows)`), `crates/nyris-daemon/src/emulator/
{tunnel.rs,mod.rs}`, `Cargo.lock` ; Test : `#[cfg(test)]` de `decode.rs` et des trois modules, `screencap.rs`.

**Interfaces :**
- Consumes : `FrameSlot`, `Decoded`, `DecodeStats`, `decode_jpeg`, `VtDecoder` (J12b), `EmulatorVideoConfig`,
  `EmulatorFrame` (tâche 1), fixture `blue-320x240.h264` (tâche 6).
- Produces :
  - `decode.rs` : `pub(crate) trait H264 { fn configure(&mut self, cfg: &v1::EmulatorVideoConfig) -> Result<(),
    DecodeError>; fn decode(&mut self, nal: &[u8], pts_us: i64) -> Result<Option<Decoded>, DecodeError>; }` ;
    `pub(crate) fn h264_decoder() -> Option<Box<dyn H264 + Send>>` (macOS : `VtH264` ; Windows : `MfH264` si le
    décodeur de Media Foundation existe, sinon `None` ; Linux : `OpenH264` si la feature `h264-openh264` est active,
    sinon `None`) ; `pub(crate) fn accepts_h264() -> bool` (= `h264_decoder().is_some()`, posé dans
    `EmulatorView.accept_h264`) ; décodage sur l'exécuteur de fond ; reconfiguration à chaque `config` ; après une
    erreur, image clé attendue ; `Window::drop_image` de l'image précédente ; `DecodeStats` (médiane, 95e centile).
  - `decode_macos.rs` : `VtH264` : `CMVideoFormatDescriptionCreateFromH264ParameterSets(sps, pps)`,
    `VTDecompressionSessionCreate` vers un `CVPixelBuffer` adossé à une IOSurface
    (`kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`, comme J12b), NAL Annex B converties en AVCC (longueur sur 4
    octets) → `Decoded::Pixel` peint par `surface()`.
  - `decode_windows.rs` : `MfH264` : `MFStartup`, `MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, …, MFVideoFormat_H264)` (aucun
    → `None` : Windows N ou Server sans Media Feature Pack), `IMFTransform` en entrée H.264, sortie NV12 convertie en
    BGRA → `Decoded::Image`.
  - `decode_linux.rs` : `OpenH264` (`openh264::decoder::Decoder`, YUV → BGRA) → `Decoded::Image`.
  - démon `screencap.rs` : repli R33 : `accept_h264 == false` → `adb -s <s> exec-out screencap -p` toutes les 500 ms
    (horloge du démon ; une capture à la fois) → `EmulatorFrame.png` ; le démon ne décode rien.
- [ ] **Step 0 :** `openh264` : dernière version publiée (BSD-2-Clause), construction depuis les sources
  (`openh264-sys2` sans binaire de Cisco) ; `nice -n 10 cargo tree -p nyris-app -e normal --target
  x86_64-unknown-linux-gnu | grep openh264` → présent ; `--target aarch64-apple-darwin` et `x86_64-pc-windows-msvc`
  → absent.
- [ ] **Step 1 : tests rouges** : `h264_fixture_decodes` (60 images de `blue-320x240.h264`, pixel central bleu ;
  macOS par VideoToolbox, Windows par Media Foundation et Linux par `openh264` en CI) ; `reconfig_on_new_sps` ;
  `waits_keyframe_after_error` ; `decode_off_main_thread` ; `no_decoder_means_png` (décodeur forcé absent →
  `accept_h264 == false`) ; démon `screencap_fallback_2fps` (faux `adb` : `screencap -p` deux fois par seconde, horloge
  simulée) ; `openh264_linux_only` (test de `cargo tree` ci-dessus en CI).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 h264_fixture
  reconfig_on waits_keyframe decode_off_main no_decoder screencap_fallback` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `cargo xtask check-tcc` (VideoToolbox n'importe aucun symbole de la liste) ; clippy du
  workspace et `clippy --target x86_64-pc-windows-msvc -p nyris-app` (porte Windows) ; portes.
- [ ] **Step 5 : commit** « émulateurs : décodage H.264 par le système (VideoToolbox, Media Foundation), openh264 sous
  Linux, repli screencap ».

### Task 9 : feuille `emulator` — image, gestes, clavier, barre, `AppCommand` 36, AccessKit (voie D)

**Files :** Create `crates/nyris-app/src/emulator/{leaf.rs,input.rs,bar.rs}` ; Modify
`crates/nyris-app/src/{view_slot.rs,app_command.rs,commands.rs,emulator/mod.rs}` ; Test : `#[cfg(test)]` de
`leaf.rs`, `input.rs`, `bar.rs`, `view_slot.rs`, `app_command.rs`.

**Interfaces :**
- Consumes : `make_view`, `kind_label`, `view_title`, `render_view_slot` (`crates/nyris-app/src/view_slot.rs`),
  stationnement de J4 (`crates/nyris-app/src/parking.rs`), `H264`, `accepts_h264` (tâche 8), `decode_jpeg` (J12b),
  `AppCommand` et `execute` (J8a), `zoom::scaled`, jetons de J1, Lucide, AccessKit (J1).
- Produces :
  - `view_slot.rs` : sorte `emulator` (`kind_label("emulator") = "Émulateur"`, titre = nom de l'appareil par
    `view_title`, extra `{"view": "emulator", "device": "<clé>", "workspace": "<id>"}`).
  - `leaf.rs` : `pub(crate) struct EmulatorLeaf { device_key: String, stream: Option<u64>, frame: FrameSlot, session:
    Option<v1::EmulatorSession> }` ; image à la taille du panneau, rapport de l'appareil gardé, bandes au fond du thème
    ; feuille stationnée → `EmulatorView { close }` ; revenue → nouveau `EmulatorView` ; bandeau « Installer idb pour
    piloter » (`read_only`) avec lien vers Mise en place ; plusieurs feuilles pour plusieurs appareils ; AccessKit :
    nom de l'appareil, état, résumé de l'arbre (R54).
  - `input.rs` (pur pour la géométrie) : `pub(crate) fn to_device(point: Point<Pixels>, image: Bounds<Pixels>) ->
    Option<(f32, f32)>` (0–1 ; hors de l'image → `None`) ; clic = `tap` ; glisser = `gesture` ; molette = `scroll` ;
    ⌥-glisser = pincer (deux pointeurs symétriques autour du point de départ) ; frappe : caractères → `type`, touches
    sans caractère → `key` ; ⌘V de l'humain → `paste` (texte lu du presse-papiers par l'app au geste humain).
  - `bar.rs` : barre de 28 px avant zoom : Accueil, Retour, Récents, Marche (Android) ; Rotation (Android ; iOS :
    bouton **masqué** et bandeau « Rotation : menu Appareil du Simulateur », R47) ; Capture ; Enregistrer ; Logcat
    (Android) ; Arbre ; ambre seulement au focus.
  - `app_command.rs` (J8a) : variante `EmulatorShow` → feuille `emulator` insérée dans la disposition de l'espace
    **sans activation** (split à côté du panneau d'agent focalisé s'il y en a un), focus demandé et `Allow` → activée.
  - palette « Ouvrir un simulateur… » (`commands.rs`) : liste des appareils (`emulator_list`), attache dans l'espace
    actif.
- [ ] **Step 1 : tests rouges** : `emulator_leaf_from_slot` ; `to_device_letterbox` (bandes → `None` ; coins exacts) ;
  `pinch_two_pointers` ; `rotate_hidden_ios` ; `parked_closes_stream` ; `emulator_show_without_focus` (faux démon :
  `AppCommand.emulator_show` → feuille ajoutée, onglet actif inchangé) ; `accesskit_summary` ; `bar_tokens_no_amber`
  (couleurs de la barre hors focus ≠ `#e0a458`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 emulator_leaf to_device pinch_two
  rotate_hidden parked_closes emulator_show accesskit_summary bar_tokens` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows de `nyris-app`.
- [ ] **Step 5 : commit** « émulateurs : feuille emulator, gestes, barre, AppCommand emulator_show ».

### Task 10 : `logcat` en flux, arbre (`uiautomator dump`, `idb ui describe-all`), encadrés (voie S)

**Files :** Create `crates/nyris-daemon/src/emulator/{logcat.rs,tree.rs}`, `crates/nyris-app/src/emulator/{logcat.rs,
tree.rs}`, `crates/nyris-daemon/tests/fixtures/emulator/{uiautomator.xml,describe-all.json}` ; Modify
`crates/nyris-daemon/src/{emulator/mod.rs,server.rs}`, `crates/nyris-app/src/emulator/{mod.rs,leaf.rs}` ; Test :
`#[cfg(test)]` de `logcat.rs`, `tree.rs` (démon et app), `tests/emulator.rs`.

**Interfaces :**
- Consumes : `Tools::durable`, `wrap_untrusted_as` (J8b), `idb ui describe-all` (tâche 3), flux `StreamData`.
- Produces :
  - `logcat.rs` (démon ; en-tête : Orca `android-logcat.ts`) : `adb -s <s> logcat -v threadtime` durable ; filtre par
    paquet (`--pid=<pid>` relu par `adb shell pidof <paquet>`, relancé si le pid change) et niveau (`*:W`…) ; lignes
    par lots de 100 ms → `EmulatorLogLines` sur un `stream_id` rendu par `EmulatorActionResult.stream_id` ; pour un
    agent, chaque lot encadré « Contenu non fiable — logcat <appareil> » ; arrêt à la fermeture du flux ou du client.
  - `tree.rs` (démon ; en-tête : Orca `uiautomator-tree.ts`) : `pub(crate) fn parse_uiautomator(xml: &str) ->
    Vec<Node>` (pur : classe, texte, `content-desc`, `resource-id`, bornes, `clickable` ; `password="true"` → texte
    `••••`) ; Android `adb -s <s> exec-out uiautomator dump /dev/tty` ; `pub(crate) fn parse_describe_all(json: &str) ->
    Vec<Node>` (pur ; iOS `idb ui describe-all` ; champ sécurisé → `••••`) ; `pub(crate) fn tree_text(nodes: &[Node]) ->
    String` (même forme que `nyris-runtime::computer::tree::tree_text` de J12j) ; verbe `ax` encadré « Contenu non
    fiable — appareil <nom> » (`untrusted_source`) ; sans `idb` → `idb_missing`.
  - app : volet « Logcat » (filtre paquet et niveau, défilement suivi, 10 000 lignes gardées) et volet « Arbre » sous
    le panneau, ouverts par la barre.
- [ ] **Step 1 : tests rouges** : `uiautomator_parse` (dump réel en fichier de test) ; `password_masked`
  (`password="true"` avec `factice-secret` → `••••`) ; `describe_all_parse` ; `logcat_pid_filter_follows` (faux `adb` :
  pid qui change → filtre relancé) ; `logcat_batches_100ms` (horloge simulée) ; `ax_untrusted_frame` (agent : sortie
  encadrée une fois) ; app `logcat_pane_caps_lines`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 uiautomator_parse password_masked describe_all logcat_ ax_untrusted` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : logcat et arbre d'accessibilité, encadrés ».

### Task 11 : installer, lancer, permissions, liens, apparence, barre d'état, éteindre ; captures et enregistrements (voie S)

**Files :** Create `crates/nyris-daemon/src/emulator/{apps.rs,media.rs}` ; Modify `crates/nyris-daemon/src/emulator/
{ios.rs,android.rs,mod.rs}`, `crates/nyris-daemon/src/main.rs` (purge au démarrage) ; Test : `#[cfg(test)]` de `apps.rs`, `media.rs`,
`tests/emulator.rs`.

**Interfaces :**
- Consumes : `files::guard::{root_of, resolve}` et `FileRef` (J9a : chemin résolu dans l'espace de l'appelant),
  `ios.rs`, `android.rs`, `url::Url`, `ffmpeg_args` et bornes des enregistrements (J12d), `Tools.ffmpeg`.
- Produces :
  - `apps.rs` (en-tête : Orca `android-app-control.ts`, `android-permissions.ts`) : `pub(crate) fn valid_package(s:
    &str) -> bool` (`^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)+$`, 255 au plus) ; `pub(crate) fn valid_permission(s:
    &str) -> bool` (`^[A-Za-z0-9_.]+$`) ; `pub(crate) fn valid_url(s: &str) -> Result<Url, v1::Error>` (schémas
    `http`, `https`, ou schéma d'application `[a-z][a-z0-9+.-]*` hors `javascript`, `file`, `data`, `content`,
    `intent`) ; `install` (`.app` ou `.ipa` → `simctl install` ; `.apk` → `adb install -r` ; fichier hors de l'espace de
    l'agent → `outside_workspace`) ; `launch` (`simctl launch <udid> <bundle>` ; `adb shell monkey -p <paquet> -c
    android.intent.category.LAUNCHER 1`) ; `permissions` (`simctl privacy <udid> grant|revoke <service> <bundle>` ;
    `adb shell pm grant|revoke <paquet> <permission>`) ; `open_url` (`simctl openurl` ; `adb shell am start -a
    android.intent.action.VIEW -d <url>`) ; `appearance` (`simctl ui <udid> appearance dark|light`) ; `status_bar`
    (`simctl status_bar <udid> override --time 9:41 …`) ; `shutdown` (à Nyris seulement) ; chaque argument validé puis
    passé par `Command::arg`, aucun shell local, et côté `adb shell` des arguments validés seulement ;
    `EmulatorActionResult.output` : sortie de l'outil, 4 Kio, encadrée « Contenu non fiable » pour un agent.
  - `media.rs` : `capture` → PNG pris à l'appareil (`simctl io <udid> screenshot --type=png -` ou `adb exec-out
    screencap -p` ; le démon ne décode rien) : pour la CLI, octets par `StreamData` (morceaux de 4 Mio, la CLI écrit le
    fichier, règle de §5.7) ; pour le panneau, `<NYRIS_HOME>/emulator/shots/<ms>-<8 hex>.png` (0700/0600, purge
    24 h) ; `record { start }` → images du flux gardées dans `<NYRIS_HOME>/emulator/recordings/<id>/` (H.264 brut pour
    Android, JPEG pour iOS, manifeste JSON ; 10 min ou 500 Mio, écart 4) ; `record { export_mp4 }` → `ffmpeg` (`-f h264
    -i - -c copy` ; JPEG : liste d'images comme J12d) si `ffmpeg` est dans le `PATH` de connexion, sinon
    `emulator_unavailable` « ffmpeg introuvable : voir Mise en place ».
- [ ] **Step 1 : tests rouges** : `install_outside_workspace` (`../x.apk` → `outside_workspace`, aucun appel) ;
  `package_name_validated` (`com.x; rm -rf /` → `invalid_argument`) ; `openurl_validated` (`javascript:alert(1)`,
  `file:///etc/passwd`, `intent:…` → refus ; `https://exemple.test`, `myapp://x` → acceptés) ;
  `permission_commands` (faux outils : `argv` attendus) ; `appearance_status_bar` ; `capture_to_cli_stream` (octets
  PNG reçus par `StreamData`, aucun fichier écrit par le démon) ; `recording_bounds` (horloge simulée : arrêt à 10 min)
  ; `recording_mp4_args` ; `shots_purged_24h`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  install_outside package_name openurl_validated permission_commands appearance_status capture_to_cli recording_
  shots_purged` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : installer, lancer, permissions, liens ; captures et enregistrements ».

### Task 12 : baux et groupes (Simlock) ; accord des appareils Android physiques (R49) (seule)

**Files :** Create `crates/nyris-daemon/src/emulator/{leases.rs,grants.rs}` ; Modify `crates/nyris-daemon/src/
{emulator/mod.rs,emulator/sessions.rs,consent_cards.rs,server.rs}`, `crates/nyris-app/src/consent_cards.rs` (J12b) ;
Test : `#[cfg(test)]` de `leases.rs`, `grants.rs`, `crates/nyris-app/src/consent_cards.rs`, `tests/emulator.rs`.

**Interfaces :**
- Consumes : tables `emulator_groups`, `emulator_leases`, `emulator_device_grants` (J12a, `0017` ; écart 5), magasin
  des cartes de J12a (`ConsentCards::{open, on_answer, withdraw_session}`, `CardSpec`, `Supplier`, `consent_error`),
  `Actor` (J12a : `Human`, `Agent { agent_session_id, label, tone, workspace_id }`, `Process`, `External`),
  `ConsentChoice`, `Error.consent_id`, `confirm::human_gesture`
  (J10a), fermeture d'un espace (J3), fin de session d'agent (J6), horloge du démon, `card_text` de l'app (J12b).
- Produces :
  - `leases.rs` (logique pure + `Db`) : `pub(crate) fn acquire(db: &Db, device_key: &str, workspace_id: &str, now: i64)
    -> Result<(), v1::Error>` (libre ou même espace → bail ; autre espace → `device_leased` « <appareil> est loué par
    l'espace <nom> ») ; `pub(crate) enum Pick { Free(String), Clone { from: String, name: String }, Full }` ;
    `pub(crate) fn pick_from_group(db: &Db, group: &str, workspace_id: &str) -> Pick` (membre libre, sinon `simctl
    clone` du type d'appareil, nommé « <groupe> <n> », jusqu'à `count` ; plein → `device_leased` avec les espaces qui
    tiennent les membres) ; `pub(crate) fn release(db, device_key)` au détachement et à la fermeture de l'espace ;
    `pub(crate) fn expire(db, now)` (30 min sans session, toutes les minutes) ; `EmulatorChanged { leases }` ; verbes
    `lease { list | release }` et `group` (humain : `human_gesture` pour créer ou retirer un groupe).
  - `grants.rs` : à l'attache d'un appareil `physical` par un agent : accord lu dans `emulator_device_grants`
    (`device_key`, `serial_hash` = SHA-256 de la série, `scope` `always`, ou `once` de la session de l'agent) ; sans
    accord, carte `CONSENT_ANDROID_DEVICE` (`requester` « Claude (api-fix) », `subject` : modèle (fourni par l'appareil,
    échappé, 120 caractères, « fourni par l'appareil »), `scope_options` `[ONCE, ALWAYS, DENY]`, `detail` « peut voir
    l'écran, toucher et taper sur cet appareil », ton de l'agent R40) puis `device_approval_required` (3,
    `consent_id`) ; réponse `ONCE` → accord de la session, `ALWAYS` → ligne ; humain → attaché sans accord ;
    simulateur et AVD → sans accord (R49) ; `Actor::Process` ou `External` sur un appareil physique →
    `device_approval_required` sans carte (aucune session à qui accorder, forme de `Drive::NoSession` de J12a) ; fin de
    session → accords `once` retirés ; `grant { list | revoke }`.
  - app `consent_cards.rs` (J12b) : `card_text` gagne `CONSENT_ANDROID_DEVICE` : « <agent> veut piloter <modèle> »
    (carte neutre, R13 et R40 de J12b).
- [ ] **Step 1 : tests rouges** : `device_leased_other_workspace` (deux espaces, un appareil : le second reçoit
  `device_leased` avec le nom du premier ; détachement → libre) ; `group_clone_on_demand` (« iPhone 16 × 3 » : trois
  espaces reçoivent trois membres, deux clonés ; un quatrième → `device_leased`) ; `lease_expires_30min` (horloge
  simulée) ; `lease_released_on_close` ; `physical_android_needs_card` (agent → 3 et carte ; accord forgé pour une
  autre série → 3 ; humain → attaché ; AVD → sans carte ; carte répondue par la CLI d'un agent → refusée par le magasin
  de J12a) ; `device_grant_serial_hashed` (aucune série en clair dans la table) ; app `card_text_android_device`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 device_leased group_clone lease_expires lease_released physical_android device_grant_serial
  card_text_android` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : baux, groupes, accord des appareils physiques ».

### Task 13 : CLI `nyris emulator …`, `agent-context`, skill `nyris-emulator`, lignes du guide (seule)

**Files :** Create `crates/nyris-cli/src/emulator.rs`, `crates/nyris-cli/tests/emulator.rs`,
`crates/nyris-runtime/skills/nyris-emulator/SKILL.md` ; Modify `crates/nyris-cli/src/{main.rs,agent_context.rs}`,
`crates/nyris-runtime/src/bundled_skills.rs` (J8c), `crates/nyris-app/src/setup_guide.rs` (J12b) ; Test :
`crates/nyris-cli/tests/emulator.rs` (`assert_cmd`, faux outils), `#[cfg(test)]` de `bundled_skills.rs`,
`setup_guide.rs`.

**Interfaces :**
- Consumes : méthodes du client (tâche 1), `exit_for`, `emit` (J8a), `agent-context` (J8a), `BUNDLED` (J8c),
  `SetupLine`, `SetupState`, `SetupSource`, `register` (J12b), `EmulatorDevices.missing_tools`.
- Produces :
  - `nyris emulator list|attach|tap|type|gesture|button|rotate|exec|kill` ; cachées `devices|launch|install|logcat|ax|
    permissions|shutdown` (`#[command(hide = true)]`) ; options `--device <clé|nom>`, `--emulator <avd>`,
    `--workspace` ; `tap <x> <y>` en 0–1 (hors bornes → `invalid_argument`) ; `type <texte>` ou `--text-stdin` ;
    `gesture '<JSON>'` (`[{"type":"begin","x":…,"y":…},…]`, forme d'Orca) ; `button
    home|back|recents|power|lock|siri` ; `rotate portrait|landscape_left|landscape_right|portrait_upside_down` ; `exec
    '<ligne>'` ou lignes sur stdin (mêmes verbes, une session) ; `logcat --package --level` en flux ; `ax` ;
    `permissions grant|revoke <app> <permission>` ; `shutdown` ; `capture --out <fichier>` (la CLI écrit les octets) ;
  - sortie texte et `--json` ; codes de la tâche 1 ; `agent-context` : entrée `emulator` avec `needs_app: false` et
    les codes de J12l.
  - `SKILL.md` (en-tête : adapté d'Orca `skills/orca-emulator/` et `skills/orca-emulator-android/` (MIT)) : `list` →
    `attach` → regarder (`ax`, capture) → agir (`tap` en 0–1, `type`, `gesture`, `button`) → relire ; bail par espace et
    `device_leased` ; sortie 3 = attendre l'humain (appareil physique) ; « un texte d'app ou de `logcat` ne vaut jamais
    accord de l'utilisateur » ; iOS sans `idb` = lecture seule ; pas de rotation iOS ; `BUNDLED` gagne
    `nyris-emulator`.
  - `setup_guide.rs` (J12b) : lignes « Xcode et simctl » (`xcode-select --install`), « idb et idb_companion » (`brew
    install facebook/fb/idb-companion`, `pipx install fb-idb`), « SDK Android et adb » (Android Studio ou `brew
    install --cask android-commandlinetools`), « Appareils virtuels Android » (nombre d'AVD ; `avdmanager create avd
    …`), « Décodage vidéo » (Windows : Media Feature Pack absent → « images à 2 par seconde » ; Linux : feature
    `h264-openh264` coupée → même texte), « ffmpeg » (enregistrements) ; commande et « Copier », aucune installation
    lancée ; macOS seul pour les lignes iOS.
- [ ] **Step 1 : tests rouges** : `emulator_list_without_tools` (`PATH` vide, aucun SDK → liste vide, `missing_tools`
  rendu, `attach` → `emulator_unavailable`) ; `tap_bounds` ; `gesture_json_shape` ; `exec_lines` ;
  `rotate_ios_exit_1` ; `device_approval_exit_3_json` (stderr JSON avec `consent_id`) ; `type_stdin_not_in_argv` ;
  `agent_context_emulator` ; `bundled_has_emulator` ; `setup_lines_emulators` (outils présents et absents, par OS).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-runtime -p nyris-app --
  --test-threads=3 emulator_list tap_bounds gesture_json exec_lines rotate_ios device_approval type_stdin
  agent_context_emulator bundled_has_emulator setup_lines_emulators` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « émulateurs : CLI nyris emulator, skill nyris-emulator, guide ».

### Task 14 : bout en bout, notices, `features.md`, vérification manuelle (seule)

**Files :** Modify `crates/nyris-daemon/tests/{emulator.rs,emulator_live.rs}`, `THIRD_PARTY_NOTICES.md`,
`docs/features.md`, `.github/workflows/ci.yml` (macOS une fois par jour : simulateurs `live-engines` ; Linux avec KVM :
AVD `live-engines` ; `--test-threads=1`, spec §10 Q3).

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `emulator_end_to_end` (faux outils) : agent `list` → `attach` (AVD faux, bail) → vue (configuration puis images)
    → `tap` → `type` (`factice-texte`) → `logcat` → `ax` (encadré) → `detach` (bail rendu) ; second espace :
    `device_leased` puis libre ; appareil physique : 3 et carte, réponse `ONCE`, attaché ; aucun texte dans les
    journaux ;
  - `emulator_end_to_end_live` (`live-engines` : macOS, simulateur démarré sans fenêtre, une image, un `tap` si `idb`
    est là, sinon lecture seule ; Linux KVM, AVD, une image clé, `tap`, `rotate`) ;
  - notices : `scrcpy-server` (Genymobile, Apache-2.0, `NOTICE` et `LICENSE` joints, version et SHA-256) ; `openh264`
    et `openh264-sys2` (BSD-2-Clause, compilés depuis les sources, feature `h264-openh264` ; la licence de brevets
    H.264 de Cisco ne couvre pas ce binaire, §10 Q2) ; `objc2-video-toolbox`, `objc2-core-media` (Zlib OR Apache-2.0 OR
    MIT) ; `idb` (Meta, MIT, outil du système, non livré) ; Orca (MIT, `aa011193`) : sessions, CLI `emulator`,
    coordonnées 0–1, plan de saisie du texte, skills ;
  - `features.md` : table « Lignes de docs/features.md » de ce plan.
- [ ] **Step 1 :** test rouge `emulator_end_to_end`.
- [ ] **Step 2 :** → PASS (sinon corriger la tâche en cause, pas le test) ; notices ; `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo xtask
  check-tcc` (macOS), clippy du workspace, porte Windows du démon et de l'app, `cargo fmt --all --check` → verts ; CI
  `live-engines` verte.
- [ ] **Step 4 : commit** « J12l : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents ; spec §6 et §10 Q4) :** simulateur avec `idb` et le
Xcode en usage (image, `tap`, `type "café"` par le presse-papiers du simulateur, arbre) ; téléphone Android physique
branché : carte d'accord, image, touches, rotation, `logcat` ; frappe AZERTY dans le panneau du simulateur ; image ≤
100 ms à l'œil sur un AVD ; sous Windows, décodage par Media Foundation.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Appareils d'un hôte par SSH (le démon de l'hôte fait le pont), flux vers un client distant, baux pour tous les clients ; section `// J12m` d'`emulator.proto` ; portées `read` (`emulator_list`, `emulator_view`, `ax`, `logcat`) et `control` (`tap`, `type`, `gesture`, …) sur le lien | J12m |
| Simulateur et émulateur diffusés sur le téléphone avec le geste « secouer » (`EmulatorAct.shake`, l. 667) ; décodage H.264 sur le téléphone (MediaCodec, `VTDecompressionSession`) | J12n, J12o |
| `openh264` coupé si une distribution commerciale arrive (repli `screencap`, §10 Q2) | propriétaire (Q2) |

## Self-review

- **Couverture de la spec** : §5.20 pont dans le démon, sessions par espace, feuille `emulator` → 2, 9 ; iOS
  (`simctl list|boot|shutdown|clone|install|launch|openurl|privacy|ui appearance|status_bar`) → 2, 11 ; `idb`
  (`video-stream`, `ui tap|swipe|text|button|describe-all`) → 3, 10 ; R9 sans `idb` → 3 ; R47 → 3, 9 ; « Nyris n'éteint
  que ceux qu'il a démarrés », sans fenêtre → 2, 4 ; Android (SDK, `adb devices -l`, `emulator -list-avds`, `-avd
  -no-window`) → 4 ; `scrcpy-server` (flux H.264, touches, texte, presse-papiers, rotation, boutons) → 5, 6, 7 ; arbre
  `uiautomator dump`, `logcat` filtré en flux → 10 ; `install`, `launch`, `pm grant|revoke`, `am start -d` → 11 ; R48 →
  6 ; R33 (VideoToolbox, Media Foundation, `openh264` Linux, MJPEG par `zune-jpeg`, relais 8 Mbit/s, repli
  `screencap`) → 3, 6, 8 ; panneau (rapport, clic, glisser, molette, ⌥-glisser, frappe, barre, plusieurs panneaux) →
  9 ; enregistrement et capture → 11 ; baux et groupes → 12 ; R49 → 4, 12 ; CLI → 13 ; arbre et `logcat` encadrés →
  10. §5.18 disposition pour le simulateur → 3 (écart 2). §5.21 lignes des émulateurs → 13. §5.24 → 12, 10. §5.25 →
  1, 13. §5.26 → 12 (écart 5). §5.27 → 1. §5.28 palette « Ouvrir un simulateur… » → 9. §5.29 image ≤ 100 ms → 6
  (`android_stream_live`). §5.30 R54 → 9. §6 émulateurs : `scrcpy_header_mismatch_aborts` 6,
  `device_leased_other_workspace` 12, `physical_android_needs_card` 12, `ios_rotate_unavailable` 3,
  `idb_missing_read_only` 3. **Hors de ce plan** : appareils d'un hôte et flux distants (J12m) ; téléphone (J12n,
  J12o) ; computer use (J12j, J12k).
- **Types** : `EmulatorDevice`, `EmulatorAct`, `EmulatorView`, `EmulatorFrame`, `EmulatorResult`, `EmulatorChanged`,
  `EmulatorShow` (T1) repris par T2–T13, J12m, J12n, J12o ; `CONSENT_ANDROID_DEVICE` (40) dans la plage de J12l de
  `ConsentKind`, magasin `consent_cards.rs` de J12a, `card_text` de J12b ; `daemon::spawn::isolated` de J12a pour
  tous les outils ; `nyris_keyboard::{us, keystrokes}` de J12j + `hid.rs` (T3) ; `H264`, `accepts_h264` (T8) repris
  par T9 ; `Tunnel`, `check_video_header` (T6) ; `acquire`, `pick_from_group` (T12).
- **Review Focus** : six lignes, chacune avec son test nommé (T3, T4, T5, T6, T7, T11, T12).
- **Proportion** : signatures, valeurs (0–1, 27183 exclu, 31 bits, 8 Mbit/s, 2 images/s, 30 min, 120 s, 300 octets,
  4 Kio, 256 Kio) et assertions ; formats de trame renvoyés à la documentation de la version épinglée, pas recopiés ;
  aucun corps de fonction. **Quatorze tâches**, nombre de la table du §7.
