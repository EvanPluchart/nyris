# J14f — Cycle de vie de l'app : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**. J14f (10 tâches) part
de `j3-projets` **après la fusion de J14c et de J14e**, en parallèle de J14d. Le second fusionné des deux garde les
lignes des deux (liste de la table de J14a). Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** Nyris se comporte en app de bureau complète.
- `nyris` est dans le `PATH` sous macOS et Linux, et `nyris doctor` dit si c'est le bon.
- Une seule app par profil : un second lancement passe ses arguments à l'app ouverte. `nyris open <chemin|URL>` fait de
  même.
- Un dossier ou un fichier ouvert depuis l'OS arrive au bon endroit.
- Les liens `nyris://` naviguent ou préremplissent, jamais plus.
- « Ouvrir dans » propose les apps installées.
- « Désinstaller Nyris… » montre un plan puis l'applique, étape par étape.
- Une liste « Pour commencer », des astuces d'une ligne, une page « Nouveautés » après une mise à jour, et « À propos »
  avec la ligne de l'étoile.

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/deep_link.rs` (analyse pure des liens) et `single_instance.rs` (verrou).
- **Démon** : `crates/nyris-daemon/src/lifecycle/{mod.rs,open.rs,uninstall.rs}`.
  - `open.rs` : vérifie une cible (chemin, lien) contre les projets connus, puis la relaie à l'app par `AppRelay`
    (J8a).
  - `uninstall.rs` : plan et exécution.
- **App** : `crates/nyris-app/src/lifecycle/` :
  - `open_route.rs` : routage d'une cible vers un projet, un espace, l'éditeur ou les fichiers hors projet ;
  - `cli_install.rs` : `nyris` dans le `PATH` ;
  - `open_in_apps.rs` : détection des apps ;
  - `uninstall_view.rs`, `onboarding.rs`, `tips.rs`, `whats_new.rs`, `about.rs`.
- **CLI** : `crates/nyris-cli/src/{open.rs,uninstall.rs}` ; `doctor.rs` (J11k) complété.

**Tech Stack :** Rust 1.100.1, `std::fs::File::try_lock` (verrou de fichier de la bibliothèque standard), gpui 0.3
(`App::on_open_urls`), `objc2-app-kit` (J6c), `windows` (registre), `serde_json`. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.14 entière, §5.13 (étoile), §5.29 (`nyris uninstall`, `nyris open`, `doctor`), §5.33 (plan de
  désinstallation navigable) ;
- §6 : liens `nyris://`, `uninstall_plan`, `deep_link_routes`, liste « Pour commencer » ;
- §7 J14f ; §8.1 l. 795–797, 805, 806, 812, 818, 819, « À propos » ; §8.2 J8 (« Installer `nyris` dans le PATH ») ;
- §9.

Contrôle du constructeur : `.superpowers/sdd/j14-spec-builder-check.md`.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/main/cli/` : pose de `orca` dans le `PATH`, invite d'administrateur par `osascript` ;
- `src/main/startup/` : fichiers ouverts depuis l'OS ;
- `src/main/external-editors/` : liste des apps et identifiants de paquet, crédités ;
- `src/main/uninstall/` : forme du plan, étapes qui continuent après un échec ;
- `src/renderer/src/components/onboarding/` : idées seulement ;
- `src/renderer/src/components/window-ownership/`.
Les formats viennent de cette source, jamais des données du propriétaire.

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- **Portée de la désinstallation.** La règle des portées de J14a range « désinstaller » sous `SCOPE_HUMAN_GESTURE`.
  Mais `human_gesture` de J11a1 est vrai pour une machine de bureau liée : elle pourrait désinstaller Nyris à
  distance. `UninstallApply` est donc `SCOPE_LOCAL_ONLY` et son bras exige en plus le geste humain local
  (`confirm::human_gesture` ; un agent sort avec 3). La même règle s'applique à `VaultSet` (J14i). La table de J14a est
  amendée dans ce commit.
- **`update.proto`, section `// J14f`** : aucun champ n'y est pris (réserve 70–79). « Nouveautés » lit les notes par
  `UpdateNotesGet` (J14b, 643) ; la version déjà montrée est un réglage de l'app.
- **Apps « Ouvrir dans »** : détectées par l'app, pas par le démon. Identifiants de paquet, registre et `.desktop` sont
  ceux de la machine de l'écran. La recherche dans le `PATH` de connexion de J9 reste au démon.

## Numéros (bloc de J14f dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 666 `open_target` (LOCAL_ONLY), 667 `uninstall_plan` (LOCAL_ONLY), 668 `uninstall_apply` (LOCAL_ONLY + geste humain local) | 669…673 |
| `Response` | 317 `open_target_result`, 318 `uninstall_plan`, 319 `uninstall_report` | 320 |
| `Event` | 129 `uninstall_progress` | — |
| `AppCommand` | 35 `app_open_target`, 36 `app_quit_for_uninstall` | 37…38 |
| Champs ajoutés (J0–J13) | `FileRef` 450 `loose_path` (seulement si J9 n'accepte pas de chemin hors racine, Step 0 de T4) | 451…459 |
| Migration | aucune | — |

Capacité : `lifecycle.v1` (`CAP_LIFECYCLE`). Codes (sortie 1) : `deep_link_invalid`, `deep_link_unknown_path`,
`open_target_refused`, `uninstall_partial`, `path_link_failed`. Ils s'ajoutent à la liste de J14a (amendement porté
par ce commit de plan). Repris : `app_unavailable` (J8a), `confirmation_required` (3), `human_required`.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Un lien ne fait que naviguer ou préremplir.** Aucune requête de mutation ne part d'un lien `nyris://` ni d'un
  argument de lancement : ajouter un projet, envoyer un message ou appairer restent un clic de l'humain dans l'app
  (test `deep_link_routes`). Paramètre inconnu ignoré ; chemin hors des projets connus refusé (« Ce lien vise un dossier
  inconnu ») ; 8 Kio au plus.
- **La désinstallation ne touche que ce qui est marqué « Nyris ».** Hooks : `is_ours` de J6b. Skills :
  `skill_installs` (J8c). Serveurs MCP : journal des écritures de J8d. Jamais une entrée non marquée, jamais une entrée
  d'Orca (hooks d'Orca, CLI `orca`, service `orcad`). Une étape qui échoue est rapportée avec son détail, et les autres
  continuent.
- **Les données sont gardées par défaut.** « Supprimer aussi mes données » est une case non cochée. Elle n'agit
  qu'après la saisie du nom du dossier, et seulement sur `NYRIS_HOME`, résolu et canonique, jamais sur un dossier
  parent.
- **Tests de désinstallation et d'ouverture dans un `HOME` temporaire.** Aucun implémenteur ne lit
  `~/Library/Application Support/orca`, `~/.orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un trousseau ou un identifiant de
  sa machine. Les configurations d'agents des tests sont écrites par le test.
- **Jamais `sudo` lancé par Nyris.** L'élévation pour `/usr/local/bin` passe par l'invite du système (`osascript … with
  administrator privileges`), avec des arguments cités par `quoted form of`.
- **Textes d'interface** en français, accent unique `#e0a458`, direction « Atelier ». Aucune visite en surimpression,
  aucune bulle.

## Review Focus

1. **Un lien venu du web.** `nyris://open?project=../../etc`, `file=/Users/x/.ssh/id_ed25519`, paramètre de 9 Kio,
   `nyris://prompt?text=…&send=1`, `nyris://pair?…` : refusé, ignoré ou prérempli ; aucune requête de mutation n'est
   envoyée. → T5 (`deep_link_parse_cases`, `deep_link_routes`).
2. **La désinstallation retire trop.** Configuration de Claude avec un hook de Nyris, un hook d'Orca et un hook de
   l'utilisateur : seul celui de Nyris part. `NYRIS_HOME` résolu par un lien symbolique vers `~` : « Supprimer mes
   données » refuse. Hôte SSH injoignable : listé, pas bloquant. → T7 (`uninstall_plan`, `uninstall_data_guard`,
   `uninstall_continues_after_failure`).
3. **Un second lancement qui ouvre deux apps.** Deux lancements simultanés : un seul prend le verrou, l'autre relaie ses
   arguments et sort ; le verrou d'une app tuée est repris. → T3 (`single_instance_race`, `stale_lock_reclaimed`).
4. **Un fichier ouvert depuis l'OS hors des projets.** Il s'ouvre dans « Fichiers hors projet », lisible seulement par
   l'app locale. Un chemin donné par un lien n'ouvre jamais un fichier hors projet. → T4 (`os_open_routes`,
   `loose_file_only_from_os`).
5. **`nyris` dans le `PATH` qui pointe ailleurs.** Le lien vise une app traduite (`AppTranslocation`, `.dmg` monté) :
   refus, avec « Déplacez Nyris dans Applications ». `doctor` signale un `nyris` d'une autre installation. → T2
   (`cli_link_target_checked`, `doctor_path_line`).

---

### Task 1 : contrat, capacité `lifecycle.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14f T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14f' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Modify `proto/nyris/v1/{daemon.proto,cli.proto,files.proto}` (fichier de `FileRef` relevé au Step 0),
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Create `crates/nyris-daemon/src/lifecycle/
mod.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : la table de J14a ; `(nyris.scope)` (J11a1) ; `AppCommand` (J8a).
- Produces :
  - `daemon.proto`, section `// J14f` :
    - `OpenTarget { repeated string paths = 1; string url = 2; bool focus = 3; string origin = 4; }` (`origin` :
      `os`, `cli`, `second_instance`, `link`) → `OpenTargetResult { bool relayed = 1; repeated string refused = 2;
      string reason = 3; }` ;
    - `UninstallPlan { bool delete_data = 1; }` → `UninstallPlanResult { repeated UninstallStep steps = 1; string
      nyris_home = 2; repeated string warnings = 3; }` ;
    - `UninstallStep { string id = 1; string kind = 2; string label = 3; string detail = 4; bool selected = 5; string
      status = 6; string error = 7; }` (`kind` : `agent_hooks`, `statusline`, `skills`, `mcp`, `cli_path`, `service`,
      `listen`, `ssh_host`, `vault`, `bin`, `update`, `scheme`, `processes`, `data`, `bundle`) ;
    - `UninstallApply { repeated string step_ids = 1; bool delete_data = 2; string confirm_home_name = 3; }` →
      `UninstallReport { repeated UninstallStep steps = 1; bool partial = 2; }` ;
    - `UninstallProgress { UninstallStep step = 1; }` ;
  - `cli.proto` : `AppOpenTarget { repeated string paths = 1; string url = 2; repeated string loose_tokens = 3; }` (35),
    `AppQuitForUninstall {}` (36) ;
  - `server.rs` : `CAP_LIFECYCLE = "lifecycle.v1"` ; 666…668 rendent `capability_missing` jusqu'à leur tâche ;
  - `output.rs` : les cinq codes → 1.
- [ ] **Step 0 :** numéros 666…673, 317…320, 129, `AppCommand` 35…38 et champs 450…459 libres ; J14c et J14e
  fusionnés.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` (666, 667, 668 → `SCOPE_LOCAL_ONLY`) ;
  `every_request_has_explicit_scope` ; `every_app_command_has_handler` (35, 36, si le test de J8a existe).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  scope every_app_command` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon
  (`nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`).
- [ ] **Step 5 :** commit « cycle de vie : contrat, capacité lifecycle.v1 ».

### Task 2 : `nyris` dans le `PATH` (macOS, Linux), `doctor`

**Files :** Create `crates/nyris-app/src/lifecycle/{mod.rs,cli_install.rs}` ; Modify
`crates/nyris-app/src/{menus.rs,commands.rs}`, `crates/nyris-cli/src/doctor.rs` (J11k), `packaging/linux/` (lanceur
de l'AppImage, chemin relevé au Step 0) ; Test : `#[cfg(test)]` de `cli_install.rs`, `assert_cmd` de `doctor`.

**Interfaces :**
- Consumes : chemin du paquet de l'app (`NSBundle.mainBundle`, `std::env::current_exe`) ; entrée `AppRun` de
  l'AppImage (J14a T7) ; `NYRIS_CLI` (J8a).
- Produces :
  - `cli_install.rs` :
    - `pub fn link_target(bundle: &Path) -> Result<PathBuf, LinkRefusal>` (pur) : `<bundle>/Contents/MacOS/nyris` ;
      paquet sous `/Volumes/` ou un chemin `AppTranslocation` → `LinkRefusal::NotInstalled` (« Déplacez Nyris dans
      Applications, puis recommencez ») ;
    - `pub fn osascript_line(target: &Path, link: &Path) -> String` (pur) : `do shell script "mkdir -p " & quoted form
      of "/usr/local/bin" & " && ln -sf " & quoted form of "<cible>" & " " & quoted form of "<lien>" with
      administrator privileges` ;
    - `pub fn install(cx)` : `/usr/local/bin` inscriptible → `symlink` direct ; sinon `osascript` ; lien existant vers
      une autre cible → « Remplacer le `nyris` existant (<cible>) ? » ; échec → `path_link_failed` avec la sortie ;
    - Linux AppImage : `~/.local/bin/nyris` → lanceur `~/.local/share/nyris/nyris-cli` (script `sh` qui lit
      `~/.local/share/nyris/appimage-path`, mis à jour par l'AppImage à chaque lancement depuis `$APPIMAGE`, puis
      `exec "$appimage" cli "$@"`) ; `~/.local/bin` absent du `PATH` → la phrase qui le dit ;
    - `.deb`, `.rpm`, Windows : rien (posé par le paquet, J14a) ; la commande du menu est masquée ;
  - menu de l'app : « Installer la commande nyris… » (macOS, AppImage) ;
  - `doctor.rs` : ligne « PATH » : `which nyris` résolu (liens suivis) comparé à la CLI de l'app installée (`NYRIS_CLI`
    ou chemin connu par OS) → « ok », « absent : Installer la commande nyris (menu Nyris) », « autre installation :
    <chemin> » ; JSON : `{ "path": { "found", "resolved", "expected", "ok" } }`.
- [ ] **Step 0 :** `AppRun` de J14a T7 : comment l'AppImage lance la CLI (sous-commande `cli` ou `argv[0]`) ; si rien
  n'existe, l'ajouter à `AppRun` dans cette tâche ; forme actuelle de `doctor --json` (J11k).
- [ ] **Step 1 : tests rouges** : `cli_link_target_checked` (`/Applications/Nyris.app` → cible ;
  `/Volumes/Nyris/Nyris.app` et `…/AppTranslocation/…` → refus) ; `osascript_line_quoted` (chemin avec espace et
  apostrophe) ; `appimage_launcher_follows_move` (script lancé avec un `appimage-path` qui change → la nouvelle cible) ;
  `doctor_path_line` (`PATH` de test : absent, bon, autre installation ; texte et JSON).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-cli -- --test-threads=3 cli_link osascript_line
  appimage_launcher doctor_path` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « cycle de vie : commande nyris dans le PATH, ligne PATH de doctor ».

### Task 3 : instance unique, relais des arguments, `nyris open`

**Files :** Create `crates/nyris-runtime/src/single_instance.rs`, `crates/nyris-daemon/src/lifecycle/open.rs`,
`crates/nyris-cli/src/open.rs` ; Modify `crates/nyris-app/src/main.rs`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` des fichiers créés, `tests/lifecycle.rs` du démon.

**Interfaces :**
- Consumes : `Paths` (`NYRIS_HOME`) ; `AppRelay::send` (J8a) ; `ensure_daemon` (J0, J14b) ; projets (J3).
- Produces :
  - `single_instance.rs` : `pub fn acquire(home: &Path) -> Result<InstanceLock, Held>` (`<NYRIS_HOME>/app.lock`,
    `File::try_lock` ; le verrou de l'OS tombe avec le processus, donc une app tuée ne bloque rien) ;
  - app `main.rs` : `acquire` avant toute fenêtre ; `Held` → `OpenTarget { paths: argv, url, focus: true, origin:
    "second_instance" }` envoyé au démon, puis sortie 0 ; démon injoignable → message d'erreur du système et sortie 1 ;
  - `open.rs` (démon) : `OpenTarget` servi :
    - chaque chemin canonisé ; un chemin dans un projet connu, ou un dossier quelconque venu de l'OS ou de la CLI, est
      relayé ; un fichier hors projet venu de l'OS ou de la CLI reçoit un jeton `loose` (T4) ;
    - `url` analysée par `deep_link::parse` (T5) ;
    - relais `AppOpenTarget` par `AppRelay::send` ; app absente → `app_unavailable` ;
  - CLI `open.rs` : `nyris open <chemin|URL>…` et `nyris <URL nyris://>` → `OpenTarget { origin: "cli" }` ;
    `app_unavailable` → lance l'app avec les arguments (macOS `open -b dev.nyris.app --args …`, Windows le lanceur
    `Nyris.exe` de J14a, Linux le binaire de l'app connu par `NYRIS_CLI`) ;
  - app : `AppOpenTarget` reçu → `cx.activate(true)`, fenêtre au premier plan, routage (T4, T5).
- [ ] **Step 0 :** identifiant de paquet réel (`CFBundleIdentifier` de J14a T3) ; nom de `AppRelay::send` et du bras
  `AppCommand` de l'app (J8a).
- [ ] **Step 1 : tests rouges** : `single_instance_race` (deux `acquire` dans deux processus enfants → un seul `Ok`) ;
  `stale_lock_reclaimed` (enfant tué → `acquire` réussit) ; `open_target_relayed` (démon de test, faux client app →
  `AppOpenTarget` reçu avec les chemins) ; `open_target_app_unavailable` ; CLI : `open_path_and_url` (texte et JSON).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 single_instance stale_lock open_target open_path` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cycle de vie : instance unique par profil, relais des arguments, nyris open ».

### Task 4 : ouvrir depuis l'OS (Dock, « Ouvrir avec », arguments)

**Files :** Create `crates/nyris-app/src/lifecycle/open_route.rs` ; Modify `crates/nyris-app/src/main.rs`,
`crates/nyris-app/src/open_file.rs` (J9), `crates/nyris-daemon/src/files/` (jeton `loose`, si le Step 0 le demande) ;
Test : `#[cfg(test)]` de `open_route.rs`, `TestAppContext`, `tests/lifecycle.rs`.

**Interfaces :**
- Consumes : `App::on_open_urls` (gpui 0.3 : macOS `application:openURLs:`, URL `file://` comprises) ; `argv`
  (Windows, Linux, et macOS au premier lancement) ; `ProjectAdd` (J3) ; ouverture de l'éditeur (J9 `open_file.rs`) ;
  `OpenTarget` (T3).
- Produces :
  - `open_route.rs` :
    - `pub enum Route { Project { id }, Workspace { id }, AddProject { path, is_git: bool }, File { workspace_id,
      rel: PathBuf, line: u32 }, LooseFile { path, token }, Link(DeepLink) }` ;
    - `pub fn route(target: &Path, projects: &[ProjectInfo], workspaces: &[WorkspaceInfo]) -> Route` (pur) : dossier
      racine d'un projet → `Project` ; dans un espace → `Workspace` ; autre dossier → `AddProject` ; fichier dans un
      espace (le plus profond) → `File` ; sinon `LooseFile` ;
    - `AddProject` → feuille de confirmation (« Ajouter <nom> comme projet ? » ; si ce n'est pas un dépôt git :
      « Ce dossier n'est pas un dépôt git. L'ajouter comme dossier ? ») → `ProjectAdd` au clic seulement ;
    - `LooseFile` → fenêtre « Fichiers hors projet » (une liste, l'éditeur de J9 sur le fichier) ;
  - fichiers hors projet : si J9 accepte déjà un chemin absolu remis par l'app locale, rien d'autre ; sinon `FileRef`
    gagne `string loose_path = 450;`, accepté seulement avec un jeton `loose` émis par `OpenTarget` pour ce chemin
    exact, valable pour la connexion de l'app locale et jusqu'à son départ ;
  - les associations sont déclarées par J14a (macOS `CFBundleDocumentTypes`, Windows NSIS, Linux `.desktop`).
- [ ] **Step 0 :** `on_open_urls` de gpui 0.3 reçoit-il les fichiers déposés sur le Dock (`file://`) ? Le vérifier
  dans `gpui_platform_macos-0.3.0/src/platform.rs` ; sinon, ajouter `application:openFiles:` par `objc2-app-kit` au
  délégué existant de gpui, sans le remplacer. Lire la garde des racines de J9 (`files/` du démon) pour décider du champ
  450.
- [ ] **Step 1 : tests rouges** : `os_open_routes` (les six cas de `route`) ; `add_project_needs_click` (aucune
  `ProjectAdd` sans clic) ; `loose_file_only_from_os` (jeton émis par `OpenTarget { origin: "os" }` → lecture
  permise ; même chemin sans jeton, ou depuis un lien → refusé) ; `loose_token_dies_with_connection`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 os_open
  add_project_needs loose_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cycle de vie : dossiers et fichiers ouverts depuis l'OS ».

### Task 5 : liens `nyris://` (analyse pure, routage)

> **Amendement (pré-vol J14, C17)** : cette tâche porte la ligne 609 de `docs/features.md` (liens de brouillon) :
> `DeepLink::Prompt` gagne `agent`, `model` et `pr` facultatifs, qui préremplissent le brouillon seulement (jamais
> envoyé ; valeur inconnue ignorée, avec une note dans le brouillon). Test `prompt_link_prefills_agent_model_pr`.

**Files :** Create `crates/nyris-runtime/src/deep_link.rs` ; Modify `crates/nyris-app/src/lifecycle/open_route.rs`,
`crates/nyris-daemon/src/lifecycle/open.rs` ; Test : `#[cfg(test)]` de `deep_link.rs`, `tests/lifecycle.rs`.

**Interfaces :**
- Consumes : projets et espaces (J3) ; brouillon du composer (J7d) ; offre d'appairage (J11a2) ; page de connexion d'un
  connecteur (J13f) ; page d'un bot (J13d) ; `open_settings_at`, `PageId` et recherche (J14c).
- Produces :
  - `deep_link.rs` :
    - `pub enum DeepLink { Open { project: String, workspace: Option<String>, file: Option<String>, line: Option<u32>
      }, Prompt { project: Option<String>, workspace: Option<String>, text: String }, Pair { offer: String }, Connect {
      connector: String }, Bot { handle: String }, Settings { page: Option<String>, q: Option<String> } }` ;
    - `pub fn parse(url: &str) -> Result<DeepLink, LinkError>` (pur) : schéma `nyris` seulement ; hôte parmi `open`,
      `prompt`, `pair`, `connect`, `bot`, `settings` ; 8 Kio au plus ; paramètres décodés une seule fois ; paramètre
      inconnu ignoré (dont `send`, `run`, `confirm`) ; `file` relatif, sans `..` ni racine ; `line` 1…10⁷ ;
  - démon `open.rs` : `Open` : `project` doit être un identifiant ou un chemin de projet connu, sinon
    `deep_link_unknown_path` (« Ce lien vise un dossier inconnu ») ; `file` canonisé sous la racine de l'espace ;
  - routage dans l'app (aucune requête de mutation) :
    - `Open` → l'espace, puis le fichier à la ligne ;
    - `Prompt` → le composer prérempli, **jamais envoyé** ;
    - `Pair` → la feuille d'appairage de J11a2, confirmée sur l'hôte ;
    - `Connect` → la page de connexion du connecteur ;
    - `Bot` → la page du bot ;
    - `Settings` → `open_settings` sur la page, recherche préremplie.
- [ ] **Step 0 :** noms réels des points d'entrée : brouillon du composer (J7d), feuille d'appairage (J11a2), page d'un
  connecteur (J13f), page d'un bot (J13d).
- [ ] **Step 1 : tests rouges** : `deep_link_parse_cases` (chaque forme ; paramètre inconnu ; `file=../x` ; `file=/x`
  ; 8 Kio + 1 ; double encodage `%252e%252e` resté littéral ; schéma `http`) ; `deep_link_routes` (démon de test,
  chaque lien → seul `AppOpenTarget` relayé ; un enregistreur de requêtes prouve qu'aucune requête de `mutates()` n'est
  partie) ; `deep_link_unknown_project` ; `prompt_never_sent` (app : texte dans le composer, aucun `ChatSend`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-app --
  --test-threads=3 deep_link prompt_never` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cycle de vie : liens nyris:// analysés et routés sans action ».

### Task 6 : « Ouvrir dans »

**Files :** Create `crates/nyris-app/src/lifecycle/open_in_apps.rs` ; Modify `crates/nyris-app/src/external_open.rs`
(J9), `crates/nyris-app/src/settings_window/` (page de l'éditeur ou Général, relevée au Step 0), `registry.rs` (J14c),
`THIRD_PARTY_NOTICES.md` (crédit d'Orca `external-editors`) ; Test : `#[cfg(test)]` des deux fichiers.

**Interfaces :**
- Consumes : `OpenIn`, `open_in_entries`, `OPEN_IN_MAX` (J9) ; `ExternalEditorList` (J9, recherche dans le `PATH`).
- Produces :
  - `open_in_apps.rs` :
    - `pub struct KnownApp { pub label: &'static str, pub mac_bundle: &'static [&'static str], pub win_exe: &'static
      [&'static str], pub desktop_ids: &'static [&'static str] }` ; `pub static KNOWN: &[KnownApp]` : VS Code,
      Cursor, Zed, JetBrains (IntelliJ IDEA, WebStorm, PyCharm, RustRover, GoLand), Xcode, Sublime Text, Finder ou
      Explorateur ou gestionnaire de fichiers, Terminal, iTerm, Ghostty, Warp (identifiants repris d'Orca, crédités) ;
    - `pub fn detect() -> Vec<DetectedApp>` : macOS `NSWorkspace URLForApplicationWithBundleIdentifier:` ; Windows
      clés `App Paths` de `HKCU` et `HKLM` (`windows`) ; Linux fichiers `.desktop` des dossiers XDG ;
    - lancement : macOS `open -b <id> <chemin>` ; Windows l'exécutable avec le chemin ; Linux la ligne `Exec=` du
      `.desktop`, codes `%f %F %u %U` remplacés par le chemin, les autres retirés, sans shell ;
  - `OpenIn` gagne `kind: OpenInKind { Command(String), App { id: String } }` ; `editor.openIn` lit l'ancienne forme
    `{label, command}` telle quelle ;
  - réglage : apps cochées, ordre (glisser ou flèches au clavier), app par défaut du bouton, « Ajouter une app… »
    (sélecteur de fichier : `.app`, `.exe` ou exécutable) ; 8 au plus (J9).
- [ ] **Step 0 :** page de réglage où J9 a mis `editor.openIn` ; forme exacte des identifiants dans
  `src/main/external-editors/` d'Orca.
- [ ] **Step 1 : tests rouges** : `known_apps_table` (identifiants non vides, libellés uniques) ;
  `desktop_exec_substitution` (`code %F` → `code <chemin>` ; `%k` retiré ; guillemets de la spécification
  freedesktop) ; `open_in_old_form_read` ; `open_in_order_and_default` (app : ordre gardé, bouton = défaut).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 known_apps desktop_exec open_in_` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « cycle de vie : Ouvrir dans, apps détectées et réglables ».

### Task 7 : désinstallation (plan, exécution, CLI)

**Files :** Create `crates/nyris-daemon/src/lifecycle/uninstall.rs`, `crates/nyris-app/src/lifecycle/
uninstall_view.rs`, `crates/nyris-cli/src/uninstall.rs` ; Modify `crates/nyris-daemon/src/server.rs`,
`crates/nyris-app/src/{menus.rs,commands.rs}`, `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de
`uninstall.rs`, `tests/lifecycle.rs`, `assert_cmd`.

**Interfaces :**
- Consumes :
  - J6b : `apply_hooks(…, enable: false)`, `chain_statusline(…, enable: false)`, `is_ours`, pour chaque agent intégré ;
  - J8c : `Db::skill_installs` et le retrait d'une installation ;
  - J8d : journal des écritures locales (`mcp.localWrites`) et le retrait par le code de l'agent ;
  - T2 (lien du `PATH`) ;
  - J11b : `service uninstall`, coupure du partage ;
  - J11i : `ManagedServerAction { action: FORGET, uninstall: true }` hôte par hôte ;
  - J14i (si `vault.v1`) : `VaultList`, `VaultDelete` ;
  - J14b : `bin/`, `update/`, `Nyris.exe --setup uninstall` (J14a T5) ;
  - `confirm::human_gesture` (J11a1).
- Produces :
  - `uninstall.rs` :
    - `pub(crate) fn plan(state, delete_data: bool) -> UninstallPlanResult` : une étape par chose trouvée, dans
      l'ordre du §5.14 ; une étape sans objet n'apparaît pas ; hôte injoignable → étape listée, `detail` « injoignable :
      sera oublié sans désinstallation distante » ;
    - `pub(crate) async fn apply(state, req)` : bras de `UninstallApply` ; connexion distante refusée par la portée ;
      `human_gesture` local faux → `confirmation_required` (3) ; chaque étape émet `UninstallProgress` ; une étape qui
      échoue garde son erreur et la suite continue ; `partial` si une a échoué ; les étapes `processes`, `data` et
      `bundle` ne sont **pas** faites par le démon : elles reviennent à l'appelant ;
  - fin, côté appelant (app ou CLI), après le rapport :
    - arrêt du pty-host et du démon (`nyris daemon stop`, J0) ; l'app reçoit `AppQuitForUninstall` si c'est la CLI qui
      désinstalle ;
    - données si cochées : `NYRIS_HOME` canonique, nom saisi égal au nom du dossier, refus si c'est `~`, `/` ou un
      parent de `~` (`uninstall_data_guard`), suppression ;
    - macOS : `Nyris.app` à la corbeille (`NSFileManager trashItemAtURL:`) ; Windows : désinstallateur NSIS lancé
      détaché ; Linux : `.deb` ou `.rpm` → la commande du gestionnaire de paquets montrée (`sudo apt remove nyris`) ;
      AppImage → le fichier supprimé, et `~/.local/bin/nyris` et le lanceur de T2 retirés ;
  - `uninstall_view.rs` : « Désinstaller Nyris… » (menu de l'app) : tableau navigable au clavier (étape, détail, case
    avec son nom) ; « Les terminaux ouverts seront fermés. » ; case « Supprimer aussi mes données » (non cochée) puis
    champ « Tapez <nom du dossier> pour confirmer » ; rapport étape par étape ;
  - CLI `uninstall.rs` : `nyris uninstall --plan` (lecture), `nyris uninstall --yes [--delete-data <nom>]` (geste
    humain : un agent sort avec 3) ; JSON : le rapport.
- [ ] **Step 0 :** vérifier qu'il existe une trace durable de ce que J8d a écrit (`mcp.localWrites`, forme et
  contenu). Si elle ne couvre que des écritures locales, l'étape `mcp` retire seulement les serveurs portant la marque
  de J8d. Les autres sont listés « non retirés : non marqués ». Noms réels des fonctions de J6b, J8c, J11b et J11i.
- [ ] **Step 1 : tests rouges** :
  - `uninstall_plan` (`HOME` temporaire : réglages de Claude avec un hook de Nyris, un d'Orca sous
    `~/.orca/agent-hooks/` et un de l'utilisateur ; une skill posée par J8c et une autre ; un hôte injoignable → plan
    attendu ; après `apply`, seuls le hook et la skill de Nyris ont disparu) ;
  - `uninstall_continues_after_failure` ; `uninstall_data_guard` ; `uninstall_needs_human` (agent → 3) ;
    `uninstall_remote_refused` (lien → `local_only`) ;
  - CLI : `uninstall_plan_json`, `uninstall_yes_flow`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 uninstall_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cycle de vie : désinstallation par plan, étapes marquées seulement ».

### Task 8 : « Pour commencer », astuces, « Nouveautés »

**Files :** Create `crates/nyris-app/src/lifecycle/{onboarding.rs,tips.rs,whats_new.rs}` ; Modify
`crates/nyris-app/src/sidebar/` (emplacement de la liste, relevé au Step 0), les états vides relevés au Step 0,
`crates/nyris-app/src/settings.rs` ; Test : `#[cfg(test)]` des trois fichiers, `TestAppContext`.

**Interfaces :**
- Consumes : `OrcaProfileProbe` (J14d, si `import.orca.v2`) ; agents détectés (J6a) ; autorisation des notifications
  (J6c) ; `cli_install` (T2) ; thème (J14c) ; mode de mise à jour et `UpdateNotesGet` (J14b) ; appairage (J11a2).
- Produces :
  - `onboarding.rs` : liste « Pour commencer » dans la barre de gauche au premier lancement : importer depuis Orca (si
    un profil est trouvé), ajouter un projet, agents détectés (lecture), autoriser les notifications, installer `nyris`
    dans le `PATH` (macOS, AppImage), choisir le thème, mode de mise à jour, appairer un téléphone ; chaque élément
    « Faire » ou « Ignorer » ; état dans `settings.json` (`onboarding.done`, `onboarding.dismissed`) ; la liste
    disparaît quand tout est fait ou fermé ; « Fermer la liste » ; jamais de visite en surimpression ;
  - `tips.rs` : `pub static TIPS: &[(&str /* contexte */, &str /* texte */)]` (« ⌘J saute à n'importe quel espace »…,
    raccourcis lus du registre de J1 et affichés selon l'OS) ; montrés dans les états vides et sous les champs nommés au
    Step 0 ; une ligne, jamais une bulle ;
  - `whats_new.rs` : version installée (J14b) plus récente que `whats_new.last_shown` → onglet non focalisé
    « Nouveautés de <version> » (notes de `UpdateNotesGet`, rendu Markdown de J9 `TextView::markdown`) une fois ; case
    « Ne plus ouvrir » (`whats_new.disabled`) ; la ligne de l'étoile (T9) en bas, seulement pour la première mise à jour
    (`whats_new.star_shown`).
- [ ] **Step 0 :** emplacement de la liste dans la barre de gauche (J3b) ; états vides existants (`grep -rn "empty" crates/
  nyris-app/src --include=*.rs | head`) et champs qui reçoivent une astuce (palette, projets, terminal, chat) ; nom de
  la requête de J14d (`OrcaProfileProbe`, 653) : si J14d n'est pas fusionné, l'élément « importer » est masqué.
- [ ] **Step 1 : tests rouges** : `onboarding_list_lifecycle` (premier lancement → visible ; tout ignoré → disparue ;
  relancée → absente) ; `onboarding_hides_unavailable` (sans `import.orca.v2` → pas d'élément « importer ») ;
  `tips_platform_shortcut` ; `whats_new_once` (mise à jour → un onglet non focalisé ; relance → aucun ;
  `whats_new.disabled` → aucun) ; `star_line_first_update_only`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 onboarding_ tips_ whats_new star_line`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : Pour commencer, astuces, Nouveautés ».

### Task 9 : « À propos », ligne de l'étoile

**Files :** Create `crates/nyris-app/src/lifecycle/about.rs` ; Modify `crates/nyris-app/src/{menus.rs,commands.rs}`
; Test : `#[cfg(test)]` de `about.rs`.

**Interfaces :**
- Consumes : versions (app : `env!("CARGO_PKG_VERSION")` ; démon, pty-host, protocole : poignée de main et
  `UpdateStatus` de J14b ; CLI : `nyris --version` du binaire connu) ; canal et date de publication (J14b) ; `scrub`
  (J14e, `nyris-runtime`) ; constante du dépôt (J14a).
- Produces :
  - fenêtre « À propos de Nyris » (menu de l'app sous macOS, Aide ailleurs) : versions de l'app, du démon, du pty-host,
    de la CLI, du protocole ; canal ; date ; « Copier les informations » (texte passé par `scrub`) ; « Licence MIT »,
    « Notices » (ouvre `THIRD_PARTY_NOTICES.md` livré), « Dépôt » ; ligne « Nyris vous sert ? Une étoile sur GitHub
    aide le projet » avec le lien du dépôt ; aucune invite, aucun compteur.
- [ ] **Step 0 :** chemin de `THIRD_PARTY_NOTICES.md` dans chaque paquet (J14a T3, T5, T7).
- [ ] **Step 1 : tests rouges** : `about_versions_listed` (cinq versions, canal, date) ; `about_copy_scrubbed` (aucun
  chemin personnel dans le texte copié) ; `star_line_no_prompt` (aucun dialogue ni notification ne porte la ligne).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 about_ star_line_no` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : À propos et ligne de l'étoile ».

### Task 10 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/lifecycle.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` (crédits
d'Orca : liste des apps, plan de désinstallation) ; Test : `tests/lifecycle.rs`.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées.
- [ ] **Step 1 : tests** : `lifecycle_e2e` (second lancement simulé → `OpenTarget` → app de test focalisée sur
  l'espace) ; `uninstall_e2e` (`HOME` temporaire complet, plan puis `apply`, rapport, rien hors des marques) ;
  `capability_gates_lifecycle` (sans `lifecycle.v1` : menu de désinstallation masqué, `nyris open` refusé avec la
  phrase de J8a).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète,
  une fois) ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** `docs/features.md` (tableau ci-dessous).
- [ ] **Step 4 :** commit « cycle de vie : bout en bout, features.md ».

## `docs/features.md` : lignes de J14f

| Ligne | Contenu | Tâche | Après J14f |
|---|---|---|---|
| 795 | Accueil, astuces, nouveautés | T8 | `[x]` (« liste Pour commencer, pas de visite ») |
| 796 | Menu « Ouvrir dans » | T6 | `[x]` |
| 797 | Fichiers ouverts depuis l'OS | T4 | `[x]` |
| 805 | `nyris` dans le `PATH` | T2 | partiel : macOS et Linux ici, Windows par J14a ; WSL par **J14j**, qui coche |
| 806 | Désinstallation | T7 | `[x]` |
| 812 | Étoile GitHub | T8, T9 | `[x]` (« une ligne, pas d'invite ») |
| 818 | Instance unique par profil | T3 | partiel : profils nommés par **J14p**, qui coche |
| 819 | Liens `nyris://`, redirection d'un lancement de la CLI | T3, T5 | `[x]` |

« À propos » (J4 §8) n'a pas de ligne propre : la case de J4 qui le renvoie est annotée « J14f T9 ».

> **Amendement (pré-vol J14, C17)** : ligne 609 « Prompt links » ajoutée à ce tableau : T5, `[x]` « `nyris://prompt` :
> texte, projet, espace, agent, modèle, PR ; jamais envoyé (J14f) ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `nyris` dans le `PATH` sous WSL | J14j |
| Profils nommés (un `NYRIS_HOME` par profil, verrou par profil déjà prêt) | J14p |
| Étape `vault` du plan de désinstallation, si J14i fusionne après J14f | J14i T4 (ajoute l'étape) |
| Chaînes des écrans neufs au catalogue | J14g T2, T3 |
| Grille UX et accessibilité (tableau du plan, liste « Pour commencer ») | J14h |

## Self-review

- **Couverture de la spec** : §5.14 point par point → `PATH` (T2), instance unique et redirection de la CLI (T3),
  ouvrir depuis l'OS (T4), liens (T5), « Ouvrir dans » (T6), désinstallation et chacune de ses puces (T7), accueil,
  astuces, nouveautés (T8), « À propos » (T9) ; §5.13 étoile (T8, T9) ; §5.33 plan navigable (T7).
- **Numéros** : dans le bloc de J14f ; 669…673, 320, `AppCommand` 37…38, 451…459 en réserve ; 450 seulement si le
  Step 0 de T4 le demande.
- **Pas de place-holder** : les inconnues (gpui `on_open_urls` pour les fichiers, trace des écritures de J8d,
  lanceur de l'AppImage) sont au Step 0 avec leur repli.
- **Cohérence des noms** : `OpenTarget`, `AppOpenTarget`, `Route`, `DeepLink`, `UninstallStep`, `KnownApp` gardent le
  même nom d'une tâche à l'autre.
