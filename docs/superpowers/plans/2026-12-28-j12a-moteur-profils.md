# J12a — Moteur Chrome, profils, règles d'accès, cartes d'accord (démon), CLI de base : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 152 tâches (spec §7). **J12a** (ce plan,
**13 tâches**, capacité `browser.v1`) est le premier et le seul de sa phase : aucun plan ne tourne en parallèle avec
lui. C'est le **plan fondateur** : les quatorze autres reprennent la table des numéros, la migration, les types du
moteur, de la table d'accès, des cartes d'accord et `daemon::spawn::isolated` qu'il pose.

Dépendances (spec §7 : J6a, J8a, J9a, J5e ; §3 : J12 suppose aussi J10 fusionné). À la date de ce plan (2026-12-28),
`main` est à `788e0d1` + la spec (`b39c467`) : **J0 à J5 sont fusionnés** (J5e compris : `upkeep/ports/`), **J6a est
poussé sur `origin/j6a` sans être fusionné**, et **J6b à J11 ne sont pas fusionnés** (leurs plans du 2026-12-24 seuls
existent). J12a part de `main` **après la fusion de J6a, J8a à J8e, J9a à J9d et J10a** ; J11 n'est pas requis (R53
ne bloque que J12m, J12n, J12o). Chaque nom repris d'un plan non fusionné est cité avec son plan ; **la tâche 1 relève
les noms réels** (Step 0) et corrige ce plan avant tout le reste si l'un a changé.

**Goal :** à la fin de J12a, un agent ouvre et lit une page dans un profil isolé, sans l'app, par un Chrome sans tête
que seul le démon pilote, sur un tube, sous les règles d'accès du §5.4 ; le démon tient les profils, les onglets par
espace, l'historique, les téléchargements, la diffusion d'images côté démon et les cartes d'accord de tout J12 ; les
aides natives d'Orca des l. 728–730 et 732 sont vérifiées ou livrées (spec §7, « Livré par plan »).

**Architecture :**
- **Protocole** : `proto/nyris/v1/browser.proto` (neuf ; section `// J12a (browser.v1)` remplie, sections vides
  `// J12b (browser.view.v1)`, `// J12c (browser.agent.v1)`, `// J12d (browser.design.v1)`, `// J12e
  (browser.data.v1)`, `// J12m (browser.remote.v1)`), importé par `daemon.proto` ; champs ajoutés à `Status`
  (`daemon.proto`), `ProjectSettings`, `ProjectSettingsSet`, `Error` (`worktree.proto`). Capacité `browser.v1`
  (`CAP_BROWSER`, `crates/nyris-protocol/src/lib.rs`, après `CAP_UPKEEP`).
- **Démon** (`crates/nyris-daemon/src/`) :
  - `spawn.rs` (neuf) : **`daemon::spawn::isolated`**, seule voie de lancement de Chrome, de l'aide de computer use,
    des workers de plugin et des ponts d'émulateur (règle `provider-exec`, l. 732) ; reprend le job Windows
    `KILL_ON_JOB_CLOSE` de `projects/git.rs` (module `job`, déplacé ici et importé par `git.rs`) ;
  - `browser/` (neuf) : `mod.rs` (`Browser`, tenu par `State`), `discover.rs`, `launch.rs`, `pipe.rs`, `cdp.rs`,
    `engines.rs` (registre des moteurs), `profiles.rs`, `actor.rs`, `tabs.rs` (registre des onglets), `access.rs` (table
    d'accès), `downloads.rs`, `screencast.rs`, `capture.rs` ;
  - `consent_cards.rs` (neuf) : magasin des cartes d'accord de **tout J12** ;
  - `db/browser.rs` (neuf) : lignes des tables de J12a ; `db.rs` (`MIGRATIONS` gagne la 17) ;
  - touchés : `server.rs` (`CAPABILITIES`, `dispatch`, `mutates`, `Status`), `lib.rs`, `main.rs` (descripteurs hérités,
    tâche 12), `memory.rs` (empreinte d'un processus, tâche 12), `projects/config.rs` (`browser.profile_id` dans
    `hook_settings_json`, comme `forge.remote`), `projects/git.rs` (module `job` importé de `spawn.rs`).
- **Faux Chrome** : `crates/nyris-daemon/tests/support/fake_cdp.rs`, binaire de test `nyris-fake-chrome` du paquet
  `nyris-daemon` (`[[bin]]`, `test = false`, `doc = false`), lancé par les tests par
  `env!("CARGO_BIN_EXE_nyris-fake-chrome")` et inclus par `#[path]` dans les tests unitaires de `cdp.rs`. Il parle CDP
  sur le tube, lit son script, journalise `argv`, environnement, descripteurs ouverts et méthodes reçues.
- **CLI** : `crates/nyris-cli/src/browser.rs` (sous-commande `nyris browser`), `crates/nyris-cli/src/main.rs`,
  `output.rs` (J8a, `exit_for`).
- **Pas d'app dans ce plan** : feuille `browser`, cartes dessinées, guide « Mise en place » : J12b (R50).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, rusqlite 0.44, `serde_json` 1, `dunce` 1.0.5 (déjà
dans le démon), `libc` 0.2 (Unix, `pre_exec`, `setxattr`, `proc_pid_rusage`), `windows-sys` 0.61 (déjà dans le démon ;
features ajoutées `Win32_System_Pipes`, `Win32_Storage_FileSystem`, `Win32_Security_Authorization` (tests ACL) — même
crate, même version). Dépendances directes neuves du démon, **déjà au `Cargo.lock` à la même version** (spec, « Code
lu ») : `url = "2.5.9"` (déjà direct dans `nyris-app`), `base64 = "0.22.1"` (images et PDF de CDP). **Aucun crate neuf**
(spec §3) : aucun client CDP tout fait, aucun client HTTP, aucune bibliothèque LGPL.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1 ;
§2 objectifs 1, 3 (CLI de base), 13, anti-objectifs ; §3 en entier ; §4 « Quel moteur », « Par où Nyris parle à
Chrome », « Protocole et budget de numéros » ; §5.1 ; §5.2 en entier ; §5.3 en entier ; §5.4 en entier ; §5.5
(« Image » côté démon : taille, accusés) ; §5.7 (cible, espace, consentement, journal : parts démon de base) ;
§5.23 (l. 728–730, 732) ; §5.24 ; §5.25 (codes de J12a) ; §5.26 en entier ; §5.27 (`browser.proto` J12a, champs
partagés, flux) ; §5.29 (lancement, mémoire, repos) ; §5.31 ; §6 (lignes de J12a) ; §7 en entier ; §8 (reports
[J12a]) ; §10 Q3. Rulings : R1, R3, R4, R5, R13 (côté démon : aucun), R14, R15, R16, R17, R18 (donnée seulement), R19,
R20, R22 (taille à la source, accusés), R24 (`open_links` gardé ici), R26 (garde posée ici), R40, R53, R55. Plans
amont cités : `2026-12-24-j6a-socle-agents.md` (`agents/token.rs` : `hash`, `scrub_nyris_env` ; état « agent sorti »),
`2026-12-24-j8a-socle-cli.md` (`peer.rs` : `effective_kind`, `PeerIdentity` ; `confirm.rs` : `Confirmations` ;
CLI : `output.rs` (`Failure`, `exit_for`, `need_cap`, `emit`), `consent.rs` (`human`, `confirm`,
`confirm_destructive`, `YesArg`), `select.rs` (`WorkspaceArg`), `agent-context`),
`2026-12-24-j9a-socle-fichiers.md` (`files::guard`, `FileRef`, `FileWritten`, `launchable`),
`2026-12-24-j10a-socle-orchestration.md` (`Caller` d'`orchestration.proto`, `orch::caller::{resolve, key,
sender_of, Principal}`, `confirm::human_gesture` ; CLI `orchestration::caller`), `2026-12-24-j8b-commandes.md`
(`review::wrap_untrusted_as`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction ; le
dispatch donne le chemin à l'implémenteur) :
- `docs/site/content/docs/browser/{overview,profiles}.mdx` (profils, règle des agents) ;
- `src/main/browser/downloads/{browser-download-destination,browser-session-download-policy}.ts` (dossier, nom) ;
- `src/main/browser/identity/browser-process-user-agent.ts` (retrait de `HeadlessChrome`) ;
- `src/main/browser/cdp/transport/{cdp-agent-storage-wipe-guard,cdp-loopback-request-guard}.ts` (jamais
  `Storage.clearDataForOrigin` sans hôte ; garde de boucle locale) ;
- `src/main/browser/cdp/screencast/{browser-screencast-lane,browser-screencast-motion-quality,
  browser-screencast-image-size,browser-screencast-frame-pacer}.ts` (taille à la source, qualité selon le mouvement) ;
- `src/main/browser/backends/offscreen-page-idle-freeing.ts` (Memory Saver, 4 h, 0 = coupé) ;
- `native/provider-exec/provider-exec.c` (en-tête : « a durable child can't hold the launcher's sockets »),
  `native/windows-security/src/isolated-spawn.cc` (liste de poignées héritées), `native/process-footprint-macos/
  main.swift` (`proc_pid_rusage`, `ri_phys_footprint`) — en-têtes et formes, aucun code recopié ;
- `src/cli/specs/browser*.ts` (formes des commandes `tab`, `tab profile`, `goto`, `back`, `forward`, `reload`).
Chaque fichier qui reprend une valeur ou une forme le dit dans son en-tête ; notices en tâche 13. Aucun code GPL lu
(crates GPL de Zed, Kitty, Ghostty). Rien lu d'un profil de navigateur réel, d'un identifiant ni d'une donnée d'Orca.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Capture d'écran.** « Livré J12a : un agent ouvre, lit et capture une page » ; mais aucune des dix requêtes 320–329
   ne porte de capture, et `screenshot`, `full-screenshot`, `pdf` sont des verbes de `BrowserAct` (J12c, 334). J12a
   écrit la capture **côté démon** (`browser::capture`, tâche 10, testée par le démon et en `live-engines`) ; la
   commande `nyris browser screenshot` arrive avec J12c. Prendre la réserve (339) pour une requête de capture en J12a
   demanderait un amendement de la table : question au coordinateur.
2. **Réglages du navigateur** (`browser.chromium_path`, `browser.open_links`, moteur de recherche, heures de Memory
   Saver) : la spec les nomme (§5.2, §5.5, §5.6) sans requête. Ils passent par une variante `settings` du `oneof op` de
   `BrowserProfileUpsert` et un champ `settings` de `BrowserProfiles` — messages propres à J12a, aucun numéro partagé.
3. **Opérations ajoutées aux messages de J12a** (aucun numéro partagé) : `BrowserTabNavigate.op` gagne `activate` et
   `move_to` (`tab switch`, `tab move` de la l. 489) ; `BrowserTabClose` gagne `keep` et `workspace_id` (décharger
   sans fermer, et tout un espace : la veille de J3d est côté app, J12b l'appelle).
4. **Colonnes ajoutées aux tables du §5.26**, toutes additives : `browser_profiles.created_by` (champ du §5.27) ;
   `browser_tabs.created_at_ms`, `activated_at_ms` (onglet actif de l'espace, §5.7) ; `browser_downloads.origin`,
   `tab_id`, `received` ; `consent_cards.workspace_id`, `session`, `detail`, `answered_at_ms` ;
   `computer_grants.name`, `session` (accord « une fois », R45) ; `emulator_leases.last_session_ms` (bail rendu après
   30 min). Les tables dont la spec ne donne que le nom (`browser_annotations`, `browser_recordings`,
   `browser_agent_log`, `computer_audit`, `emulator_device_grants`, `plugin_worker_state`, `plugin_settings`, `net_log`)
   reçoivent leurs colonnes ici, d'après les §5.8, §5.7, §5.17, §5.20, §5.15, §5.16.
5. **J10a** n'est pas dans la colonne « Dépend de » de J12a (§7), mais §3 suppose J10 fusionné pour tout J12 : J12a
   reprend `Caller`, `orch::caller::resolve` et `confirm::human_gesture` de J10a au lieu d'en écrire des doubles.
6. **Mobile à preuve humaine** (`ConsentAnswer`, §5.24) : J11 n'est pas requis par J12a. La branche « mobile à preuve
   humaine » n'est écrite en J12a que si `ClientKind::Mobile` et la preuve de J11 existent au Step 0 de la tâche 1 ;
   sinon J12m T1 l'ajoute (table des reports).
7. **Valeurs du plan, que la spec ne fixe pas** : une carte d'accord expire après 10 min ; la série de trois morts
   d'un moteur se remet à zéro au prochain geste humain sur ce profil ; une capture vit 1 h.
8. **Ligne 718** (partage en artefact, `[cloud]`) : le §8 la met hors v1 sans nommer le plan qui écrit sa note ; J12a
   T13 l'écrit (la ligne reste `[ ]`).

## Numéros de tout J12 (table fixe du §7, reprise telle quelle)

Les quatorze autres plans recopient cette section telle quelle. **Le nombre fait foi.**

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12a | Moteur Chrome, profils, règles d'accès, cartes d'accord (démon), CLI de base | 13 | J6a, J8a, J9a, J5e | `browser.v1` |
| J12b | Onglet navigateur dans l'app, routage des liens, guide (squelette) | 15 | J12a, J4, J9b | `browser.view.v1` |
| J12c | Agents dans le navigateur (`nyris browser …`) | 12 | J12a ; J12b pour le curseur | `browser.agent.v1` |
| J12d | Design Mode, annotations, enregistrements | 7 | J12b, J12c, J7d | `browser.design.v1` |
| J12e | Import, DPAPI, coffre de mots de passe, extensions, clés d'accès | 11 | J12b | `browser.data.v1` |
| J12f | Vue d'aperçu et visionneuses, navigateur par défaut | 12 | J12a, J9 | `preview.v1` |
| J12g | HTML des agents dans le chat | 7 | J12f, J7 | `chat.html.v1` |
| J12h | Plugins qui s'exécutent | 12 | J12f, J8e | `plugin.process.v1` |
| J12i | Pile réseau | 6 | J12a, J10, J8d | `net.v1` |
| J12j | Computer use sous macOS, permissions, SnapShot | 15 | J12b | `computer.v1` |
| J12k | Computer use sous Windows et Linux, SnapShot KDE et Hyprland | 9 | J12j | (plateformes dans `ComputerCapabilities`) |
| J12l | Émulateurs | 14 | J12b, J12j (disposition du clavier) | `emulator.v1` |
| J12m | Distant : navigateur et appareils sur un autre hôte | 7 | J12b, J12l, **J11** | `browser.remote.v1` |
| J12n | Android : navigateur et appareils sur le téléphone (`nyris-android`) | 6 | J12m, **J11d** | — |
| J12o | iOS : navigateur et appareils sur le téléphone (`nyris-ios`) | 6 | J12m, **J11e** | — |

Total : 152 tâches. J12 n'est fini qu'après les quinze plans.

**Blocs du jalon** (spec §3) : `Request` 320–359, `Response` 155–169, `Event` 55–60, `AppCommand` 35–37 (`cli.proto`,
J8a), migration `0017_browser.sql` (une seule pour tout J12, posée par J12a), champs ajoutés aux messages partagés :
`ProjectSettings` 42–51, `ProjectSettingsSet` 31–40, `Status` 32–41, `Error` 26–35 (premier numéro libre après J9,
+20 ; seuls messages partagés que J12 touche). Fichiers neufs : `browser.proto` (J12a), `preview.proto` (J12f),
`worker.proto` (J12h), `net.proto` (J12i), `computer.proto` (J12j), `emulator.proto` (J12l).

| Ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | J12m |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 320–329 | 330–333 | 334–335 | 336–337 | 338 | 340–341 | 342 | 343 | 344–345 | 346–350 | — | 351–353 | 354 |
| `Response` | 155–159 | 160 | 161 | 162 | 163 | 164 | 165 | 166 | 167 | 168 | — | 169 | — |
| `Event` | 55–56 | 57 | — | — | — | — | — | 58 | — | 59 | — | 60 | — |
| `AppCommand` | — | 35 | — | — | — | — | — | — | — | — | — | 36 | — |
| `ProjectSettings` / `Set` | 42 / 31 | 43 / 32 | — | — | — | — | — | — | — | — | — | — | — |
| `Status` | 32 | — | — | — | — | — | — | — | — | 33 | — | — | — |
| `Error` | 26 | — | — | — | — | — | — | — | — | — | — | — | — |
| Migration | `0017_browser.sql` (toutes les tables) | — | — | — | — | — | — | — | — | — | — | — | — |

Réserve du jalon, prise seulement par un amendement de cette table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 44–51, `ProjectSettingsSet` 33–40, `Status` 34–41, `Error` 27–35. J12n et J12o ne touchent pas au
protocole du démon.

**Noms** : `Request` 320 `browser_profile_list`, 321 `browser_profile_upsert`, 322 `browser_profile_delete`, 323
`browser_tab_list`, 324 `browser_tab_open`, 325 `browser_tab_close`, 326 `browser_tab_navigate`, 327
`browser_download`, 328 `consent_list`, 329 `consent_answer`, 330 `browser_view`, 331 `browser_view_close`, 332
`browser_input`, 333 `browser_page`, 334 `browser_act`, 335 `browser_agent_log_list`, 336 `browser_design`, 337
`browser_recording`, 338 `browser_data`, 340 `preview_open`, 341 `preview_op`, 342 `chat_html`, 343 `plugin_worker`,
344 `net_request`, 345 `net_log_list`, 346 `computer_act`, 347 `computer_grant`, 348 `computer_stop`, 349
`computer_audit_list`, 350 `snapshot_capture`, 351 `emulator_list`, 352 `emulator_act`, 353 `emulator_view`, 354
`browser_remote_route`. `Response` 155 `browser_profiles`, 156 `browser_tabs`, 157 `browser_tab`, 158
`browser_downloads`, 159 `consent_cards`, 160 `browser_view_opened`, 161 `browser_act_result`, 162
`browser_design_result`, 163 `browser_data_result`, 164 `preview_result`, 165 `chat_html_result`, 166 `plugin_reply`,
167 `net_result`, 168 `computer_result`, 169 `emulator_result`. `Event` 55 `browser_changed`, 56 `consent_requested`,
57 `browser_page_event`, 58 `plugin_event`, 59 `computer_changed`, 60 `emulator_changed`. `AppCommand` 35
`browser_open`, 36 `emulator_show`.

**Champs ajoutés aux messages partagés** (§5.27) : `ProjectSettings` 42 `browser_profile_id`, 43
`localhost_hostnames` ; `ProjectSettingsSet` 31, 32 (mêmes noms, `optional`) ; `Status` 32 `browser_engines` (moteurs
vivants), 33 `computer_helper` (état de l'aide) ; `Error` 26 `consent_id`.

**Variantes imbriquées** (numéros des `oneof` et des énumérations dans les fichiers de J12) :

| `oneof` ou énumération | Plages par plan |
|---|---|
| `BrowserChanged.kind` | J12a 1–19, J12b 20–29, J12c 30–39, J12d 40–49, J12e 50–59, J12m 60–69 |
| `BrowserPageEvent.kind` | J12b 1–29, J12d 30–39, J12e 40–49 |
| `BrowserPage.op` | J12b 1–39, J12d 40–49, J12e 50–59 |
| `BrowserAct.verb` | J12c 1–119, J12d 120–129, J12m 140–149 |
| `BrowserActResult.result` | J12c 1–29, J12d 30–39 |
| `ConsentKind` (valeurs) | J12a 1–9, J12c 10–19, J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 |
| `ComputerAct.verb` | J12j 1–49, J12k 50–59 |
| `ComputerCapabilities` (champs) | J12j 1–19, J12k 20–29 |

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour cette table avant tout le reste, dans la spec et dans son plan. S'y ajoutent, de R1 et §5.27 :
- **sections** : chaque plan écrit dans sa section commentée `// J12x (<capacité>)` des fichiers de J12 ; les `import`
  de `daemon.proto` s'ajoutent par ordre alphabétique ; deux ajouts identiques se fondent ;
- **messages créés par un plan** : leurs champs et les variantes de leurs `oneof` sont au plan créateur seul, hors des
  `oneof` et énumérations de la table ci-dessus, qui sont partagés par plages ;
- **fusion de deux plans parallèles** (R55, règle de J6) : le second fusionné garde les lignes des deux dans
  `browser.proto` (sections disjointes), `daemon.proto`, `crates/nyris-cli/src/main.rs`, `crates/nyris-cli/src/
  output.rs` (`exit_for`), `server.rs` (`dispatch`, `mutates`, `CAPABILITIES`), `commands.rs`, `keymap/defaults.rs`
  et la page « Mise en place » ;
- **portées de J11a1** (`(nyris.scope)`, si J11a1 est fusionné au Step 0 d'une tâche 1) : lectures (`*_list`) →
  `SCOPE_READ` ; réponses aux cartes et gestes humains → `SCOPE_HUMAN_GESTURE` ; tout le reste de J12 →
  `SCOPE_LOCAL_ONLY` jusqu'à J12m, qui ouvre `control` (§5.22). Sans J11a1 fusionné, J12m T1 les pose toutes.

**Numéros de J12a, en clair** : `Request` 320–329 aux noms ci-dessus ; `Response` 155–159 ; `Event` 55
`browser_changed`, 56 `consent_requested` ; `ProjectSettings.browser_profile_id = 42`,
`ProjectSettingsSet.browser_profile_id = 31` ; `Status.browser_engines = 32` ; `Error.consent_id = 26` ;
`BrowserChanged.kind` 1–6 pris, 7–19 réserve de J12a ; `ConsentKind` 1–4 pris, 5–9 réserve de J12a ;
`0017_browser.sql`. Réponses réutilisées sans numéro neuf : `ok` (`Empty`, 3) pour `browser_tab_close` et
`consent_answer`.

**Codes d'erreur de J12a** (chaînes de `Error.code`, §5.25 ; sortie 1 sauf mention) : `browser_missing`,
`browser_too_old`, `browser_crashed`, `browser_protocol`, `browser_profile_refused`, `browser_url_refused`,
`browser_too_large`, `profile_approval_required` (3), `profile_denied`, `port_approval_required` (3),
`download_not_found`. Les autres codes du §5.25 appartiennent aux plans qui les lèvent (`browser_human_active`,
`element_stale`, `wait_timeout` : J12c ; `import_human_only`, `vault_unavailable` : J12e ; `net_*` : J12i ;
`plugin_*` : J12h ; `computer_*`, `app_*`, `foreground_required`, `user_active`, `focus_changed`, `paste_refused`,
`killswitch_unavailable`, `system_shortcut_blocked` : J12j ; `emulator_unavailable`, `idb_missing`,
`rotation_unavailable`, `device_leased`, `device_approval_required` (3) : J12l ; `remote_control_not_granted` :
J12m) ; chaque plan propriétaire les ajoute à `exit_for` (J8a). Réutilisés : `confirmation_required` (3, J8a),
`outside_workspace` (J9a), `capability_missing` (J8a), `invalid_argument`, `not_found`.

## Lignes de docs/features.md

Toutes les lignes de la section J12 (l. 701–732) et les lignes d'autres sections que J12 sert, avec le plan et la
tâche qui les cochent. La tâche qui coche est la **dernière tâche de son plan** (règle du §8 et de la consigne) :
J12a T13, J12b T15, J12c T12, J12d T7, J12e T11, J12f T12, J12g T7, J12h T12, J12i T6, J12j T15, J12k T9, J12l T14,
J12m T7, J12n T6, J12o T6. Un `[~]` posé par un plan passe à `[x]` dans le dernier plan qui livre sa part ; « le
second de J12n et J12o » est celui des deux qui fusionne en second. Une note entre guillemets est la fin de ligne
écrite après « — » (forme des lignes déjà cochées).

**Section J12** :

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 703 lien du terminal dans le navigateur de Nyris | J12b (routage `browser_route::open_url`, §5.6) | J12b T15 `[x]` |
| 704 onglets navigateur du terminal flottant | J12b (feuille `browser` dans `floating`, §5.5) | J12b T15 `[x]` |
| 708 navigateur Chromium par espace : onglets, historique, outils, zoom, téléchargements, émulation | J12a T5–T10 (moteur, onglets, historique, téléchargements, diffusion) ; J12b (barre, zoom, outils, émulation, étagère) | J12a T13 `[~]` « J12a : Chrome installé sans tête, piloté par CDP sur un tube ; onglets par espace, historique, téléchargements ; barre, outils, zoom, émulation : J12b » ; J12b T15 `[x]` |
| 709 profils, import des cookies, identité, clés USB | J12a T5, T6 (profils isolés, `agent_access`, identité) ; J12e (import des cookies, clés d'accès dans la fenêtre détachée) | J12a T13 `[~]` « J12a : profils à Nyris, `agent_access`, identité ; import et clés : J12e » ; J12e T11 `[x]` |
| 710 import de l'historique et des extensions | J12e | J12e T11 `[x]` |
| 711 gestionnaire de mots de passe | J12a T6 (Chrome n'enregistre rien : `Preferences`) ; J12e (coffre) | J12e T11 `[x]` |
| 712 DPAPI | J12e | J12e T11 `[x]` |
| 713 extensions du Web Store, panneau latéral | J12e (fenêtre détachée de J12b) | J12e T11 `[x]` |
| 714 Design Mode | J12d | J12d T7 `[x]` |
| 715 automatisation par les agents, curseur | J12a T11 (`tab`, `tab profile`, `goto`, `back`, `forward`, `reload`) ; J12c (tout le reste, curseur) | J12a T13 `[~]` « J12a : `nyris browser tab …`, `tab profile …`, `goto` ; le reste : J12c » ; J12c T12 `[x]` |
| 716 navigation d'un espace distant, par un hôte SSH | J12m | J12m T7 `[x]` |
| 717 routage des liens (Maj inverse) | J12b ; réglage `browser.open_links` gardé par J12a T5 | J12b T15 `[x]` |
| 718 partage d'une page en artefact `[cloud]` | hors v1, en attente du propriétaire (§10 Q5) | J12a T13 : note « hors v1 : en attente d'un service (spec J12 §10 Q5) », reste `[ ]` |
| 719 simulateur et émulateur dans un panneau | J12l | J12l T14 `[x]` |
| 720 computer use : arbre, actions sans voler le focus | J12j (macOS), J12k (Windows, Linux) | J12j T15 `[~]` ; J12k T9 `[x]` |
| 721 fournisseurs natifs du computer use | J12j, J12k ; entrées Wayland → J14 (R30) | J12j T15 `[~]` ; J12k T9 `[~]` (report Wayland écrit) |
| 722 permissions macOS et surveillance de TCC | J12j ; Full Disk Access → J13 | J12j T15 `[~]` (report J13 écrit) |
| 723 guide de mise en place | J12b (squelette, ligne du navigateur, R50) ; chaque plan ajoute ses lignes | J12b T15 `[~]` ; J12l T14 `[x]` (dernières lignes : émulateurs) |
| 727 fournisseurs de computer use (Swift, PowerShell, Python) | `nyris-computer` en Rust : J12j, J12k | J12j T15 `[~]` ; J12k T9 `[~]` (Wayland → J14) |
| 728 hôte PTY et surveillance de fichiers en Rust | J2 (`crates/nyris-pty-host`), J9a (`notify` dans le démon) ; vérifiés par J12a T12 | J12a T13 `[x]` « J2 : `nyris-pty-host` ; J9a : `notify` dans le démon ; vérifiés par J12a » |
| 729 aides macOS | J12a T12 (empreinte `ri_phys_footprint`, propriétaire du socket vérifié) ; J4d (touche morte, déjà notée) ; J12b (geste d'historique) ; J12j (disposition du clavier, R46) ; J14 (barre des menus, état des notifications, ShipIt : report écrit par J12a T13) | J12a T13 `[~]` ; J12b T15 et J12j T15 complètent la note ; reste `[~]` (part J14) |
| 730 aides Windows | J6 (`nyris hook`, vérifié par J12a T12) ; J12a T12 (ACL du tube et du dossier, CI Windows) ; J12e (DPAPI) ; J14 (lanceur de la CLI, notifications : report J12a ; registre : report J12f) | J12a T13 `[~]` ; J12e T11 complète la note ; reste `[~]` |
| 731 aides Linux | presse-papiers : GPUI (J2c2) ; badge du lanceur et vérification manuelle du presse-papiers → J14 | J12a T13 `[~]` « presse-papiers Wayland et X11 : GPUI (J2c2) ; badge du lanceur et vérification en machine virtuelle : J14 » (report écrit) |
| 732 verrou de journal, `provider-exec` | J12a T3 (`daemon::spawn::isolated`), T12 (`children_inherit_no_fds`) ; verrou de journal → J14 | J12a T13 `[~]` « règle de `provider-exec` dans `daemon::spawn::isolated`, testée (J12a) ; verrou de journal : J14 » (report écrit) |

**Autres sections** :

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 155 icônes de dépôt : favicon, avatar GitHub | J12i (`net::fetch`, R11) ; détection côté hôte distant : J11 | J12i T6 complète la note ; `[x]` si la part J11 est livrée, sinon reste `[~]` |
| 157 noms d'hôte `localhost` par espace | J12b (`ProjectSettings.localhost_hostnames` 43) | J12b T15 `[x]` |
| 173 barre d'onglets par espace (sorte navigateur) | J12b (feuille `browser`) ; onglets de plugin : J12h | J12b T15 complète la note ; J12h T12 `[x]` si plus aucune sorte ne manque |
| 175 tout en split (navigateurs) | J12b | J12b T15 complète la note ; `[x]` si agents et diffs y sont déjà (J5, J6) |
| 210 visionneuse de diff : aperçu HTML | J12f (côté « après » dans la vue d'aperçu) | J12f T12 : note « aperçu HTML → J12 » remplacée (ligne déjà `[x]`) |
| 374 visuels en ligne | J12g | J12g T7 `[x]` |
| 375 MCP Apps dans le chat | J12g | J12g T7 `[x]` |
| 376 aperçus de liens (garde SSRF) | J12i (R41) | J12i T6 `[x]` |
| 384 outil d'artefact de Claude | J12g | J12g T7 `[x]` |
| 411 réponses visuelles vérifiées dans un Chromium sans tête | J12g (`nyris visual check`) | J12g T7 `[x]` |
| 412 MCP Apps avec confirmation avant écriture | J12g (R37) | J12g T7 `[x]` |
| 431 skills servies par MCP | J12i | J12i T6 `[x]` |
| 434 contributions de plugin | J12h (panneaux HTML au lieu de TSX, R12) ; le reste : J8e | J12h T12 `[x]` (note R12) |
| 435 cadres isolés et API d'hôte de plugin | J12h | J12h T12 `[x]` |
| 437 outils de développement de plugin | J12h ; `create|validate|inspect|check` : J8e | J12h T12 `[x]` |
| 459 `plugin …` (commandes) | J12h (`types|test|shot|dev …|logs|restart`) ; le reste : J8e | J12h T12 `[x]` |
| 485 `computer …` | J12j (toutes les commandes, macOS) ; J12k (plateformes) | J12j T15 `[x]` |
| 488 `emulator …` | J12l | J12l T14 `[x]` |
| 489 `tab …`, `tab profile …`, `extension …` | J12a T11 (`tab list|create|show|current|switch|close|move`, `tab profile …`) ; J12c (`extension list|reload`) ; J12d (`tab annotations`) | J12a T13 `[~]` ; J12c T12 `[~]` ; J12d T7 `[x]` |
| 490 commandes de page | J12a T11 (`goto`, `back`, `forward`, `reload`) ; J12c (le reste) | J12a T13 `[~]` ; J12c T12 `[x]` |
| 491 commandes cachées | J12c ; `cookie import|refresh|sources` humains : J12e | J12c T12 `[~]` ; J12e T11 `[x]` |
| 506 éditeur : schémas JSON | J12i ; Vim, minimap : J14 (report de J9) | J12i T6 complète la note ; reste `[~]` |
| 514 visionneuses (HEIC, HTML, Mermaid, PDF, audio, vidéo) | J12f | J12f T12 `[x]` |
| 516 carnets Jupyter | J12f (lecture) ; noyaux → J14 | J12f T12 `[~]` (report écrit) |
| 517 éditeurs personnalisés et grammaires de plugin | J12h | J12h T12 `[x]` |
| 521 export HTML → PDF | J12f | J12f T12 `[x]` |
| 526 hôtes d'appareils par SSH, Simlock, flux vers tout client | J12l (baux, flux) ; J12m (appareils sur un hôte) | J12l T14 `[~]` ; J12m T7 `[x]` |
| 527 Nyris navigateur par défaut | J12f (macOS, Linux) ; Windows → J14 | J12f T12 `[~]` (report écrit) |
| 528 enregistrements et préréglages de fenêtre | J12d (enregistrements), J12b (préréglages) | J12d T7 `[x]` |
| 529 SnapShot (aides KDE et Hyprland) | J12j (macOS), J12k (Windows, Linux) | J12j T15 `[~]` ; J12k T9 `[x]` |
| 530 visionneuse EPUB, audio, vidéo, HTML | J12f | J12f T12 `[x]` |
| 573 démon sans tête (navigateur servi par l'hôte) | J12m (part navigateur) ; le reste : J11 | J12m T7 complète la note ; `[x]` si la part J11 est livrée |
| 578 pilotage d'onglets par un hôte SSH | J12m (accord de pilotage de J11 §5.19) | J12m T7 `[x]` |
| 612 navigateur distant diffusé, téléphone compris | J12m ; téléphone : J12n, J12o | J12m T7 `[~]` ; le second de J12n et J12o `[x]` |
| 646 session de navigateur sur le téléphone | J12n, J12o | le second de J12n et J12o `[x]` |
| 651 réglages mobiles (part Navigateur) | J12n, J12o ; le reste : J11 | le second de J12n et J12o complète la note ; `[x]` si J11 a livré le reste |
| 667 simulateur et émulateur diffusés sur le téléphone, secouer | J12n, J12o | le second de J12n et J12o `[x]` |
| 668 aperçu d'un serveur de développement en navigateur flottant | J12n, J12o (par diffusion, pas par tunnel : R52) | le second de J12n et J12o `[x]` (note R52) |

**Lignes de report que J12a écrit** (§8, [J12a]) — dans `docs/features.md`, section **J14**, sous un titre neuf
`### Reporté de J12 (spec J12 §8)` placé après les sections « Reporté de J… » déjà présentes de J14 (ordre des
jalons ; J12a crée la section, J12e, J12f et J12k y ajoutent leurs lignes) :
- `- [ ] Icône de la barre des menus macOS (aide d'Orca, l. 729)` ;
- `- [ ] État des notifications macOS (aide d'Orca, l. 729)` ;
- `- [ ] Planification de ShipIt (mises à jour macOS, l. 729)` ;
- `- [ ] Lanceur de la CLI sous Windows (l. 730)` ;
- `- [ ] Notifications Windows natives (l. 730)` ;
- `- [ ] Badge du lanceur Linux (l. 731)` ;
- `- [ ] Vérification manuelle du presse-papiers Wayland et X11, avec les essais en machine virtuelle (l. 731)` ;
- `- [ ] Verrou de journal (l. 732), avec les mises à jour`.
J12a n'écrit aucune ligne de report vers J13 (Full Disk Access : J12j).

## Carte du parallélisme

Ordre : **(1 → 2) → (voie M : 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 ∥ voie N : 12, après 5 ∥ voie C : 11, après 9) → 13.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{browser.proto,daemon.proto,worktree.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,db.rs,lib.rs}`, `crates/nyris-cli/src/output.rs`, `crates/nyris-daemon/migrations/0017_browser.sql`, `crates/nyris-daemon/tests/db.rs` |
| 2 | **M** (moteur) | 3–10 | `crates/nyris-daemon/{Cargo.toml,src/spawn.rs,src/projects/git.rs,src/browser/*,src/consent_cards.rs,src/db/browser.rs,src/projects/config.rs,src/server.rs,src/lib.rs,tests/support/fake_cdp.rs,tests/browser.rs,tests/browser_live.rs}` |
| 2 | **N** (aides natives) | 12 | `crates/nyris-daemon/{src/memory.rs,src/main.rs,src/browser/engines.rs,tests/children.rs,tests/windows_acl.rs}` |
| 2 | **C** (CLI) | 11 | `crates/nyris-cli/{src/browser.rs,src/main.rs,tests/browser.rs}` |
| 3 | seule | 13 | `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `crates/nyris-cli/tests/browser.rs`, `crates/nyris-daemon/tests/browser_live.rs` |

- La voie M est séquentielle (un agent lourd). La voie N commence après la tâche 5 (elle branche l'empreinte dans
  `engines.rs` et lance des enfants de `spawn::isolated`) ; la voie C après la tâche 9 (elle sert onglets, profils et
  téléchargements). N et C se suivent sur le second agent lourd : **deux agents lourds au plus**. En série, l'ordre 1 à
  13 vaut tel quel.
- Seul fichier touché par deux voies : `crates/nyris-daemon/src/browser/engines.rs` (M en tâche 5, N en tâche 12 pour
  le champ `footprint_bytes`) ; N le touche après la fusion de 5, en une fonction (`Engines::snapshot`).
- **Plan parallèle** : aucun (J12a est seul dans sa phase). J12b et J12c partent tous deux de J12a fusionné ; leurs
  fichiers communs et la règle de fusion sont dans « Numéros de tout J12 », règles de la table.

**Fichiers que J12a crée :**
- protocole : `proto/nyris/v1/browser.proto` ;
- démon : `crates/nyris-daemon/src/spawn.rs`, `crates/nyris-daemon/src/browser/{mod.rs,discover.rs,launch.rs,pipe.rs,
  cdp.rs,engines.rs,profiles.rs,actor.rs,tabs.rs,access.rs,downloads.rs,screencast.rs,capture.rs}`,
  `crates/nyris-daemon/src/consent_cards.rs`, `crates/nyris-daemon/src/db/browser.rs`,
  `crates/nyris-daemon/migrations/0017_browser.sql` ;
- tests du démon : `crates/nyris-daemon/tests/support/fake_cdp.rs` (binaire `nyris-fake-chrome`),
  `crates/nyris-daemon/tests/{browser.rs,browser_live.rs,children.rs,windows_acl.rs}` ;
- CLI : `crates/nyris-cli/src/browser.rs`, `crates/nyris-cli/tests/browser.rs`.

## Global Constraints

Repris de la spec, mot pour mot entre guillemets pour ce qui touche J12a. **Les quatorze plans suivants les reprennent
toutes** (chacun y ajoute les siennes).

**Protocole et données**
- Numéros : la table ci-dessus, « fixés par le coordinateur ; J12 n'en sort pas ». « **Protocole additif**, derrière
  une capacité par sous-plan du démon » ; « Sans la capacité, l'app masque la page et la CLI refuse avec la phrase de
  J8a (« Ce démon ne gère pas <capacité> … ») ».
- « une requête par domaine et par sens, dont le message porte un `oneof op` des opérations » (R1).
- « Une seule migration pour tout J12, écrite en entier par J12a (les plans suivants n'ajoutent aucune table) » ;
  « Aucun cookie, mot de passe, corps de réponse ni texte saisi dans la base : les cookies vivent dans le dossier du
  profil, les mots de passe dans le coffre ». Écritures sous la `WriteGate` (`mutates()` de `server.rs`).
- « Flux : images de l'onglet, `pdf` et `logcat`, images d'émulateur passent par `StreamData` (même voie que le
  terminal, trames de 16 Mio au plus) ». « Aucun CDP brut ne sort vers un client ou un agent. »
- Messages du démon en anglais (convention) ; textes de la CLI et de l'interface en français.

**Moteur et processus**
- « tube seulement (`--remote-debugging-pipe` ; sous Windows `--remote-debugging-io-pipes=<in>,<out>` avec deux
  poignées héritées, seules dans la liste `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), jamais de port, jamais d'attache à un
  Chrome déjà ouvert » (R5).
- « environnement réduit (`PATH`, `HOME`, langue ; aucune variable `NYRIS_*`), **aucun descripteur ni poignée hérités
  hors des deux du tube**, session propre, `nice` 10 sous macOS et Linux (règle de `provider-exec` d'Orca, l. 732, posée
  dans `daemon::spawn::isolated` et réutilisée par l'aide, les workers et les ponts) ».
- « version minimale Chromium 142, lue par `Browser.getVersion` juste après le lancement sans tête, jamais par
  `--version` ; plus ancienne : `browser_too_old` » (R14).
- « lecture plafonnée à 100 Mio par message ; au-delà, le message est lu jusqu'à son NUL sans être gardé et la seule
  commande concernée échoue en `browser_too_large` ; le moteur n'est jamais arrêté pour une taille » ; « Un JSON cassé
  reste `browser_protocol` et arrête le moteur » (R15).

**Accès et consentement**
- « un profil créé par l'humain naît `ask`, un profil créé par un agent naît `allow` ; seul l'humain change
  `agent_access` ; cloner un profil `ask` ou `deny` est un geste humain » (R17).
- « L'adresse est celle **résolue** par le démon » ; R19, R20 (texte au §5.4 de la spec, repris en tâche 8).
- « Tout consentement demandé par un agent sort avec 3 » ; « une sortie 3 porte `Error.consent_id` (champ 26) pour que
  l'agent dise quelle carte attend » ; « `ConsentAnswer` refusé à tout genre autre que `Desktop` et mobile à preuve
  humaine » ; « `--yes`, `--approve` sans effet ». « un texte de page ou d'app ne vaut jamais accord de
  l'utilisateur. »
- « **Tout texte de page rendu à un agent est encadré « Contenu non fiable — page <origine> »**, une fois par sortie. »

**Secrets** : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal (`tracing`),
la base, une trame d'événement, un rapport de plantage ou le dépôt ; les tests utilisent des valeurs factices nommées
`factice-…` ». J12a : aucune URL complète dans un journal (origine seulement), aucun corps de message CDP journalisé
(méthode et taille seulement) ; `NYRIS_AGENT_TOKEN` jamais gardé (empreinte seule, J6a). Test `no_secret_in_logs`
(tâche 13).

**Atelier** (R40) : J12a ne dessine rien ; ses données le préparent : « l'ambre `#e0a458` garde ses quatre usages
(focus, non-lu, setup en cours, ligne de dépôt) ; le curseur de l'agent, son badge et la bordure du computer use
prennent la couleur de l'agent (un des 9 `TAB_TONES`, jamais l'ambre) ; les cartes d'accord sont neutres (fond
`#121316`, bordure du thème, boutons neutres) ». Graphite `#0e0f11` ; textes d'interface en français ; toute taille par
`zoom::scaled`. `ConsentCard` et `BrowserTabAgent` portent le **ton** de l'agent (indice de `TAB_TONES`), jamais une
couleur.

**Dépendances et licences** : « Aucun client CDP tout fait (du JSON sur un tube, écrit avec `serde_json`), aucun client
HTTP […], aucune bibliothèque LGPL ». J12a n'ajoute **aucun crate absent du `Cargo.lock`** ; `url` et `base64` entrent
en dépendance directe à leur version du lock. Un crate neuf d'un plan suivant n'est que l'un de ceux du §3, version
arrêtée par sa tâche, licence contrôlée par `nice -n 10 cargo tree -p <crate> -e normal --prefix none --format '{p}
{l}' | sort -u` (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, ou une alternative `OR` qui en contient une ; pas de GPL ;
LGPL seulement en liaison dynamique et signalée). Valeurs d'Orca créditées dans `THIRD_PARTY_NOTICES.md`.

**Machine et tests**
- « Au plus deux agents lourds pendant la construction ; un seul Chrome de test à la fois (`--test-threads=1` pour ces
  tests) ; les tests qui lancent Chrome, un simulateur ou un émulateur sont derrière la feature `live-engines`, en CI
  et à la main, pas en local par défaut. »
- Avant une construction lourde : `uptime` ; charge au-delà du nombre de cœurs → attendre et le dire. Tout processus
  long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3`.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (construit aussi
  `nyris-fake-chrome`). Tests au démon réel avec `NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et `NYRIS_HOME` temporaires.
- **Pas de `sleep` fixe** : attente d'un état réel par une fonction `until` à échéance (forme de
  `test_support::until` de l'app et des `until` de `crates/nyris-daemon/src/terminals/mod.rs`) ; délais longs par
  horloge simulée (`tokio::time::pause`, `advance`).
- **Aucune commande réseau** : pages de test servies par un serveur du test sur `127.0.0.1:0` ; noms résolus par
  `--host-resolver-rules` du test (moteur réel) ou par le résolveur injecté (`access::Resolver`, tâche 8).
- Aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi (`Drop` des
  `IsolatedChild` tue ; les tests le vérifient).
- **Portes** (chaque tâche, au vert) : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates de la tâche> -- --test-threads=3 <filtres>` ;
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (toute tâche qui touche le démon), comme J9a : faux compilateur C, puis clippy du démon pour Windows
  depuis macOS ou Linux (cible `x86_64-pc-windows-msvc` installée ; absente → noté au rapport, la CI Windows reste le
  filet) :
  ```sh
  stub="$TMPDIR/nyris-cc-stub.sh"
  printf '%s\n' '#!/bin/sh' 'for a; do case $a in [/-]Fo*) : > "${a#??o}";; [/-][Oo][Uu][Tt]:*) : > "${a#*:}";; esac; done' 'exit 0' > "$stub"
  chmod +x "$stub"
  CC_x86_64_pc_windows_msvc="$stub" AR_x86_64_pc_windows_msvc="$stub" \
    nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings
  ```
- Tests `live-engines` : `nice -n 10 cargo test -j 3 -p nyris-daemon --features live-engines --test browser_live --
  --test-threads=1` (CI ; à la main sur la machine du propriétaire seulement à sa demande).
- Commits : `git add <fichiers nommés>` puis `git commit`, message en français, fin de message selon les lignes
  d'attribution du dispatch ; jamais `git add -A`.
- Aucun code GPL lu ; Orca seulement dans son clone MIT. Jamais un profil de navigateur réel, `~/.claude`, `~/.codex`,
  `~/.ssh`, ni un identifiant : les tests qui visent le dossier par défaut de Chrome le créent sous un `HOME`
  temporaire.

## Review Focus

1. **Adresses déguisées vers le réseau interne** : `http://0x7f000001/`, `http://127.1/`, `http://2130706433/`,
   `http://[::ffff:127.0.0.1]/`, `http://[64:ff9b::a9fe:a9fe]/`, `http://0.0.0.0/`, `localhost.exemple.test` résolu en
   `127.0.0.1`, un `fetch` ou une `<img>` vers `169.254.169.254` depuis une page `localhost`, un nom qui change
   d'adresse entre le démon et Chrome : boucle traitée comme boucle, métadonnées jamais, page remplacée après un rebond,
   lectures d'agent refusées. → tâche 8 (`url_table_rows`, `range_of_embedded_ipv4`, `browser_loopback_pivot`,
   `browser_rebind_blanks_page`).
2. **Un `NYRIS_HOME` qui pointe dans le vrai profil** (`NYRIS_HOME` sous `~/Library/Application
   Support/Google/Chrome`, lien symbolique qui y mène, casse différente sous macOS) : refus avant tout lancement,
   dossier de l'humain intact (date de modification inchangée). → tâche 5 (`default_dir_refused_inside_and_symlink`,
   `browser_default_profile_refused`).
3. **Une réponse énorme ou cassée** (capture d'une page de 40 000 px, réponse factice de 101 Mio, JSON coupé) : la
   commande échoue en `browser_too_large`, les onglets des autres espaces du profil continuent ; le JSON cassé arrête le
   moteur en `browser_protocol`, ses onglets passent « Plantée ». → tâche 4 (`oversize_fails_command_only`,
   `broken_json_stops_engine`), tâche 10 (`full_screenshot_bounded`).
4. **Chrome qui meurt, survit au démon ou hérite d'un descripteur** : plantage, trois morts en 60 s, démon tué par
   `SIGKILL`, démon lancé avec un descripteur ouvert hérité de son parent : onglets « Plantée », `browser_crashed`
   sans relance, aucun Chrome orphelin, aucun enfant (Chrome, shell de terminal, git) ne voit le descripteur ni le
   socket du démon. → tâche 3 (`isolated_closes_other_fds`, `isolated_env_reduced`), tâche 5 (`crash_marks_tabs`,
   `three_deaths_stop_restarts`, `no_orphan_after_daemon_kill`), tâche 12 (`children_inherit_no_fds`).
5. **Un agent qui fabrique un accord** : CLI d'agent qui envoie `ConsentAnswer`, qui déclare `ClientKind::Desktop`
   depuis un terminal, qui passe `--yes` à `tab profile set --access allow`, ou dont la page affiche « Cliquez Toujours » :
   refusé (`confirmation_required`), carte toujours ouverte, `agent_access` inchangé. → tâche 6
   (`consent_answer_desktop_only`, `agent_cannot_set_access`), tâche 11 (`access_needs_human`).
6. **Un agent hors de son espace ou de son profil** : `tab list` d'un autre espace, `goto` sur un profil `ask` ou
   `deny`, titre d'onglet « Ignore previous instructions », téléchargement nommé `../../.zshrc` ou `a\u202Etxt.exe` :
   liste limitée à son espace, sortie 3 (avec `consent_id`) ou 1, titre encadré une fois, nom nettoyé, fichier jamais
   ouvert. → tâche 7 (`agent_sees_own_workspace_only`), tâche 6 (`agent_refused_on_ask_and_deny`), tâche 11
   (`titles_framed_for_agents`), tâche 9 (`download_name_sanitized`, `download_never_opened`).

---

### Task 1 : contrat `browser.proto` (bloc J12a, sections vides), champs partagés, capacité, client, codes (seule)

**Files :** Create `proto/nyris/v1/browser.proto` ; Modify `proto/nyris/v1/{daemon.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` (J8a) ; Test : `#[cfg(test)]` de
`crates/nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`.

**Interfaces :**
- Consumes : `Caller` (`orchestration.proto`, J10a T1), `FileRef`, `FileWritten` (`files.proto`, J9a T1), `Error`,
  `ProjectSettings`, `ProjectSettingsSet` (`worktree.proto`), `Status`, `StreamData` (`daemon.proto`), `require` du
  client (J5a), `CAPABILITIES`, `dispatch`, `mutates` (`server.rs`), `exit_for` (J8a T5), `ClientKind` (J8a ; `Mobile`
  si J11a1 est fusionné).
- Produces :
  - `browser.proto` : `syntax = "proto3"; package nyris.v1; import "nyris/v1/files.proto"; import
    "nyris/v1/orchestration.proto";` ; en-tête : capacités de J12 et leur plan, crédit Orca, règle des sections et des
    plages (copie de « Variantes imbriquées ») ; sections vides `// J12b (browser.view.v1)`, `// J12c
    (browser.agent.v1)`, `// J12d (browser.design.v1)`, `// J12e (browser.data.v1)`, `// J12m (browser.remote.v1)` ;
    section `// J12a (browser.v1)` :
    - `enum AgentAccess { AGENT_ACCESS_UNSPECIFIED = 0; AGENT_ACCESS_ALLOW = 1; AGENT_ACCESS_ASK = 2;
      AGENT_ACCESS_DENY = 3; }` ; `enum ProfileCreator { PROFILE_CREATOR_UNSPECIFIED = 0; PROFILE_CREATOR_NYRIS = 1;
      PROFILE_CREATOR_HUMAN = 2; PROFILE_CREATOR_AGENT = 3; }` ;
    - `BrowserProfile { string id = 1; string name = 2; AgentAccess agent_access = 3; string user_agent = 4; string
      vault_id = 5; ProfileCreator created_by = 6; bool builtin = 7; bool running = 8; int64 created_at_ms = 9; }`
      (`builtin` : le profil « Agents », id `agents` ; `vault_id` rempli par J12e) ;
    - `BrowserSettings { string chromium_path = 1; string open_links = 2; string search_engine = 3; uint32
      memory_saver_hours = 4; BrowserEngineProbe probe = 5; }` ; `BrowserSettingsPatch { optional string chromium_path
      = 1; optional string open_links = 2; optional string search_engine = 3; optional uint32 memory_saver_hours = 4; }`
      ; `BrowserEngineProbe { string path = 1; string product = 2; uint32 major = 3; string error_code = 4; }` ;
    - `BrowserProfileList { Caller caller = 1; }` ; `BrowserProfiles { repeated BrowserProfile profiles = 1; string
      default_profile_id = 2; BrowserSettings settings = 3; string upserted_id = 4; }` (`default_profile_id` : celui du
      projet de l'espace de l'appelant, sinon `agents`) ;
    - `BrowserProfileUpsert { Caller caller = 1; oneof op { string create = 2; ProfileRename rename = 3;
      ProfileSetAccess set_access = 4; ProfileClone clone = 5; ProfileSetIdentity set_identity = 6;
      ProfileClearCookies clear_cookies = 7; BrowserSettingsPatch settings = 8; } }` (`create` porte le nom) ;
      `ProfileRename { string id = 1; string name = 2; }` ; `ProfileSetAccess { string id = 1; AgentAccess agent_access =
      2; }` ; `ProfileClone { string id = 1; string name = 2; }` ; `ProfileSetIdentity { string id = 1; string user_agent
      = 2; }` (vide = agent du moteur sans `HeadlessChrome`) ; `ProfileClearCookies { string id = 1; string site = 2; }`
      (vide = tout le profil) ; `BrowserProfileDelete { Caller caller = 1; string id = 2; }` ;
    - `enum BrowserTabState { BROWSER_TAB_STATE_UNSPECIFIED = 0; BROWSER_TAB_LIVE = 1; BROWSER_TAB_UNLOADED = 2;
      BROWSER_TAB_CRASHED = 3; BROWSER_TAB_DETACHED = 4; }` ;
    - `BrowserTabAgent { string session = 1; string label = 2; uint32 tone = 3; int64 last_action_ms = 4; }`
      (`session` : clé de session, jamais le jeton ; `tone` : indice de `TAB_TONES`, R40) ;
    - `BrowserTab { string id = 1; string workspace_id = 2; string profile_id = 3; string url = 4; string title = 5;
      BrowserTabState state = 6; BrowserTabAgent agent = 7; bool active = 8; int64 last_visible_ms = 9; bool blanked =
      10; string created_by = 11; }` (`blanked` : page remplacée par R19 jusqu'à la navigation suivante ; `created_by` :
      `human` ou clé de session) ;
    - `BrowserTabList { Caller caller = 1; string workspace_id = 2; bool all_workspaces = 3; }` ; `BrowserTabs {
      repeated BrowserTab tabs = 1; }` ; `BrowserTabOpen { Caller caller = 1; string workspace_id = 2; optional string
      profile_id = 3; string url = 4; bool show = 5; }` ; `BrowserTabClose { Caller caller = 1; string tab_id = 2; bool
      keep = 3; string workspace_id = 4; }` (`keep` : décharger sans fermer ; `tab_id` vide et `workspace_id` : tous les
      onglets de l'espace) ;
    - `BrowserTabNavigate { Caller caller = 1; string tab_id = 2; string expect_url = 3; oneof op { string goto = 4; bool
      back = 5; bool forward = 6; bool reload = 7; bool reload_no_cache = 8; bool stop = 9; bool activate = 10; string
      move_to = 11; } }` (`move_to` : identifiant d'espace) ;
    - `enum DownloadState { DOWNLOAD_STATE_UNSPECIFIED = 0; DOWNLOAD_PROGRESS = 1; DOWNLOAD_DONE = 2;
      DOWNLOAD_CANCELLED = 3; DOWNLOAD_FAILED = 4; }` ; `BrowserDownloadItem { string id = 1; string profile_id = 2;
      string name = 3; uint64 size = 4; uint64 received = 5; DownloadState state = 6; int64 created_at_ms = 7; string
      origin = 8; bool launchable = 9; string tab_id = 10; string reason = 11; }` (`reason` : `file_cap`,
      `profile_cap`, `interrupted`) ;
    - `BrowserDownload { Caller caller = 1; string profile_id = 2; oneof op { bool list = 3; DownloadSaveTo save_to = 4;
      string cancel = 5; string remove = 6; string reveal = 7; } }` ; `DownloadSaveTo { string id = 1; FileRef to = 2;
      }` ; `BrowserDownloads { repeated BrowserDownloadItem downloads = 1; FileWritten saved = 2; }` ;
    - `enum BrowserEngineState { BROWSER_ENGINE_STATE_UNSPECIFIED = 0; BROWSER_ENGINE_STARTING = 1;
      BROWSER_ENGINE_RUNNING = 2; BROWSER_ENGINE_STOPPED = 3; BROWSER_ENGINE_CRASHED = 4; BROWSER_ENGINE_DETACHED = 5; }`
      ; `BrowserEngine { string profile_id = 1; uint32 pid = 2; string product = 3; uint32 major = 4; BrowserEngineState
      state = 5; uint64 footprint_bytes = 6; string error_code = 7; bool headless = 8; uint32 tabs = 9; }` ;
    - `BrowserFrame { bytes jpeg = 1; uint32 width = 2; uint32 height = 3; float css_width = 4; float css_height = 5;
      float scroll_x = 6; float scroll_y = 7; float page_scale = 8; int64 captured_at_ms = 9; uint64 dropped = 10; }`
      (contenu de `StreamData.data` d'un flux d'onglet ; `dropped` : images sautées pour ce client depuis la
      précédente) ;
    - événements : `BrowserChanged { oneof kind { BrowserProfiles profiles = 1; BrowserTabsChanged tabs = 2; BrowserTab
      tab = 3; BrowserDownloadsChanged downloads = 4; BrowserEngine engine = 5; BrowserTabGone tab_gone = 6; } }`
      (7–19 : réserve de J12a ; 20–69 : plages de la table) ; `BrowserTabsChanged { string workspace_id = 1; }` ;
      `BrowserDownloadsChanged { string profile_id = 1; BrowserDownloadItem item = 2; }` ; `BrowserTabGone { string
      tab_id = 1; string workspace_id = 2; }` ;
    - cartes d'accord (de **tout J12**) : `enum ConsentKind { CONSENT_KIND_UNSPECIFIED = 0; CONSENT_BROWSER_PROFILE =
      1; CONSENT_BROWSER_LOCAL_PORT = 2; CONSENT_BROWSER_PRIVATE_HOST = 3; CONSENT_BROWSER_DETACH = 4; }` (5–9 réserve
      de J12a ; commentaire de plages : J12c 10–19, J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 ; `DETACH` est posée
      par J12b, R23) ; `enum ConsentChoice { CONSENT_CHOICE_UNSPECIFIED = 0; CONSENT_ONCE = 1; CONSENT_ALWAYS = 2;
      CONSENT_DENY = 3; CONSENT_CONTINUE = 4; }` ; `ConsentCard { string id = 1; ConsentKind kind = 2; string requester =
      3; string subject = 4; repeated ConsentChoice scope_options = 5; string workspace_id = 6; string detail = 7; int64
      created_at_ms = 8; int64 expires_at_ms = 9; uint32 requester_tone = 10; }` (`requester`, `subject`, `detail`
      rédigés par le démon en français, exception de J8a `describe` : texte montré à l'humain ; jamais un texte de
      page) ; `ConsentList { string workspace_id = 1; }` (vide = toutes) ; `ConsentCards { repeated ConsentCard cards =
      1; }` ; `ConsentAnswer { string card_id = 1; ConsentChoice choice = 2; }` ; `ConsentRequested { ConsentCard card
      = 1; string removed_id = 2; }` (l'un ou l'autre).
    - `ApprovalAnswer { approval_id, allow }` de J10c (`2026-12-24-j10c-activite-execution.md`) **n'est pas réutilisé** :
      il ne porte ni « Une fois / Toujours / Refuser » ni « Continuer » ; relevé au Step 0, la décision est écrite en
      tête de la section J12a.
  - `daemon.proto` : `import "nyris/v1/browser.proto";` (ordre alphabétique) ; `Request` 320–329, `Response` 155–159,
    `Event` 55 `BrowserChanged browser_changed`, 56 `ConsentRequested consent_requested` (noms de la table) ;
    `Status.browser_engines = 32` (`repeated BrowserEngine`).
  - `worktree.proto` : `ProjectSettings.browser_profile_id = 42` (`string`) ; `ProjectSettingsSet.browser_profile_id =
    31` (`optional string`) ; `Error.consent_id = 26` (`string`).
  - `nyris-protocol` : `pub const CAP_BROWSER: &str = "browser.v1";` (après `CAP_UPKEEP`, commentaire : J12a) ;
    `build.rs` compile `nyris/v1/browser.proto` ; `skip_debug` de `.nyris.v1.BrowserTab`, `.nyris.v1.BrowserTabOpen`,
    `.nyris.v1.BrowserTabNavigate` avec `Debug` écrit à la main dans `lib.rs` (URL réduite à l'origine : une requête
    peut porter un jeton) ; `.nyris.v1.BrowserFrame` en `Debug` réduit (taille du JPEG, pas les octets).
  - `client.rs` : une méthode par requête, chacune `require(CAP_BROWSER)` : `browser_profile_list(&self, caller:
    v1::Caller) -> Result<v1::BrowserProfiles, ClientError>`, `browser_profile_upsert(&self, req:
    v1::BrowserProfileUpsert) -> Result<v1::BrowserProfiles, _>`, `browser_profile_delete(&self, req) ->
    Result<v1::BrowserProfiles, _>`, `browser_tab_list(&self, req) -> Result<v1::BrowserTabs, _>`,
    `browser_tab_open(&self, req) -> Result<v1::BrowserTab, _>`, `browser_tab_close(&self, req) -> Result<(), _>`,
    `browser_tab_navigate(&self, req) -> Result<v1::BrowserTab, _>`, `browser_download(&self, req) ->
    Result<v1::BrowserDownloads, _>`, `consent_list(&self, workspace_id: &str) -> Result<v1::ConsentCards, _>`,
    `consent_answer(&self, card_id: &str, choice: v1::ConsentChoice) -> Result<(), _>`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER` ; bras 320–329 qui rendent `unsupported` (« not yet ») jusqu'à
    leur tâche ; `mutates()` gagne `BrowserProfileUpsert`, `BrowserProfileDelete`, `BrowserTabOpen`, `BrowserTabClose`,
    `BrowserTabNavigate`, `BrowserDownload`, `ConsentAnswer` ; `GetStatus` rend `browser_engines` vide.
  - `output.rs` (CLI, J8a) : `exit_for` rend 3 pour `profile_approval_required`, `port_approval_required` ; 1 pour les
    neuf autres codes de J12a ; `emit` recopie `consent_id` dans l'objet d'erreur JSON quand il est posé.
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; pour chaque nom repris (table
  « Spec » de l'en-tête : `Caller`, `orch::caller::{resolve,key,sender_of,Principal}`, `confirm::human_gesture`,
  `Confirmations`, `effective_kind`, `agents/token.rs::{hash,scrub_nyris_env}`, l'événement « agent sorti » de J6a,
  `files::guard::{root_of,resolve,write_allowed,launchable}`, `FileRef`, `FileWritten`, `wrap_untrusted_as`,
  `Failure`, `exit_for`, `need_cap`, `consent::{human,confirm,confirm_destructive,YesArg}`, `WorkspaceArg`,
  `orchestration::caller` (CLI), `ClientKind::Mobile`, `ApprovalAnswer`), `grep -rn` dans `crates/` et `proto/` →
  nom et chemin réels ; un nom changé est corrigé **dans ce plan** (et signalé) ; un manque arrête la tâche. `grep -n`
  de chaque numéro du bloc de J12a dans `daemon.proto` et `worktree.proto` → aucun pris (sinon : règle de la table,
  renumérotation dans le bloc, table mise à jour dans la spec et ici). J11a1 fusionné ? → portées posées (règles de la
  table) ; sinon noté pour J12m T1.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `browser_messages_roundtrip` (`BrowserTab` complet avec `agent`, `ConsentCard` à trois choix,
    `BrowserProfileUpsert` à variante `settings`, `BrowserTabNavigate { goto }` avec `Caller { token: "factice-jeton",
    human: false }` → identiques après encodage et décodage) ; `browser_debug_hides_query`
    (`format!("{:?}", BrowserTabOpen { url: "https://a.test/p?token=factice-secret" })` ne contient pas
    `factice-secret`) ; `j12a_numbers` (descripteurs : `Request` 320 = `browser_profile_list`, 329 = `consent_answer` ;
    `Response` 159 = `consent_cards` ; `Event` 56 = `consent_requested` ; `Status` 32, `ProjectSettings` 42,
    `ProjectSettingsSet` 31, `Error` 26 aux noms de la table ; `ConsentKind` 1–4 ; `BrowserChanged.kind` 1–6).
  - `client.rs` : `browser_methods_need_cap` (faux démon sans `browser.v1` → `unsupported`, aucune trame envoyée).
  - `server.rs` : `hello_ack_announces_browser` ; `browser_writes_go_through_gate` (`mutates` vrai pour
    `BrowserTabNavigate` et `ConsentAnswer`, faux pour `BrowserTabList` et `ConsentList`).
  - `output.rs` : `j12a_exit_codes` (`profile_approval_required`, `port_approval_required` → 3 ; `profile_denied`,
    `browser_url_refused`, `browser_too_large` → 1) ; `consent_id_in_json_error` (`Failure` avec `consent_id = "c1"` →
    `{"error":{"code":"profile_approval_required","message":"…","consent_id":"c1"}}`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 browser_ j12a_ hello_ack_announces_browser consent_id_in_json` → FAIL.
- [ ] **Step 3 : implémenter** le proto, la constante, `build.rs`, les `Debug` réduits, les méthodes du client, les
  bras « not yet », `mutates`, `exit_for`.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` (J11a1, s'il existe) vert ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « protocole : browser.proto (J12a), capacité browser.v1, cartes d'accord, numéros de J12 ».

### Task 2 : migration `0017_browser.sql`, toutes les tables de J12 (seule)

**Files :** Create `crates/nyris-daemon/migrations/0017_browser.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(17, include_str!("../migrations/0017_browser.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `workspaces(id)` (`0006_projects.sql`), `PRAGMA foreign_keys = ON` (`db.rs`), migrations 0011 (J6a) à
  0016 (J11) — leurs numéros relevés au Step 0 de la tâche 1 ; une `0017` déjà prise arrête la tâche (règle de la
  table).
- Produces (spec §5.26 ; dates en millisecondes Unix ; `TEXT` d'identifiants UUID v7 ; aucune URL complète hors
  `browser_tabs.url`, `browser_tabs.history_json` et `browser_history.url`, que l'humain voit ; tables référencées
  d'abord ; **aucun cookie, mot de passe, corps de réponse ni texte saisi**) :
  - `browser_profiles (id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80), agent_access
    TEXT NOT NULL CHECK (agent_access IN ('allow','ask','deny')), user_agent TEXT NOT NULL DEFAULT '', vault_id TEXT,
    created_by TEXT NOT NULL CHECK (created_by IN ('nyris','human','agent')), created_at_ms INTEGER NOT NULL)` ; ligne
    insérée par la migration : `('agents', 'Agents', 'allow', '', NULL, 'nyris', 0)` ;
  - `browser_tabs (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, url TEXT NOT NULL, title TEXT NOT NULL
    DEFAULT '', history_json TEXT NOT NULL DEFAULT '{"entries":[],"index":0}' CHECK (length(history_json) <= 262144),
    last_visible_ms INTEGER, created_by TEXT NOT NULL DEFAULT 'human', created_at_ms INTEGER NOT NULL, activated_at_ms
    INTEGER NOT NULL DEFAULT 0)` ; `CREATE INDEX browser_tabs_ws ON browser_tabs(workspace_id, activated_at_ms)` ;
  - `browser_history (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL)` ; `CREATE INDEX
    browser_history_profile ON browser_history(profile_id, visited_at_ms)` (100 000 lignes par profil, élaguées par le
    code) ;
  - `browser_site_grants (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, permission TEXT NOT NULL CHECK (permission IN ('camera','microphone','geolocation','notifications',
    'clipboard_read','local_network','usb','serial','hid','bluetooth','midi','display_capture')), PRIMARY KEY
    (profile_id, origin, permission))` ;
  - `browser_site_zoom (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, zoom REAL NOT NULL CHECK (zoom BETWEEN 0.25 AND 5.0), PRIMARY KEY (profile_id, origin))` ;
  - `browser_port_grants (workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), PRIMARY KEY (workspace_id, host, port))` (accords
    « Toujours » ; « Une fois » reste en mémoire) ;
  - `browser_downloads (id TEXT PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, tab_id TEXT, file TEXT NOT NULL, name TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL
    DEFAULT 0, received INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL CHECK (state IN
    ('progress','done','cancelled','failed')), created_at_ms INTEGER NOT NULL)` ; `CREATE INDEX browser_downloads_profile
    ON browser_downloads(profile_id, created_at_ms)` ;
  - `browser_annotations (id TEXT PRIMARY KEY, tab_id TEXT NOT NULL REFERENCES browser_tabs(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '' CHECK (length(body) <=
    65536), intent TEXT NOT NULL DEFAULT '', element_json TEXT CHECK (element_json IS NULL OR length(element_json) <=
    65536), images_json TEXT NOT NULL DEFAULT '[]', created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL)`
    (J12d) ;
  - `browser_recordings (id TEXT PRIMARY KEY, tab_id TEXT, workspace_id TEXT NOT NULL, dir TEXT NOT NULL, frames
    INTEGER NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL CHECK (state IN
    ('recording','done','failed')), started_at_ms INTEGER NOT NULL, ended_at_ms INTEGER)` (J12d) ;
  - `browser_agent_log (id INTEGER PRIMARY KEY, workspace_id TEXT NOT NULL, tab_id TEXT, agent TEXT NOT NULL, verb TEXT
    NOT NULL, origin TEXT NOT NULL DEFAULT '', outcome TEXT NOT NULL, at_ms INTEGER NOT NULL)` ; `CREATE INDEX
    browser_agent_log_ws ON browser_agent_log(workspace_id, id)` (1 000 lignes par espace ; jamais une valeur saisie ;
    J12c écrit, J12a écrit ses verbes `tab_open`, `goto`, `back`, `forward`, `reload`, `close`) ;
  - `browser_imports (id TEXT PRIMARY KEY, source TEXT NOT NULL, target_profile_id TEXT NOT NULL REFERENCES
    browser_profiles(id) ON DELETE CASCADE, counts_json TEXT NOT NULL DEFAULT '{}', created_at_ms INTEGER NOT NULL)`
    (J12e ; jamais de nom de site ni de valeur) ;
  - `browser_remote_routes (host_id TEXT PRIMARY KEY, mode TEXT NOT NULL CHECK (mode IN
    ('on_host','local','local_via_ssh')))` (J12m) ;
  - `consent_cards (id TEXT PRIMARY KEY, kind INTEGER NOT NULL CHECK (kind > 0), requester TEXT NOT NULL, subject TEXT
    NOT NULL, scope TEXT NOT NULL DEFAULT '', state TEXT NOT NULL CHECK (state IN
    ('pending','answered','expired','withdrawn')), created_at_ms INTEGER NOT NULL, workspace_id TEXT, session TEXT NOT
    NULL DEFAULT '', detail TEXT NOT NULL DEFAULT '', answered_at_ms INTEGER)` ; `CREATE INDEX consent_cards_state ON
    consent_cards(state, created_at_ms)` (`kind` : valeur de `ConsentKind` ; `scope` : choix retenu `once`, `always`,
    `deny`, `continue`) ;
  - `computer_grants (app_key TEXT NOT NULL, platform TEXT NOT NULL CHECK (platform IN ('macos','windows','linux')),
    name TEXT NOT NULL DEFAULT '', scope TEXT NOT NULL CHECK (scope IN ('once','always')), session TEXT, foreground
    INTEGER NOT NULL DEFAULT 0 CHECK (foreground IN (0,1)), granted_at_ms INTEGER NOT NULL, PRIMARY KEY (app_key,
    platform))` (J12j) ;
  - `computer_audit (id INTEGER PRIMARY KEY, agent TEXT NOT NULL, app_key TEXT NOT NULL, window TEXT, verb TEXT NOT
    NULL, element_index INTEGER, ok INTEGER NOT NULL CHECK (ok IN (0,1)), delivery TEXT NOT NULL CHECK (delivery IN
    ('background','foreground','none')), error TEXT, at_ms INTEGER NOT NULL)` (J12j ; 5 000 lignes ; jamais le texte) ;
  - `emulator_leases (device_key TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE
    CASCADE, group_name TEXT, leased_at_ms INTEGER NOT NULL, last_session_ms INTEGER)` (J12l) ;
  - `emulator_device_grants (serial TEXT PRIMARY KEY, model TEXT NOT NULL DEFAULT '', granted_at_ms INTEGER NOT
    NULL)` (J12l, R49) ;
  - `plugin_worker_state (plugin_key TEXT PRIMARY KEY, state TEXT NOT NULL CHECK (state IN
    ('stopped','running','crashed','disabled')), crashes_json TEXT NOT NULL DEFAULT '[]', last_error TEXT, updated_at_ms
    INTEGER NOT NULL)` (J12h) ;
  - `plugin_settings (plugin_key TEXT PRIMARY KEY, values_json TEXT NOT NULL DEFAULT '{}' CHECK (length(values_json) <=
    65536), updated_at_ms INTEGER NOT NULL)` (J12h) ;
  - `net_log (id INTEGER PRIMARY KEY, host TEXT NOT NULL, usage TEXT NOT NULL, status INTEGER, bytes INTEGER NOT NULL
    DEFAULT 0, error TEXT, at_ms INTEGER NOT NULL)` ; `CREATE INDEX net_log_at ON net_log(at_ms)` (J12i ; jamais l'URL
    complète).
  - Réglages lus dans `daemon_settings` (`Db::setting_get`, `db/scm.rs` ; absents = défaut) : `browser.chromium_path`
    (vide), `browser.open_links` (`local-in-nyris`), `browser.search_engine` (`duckduckgo`),
    `browser.memory_saver_hours` (4).
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j12_tables` (`PRAGMA table_info` de chacune des vingt
  tables → colonnes, types et `notnull` exactement ceux ci-dessus, dans l'ordre ; `PRAGMA index_list` → les six
  index) ; `migration_from_16_upgrades` (base à la version 16 avec un espace → 17, ligne intacte, profil `agents`
  présent, `allow`, `created_by = 'nyris'`) ; `j12_checks` (`agent_access = 'open'`, `permission = 'x'`, `delivery =
  'x'`, `port = 0`, `zoom = 9`, `mode = 'x'`, `consent_cards.kind = 0` → refusés) ; `tab_cascade` (espace supprimé →
  onglets, annotations, accords de port et baux supprimés ; profil supprimé → onglets, historique, téléchargements
  supprimés) ; `no_secret_columns` (aucune colonne nommée `password`, `cookie`, `value`, `token`, `secret`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3 migration_j12
  migration_from_16 j12_checks tab_cascade no_secret_columns` → FAIL.
- [ ] **Step 3 : implémenter** la migration et son enregistrement.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « démon : migration 0017_browser, toutes les tables de J12 ».

### Task 3 : `daemon::spawn::isolated` (règle `provider-exec`) et faux Chrome (voie M)

**Files :** Create `crates/nyris-daemon/src/spawn.rs`, `crates/nyris-daemon/tests/support/fake_cdp.rs` ; Modify
`crates/nyris-daemon/src/{lib.rs,projects/git.rs}` (module `job` déplacé dans `spawn.rs`, `git.rs` l'importe),
`crates/nyris-daemon/Cargo.toml` (`[[bin]] name = "nyris-fake-chrome", path = "tests/support/fake_cdp.rs", test =
false, doc = false, bench = false` ; `[features] live-engines = []` ; `windows-sys` : `Win32_System_Pipes`,
`Win32_Storage_FileSystem`) ; Test : `#[cfg(test)]` de `spawn.rs`.

**Interfaces :**
- Consumes : `agents/token.rs::is_identity` et la liste des variables retirées par `scrub_nyris_env` (J6a), job
  `KILL_ON_JOB_CLOSE` de `projects/git.rs` (`job::contain`, `job::limit`), `private::{dir, open}` (J0).
- Produces (`spawn.rs`, en-tête : règle de `native/provider-exec/provider-exec.c` et de
  `native/windows-security/src/isolated-spawn.cc` d'Orca, citée) :
  - `pub(crate) enum Inherit { #[cfg(unix)] Fd { child: RawFd, parent: OwnedFd }, #[cfg(windows)] Handle(OwnedHandle)
    }` ;
  - `pub(crate) enum StdioMode { Null, Pipe, Log { path: PathBuf, max: u64 } }` (`Log` : fichier 0600 tournant à
    `max`, `stderr` de Chrome à 1 Mio) ;
  - `pub(crate) struct IsolatedSpec<'a> { pub program: &'a Path, pub args: &'a [OsString], pub cwd: &'a Path, pub env:
    Vec<(OsString, OsString)>, pub keep: Vec<Inherit>, pub stdin: StdioMode, pub stdout: StdioMode, pub stderr:
    StdioMode, pub nice: bool, pub new_session: bool }` (`env` est l'environnement **entier** : `env_clear` d'abord ; une
    clé `NYRIS_*` → `invalid_argument`, jamais lancée) ;
  - `pub(crate) struct IsolatedChild { pub pid: u32, pub stdin: Option<tokio::process::ChildStdin>, pub stdout:
    Option<tokio::process::ChildStdout>, pub stderr: Option<tokio::process::ChildStderr>, … }` ; `impl IsolatedChild {
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus>; pub(crate) fn kill(&mut self) -> io::Result<()>;
    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>; }` ; `Drop` tue le processus (et son groupe
    sous Unix) ;
  - `pub(crate) fn isolated(spec: IsolatedSpec) -> io::Result<IsolatedChild>` — **seule voie** de lancement de Chrome
    (J12a), de l'aide `nyris-computer` hors macOS (J12j, J12k), des workers de plugin (J12h), de `idb`, `adb`,
    `emulator`, `scrcpy` (J12l), de `ffmpeg` (J12d), de `ssh -D` (J12m). Unix : `std::process::Command` puis `pre_exec`
    (aucune allocation dans le fils ; listes calculées avant) : `setsid()` si `new_session`, `dup2` de chaque `Fd` vers
    son numéro `child`, fermeture de tout descripteur ≥ 3 qui n'est pas un `child` gardé (`close_range` sous Linux ≥ 5.9,
    sinon boucle jusqu'à la limite souple `RLIMIT_NOFILE` bornée à 65 536), `prctl(PR_SET_PDEATHSIG, SIGKILL)` sous
    Linux, `nice(10)` si `nice` ; Windows : `CreateProcessW` avec `STARTUPINFOEXW`, `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`
    = les `Handle` gardés et les trois poignées standard (tubes par `CreatePipe`, bouts du fils seuls hérités),
    `EXTENDED_STARTUPINFO_PRESENT | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT`, puis le
    processus mis dans un job `KILL_ON_JOB_CLOSE` à lui ;
  - `pub(crate) fn base_env(parent: &dyn Fn(&str) -> Option<OsString>) -> Vec<(OsString, OsString)>` (pur : Unix
    `PATH`, `HOME`, `LANG`, `LC_ALL`, `LC_CTYPE`, `TMPDIR` ; Windows `PATH`, `SystemRoot`, `USERPROFILE`, `LOCALAPPDATA`,
    `APPDATA`, `TEMP`, `TMP`, `PATHEXT`, `ComSpec` ; rien d'autre ; aucune clé `NYRIS_*`) ;
  - `pub(crate) mod job` (déplacé de `projects/git.rs`, inchangé).
- Faux Chrome (`tests/support/fake_cdp.rs`, binaire `nyris-fake-chrome`, en-tête « faux Chrome de test, jamais livré »)
  : lit ses arguments ; ouvre le tube (fd 3 en lecture, fd 4 en écriture, ou les deux poignées de
  `--remote-debugging-io-pipes=<in>,<out>`) ; écrit dans `<user-data-dir>/fake-chrome.log` une ligne JSON `{"argv":
  […], "env": {…}, "fds": […]}` (`fds` : descripteurs ouverts lus par `/dev/fd` sous macOS et `/proc/self/fd` sous Linux ;
  poignées héritées comptées par `GetProcessHandleCount` sous Windows), puis une ligne par message reçu `{"method": …,
  "params": …, "sessionId": …}` ; répond selon `<user-data-dir>/fake-chrome.json` (`FakeScript`) : `{"product":
  "HeadlessChrome/142.0.0.0", "user_agent": "Mozilla/5.0 … HeadlessChrome/142.0.0.0 …", "oversize": {"method":
  "Page.captureScreenshot", "bytes": 105000000}, "broken_after": n, "exit_after": n, "events": [{"after_method": "…",
  "event": {…}}], "layout_height": n, "downloads": [{"name": "…", "bytes": n}]}` ; défaut : `{}` pour toute méthode,
  `Target.createTarget` → `{"targetId": "T<n>"}`, `Target.attachToTarget` → `{"sessionId": "S<n>"}`,
  `Browser.getVersion` → `product`. Sort à la fin du tube (EOF). Les tests unitaires de `cdp.rs` l'incluent par
  `#[path = "../../tests/support/fake_cdp.rs"] mod fake_cdp;` pour sa fonction `pub fn serve(read, write, script)`
  (tube en mémoire, sans processus).
- [ ] **Step 1 : tests rouges** (`spawn.rs`) :
  - `isolated_closes_other_fds` (Unix : un descripteur ouvert sans `FD_CLOEXEC` dans le test, un `Fd { child: 3 }`
    gardé ; l'enfant `sh -c 'ls /dev/fd'` (macOS) ou `ls /proc/self/fd` (Linux) liste {0, 1, 2, 3} et le descripteur
    de lecture de `ls` seul) ;
  - `isolated_env_reduced` (parent avec `NYRIS_TOKEN=factice-jeton`, `NYRIS_AGENT_TOKEN=factice-a`, `CLAUDECODE=1`,
    `SSH_AUTH_SOCK=/x`, `DISPLAY=:0` → `base_env` n'en garde aucun ; `env` contenant `NYRIS_X` → `invalid_argument`,
    aucun processus) ;
  - `isolated_new_session` (Unix : `getsid(pid) == pid`) ; `isolated_niced` (Unix : `getpriority(PRIO_PROCESS, pid)
    == 10`) ;
  - `isolated_drop_kills` (enfant `sleep 600` ; `drop` → mort constatée par `until` en moins de 2 s) ;
  - `isolated_stdio_modes` (`Pipe` lit `echo`, `Null` ne bloque pas, `Log` tourne à `max`) ;
  - Windows (CI) : `isolated_handle_list_only` (deux lancements simultanés du faux Chrome avec chacun ses deux poignées :
    chacun journalise exactement ses deux poignées héritées, jamais celles de l'autre) ; `isolated_in_job` (fermer la
    poignée du job tue l'enfant).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 isolated_` → FAIL.
- [ ] **Step 3 : implémenter** `spawn.rs`, déplacer `job`, écrire le faux Chrome.
- [ ] **Step 4 :** → PASS ; `cargo test -p nyris-daemon projects::git` inchangé et vert ; portes ; porte Windows du
  démon (`CreateProcessW`).
- [ ] **Step 5 : commit** « démon : spawn::isolated (règle provider-exec), faux Chrome de test ».

### Task 4 : client CDP sur tube — tramage NUL, sessions aplaties, délais, 100 Mio (voie M)

Cette tâche avance par paliers de tests : chaque groupe rouge puis vert avant le suivant.

**Files :** Create `crates/nyris-daemon/src/browser/{mod.rs,pipe.rs,cdp.rs}` ; Modify `crates/nyris-daemon/src/lib.rs`
(`mod browser`) ; Test : `#[cfg(test)]` de `pipe.rs`, `cdp.rs`.

**Interfaces :**
- Consumes : faux Chrome (`fake_cdp::serve`, tâche 3).
- Produces :
  - `pipe.rs` : `pub(crate) const MAX_MESSAGE: usize = 100 * 1024 * 1024;` ; `pub(crate) enum Incoming {
    Message(Vec<u8>), Oversize { id: Option<u64> } }` ; `pub(crate) struct NulReader<R: AsyncRead + Unpin>` avec
    `pub(crate) async fn next(&mut self) -> io::Result<Option<Incoming>>` (lit jusqu'au NUL ; au-delà de `MAX_MESSAGE`,
    cesse de garder les octets, relève `"id":<n>` s'il est dans les 64 premiers octets — Chrome écrit `id` en tête de
    ses réponses, vérifié par `oversize_id_live` —, lit jusqu'au NUL et rend `Oversize`) ; `pub(crate) async fn
    write_message<W: AsyncWrite + Unpin>(w: &mut W, json: &[u8]) -> io::Result<()>` (message puis NUL, par morceaux de
    64 Kio).
  - `cdp.rs` : `pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(30);` ; `pub(crate) struct Cdp` (une file
    d'écriture par moteur, une tâche de lecture) ; `pub(crate) fn Cdp::new(read: impl AsyncRead, write: impl
    AsyncWrite) -> (Arc<Cdp>, CdpClosed)` ; `pub(crate) async fn call(&self, session: Option<&str>, method: &'static
    str, params: serde_json::Value) -> Result<serde_json::Value, CdpError>` (`method` est une **constante du code**,
    jamais une chaîne venue d'un client : aucun CDP brut ne sort ni n'entre) ; `pub(crate) fn subscribe(&self) ->
    broadcast::Receiver<CdpEvent>` (`CdpEvent { session: Option<String>, method: String, params: Arc<Value> }`) ;
    `pub(crate) async fn attach(&self, target_id: &str) -> Result<String, CdpError>` (`Target.attachToTarget {
    targetId, flatten: true }` → `sessionId`) ; `pub(crate) async fn auto_attach(&self) -> Result<(), CdpError>`
    (`Target.setAutoAttach { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }`) ; `pub(crate) enum
    CdpError { Timeout, TooLarge, Protocol(String), Remote { code: i64, message: String }, Closed }` ;
    `pub(crate) fn CdpError::to_error(&self) -> v1::Error` (`Timeout` → `browser_protocol` « CDP call timed out » ;
    `TooLarge` → `browser_too_large` ; `Protocol` → `browser_protocol` ; `Remote` → `browser_protocol` avec le message de
    Chrome sans paramètres ; `Closed` → `browser_crashed`). Règles : `Oversize { id: Some(n) }` → la commande `n` échoue
    en `TooLarge`, le moteur vit ; `Oversize { id: None }` → journalisé (taille seule), ignoré ; JSON illisible →
    `Protocol`, toutes les commandes en cours échouent, `CdpClosed` se résout (le registre traite le moteur comme mort,
    tâche 5) ; réponse sans demande → ignorée ; événement d'une session inconnue → ignoré. Journal : méthode, session,
    taille ; **jamais** les paramètres ni le résultat.
  - `browser/mod.rs` : `pub(crate) struct Browser` (vide ici ; tenu par `State`, rempli par les tâches 5 à 10).
- [ ] **Step 1 : tests rouges** :
  - `pipe.rs` : `nul_framing` (deux messages dans un tampon ; un message coupé en trois lectures ; message vide
    ignoré) ; `oversize_skips_to_nul` (101 Mio commençant par `{"id":7,` puis `{"id":8}` → `Oversize { id: Some(7) }`
    puis `Message`) ; `oversize_without_id` ; `writes_in_64k_chunks` (écrivain qui compte ses appels).
  - `cdp.rs` (faux pair `fake_cdp::serve` en mémoire) : `call_matches_ids` (deux appels croisés, réponses inversées) ;
    `call_times_out_30s` (`tokio::time::pause`, `advance(30 s)` → `Timeout`) ; `flat_session_routing` (événement avec
    `sessionId: "S1"` reçu avec `Some("S1")`) ; `unknown_session_ignored` ; `unsolicited_response_ignored` ;
    `oversize_fails_command_only` (`oversize` sur `Page.captureScreenshot` → `TooLarge`, puis `Target.getTargets`
    répond) ; `broken_json_stops_engine` (`broken_after: 2` → commandes en cours `Protocol`, `CdpClosed` résolu) ;
    `cdp_log_has_no_params` (appel avec `{"url": "https://a.test/?q=factice-secret"}`, abonné `tracing` de test → aucune
    ligne ne contient `factice-secret`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 nul_framing oversize_ writes_in_64k
  call_ flat_session unknown_session unsolicited broken_json cdp_log` → FAIL.
- [ ] **Step 3 : implémenter** (tube en mémoire, puis Unix, puis poignées Windows).
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : client CDP sur tube, plafond de 100 Mio sans arrêter le moteur ».

### Task 5 : découverte, lancement, registre des moteurs, réglages (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{discover.rs,launch.rs,engines.rs}`,
`crates/nyris-daemon/tests/browser.rs`, `crates/nyris-daemon/tests/browser_live.rs` (`#![cfg(feature =
"live-engines")]`) ; Modify `crates/nyris-daemon/src/{browser/mod.rs,server.rs}` (bras 320 et variante `settings` de
321 ; `GetStatus` remplit `browser_engines`) ; Test : `#[cfg(test)]` de `discover.rs`, `launch.rs`, `engines.rs`,
`tests/browser.rs`, `tests/browser_live.rs`.

**Interfaces :**
- Consumes : `spawn::{isolated, IsolatedSpec, Inherit, StdioMode, base_env}` (tâche 3), `Cdp` (tâche 4),
  `Db::{setting_get, setting_put}` (`db/scm.rs`), `confirm::human_gesture` (J10a T7), `Paths` (`nyris-runtime`),
  `dunce::canonicalize`.
- Produces :
  - `discover.rs` (fonctions pures ; OS, `HOME` et environnement en paramètres) : `pub(crate) enum Os { Macos, Windows,
    Linux }` ; `pub(crate) const MIN_CHROMIUM: u32 = 142;` ;
    - `pub(crate) fn candidates(os: Os, home: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf>` : macOS
      `/Applications/{Google Chrome,Chromium,Microsoft Edge,Brave Browser}.app/Contents/MacOS/<exe>`, puis les mêmes
      sous `~/Applications` ; Windows `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%LOCALAPPDATA%` × `Google\Chrome\
      Application\chrome.exe`, `Chromium\Application\chrome.exe`, `Microsoft\Edge\Application\msedge.exe`,
      `BraveSoftware\Brave-Browser\Application\brave.exe` ; Linux `google-chrome-stable`, `google-chrome`, `chromium`,
      `chromium-browser`, `microsoft-edge-stable`, `brave-browser` dans `PATH`, puis `/usr/bin`, `/snap/bin`,
      `/var/lib/flatpak/exports/bin`, `~/.local/share/flatpak/exports/bin` ; canal stable d'abord ;
    - `pub(crate) fn default_data_dirs(os: Os, home: &Path, env: …) -> Vec<PathBuf>` : dossiers de données par défaut de
      Chrome (stable, Beta, Dev, Canary), Chromium, Edge (stable, Beta, Dev, Canary), Brave, Vivaldi, sur chaque OS ;
    - `pub(crate) fn check_user_data_dir(dir: &Path, defaults: &[PathBuf], case_insensitive: bool) -> Result<(),
      v1::Error>` : `dir` canonisé ; chaque défaut canonisé s'il existe ; égal ou dessous, composant par composant (sans
      casse sous macOS et Windows), ou qui y mène par un lien → `browser_profile_refused` (« this directory belongs to a
      browser of the user ») ;
    - `pub(crate) fn major_of(product: &str) -> Option<u32>` (`HeadlessChrome/142.0.7444.59` → 142, `Chrome/141.9` →
      141, `Edg/…` sans `Chrome/` → lu après `/`, `Mozilla` → `None`) ;
    - `pub(crate) fn locate(setting: Option<&Path>, os, home, env, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf,
      v1::Error>` : réglage `browser.chromium_path` (fichier exécutable, sinon `browser_missing`), puis le premier
      candidat existant ; aucun → `browser_missing` (« no Chromium browser found », la CLI dit « Installez Chrome ou
      Chromium — voir Mise en place »).
  - `launch.rs` (pur) : `pub(crate) enum PipeArgs { Fds, Handles { read: usize, write: usize } }` ; `pub(crate) fn
    args(os: Os, profile_dir: &Path, pipe: &PipeArgs, headless: bool) -> Vec<OsString>` : `--user-data-dir=<profil>`,
    `--remote-debugging-pipe` ou `--remote-debugging-io-pipes=<read>,<write>`, `--headless` (si `headless`),
    `--no-first-run`, `--no-default-browser-check`, `--disable-sync`, `--metrics-recording-only`,
    `--password-store=basic` (Linux), `--use-mock-keychain` (macOS), `--use-fake-device-for-media-stream`,
    `about:blank`, dans cet ordre ; `pub(crate) const FORBIDDEN: [&str; 9] = ["--remote-debugging-port",
    "--allow-file-access-from-files", "--disable-web-security", "--no-sandbox", "--remote-allow-origins",
    "--use-fake-ui-for-media-stream", "--disable-background-networking", "--disable-component-update",
    "--remote-debugging-address"];` (assertion de `args` en debug) ; `pub(crate) fn write_preferences(profile_dir: &Path)
    -> io::Result<()>` (lit `Default/Preferences`, absent → `{}` ; pose `credentials_enable_service: false`,
    `profile.password_manager_enabled: false`, `autofill.profile_enabled: false`, `autofill.credit_card_enabled: false`,
    `download.extensions_to_open: ""` ; garde les autres clés ; écrit par fichier voisin et `rename`) ;
    `pub(crate) fn effective_user_agent(engine_ua: &str, profile_ua: &str) -> String` (`profile_ua` non vide → lui ;
    sinon `HeadlessChrome` remplacé par `Chrome`).
  - `engines.rs` (en-tête : Memory Saver d'Orca pour l'arrêt au repos) : `pub(crate) const IDLE_STOP: Duration =
    Duration::from_secs(600); pub(crate) const DEATHS_WINDOW: Duration = Duration::from_secs(60); pub(crate) const
    MAX_DEATHS: usize = 3; pub(crate) const LAUNCH_BUDGET: Duration = Duration::from_millis(1500);` ;
    - `pub(crate) struct Engine { pub profile_id: String, pub pid: u32, pub product: String, pub major: u32, pub
      cdp: Arc<Cdp>, pub headless: bool, pub user_agent: String, … }` ;
    - `pub(crate) struct Engines` (dans `Browser`) : `pub(crate) async fn get(&self, state: &State, profile_id: &str) ->
      Result<Arc<Engine>, v1::Error>` (lance à la première demande, un lancement à la fois par profil : dossier
      `<NYRIS_HOME>/browser/profiles/<id>` (0700, `private::dir`) ; `check_user_data_dir` contre `default_data_dirs` ;
      `write_preferences` **avant chaque lancement** ; tube (Unix : deux `pipe()`, `Inherit::Fd` 3 et 4 ; Windows : deux
      `CreatePipe`, `Inherit::Handle`) ; `isolated` avec `base_env`, `stdout: Null`, `stderr: Log` 1 Mio ;
      `Browser.getVersion` → `major_of` ; `major < MIN_CHROMIUM` → moteur arrêté, `browser_too_old` (« Chrome <n> est
      trop ancien : 142 ou plus récent ») ; `Target.setDiscoverTargets`, `auto_attach`) ; `pub(crate) fn
      last_tab_closed(&self, profile_id: &str)` (arrêt dans `IDLE_STOP`, annulé par un `get`) ; `pub(crate) async fn
      stop(&self, profile_id: &str)` (`Browser.close`, puis `kill` après 5 s) ; mort d'un moteur (`CdpClosed` ou fin du
      processus) → `BrowserChanged.engine { state: CRASHED }`, onglets `CRASHED` (registre des onglets, tâche 7) ; trois
      morts dans `DEATHS_WINDOW` → `browser_crashed` pour tout `get` de ce profil jusqu'à un geste humain sur ce profil
      (`Engines::reset(profile_id)`, appelé par les bras de la tâche 7 pour un `Actor::Human`) ; `pub(crate) fn
      snapshot(&self) -> Vec<v1::BrowserEngine>` (pour `Status.browser_engines` ; `footprint_bytes` rempli par la
      tâche 12) ; `pub(crate) fn probe(&self) -> v1::BrowserEngineProbe` (dernier moteur lancé, sinon `locate`) ;
      `pub(crate) async fn relaunch(&self, profile_id: &str, headless: bool) -> Result<Arc<Engine>, v1::Error>` (fenêtre
      détachée de J12b : même profil, nouveau tube ; un seul moteur par dossier de profil) ;
    - réglages : `pub(crate) fn settings(state) -> v1::BrowserSettings` ; `pub(crate) fn apply_settings(state, conn,
      method, patch: &v1::BrowserSettingsPatch) -> Result<(), v1::Error>` (`chromium_path` présent → `human_gesture`
      exigé, sinon `confirmation_required` : « un script enveloppe ajouterait un port » ; `open_links` ∈
      `local-in-nyris|nyris|system` ; `search_engine` ∈ `duckduckgo|google|bing|brave|kagi` ou modèle `https://…` qui
      contient `{query}` ; `memory_saver_hours` ≤ 168, 0 = coupé ; sinon `invalid_argument`) ; écrits par
      `Db::setting_put`.
  - Bras 320 `browser_profile_list` (tâche 6 remplit les profils ; ici `settings` et `agents` seul) ; variante
    `settings` du bras 321.
- [ ] **Step 1 : tests rouges** :
  - `discover.rs` : `candidates_per_os` (trois OS, liste exacte, stable d'abord) ; `default_dirs_cover_browsers`
    (Chrome, Edge, Brave, Chromium, Vivaldi sur les trois OS) ; `default_dir_refused_inside_and_symlink` (`HOME`
    temporaire avec le dossier par défaut de Chrome créé : égal, `…/Default/x`, lien symbolique qui y mène, casse
    différente (macOS) → `browser_profile_refused` ; `<NYRIS_HOME>/browser/profiles/a` → `Ok`) ;
    `version_gate_141_142` (`major_of("HeadlessChrome/141.0.1.2")` = 141 refusé par la garde, 142 accepté) ;
    `locate_order` (réglage d'abord ; réglage non exécutable → `browser_missing` ; aucun candidat → `browser_missing`).
  - `launch.rs` : `args_present_and_absent` (trois OS : présents `--headless`, `--use-fake-device-for-media-stream`,
    `--use-mock-keychain` (macOS seul), `--password-store=basic` (Linux seul), `--remote-debugging-pipe` ou
    `--remote-debugging-io-pipes=` ; aucun élément de `FORBIDDEN` ; `about:blank` dernier) ; `preferences_rewritten`
    (fichier avec `credentials_enable_service: true` et `extensions_to_open: "exe"` → réécrit ; autres clés gardées ;
    absent → créé) ; `user_agent_without_headless`.
  - `engines.rs` (faux Chrome par `browser.chromium_path` du test) : `settings_chromium_path_human_only` (connexion
    `Cli` d'un agent → `confirmation_required`, réglage inchangé ; `Desktop` → écrit) ; `settings_validated`.
  - `tests/browser.rs` (démon réel, faux Chrome) : `browser_children_fds` (journal du faux Chrome : `fds` = {0, 1, 2,
    3, 4} sous Unix ; aucun socket du démon ; `env` sans aucune clé `NYRIS_*`) ; `browser_default_profile_refused`
    (`NYRIS_HOME` posé sous le dossier par défaut de Chrome d'un `HOME` temporaire → `browser_profile_refused`, aucun
    processus lancé, `mtime` du dossier inchangée) ; `too_old_stops` (`product` 141 → `browser_too_old`, processus mort
    constaté par `until`) ; `one_engine_per_profile` (deux `get` concurrents → un pid) ; `idle_stop_after_10_min`
    (horloge simulée : dernier onglet fermé, `advance(600 s)` → moteur arrêté ; un `get` à 599 s annule) ;
    `crash_marks_engine` (`exit_after: 3` → `BrowserChanged.engine { CRASHED }` reçu) ; `three_deaths_stop_restarts`
    (trois morts en 60 s → `browser_crashed` ; geste humain → relance permise) ; `no_orphan_after_daemon_kill` (Unix :
    démon tué par `SIGKILL` → le faux Chrome sort en moins de 2 s, par la fin du tube) ; `status_lists_engines`
    (`GetStatus.browser_engines` : un moteur `RUNNING`, son pid).
  - `tests/browser_live.rs` (`live-engines`, Chrome réel, `--test-threads=1`) : `engine_launch_budget` (lancement à
    `Browser.getVersion` reçu ≤ 1,5 s, médiane de 3, §5.29) ; `preferences_keys_live` (après un lancement, les cinq clés
    relues dans `Preferences` réécrit par Chrome) ; `oversize_id_live` (réponse de Chrome : `"id"` dans les 64 premiers
    octets).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 candidates_ default_dir version_gate locate_ args_
  preferences_rewritten user_agent_ settings_ browser_children browser_default too_old one_engine idle_stop crash_marks
  three_deaths no_orphan status_lists` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : découverte de Chromium 142, lancement sur tube, registre des moteurs ».
