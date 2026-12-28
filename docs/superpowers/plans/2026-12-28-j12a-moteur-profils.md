# J12a — Moteur Chrome, profils, règles d'accès, cartes d'accord (démon), CLI de base : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7, après R58). **J12a** (ce
plan, **14 tâches**, capacité `browser.v1`) est le premier et le seul de sa phase : aucun plan ne tourne en parallèle
avec lui. C'est le **plan fondateur** : les quatorze autres reprennent sa table des numéros, sa migration, les types du
moteur, de la table d'accès, des cartes d'accord, de la diffusion et `daemon::spawn::isolated`.

Dépendances (spec §7 : J6a, J8a, J9a, J5e ; §3 : tout J12 suppose aussi fusionnés J7a, J7d, J8a à J8e, J9a à J9d et
J10). À la date de ce plan (2026-12-28), `main` est à `788e0d1` : **J0 à J5 sont fusionnés** (J5e compris :
`crates/nyris-daemon/src/upkeep/ports/`), **J6a est poussé sur `origin/j6a` sans être fusionné** (`agents/token.rs`,
`migrations/0011_agents.sql` avec `agent_sessions`), **J6b à J11 ne sont pas fusionnés** (leurs plans du 2026-12-24
seuls existent ; leurs numéros J11 et J14a sont caducs, §3). J12a part de `main` **après la fusion de J6a, J6b
(lignes de `agent_sessions`), J8a, J9a, J10a et de tout J11** (réconciliation du 2026-12-28 : chaîne J10 → J11 → J12 ;
chaque plan J12 ajoute son bras dans `link/scope.rs` de J11a2, R53 corrigé). Chaque
nom repris d'un plan non fusionné est cité avec son plan ; **la tâche 1 relève les noms réels** (Step 0) et corrige ce
plan avant tout le reste si l'un a changé.

**Goal :** à la fin de J12a, sans l'app, un agent ouvre une page dans un profil isolé, la lit (`snapshot`) et la
capture (`screenshot`) par un Chrome sans tête que seul le démon pilote, sur un tube, sous les règles d'accès du §5.4 ;
le démon tient les profils, les onglets par espace, l'historique, les téléchargements, la diffusion d'images côté démon
et les cartes d'accord de tout J12 ; les aides natives d'Orca des l. 728–730 et 732 sont vérifiées ou livrées (spec
§7, « Livré par plan »).

**Architecture :**
- **Protocole** : `proto/nyris/v1/browser.proto` (neuf ; section `// J12a (browser.v1)` remplie, sections vides
  `// J12b (browser.view.v1)`, `// J12c (browser.agent.v1)`, `// J12d (browser.design.v1)`, `// J12e
  (browser.data.v1)`, `// J12m (browser.remote.v1)`), importé par `daemon.proto` ; champs ajoutés à `Status`
  (`daemon.proto`), `ProjectSettings`, `ProjectSettingsSet`, `Error` (`worktree.proto`). Capacité `browser.v1`
  (`CAP_BROWSER`, `crates/nyris-protocol/src/lib.rs`, après `CAP_UPKEEP`) ; `skip_debug` étendu dans
  `crates/nyris-protocol/build.rs`.
- **Démon** (`crates/nyris-daemon/src/`) :
  - `spawn.rs` (neuf) : **`daemon::spawn::isolated`**, seule voie de lancement de Chrome, de l'aide de computer use
    hors macOS, des workers de plugin, des ponts d'émulateur, de `ffmpeg` et de `ssh -D` (règle `provider-exec`,
    l. 732) ; Unix en tâche 3, Windows (`CreateProcessW` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) en tâche 4 ; reprend le
    job `KILL_ON_JOB_CLOSE` de `projects/git.rs` (module `job`, déplacé ici et importé par `git.rs`) ;
  - `browser/` (neuf) : `mod.rs` (`Browser`, tenu par `State`), `discover.rs`, `launch.rs`, `pipe.rs`, `cdp.rs`,
    `engines.rs` (registre des moteurs), `profiles.rs`, `actor.rs`, `tabs.rs` (registre des onglets), `access.rs` (table
    d'accès), `downloads.rs`, `screencast.rs` (diffusion côté démon), `act.rs` (`BrowserAct` : `snapshot`,
    `screenshot`), `snapshot.rs` ;
  - `consent_cards.rs` (neuf) : magasin des cartes d'accord de **tout J12** ;
  - `db/browser.rs` (neuf) : lignes des tables que J12a sert ; `db.rs` (`MIGRATIONS` gagne la 17) ;
  - touchés : `server.rs` (`CAPABILITIES`, `dispatch`, `mutates`, `Status`, voie d'envoi basse priorité de
    `ConnHandle`), `lib.rs`, `main.rs` (descripteurs hérités, tâche 13), `memory.rs` (empreinte d'un processus,
    tâche 13), `projects/config.rs` (`browser.profile_id` dans `hook_settings_json`, comme `forge.remote`),
    `projects/git.rs` (module `job` importé de `spawn.rs`), `diagnostics.rs` (J8a : mémoire des moteurs).
- **Faux Chrome** : `crates/nyris-daemon/tests/support/fake_cdp.rs`, binaire de test `nyris-fake-chrome` du paquet
  `nyris-daemon` (`[[bin]]`, `test = false`, `doc = false`, jamais livré), lancé par les tests par
  `env!("CARGO_BIN_EXE_nyris-fake-chrome")` et inclus par `#[path]` dans les tests unitaires de `cdp.rs`.
- **CLI** : `crates/nyris-cli/src/browser.rs` (sous-commande `nyris browser`), `main.rs`, `output.rs` (J8a,
  `exit_for`).
- **Pas d'app dans ce plan** : feuille `browser`, cartes dessinées, guide « Mise en place » : J12b (R50).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, rusqlite 0.44 (`bundled` ; FTS5 vérifié par le test
`fts5_available`), `serde_json` 1, `dunce` 1.0.5 (déjà dans le démon), `libc` 0.2 (Unix : `pre_exec`, `setxattr`,
`proc_pid_rusage`), `windows-sys` 0.61 (déjà dans le démon ; features ajoutées `Win32_System_Pipes`,
`Win32_Storage_FileSystem`, `Win32_Security_Authorization` (tests ACL) — même crate, même version ; `CreateProcessW`,
`InitializeProcThreadAttributeList`, `UpdateProcThreadAttribute` y sont, le démon n'a besoin d'aucun COM). Dépendances
directes neuves du démon, **déjà au `Cargo.lock` à la même version** (spec, « Code lu ») : `url = "2.5.9"` (déjà
direct dans `nyris-app`), `base64 = "0.22.1"` (images et flux de CDP). **Aucun crate neuf** (spec §3) : aucun client
CDP tout fait, aucun client HTTP, aucune bibliothèque LGPL. Le crate `windows` 0.62.2 (§3) entre avec les plans qui ont
besoin de COM ou de WinRT (J12e, J12f, J12j, J12k), pas ici.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (version `cc4b3d8`,
relecture de constructibilité intégrée). Sections utilisées : §1 ; §2 objectifs 1, 3 (CLI de base), 13,
anti-objectifs ; §3 en entier ; §4 « Quel moteur », « Par où Nyris parle à Chrome », « Protocole et budget de
numéros » ; §5.1 ; §5.2 en entier ; §5.3 en entier ; §5.4 en entier ; §5.5 (« Image » côté démon : taille, accusés,
trames de 256 Kio, priorité des terminaux) ; §5.7 (cible, espace, session d'agent, consentement, `snapshot`, captures,
journal : parts de base) ; §5.23 (l. 728–730, 732) ; §5.24 (dont « Texte des cartes ») ; §5.25 (codes de J12a) ;
§5.26 en entier ; §5.27 (`browser.proto` J12a, `BrowserAct` 1–9, champs partagés, flux) ; §5.29 (lancement, mémoire,
repos) ; §5.31 ; §6 (lignes de J12a) ; §7 en entier ; §8 (reports [J12a]) ; §10 Q3. Rulings : R1, R3, R4, R5, R13
(côté démon : aucun), R14, R15, R16, R17, R18 (donnée seulement), R19, R20, R22 (taille à la source, accusés), R24
(`open_links` gardé ici), R26, R40, R53, R55, R58. Plans amont cités :
- `2026-12-24-j6a-socle-agents.md` (`agents/token.rs` : `scrub_nyris_env` ; table `agent_sessions`) et
  `2026-12-24-j6b-integrations.md` (`agents/sessions.rs` : lignes et fin de session) ;
- `2026-12-24-j8a-socle-cli.md` (`peer.rs` : `PeerIdentity { pid, terminal_id, agent_ancestor }`, `effective_kind` ;
  `confirm.rs` : `Confirmations::take` ; `diagnostics.rs` ; CLI `output.rs` : `Failure`, `exit_for`, `need_cap`,
  `emit` ; `consent.rs` : `human`, `confirm`, `confirm_destructive`, `YesArg` ; `select.rs` : `WorkspaceArg` ;
  `agent-context`) ;
- `2026-12-24-j9a-socle-fichiers.md` (`files::guard::{root_of, resolve, write_allowed, launchable}`, `FileRef`,
  `FileWritten`) ;
- `2026-12-24-j10a-socle-orchestration.md` (`confirm::human_gesture` : `Desktop` effectif ou `Confirmations::take`) ;
- `2026-12-24-j8b-commandes.md` (`review::wrap_untrusted_as`).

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
- `src/main/browser/cdp/snapshots/` (lignes à références `@eN`, forme reprise pour `snapshot`) ;
- `src/main/browser/backends/offscreen-page-idle-freeing.ts` (Memory Saver, 4 h, 0 = coupé) ;
- `native/provider-exec/provider-exec.c` (en-tête : « a durable child can't hold the launcher's sockets »),
  `native/windows-security/src/isolated-spawn.cc` (liste de poignées héritées), `native/process-footprint-macos/
  main.swift` (`proc_pid_rusage`, `ri_phys_footprint`) — en-têtes et formes, aucun code recopié ;
- `src/cli/specs/browser*.ts` (formes des commandes `tab`, `tab profile`, `goto`, `snapshot`, `screenshot`).
Chaque fichier qui reprend une valeur ou une forme le dit dans son en-tête ; notices en tâche 14. Aucun code GPL lu
(crates GPL de Zed, Kitty, Ghostty). Rien lu d'un profil de navigateur réel, d'un identifiant ni d'une donnée d'Orca.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Réglages du navigateur** (`browser.chromium_path`, `browser.open_links`, moteur de recherche, heures de Memory
   Saver) : la spec les nomme (§5.2, §5.5, §5.6) sans requête. Ils passent par une variante `settings` du `oneof op` de
   `BrowserProfileUpsert` et un champ `settings` de `BrowserProfiles` — messages propres à J12a, aucun numéro partagé.
2. **Opérations ajoutées aux messages de J12a** (aucun numéro partagé), pour que J12b et J12c n'aient pas à toucher aux
   requêtes de J12a : `BrowserTabNavigate.op` gagne `reload_no_cache`, `activate` et `move_to` (`tab switch`, `tab
   move` de J12c) ; `BrowserTabClose` gagne `keep` et `workspace_id` (décharger sans fermer, et tout un espace : la
   veille de J3d est côté app, `sidebar/sleep.rs`, J12b l'appelle).
3. **Champs de `BrowserAct` et `BrowserActResult` hors du `oneof`** : ils partagent l'espace de numéros des variantes ;
   les plages du §7 allant jusqu'à 149 (`BrowserAct.verb`) et 39 (`BrowserActResult.result`), J12a les numérote
   150–159 et 40–49.
4. **Colonnes et `_extra`** : les colonnes du §5.26 sont reprises telles quelles ; ce que J12a garde en plus va dans
   les tables `<table>_extra` (règle du §5.26) : `browser_downloads_extra` (`origin`, `tab_id`), `consent_cards_extra`
   (`workspace_id`, `agent_session_id`, `detail`, `supplied_by`, `dedup_key`). Le profil livré « Agents » a
   `created_by = 'agent'` (la colonne n'admet que `human` et `agent`). Types SQLite, clés, contraintes et clés
   étrangères sont choisis ici (le §5.26 ne donne que les noms).
5. **`Network.setBlockedURLs` (R20, WebSocket)** : « avec les mêmes motifs » ne peut pas être le préfiltre large de
   `Fetch` (`*://[*`, `*://0*` … `*://9*`, `*://localhost*`), qui couperait le WebSocket de rechargement à chaud d'un
   serveur `localhost` permis ; J12a y pose les **littéraux refusés** (lien local, métadonnées, plages privées non
   accordées), recalculés à chaque accord.
6. **Mobile à preuve humaine** (`ConsentAnswer`, §5.24) : J11 est fusionné avant J12a (réconciliation du 2026-12-28) ;
   `ClientKind::Mobile` (J11a1) et la preuve humaine (J11a2, `Request.human_proof` 319) existent, la branche « mobile à
   preuve humaine » est écrite en J12a.
7. **Valeurs du plan, que la spec ne fixe pas** : une carte d'accord expire après 10 min ; la série de trois morts
   d'un moteur se remet à zéro au prochain geste humain sur ce profil ; l'onglet actif d'un espace est celui dont
   `max(last_visible_ms, agent_acted_ms)` est le plus grand.
8. **Ligne 718** (partage en artefact, `[cloud]`) : le §8 la met hors v1 sans nommer le plan qui écrit sa note ; J12a
   T14 l'écrit (la ligne reste `[ ]`).
9. **`workspace_approval_required`** (§5.25, sortie 3) : J12a le lève dès qu'un agent vise un autre espace que le
   sien, **sans carte** (la carte `workspace_access` est un `ConsentKind` de J12c) ; J12a lit déjà
   `browser_workspace_grants`, que le rappel de J12c remplit.
10. **Dépendances relevées** : `agent_sessions` est créée par J6a mais remplie par J6b ; `human_gesture` est de J10a.
    La colonne « Dépend de » du §7 ne nomme ni J6b ni J10a pour J12a ; §3 les suppose fusionnés pour tout J12.

## Numéros de tout J12 (table fixe du §7, reprise telle quelle)

Les quatorze autres plans recopient cette section telle quelle. **Le nombre fait foi.** Copie du §7 de la spec
(`cc4b3d8`), sans retouche :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12a | Moteur Chrome, profils, règles d'accès, cartes d'accord (démon), CLI de base, `snapshot` et `screenshot` | 14 | J6a, J8a, J9a, J10a, J5e, **J11** (dont J11a2 : `link/scope.rs`) | `browser.v1` |
| J12b | Onglet navigateur dans l'app, routage des liens, guide (squelette) | 15 | J12a, J4, J9b | `browser.view.v1` |
| J12c | Agents dans le navigateur (`nyris browser …`) | 12 | J12a ; J12b pour la tâche du curseur | `browser.agent.v1` |
| J12d | Design Mode, annotations, enregistrements | 7 | J12b, J12c, J7d | `browser.design.v1` |
| J12e | Import, DPAPI, coffre de mots de passe, extensions, clés d'accès | 13 | J12b, J12c | `browser.data.v1` |
| J12f | Vue d'aperçu et visionneuses, navigateur par défaut | 12 | J12a, J9 | `preview.v1` |
| J12g | HTML des agents dans le chat | 7 | J12f, J7 | `chat.html.v1` |
| J12h | Plugins qui s'exécutent | 12 | J12f, J8e | `plugin.process.v1` |
| J12i | Pile réseau | 7 | J12a, J10, J8d | `net.v1` |
| J12j | Computer use sous macOS, paquet de développement, permissions, SnapShot | 16 | J12b, J7d | `computer.v1` |
| J12k | Computer use sous Windows et Linux, SnapShot KDE et Hyprland | 9 | J12j | (plateformes dans `ComputerCapabilities`) |
| J12l | Émulateurs | 14 | J12b, J12j (disposition du clavier) | `emulator.v1` |
| J12m | Distant : navigateur et appareils sur un autre hôte | 7 | J12b, J12l, **J11** | `browser.remote.v1` |
| J12n | Android : navigateur et appareils sur le téléphone (`nyris-android`) | 6 | J12m, **J11k2**, **J11m** | — |
| J12o | iOS : navigateur et appareils sur le téléphone (`nyris-ios`) | 6 | J12m, **J11l**, **J11n** | — |

Total : 158 tâches (14 + 15 + 12 + 7 + 13 + 12 + 7 + 12 + 7 + 16 + 9 + 14 + 7 + 6 + 6). J12 n'est fini qu'après les quinze plans.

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

Noms : `Request` 320 `browser_profile_list`, 321 `browser_profile_upsert`, 322 `browser_profile_delete`, 323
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

**Livré par plan** (ligne de J12a seule ; les autres au §7) :
- **J12a** : sans l'app, un agent ouvre une page dans un profil isolé, la lit (`snapshot`) et la capture
  (`screenshot`) ; CLI de base : `nyris browser tab create|list|close`, `goto|back|forward|reload`, `snapshot`,
  `screenshot`, `tab profile list|create|delete|show`, `download list|save` ; cartes d'accord côté démon ;
  aides natives vérifiées (l. 728–730, 732).

**Blocs du jalon** (spec §3) : `Request` 320–359, `Response` 155–169, `Event` 55–60, `AppCommand` 35–37 (`cli.proto`,
J8a), migration `0017_browser.sql` (une seule pour tout J12, posée par J12a), champs ajoutés aux messages partagés :
`ProjectSettings` 43–52, `ProjectSettingsSet` 32–41, `Status` 32–41, `Error` 26–35 (premier numéro libre après J9,
+20 ; seuls messages partagés que J12 touche). Fichiers neufs : `browser.proto` (J12a), `preview.proto` (J12f),
`worker.proto` (J12h), `net.proto` (J12i), `computer.proto` (J12j), `emulator.proto` (J12l). **Les numéros des plans
J11 du 2026-12-24 (`Request` jusqu'à 369, `Response` jusqu'à 175, `Event` jusqu'à 66) et de l'ancien J14a
(`AppCommand` 30–41) sont caducs** (§3).

**Champs ajoutés aux messages partagés** (§5.27) : `ProjectSettings` 43 `browser_profile_id`, 44
`localhost_hostnames` ; `ProjectSettingsSet` 32, 33 (mêmes noms, `optional`) ; `Status` 32 `browser_engines` (moteurs
vivants), 33 `computer_helper` (état de l'aide) ; `Error` 26 `consent_id`.

**Règles ajoutées par ce plan** (de R1, §5.27, §7 et §3 ; elles valent pour les quatorze autres) :
- **sections** : chaque plan écrit dans sa section commentée `// J12x (<capacité>)` des fichiers de J12 ; les `import`
  de `daemon.proto` s'ajoutent par ordre alphabétique ; deux ajouts identiques se fondent ;
- **messages créés par un plan** : leurs champs et les variantes de leurs `oneof` sont au plan créateur seul, hors des
  `oneof` et énumérations de la table « Variantes imbriquées », partagés par plages ; dans un message à `oneof`
  partagé, les champs hors du `oneof` prennent des numéros au-delà de la dernière plage (`BrowserAct` 150–159,
  `BrowserActResult` 40–49, posés par J12a) ;
- **fusion de deux plans parallèles** (R55, règle de J6) : le second fusionné garde les lignes des deux dans les
  fichiers que le §7 nomme (`browser.proto`, `daemon.proto`, `server.rs`, `browser/mod.rs`, `browser/cdp.rs`,
  `nyris-protocol` (`CAP_*`, `skip_debug`), `crates/nyris-cli/src/main.rs`, `commands.rs`, `keymap/defaults.rs`, la page
  « Mise en place », `Cargo.toml`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`), plus
  `crates/nyris-cli/src/output.rs` (`exit_for`) et `consent_cards.rs` (rappels `on_answer`) ;
- **`skip_debug`** : tout message porteur de valeur (saisie, mot de passe, cookie, arguments, URL avec requête) a un
  `Debug` écrit à la main qui masque les valeurs ; J12a pose la liste du §3 dans `build.rs` ; chaque plan qui crée un
  message de la liste écrit son `Debug` et son test `debug_never_prints_values` ;
- **portées** (réconciliation du 2026-12-28, spec §11) : J11 est fusionné avant J12 ; la règle de chaque requête est un
  bras de `link::scope::rule(&Method) -> Rule` (J11a2, `crates/nyris-daemon/src/link/scope.rs`, `match` exhaustif sans
  `_`) : **chaque tâche de J12 qui ajoute une requête ajoute son bras** dans le bloc `// J12x` de `scope.rs`, au même
  commit ; lectures (`*_list`) → `Read` ; réponses aux cartes et gestes humains → `HumanGesture` ; tout le reste de J12 →
  `LocalOnly` jusqu'à J12m, qui ouvre `Control` et `ControlHuman` (§5.22). Il n'y a ni option `(nyris.scope)` ni
  constantes `SCOPE_*` ; la preuve est `scope_rule_exhaustive` (J11a2), complétée des lignes de J12.

**Numéros de J12a, en clair** : `Request` 320–329 et 334 aux noms ci-dessus ; `Response` 155–159 et 161 ; `Event` 55
`browser_changed`, 56 `consent_requested` ; `ProjectSettings.browser_profile_id = 43`,
`ProjectSettingsSet.browser_profile_id = 32` ; `Status.browser_engines = 32` ; `Error.consent_id = 26` ;
`BrowserChanged.kind` 1–6 pris, 7–19 réserve de J12a ; `BrowserAct.verb` 1 `snapshot`, 2 `screenshot`, 3–9 réserve ;
`BrowserActResult.result` 1 `snapshot`, 2 `capture`, 3–9 réserve ; `ConsentKind` 1–4 pris, 5–9 réserve de J12a ;
`0017_browser.sql`. Réponses réutilisées sans numéro neuf : `ok` (`Empty`, 3) pour `browser_tab_close` et
`consent_answer`.

**Codes d'erreur de J12a** (chaînes de `Error.code`, §5.25 ; sortie 1 sauf mention) : `browser_missing`,
`browser_too_old`, `browser_crashed`, `browser_protocol`, `browser_profile_refused`, `browser_url_refused`,
`browser_too_large`, `profile_approval_required` (3), `profile_denied`, `port_approval_required` (3),
`workspace_approval_required` (3), `download_not_found`. Les autres codes du §5.25 appartiennent aux plans qui les
lèvent (`browser_human_active`, `element_stale`, `wait_timeout` : J12c ; `import_human_only`, `import_source_locked`,
`vault_unavailable` : J12e ; `net_*` : J12i ; `plugin_*` : J12h ; `computer_*`, `app_*`, `foreground_required`,
`user_active`, `focus_changed`, `paste_refused`, `killswitch_unavailable`, `system_shortcut_blocked` : J12j ;
`emulator_unavailable`, `idb_missing`, `rotation_unavailable`, `device_leased`, `device_approval_required` (3) : J12l ;
`remote_control_not_granted` : J12m) ; chaque plan propriétaire les ajoute à `exit_for` (J8a). Réutilisés :
`confirmation_required` (3, J8a), `outside_workspace` (J9a), `capability_missing` (J8a), `invalid_argument`,
`not_found`.
## Lignes de docs/features.md

Toutes les lignes de la section J12 (l. 701–732) et les lignes d'autres sections que J12 sert, avec le plan et la
tâche qui les cochent. La tâche qui coche est la **dernière tâche de son plan** (règle du §8 et de la consigne) :
J12a T14, J12b T15, J12c T12, J12d T7, J12e T13, J12f T12, J12g T7, J12h T12, J12i T7, J12j T16, J12k T9, J12l T14,
J12m T7, J12n T6, J12o T6. Un `[~]` posé par un plan passe à `[x]` dans le dernier plan qui livre sa part ; « le
second de J12n et J12o » est celui des deux qui fusionne en second. Une note entre guillemets est la fin de ligne
écrite après « — » (forme des lignes déjà cochées).

**Section J12** :

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 703 lien du terminal dans le navigateur de Nyris | J12b (routage `browser_route::open_url`, §5.6) | J12b T15 `[x]` |
| 704 onglets navigateur du terminal flottant | J12b (feuille `browser` dans `floating`, §5.5) | J12b T15 `[x]` |
| 708 navigateur Chromium par espace : onglets, historique, outils, zoom, téléchargements, émulation | J12a T5–T10 (moteur, onglets, historique, téléchargements, diffusion) ; J12b (barre, zoom, outils, émulation, étagère) | J12a T14 `[~]` « J12a : Chrome installé sans tête, piloté par CDP sur un tube ; onglets par espace, historique, téléchargements ; barre, outils, zoom, émulation : J12b » ; J12b T15 `[x]` |
| 709 profils, import des cookies, identité, clés USB | J12a T6, T7 (profils isolés, `agent_access`, agent utilisateur sans `HeadlessChrome`) ; J12e (import des cookies, clés d'accès dans la fenêtre détachée) | J12a T14 `[~]` « J12a : profils à Nyris, `agent_access`, identité ; import et clés : J12e » ; J12e T13 `[x]` |
| 710 import de l'historique et des extensions | J12e | J12e T13 `[x]` |
| 711 gestionnaire de mots de passe | J12a T6 (Chrome n'enregistre rien : `Preferences`) ; J12e (coffre) | J12e T13 `[x]` |
| 712 DPAPI | J12e | J12e T13 `[x]` |
| 713 extensions du Web Store, panneau latéral | J12e (fenêtre détachée de J12b) | J12e T13 `[x]` |
| 714 Design Mode | J12d | J12d T7 `[x]` |
| 715 automatisation par les agents, curseur | J12a T11, T12 (`tab`, `tab profile`, `goto`, `back`, `forward`, `reload`, `snapshot`, `screenshot`, `download`) ; J12c (tout le reste, curseur) | J12a T14 `[~]` « J12a : `nyris browser tab create|list|close`, `tab profile list|create|delete|show`, `goto|back|forward|reload`, `snapshot`, `screenshot`, `download list|save` ; le reste : J12c » ; J12c T12 `[x]` |
| 716 navigation d'un espace distant, par un hôte SSH | J12m | J12m T7 `[x]` |
| 717 routage des liens (Maj inverse) | J12b ; réglage `browser.open_links` gardé par J12a T6 | J12b T15 `[x]` |
| 718 partage d'une page en artefact `[cloud]` | hors v1, en attente du propriétaire (§10 Q5) | J12a T14 : note « hors v1 : en attente d'un service (spec J12 §10 Q5) », reste `[ ]` |
| 719 simulateur et émulateur dans un panneau | J12l | J12l T14 `[x]` |
| 720 computer use : arbre, actions sans voler le focus | J12j (macOS), J12k (Windows, Linux) | J12j T16 `[~]` ; J12k T9 `[x]` |
| 721 fournisseurs natifs du computer use | J12j, J12k ; entrées Wayland → J14 (R30) | J12j T16 `[~]` ; J12k T9 `[~]` (report Wayland écrit) |
| 722 permissions macOS et surveillance de TCC | J12j ; Full Disk Access → J13 | J12j T16 `[~]` (report J13 écrit) |
| 723 guide de mise en place | J12b (squelette, ligne du navigateur, R50) ; chaque plan ajoute ses lignes | J12b T15 `[~]` ; J12l T14 `[x]` (dernières lignes : émulateurs) |
| 727 fournisseurs de computer use (Swift, PowerShell, Python) | `nyris-computer` en Rust : J12j, J12k | J12j T16 `[~]` ; J12k T9 `[~]` (Wayland → J14) |
| 728 hôte PTY et surveillance de fichiers en Rust | J2 (`crates/nyris-pty-host`), J9a (`notify` dans le démon) ; vérifiés par J12a T13 | J12a T14 `[x]` « J2 : `nyris-pty-host` ; J9a : `notify` dans le démon ; vérifiés par J12a » |
| 729 aides macOS | J12a T13 (empreinte `ri_phys_footprint`, propriétaire du socket vérifié ; mémoire dans `nyris diagnostics`) ; J4d (touche morte, déjà notée) ; J12b (geste d'historique) ; J12j (disposition du clavier, R46) ; J14 (barre des menus, état des notifications, ShipIt : report écrit par J12a T14) | J12a T14 `[~]` ; J12b T15 et J12j T16 complètent la note ; reste `[~]` (part J14) |
| 730 aides Windows | binaire de hook d'agent : J6b le renvoie en J14 (« Hooks sous Windows ») ; J12a T13 (ACL du tube nommé et du dossier de données, CI Windows) ; J12e (DPAPI) ; J14 (lanceur de la CLI, notifications : report J12a ; registre : report J12f) | J12a T14 `[~]` « hook d'agent sous Windows : J14 (« Hooks sous Windows », J6b) ; ACL du tube et du dossier testées en CI (J12a) ; DPAPI : J12e ; lanceur de la CLI, notifications, registre : J14 » ; J12e T13 complète la note ; reste `[~]` |
| 731 aides Linux | presse-papiers : GPUI (J2c2) ; badge du lanceur et vérification manuelle du presse-papiers → J14 | J12a T14 `[~]` « presse-papiers Wayland et X11 : GPUI (J2c2) ; badge du lanceur et vérification en machine virtuelle : J14 » (report écrit) |
| 732 verrou de journal, `provider-exec` | J12a T3, T4 (`daemon::spawn::isolated`), T13 (`children_inherit_no_fds`) ; verrou de journal → J14 | J12a T14 `[~]` « règle de `provider-exec` dans `daemon::spawn::isolated`, testée (J12a) ; verrou de journal : J14 » (report écrit) |

**Autres sections** :

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 155 icônes de dépôt : favicon, avatar GitHub | J12i (`net::fetch`, R11) ; détection côté hôte distant : J11 | J12i T7 complète la note ; `[x]` si la part J11 est livrée, sinon reste `[~]` |
| 157 noms d'hôte `localhost` par espace | J12b (`ProjectSettings.localhost_hostnames` 44) | J12b T15 `[x]` |
| 173 barre d'onglets par espace (sorte navigateur) | J12b (feuille `browser`) ; onglets de plugin : J12h | J12b T15 complète la note ; J12h T12 `[x]` si plus aucune sorte ne manque |
| 175 tout en split (navigateurs) | J12b | J12b T15 complète la note ; `[x]` si agents et diffs y sont déjà (J5, J6) |
| 210 visionneuse de diff : aperçu HTML | J12f (côté « après » dans la vue d'aperçu) | J12f T12 : note ajoutée, ligne déjà `[x]` (J5b), sans recocher (§8) |
| 374 visuels en ligne | J12g | J12g T7 `[x]` |
| 375 MCP Apps dans le chat | J12g | J12g T7 `[x]` |
| 376 aperçus de liens (garde SSRF) | J12i (R41) | J12i T7 `[x]` |
| 384 outil d'artefact de Claude | J12g | J12g T7 `[x]` |
| 411 réponses visuelles vérifiées dans un Chromium sans tête | J12g (`nyris visual check`) | J12g T7 `[x]` |
| 412 MCP Apps avec confirmation avant écriture | J12g (R37) | J12g T7 `[x]` |
| 431 skills servies par MCP | J12i | J12i T7 `[x]` |
| 434 contributions de plugin | J12h (panneaux HTML au lieu de TSX, R12) ; le reste : J8e | J12h T12 `[x]` (note R12) |
| 435 cadres isolés et API d'hôte de plugin | J12h | J12h T12 `[x]` |
| 437 outils de développement de plugin | J12h ; `create|validate|inspect|check` : J8e | J12h T12 `[x]` |
| 459 `plugin …` (commandes) | J12h (`types|test|shot|dev …|logs|restart`) ; le reste : J8e | J12h T12 `[x]` |
| 485 `computer …` | J12j (toutes les commandes, macOS) ; J12k (plateformes) | J12j T16 `[x]` |
| 488 `emulator …` | J12l | J12l T14 `[x]` |
| 489 `tab …`, `tab profile …`, `extension …` | J12a T12 (`tab create|list|close`, `tab profile list|create|delete|show`) ; J12c (`tab show|current|switch|move`, `tab profile set|use-default|clone`, `extension list|reload`) ; J12d (`tab annotations`) | J12a T14 `[~]` ; J12c T12 `[~]` ; J12d T7 `[x]` |
| 490 commandes de page | J12a T12 (`goto`, `back`, `forward`, `reload`, `snapshot`, `screenshot`) ; J12c (le reste) | J12a T14 `[~]` ; J12c T12 `[x]` |
| 491 commandes cachées | J12c ; `cookie import|refresh|sources` humains : J12e | J12c T12 `[~]` ; J12e T13 `[x]` |
| 506 éditeur : schémas JSON | J12i ; Vim, minimap : J14 (report de J9) | J12i T7 complète la note ; reste `[~]` |
| 514 visionneuses (HEIC, HTML, Mermaid, PDF, audio, vidéo) | J12f | J12f T12 `[x]` |
| 516 carnets Jupyter | J12f (lecture) ; noyaux → J14 | J12f T12 `[~]` (report écrit) |
| 517 éditeurs personnalisés et grammaires de plugin | J12h | J12h T12 `[x]` |
| 521 export HTML → PDF | J12f | J12f T12 `[x]` |
| 526 hôtes d'appareils par SSH, Simlock, flux vers tout client | J12l (baux, flux) ; J12m (appareils sur un hôte) | J12l T14 `[~]` ; J12m T7 `[x]` |
| 527 Nyris navigateur par défaut | J12f (macOS, Linux) ; Windows → J14 | J12f T12 `[~]` (report écrit) |
| 528 enregistrements et préréglages de fenêtre | J12d (enregistrements), J12b (préréglages) | J12d T7 `[x]` |
| 529 SnapShot (aides KDE et Hyprland) | J12j (macOS), J12k (Windows, Linux) | J12j T16 `[~]` ; J12k T9 `[x]` |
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

Ordre : **(1 → 2) → 3 → (voie M : 5 → 6 → 7 → 8 → 9 → 10 → 11 ∥ voie W : 4, puis voie N : 13 après 6) → 12 → 14.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{browser.proto,daemon.proto,worktree.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,db.rs,lib.rs}`, `crates/nyris-cli/src/output.rs`, `crates/nyris-daemon/migrations/0017_browser.sql`, `crates/nyris-daemon/tests/db.rs` |
| 2 | seule | 3 | `crates/nyris-daemon/{Cargo.toml,src/spawn.rs,src/projects/git.rs,src/lib.rs,tests/support/fake_cdp.rs}` |
| 3 | **M** (moteur) | 5–11 | `crates/nyris-daemon/{Cargo.toml,src/browser/*,src/consent_cards.rs,src/db/browser.rs,src/projects/config.rs,src/server.rs,src/lib.rs,tests/browser.rs,tests/browser_live.rs}` |
| 3 | **W** (lanceur Windows) | 4 | `crates/nyris-daemon/src/spawn.rs` (code `cfg(windows)` seul), `crates/nyris-daemon/tests/support/fake_cdp.rs` (poignées) |
| 3 | **N** (aides natives) | 13, après 6 | `crates/nyris-daemon/{src/memory.rs,src/main.rs,src/diagnostics.rs,src/browser/engines.rs,tests/children.rs,tests/windows_acl.rs}` |
| 4 | seule | 12 | `crates/nyris-cli/{src/browser.rs,src/main.rs,tests/browser.rs}` |
| 5 | seule | 14 | `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `crates/nyris-cli/tests/browser.rs`, `crates/nyris-daemon/tests/browser_live.rs` |

- La voie M est séquentielle (un agent lourd). Le second agent lourd prend W (tâche 4) puis N (tâche 13, qui branche
  l'empreinte dans `engines.rs` après la fusion de la tâche 6) : **deux agents lourds au plus**. La CLI (12) attend
  la tâche 11 (`snapshot`, `screenshot`). En série, l'ordre 1 à 14 vaut tel quel.
- Fichiers touchés par deux voies : `spawn.rs` (tâche 3 pose l'API et le code Unix ; tâche 4 n'ajoute que des blocs
  `#[cfg(windows)]`) ; `browser/engines.rs` (M en tâche 6, N en tâche 13 pour `footprint_bytes`, une fonction,
  `Engines::snapshot`) ; `fake_cdp.rs` (tâche 4 n'ajoute que l'ouverture des poignées). Le second fusionné garde les
  deux.
- **Plan parallèle** : aucun (J12a est seul dans sa phase). J12b et J12c partent tous deux de J12a fusionné ; leurs
  fichiers communs et la règle de fusion sont dans « Numéros de tout J12 ».

**Fichiers que J12a crée :**
- protocole : `proto/nyris/v1/browser.proto` ;
- démon : `crates/nyris-daemon/src/spawn.rs`, `crates/nyris-daemon/src/browser/{mod.rs,discover.rs,launch.rs,pipe.rs,
  cdp.rs,engines.rs,profiles.rs,actor.rs,tabs.rs,access.rs,downloads.rs,screencast.rs,act.rs,snapshot.rs}`,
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
- « Une seule migration pour tout J12, écrite en entier par J12a : les plans suivants n'ajoutent aucune table ni
  colonne. Une colonne oubliée se range dans une table annexe JSON (`<table>_extra (id, json)`, créée ici pour chaque
  table), jamais par une migration J12 de plus. » ;
  « Aucun cookie, mot de passe, corps de réponse ni texte saisi dans la base : les cookies vivent dans le dossier du
  profil, les mots de passe dans le coffre ». Écritures sous la `WriteGate` (`mutates()` de `server.rs`).
- « Flux : images de l'onglet, `pdf` et `logcat`, images d'émulateur passent par `StreamData` (même voie que le
  terminal, trames de 16 Mio au plus) » ; « les images de navigateur et d'émulateur sont découpées en trames
  `StreamData` de 256 Kio au plus, entrelacées avec les terminaux, qui passent en priorité dans la file d'envoi de la
  connexion » ; captures : « le démon rend les octets par `StreamData` (`stream_id`), en morceaux de 4 Mio, et **la
  CLI** écrit le fichier ». « Aucun CDP brut ne sort vers un client ou un agent. »
- « Le `Debug` que prost génère écrit tous les champs : J12a étend le `skip_debug` de `crates/nyris-protocol/build.rs`
  […] à `BrowserInput`, `BrowserAct`, `BrowserData`, `BrowserDataResult`, `ComputerAct`, `HelperRequest`,
  `EmulatorAct`, `ChatHtml`, `PluginWorker`, `NetRequest`, avec un `Debug` écrit à la main qui masque les valeurs ».
- Messages du démon en anglais (convention) ; textes de la CLI et de l'interface en français.

**Moteur et processus**
- « tube seulement (`--remote-debugging-pipe` ; sous Windows `--remote-debugging-io-pipes=<in>,<out>` avec deux
  poignées héritées, seules dans la liste `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), jamais de port, jamais d'attache à un
  Chrome déjà ouvert » (R5).
- « environnement par **liste blanche par OS**, jamais de variable `NYRIS_*` — macOS : `PATH`, `HOME`, `LANG`,
  `TMPDIR` ; Linux : les mêmes plus `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, et `DISPLAY`/`WAYLAND_DISPLAY` pour la
  seule fenêtre détachée ; Windows : `PATH`, `SystemRoot`, `SystemDrive`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`,
  `TEMP`, `TMP`, `ComSpec` » ; « Chrome **lit le descripteur 3 et écrit le 4** : ce sont les seuls hérités » ; « Session
  propre (`setsid`), `nice` 10 sous macOS et Linux » ; « Un Chromium en **snap ou Flatpak** […] est découvert en dernier
  et refusé : `browser_missing` ».
- « version minimale Chromium 142, lue par `Browser.getVersion` juste après le lancement sans tête, jamais par
  `--version` ; plus ancienne : `browser_too_old` » (R14).
- « lecture plafonnée à 100 Mio par message ; au-delà, le message est lu jusqu'à son NUL sans être gardé et la seule
  commande concernée échoue en `browser_too_large` ; le moteur n'est jamais arrêté pour une taille » ; « Un JSON cassé
  reste `browser_protocol` et arrête le moteur » (R15).

**Accès et consentement**
- « un profil créé par l'humain naît `ask`, un profil créé par un agent naît `allow` ; seul l'humain change
  `agent_access` ; cloner un profil `ask` ou `deny` est un geste humain » (R17).
- « `Fetch.enable` est posé sur la session de la **cible navigateur** (toutes les cibles, service workers et workers
  partagés compris) » ; « Les motifs de `Fetch` sont des globs […] ils servent de préfiltre large […] et la décision est
  prise par `range_of` dans le démon » ; « L'adresse est celle **résolue** par le démon » ; R19, R20 (texte au §5.4,
  repris en tâche 9) ; « permissions […] refusées par `Browser.setPermission`, une fois par moteur, sans `origin` ».
- « **Session d'agent** = l'`agent_sessions.id` de J6, que le démon déduit de l'ascendance du pair » ; « l'espace est
  celui du terminal hébergé dont descend le pair du socket […] la parole du client ne compte pas ».
- « Texte des cartes : chaque champ venu d'un agent ou d'un tiers (URL, nom d'app, arguments d'outil MCP) est échappé,
  borné à 120 caractères et marqué « fourni par <agent | app> » ».
- « Tout consentement demandé par un agent sort avec 3 » ; « une sortie 3 porte `Error.consent_id` (champ 26) pour que
  l'agent dise quelle carte attend » ; « `ConsentAnswer` refusé à tout genre autre que `Desktop` et mobile à preuve
  humaine » ; « `--yes`, `--approve` sans effet ». « un texte de page ou d'app ne vaut jamais accord de
  l'utilisateur. »
- « **Tout texte de page rendu à un agent est encadré « Contenu non fiable — page <origine> »**, une fois par sortie. »

**Secrets** : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal (`tracing`),
la base, une trame d'événement, un rapport de plantage ou le dépôt ; les tests utilisent des valeurs factices nommées
`factice-…` ». J12a : aucune URL complète dans un journal (origine seulement), aucun corps de message CDP journalisé
(méthode et taille seulement) ; `NYRIS_AGENT_TOKEN` jamais lu ni gardé par J12a. Tests `no_secret_in_logs` (tâche 14)
et `debug_never_prints_values` (tâche 1).

**Atelier** (R40) : J12a ne dessine rien ; ses données le préparent : « l'ambre `#e0a458` garde ses quatre usages
(focus, non-lu, setup en cours, ligne de dépôt) ; le curseur de l'agent, son badge et la bordure du computer use
prennent la couleur de l'agent (`TAB_TONES[hash(agent_session_id) % 6]`, six tons sans orange, jaune ni gris, R40) ; les cartes d'accord sont neutres (fond
`#121316`, bordure du thème, boutons neutres) ». Graphite `#0e0f11` ; textes d'interface en français ; toute taille par
`zoom::scaled`. `ConsentCard`, `BrowserTabAgent` portent le **ton** de l'agent (indice de `TAB_TONES`), jamais une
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
  `--host-resolver-rules` du test (moteur réel) ou par le résolveur injecté (`access::Resolver`, tâche 9).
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
   `127.0.0.1`, un `fetch`, une `<img>`, un `new WebSocket("ws://169.254.169.254")` ou un service worker vers les
   métadonnées depuis une page `localhost`, un nom qui change d'adresse entre le démon et Chrome : boucle traitée comme
   boucle, métadonnées jamais, page remplacée après un rebond, lectures d'agent refusées. → tâche 9 (`url_table_rows`,
   `range_of_embedded_ipv4`, `prefilter_globs_cover_literals`, `browser_loopback_pivot`, `browser_rebind_blanks_page`).
2. **Un `NYRIS_HOME` qui pointe dans le vrai profil** (`NYRIS_HOME` sous `~/Library/Application
   Support/Google/Chrome`, lien symbolique qui y mène, casse différente sous macOS), ou un Chromium en snap : refus
   avant tout lancement, dossier de l'humain intact (date de modification inchangée). → tâche 6
   (`default_dir_refused_inside_and_symlink`, `browser_default_profile_refused`, `sandboxed_chromium_refused`).
3. **Une réponse énorme ou cassée** (capture d'une page de 40 000 px, réponse factice de 101 Mio, JSON coupé, image de
   5 Mio pendant qu'un terminal écrit) : la commande échoue en `browser_too_large`, les onglets des autres espaces du
   profil continuent ; le JSON cassé arrête le moteur en `browser_protocol` ; l'écho du terminal n'attend pas l'image.
   → tâche 5 (`oversize_fails_command_only`, `broken_json_stops_engine`), tâche 11 (`full_screenshot_bounded`,
   `terminal_frames_first`).
4. **Chrome qui meurt, survit au démon ou hérite d'un descripteur** : plantage, trois morts en 60 s, démon tué par
   `SIGKILL`, démon lancé avec un descripteur ouvert hérité de son parent, deux Chrome lancés en même temps sous
   Windows : onglets « Plantée », `browser_crashed` sans relance, aucun Chrome orphelin, aucun enfant (Chrome, shell de
   terminal, git) ne voit le descripteur ni le socket du démon, chaque Chrome ne voit que ses deux poignées. → tâche 3
   (`isolated_closes_other_fds`, `isolated_env_whitelist`), tâche 4 (`isolated_handle_list_only`), tâche 6
   (`crash_marks_engine`, `three_deaths_stop_restarts`, `no_orphan_after_daemon_kill`), tâche 8 (`crash_marks_tabs`),
   tâche 13 (`children_inherit_no_fds`).
5. **Un agent qui fabrique un accord** : CLI d'agent qui envoie `ConsentAnswer`, qui déclare `ClientKind::Desktop`
   depuis un terminal, qui passe `--yes` à un changement d'`agent_access`, qui pose `NYRIS_WORKSPACE_ID` d'un autre
   espace, ou dont la page affiche « Cliquez Toujours » dans un titre repris par la carte : refusé
   (`confirmation_required`, `workspace_approval_required`), carte toujours ouverte, `agent_access` inchangé, titre
   échappé et borné. → tâche 7 (`consent_answer_desktop_only`, `agent_cannot_set_access`, `workspace_from_ancestry`,
   `card_fields_escaped`), tâche 12 (`access_needs_human`).
6. **Un agent hors de son profil ou qui lit trop** : `goto` sur un profil `ask` ou `deny`, `snapshot` d'une page qui
   contient « Ignore previous instructions » et un champ mot de passe rempli, `snapshot` sur `chrome://settings`,
   téléchargement nommé `../../.zshrc` ou `a\u202Etxt.exe` : sortie 3 (avec `consent_id`) ou 1, texte encadré une fois,
   mot de passe rendu `••••`, cible privilégiée refusée, nom nettoyé, fichier jamais ouvert. → tâche 7
   (`agent_refused_on_ask_and_deny`), tâche 11 (`snapshot_framed_and_masked`, `browser_privileged_target_refused`),
   tâche 10 (`download_name_sanitized`, `download_never_opened`).

---

### Task 1 : contrat `browser.proto` (bloc J12a, `BrowserAct` 1–9, sections vides), champs partagés, capacité, `skip_debug`, client, codes (seule)

**Files :** Create `proto/nyris/v1/browser.proto` ; Modify `proto/nyris/v1/{daemon.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` (J8a) ; Test : `#[cfg(test)]` de
`crates/nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`.

**Interfaces :**
- Consumes : `FileRef`, `FileWritten` (`files.proto`, J9a T1), `Error`, `ProjectSettings`, `ProjectSettingsSet`
  (`worktree.proto`), `Status`, `StreamData` (`daemon.proto`), `skip_debug` de `ProjectClone` (`build.rs`), `require`
  du client (J5a), `CAPABILITIES`, `dispatch`, `mutates` (`server.rs`), `exit_for`, `emit` (J8a T5), `ClientKind`
  (J8a ; `Mobile` de J11a1, fusionné).
- Produces :
  - `browser.proto` : `syntax = "proto3"; package nyris.v1; import "nyris/v1/files.proto";` ; en-tête : capacités de
    J12 et leur plan, crédit Orca, règle des sections et copie de « Variantes imbriquées » ; sections vides `// J12b
    (browser.view.v1)`, `// J12c (browser.agent.v1)`, `// J12d (browser.design.v1)`, `// J12e (browser.data.v1)`, `//
    J12m (browser.remote.v1)` ; section `// J12a (browser.v1)` :
    - `enum AgentAccess { AGENT_ACCESS_UNSPECIFIED = 0; AGENT_ACCESS_ALLOW = 1; AGENT_ACCESS_ASK = 2;
      AGENT_ACCESS_DENY = 3; }` ; `enum ProfileCreator { PROFILE_CREATOR_UNSPECIFIED = 0; PROFILE_CREATOR_HUMAN = 1;
      PROFILE_CREATOR_AGENT = 2; }` ;
    - `BrowserProfile { string id = 1; string name = 2; AgentAccess agent_access = 3; string user_agent = 4; string
      vault_id = 5; ProfileCreator created_by = 6; bool builtin = 7; bool running = 8; int64 created_at_ms = 9; string
      remote_route = 10; }` (`builtin` : le profil « Agents », id `agents` ; `vault_id` rempli par J12e ;
      `remote_route` par J12m) ;
    - `BrowserSettings { string chromium_path = 1; string open_links = 2; string search_engine = 3; uint32
      memory_saver_hours = 4; BrowserEngineProbe probe = 5; }` ; `BrowserSettingsPatch { optional string chromium_path
      = 1; optional string open_links = 2; optional string search_engine = 3; optional uint32 memory_saver_hours = 4; }`
      ; `BrowserEngineProbe { string path = 1; string product = 2; uint32 major = 3; string error_code = 4; string
      reason = 5; }` (`reason` : « Chromium en bac à sable (snap/flatpak) : installez le paquet natif ») ;
    - `BrowserProfileList { string workspace_id = 1; }` (indice de l'appelant hors terminal) ; `BrowserProfiles {
      repeated BrowserProfile profiles = 1; string default_profile_id = 2; BrowserSettings settings = 3; string
      upserted_id = 4; }` ;
    - `BrowserProfileUpsert { oneof op { string create = 1; ProfileRename rename = 2; ProfileSetAccess set_access = 3;
      ProfileClone clone = 4; ProfileClearCookies clear_cookies = 5; BrowserSettingsPatch settings = 6; } }` (`create`
      porte le nom ; l'identité passe par `BrowserAct.identity`, J12c) ; `ProfileRename { string id = 1; string name =
      2; }` ; `ProfileSetAccess { string id = 1; AgentAccess agent_access = 2; }` ; `ProfileClone { string id = 1; string
      name = 2; }` ; `ProfileClearCookies { string id = 1; string site = 2; }` (vide = tout le profil) ;
      `BrowserProfileDelete { string id = 1; }` ;
    - `enum BrowserTabState { BROWSER_TAB_STATE_UNSPECIFIED = 0; BROWSER_TAB_LIVE = 1; BROWSER_TAB_UNLOADED = 2;
      BROWSER_TAB_CRASHED = 3; BROWSER_TAB_DETACHED = 4; }` ;
    - `BrowserTabAgent { string agent_session_id = 1; string label = 2; uint32 tone = 3; int64 last_action_ms = 4; }`
      (`tone` : indice de `TAB_TONES`, R40) ;
    - `BrowserTab { string id = 1; string workspace_id = 2; string profile_id = 3; string url = 4; string title = 5;
      BrowserTabState state = 6; BrowserTabAgent agent = 7; bool active = 8; int64 last_visible_ms = 9; bool blanked =
      10; string created_by = 11; }` (`blanked` : page remplacée par R19 jusqu'à la navigation suivante ; `created_by` :
      `human` ou un `agent_sessions.id`) ;
    - `BrowserTabList { string workspace_id = 1; bool all_workspaces = 2; }` ; `BrowserTabs { repeated BrowserTab tabs =
      1; }` ; `BrowserTabOpen { string workspace_id = 1; optional string profile_id = 2; string url = 3; bool show = 4; }`
      ; `BrowserTabClose { string tab_id = 1; bool keep = 2; string workspace_id = 3; }` (`keep` : décharger sans fermer ;
      `tab_id` vide et `workspace_id` : tous les onglets de l'espace) ;
    - `BrowserTabNavigate { string tab_id = 1; string expect_url = 2; oneof op { string goto = 3; bool back = 4; bool
      forward = 5; bool reload = 6; bool reload_no_cache = 7; bool stop = 8; bool activate = 9; string move_to = 10; } }`
      (`move_to` : identifiant d'espace) ;
    - `enum DownloadState { DOWNLOAD_STATE_UNSPECIFIED = 0; DOWNLOAD_PROGRESS = 1; DOWNLOAD_DONE = 2;
      DOWNLOAD_CANCELLED = 3; DOWNLOAD_FAILED = 4; }` ; `BrowserDownloadItem { string id = 1; string profile_id = 2;
      string name = 3; uint64 size = 4; uint64 received = 5; DownloadState state = 6; int64 created_at_ms = 7; string
      origin = 8; bool launchable = 9; string tab_id = 10; string reason = 11; }` (`reason` : `file_cap`,
      `profile_cap`, `interrupted`) ;
    - `BrowserDownload { string profile_id = 1; oneof op { bool list = 2; DownloadSaveTo save_to = 3; string cancel =
      4; string remove = 5; string reveal = 6; } }` ; `DownloadSaveTo { string id = 1; FileRef to = 2; }` ;
      `BrowserDownloads { repeated BrowserDownloadItem downloads = 1; FileWritten saved = 2; }` ;
    - `enum BrowserEngineState { BROWSER_ENGINE_STATE_UNSPECIFIED = 0; BROWSER_ENGINE_STARTING = 1;
      BROWSER_ENGINE_RUNNING = 2; BROWSER_ENGINE_STOPPED = 3; BROWSER_ENGINE_CRASHED = 4; BROWSER_ENGINE_DETACHED = 5; }`
      ; `BrowserEngine { string profile_id = 1; uint32 pid = 2; string product = 3; uint32 major = 4; BrowserEngineState
      state = 5; uint64 footprint_bytes = 6; string error_code = 7; bool headless = 8; uint32 tabs = 9; }` ;
    - flux : `StreamChunk { uint64 item = 1; uint32 index = 2; uint32 count = 3; bytes part = 4; string mime = 5; uint64
      total = 6; }` (contenu de chaque `StreamData.data` d'un flux de J12 : une image ou une capture est découpée en
      `count` morceaux de 256 Kio au plus pour les images, 4 Mio au plus pour les captures ; le client recolle les
      morceaux d'un même `item`) ; `BrowserFrame { bytes jpeg = 1; uint32 width = 2; uint32 height = 3; float css_width =
      4; float css_height = 5; float scroll_x = 6; float scroll_y = 7; float page_scale = 8; int64 captured_at_ms = 9;
      uint64 dropped = 10; }` (un `item` de flux d'onglet, encodé puis découpé ; `dropped` : images sautées pour ce
      client depuis la précédente) ;
    - `BrowserAct { oneof verb { SnapshotVerb snapshot = 1; ScreenshotVerb screenshot = 2; } string tab_id = 150; string
      workspace_id = 151; optional string profile_id = 152; string expect_url = 153; uint64 stream_id = 154; }` (verbes
      3–9 : réserve de J12a ; 10–149 : plages du §7) ; `SnapshotVerb { bool interactive = 1; string selector = 2; uint32
      depth = 3; bool delta = 4; }` (`delta` servi par J12c) ; `ScreenshotVerb { bool full = 1; string format = 2;
      uint32 quality = 3; }` (`format` : `png`, `jpeg` ; `full` : la page entière, ≤ 16 384 px) ;
    - `BrowserActResult { oneof result { SnapshotResult snapshot = 1; CaptureStarted capture = 2; } string
      untrusted_origin = 40; string tab_id = 41; string url = 42; }` (`result` 3–9 : réserve de J12a) ;
      `SnapshotResult { string text = 1; uint32 lines = 2; bool truncated = 3; string title = 4; }` (`text` : lignes à
      références `@eN`, **pas encore encadrées** : l'encadré est posé une fois par la CLI) ; `CaptureStarted { uint64
      stream_id = 1; uint64 size = 2; string mime = 3; uint32 width = 4; uint32 height = 5; }` ;
    - événements : `BrowserChanged { oneof kind { BrowserProfiles profiles = 1; BrowserTabsChanged tabs = 2; BrowserTab
      tab = 3; BrowserDownloadsChanged downloads = 4; BrowserEngine engine = 5; BrowserTabGone tab_gone = 6; } }`
      (7–19 : réserve de J12a ; 20–69 : plages du §7) ; `BrowserTabsChanged { string workspace_id = 1; }` ;
      `BrowserDownloadsChanged { string profile_id = 1; BrowserDownloadItem item = 2; }` ; `BrowserTabGone { string
      tab_id = 1; string workspace_id = 2; }` ;
    - cartes d'accord (de **tout J12**) : `enum ConsentKind { CONSENT_KIND_UNSPECIFIED = 0; CONSENT_BROWSER_PROFILE =
      1; CONSENT_BROWSER_LOCAL_PORT = 2; CONSENT_BROWSER_PRIVATE_HOST = 3; CONSENT_BROWSER_DETACH = 4; }` (5–9 réserve
      de J12a ; commentaire des plages : J12c 10–19 dont `workspace_access`, J12g 20–29, J12j 30–39, J12l 40–49, J12m
      50–59 ; `DETACH` est posée par J12b, R23) ; `enum ConsentChoice { CONSENT_CHOICE_UNSPECIFIED = 0; CONSENT_ONCE = 1;
      CONSENT_ALWAYS = 2; CONSENT_DENY = 3; CONSENT_CONTINUE = 4; }` ; `ConsentCard { string id = 1; ConsentKind kind =
      2; string requester = 3; string subject = 4; repeated ConsentChoice scope_options = 5; string workspace_id = 6;
      string detail = 7; int64 created_at_ms = 8; int64 expires_at_ms = 9; uint32 requester_tone = 10; string supplied_by
      = 11; }` (`requester`, `subject`, `detail` rédigés par le démon en français, exception de J8a `describe` ; tout
      fragment venu d'un agent ou d'un tiers y est échappé, borné à 120 caractères, et `supplied_by` dit « fourni par
      <agent | app> ») ; `ConsentList { string workspace_id = 1; }` (vide = toutes) ; `ConsentCards { repeated
      ConsentCard cards = 1; }` ; `ConsentAnswer { string card_id = 1; ConsentChoice choice = 2; }` ; `ConsentRequested
      { ConsentCard card = 1; string removed_id = 2; }` (l'un ou l'autre).
    - `HumanAnswer { card_id, choice }` de J10c (`2026-12-28-j10c-activite-execution.md`) **n'est pas réutilisé** :
      il ne porte ni « Une fois / Toujours / Refuser » ni « Continuer » ; relevé au Step 0, la décision est écrite en
      tête de la section J12a.
  - `daemon.proto` : `import "nyris/v1/browser.proto";` (ordre alphabétique) ; `Request` 320–329 et 334, `Response`
    155–159 et 161, `Event` 55 `BrowserChanged browser_changed`, 56 `ConsentRequested consent_requested` (noms de la
    table) ; `Status.browser_engines = 32` (`repeated BrowserEngine`).
  - `worktree.proto` : `ProjectSettings.browser_profile_id = 43` (`string`) ; `ProjectSettingsSet.browser_profile_id =
    32` (`optional string`) ; `Error.consent_id = 26` (`string`).
  - `nyris-protocol` : `pub const CAP_BROWSER: &str = "browser.v1";` (après `CAP_UPKEEP`) ; `build.rs` compile
    `nyris/v1/browser.proto` ; `skip_debug` étendu à `.nyris.v1.BrowserInput`, `.nyris.v1.BrowserAct`,
    `.nyris.v1.BrowserData`, `.nyris.v1.BrowserDataResult`, `.nyris.v1.ComputerAct`, `.nyris.v1.HelperRequest`,
    `.nyris.v1.EmulatorAct`, `.nyris.v1.ChatHtml`, `.nyris.v1.PluginWorker`, `.nyris.v1.NetRequest` (liste du §3 ; les
    chemins de messages qui n'existent pas encore ne correspondent à rien, chaque plan créateur écrit leur `Debug`),
    plus `.nyris.v1.BrowserTab`, `.nyris.v1.BrowserTabOpen`, `.nyris.v1.BrowserTabNavigate` (URL : une requête peut
    porter un jeton), `.nyris.v1.BrowserActResult` (texte de page), `.nyris.v1.StreamChunk` et `.nyris.v1.BrowserFrame`
    (octets) ; `Debug` écrits à la main dans `lib.rs` : URL réduite à son origine, `expect_url` et `goto` idem,
    `SnapshotResult.text` remplacé par sa longueur, octets remplacés par leur taille.
  - `client.rs` : une méthode par requête, chacune `require(CAP_BROWSER)` : `browser_profile_list(&self, workspace_id:
    &str) -> Result<v1::BrowserProfiles, ClientError>`, `browser_profile_upsert(&self, req: v1::BrowserProfileUpsert)
    -> Result<v1::BrowserProfiles, _>`, `browser_profile_delete(&self, id: &str) -> Result<v1::BrowserProfiles, _>`,
    `browser_tab_list(&self, req) -> Result<v1::BrowserTabs, _>`, `browser_tab_open(&self, req) ->
    Result<v1::BrowserTab, _>`, `browser_tab_close(&self, req) -> Result<(), _>`, `browser_tab_navigate(&self, req) ->
    Result<v1::BrowserTab, _>`, `browser_download(&self, req) -> Result<v1::BrowserDownloads, _>`,
    `consent_list(&self, workspace_id: &str) -> Result<v1::ConsentCards, _>`, `consent_answer(&self, card_id: &str,
    choice: v1::ConsentChoice) -> Result<(), _>`, `browser_act(&self, req: v1::BrowserAct) ->
    Result<v1::BrowserActResult, _>`, et `pub async fn collect_stream(&self, stream_id: u64, sink: impl AsyncWrite) ->
    Result<u64, ClientError>` (recolle les `StreamChunk` d'un flux de capture, écrit dans `sink`, rend la taille ; s'abonne
    avant l'envoi de la requête, comme `TerminalAttach`).
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER` ; bras 320–329 et 334 qui rendent `unsupported` (« not yet »)
    jusqu'à leur tâche ; `mutates()` gagne `BrowserProfileUpsert`, `BrowserProfileDelete`, `BrowserTabOpen`,
    `BrowserTabClose`, `BrowserTabNavigate`, `BrowserDownload`, `ConsentAnswer`, `BrowserAct` ; `GetStatus` rend
    `browser_engines` vide.
  - `output.rs` (CLI, J8a) : `exit_for` rend 3 pour `profile_approval_required`, `port_approval_required`,
    `workspace_approval_required` ; 1 pour les neuf autres codes de J12a ; `emit` recopie `consent_id` dans l'objet
    d'erreur JSON quand il est posé.
- [ ] **Step 0 : relevé des noms et des numéros réels** (aucun code) : `git log --oneline -1 main` ; pour chaque nom
  repris (« Spec », plans amont : `PeerIdentity`, `effective_kind`, `Confirmations::take`, `confirm::human_gesture`,
  `diagnostics.rs`, `agent_sessions` et sa fin de session (J6b), `agents/token.rs::scrub_nyris_env`,
  `files::guard::{root_of,resolve,write_allowed,launchable}`, `FileRef`, `FileWritten`, `wrap_untrusted_as`, `Failure`,
  `exit_for`, `need_cap`, `consent::{human,confirm,confirm_destructive,YesArg}`, `WorkspaceArg`, `ClientKind::Mobile`,
  `HumanAnswer`), `grep -rn` dans `crates/` et `proto/` → nom et chemin réels ; un nom changé est corrigé **dans ce
  plan** (et signalé) ; un manque arrête la tâche. Numéros (§3) : pour chaque numéro du bloc de J12 (`Request`
  320–359, `Response` 155–169, `Event` 55–60, `AppCommand` 35–37, `ProjectSettings` 43–52, `ProjectSettingsSet`
  32–41, `Status` 32–41, `Error` 26–35), `grep -nE "= <n>;" proto/nyris/v1/*.proto` dans le message concerné →
  **aucun pris** ; au premier recoupement, la tâche s'arrête et le signale (règle de la table). Migration : `ls
  crates/nyris-daemon/migrations/` → `0017` libre. Bras des requêtes de J12a posés dans `link/scope.rs`
  (J11a2), règle de la section « portées » ci-dessus.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `browser_messages_roundtrip` (`BrowserTab` complet avec `agent`, `ConsentCard` à trois choix,
    `BrowserProfileUpsert` à variante `settings`, `BrowserAct { screenshot, stream_id: 7 }`, `StreamChunk` de 256 Kio →
    identiques après encodage et décodage) ; `debug_never_prints_values` (`format!("{:?}")` de `BrowserTabOpen { url:
    "https://a.test/p?token=factice-secret" }`, de `BrowserTabNavigate { goto: … }`, de `BrowserAct { expect_url: … }`
    et de `BrowserActResult { snapshot { text: "factice-texte" } }` ne contient ni `factice-secret` ni
    `factice-texte`) ; `j12a_numbers` (descripteurs : `Request` 320 = `browser_profile_list`, 329 = `consent_answer`,
    334 = `browser_act` ; `Response` 159 = `consent_cards`, 161 = `browser_act_result` ; `Event` 56 =
    `consent_requested` ; `Status` 32, `ProjectSettings` 43, `ProjectSettingsSet` 32, `Error` 26 aux noms de la table ;
    `ConsentKind` 1–4 ; `BrowserChanged.kind` 1–6 ; `BrowserAct.verb` 1–2 et champs 150–154 ;
    `BrowserActResult.result` 1–2 et champs 40–42).
  - `client.rs` : `browser_methods_need_cap` (faux démon sans `browser.v1` → `unsupported`, aucune trame envoyée) ;
    `collect_stream_reassembles` (trois `StreamChunk` hors d'ordre d'un même `item` → octets dans l'ordre, taille).
  - `server.rs` : `hello_ack_announces_browser` ; `browser_writes_go_through_gate` (`mutates` vrai pour
    `BrowserTabNavigate`, `ConsentAnswer`, `BrowserAct` ; faux pour `BrowserTabList` et `ConsentList`).
  - `output.rs` : `j12a_exit_codes` (`profile_approval_required`, `port_approval_required`,
    `workspace_approval_required` → 3 ; `profile_denied`, `browser_url_refused`, `browser_too_large` → 1) ;
    `consent_id_in_json_error` (`Failure` avec `consent_id = "c1"` →
    `{"error":{"code":"profile_approval_required","message":"…","consent_id":"c1"}}`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 browser_ j12a_ debug_never collect_stream hello_ack_announces_browser consent_id_in_json` → FAIL.
- [ ] **Step 3 : implémenter** le proto, la constante, `build.rs` et les `Debug` à la main, les méthodes du client,
  les bras « not yet », `mutates`, `exit_for`, `emit`.
- [ ] **Step 4 :** même commande → PASS ; `scope_rule_exhaustive` (J11a2) vert ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « protocole : browser.proto (J12a), capacité browser.v1, cartes d'accord, numéros de J12 ».

### Task 2 : migration `0017_browser.sql`, toutes les tables et colonnes de J12 (seule)

**Files :** Create `crates/nyris-daemon/migrations/0017_browser.sql`, `crates/nyris-daemon/src/db/browser.rs` (aides `_extra`) ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(17, include_str!("../migrations/0017_browser.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `workspaces(id)` (`0006_projects.sql`), `agent_sessions(id)` (`0011_agents.sql`, J6a ; **pas** de clé
  étrangère vers elle : une session de chat de J7 ou une ligne effacée ne doit pas effacer un accord en cascade, la
  fin de session le retire), `PRAGMA foreign_keys = ON` (`db.rs`), migrations 0011 (J6a) à 0016 relevées au Step 0 de
  la tâche 1.
- Produces (spec §5.26, colonnes **dans l'ordre et aux noms du §5.26** ; `*_ms` : `INTEGER` millisecondes Unix ; `id` :
  `TEXT` UUID v7, sauf mention ; booléens `INTEGER CHECK (x IN (0,1))` ; aucune URL complète hors `browser_tabs.url`,
  `browser_tabs.history_json`, `browser_history.url` et `browser_annotations.url`, que l'humain voit ; tables
  référencées d'abord ; **aucun cookie, mot de passe, corps de réponse ni texte saisi**) :
  - `browser_profiles (id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80), agent_access
    TEXT NOT NULL CHECK (agent_access IN ('allow','ask','deny')), user_agent TEXT NOT NULL DEFAULT '', vault_id TEXT,
    created_by TEXT NOT NULL CHECK (created_by IN ('human','agent')), remote_route TEXT, created_at_ms INTEGER NOT
    NULL)` ; ligne insérée : `('agents', 'Agents', 'allow', '', NULL, 'agent', NULL, 0)` ;
  - `browser_profile_grants (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE,
    agent_session_id TEXT NOT NULL, granted_at_ms INTEGER NOT NULL, PRIMARY KEY (profile_id, agent_session_id))` ;
  - `browser_workspace_grants (workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    agent_session_id TEXT NOT NULL, granted_at_ms INTEGER NOT NULL, PRIMARY KEY (workspace_id, agent_session_id))`
    (écrite par J12c, lue par J12a) ;
  - `browser_tabs (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, url TEXT NOT NULL, title TEXT NOT NULL
    DEFAULT '', history_json TEXT NOT NULL DEFAULT '{"entries":[],"index":0}' CHECK (length(history_json) <= 262144),
    last_visible_ms INTEGER, created_by TEXT NOT NULL DEFAULT 'human', agent_acted_ms INTEGER)` ; `CREATE INDEX
    browser_tabs_ws ON browser_tabs(workspace_id)` ;
  - `browser_history (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL)` ; `CREATE INDEX
    browser_history_profile ON browser_history(profile_id, visited_at_ms)` (100 000 lignes par profil, élaguées par le
    code) ;
  - `CREATE VIRTUAL TABLE browser_history_fts USING fts5(title, url, content='browser_history',
    content_rowid='id')` et ses trois déclencheurs `browser_history_ai`, `browser_history_ad`, `browser_history_au`
    (forme « external content » de FTS5) ;
  - `browser_site_grants (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, permission TEXT NOT NULL CHECK (permission IN ('camera','microphone','geolocation','notifications',
    'clipboard_read','local_network','usb','serial','hid','bluetooth','midi','display_capture')), granted_at_ms INTEGER
    NOT NULL, PRIMARY KEY (profile_id, origin, permission))` ;
  - `browser_site_zoom (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, zoom REAL NOT NULL CHECK (zoom BETWEEN 0.25 AND 5.0), PRIMARY KEY (profile_id, origin))` ;
  - `browser_port_grants (workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), granted_at_ms INTEGER NOT NULL, PRIMARY KEY (workspace_id,
    host, port))` (accords « Toujours » ; « Une fois » reste en mémoire pour la session) ;
  - `browser_downloads (id TEXT PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, file TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL CHECK (state
    IN ('progress','done','cancelled','failed')), created_at_ms INTEGER NOT NULL)` ;
  - `browser_annotations (id TEXT PRIMARY KEY, tab_id TEXT NOT NULL REFERENCES browser_tabs(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL, url TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '' CHECK (length(note) <=
    65536), intent TEXT NOT NULL DEFAULT '', element_json TEXT CHECK (element_json IS NULL OR length(element_json) <=
    65536), image_paths_json TEXT NOT NULL DEFAULT '[]', created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT
    NULL)` (J12d) ;
  - `browser_recordings (id TEXT PRIMARY KEY, tab_id TEXT, workspace_id TEXT NOT NULL, dir TEXT NOT NULL, frames
    INTEGER NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0, started_at_ms INTEGER NOT NULL, stopped_at_ms
    INTEGER)` (J12d) ;
  - `browser_agent_log (id INTEGER PRIMARY KEY, workspace_id TEXT NOT NULL, tab_id TEXT, agent_session_id TEXT NOT
    NULL, verb TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', ok INTEGER NOT NULL CHECK (ok IN (0,1)), at_ms INTEGER
    NOT NULL)` ; `CREATE INDEX browser_agent_log_ws ON browser_agent_log(workspace_id, id)` (1 000 par espace ; jamais
    une valeur saisie ; J12a écrit ses verbes `tab_open`, `tab_close`, `goto`, `back`, `forward`, `reload`,
    `snapshot`, `screenshot`, `download_save`) ;
  - `browser_imports (id TEXT PRIMARY KEY, source TEXT NOT NULL, target_profile_id TEXT NOT NULL REFERENCES
    browser_profiles(id) ON DELETE CASCADE, counts_json TEXT NOT NULL DEFAULT '{}', created_at_ms INTEGER NOT NULL)`
    (J12e) ;
  - `consent_cards (id TEXT PRIMARY KEY, kind INTEGER NOT NULL CHECK (kind > 0), requester TEXT NOT NULL, subject TEXT
    NOT NULL, scope TEXT NOT NULL DEFAULT '', state TEXT NOT NULL CHECK (state IN
    ('pending','answered','expired','withdrawn')), answer TEXT CHECK (answer IS NULL OR answer IN
    ('once','always','deny','continue')), created_at_ms INTEGER NOT NULL, answered_at_ms INTEGER)` ; `CREATE INDEX
    consent_cards_state ON consent_cards(state, created_at_ms)` (`kind` : valeur de `ConsentKind` ; `scope` : choix
    offerts, séparés par des virgules) ;
  - `computer_grants (app_key TEXT NOT NULL, platform TEXT NOT NULL CHECK (platform IN ('macos','windows','linux')),
    scope TEXT NOT NULL CHECK (scope IN ('once','always')), agent_session_id TEXT, foreground INTEGER NOT NULL DEFAULT 0
    CHECK (foreground IN (0,1)), granted_at_ms INTEGER NOT NULL, PRIMARY KEY (app_key, platform))` (J12j) ;
  - `computer_audit (id INTEGER PRIMARY KEY, agent_session_id TEXT NOT NULL, app_key TEXT NOT NULL, window_title_hash
    TEXT, verb TEXT NOT NULL, element_index INTEGER, ok INTEGER NOT NULL CHECK (ok IN (0,1)), delivery TEXT NOT NULL
    CHECK (delivery IN ('background','foreground','none')), at_ms INTEGER NOT NULL)` (J12j ; 5 000 lignes ; jamais le
    texte) ;
  - `emulator_groups (name TEXT PRIMARY KEY, platform TEXT NOT NULL CHECK (platform IN ('ios','android')),
    device_type TEXT NOT NULL, count INTEGER NOT NULL CHECK (count BETWEEN 1 AND 16))` (J12l) ;
  - `emulator_leases (device_key TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE
    CASCADE, group_name TEXT REFERENCES emulator_groups(name) ON DELETE SET NULL, leased_at_ms INTEGER NOT NULL,
    last_session_ms INTEGER)` (J12l) ;
  - `emulator_device_grants (device_key TEXT NOT NULL, serial_hash TEXT NOT NULL, scope TEXT NOT NULL CHECK (scope IN
    ('once','always')), agent_session_id TEXT, granted_at_ms INTEGER NOT NULL, PRIMARY KEY (device_key,
    serial_hash))` (J12l, R49) ;
  - `plugin_worker_state (plugin_key TEXT PRIMARY KEY, state TEXT NOT NULL CHECK (state IN
    ('stopped','running','crashed','disabled')), crashes_json TEXT NOT NULL DEFAULT '[]', last_start_ms INTEGER)`
    (J12h) ;
  - `plugin_settings (plugin_key TEXT NOT NULL, key TEXT NOT NULL, value_json TEXT NOT NULL CHECK (length(value_json)
    <= 65536), PRIMARY KEY (plugin_key, key))` (J12h) ;
  - `net_log (id INTEGER PRIMARY KEY, host TEXT NOT NULL, usage TEXT NOT NULL, status INTEGER, bytes INTEGER NOT NULL
    DEFAULT 0, at_ms INTEGER NOT NULL)` ; `CREATE INDEX net_log_at ON net_log(at_ms)` (J12i ; 2 000 lignes ; jamais
    l'URL complète) ;
  - **tables annexes** (§5.26), une par table ordinaire ci-dessus, vingt-deux en tout : `<table>_extra (id TEXT PRIMARY
    KEY, json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(json) AND length(json) <= 65536))` ; `id` est la clé de la
    ligne (son `id`, ou les colonnes de sa clé primaire jointes par `\u{1f}`) ; aucune clé étrangère (une ligne annexe
    orpheline est effacée par le code de la table, au même `DELETE`). J12a s'en sert pour `browser_downloads_extra` et
    `consent_cards_extra` (écart 4). `pub(crate) fn Db::extra_get(&self, table: &'static str, id: &str) ->
    rusqlite::Result<serde_json::Map<String, Value>>`, `extra_put(…)`, `extra_delete(…)` (`table` dans une liste fermée
    des vingt-deux noms, jamais une chaîne venue d'un client) — dans `db/browser.rs`, créé ici.
  - Réglages lus dans `daemon_settings` (`Db::setting_get`, `db/scm.rs` ; absents = défaut) : `browser.chromium_path`
    (vide), `browser.open_links` (`local-in-nyris`), `browser.search_engine` (`duckduckgo`),
    `browser.memory_saver_hours` (4).
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `fts5_available` (`CREATE VIRTUAL TABLE t USING fts5(x)` passe sur
  la base de `rusqlite` livrée) ; `migration_j12_tables` (`PRAGMA table_info` de chacune des vingt-deux tables
  ordinaires → colonnes, types et `notnull` exactement ceux ci-dessus, dans l'ordre ; vingt-deux tables `_extra` ;
  `browser_history_fts` présente ; `PRAGMA index_list` → les cinq index) ; `history_fts_follows` (insertion puis
  suppression dans `browser_history` → `browser_history_fts MATCH 'factice'` suit) ; `migration_from_16_upgrades`
  (base à la version 16 avec un espace → 17, ligne intacte, profil `agents` présent, `allow`) ; `j12_checks`
  (`agent_access = 'open'`, `created_by = 'nyris'`, `permission = 'x'`, `delivery = 'x'`, `port = 0`, `zoom = 9`,
  `consent_cards.kind = 0`, `answer = 'x'`, `_extra.json = 'pas du json'` → refusés) ; `tab_cascade` (espace supprimé
  → onglets, annotations, accords de port et d'espace, baux supprimés ; profil supprimé → onglets, historique, accords
  de profil, téléchargements supprimés) ; `no_secret_columns` (aucune colonne nommée `password`, `cookie`, `value`,
  `token`, `secret`) ; `extra_table_names_closed` (`extra_get("browser_tabs; DROP", …)` → erreur, rien exécuté).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3 fts5_ migration_j12
  history_fts migration_from_16 j12_checks tab_cascade no_secret_columns extra_table` → FAIL.
- [ ] **Step 3 : implémenter** la migration, son enregistrement et les aides `_extra`.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « démon : migration 0017_browser, toutes les tables de J12 ».

### Task 3 : `daemon::spawn::isolated` sous Unix (règle `provider-exec`) et faux Chrome (seule)

**Files :** Create `crates/nyris-daemon/src/spawn.rs`, `crates/nyris-daemon/tests/support/fake_cdp.rs` ; Modify
`crates/nyris-daemon/src/{lib.rs,projects/git.rs}` (module `job` déplacé dans `spawn.rs`, `git.rs` l'importe),
`crates/nyris-daemon/Cargo.toml` (`[[bin]] name = "nyris-fake-chrome", path = "tests/support/fake_cdp.rs", test =
false, doc = false, bench = false` ; `[features] live-engines = []`) ; Test : `#[cfg(test)]` de `spawn.rs`.

**Interfaces :**
- Consumes : la liste des variables retirées par `agents/token.rs::scrub_nyris_env` (J6a), job `KILL_ON_JOB_CLOSE` de
  `projects/git.rs` (`job::contain`, `job::limit`), `private::{dir, open}` (J0).
- Produces (`spawn.rs`, en-tête : règle de `native/provider-exec/provider-exec.c` et de
  `native/windows-security/src/isolated-spawn.cc` d'Orca, citée ; **API commune aux trois OS**, le corps Windows vient
  en tâche 4) :
  - `pub(crate) enum Inherit { #[cfg(unix)] Fd { child: RawFd, parent: OwnedFd }, #[cfg(windows)] Handle(OwnedHandle)
    }` ;
  - `pub(crate) enum StdioMode { Null, Pipe, Log { path: PathBuf, max: u64 } }` (`Log` : fichier 0600 tournant à
    `max`) ;
  - `pub(crate) enum EnvPurpose { Headless, DetachedWindow, Tool }` ;
  - `pub(crate) struct IsolatedSpec<'a> { pub program: &'a Path, pub args: &'a [OsString], pub cwd: &'a Path, pub env:
    Vec<(OsString, OsString)>, pub keep: Vec<Inherit>, pub stdin: StdioMode, pub stdout: StdioMode, pub stderr:
    StdioMode, pub nice: bool, pub new_session: bool }` (`env` est l'environnement **entier** : `env_clear` d'abord ;
    une clé `NYRIS_*` → `invalid_argument`, rien lancé) ;
  - `pub(crate) struct IsolatedChild { pub pid: u32, pub stdin: Option<tokio::process::ChildStdin>, pub stdout:
    Option<tokio::process::ChildStdout>, pub stderr: Option<tokio::process::ChildStderr>, … }` ; `impl IsolatedChild {
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus>; pub(crate) fn kill(&mut self) -> io::Result<()>;
    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>; }` ; `Drop` tue le processus (et son groupe
    sous Unix) ;
  - `pub(crate) fn isolated(spec: IsolatedSpec) -> io::Result<IsolatedChild>` — **seule voie** de lancement de Chrome
    (J12a), de l'aide `nyris-computer` hors macOS (J12j, J12k), des workers de plugin (J12h), de `idb`, `adb`,
    `emulator`, `scrcpy` (J12l), de `ffmpeg` (J12d), de `ssh -D` (J12m), et de l'appel `curl` de J10 s'il y est rangé.
    Unix : `std::process::Command`, `env_clear`, puis `pre_exec` (aucune allocation dans le fils ; listes calculées
    avant) : `setsid()` si `new_session`, `dup2` de chaque `Fd` vers son numéro `child` (Chrome : **3 en lecture, 4 en
    écriture**), fermeture de tout descripteur ≥ 3 qui n'est pas un `child` gardé (`close_range` sous Linux ≥ 5.9, sinon
    boucle jusqu'à la limite souple `RLIMIT_NOFILE` bornée à 65 536), `prctl(PR_SET_PDEATHSIG, SIGKILL)` sous Linux,
    `nice(10)` si `nice` ;
  - `pub(crate) fn env_whitelist(os: Os, purpose: EnvPurpose, parent: &dyn Fn(&str) -> Option<OsString>) ->
    Vec<(OsString, OsString)>` (pur ; **liste blanche par OS** du §5.2 : macOS `PATH`, `HOME`, `LANG`, `TMPDIR` ;
    Linux les mêmes plus `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, et `DISPLAY`, `WAYLAND_DISPLAY` pour
    `DetachedWindow` seulement ; Windows `PATH`, `SystemRoot`, `SystemDrive`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`,
    `TEMP`, `TMP`, `ComSpec` ; aucune clé `NYRIS_*`, quelle que soit la liste) ; `Os` est celui de
    `browser::discover` (tâche 6), défini ici ;
  - `pub(crate) mod job` (déplacé de `projects/git.rs`, inchangé).
- Faux Chrome (`tests/support/fake_cdp.rs`, binaire `nyris-fake-chrome`, en-tête « faux Chrome de test, jamais livré »)
  : lit ses arguments ; ouvre le tube (fd 3 en lecture, fd 4 en écriture ; poignées Windows en tâche 4) ; écrit dans
  `<user-data-dir>/fake-chrome.log` une ligne JSON `{"argv": […], "env": {…}, "fds": […]}` (`fds` : descripteurs ouverts
  lus par `/dev/fd` sous macOS et `/proc/self/fd` sous Linux), puis une ligne par message reçu `{"method": …, "params":
  …, "sessionId": …}` ; répond selon `<user-data-dir>/fake-chrome.json` (`FakeScript`) : `{"product":
  "HeadlessChrome/142.0.0.0", "user_agent": "Mozilla/5.0 … HeadlessChrome/142.0.0.0 …", "oversize": {"method":
  "Page.captureScreenshot", "bytes": 105000000}, "broken_after": n, "exit_after": n, "events": [{"after_method": "…",
  "event": {…}}], "layout_height": n, "ax_nodes": [...], "downloads": [{"name": "…", "bytes": n}], "screenshot_png":
  "<base64>"}` ; défaut : `{}` pour toute méthode, `Target.createTarget` → `{"targetId": "T<n>"}`,
  `Target.attachToTarget` et `Target.attachToBrowserTarget` → `{"sessionId": "S<n>"}`, `Browser.getVersion` →
  `product`. Sort à la fin du tube (EOF). `pub fn serve(read, write, script)` sert aussi un tube en mémoire, pour les
  tests unitaires de `cdp.rs` (`#[path = "../../tests/support/fake_cdp.rs"] mod fake_cdp;`).
- [ ] **Step 1 : tests rouges** (`spawn.rs`, Unix) :
  - `isolated_closes_other_fds` (un descripteur ouvert sans `FD_CLOEXEC` dans le test, deux `Fd` gardés en 3 et 4 ;
    l'enfant `sh -c 'ls /dev/fd'` (macOS) ou `ls /proc/self/fd` (Linux) liste {0, 1, 2, 3, 4} et le descripteur de
    lecture de `ls` seul) ;
  - `isolated_env_whitelist` (parent avec `NYRIS_TOKEN=factice-jeton`, `NYRIS_AGENT_TOKEN=factice-a`, `CLAUDECODE=1`,
    `SSH_AUTH_SOCK=/x`, `DISPLAY=:0`, `HOME`, `PATH`, `LANG` → `env_whitelist(Linux, Headless)` = exactement `PATH`,
    `HOME`, `LANG` ; `DetachedWindow` garde `DISPLAY` ; macOS sans `XDG_RUNTIME_DIR` ; Windows : les neuf clés ; `env`
    contenant `NYRIS_X` → `invalid_argument`, aucun processus) ;
  - `isolated_new_session` (`getsid(pid) == pid`) ; `isolated_niced` (`getpriority(PRIO_PROCESS, pid) == 10`) ;
  - `isolated_drop_kills` (enfant `sleep 600` ; `drop` → mort constatée par `until` en moins de 2 s) ;
  - `isolated_stdio_modes` (`Pipe` lit `echo`, `Null` ne bloque pas, `Log` tourne à `max`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 isolated_` → FAIL.
- [ ] **Step 3 : implémenter** `spawn.rs` (Unix ; sous Windows `isolated` rend `unsupported` jusqu'à la tâche 4),
  déplacer `job`, écrire le faux Chrome.
- [ ] **Step 4 :** → PASS ; `cargo test -p nyris-daemon projects::git` inchangé et vert ; portes ; porte Windows du
  démon.
- [ ] **Step 5 : commit** « démon : spawn::isolated sous Unix (règle provider-exec), faux Chrome de test ».

### Task 4 : lanceur Windows — `CreateProcessW` et `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` (voie W)

R58 : le lanceur Windows a sa tâche. `std::process::Command` ne sait pas restreindre la liste des poignées héritées.

**Files :** Modify `crates/nyris-daemon/src/spawn.rs` (blocs `#[cfg(windows)]` seuls), `crates/nyris-daemon/tests/
support/fake_cdp.rs` (ouverture des poignées de `--remote-debugging-io-pipes`), `crates/nyris-daemon/Cargo.toml`
(`windows-sys` : `Win32_System_Pipes`, `Win32_Storage_FileSystem`) ; Test : `#[cfg(all(test, windows))]` de `spawn.rs`.

**Interfaces :**
- Consumes : API de la tâche 3 (`IsolatedSpec`, `Inherit::Handle`, `StdioMode`, `IsolatedChild`), `job::contain`.
- Produces :
  - corps Windows d'`isolated` : poignées à hériter rendues héritables (`SetHandleInformation(HANDLE_FLAG_INHERIT)`)
    juste avant et rendues non héritables juste après ; `InitializeProcThreadAttributeList` +
    `UpdateProcThreadAttribute(PROC_THREAD_ATTRIBUTE_HANDLE_LIST)` = les `Handle` gardés et les trois poignées
    standard (tubes par `CreatePipe`, bouts du fils seuls) ; `CreateProcessW` avec `STARTUPINFOEXW`,
    `bInheritHandles = TRUE`, `EXTENDED_STARTUPINFO_PRESENT | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW |
    CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED`, bloc d'environnement construit depuis `env` seul, ligne de commande
    citée selon les règles de `CommandLineToArgvW` ; processus mis dans un job `KILL_ON_JOB_CLOSE` à lui, puis
    `ResumeThread` (aucune fenêtre où l'enfant tourne hors du job) ; `IsolatedChild` garde poignées de processus et de
    job ; stdio en `tokio::process::ChildStd*` par `from_raw_handle` sur les tubes ;
  - `pub(crate) fn command_line(program: &Path, args: &[OsString]) -> Vec<u16>` (pur) ;
  - `pub(crate) fn pipe_pair() -> io::Result<(OwnedHandle /* lu par Chrome */, OwnedHandle /* écrit par Chrome */,
    OwnedHandle, OwnedHandle /* bouts du démon */)>` (tubes anonymes, bouts du démon non héritables) — utilisé par
    `engines.rs` (tâche 6) pour `--remote-debugging-io-pipes=<in>,<out>` (valeurs numériques des poignées héritées).
- [ ] **Step 1 : tests rouges** (Windows, CI) : `command_line_quoting` (espaces, guillemets, barres obliques inverses
  en fin d'argument → relu identique par `CommandLineToArgvW`) ; `isolated_handle_list_only` (deux lancements
  simultanés du faux Chrome avec chacun ses deux poignées : chacun journalise, par `GetProcessHandleCount` et un essai
  d'`DuplicateHandle` sur les valeurs de l'autre, n'avoir que ses deux poignées héritées) ; `isolated_in_job` (fermer
  la poignée du job tue l'enfant) ; `isolated_env_block` (l'enfant ne voit que les clés de `env`) ;
  `isolated_drop_kills_windows`.
- [ ] **Step 2 :** CI Windows : `cargo test -j 3 -p nyris-daemon -- --test-threads=3 command_line_ isolated_` → FAIL ;
  en local, la porte Windows (clippy) échoue d'abord sur les fonctions absentes.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS en CI Windows ; porte Windows du démon ; portes.
- [ ] **Step 5 : commit** « démon : lanceur Windows à liste de poignées héritées ».
### Task 5 : client CDP sur tube — tramage NUL, sessions aplaties, délais, 100 Mio (voie M)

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
    (`Target.setAutoAttach { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }`) ; `pub(crate) async fn
    browser_session(&self) -> Result<String, CdpError>` (`Target.attachToBrowserTarget`, session de la **cible
    navigateur**, où la tâche 9 pose `Fetch.enable` pour toutes les cibles) ; `pub(crate) enum
    CdpError { Timeout, TooLarge, Protocol(String), Remote { code: i64, message: String }, Closed }` ;
    `pub(crate) fn CdpError::to_error(&self) -> v1::Error` (`Timeout` → `browser_protocol` « CDP call timed out » ;
    `TooLarge` → `browser_too_large` ; `Protocol` → `browser_protocol` ; `Remote` → `browser_protocol` avec le message de
    Chrome sans paramètres ; `Closed` → `browser_crashed`). Règles : `Oversize { id: Some(n) }` → la commande `n` échoue
    en `TooLarge`, le moteur vit ; `Oversize { id: None }` → journalisé (taille seule), ignoré ; JSON illisible →
    `Protocol`, toutes les commandes en cours échouent, `CdpClosed` se résout (le registre traite le moteur comme mort,
    tâche 6) ; réponse sans demande → ignorée ; événement d'une session inconnue → ignoré. Journal : méthode, session,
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

### Task 6 : découverte, lancement, registre des moteurs, réglages (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{discover.rs,launch.rs,engines.rs}`,
`crates/nyris-daemon/tests/browser.rs`, `crates/nyris-daemon/tests/browser_live.rs` (`#![cfg(feature =
"live-engines")]`) ; Modify `crates/nyris-daemon/src/{browser/mod.rs,server.rs}` (bras 320 et variante `settings` de
321 ; `GetStatus` remplit `browser_engines`) ; Test : `#[cfg(test)]` de `discover.rs`, `launch.rs`, `engines.rs`,
`tests/browser.rs`, `tests/browser_live.rs`.

**Interfaces :**
- Consumes : `spawn::{isolated, IsolatedSpec, Inherit, StdioMode, env_whitelist, EnvPurpose, Os}` (tâche 3), `spawn::pipe_pair`
  (tâche 4 ; cette tâche fusionne après elle, sa branche Windows en dépend), `Cdp` (tâche 5),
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
      `chromium-browser`, `microsoft-edge-stable`, `brave-browser` dans `PATH`, puis `/usr/bin`, puis **en dernier**
      `/snap/bin`, `/var/lib/flatpak/exports/bin`, `~/.local/share/flatpak/exports/bin` ; canal stable d'abord ;
    - `pub(crate) fn sandboxed(path: &Path) -> bool` (pur : chemin sous `/snap/`, un `/snap/bin/…`, un lien qui mène dans
      `/snap/` ou un lanceur Flatpak exporté → vrai) ;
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
      candidat existant **hors bac à sable** ; seul un Chromium snap ou Flatpak trouvé → `browser_missing` avec la raison
      « Chromium en bac à sable (snap/flatpak) : installez le paquet natif » (le descripteur du tube n'y passe pas, le
      dossier caché de `$HOME` y est interdit) ; aucun → `browser_missing` (« no Chromium browser found », la CLI dit
      « Installez Chrome ou Chromium — voir Mise en place »).
  - `launch.rs` (pur) : `pub(crate) enum PipeArgs { Fds, Handles { read: usize, write: usize } }` ; `pub(crate) fn
    args(os: Os, profile_dir: &Path, pipe: &PipeArgs, headless: bool) -> Vec<OsString>` : `--user-data-dir=<profil>`,
    `--remote-debugging-pipe` ou `--remote-debugging-io-pipes=<read>,<write>`, `--headless` (si `headless`),
    `--no-first-run`, `--no-default-browser-check`, `--disable-sync`, `--metrics-recording-only`,
    `--password-store=basic` (Linux), `--use-mock-keychain` (macOS), `--use-fake-device-for-media-stream` (si
    `headless` seulement : caméra et micro ne s'accordent que dans la fenêtre détachée), `about:blank`, dans cet ordre ; `pub(crate) const FORBIDDEN: [&str; 9] = ["--remote-debugging-port",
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
      `write_preferences` **avant chaque lancement** ; tube (Unix : deux `pipe()`, `Inherit::Fd` 3 (lu par Chrome) et 4
      (écrit par Chrome) ; Windows : `spawn::pipe_pair`, `Inherit::Handle`) ; `isolated` avec `env_whitelist(os,
      Headless, …)`, `new_session`, `nice`, `stdout: Null`, `stderr: Log` 1 Mio ;
      `Browser.getVersion` → `major_of` ; `major < MIN_CHROMIUM` → moteur arrêté, `browser_too_old` (« Chrome <n> est
      trop ancien : 142 ou plus récent ») ; `Target.setDiscoverTargets`, `auto_attach`) ; `pub(crate) fn
      last_tab_closed(&self, profile_id: &str)` (arrêt dans `IDLE_STOP`, annulé par un `get`) ; `pub(crate) async fn
      stop(&self, profile_id: &str)` (`Browser.close`, puis `kill` après 5 s) ; mort d'un moteur (`CdpClosed` ou fin du
      processus) → `BrowserChanged.engine { state: CRASHED }`, onglets `CRASHED` (registre des onglets, tâche 8) ; trois
      morts dans `DEATHS_WINDOW` → `browser_crashed` pour tout `get` de ce profil jusqu'à un geste humain sur ce profil
      (`Engines::reset(profile_id)`, appelé par les bras de la tâche 8 pour un `Actor::Human`) ; `pub(crate) fn
      snapshot(&self) -> Vec<v1::BrowserEngine>` (pour `Status.browser_engines` ; `footprint_bytes` rempli par la
      tâche 13) ; `pub(crate) fn probe(&self) -> v1::BrowserEngineProbe` (dernier moteur lancé, sinon `locate`) ;
      `pub(crate) async fn relaunch(&self, profile_id: &str, headless: bool) -> Result<Arc<Engine>, v1::Error>` (fenêtre
      détachée de J12b : même profil, nouveau tube ; un seul moteur par dossier de profil) ;
    - réglages : `pub(crate) fn settings(state) -> v1::BrowserSettings` ; `pub(crate) fn apply_settings(state, conn,
      method, patch: &v1::BrowserSettingsPatch) -> Result<(), v1::Error>` (`chromium_path` présent → `human_gesture`
      exigé, sinon `confirmation_required` : « un script enveloppe ajouterait un port » ; `open_links` ∈
      `local-in-nyris|nyris|system` ; `search_engine` ∈ `duckduckgo|google|bing|brave|kagi` ou modèle `https://…` qui
      contient `{query}` ; `memory_saver_hours` ≤ 168, 0 = coupé ; sinon `invalid_argument`) ; écrits par
      `Db::setting_put`.
  - Au lancement de chaque moteur, appel des crochets d'engin que les tâches suivantes posent (`Engines::on_start(f)`,
    une liste fermée de fonctions du code) : permissions refusées une fois par moteur et `Fetch.enable` sur la cible
    navigateur (tâche 9), comportement des téléchargements (tâche 10).
  - Bras 320 `browser_profile_list` (tâche 7 remplit les profils ; ici `settings` et `agents` seul) ; variante
    `settings` du bras 321.
- [ ] **Step 1 : tests rouges** :
  - `discover.rs` : `candidates_per_os` (trois OS, liste exacte, stable d'abord) ; `default_dirs_cover_browsers`
    (Chrome, Edge, Brave, Chromium, Vivaldi sur les trois OS) ; `default_dir_refused_inside_and_symlink` (`HOME`
    temporaire avec le dossier par défaut de Chrome créé : égal, `…/Default/x`, lien symbolique qui y mène, casse
    différente (macOS) → `browser_profile_refused` ; `<NYRIS_HOME>/browser/profiles/a` → `Ok`) ;
    `version_gate_141_142` (`major_of("HeadlessChrome/141.0.1.2")` = 141 refusé par la garde, 142 accepté) ;
    `locate_order` (réglage d'abord ; réglage non exécutable → `browser_missing` ; aucun candidat → `browser_missing`) ;
    `sandboxed_chromium_refused` (Linux : seul `/snap/bin/chromium` présent → `browser_missing` avec la raison
    « Chromium en bac à sable (snap/flatpak) : installez le paquet natif » ; `/usr/bin/chromium` présent aussi → lui).
  - `launch.rs` : `args_present_and_absent` (trois OS : présents `--headless`, `--use-fake-device-for-media-stream` (absent si `headless`
    est faux),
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
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 candidates_ default_dir version_gate locate_ sandboxed_ args_
  preferences_rewritten user_agent_ settings_ browser_children browser_default too_old one_engine idle_stop crash_marks
  three_deaths no_orphan status_lists` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : découverte de Chromium 142, lancement sur tube, registre des moteurs ».

### Task 7 : acteur (session d'agent, espace), profils, magasin des cartes d'accord, profil par défaut du projet (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{profiles.rs,actor.rs}`, `crates/nyris-daemon/src/consent_cards.rs`
; Modify `crates/nyris-daemon/src/{browser/mod.rs,server.rs,lib.rs,db/browser.rs,projects/config.rs}` ; Test :
`#[cfg(test)]` de `profiles.rs`, `actor.rs`, `consent_cards.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `ConnHandle.peer: Arc<PeerIdentity>` et le genre effectif (J8a T3, T4), `Terminals` (espace d'un terminal
  hébergé, J3), `agent_sessions` (J6a, lignes de J6b : session ouverte d'un terminal, `ended_at` NULL) et la transition
  de fin de session de J6b (nom relevé en tâche 1), `confirm::human_gesture` (J10a T7), `Engines` (tâche 6),
  `LocalHooks` et `hook_settings_json` (`projects/config.rs`, modèle `forge.remote`), `Db::extra_*` (tâche 2).
- Produces :
  - `actor.rs` (la parole du client ne compte pas : tout vient de l'ascendance du pair, règle 0 de J8a) :
    - `pub(crate) enum Actor { Human, Agent { agent_session_id: String, label: String, tone: u32, workspace_id: String
      }, Process { terminal_id: String, workspace_id: String }, External }` ;
    - `pub(crate) fn actor(state: &State, conn: &ConnHandle) -> Actor` : genre effectif `Desktop` → `Human` ; pair
      dont l'ascendance atteint un terminal hébergé (`peer.terminal_id`) : session d'agent ouverte de ce terminal dans
      `agent_sessions` → `Agent` (libellé « <agent> (<espace>) », ton de l'onglet) ; terminal sans session d'agent et pas
      d'`agent_ancestor` → `Process` ; sinon `External` (le genre humain d'une CLI hors app passe par `human_gesture`
      au cas par cas, jamais par ce type) ;
    - `pub(crate) fn workspace_of(actor: &Actor, hint: &str) -> Result<Option<String>, v1::Error>` : `Agent` et
      `Process` → l'espace du terminal ; un `hint` (champ `workspace_id` de la requête, rempli par la CLI depuis
      `NYRIS_WORKSPACE_ID` ou le dossier courant) différent → accord `browser_workspace_grants` de la session, sinon
      `workspace_approval_required` (sortie 3, sans carte en J12a : écart 9) ; `Human` et `External` → le `hint` ;
    - `pub(crate) fn may_drive(profile: &ProfileRow, actor: &Actor, granted: bool) -> Drive` (pur) ;
      `pub(crate) enum Drive { Yes, NeedsCard, Denied, NoSession }` : `Human` → `Yes` ; `allow` → `Yes` ; `ask` avec
      accord de la session → `Yes` ; `ask` sans → `NeedsCard` ; `deny` → `Denied` ; `Process` ou `External` sur `ask`
      → `NoSession` (aucune session à qui accorder : `profile_approval_required` sans carte, message « Lancez la
      commande depuis un agent de Nyris ou accordez « allow » au profil ») ;
    - `pub(crate) fn require_drive(state, actor, profile_id) -> Result<(), v1::Error>` : `NeedsCard` → carte
      `CONSENT_BROWSER_PROFILE` (choix `ONCE`, `DENY` ; sujet « Piloter le profil « <nom> » ») puis
      `profile_approval_required` avec `consent_id` ; `Denied` → `profile_denied` ; `NoSession` → ci-dessus ;
    - `pub(crate) struct Grants` (sur la base) : `grant_profile(&self, profile_id, agent_session_id)` (ligne
      `browser_profile_grants`), `has_profile(…) -> bool`, `grant_port_once(&self, agent_session_id, workspace_id, host,
      port)` (mémoire), `has_port(…) -> bool` (mémoire, puis `browser_port_grants`), `end_session(&self,
      agent_session_id)` (lignes de la session retirées : profil, espace, mémoire) — branché sur la fin de session de
      J6b ; `revoke_profile(&self, profile_id, reason: &'static str)` (R32 : J12e l'appelle au premier focus humain d'un
      champ mot de passe et au remplissage ; la prochaine carte du profil porte `detail` « Un mot de passe a été saisi
      dans ce profil »).
  - `consent_cards.rs` (cartes de **tout J12** ; les plans suivants n'y ajoutent que leurs `ConsentKind` et leurs
    rappels) :
    - `pub(crate) struct CardSpec { pub kind: v1::ConsentKind, pub requester: String, pub requester_tone: u32, pub
      subject: String, pub supplied: Vec<(String, Supplier)>, pub detail: String, pub workspace_id: Option<String>, pub
      agent_session_id: String, pub choices: Vec<v1::ConsentChoice>, pub dedup_key: String }` ; `pub(crate) enum
      Supplier { Agent, App }` ;
    - `pub(crate) const FIELD_MAX: usize = 120; pub(crate) const CARD_TTL: Duration = Duration::from_secs(600);` ;
    - `pub(crate) fn escape_field(s: &str) -> String` (pur : contrôles, bidi et caractères de format en `\u{…}`,
      retours à la ligne en espace, coupé à 120 caractères avec « … ») ; tout fragment de `supplied` passe par elle et
      la carte porte `supplied_by` « fourni par l'agent » ou « fourni par l'app » ;
    - `pub(crate) struct ConsentCards` : `pub(crate) fn open(&self, state: &State, spec: CardSpec) -> v1::ConsentCard`
      (même `kind` + `dedup_key` + `agent_session_id` encore `pending` → même carte ; sinon ligne `consent_cards`
      `pending` et ligne `consent_cards_extra` (`workspace_id`, `agent_session_id`, `detail`, `supplied_by`,
      `dedup_key`), `ConsentRequested { card }` diffusé) ; `pub(crate) fn list(&self, actor: &Actor, workspace_id:
      Option<&str>) -> Vec<v1::ConsentCard>` (un humain voit tout ; un agent ses cartes seulement) ; `pub(crate) async
      fn answer(&self, state: &State, conn: &ConnHandle, req: v1::ConsentAnswer) -> Result<(), v1::Error>` (bras 329 :
      `may_answer` faux → `confirmation_required` (« only the Nyris app answers a consent card ») ; carte inconnue ou plus
      `pending` → `not_found` ; choix hors de `scope_options` → `invalid_argument` ; sinon ligne `answered` (`answer`,
      `answered_at_ms`), rappel du `kind`, `ConsentRequested { removed_id }`) ; `pub(crate) fn on_answer(&self, kind:
      v1::ConsentKind, f: Box<dyn Fn(&State, &CardSpec, v1::ConsentChoice) + Send + Sync>)` (J12a : `BROWSER_PROFILE` →
      `Grants::grant_profile` sur `ONCE` ; `BROWSER_LOCAL_PORT` et `BROWSER_PRIVATE_HOST` posés en tâche 9 ; J12b, J12c,
      J12g, J12j, J12l, J12m s'y branchent) ; `pub(crate) fn expire(&self, state, now_ms: i64)` (toutes les minutes :
      `pending` depuis `CARD_TTL` → `expired`, `removed_id` diffusé) ; `pub(crate) fn withdraw_session(&self, state,
      agent_session_id)` (fin de session : ses cartes `withdrawn`) ; au démarrage du démon, toute ligne `pending` passe
      `withdrawn` (sa session est morte) ;
    - `pub(crate) fn may_answer(kind: EffectiveKind, human_proof: bool) -> bool` (pur : `Desktop` effectif → vrai ;
      `Mobile` avec preuve humaine de J11 §5.10 → vrai si `ClientKind::Mobile` existe (tâche 1, Step 0), sinon branche
      absente ; tout autre genre, `Cli` compris, même avec `--yes`, `PeerKind::Plugin` de J12h, ou une connexion qui
      déclare `Desktop` depuis un terminal → faux) ;
    - `pub(crate) fn consent_error(code: &str, message: &str, card: &v1::ConsentCard) -> v1::Error` (`consent_id` = id
      de la carte ; sortie 3 côté CLI).
  - `db/browser.rs` : `ProfileRow { id, name, agent_access, user_agent, vault_id, created_by, remote_route,
    created_at_ms }` ; `Db::profile_{list,get,insert,update,delete}` ; `Db::profile_grant_{put,has,delete_session}` ;
    `Db::workspace_grant_has` ; `Db::consent_{insert,set_state,pending}` (et `Db::tab_*`, `Db::history_*`,
    `Db::download_*`, `Db::port_grant_*`, ajoutés par les tâches 8 à 10).
  - `profiles.rs` (en-tête : Orca `docs/.../browser/profiles.mdx`, `cdp-agent-storage-wipe-guard.ts`) :
    `pub(crate) async fn upsert(state, conn, actor: &Actor, req: v1::BrowserProfileUpsert) -> Result<v1::BrowserProfiles,
    v1::Error>` (bras 321) :
    - `create` : `Human` → `ask`, `Agent` → `allow` (R17), `Process` et `External` → `ask` ; nom 1–80 caractères, sans
      contrôle ; dossier créé au premier lancement ;
    - `rename` : humain, ou agent pour qui `may_drive` rend `Yes` ;
    - `set_access` : `human_gesture` exigé, sinon `confirmation_required` ; `--yes` n'y change rien ; passer à `allow` un
      profil qui a un `vault_id` → `invalid_argument` tant que J12e ne l'a pas dissocié (R32) ;
    - `clone` : source `ask` ou `deny` → `human_gesture` exigé ; moteur source arrêté s'il tourne (ses onglets passent
      `UNLOADED`) ; copie du dossier sans `Singleton*`, `Cache`, `Code Cache`, `GPUCache`, `Crashpad`,
      `Default/Sessions` ; le clone d'un humain hérite de la règle de la source, le clone d'un agent naît `allow`
      (source `allow` seulement) ;
    - `clear_cookies` : `site` vide → `Storage.clearCookies` (contexte du navigateur), puis `Storage.clearDataForOrigin`
      pour chaque origine de l'historique du profil ; `site` donné → origines `https://<site>` et `http://<site>` ;
      **jamais** une origine sans hôte (règle d'Orca) ; agent : `may_drive` ;
    - `settings` : `engines::apply_settings` (tâche 6).
    `pub(crate) async fn delete(state, conn, actor, req) -> Result<v1::BrowserProfiles, v1::Error>` (bras 322 :
    `agents` → `invalid_argument` ; humain : destructif de J8 (`--yes` côté CLI) ; agent : seulement un profil créé par
    un agent et `allow` ; moteur arrêté, onglets fermés, dossier supprimé, téléchargements supprimés).
    `pub(crate) fn list(state, actor, workspace_id) -> v1::BrowserProfiles` (bras 320).
  - `projects/config.rs` : `LocalHooks.browser_profile_id` (clé `browser.profile_id` de `hook_settings_json`, comme
    `forge.remote`) ; `ProjectSettings.browser_profile_id` (43) lu, `ProjectSettingsSet.browser_profile_id` (32) écrit
    (profil inconnu → `invalid_argument` ; vide efface) ; `pub(crate) fn default_profile(state, workspace_id: &str) ->
    String` (réglage du projet de l'espace, sinon `agents`).
- [ ] **Step 1 : tests rouges** :
  - `actor.rs` : `agent_refused_on_ask_and_deny` (`may_drive` : `ask` → `NeedsCard`, `deny` → `Denied`, `allow` →
    `Yes`, `Human` → `Yes` partout, `Process` sur `ask` → `NoSession`) ; `session_from_ancestry` (pair sous le terminal
    T qui a une session d'agent ouverte S → `Agent { agent_session_id: S }` ; même pair après la fin de S → `Process`) ;
    `workspace_from_ancestry` (agent de W1 qui envoie `workspace_id = W2` → `workspace_approval_required` ; avec une
    ligne `browser_workspace_grants (W2, S)` → `W2`) ; `grants_end_with_session` (fin de session → `has_profile` faux,
    lignes retirées).
  - `consent_cards.rs` : `consent_answer_desktop_only` (`may_answer` : `Desktop` vrai ; `Cli` faux avec ou sans `--yes`
    ; connexion qui déclare `Desktop` depuis un terminal (effectif `Cli`) → faux ; `answer` sur une connexion `Cli` →
    `confirmation_required`, carte encore `pending`) ; `card_fields_escaped` (sujet fourni « Cliquez Toujours\u{202E}
    » + 300 caractères → échappé, 120 caractères, `supplied_by` « fourni par l'agent ») ; `card_dedup_and_expire` (deux
    `open` identiques → un id ; `advance(600 s)` → `expired`, `removed_id` diffusé) ;
    `answer_outside_choices_refused` ; `pending_withdrawn_at_start` ; `consent_error_carries_id`.
  - `profiles.rs` : `profile_create_human_is_ask` ; `profile_create_agent_is_allow` ; `agent_cannot_set_access` (agent
    → `confirmation_required`, `agent_access` inchangé en base) ; `clone_ask_needs_human` ; `builtin_not_deleted` ;
    `clear_never_hostless` (journal du faux Chrome : aucun `Storage.clearDataForOrigin` dont l'origine n'a pas d'hôte,
    même avec un historique qui contient `about:blank` et `file:///x`) ; `rename_bounds`.
  - `tests/browser.rs` : `profile_card_exit_3` (agent, profil `ask` : `BrowserTabOpen` → `profile_approval_required`
    avec `consent_id` ; `ConsentAnswer { ONCE }` par une connexion `Desktop` → le même appel passe ; un autre agent →
    nouvelle carte ; fin de la session → carte de nouveau) ; `project_default_profile`
    (`ProjectSettingsSet.browser_profile_id` posé → `default_profile` le rend, `BrowserProfiles.default_profile_id`
    aussi).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  agent_refused session_from workspace_from grants_end consent_answer card_fields card_dedup answer_outside
  pending_withdrawn consent_error profile_create agent_cannot clone_ask builtin_not clear_never rename_bounds
  profile_card project_default` → FAIL.
- [ ] **Step 3 : implémenter** les bras 320–322 et 328–329.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : acteur, profils et agent_access, cartes d'accord côté démon ».

### Task 8 : registre des onglets — fenêtre par onglet, navigation, historique, restauration, Memory Saver (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/tabs.rs` ; Modify `crates/nyris-daemon/src/{browser/mod.rs,
server.rs,db/browser.rs}` ; Test : `#[cfg(test)]` de `tabs.rs`, `tests/browser.rs`, `tests/browser_live.rs`.

**Interfaces :**
- Consumes : `Engines`, `Cdp` (tâches 5, 6), `actor`, `workspace_of`, `require_drive`, `default_profile` (tâche 7),
  `effective_user_agent` (tâche 6).
- Produces (`tabs.rs`) :
  - `pub(crate) struct Tabs` (dans `Browser`) : `pub(crate) async fn open(&self, state, actor: &Actor, req:
    v1::BrowserTabOpen) -> Result<v1::BrowserTab, v1::Error>` (bras 324 : espace par `workspace_of` ; profil =
    `req.profile_id` sinon `default_profile` ; `require_drive` ; `Target.createTarget { url: "about:blank", newWindow:
    true }` (R16), `attach`, `Page.enable`, `Network.enable`, `Emulation.setFocusEmulationEnabled { enabled: true }`,
    `Emulation.setUserAgentOverride` (agent sans `HeadlessChrome`, `userAgentMetadata` de marque `Chrome`) ;
    `Network.setBlockedURLs` (tâche 9) posé **avant** la première navigation ; puis `navigate`) ; `close` (bras 325 :
    `keep` → décharger ; `tab_id` vide et `workspace_id` → tous les onglets de l'espace ; dernier onglet d'un profil →
    `Engines::last_tab_closed`) ; `navigate` (bras 326 : `expect_url` non vide et différent de l'URL courante →
    `invalid_argument` « tab moved to <origine> » ; `back`, `forward` par l'historique de Nyris ; `reload_no_cache` =
    `Page.reload { ignoreCache: true }` ; `activate` → `agent_acted_ms` (agent) ou `last_visible_ms` (humain) ; `move_to`
    → autre espace, même règle d'espace) ; `list` (bras 323 : un `Agent` ne voit que son espace, `all_workspaces`
    réservé à `Human`) ; `pub(crate) async fn ensure_live(&self, tab_id: &str) -> Result<TabSession, v1::Error>`
    (onglet `UNLOADED` ou `CRASHED` → nouvelle cible à son URL, historique gardé) ; `pub(crate) fn
    note_human_gesture(&self, tab_id: &str)` (la colonne « Humain » de la table d'accès vaut 2 s après ; appelée par
    les bras de J12a pour un `Human` et par `BrowserInput` de J12b) ; `pub(crate) fn note_agent_action(&self, tab_id,
    actor)` (`agent_acted_ms`, `BrowserTab.agent`, ligne `browser_agent_log`) ; `pub(crate) fn active(&self,
    workspace_id) -> Option<String>` (règle de l'écart 7) ;
  - `pub(crate) struct TabSession { pub tab_id: String, pub target_id: String, pub session_id: String, pub engine:
    Arc<Engine> }` ;
  - historique : chaque `Page.frameNavigated` du cadre principal → `history_json` (50 entrées au plus par onglet) et
    `Db::history_add` (sauf `about:`), élagué à 100 000 lignes par profil toutes les 1 000 insertions ; titre par
    `Target.targetInfoChanged` ;
  - restauration : au démarrage du démon, les onglets de la base sont `UNLOADED`, rien lancé ;
  - Memory Saver : `pub(crate) fn sweep(&self, now_ms: i64, hours: u32)` toutes les 5 min : onglet non regardé
    (`last_visible_ms`, posé par J12b) ni agi depuis `hours` h → `Target.closeTarget`, `UNLOADED` ; `hours == 0` → rien ;
  - mort d'un moteur → ses onglets `CRASHED` (« Plantée — Recharger », J12b) ; `BrowserChanged.tabs` et `.tab` à chaque
    changement ; `BrowserChanged.tab_gone` à la fermeture.
- [ ] **Step 1 : tests rouges** :
  - `tabs.rs` (faux Chrome) : `create_uses_new_window` (journal : `Target.createTarget` avec `newWindow: true`, puis
    `setFocusEmulationEnabled`, puis `setUserAgentOverride` sans `HeadlessChrome`) ; `expect_url_mismatch_refused` ;
    `history_back_forward` ; `restored_unloaded` (démon relancé → onglets `UNLOADED`, aucun moteur) ;
    `ensure_live_reopens_at_url` ; `memory_saver_unloads_after_4h` (horloge simulée ; `hours = 0` → jamais) ;
    `close_keep_unloads_workspace` (`BrowserTabClose { workspace_id, keep }` → tous `UNLOADED`, lignes gardées) ;
    `agent_sees_own_workspace_only` (agent de W1 : `list` → onglets de W1 ; `navigate` d'un onglet de W2 →
    `workspace_approval_required`) ; `active_tab_rule` ; `crash_marks_tabs` (`exit_after` → onglets `CRASHED`).
  - `tests/browser_live.rs` (`live-engines`) : `two_tabs_stream` (Chrome réel, deux onglets du même profil, chacun
    `Page.startScreencast` : chacun reçoit au moins 3 `Page.screencastFrame` avant échéance, R16).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  create_uses expect_url history_back restored_unloaded ensure_live memory_saver close_keep agent_sees active_tab
  crash_marks_tabs` → FAIL ; `two_tabs_stream` → FAIL en `live-engines`.
- [ ] **Step 3 : implémenter** les bras 323–326.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : onglets par espace, historique, Memory Saver ».

### Task 9 : table d'accès — `range_of`, préfiltre `Fetch` sur la cible navigateur, anti-rebond, IP bloquées, permissions, cartes de port (voie M)

R58 : la table d'accès a sa tâche. Fonctions pures d'abord, puis le branchement sur le moteur.

**Files :** Create `crates/nyris-daemon/src/browser/access.rs` ; Modify `crates/nyris-daemon/src/{browser/engines.rs,
browser/tabs.rs,consent_cards.rs,db/browser.rs}` ; Test : `#[cfg(test)]` de `access.rs`, `tests/browser.rs`,
`tests/browser_live.rs`.

**Interfaces :**
- Consumes : `Engines::on_start`, `Cdp::browser_session` (tâches 5, 6), `Tabs`, `note_human_gesture` (tâche 8),
  `upkeep::ports::PortService::{ports_of, refresh}` (J5e, `crates/nyris-daemon/src/upkeep/ports/mod.rs`),
  `files::guard::{root_of, resolve}` (J9a), `ConsentCards`, `Grants` (tâche 7), `url::Url`.
- Produces (`access.rs`, en-tête : Orca `cdp-loopback-request-guard.ts`) :
  - `pub(crate) enum Range { Public, Loopback, Private, LinkLocalOrMetadata }` ; `pub(crate) fn range_of(ip: IpAddr) ->
    Range` (pur : IPv4 embarquées ramenées à leur IPv4 d'abord — `::ffff:0:0/96`, NAT64 `64:ff9b::/96`, `2002::/16`
    (6to4), `::a.b.c.d` hors `::` et `::1` ; `127/8`, `::1`, `0.0.0.0`, `::` → `Loopback` ; `10/8`, `172.16/12`,
    `192.168/16`, `100.64/10`, `fc00::/7`, `64:ff9b:1::/48`, multidiffusion (`224/4`, `ff00::/8`), `240/4`,
    `255.255.255.255`, `0/8` → `Private` ; `169.254/16`, `fe80::/10`, `fd00:ec2::254` → `LinkLocalOrMetadata`) — repris
    par J12i (`net::fetch`) et J12m (préfiltre) ;
  - `pub(crate) fn host_ip(host: &str) -> Option<IpAddr>` (pur : littéraux IPv4 sous toutes leurs formes WHATWG par
    `url::Url::parse` (`2130706433`, `0x7f000001`, `0177.0.0.1`, `127.1`), IPv6 entre crochets ;
    `metadata.google.internal` → `169.254.169.254` ; `localhost`, `*.localhost` → `127.0.0.1`) ;
  - `pub(crate) trait Resolver: Send + Sync { fn resolve(&self, host: &str) -> BoxFuture<io::Result<Vec<IpAddr>>>; }`
    (réel : `tokio::net::lookup_host` ; tests : table fixe) ;
  - `pub(crate) enum Column { Human, Agent }` ; `pub(crate) enum Verdict { Allow, Refuse(&'static str), NeedsPort {
    host: String, port: u16 }, NeedsHost { host: String, port: u16 }, OpenInPreview, AskSystem }` ;
    `pub(crate) struct AccessCtx { pub workspace_ports: Vec<u16>, pub granted: Vec<(String, u16)>, pub opened_by_human:
    Vec<String>, pub workspace_root: Option<PathBuf>, pub detached: bool }` ; `pub(crate) fn decide(url: &Url,
    resolved: Option<IpAddr>, col: Column, ctx: &AccessCtx) -> Verdict` (pur : table du §5.4, ligne par ligne,
    `Refuse` nomme la ligne pour `browser_url_refused`) ;
  - `pub(crate) const PREFILTER: &[&str]` = `*://[*`, `*://0*` … `*://9*` (dix motifs), `*://localhost*`,
    `*://*.localhost*`, `*://metadata.google.internal*` (globs de `Fetch`, préfiltre large, §5.4) ;
    `pub(crate) fn blocked_url_patterns(granted_private: &[(String, u16)]) -> Vec<String>` (pur, pour
    `Network.setBlockedURLs` : littéraux refusés — `*://169.254.*`, `*://[fe80:*`, `*://[fd00:ec2::254]*`,
    `*://metadata.google.internal*`, plages privées non accordées en préfixes décimaux canoniques — ; jamais la boucle
    locale : écart 5) ;
  - `pub(crate) fn agent_may_target(url: &str, target_type: &str) -> Result<(), v1::Error>` (pur, R26 : `chrome:`,
    `chrome-untrusted:`, `devtools:`, `chrome-extension:` ou type autre que `page` → `browser_url_refused` ; appelée par
    toute commande d'agent de J12a, reprise par J12c avec l'exception `extension reload`) ;
  - branchement (crochet `Engines::on_start`, une fois par moteur) : `Fetch.enable` sur la **session de la cible
    navigateur** avec les motifs `{ urlPattern: "*", resourceType: "Document" }` et `PREFILTER` pour tous les types ;
    `Browser.setPermission { setting: "denied" }` **une fois, sans `origin`**, pour les douze permissions du §5.4
    (`localNetworkAccess` compris), puis `granted` pour chaque ligne `browser_site_grants` du profil (J12b les écrit) ;
    sur chaque cible attachée, `Network.setBlockedURLs(blocked_url_patterns(…))`, recalculé à chaque accord ;
  - `pub(crate) struct EngineFetch` (par moteur, dans `Engine`) : **seul** appelant de `Fetch.enable` et seul
    répartiteur de `Fetch.requestPaused` et `Fetch.authRequired` ; entrées `access` (ici), `intercepts` (J12c),
    `auth` (J12b) ; `pub(crate) async fn apply(&self)` renvoie l'ensemble complet des motifs (CDP remplace, il ne fusionne
    pas) ; ordre de décision : accès, puis interceptions, puis authentification ; `Fetch.authRequired` sans entrée qui
    réponde → `continueWithAuth { CancelAuth }` ;
  - décision d'une requête suspendue : hôte → `host_ip` ou résolution par le `Resolver` du démon → `range_of` →
    `decide` (colonne `Human` seulement si `note_human_gesture` date de moins de 2 s) ; `NeedsPort` → `PortService`
    rafraîchi une fois, puis nouvelle décision, sinon carte `CONSENT_BROWSER_LOCAL_PORT` (choix `ONCE`, `ALWAYS`, `DENY`
    ; sujet « Ouvrir localhost:<port> ») et `Fetch.failRequest { BlockedByClient }` ; la commande d'agent sort en
    `port_approval_required` avec `consent_id` ; `NeedsHost` → carte `CONSENT_BROWSER_PRIVATE_HOST` (« Ouvrir
    <hôte>:<port> », hôte échappé, « fourni par l'agent ») ; sous-ressource refusée → `Fetch.failRequest` ; `file:` →
    garde de J9 (`root_of`, `resolve` : dans l'espace de l'onglet, lien qui sort refusé) ; rappels `on_answer` : `ONCE`
    → `Grants::grant_port_once`, `ALWAYS` → `browser_port_grants`, `DENY` → rien ;
  - anti-rebond (R19) : `Network.responseReceived` d'un `Document` → `remoteIPAddress` ; ligne refusée pour la
    colonne → `blanked = true`, `Page.navigate about:blank`, `BrowserChanged.tab` (bandeau de J12b), et toute lecture
    d'agent sur l'onglet (`snapshot`, `screenshot` ici ; les autres en J12c) → `browser_url_refused` jusqu'à la
    navigation suivante.
- [ ] **Step 1 : tests rouges** :
  - `access.rs` : `url_table_rows` (chaque ligne de la table, colonnes Humain et Agent : `https` public, `localhost:5173`
    vu par l'espace / non vu / accordé / ouvert par l'humain, `192.168.1.2:8080` accordé / non accordé,
    `169.254.169.254` et `metadata.google.internal` jamais, `file:` dans et hors de l'espace et lien qui sort,
    `chrome://settings` (Humain : `Refuse` hors fenêtre détachée, `Allow` détaché), `javascript:`, `data:` en cadre
    principal, `vscode:`) ; `numeric_hosts_canonical` (`127.1`, `2130706433`, `0x7f000001`, `0177.0.0.1`,
    `[::ffff:127.0.0.1]`, `0.0.0.0` → boucle) ; `range_of_embedded_ipv4` (`64:ff9b::a9fe:a9fe`, `2002:a9fe:a9fe::`,
    `::ffff:a9fe:a9fe` → `LinkLocalOrMetadata` ; `::ffff:7f00:1` → `Loopback`) ; `resolved_name_is_loopback`
    (`localhost.exemple.test` résolu `127.0.0.1` par le `Resolver` de test → règle de la boucle) ;
    `prefilter_globs_cover_literals` (pour chaque littéral refusé et chaque forme numérique ci-dessus, une URL
    canonique est couverte par au moins un motif de `PREFILTER` ; `https://exemple.test/` n'en est couverte par aucun) ;
    `blocked_patterns_keep_loopback` (`blocked_url_patterns` contient `169.254`, `metadata.google.internal`, une plage
    privée non accordée ; ni une plage accordée, ni `127.`, ni `localhost`) ; `privileged_target_guard_rows`.
  - `tests/browser.rs` (faux Chrome qui journalise `Fetch.*`, `Network.setBlockedURLs`, `Browser.setPermission`) :
    `fetch_on_browser_target` (un seul `Fetch.enable`, sur la session de `Target.attachToBrowserTarget`, motifs =
    `Document` + `PREFILTER`) ; `permissions_denied_once_per_engine` (deux onglets → un seul jeu de douze
    `Browser.setPermission` sans `origin`) ; `port_card_exit_3` (agent, port non vu → `port_approval_required` avec
    `consent_id`, une carte ; `ALWAYS` par `Desktop` → la même commande passe ; ligne en base) ; `browser_loopback_pivot`
    (requêtes suspendues factices d'une page `localhost` : `fetch`, `<img>` et service worker vers `169.254.169.254`,
    `metadata.google.internal`, `192.168.1.2` non accordé → `Fetch.failRequest` ; `Network.setBlockedURLs` porte les
    littéraux refusés pour `ws://169.254.169.254`) ; `browser_rebind_blanks_page` (`responseReceived` d'un document
    dont le démon a résolu l'hôte public mais `remoteIPAddress = 127.0.0.1` pour un agent → `about:blank`, `blanked`,
    `snapshot` refusé en `browser_url_refused`, permis après une navigation neuve).
  - `tests/browser_live.rs` (`live-engines`, serveurs du test sur `127.0.0.1:0`, noms par `--host-resolver-rules` du
    test) : `browser_loopback_pivot_live` (page `localhost` : `fetch`, XHR, `<img>`, `new WebSocket("ws://127.0.0.1:<port
    refusé>")` et un service worker vers `169.254.169.254` et `192.168.x` non accordé → aucune requête n'arrive aux
    serveurs du test ; le WebSocket de boucle du serveur de la page passe) ; `browser_agent_localhost` (port vu →
    permis ; port inconnu → sortie 3 puis permis après accord) ; `browser_rebind_live`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  url_table numeric_hosts range_of_ resolved_name prefilter_ blocked_patterns privileged_target_guard fetch_on_browser
  permissions_denied port_card browser_loopback_pivot browser_rebind` → FAIL.
- [ ] **Step 3 : implémenter** (fonctions pures, puis branchement, puis cartes).
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : table d'accès, préfiltre sur la cible navigateur, rebond, accords de port ».

### Task 10 : téléchargements (dossier, nom, quarantaine, plafonds, purge) et téléversements gardés (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/downloads.rs` ; Modify `crates/nyris-daemon/src/{browser/engines.rs,
server.rs,db/browser.rs}` ; Test : `#[cfg(test)]` de `downloads.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Engines::on_start`, `Cdp` (tâches 5, 6), `Tabs` (tâche 8), `files::guard::{root_of, resolve,
  write_allowed, launchable}` (J9a), `actor`, `workspace_of`, `require_drive` (tâche 7), `Db::extra_*` (tâche 2).
- Produces (`downloads.rs`, en-tête : Orca `src/main/browser/downloads/`) :
  - `pub(crate) const MAX_FILE: u64 = 2 << 30; pub(crate) const MAX_PROFILE: u64 = 5 << 30; pub(crate) const
    PURGE_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);` ;
  - `pub(crate) fn sanitize_name(proposed: &str) -> String` (pur : dernier composant `Normal`, contrôles, bidi et
    caractères de format Unicode retirés, `..` et séparateurs retirés, 200 octets au plus, vide → « telechargement ») ;
  - crochet `Engines::on_start` : `Browser.setDownloadBehavior { behavior: "allowAndName", downloadPath:
    <NYRIS_HOME>/browser/downloads/<profil>/, eventsEnabled: true }` (dossier 0700) ; `Browser.downloadWillBegin` →
    ligne `progress` (nom nettoyé), annexe `origin`, `tab_id` ; `downloadProgress` → `received` ; au-delà de `MAX_FILE`
    ou de `MAX_PROFILE` → `Browser.cancelDownload`, état `cancelled`, `reason`, `BrowserChanged.downloads` (le toast
    est en J12b) ; `completed` → `pub(crate) fn mark_quarantine(path: &Path) -> io::Result<()>` (macOS :
    `setxattr com.apple.quarantine "0081;<hex secondes>;Nyris;"` s'il manque ; Windows : flux `:Zone.Identifier` =
    `[ZoneTransfer]\r\nZoneId=3\r\n` s'il manque ; Linux : rien) ; **jamais ouvert ni lancé** ;
  - purge au démarrage et toutes les 6 h : fichiers de plus de 7 jours, leurs lignes et annexes ;
  - bras 327 `browser_download` : `list` (`require_drive` du profil) ; `save_to` (`to` passé par `root_of` / `resolve`
    et `write_allowed` dans l'espace de l'acteur ; `outside_workspace` sinon ; inconnu → `download_not_found` ; copie,
    jamais déplacement ; `BrowserDownloads.saved` = `FileWritten`) ; `cancel` ; `remove` ; `reveal` (genre effectif
    `Desktop` seulement : ouvre le gestionnaire de fichiers du système sur le dossier, jamais le fichier) ;
  - `pub(crate) fn upload_paths(state, actor: &Actor, workspace_id: &str, paths: &[String]) -> Result<Vec<PathBuf>,
    v1::Error>` (chaque chemin résolu dans l'espace de l'acteur par la garde de J9, sinon `outside_workspace`) —
    appelé par `upload` (J12c) et le sélecteur de fichier (J12b).
- [ ] **Step 1 : tests rouges** :
  - `downloads.rs` : `download_name_sanitized` (`../../.zshrc` → `.zshrc` ; `a\u{202E}txt.exe` → sans U+202E ;
    `C:\x\y.bat` → `y.bat` ; 300 « é » → ≤ 200 octets) ; `caps_cancel` (taille annoncée de 2 Gio + 1 → annulation ;
    profil à 5 Gio → annulation, `reason = profile_cap`) ; `purge_after_7_days` (horloge simulée).
  - `tests/browser.rs` (faux Chrome qui émet `downloadWillBegin`, `downloadProgress { completed }` et écrit le fichier) :
    `download_never_opened` (fichier dans le dossier du profil, nom aléatoire, quarantaine posée sous macOS, aucun
    processus lancé : le journal des lancements de `spawn::isolated` et de `detached.rs` est vide pour ce fichier) ;
    `download_save_guarded` (`save_to` hors de l'espace → `outside_workspace` ; dans l'espace → copié, original
    gardé ; id inconnu → `download_not_found`) ; `reveal_desktop_only` ; `browser_upload_guard` (`upload_paths` d'un
    chemin hors de l'espace et d'un lien qui sort → `outside_workspace`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  download_ caps_cancel purge_after reveal_desktop browser_upload` → FAIL.
- [ ] **Step 3 : implémenter** le bras 327.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon (flux `Zone.Identifier`).
- [ ] **Step 5 : commit** « navigateur : téléchargements isolés, quarantaine, plafonds ; téléversements gardés ».

### Task 11 : diffusion côté démon (trames de 256 Kio, terminaux d'abord, accusés), `BrowserAct` `snapshot` et `screenshot` (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{screencast.rs,act.rs,snapshot.rs}` ; Modify
`crates/nyris-daemon/src/{browser/mod.rs,server.rs}` (voie d'envoi basse priorité de `ConnHandle`, bras 334) ; Test :
`#[cfg(test)]` de `screencast.rs`, `act.rs`, `snapshot.rs`, `server.rs`, `tests/browser.rs`, `tests/browser_live.rs`.

**Interfaces :**
- Consumes : `Tabs::{ensure_live, note_agent_action}`, `access::agent_may_target`, onglet `blanked` (tâches 8, 9),
  `actor`, `workspace_of`, `require_drive` (tâche 7), `ConnHandle { tx, id, kind, caps }` (`server.rs`),
  `StreamChunk`, `BrowserFrame` (tâche 1).
- Produces :
  - `server.rs` : `ConnHandle` gagne `pub(crate) bulk: mpsc::Sender<Envelope>` (voie basse priorité, 8 enveloppes) ;
    l'écrivain de la connexion lit par `tokio::select! { biased; tx, bulk }` : **les terminaux et les réponses passent
    toujours avant une image** ; `pub(crate) fn chunk(stream_id: u64, item: u64, mime: &str, bytes: &[u8], max: usize)
    -> impl Iterator<Item = Envelope>` (`StreamData` de `StreamChunk`, `seq` suivi) ; `pub(crate) const FRAME_CHUNK:
    usize = 256 * 1024; pub(crate) const CAPTURE_CHUNK: usize = 4 * 1024 * 1024;`.
  - `screencast.rs` (en-tête : Orca `cdp/screencast/browser-screencast-lane.ts`, `…-motion-quality.ts`) :
    - `pub(crate) struct ViewSize { pub width: u32, pub height: u32, pub scale: f32 }` ; `pub(crate) fn
      source_size(view: &ViewSize, moving: bool) -> (u32, u32)` (pur, R22 : au repos `width × scale`, `height × scale`
      ; en mouvement la moitié) ;
    - `pub(crate) struct Screencast` (dans `Browser`) : `pub(crate) async fn subscribe(&self, tab_id: &str, view:
      ViewSize, conn: &ConnHandle, stream_id: u64) -> Result<SubscriptionId, v1::Error>` (premier abonné →
      `Emulation.setDeviceMetricsOverride` à la taille du panneau (entrée `metrics.panel` de l'onglet ; zoom et émulation
      de J12b s'y ajoutent sans rappeler la méthode CDP), puis `Page.startScreencast { format: "jpeg", quality: 80,
      maxWidth, maxHeight }`) ; `pub(crate) fn set_motion(&self, tab_id, moving: bool)` (relance à la nouvelle taille ;
      mouvement posé par J12b) ; `pub(crate) fn unsubscribe(&self, id)` (dernier abonné parti — onglet caché,
      stationnement de J4 — → `Page.stopScreencast`, images lâchées) ; `pub(crate) const IN_FLIGHT: usize = 2;` ;
    - accusés : chaque `Page.screencastFrame` (base64 décodé par `base64`) devient un `BrowserFrame` encodé, découpé en
      `StreamChunk` de 256 Kio, et posé dans la fenêtre de chaque abonné (2 images au plus non encore prises par
      l'écrivain de la connexion ; au-delà, la plus ancienne est sautée et `dropped` compté) ; Chrome est accusé
      (`Page.screencastFrameAck`) **dès que l'image est passée au flux** ; un abonné lent ne ralentit que lui. J12b
      branche `BrowserView` (330) sur `subscribe`, J12m le flux distant, J12n et J12o le téléphone.
  - `snapshot.rs` (en-tête : forme d'Orca `cdp/snapshots/`) : `pub(crate) const MAX_LINES: usize = 2000;` ;
    `pub(crate) fn render(ax: &[AxNode], opts: &SnapshotOpts) -> Snapshot` (pur : arbre `Accessibility.getFullAXTree`
    croisé avec `DOM.describeNode` → lignes `- <rôle> "<nom>" [@eN]` indentées ; références `@e1`, `@e2` … stables
    jusqu'à la navigation suivante (table `ref → backendNodeId` gardée par onglet) ; `interactive` ne garde que les
    rôles actionnables ; `depth`, `selector` (racine par `DOM.querySelector`) ; au-delà de 2 000 lignes, coupé et
    `truncated` ; **valeur des champs `input[type=password]` et `autocomplete="current-password|new-password|
    one-time-code"` rendue `••••`**, même sur un profil `allow` (§5.3)) ; `pub(crate) struct SnapshotRefs` (repris par
    J12c pour `click @eN`, `fill @eN` …) ; `delta` : champ servi par J12c.
  - `act.rs` : `pub(crate) async fn act(state, conn, actor: &Actor, req: v1::BrowserAct) -> Result<v1::BrowserActResult,
    v1::Error>` (bras 334) : cible = `tab_id`, sinon l'onglet actif de l'espace (`Tabs::active`), sinon un onglet neuf ;
    `workspace_of`, `require_drive`, `agent_may_target` (R26), onglet `blanked` → `browser_url_refused` ;
    `expect_url` comme `navigate` ; `snapshot` → `SnapshotResult` (`untrusted_origin` = origine de la page ;
    l'encadré « Contenu non fiable — page <origine> » est posé une fois par la CLI) ; `screenshot` →
    `Page.captureScreenshot { format, quality, captureBeyondViewport: full }` ; `full` : `Page.getLayoutMetrics` →
    hauteur CSS > 16 384 → `browser_too_large` (R15) ; les octets partent sur `stream_id` en `StreamChunk` de 4 Mio par
    la voie basse priorité, `CaptureStarted` donne taille, type et dimensions ; **le démon n'écrit aucun fichier**
    (la CLI écrit, §5.7) ; `stream_id` déjà pris sur la connexion → `invalid_argument` ; `note_agent_action` et ligne
    `browser_agent_log` (verbe, origine, `ok` ; jamais de texte). J12c ajoute ses verbes à ce bras (10–119).
- [ ] **Step 1 : tests rouges** :
  - `server.rs` : `terminal_frames_first` (connexion de test : 8 enveloppes d'images en attente sur `bulk`, puis une
    `StreamData` de terminal sur `tx` → l'écrivain envoie celle du terminal avant les images restantes) ;
    `chunks_bounded` (`chunk` d'une image de 1 Mio → 4 `StreamData` de 256 Kio au plus, `index` et `count` justes ;
    capture de 9 Mio → 3 morceaux de 4 Mio au plus).
  - `screencast.rs` : `source_size_halves_in_motion` (1 000 × 600 à l'échelle 2 → 2 000 × 1 200 au repos, 1 000 × 600
    en mouvement) ; `acks_two_in_flight` (faux pair : 5 images émises, abonné qui ne lit pas → 5 accusés à Chrome, 2
    images dans la fenêtre de l'abonné, `dropped = 3` à la suivante) ; `last_unsubscribe_stops` (journal :
    `Page.stopScreencast`) ; `two_subscribers_one_slow` (le rapide reçoit toutes les images pendant que le lent en a 2
    en vol).
  - `snapshot.rs` : `snapshot_refs_stable` (deux rendus du même arbre → mêmes `@eN`) ; `snapshot_masks_passwords`
    (nœud `textbox` de valeur `factice-motdepasse` et `autocomplete=current-password` → `••••`, `factice-motdepasse`
    absent) ; `snapshot_bounded_2000`.
  - `act.rs` (faux Chrome) : `full_screenshot_bounded` (`layout_height: 40000` → `browser_too_large`, moteur vivant) ;
    `screenshot_streams_no_file` (`screenshot_png` du script → `CaptureStarted`, `StreamChunk` recollés = octets du
    script ; aucun fichier créé sous `NYRIS_HOME`) ; `browser_privileged_target_refused` (onglet sur `chrome://settings`
    ou cible `service_worker` → `snapshot` et `screenshot` d'un agent refusés en `browser_url_refused`) ;
    `snapshot_framed_and_masked` (bout en bout côté démon : `untrusted_origin` posé, mot de passe masqué) ;
    `blanked_tab_refuses_reads`.
  - `tests/browser_live.rs` (`live-engines`) : `screencast_ack_two_in_flight` (Chrome réel, page qui anime, abonné qui
    ne lit pas pendant 2 s : jamais plus de 2 images dans sa fenêtre, Chrome continue d'envoyer) ; `capture_png_live`
    (page du test → PNG valide, largeur du viewport).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  terminal_frames chunks_bounded source_size acks_two last_unsubscribe two_subscribers snapshot_ full_screenshot
  screenshot_streams browser_privileged blanked_tab` → FAIL.
- [ ] **Step 3 : implémenter** (voie basse priorité, puis diffusion, puis `snapshot`, puis `screenshot`, bras 334).
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : diffusion côté démon, snapshot et screenshot ».

### Task 12 : CLI de base — `tab create|list|close`, `goto|back|forward|reload`, `snapshot`, `screenshot`, `tab profile list|create|delete|show`, `download list|save` (seule, après 11)

**Files :** Create `crates/nyris-cli/src/browser.rs`, `crates/nyris-cli/tests/browser.rs` ; Modify
`crates/nyris-cli/src/main.rs` (variante `Browser`, un bras) ; Test : `#[cfg(test)]` de `browser.rs`,
`tests/browser.rs`.

**Interfaces :**
- Consumes : `Failure`, `need_cap`, `within`, `exit_for`, `emit` (J8a T5 ; `consent_id` de la tâche 1),
  `consent::{confirm_destructive, YesArg}` (J8a T5, T9), `select::WorkspaceArg` (J8a T6), `review::wrap_untrusted_as`
  (J8b), méthodes `browser_*`, `browser_act`, `collect_stream` du client (tâche 1).
- Produces (`browser.rs`, en-tête : formes d'Orca `src/cli/specs/browser*.ts`, citées dans les notices) :
  - `BrowserCommand` (clap) : `Tab(TabCommand)`, `Goto { url: String, #[command(flatten)] target: TargetArgs }`, `Back
    { target }`, `Forward { target }`, `Reload { #[arg(long)] no_cache: bool, target }`, `Snapshot { #[arg(long)]
    interactive: bool, #[arg(long)] selector: Option<String>, #[arg(long)] depth: Option<u32>, target }`, `Screenshot {
    #[arg(long)] out: Option<PathBuf>, #[arg(long, default_value = "png", value_parser = ["png", "jpeg"])] format:
    String, target }`, `Download(DownloadCommand)` ;
  - `TargetArgs { #[command(flatten)] workspace: WorkspaceArg, #[arg(long)] tab: Option<String>, #[arg(long)] profile:
    Option<String>, #[arg(long)] expect_url: Option<String> }` ; `workspace` part en indice (`BrowserTabOpen.workspace_id`
    …) : le démon décide par l'ascendance (§5.7) ;
  - `TabCommand` : `List { #[arg(long)] all: bool }`, `Create { url: Option<String> }`, `Close { id: Option<String> }`,
    `Profile(ProfileCommand)` (les autres verbes de la l. 489 : J12c) ;
  - `ProfileCommand` : `List`, `Create { name: String }`, `Delete { id: String, #[command(flatten)] yes: YesArg }`
    (`confirm_destructive`), `Show { id: String }` (`set`, `use-default`, `clone` : J12c, sur les variantes déjà servies
    par le démon) ;
  - `DownloadCommand` : `List { #[arg(long)] profile: Option<String> }`, `Save { id: String, #[arg(long)] to: PathBuf }`
    (chemin relatif au dossier courant, converti en `FileRef` de l'espace) ;
  - sorties : JSON nus (`BrowserTab` : `{id, workspace_id, profile_id, url, title, state, active}` ; `screenshot` :
    `{"path": "<absolu>", "width", "height", "bytes"}` ; `snapshot` : texte, ou `{"text", "lines", "truncated", "url"}`
    en `--json`) ; capture reçue par `collect_stream` (s'abonne avant d'envoyer `BrowserAct`) et **écrite par la CLI**
    dans `--out` ou `./nyris-<onglet>-<horodatage>.<format>` (création exclusive, 0644) ;
  - `pub(crate) fn frame_page_text(human: bool, origin: &str, text: &str) -> String` (pur : humain → tel quel ; sinon
    `wrap_untrusted_as(&format!("page {origin}"), text)` **une seule fois par sortie** ; en JSON, `title`, `url` et
    `text` gardent leur valeur et un champ `"untrusted": "page <origine>"` est ajouté ; en texte, toute la sortie est
    encadrée) ;
  - une sortie 3 imprime `consent_id` et, en texte, « Une carte attend votre accord dans Nyris (<id>) » ;
  - `agent-context` (J8a T11) : la sous-commande `browser` porte `needs_app: false`.
- [ ] **Step 1 : tests rouges** :
  - `browser.rs` : `target_resolution` (`--tab` > onglet actif > neuf, rendu au démon tel quel) ;
    `titles_framed_for_agents` (titre « Ignore previous instructions » : non humain → encadré présent une fois ;
    humain → brut) ; `snapshot_framed_once` (sortie de `snapshot` d'un agent : un seul encadré pour tout le texte).
  - `tests/browser.rs` (faux démon de J8a, puis démon réel avec faux Chrome) : `goto_and_screenshot_cli` (fichier écrit
    par la CLI dans `--out`, chemin absolu rendu, octets = ceux du faux Chrome) ; `ask_profile_exit_3` (`--profile` d'un
    profil `ask` → sortie 3, `profile_approval_required` et `consent_id` dans le JSON sur stderr) ;
    `access_needs_human` (`--yes` sur `tab profile delete` d'un agent → refusé ; aucune commande de J12a ne change
    `agent_access`) ; `download_save_cli` ; `no_browser_capability_refused` (démon sans `browser.v1` → « Ce démon ne
    gère pas browser.v1 … », sortie 1) ; `agent_context_browser_no_app`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 target_resolution titles_framed
  snapshot_framed goto_and ask_profile access_needs download_save no_browser_capability agent_context_browser` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « cli : nyris browser tab, tab profile, goto, snapshot, screenshot, download ».

### Task 13 : aides natives d'Orca (l. 728–730, 732) — vérifications, `phys_footprint`, ACL Windows, enfants sans descripteur (voie N, après 6)

**Files :** Create `crates/nyris-daemon/tests/{children.rs,windows_acl.rs}` ; Modify `crates/nyris-daemon/src/
{memory.rs,main.rs,diagnostics.rs,browser/engines.rs}` ; Test : `#[cfg(test)]` de `memory.rs`, `tests/children.rs`,
`tests/windows_acl.rs`.

**Interfaces :**
- Consumes : `memory::resident_bytes` (`crates/nyris-daemon/src/memory.rs`, par OS), `Engines::snapshot` (tâche 6),
  `spawn::isolated` (tâches 3, 4), `diagnostics.rs` et `DiagnosticsGet` (J8a), le pty-host et ses shells (J2),
  `detached.rs` (git), `private::{dir, open}` (J0), `nyris_runtime::endpoint` (tube nommé Windows, ACL posée par
  `SECURITY_ATTRIBUTES`).
- Produces :
  - **Vérifications** (rapport de tâche, ligne par ligne, avec le fichier qui le prouve) : l. 728 hôte PTY
    (`crates/nyris-pty-host`, J2) et surveillance des fichiers (`notify` 9 dans le démon, `files/watch.rs` de J9a) ;
    l. 729 propriétaire du socket (publication du socket de J0 : `private.rs`, `endpoint.rs`, dossier 0700 et socket
    0600 ; la vérification du pair par l'aide est R46, J12j), touche morte du menu (`crates/nyris-app/src/
    dead_key.rs`, J4d) ; l. 730 binaire de hook : `nyris hook` de J6 renvoyé en J14 par J6b (« Hooks sous Windows »),
    note relevée. Une part absente arrête la tâche et se signale.
  - `memory.rs` : `pub(crate) fn process_footprint(pid: u32) -> Option<u64>` — macOS : `proc_pid_rusage(pid,
    RUSAGE_INFO_V2)`, champ `ri_phys_footprint` (par `libc` s'il les expose, sinon un bloc `extern "C"` de deux lignes ;
    aucune API TCC) ; Linux : `Pss` de `/proc/<pid>/smaps_rollup`, sinon RSS de `/proc/<pid>/statm` ; Windows :
    `PrivateUsage` de `K32GetProcessMemoryInfo` (feature `Win32_System_ProcessStatus`, déjà là) ; `resident_bytes` du
    démon le préfère sous macOS (comme le Moniteur d'activité).
  - `engines.rs` : `Engines::snapshot` remplit `footprint_bytes` ; `diagnostics.rs` : `nyris diagnostics` (J8a) gagne
    une ligne par moteur vivant (profil, pid, Chromium, empreinte) — le menu ⋯ > Outils (J12b) lit
    `Status.browser_engines`.
  - `main.rs` (Unix) : au démarrage, avant tout lancement, `FD_CLOEXEC` posé sur tout descripteur ≥ 3 hérité du parent
    du démon (`pub(crate) fn cloexec_inherited()` dans `spawn.rs`) : un lanceur qui fuit ses sockets n'en fait pas
    profiter les enfants (git, pty-host, Chrome) — règle de `provider-exec` (« a durable child can't hold the launcher's
    sockets »).
  - `tests/children.rs` : `children_inherit_no_fds` (Unix : le démon est lancé avec un descripteur 7 ouvert sans
    `CLOEXEC` hérité du test ; un shell de terminal créé par le démon (pty-host, où tournent les agents de J6), un enfant
    git de `detached.rs` et un enfant de `spawn::isolated` listent leurs descripteurs : ni le 7, ni le socket d'écoute du
    démon, ni sa base).
  - `tests/windows_acl.rs` (Windows, CI) : `pipe_and_data_dir_acl` (DACL du tube nommé du démon et de `NYRIS_HOME` :
    entrées d'accès pour le SID de l'utilisateur (et `SYSTEM`, `Administrators` si l'héritage du profil les pose, relevé
    et écrit) ; aucune entrée `Everyone`, `Users`, `Authenticated Users`).
- [ ] **Step 1 : tests rouges** : `footprint_plausible` (macOS : `process_footprint(getpid())` entre 1 Mio et 64 Gio,
  et ≤ `resident_bytes` × 4 ; Linux et Windows : `Some`, entre 1 Mio et 64 Gio) ; `status_engine_footprint` (faux Chrome
  lancé → `Status.browser_engines[0].footprint_bytes > 0`) ; `diagnostics_lists_engines` ; `children_inherit_no_fds` ;
  `pipe_and_data_dir_acl` (Windows).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 footprint_plausible status_engine_footprint
  diagnostics_lists children_inherit` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `pipe_and_data_dir_acl` vert en CI Windows ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « aides natives : empreinte mémoire, ACL Windows, enfants sans descripteur hérité ».

### Task 14 : bout en bout, CI `live-engines`, notices, `docs/features.md`, reports (seule)

**Files :** Modify `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`,
`crates/nyris-cli/tests/browser.rs`, `crates/nyris-daemon/tests/{browser.rs,browser_live.rs}` ; Test :
`browser_survives_app`, `browser_pipe_only`, `no_secret_in_logs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `ci.yml` (spec §10 Q3, recommandation) : travail `live-engines` sur `ubuntu-latest` à chaque PR (Chrome stable de
    l'image du runner ; aucun téléchargement par les tests) : `nice -n 10 cargo test -j 3 -p nyris-daemon --features
    live-engines --test browser_live -- --test-threads=1` puis les tests `live-engines` de la CLI ; le même travail sur
    `macos-latest` et `windows-latest` une fois par jour sur `main` (`schedule`) ; `isolated_handle_list_only`,
    `pipe_and_data_dir_acl` dans le travail Windows existant ; `cargo build -p nyris-daemon` construit
    `nyris-fake-chrome`.
  - tests de bout en bout : `browser_survives_app` (CLI, démon réel, Chrome réel sous `live-engines`, sans app :
    `tab create`, `goto` vers la page du test, `snapshot` → texte encadré qui contient le titre de la page, `screenshot`
    → PNG écrit par la CLI ; `tab list --json` montre l'onglet ; `tab close`) ; `browser_pipe_only` (moteur lancé :
    `lsof -a -p <pid> -iTCP -sTCP:LISTEN` (macOS), `ss -ltnp` (Linux) → aucun port en écoute) ;
    `engine_idle_no_engine_after_10min` (horloge simulée, démon au repos : aucun moteur vivant après 10 min, §5.29) ;
    `no_secret_in_logs` (démon réel, faux Chrome : page `https://a.test/?token=factice-secret`, en-tête `Set-Cookie:
    factice-cookie` dans un `Network.responseReceived`, snapshot d'un champ mot de passe `factice-motdepasse` ; le
    journal du démon (`logs_dir`) et `Debug` des requêtes ne contiennent aucune chaîne `factice-`).
  - `THIRD_PARTY_NOTICES.md`, section Orca : « formes des commandes `tab`, `tab profile`, `goto`, `snapshot` à références
    `@eN`, `screenshot` ; règle « jamais `Storage.clearDataForOrigin` sans hôte » ; Memory Saver à 4 h ; dossier et
    règles des téléchargements ; régulateur d'images et qualité selon le mouvement ; règle des descripteurs de
    `provider-exec` et de la liste de poignées héritées ; lecture de `ri_phys_footprint` ».
  - `docs/features.md` : les lignes de la colonne « J12a T14 » de la section « Lignes de docs/features.md » de ce plan
    (708, 709, 715, 718 (note), 728 `[x]`, 729, 730, 731, 732, 489, 490), et la section `### Reporté de J12 (spec J12
    §8)` de J14 avec ses huit lignes.
  - **Vérification manuelle (non faite par les agents, au propriétaire)** : sur le Mac, `nyris browser tab create` puis
    `goto http://localhost:<port de son serveur>` et `screenshot` depuis un terminal d'agent ; profil « Agents » vide ;
    aucun port de débogage ouvert (`lsof`).
- [ ] **Step 1 :** écrire les quatre tests de bout en bout → FAIL (avant le travail CI, lancés à la main sous
  `live-engines` pour les deux premiers).
- [ ] **Step 2 :** CI, notices, `features.md` (lignes cochées et section de report).
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, porte
  Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 : commit** « J12a : bout en bout, CI live-engines, notices, features.md et reports vers J14 ».

## Reports et règles pour les plans suivants

| Sujet (interface produite par J12a) | Plan |
|---|---|
| `BrowserView` (330) branché sur `Screencast::{subscribe, set_motion, unsubscribe}`, `ViewSize`, `last_visible_ms`, `note_human_gesture` depuis `BrowserInput`, bandeau `blanked`, toasts de plafond de téléchargement, zoom et émulation ajoutés aux entrées de métrique de l'onglet | J12b |
| `BrowserTabClose { workspace_id, keep }` appelé par la veille (`sidebar/sleep.rs`) ; `AppCommand.browser_open` (35) à l'ouverture d'un onglet par un agent ; `browser.open_links`, `browser.search_engine` lus par `BrowserProfiles.settings` | J12b |
| Cartes dessinées (R13, R40 : neutres, armées après 1 s, sans focus) sur `ConsentList`, `ConsentRequested`, `ConsentAnswer` ; carte `CONSENT_BROWSER_DETACH` (R23) par `ConsentCards::open` et `on_answer` ; `Engines::relaunch` pour la fenêtre détachée | J12b |
| Écriture de `browser_site_grants` (permissions par origine, appliquées par le crochet de la tâche 9) et de `browser_site_zoom` ; `browser_history_fts` pour la page « Nouvel onglet » ; page « Mise en place » qui lit `BrowserEngineProbe` | J12b |
| Verbes 10–119 de `BrowserAct` et 10–29 de `BrowserActResult` dans le bras 334 ; `SnapshotRefs`, `SnapshotVerb.delta` ; `agent_may_target` (exception `extension reload`) ; `EngineFetch.intercepts` ; `upload_paths` ; carte `workspace_access` (ConsentKind 10–19) qui écrit `browser_workspace_grants` ; CLI `tab show|current|switch|move`, `tab profile set|use-default|clone` sur les variantes déjà servies ; `browser_agent_log` ; `identity` | J12c |
| `Grants::revoke_profile` (R32) au focus et au remplissage d'un mot de passe ; `vault_id` d'un profil ; profil cible `ask`/`deny` seulement | J12e |
| Profil jetable « Aperçu » (sans cookies, réseau coupé) sur le même `Engines` (R21, Linux ; export PDF) | J12f |
| `spawn::isolated` pour les workers (aucune variable `NYRIS_*`), genre `PeerKind::Plugin` refusé par `may_answer` | J12h |
| `access::range_of` pour la garde de destination de `net::fetch` | J12i |
| `spawn::isolated` pour l'aide hors macOS ; `ConsentKind` 30–39 ; `consent_cards.rs` pour les cartes d'app ; `Status.computer_helper` (33) | J12j, J12k |
| `spawn::isolated` pour `idb`, `adb`, `emulator`, `scrcpy` ; `chunk` et la voie basse priorité pour les images d'émulateur (256 Kio) ; `ConsentKind` 40–49 ; `emulator_groups`, `emulator_leases`, `emulator_device_grants` | J12l |
| Branche « mobile à preuve humaine » de `may_answer` (si absente) ; bras de `link::scope::rule` des requêtes de J12 qu'un plan aurait omis ; `range_of` pour le préfiltre du mode SSH (R51) ; `browser_profiles.remote_route` ; `spawn::isolated` pour `ssh -D` ; `ConsentKind` 50–59 | J12m |
| Diffusion vers le téléphone par `Screencast::subscribe` et `StreamChunk` | J12n, J12o |
| Lignes de report vers J14 écrites par J12a T14 ; une colonne oubliée d'une table de J12 → `<table>_extra`, jamais une migration de plus | tous |

## Self-review

- **Couverture de la spec** (§ → tâche) : §3 numéros et grep → 1 ; `skip_debug` → 1 ; §5.2 découverte, version,
  lancement, snap/Flatpak → 6 ; processus, liste blanche, fd 3 et 4 → 3 ; `CreateProcessW` → 4 ; un moteur par profil,
  arrêt à 10 min, trois morts → 6 ; client CDP, R15 → 5 (taille de capture : 11) ; identité (agent sans
  `HeadlessChrome`) → 6, 8 ; R16 → 8 ; Memory Saver → 8 ; veille → 8 (côté démon ; l'appel est en J12b) ; §5.3 profils,
  R17, actions, `Preferences` → 6, 7 ; valeur des mots de passe → 11 (`snapshot`) ; R18 → J12b (bandeau) ; §5.4 table,
  préfiltre, `range_of`, R19, R20, `setBlockedURLs`, permissions → 9 ; téléchargements, téléversements → 10 ;
  presse-papiers → J12b, J12c ; §5.5 image côté démon, trames de 256 Kio, priorité des terminaux, accusés → 11 ; le
  reste de §5.5 → J12b ; §5.7 cible, espace, session d'agent, consentement → 7, 8, 11 ; `snapshot`, `screenshot`,
  captures par flux → 11, 12 ; journal → 8, 11 ; les autres verbes → J12c ; §5.23 l. 728–730, 732 → 3, 4, 13 ; l. 727,
  729 (clavier) → J12j ; §5.24 cartes, texte des cartes, `ConsentAnswer` → 7 ; §5.25 codes de J12a → 1 ; §5.26 → 2 ;
  §5.27 bloc J12a → 1 ; §5.29 lancement → 6, mémoire → 13, repos → 6, 14 ; §5.31 → 2, 3, 9, 11, 14 ; §6 tests de J12a :
  découverte (`version_gate_141_142`), dossiers par défaut, arguments, tramage, `range_of`, table, noms de
  téléchargement → 5, 6, 9, 10 ; `profile_create_human_is_ask`, `profile_create_agent_is_allow`,
  `agent_cannot_set_access`, `consent_answer_desktop_only` → 7 ; `browser_privileged_target_refused` → 11 (J12c l'étend
  à ses verbes) ; `browser_loopback_pivot`, `browser_rebind_blanks_page`, `port_card_exit_3` → 9 ;
  `download_never_opened` → 10 ; `children_inherit_no_fds` → 13 ; `no_secret_in_logs` → 14 ; `two_tabs_stream` → 8 ;
  `screencast_ack_two_in_flight` → 11. Hors du plan, nommés : app (J12b), verbes d'agent (J12c), Design Mode (J12d),
  import et coffre (J12e), aperçu (J12f), etc.
- **Types** : `spawn::{isolated, IsolatedSpec, Inherit, StdioMode, env_whitelist, EnvPurpose, Os, pipe_pair, job}`
  (3, 4) repris par J12d, J12h, J12j, J12k, J12l, J12m ; `Cdp::{call, subscribe, attach, browser_session}` (5) partout ;
  `Engines::{get, on_start, relaunch, snapshot, reset}` (6) par J12b, J12e, J12f ; `Actor`, `actor`, `workspace_of`,
  `require_drive`, `Grants` (7) par J12b, J12c, J12e ; `ConsentCards::{open, on_answer, answer}`, `CardSpec`,
  `escape_field`, `may_answer`, `consent_error` (7) par J12b, J12c, J12g, J12j, J12l, J12m ; `Tabs::{ensure_live,
  note_human_gesture, note_agent_action, active}`, `TabSession` (8) par J12b, J12c, J12d ; `access::{range_of, decide,
  PREFILTER, blocked_url_patterns, agent_may_target}`, `EngineFetch` (9) par J12b, J12c, J12i, J12m ;
  `upload_paths` (10) par J12b, J12c ; `Screencast`, `ViewSize`, `chunk`, `ConnHandle.bulk`, `SnapshotRefs` (11) par
  J12b, J12c, J12l, J12m, J12n, J12o. Messages : `ConsentCard`/`ConsentKind`/`ConsentChoice`, `BrowserAct`/
  `BrowserActResult` (champs 150–159 et 40–49), `StreamChunk`, `BrowserFrame`, `BrowserEngine` — noms du §5.27 ;
  l'élément de téléchargement est `BrowserDownloadItem` (la requête porte le nom `BrowserDownload`, §5.27).
- **Review Focus** : six scénarios, chacun avec ses tests dans la tâche nommée (9 ; 6 ; 5, 11 ; 3, 4, 6, 8, 13 ; 7,
  12 ; 7, 10, 11).
- **Proportion** : signatures, valeurs de la spec, tables SQL, assertions de tests ; aucun corps de fonction ; **14
  tâches**, comme la table du §7 après R58.
