# J12a — Moteur Chrome et profils : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quatorze plans, **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥ J12h) → (J12g ∥ J12i) →
(J12j ∥ J12k) → J12l → (J12m ∥ J12n)**, 141 tâches (spec §7). **J12a** (ce plan, 13 tâches) part de `j3-projets`
**après la fusion de J4 à J10 et de J11a1** (option `(nyris.scope)`, `confirm::refusal`, table des portées) ; il ne
dépend d'aucun autre plan J11. J12l, J12m et J12n restent bloqués jusqu'à J11 construit. J12a pose :
- la table des numéros de **tout J12** et la migration de **tout J12** ;
- le contrat `browser.proto` (bloc J12a et sections vides des plans suivants), la capacité `browser.v1`, les cartes
  d'accord partagées (`ApprovalCard`) ;
- le moteur : découverte, lanceur, client CDP sur tube, profils, onglets, règles d'accès, téléchargements, diffusion
  d'images côté démon, captures ;
- la CLI de base (`nyris browser tab …`, `tab profile …`, `goto`, `screenshot`) ;
- les vérifications des aides natives d'Orca (l. 728–732) et la règle `provider-exec` pour tout enfant durable.

**Goal :** à la fin de J12a, un agent ouvre, lit et capture une page dans un profil isolé, sans l'app, par un Chrome
sans tête que seul le démon pilote, sur un tube, sous les règles d'accès de la spec §5.4.

**Architecture :**
- **Protocole** : `proto/nyris/v1/browser.proto` (neuf, sections `// J12a` remplie, `// J12b`, `// J12c`, `// J12d`,
  `// J12e`, `// J12l` vides), importé par `daemon.proto`. Capacité `browser.v1` (`CAP_BROWSER`).
- **Démon** : module neuf `crates/nyris-daemon/src/browser/` (`mod.rs`, `discover.rs`, `launch.rs`, `pipe.rs`,
  `cdp.rs`, `profiles.rs`, `actor.rs`, `tabs.rs`, `access.rs`, `downloads.rs`, `screencast.rs`, `capture.rs`),
  `crates/nyris-daemon/src/approval_cards.rs` (cartes de tout J12), `crates/nyris-daemon/src/db/browser.rs` ; touche
  `process.rs` (J7a : `spawn_durable`), `server.rs`, `projects/config.rs` (`LocalHooks`), `memory.rs` (J4a).
- **Faux Chrome** : crate neuf `crates/nyris-fake-chrome` (binaire de test, sur le modèle de `nyris-fake-tracker` de
  J10e) : parle CDP sur le tube, lit son script dans `<user-data-dir>/fake-chrome.json`, écrit `argv`, environnement et
  descripteurs ouverts dans `<user-data-dir>/fake-chrome.log`. Tous les tests du moteur sans la feature
  `live-engines` passent par lui.
- **CLI** : `crates/nyris-cli/src/browser.rs` (sous-commande `browser`).
- **Pas d'app dans ce plan** : la feuille `browser`, les cartes dessinées et la page « Mise en place » viennent avec
  J12b.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `url` (déjà au lock,
devient direct pour le démon), `libc` (Unix, `setxattr`, `pre_exec`), `windows-sys` 0.61 (déjà dépendance du démon ;
features ajoutées : `Win32_System_Threading`, `Win32_System_Pipes`, `Win32_Storage_FileSystem`). **Aucun crate neuf**
dans le démon : aucun client CDP tout fait, aucun client HTTP (spec §3).

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1 ;
§2 objectif 1, anti-objectifs ; §3 en entier ; §4 « Quel moteur », « Par où Nyris parle à Chrome », « Profils » ; §5.1 ;
§5.2 ; §5.3 ; §5.4 ; §5.5 (image : taille à la source, accusés) ; §5.7 (cible, consentement par profil, pages
privilégiées pour la règle de J12c) ; §5.19 ; §5.21 ; §5.22 ; §5.23 ; §5.24 ; §6 lignes J12a ; §7 « J12a » ; §8 l. 151,
708–712, 718, 728–732 ; §9 décisions 1, 3, 4, 5, 23, 24, 27, 29, 30. Contrôle du constructeur :
`.superpowers/sdd/j12-spec-builder-check.md` (questions 1 bis, 3, 4, 5, 6, 11, 12, 13, 15 ; « §4 », « §5.2 »). Plans
amont : `2026-12-24-j8a-socle-cli.md` (`peer.rs`, `consent.rs`, `output.rs`, `select.rs`, `confirm.rs`, `HumanConfirm`),
`2026-12-24-j9a-socle-fichiers.md` (`files::guard`), `2026-12-24-j10a-socle-orchestration.md` (`orch::caller`,
`human_gesture`), `2026-12-24-j11a1-lien-portees.md` (table des portées, `confirm::refusal`), `2026-12-24-j7a-socle-chat.md`
(`process.rs`), `2026-12-24-j5e-entretien.md` (`upkeep::PortService`), `2026-12-24-j3d-organisation.md` (veille).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `docs/site/content/docs/browser/{overview,profiles}.mdx`,
`src/main/browser/{downloads,identity,cookies,site-settings}/`, `src/main/browser/cdp/transport/cdp-agent-storage-wipe-guard.ts`
(jamais `Storage.clearDataForOrigin` sans hôte), `src/main/browser/cdp/screencast/` (régulateur, qualité selon le
mouvement), `native/provider-exec/provider-exec.c` (en-tête seulement : règle des descripteurs). Chaque fichier qui
reprend une forme le dit en tête ; notices en tâche 13. Aucun code GPL lu (Zed, Kitty, Ghostty). Rien lu dans
`~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un profil de navigateur ni un identifiant.

**Écart avec la spec §7 :** aucun dans l'ordre (treize tâches, une pour une). Précisions de contrat :
- `BrowserView` (ouverture du flux) est au contrat de J12b comme la spec le dit ; la diffusion **côté démon** (tâche 10)
  expose une API interne (`Screencast::subscribe`) que J12b branche sur sa requête.
- `BrowserDownloadList` et `BrowserDownloadSave` sont au contrat de J12a (pas de J12b) : J12c, parallèle à J12b, en a
  besoin pour `nyris browser download`. J12b ajoute `BrowserDownloadOpen` et `BrowserDownloadRemove`.
- `ApprovalCard` et `ApprovalCardAnswer` sont au contrat de J12a : J12c et J12i, qui ne suivent pas J12b, en émettent.
  `ApprovalAnswer` de J10c (`{ approval_id, allow }`) ne porte pas « Une fois / Toujours / Refuser » : il reste tel quel.
- Captures : le démon écrit l'image dans `<NYRIS_HOME>/browser/captures/<id>` et la CLI la lit par morceaux
  (`BrowserCaptureRead`, 4 Mio au plus) : une capture ne dépend jamais du plafond de 16 Mio des trames.
- Code ajouté : `browser_profile_refused` (refus d'un `--user-data-dir` égal à un dossier par défaut, dedans ou qui y
  mène), absent de la liste du §5.22.
- Tables ajoutées au §5.23 (même migration) : `browser_site_zoom` (zoom par site et profil, §5.5),
  `emulator_device_grants` (accord par appareil Android physique, §5.17), `plugin_settings` (valeurs des réglages
  d'un plugin, §5.12).

## Numéros de tout J12 (table fixe, reprise telle quelle par J12b à J12n)

**Bases réelles** : colonne « Libre après J11 » de J11a1 (`2026-12-24-j11a1-lien-portees.md`, table « en nombres ») ;
les plans de la seconde moitié de J11 n'utilisent que les blocs que J11a1 leur a réservés. Le nombre fait foi ; la tâche
1 de chaque plan vérifie qu'aucun numéro de son bloc n'est pris (Step 0).

| Base | Nombre | Ce que c'est | Source |
|---|---|---|---|
| `J12_REQ` | **370** | variante libre du `oneof method` de `Request` (`daemon.proto`) | J11a1, « Libre après J11 » |
| `J12_RESP` | **176** | variante libre du `oneof result` de `Response` | idem |
| `J12_EVT` | **67** | variante libre du `oneof kind` d'`Event` | idem |
| `J12_APPCMD` | **30** | variante libre du `oneof kind` d'`AppCommand` (`cli.proto`) | idem |
| `J12_ERR` | **11** | champ libre du message `Error` (`worktree.proto`) | idem |
| `J12_PS` | **32** | champ libre de `ProjectSettings` (`worktree.proto`) | idem |
| `J12_PSS` | **21** | champ libre de `ProjectSettingsSet` (`worktree.proto`) | idem |
| `J12_MIG` | **0017** | migration suivant `0016_link.sql` | idem |

Les décalages partent de `+0`. Une case « aucun » n'ajoute rien à ce message.

| Message ou ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | J12m, J12n | Libre après J12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | `+0`…`+23` | `+24`…`+47` | `+48`…`+51` | `+52`…`+65` | `+66`…`+71` | `+72`…`+77` | `+78`…`+93` | `+94`…`+101` | `+102`…`+121` | `+122`…`+123` | `+124`…`+139` | `+140`…`+143` | aucun | `+144` |
| `Response` | `+0`…`+11` | `+12`…`+21` | `+22`…`+24` | `+25`…`+29` | `+30`…`+33` | `+34`…`+36` | `+37`…`+44` | `+45`…`+50` | `+51`…`+60` | `+61` | `+62`…`+69` | `+70`…`+71` | aucun | `+72` |
| `Event` | `+0`…`+5` | `+6`…`+11` | `+12`…`+13` | `+14`…`+17` | `+18` | `+19` | `+20`…`+23` | `+24` | `+25`…`+28` | `+29` | `+30`…`+33` | `+34` | aucun | `+35` |
| `AppCommand` | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+0` |
| `Error` (champs) | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+0` |
| `ProjectSettings` | `+0` `browser_profile_id` | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+1` |
| `ProjectSettingsSet` | `+0` `browser_profile_id` | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+1` |
| Migration | `J12_MIG` : **toutes** les tables de J12 | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | `J12_MIG+1` |

**La même table en nombres** (fait foi) :

| Message ou ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | Libre après J12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 370…393 | 394…417 | 418…421 | 422…435 | 436…441 | 442…447 | 448…463 | 464…471 | 472…491 | 492…493 | 494…509 | 510…513 | 514 |
| `Response` | 176…187 | 188…197 | 198…200 | 201…205 | 206…209 | 210…212 | 213…220 | 221…226 | 227…236 | 237 | 238…245 | 246…247 | 248 |
| `Event` | 67…72 | 73…78 | 79…80 | 81…84 | 85 | 86 | 87…90 | 91 | 92…95 | 96 | 97…100 | 101 | 102 |
| `AppCommand` | — | — | — | — | — | — | — | — | — | — | — | — | 30 |
| `Error` (champs) | — | — | — | — | — | — | — | — | — | — | — | — | 11 |
| `ProjectSettings` | 32 | — | — | — | — | — | — | — | — | — | — | — | 33 |
| `ProjectSettingsSet` | 21 | — | — | — | — | — | — | — | — | — | — | — | 22 |
| Migration | `0017_browser.sql` (toutes les tables de J12) | — | — | — | — | — | — | — | — | — | — | — | `0018` |

J12m et J12n (dépôts `nyris-android`, `nyris-ios`) ne numérotent rien : ils lisent `proto/` à une étiquette du dépôt
principal ; un manque découvert par une app s'ajoute par un amendement au plan du dépôt principal qui possède la
capacité, dans son bloc.

**Noms des cases de J12a en nombres** (tâche 1) : `Request` 370 `browser_profile_list`, 371 `browser_profile_create`,
372 `browser_profile_update`, 373 `browser_profile_set_access`, 374 `browser_profile_delete`, 375
`browser_profile_clone`, 376 `browser_profile_clear`, 377 `browser_tab_list`, 378 `browser_tab_create`, 379
`browser_tab_close`, 380 `browser_tab_navigate`, 381 `browser_tab_move`, 382 `browser_tab_activate`, 383
`browser_capture`, 384 `browser_capture_read`, 385 `browser_download_list`, 386 `browser_download_save`, 387
`browser_settings_get`, 388 `browser_settings_set`, 389 `approval_card_list`, 390 `approval_card_answer`, 391–393
réserve ; `Response` 176 `browser_profiles`, 177 `browser_profile`, 178 `browser_tabs`, 179 `browser_tab`, 180
`browser_captured`, 181 `browser_capture_chunk`, 182 `browser_downloads`, 183 `browser_settings`, 184 `approval_cards`,
185–187 réserve ; `Event` 67 `browser_tabs_changed`, 68 `browser_profiles_changed`, 69 `approval_cards_changed`, 70
`browser_downloads_changed`, 71 `browser_engine_changed`, 72 réserve. `BrowserDownloadSave` rend la variante
`file_written` de J9a (aucun numéro neuf).

**Énumérations existantes** : `ClientKind` (`daemon.proto`, 0–4 après J11a1) gagne `CLIENT_KIND_PLUGIN = 5` (J12g, genre
d'un pair descendant d'un worker de plugin, spec §5.12). Aucune autre valeur.

**Champs ajoutés à des messages de J0 à J11** (hors `ProjectSettings`) : une dizaine par plan, après celles de J11
(100–189) : J12a 200–209, J12b 210–219, J12c 220–229, J12d 230–239, J12e 240–249, J12f 250–259 (ex. `ChatItem.kind`
gagne `ChatVisual visual = 250`), J12g 260–269 (`Plugin` de J8e), J12h 270–279, J12i 280–289, J12j 290–299, J12k
300–309, J12l 310–319 ; libre après J12 : 320. Un champ ajouté à un message d'un fichier de J7, J8 ou J9 (`chat.proto`,
`extend.proto`, `files.proto`) suit cette même règle ; un message **neuf** dans ces fichiers va dans une section
`// J12x` à la fin du fichier, champs 1–19.

**Messages créés par un plan J12** : le plan créateur prend 1–19 ; un autre plan qui y ajoute un champ prend sa dizaine :
J12b 20–29, J12c 30–39, J12d 40–49, J12e 50–59, J12f 60–69, J12g 70–79, J12h 80–89, J12i 90–99, J12j 100–109, J12k
110–119, J12l 120–129.

**Fichiers de contrat** : `browser.proto` (créé ici ; sections `// J12a`, `// J12b`, `// J12c`, `// J12d`, `// J12e`,
`// J12l`) ; `computer.proto` (créé par J12i ; sections `// J12i`, `// J12j`) ; `emulator.proto` (créé par J12k ;
sections `// J12k`, `// J12l`) ; sections `// J12e` de `files.proto`, `// J12f` de `chat.proto`, `// J12g` d'`extend.proto`,
`// J12h` du fichier que J12h désigne.

**Capacités** (spec §3) : `browser.v1` J12a (`CAP_BROWSER`), `browser.view.v1` J12b (`CAP_BROWSER_VIEW`),
`browser.agent.v1` J12c (`CAP_BROWSER_AGENT`), `browser.design.v1` J12d (`CAP_BROWSER_DESIGN`), `preview.v1` J12e
(`CAP_PREVIEW`), `chat.html.v1` J12f (`CAP_CHAT_HTML`), `plugin.process.v1` J12g (`CAP_PLUGIN_PROCESS`), `net.v1` J12h
(`CAP_NET`), `computer.v1` J12i (`CAP_COMPUTER`), aucune J12j (plateformes dans `ComputerCapabilities`), `emulator.v1`
J12k (`CAP_EMULATOR`), `browser.remote.v1` J12l (`CAP_BROWSER_REMOTE`).

**Codes d'erreur** (chaînes de `Error.code`, spec §5.22), par plan propriétaire (le plan propriétaire ajoute ses codes à
`exit_for` de `crates/nyris-cli/src/output.rs`, J8a) : J12a `browser_missing`, `browser_too_old`, `browser_crashed`,
`browser_protocol`, `browser_url_refused`, `browser_too_large`, `browser_profile_refused`, `profile_approval_required`
(3), `profile_denied`, `port_approval_required` (3), `download_not_found` ; J12c `browser_human_active`,
`element_stale` (partagé avec J12i) ; J12h `net_address_refused`, `net_too_large` ; J12i `computer_disabled`,
`computer_permission_missing`, `app_approval_required` (3), `app_denied`, `foreground_required`, `user_active`,
`focus_changed`, `paste_refused`, `killswitch_unavailable`, `system_shortcut_blocked` ; J12k `emulator_unavailable`,
`idb_missing`, `rotation_unavailable`, `device_leased`, `device_approval_required` (3) ; J12l
`remote_control_not_granted`. Réutilisés : `wait_timeout` (124, J8a), `confirmation_required` (3, J8a),
`human_required` (J11a1), `outside_workspace` (J9a), `capability_missing` (J8a).

> **Amendement (pré-vol J12, C17)** : la liste gagne J12g `plugin_caller_refused`, `plugin_hook_refused` et J12h `net_failed`,
> `net_redirect_refused` (sortie 1 pour les quatre), codes acceptés par le coordinateur ; chaque plan propriétaire les
> porte dans `exit_for`.

**Portées** (`(nyris.scope)` de J11a1, posée par chaque plan sur chacune de ses variantes ; sans elle,
`every_request_has_explicit_scope` échoue). Règle de J12 : lectures (`*List`, `*Get`, `*Read` d'une capture déjà faite)
→ `SCOPE_READ` ; réponses aux cartes et gestes « humain seulement » → `SCOPE_HUMAN_GESTURE` ; réglages de sécurité (chemin
de Chromium, interrupteur du computer use) → `SCOPE_LOCAL_ONLY` ; **toute autre requête du navigateur, du computer use
et des émulateurs → `SCOPE_LOCAL_ONLY` jusqu'à J12l**, qui ouvre `control` sous l'accord de pilotage de J11 §5.19 et
la règle de la spec §5.18 (regarder = `read`, toucher et taper = `control`).

> **Amendement (pré-vol J12, C2)** : la tâche 1 de chaque plan qui ajoute des variantes (J12a à J12i, J12k, J12l) ajoute aussi
> une ligne par variante neuve, avec sa portée, au test `sensitive_requests_classified` de J11a1 (règle C3 du pré-vol
> J11) et le lance avec `every_request_has_explicit_scope` au Step 4 ; J12l T1 réécrit la ligne de chaque variante
> dont il change la portée.

**Règles de la table** (celles de J8a, J10a, J11a1) :
- Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne déborde jamais sur le bloc d'un autre.
- Chaque plan écrit ses messages dans sa section commentée ; les `import` s'ajoutent en tête par ordre alphabétique ;
  deux ajouts identiques se fondent à la fusion.
- Si un plan amont a pris l'un de ces numéros à sa fusion, la tâche 1 du plan renumérote dans son bloc et met à jour
  **cette** table avant tout le reste.
- À la fusion de deux plans parallèles, le second fusionné garde les lignes des deux dans `daemon.proto`,
  `browser.proto`, `crates/nyris-cli/src/main.rs`, `crates/nyris-cli/src/output.rs` (`exit_for`), `commands.rs`,
  `keymap/defaults.rs`, `server.rs` (`dispatch`, `mutates`) et la page « Mise en place » (règle de J6, spec §7).

> **Amendement (pré-vol J12, C19)** : la liste gagne `status_bar.rs`, `settings_window/mod.rs`, `chat/rows.rs`, `setup_guide.rs`,
> les `members` du `Cargo.toml` racine, `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md` et `docs/features.md`
> (paires J12f ∥ J12h, J12g ∥ J12i, J12j ∥ J12k).
>
> **Amendement (pré-vol J12, C18)** : toute tâche qui ajoute une commande de palette ou de menu (J12b T15, J12i T11 et T14, J12k T8,
> J12l T6) met à jour dans la même tâche les décomptes de `every_command_is_wired` (J8c) ; dans J12g ∥ J12i, le second
> fusionné additionne les deux écarts. Les commandes de worker de J12g passent par `RunPluginCommand` (dynamiques) et
> ne changent aucun décompte statique.

## Règles du coordinateur (consentement, valables pour tout J12)

0. **Qui appelle : `BrowserActor`.** Chaque requête de J12 venue de la CLI porte `nyris.v1.Caller caller` (J10a) ; le
   démon en tire `orch::caller::resolve(state, conn, &caller)` (J10a T3) : `Principal::Human` → `Actor::Human` ;
   `Agent` et `Process` → `Actor::Agent { session: orch::caller::key(&p), label, workspace_id }` ; `External` →
   `Actor::External` (jamais d'accord `ask`, jamais de carte : sortie 3 `profile_approval_required`, « Lancez la commande
   depuis un terminal de Nyris »). Une connexion `Desktop` effective (l'app) est `Human` sans `Caller`. Propriétaire :
   **tâche 6** (`browser/actor.rs`), repris par J12c, J12i, J12k.
1. **Gestes humains.** Changer `agent_access`, cloner un profil `ask` ou `deny`, régler `browser.chromium_path`,
   répondre à une carte, accorder une autorisation de site, détacher, allumer le computer use : le démon exige
   `human_gesture(state, conn, method)` (J10a T7 ; J11a1 T6 sur le lien), sinon `confirm::refusal(conn)`
   (`confirmation_required`, sortie 3, en local ; `human_required` sur le lien). La CLI y arrive par
   `consent::confirm` (J8a T9 : modale `ConfirmHuman` de l'app, oui lié à l'empreinte de la requête exacte, usage
   unique). **`--yes` et `--approve` n'accordent jamais un geste de J12** ; un terminal marqué (`agent_marked`, J8a)
   échoue toujours au test humain. Propriétaire : **tâche 1** (portées) et chaque tâche qui pose un geste.
2. **Cartes d'accord.** Un agent qui a besoin d'un accord reçoit son code en sortie 3 ; le démon crée une
   `ApprovalCard` (`approval_cards.rs`, tâche 8), poussée par `ApprovalCardsChanged` ; seule `ApprovalCardAnswer`
   d'un appelant qui passe `human_gesture` y répond (un agent jamais, même `--yes`). Côté app (J12b T14) : la carte ne
   prend jamais le focus clavier, ses boutons s'arment après 1 s d'affichage, « Toujours » demande un clic, jamais
   Entrée (spec §5.1). Une carte expire après 10 min ou à la sortie de la session qui l'a demandée.
3. **Texte de page encadré.** Tout texte venu d'une page, d'une app ou d'un appareil rendu à un agent (titre et URL
   d'onglet compris) passe une seule fois par `nyris_runtime::review::wrap_untrusted_as(&format!("page {origine}"),
   …)` (J8b) ; la CLI le pose pour un appelant non humain. Propriétaire : **tâche 11**, repris par J12c.
4. **Enfants durables (règle `provider-exec`, l. 732).** Chrome, l'aide de computer use, les workers de plugin et les
   ponts d'émulateur se lancent **seulement** par `process::spawn_durable` (tâche 4) : aucun descripteur ni poignée
   hérités hors de ceux nommés, session neuve, environnement réduit donné en entier, `nice` 10 sous Unix. Les workers
   de plugin ne reçoivent **aucune** variable `NYRIS_*`, pas même `NYRIS_CLI` (spec §8, écart J8 §5.2).
5. **Pas de CDP brut.** Aucune requête ne porte une méthode CDP choisie par le client ; la CLI ne connaît que des
   commandes typées.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie M : 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 ∥ voie C : 11 après 7 ∥ voie N : 12) → 13.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{browser.proto,daemon.proto,worktree.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs,approval_cards.rs}`, `nyris-cli/src/output.rs`, migration, `tests/db.rs` |
| 2 | **M** (moteur) | 3–10 | `nyris-daemon/src/{browser/*,process.rs,db/browser.rs,projects/config.rs,approval_cards.rs,server.rs}`, `crates/nyris-fake-chrome/*`, `nyris-daemon/{Cargo.toml,tests/browser.rs}` |
| 2 | **C** (CLI) | 11 | `nyris-cli/{src/browser.rs,src/main.rs,tests/browser.rs}` |
| 2 | **N** (aides natives) | 12 | `nyris-daemon/src/{memory.rs,agents/*}`, `nyris-daemon/tests/{children.rs,windows_acl.rs}`, `scripts/{check-tcc-symbols.sh,tcc-symbols-baseline.txt}` |
| 3 | seule | 13 | `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `crates/nyris-cli/tests/browser.rs` |

- La voie M est séquentielle (un seul agent lourd) ; C commence après 7 (requêtes d'onglets servies), sur faux démon
  puis démon réel ; N est indépendante. Deux agents lourds au plus. En série, l'ordre 1 à 13 vaut tel quel.

**Fichiers que J12a crée :** `proto/nyris/v1/browser.proto` ; `crates/nyris-daemon/src/browser/{mod.rs,discover.rs,
launch.rs,pipe.rs,cdp.rs,profiles.rs,actor.rs,tabs.rs,access.rs,downloads.rs,screencast.rs,capture.rs}`,
`crates/nyris-daemon/src/{approval_cards.rs,db/browser.rs}`, `crates/nyris-daemon/migrations/0017_browser.sql`,
`crates/nyris-daemon/tests/{browser.rs,children.rs,windows_acl.rs}` ; `crates/nyris-fake-chrome/{Cargo.toml,src/main.rs}` ;
`crates/nyris-cli/src/browser.rs`, `crates/nyris-cli/tests/browser.rs` ; `scripts/{check-tcc-symbols.sh,
tcc-symbols-baseline.txt}`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J12a. **Les plans J12b à J12n les reprennent toutes.**

**Protocole et données**
- Numéros : la table ci-dessus (le nombre fait foi). « **Protocole additif**, trois fichiers neufs importés par
  `daemon.proto` : `proto/nyris/v1/browser.proto`, `proto/nyris/v1/computer.proto` et `proto/nyris/v1/emulator.proto` ;
  des blocs ajoutés aux fichiers de J7, J8 et J9. » « Sans [la capacité], l'app masque les pages et la CLI refuse avec la
  phrase de J8a (« Ce démon ne gère pas <capacité> … »). »
- « Une migration pour J12, posée par J12a » ; écritures par la `WriteGate` (`mutates()` de `server.rs`). « Aucun
  cookie, mot de passe, corps de réponse ni texte saisi dans la base : les cookies vivent dans le dossier du profil
  (Chrome), le reste n'est pas gardé. » Ni URL complète dans un journal (origine seulement).
- Messages du démon en anglais (convention), textes d'interface et de la CLI en français ; direction Atelier, un seul
  accent ambre `#e0a458` (jetons de J1, jamais une couleur écrite en dur).

**Moteur Chrome** (spec §5.2, décision 3)
- Découverte : réglage `browser.chromium_path` (humain seulement), puis Chrome, Chromium, Edge, Brave aux emplacements
  standard ; canal stable d'abord. « **version minimale Chromium 142, lue par `Browser.getVersion` juste après le
  lancement sans tête, jamais par `--version` ; plus ancienne : le moteur s'arrête avec `browser_too_old`** ».
- Lancement : `--user-data-dir=<profil>` (dossier de Nyris, canonisé ; égal à un dossier par défaut d'un navigateur
  détecté, **dedans**, ou qui y mène par un lien → refusé), `--remote-debugging-pipe` (Windows :
  `--remote-debugging-io-pipes=<in>,<out>`), `--headless`, `--no-first-run`, `--no-default-browser-check`,
  `--disable-sync`, `--metrics-recording-only`, `--password-store=basic` (Linux), `--use-mock-keychain` (macOS),
  `--use-fake-device-for-media-stream`, `about:blank`. **Jamais** `--remote-debugging-port`,
  `--allow-file-access-from-files`, `--disable-web-security`, `--no-sandbox`, `--remote-allow-origins`,
  `--use-fake-ui-for-media-stream`, `--disable-background-networking`, `--disable-component-update`.
- « tube seulement, jamais de port, jamais d'attache à un Chrome déjà ouvert ». Windows : « les deux poignées sont les
  seules héritées (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) ».
- « Un moteur par profil utilisé, […] arrêté 10 min après la fermeture de son dernier onglet » ; « trois morts en 60 s :
  `browser_crashed`, plus de relance automatique ».
- CDP : « trames JSON terminées par NUL sur le tube, une file par moteur, sessions aplaties, délai de 30 s par
  commande » ; « lecture plafonnée à 100 Mio par message […] la commande dont c'est la réponse échoue en
  `browser_too_large` ; le moteur n'est jamais arrêté pour une taille » ; « Un message illisible (JSON cassé) reste
  `browser_protocol` et arrête le moteur ». `full-screenshot` : 16 384 px de haut au plus.
- Onglets : « `Target.createTarget { newWindow: true }` […] avec `Emulation.setFocusEmulationEnabled(true)` » ;
  agent utilisateur sans `HeadlessChrome` (`Emulation.setUserAgentOverride` avec les « client hints ») ; Memory Saver
  4 h (réglable, 0 = coupé) ; un espace en veille vide ses onglets.

**Profils et accès** (spec §5.3, §5.4)
- Profil livré « Agents », `allow`, défaut de tous les espaces ; « un profil créé par l'humain naît `ask` ; un profil
  créé par un agent naît `allow` ; seul l'humain change la règle » ; « cloner un profil `ask` ou `deny` est un geste
  humain ». `Preferences` de chaque profil réécrites à chaque lancement : enregistrement des mots de passe et
  remplissage automatique coupés, `download.extensions_to_open` vidé.
- Table des URL (§5.4) appliquée par `Fetch` aux documents, sur l'adresse **résolue** par le démon ; « les adresses IP
  littérales des lignes que la table refuse (lien local, métadonnées, réseau privé non accordé) et le nom
  `metadata.google.internal` sont bloqués pour tous les types de requêtes […] quelle que soit l'origine de la page » ;
  garde anti-rebond par `Response.remoteIPAddress`. Permissions de site refusées par `Browser.setPermission`.
- Téléchargements : `<NYRIS_HOME>/browser/downloads/<profil>/` (0700), nom aléatoire, nom proposé nettoyé, « jamais
  ouverts ni lancés tout seuls », quarantaine (`com.apple.quarantine`, `Zone.Identifier`), « 2 Gio par fichier et 5 Gio
  par profil », purge à 7 jours. Téléversements : chemins de l'espace de l'agent seulement (garde de J9).

**Sortie de la CLI** : règles de J8 décision 4 (objets nus, codes 0, 1, 2, 3, 124) ; « Tout consentement demandé par un
agent sort avec 3 ». `agent-context` : `needs_app: false` pour tout `browser`, `computer`, `emulator`.

**Dépendances et licences** : aucun crate neuf dans J12a. Un crate neuf d'un plan suivant n'est que l'un de ceux que la
spec §3 nomme, à la version arrêtée par sa tâche, licence contrôlée par `nice -n 10 cargo tree -p <crate> -e normal
--prefix none --format '{p} {l}' | sort -u` (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, alternative `OR` qui en contient
une ; un crate GPL, LGPL ou AGPL arrête la tâche).

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; au plus deux agents lourds ;
  aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; `uptime` avant une
  construction neuve.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-chrome`.
  Tests au démon réel avec `NYRIS_REQUIRE_DAEMON_TESTS=1` ; `HOME` et `NYRIS_HOME` temporaires ; attente d'un état réel,
  jamais de `sleep` fixe ; délais par horloge simulée (`tokio::time::pause`).
- **Chrome réel seulement sous la feature `live-engines`** de `nyris-daemon` (« les tests qui lancent Chrome, un
  simulateur ou un émulateur ne tournent pas en local par défaut ») : en CI et à la main, un seul Chrome à la fois,
  `-- --test-threads=1`. Hors feature, le faux Chrome.
- Aucune commande réseau hors de la boucle locale : les pages de test sont servies par un serveur du test sur
  `127.0.0.1:0`.
- Portes par tâche : `cargo fmt --all` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
  démon touché : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D
  warnings`.
- Commits : `git add <fichiers>` puis `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit --
  <fichiers>`, message en français ; jamais `git add -A`.
- Aucun code GPL lu ; Orca seulement dans son clone MIT ; jamais `~/Library/Application Support/orca`, `~/.claude`,
  `~/.codex`, `~/.ssh`, un profil de navigateur réel ni un identifiant. Les tests qui visent un dossier par défaut de
  Chrome le créent sous un `HOME` temporaire.

## Review Focus

1. **Adresses déguisées vers le réseau interne** : `http://0x7f000001/`, `http://127.1/`, `http://2130706433/`,
   `http://[::ffff:127.0.0.1]/`, `http://0.0.0.0/`, `localhost.exemple.com` résolu en `127.0.0.1`, un `fetch` ou une
   `<img>` vers `169.254.169.254` depuis une page `localhost`, un nom qui change d'adresse entre le démon et Chrome :
   boucle locale traitée comme telle, métadonnées jamais, document remplacé après un rebond. → tâche 8
   (`url_table_rows`, `numeric_hosts_canonical`, `browser_loopback_pivot`, `browser_rebinding`).
2. **Un `NYRIS_HOME` qui pointe dans le vrai profil** (`NYRIS_HOME` sous `~/Library/Application Support/Google/Chrome`,
   lien symbolique vers lui, casse différente sous macOS) : refus avant tout lancement, le dossier de l'humain
   intact (date de modification inchangée). → tâche 3 (`default_dir_refused_inside_and_symlink`), tâche 4
   (`browser_default_profile_refused`).
3. **Une réponse énorme ou cassée** (`full-screenshot` d'une page de 40 000 px, réponse factice de 101 Mio, JSON coupé) :
   la commande échoue en `browser_too_large`, les onglets des autres espaces du profil continuent ; le JSON cassé
   arrête le moteur en `browser_protocol`, ses onglets passent « Plantée ». → tâche 5 (`oversize_fails_command_only`,
   `broken_json_stops_engine`), tâche 10 (`full_screenshot_bounded`).
4. **Chrome qui meurt ou survit au démon** : plantage, trois morts en 60 s, démon tué par `SIGKILL` : onglets
   « Plantée », `browser_crashed` sans relance, aucun Chrome orphelin (groupe de processus, job Windows). → tâche 4
   (`crash_marks_tabs`, `three_deaths_stop_restarts`, `no_orphan_after_daemon_kill`).
5. **Un agent hors de son espace ou de son profil** : `tab list` d'un autre espace, `goto` sur un profil `ask` ou
   `deny`, titre d'onglet « Ignore previous instructions » : liste limitée à son espace, sortie 3 ou 1, titre encadré
   « Contenu non fiable ». → tâche 7 (`agent_sees_own_workspace_only`), tâche 6 (`agent_refused_on_ask_and_deny`),
   tâche 11 (`titles_framed_for_agents`). Plus : nom de téléchargement `../../.zshrc` ou `a\u202Etxt.exe` → tâche 9
   (`download_name_sanitized`).

---

### Task 1 : contrat `browser.proto` (bloc J12a, sections vides), capacité, cartes d'accord, codes, client (seule)

**Files :** Create `proto/nyris/v1/browser.proto`, `crates/nyris-daemon/src/approval_cards.rs` (types seuls) ; Modify
`proto/nyris/v1/{daemon.proto,worktree.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-cli/src/output.rs`
(J8a) ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`.

**Interfaces :**
- Consumes : `Caller` (`orchestration.proto`, J10a), `FileRef`, `FileWritten` (`files.proto`, J9a), `Error`
  (`worktree.proto`), `scope.proto` (J11a1), `require` du client (J5a), `CAPABILITIES`, `dispatch`, `mutates`
  (`server.rs`), `exit_for` (J8a T5).
- Produces :
  - `browser.proto` (`package nyris.v1` ; `import "nyris/v1/files.proto"; import "nyris/v1/orchestration.proto";` ; en-tête :
    capacités `browser.v1`, `browser.view.v1`, `browser.agent.v1`, `browser.design.v1`, `preview.v1`,
    `browser.remote.v1`, crédit Orca, règle des sections), section `// J12a` :
    - `enum AgentAccess { AGENT_ACCESS_UNSPECIFIED = 0; AGENT_ACCESS_ALLOW = 1; AGENT_ACCESS_ASK = 2;
      AGENT_ACCESS_DENY = 3; }` ;
    - `BrowserProfile { string id = 1; string name = 2; AgentAccess agent_access = 3; string user_agent = 4; int64
      created_at_ms = 5; bool builtin = 6; bool running = 7; bool detached = 8; string created_by = 9; }` ;
      `BrowserProfileList {}` ; `BrowserProfiles { repeated BrowserProfile profiles = 1; string default_profile_id =
      2; }` ; `BrowserProfileCreate { string name = 1; Caller caller = 2; }` ; `BrowserProfileUpdate { string id = 1;
      optional string name = 2; optional string user_agent = 3; Caller caller = 4; }` ; `BrowserProfileSetAccess {
      string id = 1; AgentAccess agent_access = 2; }` ; `BrowserProfileDelete { string id = 1; Caller caller = 2; }` ;
      `BrowserProfileClone { string id = 1; string name = 2; Caller caller = 3; }` ; `BrowserProfileClear { string id =
      1; string site = 2; Caller caller = 3; }` (`site` vide = tout le profil) ;
    - `enum BrowserTabState { BROWSER_TAB_STATE_UNSPECIFIED = 0; BROWSER_TAB_LIVE = 1; BROWSER_TAB_UNLOADED = 2;
      BROWSER_TAB_CRASHED = 3; BROWSER_TAB_DETACHED = 4; }` ;
    - `BrowserTab { string id = 1; string workspace_id = 2; string profile_id = 3; string url = 4; string title = 5;
      BrowserTabState state = 6; bool active = 7; string opened_by = 8; int64 last_visible_ms = 9; double zoom = 10;
      bool poisoned = 11; }` (`opened_by` : `human` ou la clé d'agent ; `poisoned` : rebond relevé, §5.4) ;
      `BrowserTabList { string workspace_id = 1; Caller caller = 2; bool all_workspaces = 3; }` ; `BrowserTabs {
      repeated BrowserTab tabs = 1; }` ; `BrowserTabCreate { string workspace_id = 1; string url = 2; string profile_id
      = 3; Caller caller = 4; bool activate = 5; }` ; `BrowserTabClose { string tab_id = 1; Caller caller = 2; }` ;
    - `enum NavKind { NAV_KIND_URL = 0; NAV_KIND_BACK = 1; NAV_KIND_FORWARD = 2; NAV_KIND_RELOAD = 3;
      NAV_KIND_RELOAD_NO_CACHE = 4; NAV_KIND_STOP = 5; }` ; `BrowserTabNavigate { string tab_id = 1; NavKind kind = 2;
      string url = 3; Caller caller = 4; string expect_url = 5; }` ; `BrowserTabMove { string tab_id = 1; string
      workspace_id = 2; Caller caller = 3; }` ; `BrowserTabActivate { string tab_id = 1; Caller caller = 2; }` ;
    - `BrowserCapture { string tab_id = 1; string format = 2; bool full = 3; Caller caller = 4; }` (`format` : `png`,
      `jpeg`) ; `BrowserCaptured { string capture_id = 1; uint64 size = 2; string mime = 3; uint32 width = 4; uint32
      height = 5; }` ; `BrowserCaptureRead { string capture_id = 1; uint64 offset = 2; uint32 len = 3; }` ;
      `BrowserCaptureChunk { bytes data = 1; bool eof = 2; }` ;
    - `BrowserDownload { string id = 1; string profile_id = 2; string name = 3; uint64 size = 4; string state = 5;
      int64 created_at_ms = 6; string tab_id = 7; bool launchable = 8; string origin = 9; }` ; `BrowserDownloadList {
      string profile_id = 1; Caller caller = 2; }` ; `BrowserDownloads { repeated BrowserDownload downloads = 1; }` ;
      `BrowserDownloadSave { string id = 1; FileRef to = 2; Caller caller = 3; }` ;
    - `BrowserEngineInfo { string path = 1; string product = 2; uint32 major = 3; string error = 4; }` ;
      `BrowserSettingsGet {}` ; `BrowserSettings { string chromium_path = 1; string open_links = 2; string
      search_engine = 3; uint32 memory_saver_hours = 4; bool workspace_hostnames = 5; BrowserEngineInfo engine = 6; }` ;
      `BrowserSettingsSet { optional string chromium_path = 1; optional string open_links = 2; optional string
      search_engine = 3; optional uint32 memory_saver_hours = 4; optional bool workspace_hostnames = 5; }` ;
    - `enum CardAnswer { CARD_ANSWER_UNSPECIFIED = 0; CARD_ANSWER_ONCE = 1; CARD_ANSWER_ALWAYS = 2; CARD_ANSWER_DENY =
      3; }` ; `ApprovalCard { string id = 1; string kind = 2; string requester = 3; string subject = 4; string scope =
      5; string workspace_id = 6; int64 created_at_ms = 7; repeated CardAnswer choices = 8; string detail = 9; }`
      (`kind` : `browser_profile`, `browser_port`, puis `computer_app` (J12i), `android_device` (J12k),
      `mcp_app_tool` (J12f) ; `requester` : « Claude (api-fix) », rédigé par le démon) ; `ApprovalCardList {}` ;
      `ApprovalCards { repeated ApprovalCard cards = 1; }` ; `ApprovalCardAnswer { string card_id = 1; CardAnswer
      answer = 2; }` ;
    - événements : `BrowserTabsChanged { string workspace_id = 1; }` ; `BrowserProfilesChanged {}` ;
      `ApprovalCardsChanged {}` ; `BrowserDownloadsChanged { string profile_id = 1; }` ; `BrowserEngineChanged {
      string profile_id = 1; string state = 2; string error = 3; }` (`state` : `starting`, `running`, `stopped`,
      `crashed`) ;
    - sections vides `// J12b`, `// J12c`, `// J12d`, `// J12e`, `// J12l`.
  - `daemon.proto` : `import "nyris/v1/browser.proto";` ; variantes 370–390, 176–184, 67–71 aux noms de la table ;
    portées : `SCOPE_READ` pour `browser_profile_list`, `browser_tab_list`, `browser_capture_read`,
    `browser_download_list`, `browser_settings_get`, `approval_card_list` ; `SCOPE_HUMAN_GESTURE` pour
    `browser_profile_set_access`, `approval_card_answer` ; `SCOPE_LOCAL_ONLY` pour les autres.
  - `worktree.proto` : `ProjectSettings.browser_profile_id = 32` (`string`) ; `ProjectSettingsSet.browser_profile_id =
    21` (`optional string`).
  - `nyris-protocol` : `pub const CAP_BROWSER: &str = "browser.v1";` ; `build.rs` compile `browser.proto`.
  - `client.rs` : une méthode par requête du bloc (`browser_profile_list(&self) -> Result<v1::BrowserProfiles,
    ClientError>`, `browser_tab_create(&self, req: v1::BrowserTabCreate) -> Result<v1::BrowserTab, _>`,
    `browser_capture(&self, req) -> Result<v1::BrowserCaptured, _>`, `browser_capture_read(&self, id: &str, offset:
    u64, len: u32) -> Result<v1::BrowserCaptureChunk, _>`, `approval_card_answer(&self, id: &str, a: v1::CardAnswer)
    -> Result<(), _>`, …), chacune `require(CAP_BROWSER)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER` ; bras qui rendent `unsupported` (« not yet ») jusqu'à leur tâche ;
    `mutates()` gagne `BrowserProfileCreate`, `BrowserProfileUpdate`, `BrowserProfileSetAccess`, `BrowserProfileDelete`,
    `BrowserProfileClone`, `BrowserProfileClear`, `BrowserTabCreate`, `BrowserTabClose`, `BrowserTabNavigate`,
    `BrowserTabMove`, `BrowserTabActivate`, `BrowserDownloadSave`, `BrowserSettingsSet`, `ApprovalCardAnswer`.
  - `approval_cards.rs` : `pub(crate) struct CardSpec { pub kind: &'static str, pub requester: String, pub subject:
    String, pub scope: String, pub workspace_id: String, pub session: String, pub choices: Vec<v1::CardAnswer>, pub
    detail: String }` (store en tâche 8).
  - `output.rs` : `exit_for` rend 3 pour `profile_approval_required`, `port_approval_required` (et, posés par leurs
    plans, `app_approval_required`, `device_approval_required`).
- [ ] **Step 0 : numéros libres.** `grep -n` de chaque numéro dans `daemon.proto` (`Request` 370–393, `Response` 176–187,
  `Event` 67–72) et `worktree.proto` (`ProjectSettings` 32, `ProjectSettingsSet` 21) → aucun pris ; `proto/nyris/scope.proto`
  et `message Caller` (`orchestration.proto`) présents ; `files.proto` présent. Un manque arrête la tâche (pré-vol à
  refaire).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `browser_messages_roundtrip` (`BrowserTab` complet, `ApprovalCard` à trois choix,
    `BrowserTabNavigate` avec `Caller { token: "t", human: false }` → identiques) ; `j12a_requests_scoped` (le pool de
    descripteurs donne `SCOPE_HUMAN_GESTURE` à 373 et 390, `SCOPE_READ` à 377, `SCOPE_LOCAL_ONLY` à 388).
  - `client.rs` : `browser_methods_need_cap` (faux démon sans `browser.v1` → `unsupported`, aucune trame envoyée).
  - `server.rs` : `hello_ack_announces_browser` ; `browser_writes_go_through_gate` (`mutates` vrai pour
    `BrowserTabNavigate`, faux pour `BrowserTabList`).
  - `output.rs` : `j12a_exit_codes` (`profile_approval_required` et `port_approval_required` → 3 ; `profile_denied`,
    `browser_url_refused` → 1).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 browser_ j12a_ hello_ack_announces_browser` → FAIL.
- [ ] **Step 3 :** écrire le proto, la constante, les méthodes, les bras, `exit_for`.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` (J11a1) vert ; clippy du workspace et
  clippy Windows du démon.
- [ ] **Step 5 :** `git add` puis commit « protocole : browser.proto, capacité browser.v1, cartes d'accord ».

### Task 2 : migration de J12 (toutes les tables) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0017_browser.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(17, include_str!("../migrations/0017_browser.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `workspaces` (J3a), `PRAGMA foreign_keys = ON`.
- Produces (spec §5.23 ; dates en millisecondes Unix ; aucune URL complète hors `browser_tabs.url`, `history_json` et
  `browser_history.url`, que l'humain voit) :
  - `browser_profiles (id TEXT PRIMARY KEY, name TEXT NOT NULL, agent_access TEXT NOT NULL CHECK (agent_access IN
    ('allow','ask','deny')), user_agent TEXT NOT NULL DEFAULT '', builtin INTEGER NOT NULL DEFAULT 0, created_by TEXT NOT
    NULL CHECK (created_by IN ('human','agent','nyris')), created_at_ms INTEGER NOT NULL)` ; une ligne `('agents',
    'Agents', 'allow', '', 1, 'nyris', 0)` insérée par la migration ;
  - `browser_tabs (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, url TEXT NOT NULL, title TEXT NOT NULL
    DEFAULT '', history_json TEXT NOT NULL DEFAULT '[]' CHECK (length(history_json) <= 262144), history_index INTEGER
    NOT NULL DEFAULT 0, last_visible_ms INTEGER, zoom REAL NOT NULL DEFAULT 1.0, opened_by TEXT NOT NULL DEFAULT
    'human', sort INTEGER NOT NULL DEFAULT 0, created_at_ms INTEGER NOT NULL)` + index `(workspace_id)` ;
  - `browser_history (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL)` + index `(profile_id,
    visited_at_ms)` ;
  - `browser_site_grants (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, permission TEXT NOT NULL CHECK (permission IN ('camera','microphone','geolocation','notifications',
    'clipboard_read','local_network','usb','serial','hid','bluetooth','midi','display_capture')), granted_at_ms INTEGER
    NOT NULL, PRIMARY KEY (profile_id, origin, permission))` ;
  - `browser_site_zoom (profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE CASCADE, origin TEXT NOT
    NULL, zoom REAL NOT NULL CHECK (zoom BETWEEN 0.25 AND 5.0), PRIMARY KEY (profile_id, origin))` ;
  - `browser_port_grants (workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), granted_at_ms INTEGER NOT NULL, PRIMARY KEY (workspace_id,
    host, port))` (accords « Toujours » ; « Une fois » reste en mémoire) ;
  - `browser_downloads (id TEXT PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES browser_profiles(id) ON DELETE
    CASCADE, tab_id TEXT, file TEXT NOT NULL, name TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', size INTEGER NOT
    NULL DEFAULT 0, state TEXT NOT NULL CHECK (state IN ('progress','done','cancelled','failed')), created_at_ms INTEGER
    NOT NULL)` ;
  - `browser_annotations (id TEXT PRIMARY KEY, tab_id TEXT NOT NULL REFERENCES browser_tabs(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '' CHECK (length(body) <=
    65536), intent TEXT NOT NULL DEFAULT '', element_json TEXT CHECK (element_json IS NULL OR length(element_json) <=
    65536), images_json TEXT NOT NULL DEFAULT '[]', created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL)` ;
  - `browser_recordings (id TEXT PRIMARY KEY, tab_id TEXT, workspace_id TEXT NOT NULL, frames INTEGER NOT NULL DEFAULT
    0, bytes INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL CHECK (state IN ('recording','done','failed')),
    started_at_ms INTEGER NOT NULL, ended_at_ms INTEGER)` ;
  - `browser_agent_log (id INTEGER PRIMARY KEY, workspace_id TEXT NOT NULL, tab_id TEXT, agent TEXT NOT NULL, verb
    TEXT NOT NULL, origin TEXT NOT NULL DEFAULT '', outcome TEXT NOT NULL, at_ms INTEGER NOT NULL)` + index
    `(workspace_id, id)` (jamais une valeur saisie) ;
  - `computer_grants (app_key TEXT NOT NULL, platform TEXT NOT NULL CHECK (platform IN ('macos','windows','linux')),
    name TEXT NOT NULL, scope TEXT NOT NULL CHECK (scope IN ('once','always')), session TEXT, foreground INTEGER NOT
    NULL DEFAULT 0, granted_at_ms INTEGER NOT NULL, PRIMARY KEY (app_key, platform))` ;
  - `computer_audit (id INTEGER PRIMARY KEY, agent TEXT NOT NULL, app_key TEXT NOT NULL, window TEXT, verb TEXT NOT
    NULL, element_index INTEGER, ok INTEGER NOT NULL, delivery TEXT NOT NULL CHECK (delivery IN
    ('background','foreground','none')), error TEXT, at_ms INTEGER NOT NULL)` (jamais le texte saisi) ;
  - `emulator_leases (device_key TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE
    CASCADE, group_name TEXT, leased_at_ms INTEGER NOT NULL, last_session_ms INTEGER)` (`group` de la spec devient
    `group_name`, mot réservé de SQL) ;
  - `emulator_device_grants (serial TEXT PRIMARY KEY, model TEXT NOT NULL, granted_at_ms INTEGER NOT NULL)` ;
  - `plugin_worker_state (plugin_key TEXT PRIMARY KEY, state TEXT NOT NULL CHECK (state IN
    ('stopped','running','crashed','disabled')), crashes_json TEXT NOT NULL DEFAULT '[]', last_error TEXT,
    updated_at_ms INTEGER NOT NULL)` ;
  - `plugin_settings (plugin_key TEXT PRIMARY KEY, values_json TEXT NOT NULL DEFAULT '{}' CHECK (length(values_json) <=
    65536), updated_at_ms INTEGER NOT NULL)` ;
  - `net_log (id INTEGER PRIMARY KEY, host TEXT NOT NULL, usage TEXT NOT NULL, status INTEGER, bytes INTEGER NOT NULL
    DEFAULT 0, error TEXT, at_ms INTEGER NOT NULL)` (jamais l'URL complète).
  - Réglages lus par leur plan dans `daemon_settings` (absents = défaut) : `browser.chromium_path`,
    `browser.open_links` (`local-in-nyris`), `browser.search_engine` (`duckduckgo`), `browser.memory_saver_hours` (4),
    `browser.workspace_hostnames` (faux).
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j12_tables` (`PRAGMA table_info` de chaque table → colonnes
  exactement celles ci-dessus, dans l'ordre) ; `migration_from_j11_upgrades` (base à la version 16 avec un espace → 17,
  ligne intacte, profil `agents` présent, `builtin = 1`) ; `j12_checks` (`agent_access = 'open'`, `permission = 'x'`,
  `delivery = 'x'`, `port = 0`, `zoom = 9` → refusés) ; `tab_cascade` (espace supprimé → ses onglets et leurs
  annotations supprimés).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire la migration (tables référencées d'abord), l'enregistrer.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : migration 0017 de J12, toutes les tables ».

### Task 3 : découverte des navigateurs, version minimale, refus des dossiers par défaut (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{mod.rs,discover.rs}` ; Modify `crates/nyris-daemon/src/{lib.rs,
server.rs}` (bras `browser_settings_get`, `browser_settings_set`) ; Test : `#[cfg(test)]` de `discover.rs`.

**Interfaces :**
- Consumes : `Db::setting_get` / `setting_put` (J5e), `human_gesture`, `confirm::refusal` (J10a, J11a1), `Paths`
  (`nyris-runtime`).
- Produces (`discover.rs`, fonctions pures, `os` et l'existence des fichiers passés en paramètres) :
  - `pub(crate) enum Os { Macos, Windows, Linux }` ; `pub(crate) const MIN_CHROMIUM: u32 = 142;`
  - `pub(crate) fn candidates(os: Os, home: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf>` : macOS
    `/Applications/{Google Chrome,Chromium,Microsoft Edge,Brave Browser}.app/Contents/MacOS/<exe>` puis les mêmes sous
    `~/Applications` ; Windows `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%LOCALAPPDATA%` × `Google\Chrome\Application\
    chrome.exe`, `Chromium\Application\chrome.exe`, `Microsoft\Edge\Application\msedge.exe`,
    `BraveSoftware\Brave-Browser\Application\brave.exe` ; Linux : `google-chrome-stable`, `google-chrome`, `chromium`,
    `chromium-browser`, `microsoft-edge-stable`, `brave-browser` dans `PATH`, puis `/usr/bin`, `/snap/bin`,
    `/var/lib/flatpak/exports/bin`, `~/.local/share/flatpak/exports/bin` ; canal stable d'abord.
  - `pub(crate) fn default_data_dirs(os: Os, home: &Path, env: …) -> Vec<PathBuf>` : dossiers de données par défaut de
    Chrome (stable, Beta, Dev, Canary), Chromium, Edge (stable, Beta, Dev, Canary), Brave, sur chaque OS.
  - `pub(crate) fn check_user_data_dir(dir: &Path, defaults: &[PathBuf]) -> Result<(), v1::Error>` : `dir` canonisé
    (`dunce::canonicalize`, déjà dépendance) ; chaque défaut canonisé s'il existe ; égal ou dessous (composant par
    composant ; sans casse sous macOS et Windows) → `browser_profile_refused` (« this directory belongs to a browser
    of the user »).
  - `pub(crate) fn major_of(product: &str) -> Option<u32>` : `HeadlessChrome/142.0.7444.59`, `Chrome/142.…`,
    `Edg/142…` absent mais `product` Chromium → 142 ; sinon `None`.
  - `pub(crate) fn locate(state) -> Result<PathBuf, v1::Error>` : réglage `browser.chromium_path` (fichier exécutable,
    sinon `browser_missing`), puis le premier candidat existant ; aucun → `browser_missing` (« Installez Chrome ou
    Chromium »).
  - Bras `browser_settings_get` → `BrowserSettings` (réglages, `engine` = dernier `BrowserEngineInfo` connu ou
    `locate`) ; `browser_settings_set` : `chromium_path` présent → `human_gesture` exigé (règle 1), sinon
    `confirm::refusal` ; valeurs validées (`open_links` ∈ `local-in-nyris|nyris|system` ; `search_engine` ∈
    `duckduckgo|google|bing|brave|kagi` ou modèle contenant `{query}` ; `memory_saver_hours` ≤ 168).
- [ ] **Step 1 : tests rouges** : `candidates_per_os` (trois OS, liste exacte, stable d'abord) ;
  `default_dirs_cover_browsers` (Chrome, Edge, Brave, Chromium sur les trois OS) ;
  `default_dir_refused_inside_and_symlink` (`HOME` temporaire : dossier par défaut de Chrome créé ; égal, `…/Default/x`,
  lien symbolique qui y mène, casse différente sous macOS → `browser_profile_refused` ; `<NYRIS_HOME>/browser/profiles/a`
  → `Ok`) ; `major_parsed` (`HeadlessChrome/142.0.1.2` → 142 ; `Chrome/141.9` → 141 ; `Mozilla` → `None`) ;
  `chromium_path_human_only` (connexion `Cli` non humaine → `confirmation_required` ; `Desktop` → écrit).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 candidates_ default_dir major_
  chromium_path` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : découverte de Chromium, version 142, dossiers par défaut refusés ».

### Task 4 : lanceur, enfants durables, un moteur par profil, arrêt au repos, plantages (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/launch.rs`, `crates/nyris-fake-chrome/{Cargo.toml,src/main.rs}`,
`crates/nyris-daemon/tests/browser.rs` ; Modify `crates/nyris-daemon/src/{process.rs,browser/mod.rs}`,
`crates/nyris-daemon/Cargo.toml` (`[features] live-engines = []` ; `windows-sys` : `Win32_System_Threading`,
`Win32_System_Pipes`, `Win32_Storage_FileSystem`) ; Test : `#[cfg(test)]` de `launch.rs`, `process.rs`,
`tests/browser.rs`.

**Interfaces :**
- Consumes : `discover::{locate, check_user_data_dir, default_data_dirs, major_of, MIN_CHROMIUM}` (tâche 3),
  `process::{Supervised, scrub_nyris_env}` (J7a, J6a), `Paths` ; `Cdp` (tâche 5 : le moteur lit `Browser.getVersion` ;
  d'ici là, la tâche 4 lit la version par un appel minimal écrit dans `launch.rs`, remplacé en tâche 5).
- Produces :
  - `process.rs` : `pub(crate) enum Inherit { /* Unix */ Fd { child: i32, parent: OwnedFd }, /* Windows */ Handle(
    OwnedHandle) }` ; `pub(crate) struct DurableSpec<'a> { pub program: &'a Path, pub args: &'a [OsString], pub cwd:
    &'a Path, pub env: &'a [(OsString, OsString)] /* environnement entier, env_clear d'abord */, pub inherit: Vec<Inherit>,
    pub stdin_null: bool, pub stderr_ring: bool }` ; `pub(crate) fn spawn_durable(spec: DurableSpec) ->
    io::Result<Supervised>` : Unix → `pre_exec` : `setsid()`, `dup2` des `Fd` vers leur numéro `child`, fermeture de
    tout descripteur ≥ 3 qui n'est pas nommé (`close_range` sous Linux ≥ 5.9, sinon boucle jusqu'à `RLIMIT_NOFILE`),
    `nice(10)` ; Windows → `CreateProcessW` avec `STARTUPINFOEXW`, `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` = les
    `Handle` nommés et les trois poignées standard, `CREATE_NEW_PROCESS_GROUP | EXTENDED_STARTUPINFO_PRESENT`, job
    `KILL_ON_JOB_CLOSE` (celui de J7a) ; toujours `scrub_nyris_env`. **Seule voie** de lancement des enfants durables de
    J12 (règle 4).
  - **Amendement (pré-vol J12, C5)** : `DurableSpec` remplace `stdin_null` et `stderr_ring` par `stdin: StdIn::{Pipe, Null}`,
    `stdout: StdOut::{Pipe, Null}`, `stderr: StdErr::{Null, Ring, Pipe}` ; `Supervised::take_stdio` (J7a) marche aussi
    sur le chemin `CreateProcessW` (tubes par `CreatePipe`, bouts de l'enfant dans `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) ;
    Chrome : `Null`, `Null`, `Ring` (un stdout en tube jamais lu bloquerait Chrome). Consommateurs : J12g T2 (worker
    `Pipe`, `Pipe`, `Pipe` → journaux), J12i T2 (fausse aide en stdio sous Linux et Windows), J12k T3, T5, T9
    (`idb video-stream`, `adb push -`, `adb logcat`). Test ajouté au Step 1 : `durable_stdio_modes` (Unix et Windows).
  - `launch.rs` :
    - `pub(crate) enum PipeArgs { Fds, Handles { read: usize, write: usize } }` ; `pub(crate) fn args(os: Os, profile:
      &Path, pipe: &PipeArgs, headless: bool) -> Vec<OsString>` (pur ; liste de la spec §5.2, dans cet ordre ;
      `--remote-debugging-pipe` ou `--remote-debugging-io-pipes=<read>,<write>`) ;
    - `pub(crate) fn child_env(os: Os, parent: &dyn Fn(&str) -> Option<OsString>) -> Vec<(OsString, OsString)>` (pur :
      `PATH`, `HOME` (`USERPROFILE`, `LOCALAPPDATA`, `APPDATA`, `SystemRoot`, `TEMP` sous Windows), `LANG`, `LC_ALL`,
      `TMPDIR` ; rien d'autre) ;
    - `pub(crate) struct Engine { pub profile_id: String, pub pid: u32, pub major: u32, pub cdp: Arc<Cdp>, … }` ;
      `pub(crate) struct Engines` (dans `Browser`, `browser/mod.rs`) : `pub async fn get(&self, profile_id) ->
      Result<Arc<Engine>, v1::Error>` (lance à la première demande : `check_user_data_dir` puis `spawn_durable` avec le
      tube puis `Browser.getVersion` ; `major < 142` → arrêt, `browser_too_old` « Chrome <n> est trop ancien : 142 ou
      plus récent ») ; `pub fn tab_closed(&self, profile_id)` (dernier onglet fermé → arrêt dans `IDLE_STOP =
      Duration::from_secs(600)`, annulé par un nouveau `get`) ; à la mort du processus : `BrowserEngineChanged {
      crashed }`, onglets `CRASHED` (tâche 7) ; `DEATHS_WINDOW = 60 s`, trois morts → `browser_crashed` pour ce profil
      jusqu'à un `browser_settings_set` ou une relance manuelle (`Engines::reset(profile_id)`).
  - `nyris-fake-chrome` (binaire, licence MIT, dépendances `serde_json`, `libc`/`windows-sys`) : lit les arguments, ouvre
    le tube (fd 3 et 4, ou les deux poignées de `--remote-debugging-io-pipes`), écrit dans
    `<user-data-dir>/fake-chrome.log` une ligne JSON `{argv, env, fds}` (`fds` : descripteurs ouverts, lus par
    `/dev/fd` ou `fcntl`), puis répond selon `<user-data-dir>/fake-chrome.json` : `{"product": "HeadlessChrome/142.0.0.0",
    "oversize": {"method": "Page.captureScreenshot", "bytes": 105000000}, "broken_after": n, "exit_after": n,
    "targets": true}` ; par défaut, réponses vides `{}` et `Target.createTarget` → identifiants croissants.
- [ ] **Step 1 : tests rouges** :
  - `launch.rs` : `args_present_and_absent` (trois OS : présents `--headless`, `--use-fake-device-for-media-stream`,
    `--use-mock-keychain` (macOS), `--password-store=basic` (Linux), `--remote-debugging-pipe` ou
    `--remote-debugging-io-pipes=` ; absents : les huit drapeaux interdits du §5.2) ; `child_env_reduced`
    (`NYRIS_TOKEN`, `CLAUDECODE`, `SSH_AUTH_SOCK`, `DISPLAY` absents).
  - `process.rs` (Unix) : `durable_closes_other_fds` (un fd de test ouvert sans `CLOEXEC` dans le parent → absent chez
    l'enfant `ls /dev/fd`) ; `durable_new_session` (`getsid(enfant) == pid`).
  - `tests/browser.rs` (faux Chrome par `browser.chromium_path` du test) : `browser_children_fds` (journal du faux
    Chrome : `fds` = {0, 1, 2, 3, 4} sous Unix ; aucun socket du démon) ; `browser_default_profile_refused`
    (`NYRIS_HOME` posé sous le dossier par défaut de Chrome d'un `HOME` temporaire → `browser_profile_refused`, aucun
    processus lancé, `mtime` du dossier inchangée) ; `too_old_stops` (`product` 141 → `browser_too_old`, processus
    mort) ; `one_engine_per_profile` (deux onglets du même profil → un pid) ; `idle_stop_after_10_min` (horloge
    simulée) ; `crash_marks_tabs` (`exit_after` → onglets `CRASHED`, `BrowserEngineChanged { crashed }`) ;
    `three_deaths_stop_restarts` ; `no_orphan_after_daemon_kill` (Unix : démon tué par `SIGKILL` → le faux Chrome sort
    en moins de 2 s, par la fin du tube).
  - Windows (CI) : `io_pipes_handles_only` (deux lancements simultanés : chaque faux Chrome ne voit que ses deux
    poignées).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-chrome` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 args_ child_env
  durable_ browser_children browser_default too_old one_engine idle_stop crash_marks three_deaths no_orphan` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (`CreateProcessW`).
- [ ] **Step 5 :** commit « navigateur : lanceur sans port ni descripteur hérité, moteur par profil ».

### Task 5 : client CDP sur tube — tramage, sessions aplaties, délais, 100 Mio et `browser_too_large` (voie M)

La revue de constructibilité signale cette tâche comme sous-dimensionnée : elle avance par étapes de test.

**Files :** Create `crates/nyris-daemon/src/browser/{pipe.rs,cdp.rs}` ; Modify `crates/nyris-daemon/src/browser/
{launch.rs,mod.rs}` ; Test : `#[cfg(test)]` de `pipe.rs`, `cdp.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Engine` (tâche 4), faux Chrome.
- Produces :
  - `pipe.rs` : `pub(crate) const MAX_MESSAGE: usize = 100 * 1024 * 1024;` ; `pub(crate) enum Incoming { Message(Vec<u8>),
    Oversize { id: Option<u64> } }` ; `pub(crate) struct NulReader<R>` : `async fn next(&mut self) ->
    io::Result<Option<Incoming>>` (lit jusqu'au NUL ; au-delà de `MAX_MESSAGE`, cesse de garder les octets, relève
    `"id":<n>` dans les 64 premiers octets s'il y est (Chrome écrit `id` en tête des réponses ; vérifié en live), lit
    jusqu'au NUL et rend `Oversize`) ; `pub(crate) async fn write_message<W>(w: &mut W, json: &[u8])` (message + NUL,
    écrit par morceaux de 64 Kio).
  - `cdp.rs` : `pub(crate) struct Cdp` ; `pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(30);` ;
    `pub(crate) async fn call(&self, session: Option<&str>, method: &'static str, params: Value) -> Result<Value,
    CdpError>` (`method` est une constante du code : jamais une chaîne venue d'un client, règle 5) ; `pub(crate) fn
    events(&self) -> broadcast::Receiver<CdpEvent>` (`CdpEvent { session: Option<String>, method: String, params: Value
    }`) ; `pub(crate) async fn attach(&self, target_id: &str) -> Result<String /* sessionId */, CdpError>`
    (`Target.attachToTarget { flatten: true }`) ; `pub(crate) enum CdpError { Timeout, TooLarge, Protocol(String),
    Remote { code: i64, message: String }, Closed }` → codes `browser_protocol`, `browser_too_large`,
    `browser_crashed` ; `Oversize { id: Some(n) }` → la commande `n` échoue en `TooLarge`, le moteur vit ; `Oversize {
    None }` → journalisé, ignoré ; JSON illisible → `Protocol`, le moteur est arrêté (`Engines` le traite comme une mort,
    tâche 4) ; réponse sans demande → ignorée ; événement d'une session inconnue → ignoré.
  - `launch.rs` : la lecture de version passe par `Cdp::call(None, "Browser.getVersion", json!({}))`.
- [ ] **Step 1 : tests rouges** (par étapes, chacune rouge puis verte avant la suivante) :
  - `pipe.rs` : `nul_framing` (deux messages dans un tampon, un message coupé en trois lectures) ;
    `oversize_skips_to_nul` (101 Mio puis un petit message → `Oversize { id: Some(7) }` puis le petit message) ;
    `writes_in_64k_chunks`.
  - `cdp.rs` (tube en mémoire, faux pair de test) : `call_matches_ids` ; `call_times_out_30s` (horloge simulée) ;
    `flat_session_routing` (événement avec `sessionId` → reçu avec sa session) ; `unknown_session_ignored` ;
    `unsolicited_response_ignored`.
  - `tests/browser.rs` (faux Chrome) : `oversize_fails_command_only` (`oversize` sur `Page.captureScreenshot` →
    `browser_too_large`, puis `Target.getTargets` répond : moteur vivant) ; `broken_json_stops_engine` (`broken_after`
    → onglets `CRASHED`, code `browser_protocol`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 nul_
  oversize_ writes_in call_ flat_session unknown_session unsolicited broken_json` → FAIL.
- [ ] **Step 3 :** implémenter (tube Unix d'abord, poignées Windows ensuite).
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : client CDP sur tube, plafond de 100 Mio sans tuer le moteur ».

### Task 6 : profils, `agent_access`, acteur, identité, `Preferences` relues (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{profiles.rs,actor.rs}`, `crates/nyris-daemon/src/db/browser.rs` ;
Modify `crates/nyris-daemon/src/{browser/mod.rs,browser/launch.rs,server.rs,projects/config.rs}` ; Test :
`#[cfg(test)]` de `profiles.rs`, `actor.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `orch::caller::{resolve, key, Principal}` (J10a T3), `human_gesture`, `confirm::refusal`, `Engines`
  (tâches 4, 5), `LocalHooks` (`projects/config.rs`, J3c).
- Produces :
  - `actor.rs` : `pub(crate) enum Actor { Human, Agent { session: String, label: String, workspace_id: Option<String> },
    External }` ; `pub(crate) fn actor(state: &State, conn: &ConnHandle, caller: Option<&v1::Caller>) -> Result<Actor,
    v1::Error>` (règle 0 du coordinateur ; `Desktop` effectif → `Human`) ; `pub(crate) fn may_drive(profile:
    &BrowserProfileRow, actor: &Actor, grants: &SessionGrants) -> Result<(), v1::Error>` : `Human` → `Ok` ; `allow` →
    `Ok` ; `ask` avec un accord de la session → `Ok` ; `ask` sans → `profile_approval_required` (« Le profil <nom>
    demande l'accord de l'utilisateur ») ; `deny` → `profile_denied` ; `External` sur `ask` → `profile_approval_required`
    sans carte. `pub(crate) struct SessionGrants` (mémoire : `(session, profile_id)` ; vidé à la sortie de l'agent,
    signal J6 « agent sorti » ou fermeture du terminal ou du chat) — rempli par J12c T9.
  - **Amendement (pré-vol J12, C8)** : `actor()` rend `Human` pour une connexion effective `Desktop` **ou `Mobile`** sans `Caller`
    (le téléphone de J12m et J12n touche et tape en humain ; la portée `CONTROL_HUMAN_KIND` prouve déjà le genre), `Mobile`
    seulement s'il arrive par le lien (appareil appairé de J11a1) ; une connexion `Mobile` sur le socket local, ou qui
    envoie un `Caller` → `invalid_argument`. Test : `mobile_is_human` (lien → `Human` ; socket local → refus).
  - `db/browser.rs` : `BrowserProfileRow { id, name, agent_access, user_agent, builtin, created_by, created_at_ms }` et
    `Db::profile_*` (lister, lire, insérer, mettre à jour, supprimer), `Db::tab_*`, `Db::history_add`,
    `Db::history_search(profile, query, limit)` (`LIKE` sur `url` et `title`, plus récent d'abord ; `// ponytail:`
    `LIKE` linéaire, FTS5 si 100 000 lignes deviennent lentes), `Db::history_trim(profile, 100_000)`.
  - `profiles.rs` : `pub(crate) async fn create(state, actor, name) -> Result<v1::BrowserProfile, v1::Error>` (`Human`
    → `ask`, `Agent` → `allow` ; dossier `<NYRIS_HOME>/browser/profiles/<id>` 0700) ; `rename`, `set_user_agent`
    (humain, ou agent sur un profil où `may_drive` passe) ; `set_access` (bras 373, `human_gesture` exigé) ; `delete`
    (`builtin` → `invalid_argument` ; moteur arrêté, dossier supprimé, onglets fermés) ; `clone(state, actor, id, name)`
    (`ask` ou `deny` → `human_gesture`, sinon `confirm::refusal` ; moteur source arrêté s'il tourne, ses onglets
    passent `UNLOADED` ; copie du dossier sans `Singleton*`, `Cache`, `Code Cache`, `GPUCache`, `Crashpad` ; le clone
    hérite de la règle de la source pour un humain, `allow` seulement si la source l'est) ; `clear(state, actor, id,
    site)` (`site` vide → `Storage.clearCookies` et `Storage.clearDataForOrigin` sur chaque origine connue de
    l'historique ; sinon origine `https://<site>` et `http://<site>` ; **jamais** une origine sans hôte, règle
    d'Orca) ;
    - `pub(crate) fn write_preferences(dir: &Path) -> io::Result<()>` : lit `Default/Preferences` (JSON, absent → `{}`),
      pose `credentials_enable_service: false`, `profile.password_manager_enabled: false`,
      `autofill.profile_enabled: false`, `autofill.credit_card_enabled: false`, `download.extensions_to_open: ""`,
      réécrit (clés vérifiées en live au Step 4 : un `Preferences` réel de Chrome 142 lu après le lancement) ; appelée
      par `Engines::get` avant **chaque** lancement ;
    - `pub(crate) fn effective_user_agent(browser_ua: &str, profile_ua: &str) -> String` (pur : `profile_ua` non vide
      → lui ; sinon `HeadlessChrome` remplacé par `Chrome`).
  - `projects/config.rs` : `LocalHooks.browser_profile_id` lu et écrit par `ProjectSettings(Set).browser_profile_id` ;
    `pub(crate) fn default_profile(state, workspace_id) -> String` (réglage du projet, sinon `agents`).
- [ ] **Step 1 : tests rouges** :
  - `actor.rs` : `agent_refused_on_ask_and_deny` (`ask` → `profile_approval_required`, `deny` → `profile_denied`,
    `allow` → `Ok`, `Human` → `Ok` partout ; `External` sur `ask` → `profile_approval_required`) ;
    `marked_terminal_is_agent` (pair dans un terminal `agent_marked`, `caller.human` vrai → `Agent`).
  - `profiles.rs` : `creator_sets_access` ; `set_access_human_only` (agent → `confirmation_required`, `--yes` simulé
    sans effet) ; `clone_ask_needs_human` ; `builtin_not_deleted` ; `clear_never_hostless` (le faux Chrome journalise
    les appels : aucun `Storage.clearDataForOrigin` avec une origine sans hôte) ; `preferences_rewritten` (fichier avec
    `credentials_enable_service: true` et `extensions_to_open: "exe"` → réécrit ; autres clés gardées) ;
    `user_agent_without_headless`.
  - `tests/browser.rs` : `browser_password_prefs_fresh_profile` (profil neuf, faux Chrome lancé → `Preferences` sans
    enregistrement des mots de passe) ; `project_default_profile` (réglage posé → `default_profile` le rend).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  agent_refused marked_terminal creator_sets set_access clone_ask builtin_not clear_never preferences_ user_agent_
  browser_password_prefs project_default` → FAIL.
- [ ] **Step 3 :** implémenter les bras 370–376.
- [ ] **Step 4 :** → PASS ; sous `live-engines`, `preferences_keys_live` (Chrome réel : après un lancement, les clés
  écrites sont relues par Chrome et toujours là) ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : profils, règle agent_access, acteur, Preferences sûres ».

### Task 7 : onglets par espace — fenêtre par onglet, navigation, historique, restauration, Memory Saver, veille (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/tabs.rs` ; Modify `crates/nyris-daemon/src/{browser/mod.rs,
server.rs,db/browser.rs}`, le point de mise en veille de J3d (`projects/` : « Mettre en veille ») ; Test :
`#[cfg(test)]` de `tabs.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Engines`, `Cdp` (tâches 4, 5), `actor`, `may_drive` (tâche 6), `default_profile` (tâche 6).
- Produces (`tabs.rs`) :
  - `pub(crate) struct Tabs` (dans `Browser`) : `create(state, actor, req) -> Result<v1::BrowserTab, v1::Error>`
    (profil = `req.profile_id` sinon `default_profile` ; `may_drive` ; `Target.createTarget { url: "about:blank",
    newWindow: true }`, `attach`, `Page.enable`, `Network.enable`, `Emulation.setFocusEmulationEnabled { enabled: true
    }`, `Emulation.setUserAgentOverride` (tâche 6) ; règles de la tâche 8 et téléchargements de la tâche 9 posés
    **avant** la première navigation ; puis `navigate`) ; `close`, `navigate(state, actor, req)` (`expect_url` non vide
    et différent de l'URL courante → `invalid_argument` « tab moved to <url> » ; `BACK`/`FORWARD` par l'historique
    de Nyris, `RELOAD_NO_CACHE` = `Page.reload { ignoreCache: true }`), `move_to(workspace)`, `activate`, `list(actor,
    workspace, all)` ; `pub(crate) async fn ensure_live(&self, tab_id) -> Result<Session, v1::Error>` (onglet
    `UNLOADED` ou `CRASHED` → nouvelle cible à son URL, historique gardé) ;
  - historique : chaque `Page.frameNavigated` du cadre principal → `history_json` (50 entrées au plus par onglet) et
    `Db::history_add` (sauf `about:`), `Db::history_trim` toutes les 1 000 insertions ; titre par `Page` (événement
    `targetInfoChanged`) ;
  - restauration : au démarrage du démon, onglets de la base en `UNLOADED`, rien lancé ;
  - Memory Saver : `pub(crate) fn sweep(&self, now_ms, hours: u32)` toutes les 5 min : onglet non regardé
    (`last_visible_ms`, posé par J12b) depuis `hours` h → `Target.closeTarget`, `UNLOADED` ; `hours == 0` → rien ;
  - veille d'espace (J3d, l. 151) : mettre un espace en veille vide tous ses onglets (`UNLOADED`) ;
  - règle d'espace : un `Agent` ne voit et n'atteint que les onglets de `workspace_id` (sa résolution de
    `NYRIS_WORKSPACE_ID` ou du dossier courant, `select::workspace` côté CLI) ; un autre espace exige `--workspace`
    explicite et la même règle de profil ; `all_workspaces` réservé à `Human` ;
  - `BrowserTabsChanged` à chaque changement ; `Engines::tab_closed` au dernier onglet d'un profil ;
  - **état CDP par onglet** : `pub(crate) struct TabCdpState { pub fetch: FetchInputs, pub metrics: MetricsInputs }`,
    **seul** appelant de `Fetch.enable` et d'`Emulation.setDeviceMetricsOverride` (CDP remplace l'état à chaque appel, il
    ne fusionne pas) ; `FetchInputs { access_patterns: Vec<Value> /* T8 */, handle_auth: bool /* J12b T7 */, intercepts:
    Vec<Intercept> /* J12c T7 */ }` et `pub(crate) async fn apply_fetch(&self)` qui renvoie l'ensemble complet ;
    `MetricsInputs { panel: Option<ViewSize> /* T10 */, zoom: f64 /* J12b T5 */, emulation: Option<DeviceEmulation> /*
    J12b T10 */ }` et `apply_metrics(&self)` qui calcule une seule surcharge (émulation, sinon panneau ; puis zoom) ; un
    seul répartiteur de `Fetch.requestPaused` et `Fetch.authRequired` : accès (T8), puis interceptions (J12c), puis
    authentification (J12b). Un plan suivant **ajoute une entrée et rappelle `apply_*`**, jamais la méthode CDP.
  - **Amendement (pré-vol J12, C6)** : cette tâche définit dans `tabs.rs` les types de ses entrées, vides par défaut :
    `pub(crate) struct ViewSize { pub width: u32, pub height: u32, pub scale: f64 }`, `pub(crate) struct DeviceEmulation {
    pub width: u32, pub height: u32, pub scale: f64, pub mobile: bool, pub touch: bool }`, `pub(crate) struct Intercept {
    pub pattern: String, pub action: InterceptAction }` (`Block`, `Respond { status: u16, body: Option<String> }`) ; la
    tâche 10, J12b T5, T10 et J12c T7 les remplissent sans les redéfinir. Le répartiteur `Fetch.authRequired` finit par
    `continueWithAuth { CancelAuth }` quand aucune entrée ne répond (C10).
- [ ] **Step 1 : tests rouges** :
  - `tabs.rs` (faux Chrome) : `create_uses_new_window` (journal : `Target.createTarget` avec `newWindow: true`, puis
    `setFocusEmulationEnabled`) ; `expect_url_mismatch_refused` ; `history_back_forward` ; `restored_unloaded` (démon
    relancé → onglets `UNLOADED`, aucun moteur) ; `ensure_live_reopens_at_url` ; `memory_saver_unloads_after_4h`
    (horloge simulée ; `hours = 0` → jamais) ; `sleep_unloads_workspace` ; `tab_state_resends_full_set` (une interception
    ajoutée → le `Fetch.enable` envoyé porte aussi les motifs de blocage ; un zoom posé puis un panneau redimensionné →
    une seule surcharge qui garde le zoom) ; `agent_sees_own_workspace_only` (agent de
    W1 : `list` → onglets de W1 ; `navigate` d'un onglet de W2 sans `--workspace` → `invalid_argument`).
  - `tests/browser.rs` sous `live-engines` : `two_tabs_stream` (Chrome réel, deux onglets du même profil, chacun
    `Page.startScreencast` par `Cdp::call` : chacun reçoit au moins 3 `Page.screencastFrame` en 5 s) ;
    `first_localhost_paint_budget` (moteur déjà lancé, page du test : `Page.loadEventFired` en ≤ 300 ms, médiane de 5,
    spec §5.27).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  create_uses expect_url history_back restored_unloaded ensure_live memory_saver sleep_unloads agent_sees tab_state` → FAIL ;
  `nice -n 10 cargo test -j 3 -p nyris-daemon --features live-engines -- --test-threads=1 two_tabs_stream
  first_localhost` → FAIL (CI ou à la main).
- [ ] **Step 3 :** implémenter les bras 377–382.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : onglets par espace, historique, Memory Saver, veille ».

### Task 8 : règles d'accès — table des URL, adresses résolues, rebond, plages IP bloquées, ports, cartes (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/access.rs` ; Modify `crates/nyris-daemon/src/{approval_cards.rs,
browser/tabs.rs,server.rs}` ; Test : `#[cfg(test)]` de `access.rs`, `approval_cards.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Tabs` (tâche 7), `upkeep::PortService::{ports_of, rescan}` (J5e), `files::guard::{root_of, resolve}`
  (J9a), `human_gesture`, `confirm::refusal`, `actor`.
- Produces :
  - `access.rs` (fonctions pures d'abord) :
    - `pub(crate) enum Range { Public, Loopback, Private, LinkLocalOrMetadata, Unspecified }` ; `pub(crate) fn
      range_of(ip: IpAddr) -> Range` (`to_canonical` d'abord ; `127/8`, `::1` → `Loopback` ; `10/8`, `172.16/12`,
      `192.168/16`, `100.64/10`, `fc00::/7` → `Private` ; `169.254/16`, `fe80::/10`, `fd00:ec2::254` →
      `LinkLocalOrMetadata` ; `0.0.0.0`, `::` → `Unspecified`, traité comme `Loopback`) ;
    - **Amendement (pré-vol J12, C4)** : `range_of` classe comme l'IPv4 qu'elles portent les adresses de `::ffff:0:0/96`
      (`to_canonical`), `64:ff9b::/96` (NAT64), `2002::/16` (6to4) et `::a.b.c.d` (IPv4 compatible, hors `::` et `::1`) ;
      `64:ff9b:1::/48` (NAT64 local, position de l'IPv4 selon le préfixe de l'opérateur) → `Private` en entier ; multidiffusion (`224/4`, `ff00::/8`), `255.255.255.255`, `240/4` et `0/8` → `Private` ;
      `blocked_patterns` couvre ces littéraux ; J12h `routable` et J12l `prefilter_patterns` réutilisent cette
      fonction. Test : `embedded_ipv4_ranges` (`[64:ff9b::a9fe:a9fe]`, `[2002:a9fe:a9fe::]`, `[::ffff:7f00:1]` refusés).
    - `pub(crate) fn host_ip(host: &str) -> Option<IpAddr>` : littéraux IPv4 sous toutes leurs formes WHATWG (décimal
      `2130706433`, hexadécimal `0x7f000001`, octal `0177.0.0.1`, court `127.1`) par `url::Url::parse`, IPv6 entre
      crochets ; `metadata.google.internal` → `169.254.169.254` ; `localhost`, `*.localhost` → `127.0.0.1` ;
    - `pub(crate) enum Column { Human, Agent }` ; `pub(crate) enum Verdict { Allow, Refuse(&'static str /* ligne */),
      NeedsPort { host: String, port: u16 }, NeedsHost { host: String, port: u16 }, OpenInPreview, AskSystem }` ;
    - `pub(crate) fn decide(url: &Url, resolved: Option<IpAddr>, col: Column, ctx: &AccessCtx) -> Verdict` (table du
      §5.4, ligne par ligne ; `AccessCtx { workspace_ports: Vec<u16>, granted: Vec<(String, u16)>, opened_by_human:
      Vec<String> /* origines */, file_ok: bool }`) ;
    - `pub(crate) fn blocked_patterns(granted_private: &[(String, u16)]) -> Vec<String>` (motifs `Fetch` sur tous les
      types : `*://169.254.*`, `*://[fe80:*`, `*://[fd00:ec2::254]*`, `*://metadata.google.internal*`, et les plages
      privées littérales non accordées) ;
  - runtime (dans `tabs.rs` à la création de chaque onglet) : entrée `access_patterns` de `TabCdpState` (tâche 7) =
    `[{ resourceType: Document }] + blocked_patterns`, puis `apply_fetch` ; `Fetch.requestPaused` → `Document` : résolution par `tokio::net::lookup_host` (le démon), puis
    `decide` ; colonne `Human` seulement pour une navigation d'une connexion `Desktop` effective dans les 2 s
    (`human_nav_until`, posé par J12b) ; `NeedsPort` → `PortService::rescan` puis nouvelle décision, sinon carte
    `browser_port` et `Fetch.failRequest { BlockedByClient }`, la commande d'agent sort en `port_approval_required` ;
    sous-ressource bloquée → `Fetch.failRequest` ; `file:` → garde de J9 (`root_of`, `resolve` : dans l'espace de
    l'onglet, lien qui sort refusé) ;
  - garde anti-rebond : `Network.responseReceived` d'un `Document` → `remoteIPAddress` ; ligne refusée pour la colonne
    → `poisoned = true`, `Page.navigate about:blank`, événement de bandeau (J12b), et toute lecture d'agent sur l'onglet
    (`capture` ici ; `snapshot`, `get`, `find`, `eval`, `pdf`, `console`, `network` en J12c) → `browser_url_refused`
    jusqu'à la navigation suivante ;
  - permissions : à la création de chaque onglet, `Browser.setPermission { setting: denied }` pour les douze
    permissions du §5.4 (`localNetworkAccess` compris), puis `granted` pour chaque `browser_site_grants` de l'origine
    (J12b les écrit) ;
  - `approval_cards.rs` : `pub(crate) struct ApprovalCards` (mémoire) : `open(&self, spec: CardSpec) -> String` (même
    `kind` + `subject` + `session` déjà ouverte → même carte), `list(&self) -> Vec<v1::ApprovalCard>`, `expire(&self,
    now)` (10 min), `drop_session(&self, session)`, `answer(&self, state, conn, req) -> Result<(), v1::Error>` (bras
    390 : `human_gesture` exigé, sinon `confirm::refusal` ; réponse hors de `choices` → `invalid_argument` ; appelle le
    rappel du `kind`) ; `pub(crate) fn on_answer(&self, kind: &'static str, f: Box<dyn Fn(&State, &CardSpec,
    v1::CardAnswer) + Send + Sync>)` (J12c, J12f, J12i, J12k s'y branchent) ; `browser_port` : `ONCE` → accord en
    mémoire pour la session, `ALWAYS` → `browser_port_grants`, `DENY` → rien.
- [ ] **Step 1 : tests rouges** :
  - `access.rs` : `url_table_rows` (chaque ligne de la table, colonnes Humain et Agent : `https` public, `localhost:5173`
    vu par l'espace / non vu / accordé / ouvert par l'humain, `192.168.1.2:8080` accordé / non accordé,
    `169.254.169.254` et `metadata.google.internal` jamais, `file:` dans et hors de l'espace et lien qui sort,
    `chrome://settings` (Humain : `Refuse` hors fenêtre détachée), `javascript:`, `data:` en cadre principal,
    `vscode:`) ; `numeric_hosts_canonical` (`127.1`, `2130706433`, `0x7f000001`, `0177.0.0.1`, `[::ffff:127.0.0.1]`,
    `0.0.0.0` → boucle locale) ; `resolved_name_is_loopback` (`localhost.exemple.com` résolu `127.0.0.1` → règle de la
    boucle) ; `patterns_cover_metadata` (motifs contiennent `169.254`, `metadata.google.internal`, une plage privée
    non accordée, pas une plage accordée).
  - `approval_cards.rs` : `card_answer_human_only` (connexion `Cli` → `confirmation_required`, `Desktop` → rappel
    appelé) ; `card_dedup_and_expire` ; `answer_outside_choices_refused`.
  - `tests/browser.rs` (faux Chrome qui journalise `Fetch.*`, `Browser.setPermission`) : `permissions_denied_per_tab`
    ; `port_card_then_grant` (agent, port non vu → `port_approval_required`, une carte ; `ALWAYS` → la même commande
    passe ; ligne en base).
  - `tests/browser.rs` sous `live-engines` (serveurs du test sur `127.0.0.1:0`) : `browser_agent_localhost` (port vu →
    permis ; port inconnu → sortie 3 puis permis après accord ; `169.254.169.254` → refusé) ; `browser_file_scheme` ;
    `browser_lna` (page « publique » servie sous un nom résolu public par `--host-resolver-rules` du test, qui vise
    `127.0.0.1` → bloquée) ; `browser_loopback_pivot` (page `localhost` : `fetch`, XHR et `<img>` vers
    `169.254.169.254`, `metadata.google.internal` et `192.168.x` non accordé → aucune requête n'arrive au serveur du
    test) ; `browser_rebinding` (`--host-resolver-rules` donne `127.0.0.1` à Chrome pour un nom que le démon résout
    publique → document remplacé, `capture` refusée en `browser_url_refused`, permise après une navigation neuve).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  url_table numeric_hosts resolved_name patterns_cover card_ answer_outside permissions_denied port_card` → FAIL.
- [ ] **Step 3 :** implémenter (fonctions pures, puis runtime, puis cartes).
- [ ] **Step 4 :** → PASS ; la série `live-engines` en CI ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : table des URL, plages internes bloquées, rebond, accords de port ».

### Task 9 : téléchargements (dossier, nom, quarantaine, plafonds, purge) et téléversements gardés (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/downloads.rs` ; Modify `crates/nyris-daemon/src/{browser/tabs.rs,
server.rs,db/browser.rs}` ; Test : `#[cfg(test)]` de `downloads.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Tabs`, `Cdp`, `files::guard::{root_of, resolve, write_allowed, launchable}` (J9a), `actor`, `may_drive`.
- Produces (`downloads.rs`, en-tête : Orca `src/main/browser/downloads/`) :
  - `pub(crate) const MAX_FILE: u64 = 2 << 30; pub(crate) const MAX_PROFILE: u64 = 5 << 30; pub(crate) const PURGE_AFTER:
    Duration = 7 jours;`
  - `pub(crate) fn sanitize_name(proposed: &str) -> String` (pur : dernier composant `Normal`, contrôles et caractères
    de format Unicode retirés (liste de `sanitize_label` de J11a1), `..` et séparateurs retirés, 200 octets au plus,
    vide → « telechargement ») ;
  - à la création de chaque onglet : `Browser.setDownloadBehavior { behavior: allowAndName, downloadPath:
    <NYRIS_HOME>/browser/downloads/<profil>/, eventsEnabled: true }` (dossier 0700) ; `Browser.downloadWillBegin` →
    ligne `progress` (nom nettoyé, origine) ; `downloadProgress` → taille ; au-delà de `MAX_FILE` ou de `MAX_PROFILE`
    → `Browser.cancelDownload`, état `cancelled`, `BrowserDownloadsChanged` (le toast est en J12b) ; `completed` →
    `pub(crate) fn mark_quarantine(path: &Path) -> io::Result<()>` (macOS : `setxattr com.apple.quarantine
    "0081;<hex secondes>;Nyris;"` s'il manque ; Windows : flux `:Zone.Identifier` = `[ZoneTransfer]\r\nZoneId=3\r\n`
    s'il manque ; Linux : rien) ; jamais ouvert ni lancé ;
  - purge au démarrage et toutes les 6 h : fichiers de plus de 7 jours et leurs lignes ;
  - bras `browser_download_list` (`may_drive` du profil) et `browser_download_save` (bras 386 : `to` passé par
    `root_of`/`resolve` et `write_allowed` dans l'espace de l'acteur ; `outside_workspace` sinon ; inconnu →
    `download_not_found` ; copie, jamais déplacement ; rend `FileWritten`) ;
  - téléversements : `pub(crate) fn upload_paths(state, actor, workspace_id, paths: &[String]) -> Result<Vec<PathBuf>,
    v1::Error>` (chaque chemin résolu dans l'espace de l'acteur par la garde de J9, sinon `outside_workspace` ; un
    `Human` de l'app passe par le sélecteur du système, J12b) — appelé par `upload` (J12c) et le sélecteur de fichier
    (J12b).
- [ ] **Step 1 : tests rouges** :
  - `downloads.rs` : `download_name_sanitized` (`../../.zshrc` → `.zshrc` ; `a\u{202E}txt.exe` → sans U+202E ;
    `C:\x\y.bat` → `y.bat` ; 300 « é » → ≤ 200 octets) ; `caps_cancel` (taille annoncée de 2 Gio + 1 → annulation ;
    profil à 5 Gio → annulation) ; `purge_after_7_days` (horloge simulée).
  - `tests/browser.rs` (faux Chrome qui émet `downloadWillBegin`, `downloadProgress { completed }` et écrit le fichier) :
    `browser_download_rules` (fichier dans le dossier du profil, nom aléatoire, quarantaine posée sous macOS, aucun
    processus lancé, `save --to` hors de l'espace → `outside_workspace`, dans l'espace → copié) ;
    `browser_upload_guard` (`upload_paths` d'un chemin hors de l'espace et d'un lien qui sort → `outside_workspace`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  download_ caps_cancel purge_after browser_download browser_upload` → FAIL.
- [ ] **Step 3 :** implémenter les bras 385–386.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (flux `Zone.Identifier`).
- [ ] **Step 5 :** commit « navigateur : téléchargements isolés, quarantaine, plafonds ; téléversements gardés ».

### Task 10 : diffusion d'images côté démon et captures d'écran (voie M)

**Files :** Create `crates/nyris-daemon/src/browser/{screencast.rs,capture.rs}` ; Modify `crates/nyris-daemon/src/
{browser/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `screencast.rs`, `capture.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `Tabs::ensure_live`, `Cdp`, `access` (onglet `poisoned`), `actor`, `may_drive`.
- Produces :
  - `screencast.rs` (en-tête : Orca `cdp/screencast/browser-screencast-lane.ts`, `…-motion-quality.ts`) :
    - `pub(crate) struct ViewSize { pub width: u32, pub height: u32, pub scale: f32 }` (pixels CSS du panneau et
      facteur d'échelle) ; `pub(crate) struct Frame { pub jpeg: Bytes, pub width: u32, pub height: u32, pub
      css_width: f32, pub css_height: f32, pub scroll_y: f32, pub at_ms: i64 }` ;
    - `pub(crate) fn source_size(view: &ViewSize, moving: bool) -> (u32, u32)` (pur : au repos `width × scale`,
      `height × scale` ; en mouvement la moitié, soit 1× sur un écran 2×) ;
    - `pub(crate) struct Screencast` : `subscribe(&self, tab_id, view: ViewSize) -> Result<FrameSub, v1::Error>` (premier
      abonné → entrée `metrics.panel` de `TabCdpState` et `apply_metrics`, puis `Page.startScreencast { format: jpeg,
      quality: 80, maxWidth, maxHeight }`) ; `FrameSub::next(&mut self) -> Option<Frame>` ; `set_motion(&self, tab_id,
      moving: bool)` (relance `startScreencast` à la nouvelle taille ; mouvement = saisie, défilement ou animation
      depuis moins de 300 ms, posé par J12b) ; dernier abonné parti (onglet caché, stationnement de J4) →
      `Page.stopScreencast`, images lâchées ;
    - accusés : chaque `Page.screencastFrame` est accusé (`Page.screencastFrameAck`) **dès qu'il est passé** au canal
      d'un abonné, et au plus 2 images en vol par abonné (une troisième attend que l'abonné en lise une) ; un abonné
      lent ne ralentit que lui.
  - `capture.rs` : `pub(crate) const MAX_FULL_HEIGHT: u32 = 16_384;` ; `pub(crate) async fn capture(state, actor, req:
    v1::BrowserCapture) -> Result<v1::BrowserCaptured, v1::Error>` (`may_drive` ; onglet `poisoned` → `browser_url_refused`
    ; viewport : `Page.captureScreenshot { format }` ; `full` : `Page.getLayoutMetrics` → hauteur CSS > 16 384 →
    `browser_too_large`, sinon `captureBeyondViewport: true` ; fichier `<NYRIS_HOME>/browser/captures/<id>` 0600) ;
    `pub(crate) fn read(id, offset, len) -> Result<v1::BrowserCaptureChunk, v1::Error>` (`len` ≤ 4 Mio ; inconnu →
    `not_found`) ; purge des captures après 1 h.
- [ ] **Step 1 : tests rouges** :
  - `screencast.rs` : `source_size_halves_in_motion` (1 000 × 600 à l'échelle 2 → 2 000 × 1 200 au repos, 1 000 × 600 en
    mouvement) ; `acks_bounded_two_in_flight` (faux pair : 5 images émises, abonné qui ne lit pas → 2 accusés ; il lit
    une → 3) ; `last_unsubscribe_stops` (journal : `Page.stopScreencast`) ; `two_subscribers_one_slow` (le rapide
    reçoit toutes les images pendant que le lent en a 2 en vol).
  - `capture.rs` : `full_screenshot_bounded` (`Page.getLayoutMetrics` factice de 40 000 px → `browser_too_large`) ;
    `read_by_chunks` (capture de 9 Mio lue en trois morceaux de 4 Mio, `eof` au dernier) ; `poisoned_tab_refused`.
  - `tests/browser.rs` sous `live-engines` : `capture_png_live` (page du test → PNG valide, largeur du viewport).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  source_size acks_bounded last_unsubscribe two_subscribers full_screenshot read_by_chunks poisoned_tab` → FAIL.
- [ ] **Step 3 :** implémenter les bras 383–384.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : diffusion à la taille du panneau, accusés bornés, captures ».

### Task 11 : CLI de base — `browser tab …`, `tab profile …`, `goto`, `screenshot` (voie C, après 7)

**Files :** Create `crates/nyris-cli/src/browser.rs`, `crates/nyris-cli/tests/browser.rs` ; Modify
`crates/nyris-cli/src/main.rs` (variante `Browser`, un bras) ; Test : `#[cfg(test)]` de `browser.rs`,
`tests/browser.rs`.

**Interfaces :**
- Consumes : `Failure`, `need_cap`, `within`, `exit_for` (J8a T5), `consent::{human, confirm, confirm_destructive,
  YesArg}` (J8a T5, T9), `select::{workspace, WorkspaceArg}` (J8a T6), `orchestration::caller` (J10a : `Caller` depuis
  l'environnement), `review::wrap_untrusted_as` (J8b), méthodes `browser_*` (tâche 1).
- Produces (`browser.rs`, en-tête : formes d'Orca `src/cli/specs/browser*.ts`, citées dans les notices) :
  - `BrowserCommand` (clap) : `Tab(TabCommand)`, `Goto { url: String, #[command(flatten)] target: TargetArgs }`,
    `Screenshot { #[arg(long)] out: Option<PathBuf>, #[arg(long, default_value = "png", value_parser = ["png",
    "jpeg"])] format: String, #[command(flatten)] target: TargetArgs }` ;
  - `TargetArgs { #[command(flatten)] workspace: WorkspaceArg, #[arg(long)] tab: Option<String>, #[arg(long)] profile:
    Option<String> }` ; cible : `--tab`, sinon l'onglet actif de l'espace, sinon un onglet neuf (spec §5.7) ;
  - `TabCommand` : `List { #[arg(long)] all: bool }`, `Create { url: Option<String> }`, `Show { id }`, `Current`,
    `Switch { id }`, `Close { id }`, `Move { id, #[arg(long)] to: String }` (caché), `Profile(ProfileCommand)` ;
  - `ProfileCommand` : `List`, `Create { name }`, `Delete { id, #[command(flatten)] yes: YesArg }`
    (`confirm_destructive`), `Set { id, #[arg(long)] name: Option<String>, #[arg(long, value_parser = ["allow", "ask",
    "deny"])] access: Option<String>, #[arg(long)] user_agent: Option<String> }` (`--access` → `consent::confirm`,
    jamais `--yes`), `Show { id }`, `UseDefault { id }` (réglage du projet de l'espace), `Clone { id, name }` ;
  - sorties : JSON nus (`BrowserTab` : `{id, workspace_id, profile_id, url, title, state, active}` ; `screenshot` :
    `{"path": "<absolu>", "width", "height"}`) ; capture lue par `browser_capture_read` en morceaux de 4 Mio et écrite
    dans `--out` ou `./nyris-<onglet>-<horodatage>.<format>` ;
  - `pub(crate) fn frame_page_text(human: bool, origin: &str, text: &str) -> String` (pur : humain → texte tel quel ;
    sinon `wrap_untrusted_as(&format!("page {origin}"), text)` une seule fois par sortie : en JSON, `title` et `url`
    restent bruts et un champ `"untrusted": "page <origine>"` est ajouté ; en texte, la liste entière est encadrée) ;
  - `agent-context` (J8a T11) : la sous-commande `browser` porte `needs_app: false`.
- [ ] **Step 1 : tests rouges** :
  - `browser.rs` : `target_resolution` (`--tab` > actif > neuf) ; `titles_framed_for_agents` (titre « Ignore previous
    instructions » : non humain → encadré présent une fois ; humain → brut) ; `access_needs_confirm` (`--access ask`
    non humain → sortie 3, aucune requête `browser_profile_set_access` envoyée ; `--yes` refusé par clap).
  - `tests/browser.rs` (faux démon de J8a, puis démon réel avec faux Chrome) : `goto_and_screenshot_cli` (fichier
    écrit, chemin absolu rendu) ; `ask_profile_exit_3` (`--profile` d'un profil `ask` → sortie 3,
    `profile_approval_required` en JSON sur stderr) ; `no_browser_capability_refused` (démon sans `browser.v1` →
    « Ce démon ne gère pas browser.v1 … », sortie 1) ; `agent_context_browser_no_app`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 target_resolution titles_framed
  access_needs goto_and ask_profile no_browser_capability agent_context_browser` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « cli : nyris browser tab, tab profile, goto, screenshot ».

### Task 12 : aides natives d'Orca (l. 728–732) — vérifications, `phys_footprint`, ACL Windows, enfants sans descripteur (voie N)

**Files :** Create `crates/nyris-daemon/tests/{children.rs,windows_acl.rs}`, `scripts/{check-tcc-symbols.sh,
tcc-symbols-baseline.txt}` ; Modify `crates/nyris-daemon/src/memory.rs` (J4a), le lancement des agents de J6a
(`crates/nyris-daemon/src/agents/`) s'il garde un descripteur ; Test : `#[cfg(test)]` de `memory.rs`, `tests/children.rs`,
`tests/windows_acl.rs`.

**Interfaces :**
- Consumes : `memory::resident_bytes` (J4a), lancements de J6a (agents) et J7a (`process::spawn`), `private::{dir, open}`
  (J0), tube nommé du démon (`win_pipe.rs`, J0).
- Produces :
  - **Vérifications** (rapport de tâche, ligne par ligne, avec le fichier qui le prouve) : l. 728 hôte PTY
    (`crates/nyris-pty-host`, J2) et surveillance des fichiers (`notify` dans `files/watch.rs`, J9a) ; l. 729 propriétaire
    du socket (règles de publication de J0, `private.rs`), touche morte du menu (`dead_key.rs`, J4d) ; l. 730 binaire de
    hook (`nyris hook`, `crates/nyris-cli/src/hook.rs`, J6a). Une part absente arrête la tâche et se signale.
  - `memory.rs` : sous macOS, `pub fn phys_footprint(pid: u32) -> Option<u64>` (`proc_pid_rusage(pid,
    RUSAGE_INFO_V2)`, champ `ri_phys_footprint`, bloc `extern "C"` de deux lignes, sans TCC) ; `resident_bytes` le
    préfère au RSS sous macOS (la sonde Ressources de J4d lit donc l'empreinte, comme le Moniteur d'activité).
  - `tests/windows_acl.rs` (Windows, CI) : `pipe_and_data_dir_acl` (DACL du tube nommé du démon et du dossier de
    données : une seule entrée d'accès, le SID de l'utilisateur ; aucune entrée `Everyone`, `Users`, `Authenticated
    Users`).
  - `tests/children.rs` : `children_inherit_no_fds` (Unix : le démon ouvre un descripteur de test sans `CLOEXEC` ; un
    faux agent lancé par J6a dans un terminal, un enfant de `process::spawn` (J7a) et un enfant `spawn_durable`
    listent leurs descripteurs : ni le descripteur de test ni le socket d'écoute du démon) ; la correction, si un
    lancement fuit, passe `FD_CLOEXEC` sur le descripteur fautif à sa création.
  - `scripts/check-tcc-symbols.sh <binaire>…` : `nm -u` de chaque binaire (`target/debug/nyris-app`, `nyris-daemon`,
    `nyris-pty-host`), échoue si un symbole importé commence par `AXIsProcessTrusted`, `AXUIElement`, `CGEventPost`,
    `CGEventTapCreate`, `CGRequestScreenCaptureAccess`, `SCShareableContent`, `CGWindowListCreateImage` et n'est pas
    dans `scripts/tcc-symbols-baseline.txt` (une ligne `<binaire> <symbole>`) ; la base est relevée ici sur les binaires
    d'aujourd'hui (attendue vide ; un symbole importé par gpui y est écrit avec sa raison, et la feature gpui
    `screen-capture` reste coupée : `cargo tree -e features -i gpui` le montre). J12b et J12e relancent le script ;
    J12i T2 en fait le test `no_tcc_outside_helper`.
  - **Amendement (pré-vol J12, C9)** : le script retire le `_` de tête des symboles Mach-O et le préfixe `_OBJC_CLASS_$_` avant de
    comparer (`nm -u` écrit `_AXIsProcessTrusted`) ; la liste gagne `CGPreflightPostEventAccess`,
    `CGRequestPostEventAccess`, `CGPreflightScreenCaptureAccess`, `SCScreenshotManager`, `SCStream`, et
    `CGWindowListCopyWindowInfo` après la base gpui (J12i T2 Step 0) ; il échoue aussi si `otool -L` montre
    `ScreenCaptureKit.framework` lié à l'app, au démon ou à `nyris-pty-host`. Le test rouge vérifie aussi un binaire
    lié à `SCShareableContent` (classe ObjC).
- [ ] **Step 1 : tests rouges** : `phys_footprint_plausible` (macOS : entre 1 Mio et 64 Gio, et ≤ `resident_bytes` × 4) ;
  `children_inherit_no_fds` ; `pipe_and_data_dir_acl` (Windows) ; `./scripts/check-tcc-symbols.sh` sur un binaire de
  test lié à `AXIsProcessTrusted` (créé par le test dans un dossier temporaire) → sortie 1.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 phys_footprint children_inherit` → FAIL.
- [ ] **Step 3 :** implémenter ; relever la base (`nice -n 10 cargo build -j 3 -p nyris-app -p nyris-daemon -p
  nyris-pty-host` puis le script).
- [ ] **Step 4 :** → PASS ; script vert sur les trois binaires ; clippy Windows du démon.
- [ ] **Step 5 :** commit « aides natives : empreinte mémoire, ACL Windows, enfants sans descripteur, base des symboles TCC ».

### Task 13 : bout en bout, CI `live-engines`, notices, `features.md` (seule)

**Files :** Modify `.github/workflows/ci.yml`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`,
`crates/nyris-cli/tests/browser.rs` ; Test : `browser_survives_app`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `ci.yml` : un travail `live-engines` (macOS et Linux ; Windows : `io_pipes_handles_only` et `pipe_and_data_dir_acl`
    dans le travail Windows existant) : installe Chrome stable par l'action du runner, puis `nice -n 10 cargo test -j 3
    -p nyris-daemon --features live-engines -- --test-threads=1` ; un seul Chrome à la fois.
  - `tests/browser.rs` (CLI, démon réel, Chrome réel sous `live-engines`) : `browser_survives_app` (sans app : `tab
    create`, `goto` vers la page du test, `screenshot` → PNG ; `tab list --json` montre l'onglet) ; `browser_pipe_only`
    (moteur lancé : `lsof -a -p <pid> -iTCP -sTCP:LISTEN` (macOS), `ss -ltnp` (Linux) → aucun port en écoute) ;
    `engine_launch_budget` (lancement d'un moteur ≤ 1,5 s, médiane de 3, spec §5.27).
  - `THIRD_PARTY_NOTICES.md`, section Orca : « formes des commandes `tab`, `tab profile`, `goto`, `screenshot` ; règle
    « jamais `Storage.clearDataForOrigin` sans hôte » ; Memory Saver à 4 h ; dossier et règles des téléchargements ;
    régulateur d'images et qualité selon le mouvement ; règle des descripteurs de `provider-exec` ».
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire les trois tests de bout en bout → FAIL (avant l'ajout du travail CI, lancés à la main sous
  `live-engines`).
- [ ] **Step 2 :** CI, notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-chrome`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  clippy du workspace, clippy Windows du démon, `cargo fmt --all --check`, `./scripts/check-tcc-symbols.sh` → verts.
- [ ] **Step 4 :** commit « J12a : bout en bout, CI live-engines, notices, features.md ».

## `docs/features.md` : lignes de J12a

| Ligne | Après J12a | Tâche |
|---|---|---|
| 708 navigateur par espace | `[~]` « Chrome installé, sans tête, piloté par CDP sur un tube ; onglets par espace, historique, téléchargements (J12a) ; barre, zoom, outils, émulation : J12b » | 4, 7, 9 |
| 709 profils, import, identité, clés USB | `[~]` « profils isolés à Nyris, `agent_access`, identité (J12a) ; clés USB : J12b (fenêtre détachée) ; authentificateur virtuel : J12c ; import de cookies : J14 (coffre) » | 6 |
| 710 import d'historique et d'extensions | note « → J14 (lecture du profil réel, avec le coffre) » | 13 |
| 711 gestionnaire de mots de passe | note « → J14 (coffre) ; J12 coupe l'enregistrement des mots de passe de Chrome » | 6, 13 |
| 712 DPAPI | note « → J14, avec l'import » | 13 |
| 718 partage en artefact | note « → J14, avec les autres partages par lien » | 13 |
| 489 `tab …`, `tab profile …` | `[~]` « `nyris browser tab list|create|show|current|switch|close|move`, `tab profile …` (J12a) ; `annotations` : J12d ; `extension` : J12c » | 11 |
| 151 espace en veille | note ajoutée « onglets navigateur vidés à la veille (J12a) » | 7 |
| 728 hôte PTY et surveillance des fichiers | `[x]` « J2 (`nyris-pty-host`) et J9a (`notify` dans le démon), vérifiés par J12a » | 12 |
| 729 aides macOS | `[~]` « empreinte mémoire (`ri_phys_footprint`), propriétaire du socket, touche morte : vérifiés et complétés (J12a) ; disposition du clavier : J12i ; barre des menus, état des notifications, geste d'historique, ShipIt : J14 » | 12 |
| 730 aides Windows | `[~]` « binaire de hook (J6), ACL du tube et du dossier testées en CI (J12a) ; lanceur de la CLI, registre, notifications, DPAPI : J14 » | 12 |
| 731 aides Linux | note « → J14 (badge du lanceur ; vérification à la main du presse-papiers) » | 13 |
| 732 verrou de journal, `provider-exec` | `[~]` « règle de `provider-exec` appliquée à tout enfant durable (`spawn_durable`) et testée (J12a) ; verrou de journal : J14 » | 4, 12 |

Si le tube échoue sous Windows (les deux voies, §8 « Tube CDP sous Windows ») : la ligne 708 le note, « navigateur et
export PDF absents sous Windows jusqu'à une voie sans port ». Un `[~]` posé ici passe à `[x]` dans le dernier plan qui
livre sa part.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `BrowserView` branché sur `Screencast::subscribe`, `set_motion`, `last_visible_ms`, `human_nav_until`, bandeau de rebond, toast de plafond | J12b T1, T3, T5 |
| `BrowserDownloadOpen` (confirmation d'un `launchable`), `BrowserDownloadRemove`, étagère | J12b T8 |
| Autorisations de site (écriture de `browser_site_grants`), zoom par site (`browser_site_zoom`) | J12b T5, T12 |
| Cartes dessinées (gabarit partagé), page « Mise en place » et sa ligne `BrowserEngineInfo` | J12b T14 |
| Carte `browser_profile` (`ask` par session) : `ApprovalCards::open` + `on_answer` qui remplit `SessionGrants` | J12c T9 |
| Refus des cibles privilégiées et non-pages, lectures refusées sur un onglet `poisoned` | J12c T9 |
| `upload_paths` pour le verbe `upload` ; `browser_download_save` pour `download save` | J12c T3, T8 |
| Profil jetable « Aperçu » (sans cookies, réseau coupé) sur le même `Engines` | J12e T5, T11 |
| `spawn_durable` pour l'aide, les workers et les ponts | J12g T2, J12i T2, J12k T2/T4 |
| Script `check-tcc-symbols.sh` relancé après VideoToolbox et `objc2-web-kit` ; test `no_tcc_outside_helper` | J12b T15, J12e T12, J12i T2 |
| Portées `control` des requêtes du navigateur, des émulateurs et du computer use sur le lien | J12l T1 |

## Self-review

- **Couverture de la spec** : §5.2 → 3, 4, 5, 6 (identité), 7 ; §5.3 → 6 (bandeau « Les agents lisent ce profil » :
  J12b T14 ; valeur des champs mot de passe : J12c) ; §5.4 → 8, 9 (presse-papiers : J12b, J12c) ; §5.5 image côté démon →
  10 ; §5.7 cible et règle d'espace → 7, 11 ; §5.19 → 4, 12 ; §5.21 lignes profil, port, téléversement, téléchargement →
  6, 8, 9 ; §5.22 codes de J12a → 1 ; §5.23 → 2 ; §5.24 bloc J12a → 1 ; §5.27 premier affichage, lancement → 7, 13 ; §6 :
  `browser_pipe_only`, `browser_default_profile_refused`, `browser_agent_localhost`, `browser_file_scheme`,
  `browser_lna`, `browser_loopback_pivot`, `two_tabs_stream`, `browser_too_large` (5, 10), `browser_rebinding`,
  `browser_password_hidden` (part `Preferences` ; part valeur : J12c), `browser_download_rules`, `browser_upload_guard`,
  `browser_children_fds`, `children_inherit_no_fds`, `browser_survives_app`, tests purs de découverte, d'arguments, de
  tramage, de table des URL, de noms de téléchargement. §7 J12a : treize tâches, une pour une.
- **Types** : `Actor`, `actor`, `may_drive`, `SessionGrants` (6) repris par 7–11 et J12c ; `ApprovalCards::{open,
  on_answer, answer}` (8) repris par J12c, J12f, J12i, J12k ; `spawn_durable`, `DurableSpec`, `Inherit` (4) repris par
  J12g, J12i, J12k ; `Screencast::{subscribe, set_motion}`, `Frame`, `ViewSize` (10) repris par J12b ; `Cdp::call` (5)
  partout ; `upload_paths` (9) par J12b, J12c.
- **Numéros** : `Request` 370–390, `Response` 176–184, `Event` 67–71, `ProjectSettings` 32, `ProjectSettingsSet` 21,
  migration 0017 ; vérifiés au Step 0 de la tâche 1.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs de la spec, tests ; aucun corps hors des listes que la spec fixe (drapeaux,
  plages, motifs, colonnes).
