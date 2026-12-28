# J11l — Environnements à recettes : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** treizième et dernier plan de J11 (spec §7), **après J11i** (dont il emploie le pont et l'installation)
et après la fusion de J11j et J11k (`DoctorReport`, stationnement). Il donne à un espace sa propre machine, construite
par une recette du dépôt (`environmentRecipes` de `orca.yaml` ou `nyris.yaml`) ou d'un plugin (`vmRecipes`) : pilote
`shell` dont chaque script tourne dans un terminal visible, sortie JSON qui dit comment joindre la machine (`ssh` ou
`exec`), jonction par le pont de J11i, confiance des recettes par J3c, cycle de vie, docteurs, plugin Multipass livré.
J11 est fini après ce plan.

**Goal :** à la fin de J11l, « Exécuter sur : multipass » crée un espace dont la machine se construit sous les yeux
(terminal du script `create`), se rejoint par `multipass exec` et le pont de J11i, apparaît comme une machine dans la
barre de gauche (J11f) ; « Mettre en veille » stationne ses terminaux puis la suspend ; « Réveiller » la reprend et
lance `scripts.refresh` si le dépôt a pris du retard ; « Détruire la machine » se confirme ; une recette non approuvée
ne tourne jamais ; `nyris vm recipe doctor` et `nyris vm env doctor` disent ce qui manque.

**Architecture :**
- **Protocole** : section `// J11l` de `hosts.proto` ; capacité `environments.v1` (`CAP_ENVIRONMENTS`) ; `Request`
  358–369, `Response` 172–175 (et `DoctorReport` 169 de J11k, repris), `Event` 65–66, `ProjectSettings` 30–31,
  `ProjectSettingsSet` 19–20, champs 180–189 de messages existants, 90–99 de `RemoteHost` (table de J11a1).
- **Démon** : module neuf `crates/nyris-daemon/src/environments/{mod.rs,recipes.rs,driver.rs,output.rs,join.rs,
  lifecycle.rs,doctor.rs}`, `crates/nyris-daemon/src/db/environments.rs` ; `projects/{config.rs,trust.rs}` (J3c) ;
  `ssh/install.rs` (J11i) généralisé à un transport `exec` ; `load/doctor.rs` (J11k) sert `profile = "env"`.
- **Runtime** : `crates/nyris-runtime/src/plugin_manifest.rs` (J8e : `vmRecipes` accepté en profil `declarative`) ;
  plugin livré `crates/nyris-runtime/plugins/multipass/` ; skill livrée
  `crates/nyris-runtime/skills/nyris-per-workspace-env/SKILL.md`.
- **CLI** : `crates/nyris-cli/src/{environment.rs,vm.rs}`. **App** : « Exécuter sur : <recette> » (J11f), carte d'état,
  « Mettre en veille », « Réveiller », « Détruire la machine ».

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, `serde_json` (déjà présent) ;
commandes système `ssh` (J11i), `multipass` (plugin livré seulement). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.9 ; §5.10 ; §5.18 (« Exécuter
sur ») ; §5.20 (pont, `-o HostName`, `--`, installation) ; §5.23 (stationnement) ; §5.24 en entier ; §5.27
(`environments`, `remote_hosts.environment_id`) ; §5.28 ligne J11l ; §7 « J11l » ; §8 l. 427, 434, 457, 460, 568,
590–593 et « Reportés vers J11 » (J3 : `environmentRecipes`, `scripts.refresh`). Plans amont :
`2026-12-22-j3c-worktrees-scripts.md` (`hook_trust`, `trust.rs`, `runner.rs`), `2026-12-24-j8e-plugins.md` (profil
`declarative`, `vmRecipes` → « J11 »), `2026-12-24-j8c-skills-rail.md` (skills livrées), `2026-12-24-j11f-plusieurs-
machines.md` (`run_on.rs`, `Tunnels::request`, `ProjectSetupCreate`), `2026-12-24-j11i-hotes-ssh.md` (`SshCall`,
`check_destination`, `install`, `nyris bridge`, `environment.rs`), `2026-12-24-j11k-charge.md` (`DoctorReport`,
`Doctor { profile }`, `Parker`), `2026-12-24-j11j-federation.md` (`--on`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/environment-providers/{environment-provider-driver.ts,
shell-recipe-driver.ts}` (une machine créée mais rejetée est détruite, pas laissée), `src/main/environment-doctor/*`
(`repo-tool-requirements.ts`), `resources/plugins/launch/stablyai.orca-multipass-recipes/*`, `src/cli/specs/vm.ts`,
`skills/per-workspace-env`. Lus pour le comportement ; aucun code copié tel quel.

**Écart avec la spec §7 :** aucun dans l'ordre (huit tâches). Précisions :
- **Sortie d'un script** : le JSON se lit dans le fichier `$NYRIS_RESULT_FILE` (créé par Nyris, 0600) ; à défaut, la
  dernière ligne non vide de la sortie du terminal qui se lit comme un objet JSON. La spec dit « imprime » sans dire
  où ; le fichier évite de confondre une sortie colorée avec le résultat.
- **Portées** : la spec (§5.9) ne classe pas les requêtes `Environment*`. Elles sont classées par famille (J11a1 T6) :
  créer, suspendre, reprendre et réparer un environnement exécutent seulement des scripts **déjà approuvés**, comme
  `SetupRun` (`control`) ; détruire est destructif (geste humain) ; les listes et le docteur d'environnement sont des
  lectures. **Amendement (pré-vol J11, C6)** : créer → `SCOPE_LOCAL_ONLY` (première installation d'un démon
  géré, spec §5.9 l. 535), réparer → `SCOPE_HUMAN_GESTURE` (table ci-dessous).

## Numéros

Table de J11a1, ligne J11l (nombres réels) :
- `Request` **358…369** : 358 `environment_list`, 359 `environment_create`, 360 `environment_suspend`, 361
  `environment_resume`, 362 `environment_destroy`, 363 `environment_recover`, 364 `recipe_doctor`, 365
  `environment_doctor`, 366 `recipe_list`, 367–369 réserve.
- `Response` **172…175** : 172 `environments`, 173 `recipes`, 174–175 réserve ; `DoctorReport` : 169 (J11k), non
  redéclaré.
- `Event` **65…66** : 65 `environment_changed`, 66 réserve.
- `ProjectSettings` **30** `environment_recipes_hash`, **31** `environment_recipes_trusted` ; `ProjectSettingsSet`
  19–20 réserve (l'approbation passe par `HookTrust` de J3c).
- Champs de messages existants (**180–189**) : `OperationResult` 180 `environment_id`.
- `RemoteHost` (`link.proto`) : **90** `environment_id`.
- Aucune migration (`environments`, `remote_hosts.environment_id` de `0016_link.sql`). Capacité `environments.v1`.
- Codes (J11a1) : `env_recipe_untrusted`, `env_failed`, `env_invalid_output` ; réutilisés `ssh_destination_invalid`,
  `install_*`.

**Portées :**

| Requête | Portée |
|---|---|
| `EnvironmentList`, `RecipeList`, `EnvironmentDoctor` | `SCOPE_READ` |
| `EnvironmentSuspend`, `EnvironmentResume`, `RecipeDoctor` | `SCOPE_CONTROL` (scripts approuvés seulement) |
| `EnvironmentCreate` | `SCOPE_LOCAL_ONLY` — **Amendement (pré-vol J11, C6)** : première installation d'un démon géré (spec §5.9) |
| `EnvironmentRecover` | `SCOPE_HUMAN_GESTURE` — **Amendement (pré-vol J11, C6)** : comme `MANAGED_RECOVER` de J11i |
| `EnvironmentDestroy` | `SCOPE_HUMAN_GESTURE` |

## Règles du coordinateur

0. **Aucune recette sans approbation** : un script de recette du dépôt ne tourne qu'avec son empreinte approuvée (J3c,
   genre `environment_recipes`), et chaque changement redemande ; une recette de plugin est approuvée par
   l'installation du plugin (empreinte `declarative` de J8e). Sinon `env_recipe_untrusted`. Propriétaire : **tâche 3**.
1. **La sortie d'une recette est une donnée hostile** : hôte, utilisateur, saut et fichier d'identité passent par
   `check_destination` et `-o …=` (jamais une option libre) ; `exec` est un tableau d'arguments, jamais une chaîne
   pour un shell ; une sortie invalide détruit la machine créée (`destroy`) et rend `env_invalid_output`. Propriétaire :
   **tâches 2, 4**.
2. **Une machine d'environnement se joint par le pont, jamais par une offre d'appairage** : aucun `PairOfferCreate`
   n'est émis pour elle. Propriétaire : **tâche 4**.
3. **Détruire est un geste** : `EnvironmentDestroy` et « Détruire la machine » à la suppression d'un espace passent par
   le geste humain. Propriétaire : **tâche 5**.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8**, une voie (un agent lourd ; plan seul de son créneau).

| Tâche | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{hosts.proto,daemon.proto,link.proto,worktree.proto}`, `nyris-protocol/src/lib.rs`, `nyris-daemon/src/{environments/{mod.rs,recipes.rs},projects/config.rs,server.rs}`, `nyris-runtime/src/plugin_manifest.rs` |
| 2 | `nyris-daemon/src/environments/{driver.rs,output.rs}` |
| 3 | `nyris-daemon/src/projects/trust.rs`, `environments/recipes.rs` |
| 4 | `nyris-daemon/src/{environments/join.rs,ssh/install.rs,ssh/bridge.rs,projects/config.rs}` |
| 5 | `nyris-daemon/src/{environments/lifecycle.rs,db/environments.rs}`, `nyris-app/src/hosts/{run_on.rs,environment_card.rs}` |
| 6 | `nyris-daemon/src/{environments/doctor.rs,load/doctor.rs}`, `nyris-cli/src/vm.rs` |
| 7 | `nyris-runtime/{plugins/multipass/*,skills/nyris-per-workspace-env/SKILL.md}`, `nyris-cli/src/environment.rs` |
| 8 | `nyris-daemon/tests/environments.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

- Celles de J11a1 valent sans changement (`nice -n 10`, `cargo -j 3`, `--test-threads=3`, `nyris-pty-host` construit
  avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon ; licences ; aucun code GPL lu).
- **Aucune vraie machine dans les tests** : recettes de test qui écrivent un JSON dans `$NYRIS_RESULT_FILE` et
  pointent vers le faux `ssh` de J11i (`crates/nyris-fake-ssh`) ou un faux `multipass` (script du test) ; un seul test
  `#[ignore]` lance le vrai Multipass, à la main.
- Limites de §5.24, mot pour mot : 256 recettes, 64 Kio par champ ; recettes lues dans l'emplacement principal ; délai
  par script `timeout` (défaut 600 s, borne 3 600 s) ; journal de construction montré : les 40 dernières lignes.
- Textes en français ; direction « Atelier » (ambre `#e0a458`) ; commits `git -c user.name=EvanPluchart -c
  user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Une recette qui tourne sans approbation** : recette neuve ou modifiée (même d'un caractère) → `env_recipe_untrusted`,
   aucun terminal ouvert ; approuvée → lancée. → tâche 3 (`recipe_untrusted_refused`, `recipe_change_reasks`).
2. **Une sortie de recette qui injecte** : `{"ssh": {"host": "-oProxyCommand=x"}}`, `"user": "a b"`,
   `"jump": "-J…"` → `env_invalid_output` ; `{"exec": "docker exec -i x"}` (chaîne) → refusé ; tableau → arguments
   passés tels quels, aucun shell. → tâches 2, 4 (`output_ssh_validated`, `exec_never_shell`).
3. **Une machine laissée en route** : sortie invalide ou délai dépassé après un `create` réussi → script `destroy`
   lancé, état `failed`, journal gardé. → tâche 2 (`invalid_output_destroys`, `timeout_destroys`).
4. **Un appairage glissé** : aucune `PairOfferCreate` ni `PairRequest` pendant une jonction ; l'hôte apparaît en
   `REMOTE_HOST_ENVIRONMENT` par le pont. → tâche 4 (`never_pairing_offer`).
5. **Une destruction sans geste** : `EnvironmentDestroy` par un appareil `control` sans preuve → `human_required` ;
   suppression d'espace sans cocher « Détruire la machine » → machine gardée. → tâche 5 (`destroy_needs_gesture`,
   `workspace_delete_keeps_machine_by_default`).

---

### Task 1 : contrat (blocs J11l), capacité `environments.v1`, lecture d'`environmentRecipes` et de `vmRecipes`

**Files :** Create `crates/nyris-daemon/src/environments/{mod.rs,recipes.rs}` ; Modify `proto/nyris/v1/{hosts.proto,
daemon.proto,link.proto,worktree.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{projects/config.rs,server.rs,lib.rs}`, `crates/nyris-runtime/src/plugin_manifest.rs` ; Test :
`nyris-protocol`, `#[cfg(test)]` de `config.rs`, `recipes.rs`, `plugin_manifest.rs`,
`crates/nyris-daemon/tests/environments.rs` (neuf).

**Interfaces :**
- Consumes : `RepoConfig`, `parse`, aides `field`, `list`, `text_of` (`projects/config.rs`, J3c) ; manifeste de plugin
  (J8e, profil `declarative`) ; `DoctorReport` (J11k).
- Produces :
  - `hosts.proto`, section `// J11l` : `RecipeScripts { string create = 1; string suspend = 2; string resume = 3;
    string destroy = 4; string status = 5; }` ; `Recipe { string name = 1; string driver = 2; RecipeScripts scripts = 3;
    uint32 timeout_s = 4; bool dry_run = 5; string source = 6; bool trusted = 7; }` (`source` : `repo` ou
    `plugin:<clé>`) ; `RecipeList { string project_id = 1; }` ; `Recipes { repeated Recipe recipes = 1; string error =
    2; }` ; `Environment { string id = 1; string workspace_id = 2; string project_id = 3; string recipe = 4; string
    state = 5; string host_id = 6; string last_error = 7; int64 created_at_ms = 8; int64 suspended_at_ms = 9; repeated
    string log_tail = 10; }` ; `EnvironmentList { string project_id = 1; }` ; `Environments { repeated Environment
    items = 1; }` ; `EnvironmentCreate { string project_id = 1; string recipe = 2; string workspace_name = 3; string
    branch = 4; }` (opération longue) ; `EnvironmentSuspend { string id = 1; }` ; `EnvironmentResume { string id = 1; }`
    ; `EnvironmentDestroy { string id = 1; }` ; `EnvironmentRecover { string id = 1; }` ; `RecipeDoctor { string
    project_id = 1; string recipe = 2; }` ; `EnvironmentDoctor { string id = 1; }` ; `EnvironmentChanged { Environment
    environment = 1; }`.
  - `daemon.proto` : variantes 358–366, 172–173, 65 avec leurs options ; `worktree.proto` : `ProjectSettings`
    `string environment_recipes_hash = 30; bool environment_recipes_trusted = 31;`, `OperationResult` `string
    environment_id = 180;` ; `link.proto` : `RemoteHost` `string environment_id = 90;`.
  - `lib.rs` : `CAP_ENVIRONMENTS = "environments.v1"`.
  - `config.rs` : `RepoConfig.environment_recipes: Vec<RecipeDef>` (clé `environmentRecipes` ; `name`, `driver` =
    `shell` seulement, `scripts.{create,suspend,resume,destroy,status}`, `timeout`, `dryRun`) ; plus de 256 recettes ou
    un champ de plus de 64 Kio → erreur de fichier (`file_error`, comme J3c) ; `RepoConfig.refresh: Option<String>`
    (`scripts.refresh`).
  - `plugin_manifest.rs` (J8e) : `vmRecipes` accepté en profil `declarative` (même forme que `environmentRecipes`), compté
    dans l'empreinte `declarative` ; le message « vmRecipes → J11 » de `plugin_invalid` disparaît.
  - `recipes.rs` : `pub(crate) fn recipes_for(project) -> Vec<Recipe>` (dépôt, lu dans l'emplacement principal, puis
    plugins actifs) ; bras `recipe_list`.
- [ ] **Step 0 : numéros libres** : `= 3(5[89]|6[0-9]);` (`oneof method`), `= 17[2-5];` (`Response`), `= 6[56];`
  (`Event`), `= 3[01];` (`ProjectSettings`), `= (19|20);` (`ProjectSettingsSet`), `= 18[0-9];` dans
  `OperationResult`, `= 9[0-9];` dans `RemoteHost` ; `Response` 169 est bien `doctor_report` (J11k) → sinon
  renuméroter dans le bloc et mettre à jour la table de J11a1.
- [ ] **Step 1 : tests rouges** : `environments_messages_roundtrip` ; `every_request_has_explicit_scope` ;
  `sensitive_requests_classified` (lignes J11l) ; `config.rs` : `parses_environment_recipes` (fixture J3 qui les porte
  déjà) ; `recipes_limits_256_and_64k` ; `parses_scripts_refresh` ; `plugin_manifest.rs` : `vm_recipes_declarative` ;
  `tests/environments.rs` : `environments_capability_announced` ; `recipe_list_repo_then_plugins`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host && NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo
  test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 environments_ every_request
  sensitive_requests parses_environment recipes_limits parses_scripts_refresh vm_recipes recipe_list` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; tests de J8e verts (le test du message « J11 » est mis à jour) ;
  clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : environments.v1, recettes du dépôt et des plugins ».

### Task 2 : pilote `shell` : scripts dans un terminal, sortie JSON, délais

**Files :** Create `crates/nyris-daemon/src/environments/{driver.rs,output.rs}` ; Modify
`crates/nyris-daemon/src/environments/mod.rs` ; Test : `#[cfg(test)]` de `driver.rs`, `output.rs`,
`crates/nyris-daemon/tests/environments.rs`.

**Interfaces :**
- Consumes : création de terminal du démon (J2, terminal visible rattaché à l'environnement) ; `TerminalLastOutput`
  (J2) ; `check_destination` (J11i).
- Produces :
  - `driver.rs` : `pub(crate) async fn run_step(env: &EnvRow, recipe: &Recipe, step: Step) -> Result<StepOut,
    v1::Error>` : un terminal visible de l'environnement, `cwd` = emplacement principal, variables `NYRIS_ENV_ID`,
    `NYRIS_PROJECT_ID`, `NYRIS_WORKSPACE_NAME`, `NYRIS_BRANCH`, `NYRIS_RESULT_FILE` (fichier 0600 neuf),
    `NYRIS_DRY_RUN` (docteur) ; délai `timeout` ; sortie non nulle ou délai → `env_failed` avec les 40 dernières lignes ;
    `status` facultatif.
  - `output.rs` : `pub(crate) enum Connect { Ssh { host, port, user, identity_file, jump }, Exec(Vec<String>) }` ;
    `pub(crate) fn parse(result_file: Option<&str>, last_line: Option<&str>) -> Result<Connect, v1::Error>` : objet
    avec exactement une clé `ssh` ou `exec` ; `host`, `user`, `jump` par `check_destination` ; `identity_file`
    absolu, sans `-` en tête ; `exec` : tableau de 1 à 64 chaînes de 4 Kio au plus, sans octet nul ; sinon
    `env_invalid_output`.
  - après un `create` réussi dont la sortie est invalide, ou un délai dépassé après le début de `create` : `destroy`
    lancé, état `failed`.
- [ ] **Step 1 : tests rouges** : `output_ssh_validated` ; `output_exec_array_only` ; `output_one_key_only` ;
  `result_file_preferred_over_last_line` ; `invalid_output_destroys` ; `timeout_destroys` ;
  `step_runs_in_visible_terminal` ; `failure_keeps_log_tail_40`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  output_ result_file invalid_output timeout_destroys step_runs failure_keeps` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « environnements : pilote shell, sortie JSON validée, machine détruite en cas d'échec ».

### Task 3 : confiance des recettes (J3c)

**Files :** Modify `crates/nyris-daemon/src/{projects/trust.rs,environments/recipes.rs,environments/driver.rs}`, invite
de confiance de J3c dans l'app ; Test : `#[cfg(test)]` de `trust.rs`, `crates/nyris-daemon/tests/environments.rs`.

**Interfaces :**
- Consumes : `trust::{hash, is_trusted, approve}`, `HookTrust` (J3c, geste humain), `Approved`.
- Produces : `trust.rs` : genre `environment_recipes` (`recipes_content(&[RecipeDef]) -> String` : texte canonique de
  toutes les recettes du fichier, trié par nom) ; `ProjectSettings.environment_recipes_hash`,
  `environment_recipes_trusted` ; chaque `run_step` d'une recette du dépôt vérifie `is_trusted` sur l'empreinte
  **courante** juste avant de lancer, sinon `env_recipe_untrusted` (« Approuvez les recettes de <fichier> ») ; recette
  de plugin : approuvée par l'empreinte `declarative` installée (J8e) ; `scripts.refresh` sous le genre `refresh` de
  la même façon.
- [ ] **Step 1 : tests rouges** : `recipe_untrusted_refused` ; `recipe_change_reasks` (un caractère changé) ;
  `plugin_recipe_trusted_by_install` ; `refresh_needs_trust`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  recipe_untrusted recipe_change plugin_recipe refresh_needs` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « environnements : recettes approuvées par J3c, redemandées à chaque changement ».

### Task 4 : jonction : `ssh` ou `exec` par le pont, installation, `scripts.refresh`

**Files :** Create `crates/nyris-daemon/src/environments/join.rs` ; Modify `crates/nyris-daemon/src/{ssh/install.rs,
ssh/bridge.rs,environments/mod.rs}` ; Test : `#[cfg(test)]` de `join.rs`, `crates/nyris-daemon/tests/environments.rs`.

**Interfaces :**
- Consumes : `SshCall`, `argv` (J11i T2), `install` (J11i T5), pont (J11i T6), `Tunnels::request` (J11f T9),
  `ProjectSetupCreate` (J11f T9).
- Produces :
  - `install.rs` et `bridge.rs` (J11i) : `pub(crate) enum Transport { Ssh(SshCall), Exec(Vec<String>) }` ; pour
    `Exec`, la commande est `argv` de la recette suivi des jetons fixes `["sh", "-c", "exec
    \"$HOME/.nyris/server/current/nyris\" bridge --stdin-delegation"]` (installation : `["sh", "-s"]` et les scripts
    fixes de J11i) ; jamais de chaîne composée.
  - `join.rs` : après `create` (ou `resume`) : `Connect::Ssh` → cible SSH temporaire de l'environnement (`-o
    HostName=…`, `-o Port=…`, `-o User=…`, `-o IdentityFile=…`, `-o ProxyJump=…`) ; `Connect::Exec` → transport
    `Exec` ; installation du démon géré (même vérification) ; ligne `remote_hosts (kind = environment,
    environment_id)` ; emplacement du projet sur la machine (`ProjectSetupCreate { clone }`) et espace créé ;
    `environments.state = ready`, `host_id`, `connect` (JSON validé) gardés ; aucune offre d'appairage.
  - `scripts.refresh` : au réveil, sur la machine, `git fetch` puis `git rev-list --count HEAD..@{u}` > 0 → `refresh`
    lancé dans un terminal de l'espace (approuvé, tâche 3).
- [ ] **Step 1 : tests rouges** : `join_via_ssh_bridge` (faux `ssh`) ; `join_via_exec_bridge` (faux `multipass`) ;
  `exec_never_shell` (arguments relevés : tableau de la recette, puis jetons fixes) ; `never_pairing_offer` ;
  `environment_host_kind` ; `refresh_when_behind_only`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  join_via exec_never never_pairing environment_host refresh_when` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; tests de J11i verts ; clippy Windows du démon.
- [ ] **Step 5 :** commit « environnements : jonction par ssh ou exec et le pont, scripts.refresh ».

### Task 5 : cycle de vie dans l'interface (états, veille, réveil, destruction, carte d'échec)

**Files :** Create `crates/nyris-daemon/src/{environments/lifecycle.rs,db/environments.rs}`,
`crates/nyris-app/src/hosts/environment_card.rs` ; Modify `crates/nyris-daemon/src/{db.rs,environments/mod.rs}`,
`crates/nyris-app/src/{hosts/run_on.rs,sidebar/machines.rs}`, dialogue de suppression d'espace de J3 ; Test :
`#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/environments.rs`.

**Interfaces :**
- Consumes : `Parker` (J11k T4) ; `operations::start` ; geste humain (J11a1).
- Produces :
  - `db/environments.rs` : `Db::env_{insert,get,list,set_state,delete}` sur `environments`.
  - `lifecycle.rs` : bras `environment_create` (opération longue : `provisioning` → `ready` ou `failed`),
    `environment_suspend` (terminaux de la machine stationnés puis détachés, script `suspend`, `suspended`),
    `environment_resume` (`resume`, jonction, `refresh`), `environment_recover` (`status` s'il existe, puis
    rejonction ; sinon `resume`), `environment_destroy` (geste humain ; `destroy`, ligne `remote_hosts` retirée,
    `environments` supprimée), `environment_list` ; `EnvironmentChanged` à chaque état.
  - app : « Exécuter sur : <recette> » (recettes de `RecipeList`, approuvées ou avec « Approuver… ») ; carte d'état
    dans la barre de gauche (« Construction… », « Prête », « En veille », « La machine n'a pas pu être construite »
    avec les 40 dernières lignes, « Réessayer », « Détruire… ») ; « Mettre en veille », « Réveiller » ; supprimer
    l'espace propose « Détruire la machine » (case décochée par défaut, geste humain si cochée).
- [ ] **Step 1 : tests rouges** : `create_states_sequence` ; `suspend_parks_terminals_first` ;
  `resume_rejoins_and_refreshes` ; `destroy_needs_gesture` ; `workspace_delete_keeps_machine_by_default` ;
  `environment_card.rs` : `failure_card_shows_tail` ; `run_on_lists_recipes`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 create_states suspend_parks resume_rejoins destroy_needs workspace_delete_keeps failure_card
  run_on_lists_recipes` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « environnements : cycle de vie, veille, réveil, destruction, carte d'échec ».

### Task 6 : docteurs `vm recipe doctor`, `vm env doctor`

**Files :** Create `crates/nyris-daemon/src/environments/doctor.rs`, `crates/nyris-cli/src/vm.rs`,
`crates/nyris-cli/tests/vm.rs` ; Modify `crates/nyris-daemon/src/load/doctor.rs` (J11k : `profile = "env"`),
`crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `doctor.rs`, `crates/nyris-cli/tests/vm.rs`.

**Interfaces :**
- Consumes : `DoctorReport`, `DoctorLine` (J11k) ; détection des agents de J6a (présence et état de connexion, sans lire
  un fichier d'identifiants) ; `Tunnels::request`.
- Produces :
  - bras `recipe_doctor` : une ligne par point : champs valides, chaque script déclaré non vide, approbation à jour,
    `create` à blanc (`NYRIS_DRY_RUN=1`) qui rend un JSON valide quand `dryRun` est vrai (sinon `skip`) ;
  - bras `environment_doctor` : `Doctor { profile: "env" }` sur la machine de l'environnement par `Tunnels::request` ;
    côté machine, `load/doctor.rs` ajoute pour `env` : `git`, outils du dépôt (d'après ses fichiers : `package.json` →
    `node`, `npm` ; `Cargo.toml` → `cargo` ; `go.mod` → `go` ; `pyproject.toml` → `python3` ; `Gemfile` → `ruby`), CLI
    d'agents et leur connexion (détection de J6) ;
  - CLI : `nyris vm recipe doctor [<recette>] [--project <p>] [--json]`, `nyris vm env doctor [<environnement>]
    [--json]` ; même sortie que `nyris doctor`.
- [ ] **Step 1 : tests rouges** : `recipe_doctor_lines` ; `recipe_doctor_dry_run_json` ; `env_doctor_repo_tools` ;
  `env_doctor_no_secrets` (faux fichier d'identifiants d'agent posé sur la machine : absent du rapport) ;
  `cli/tests/vm.rs` : `vm_recipe_doctor_json` ; `vm_env_doctor_text`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 recipe_doctor env_doctor vm_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « docteurs des recettes et des environnements ».

### Task 7 : plugin livré Multipass, skill `nyris-per-workspace-env`, `nyris environment create|suspend|resume|destroy`

**Files :** Create `crates/nyris-runtime/plugins/multipass/{nyris-plugin.json,recipes/*.sh,LICENSE}`,
`crates/nyris-runtime/skills/nyris-per-workspace-env/SKILL.md` ; Modify le chargeur des plugins livrés de J8e, la liste
des skills livrées de J8c, `crates/nyris-cli/src/environment.rs` (J11i) ; Test : `#[cfg(test)]` du chargeur,
`crates/nyris-cli/tests/environment.rs`, `crates/nyris-daemon/tests/environments.rs`.

**Interfaces :**
- Produces :
  - plugin Multipass (profil `declarative`, `vmRecipes`) : `create` → `multipass launch --name nyris-<id> …` puis `{"exec":
    ["multipass", "exec", "nyris-<id>", "--"]}` dans `$NYRIS_RESULT_FILE` ; `suspend` → `multipass stop` ; `resume` →
    `multipass start` ; `destroy` → `multipass delete --purge` ; `status` → `multipass info --format json` ; livré
    désactivé, activé par l'installation de J8e (approbation de son empreinte) ;
  - skill `nyris-per-workspace-env` (livrée avec `environments.v1`) : écrire une recette, la tester par `nyris vm recipe
    doctor`, lire la carte d'échec ;
  - CLI : `nyris environment create <recette> [--project <p>] [--name <n>]`, `suspend <id>`, `resume <id>`, `destroy
    <id>` (sortie 3 `confirmation_required` sans confirmation) ; `--on <environnement>` des travailleurs (J11j) vaut
    sans changement, l'environnement étant une machine.
- [ ] **Step 1 : tests rouges** : `multipass_plugin_manifest_valid` ; `multipass_create_writes_exec` (faux
  `multipass`) ; `bundled_plugin_disabled_until_approved` ; `per_workspace_env_skill_bundled` ;
  `cli/tests/environment.rs` : `environment_create_suspend_resume` ; `environment_destroy_exit_3` ;
  `real_multipass` (`#[ignore]`, à la main).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 multipass_ bundled_plugin per_workspace_env environment_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « plugin Multipass livré, skill nyris-per-workspace-env, nyris environment create ».

### Task 8 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/environments.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : `j11l_end_to_end`** (faux `multipass`, faux `ssh`) : recette du dépôt approuvée, « Exécuter sur :
  <recette> », machine jointe par `exec`, espace et terminal sur elle, veille (terminaux stationnés), réveil avec
  `refresh`, `vm env doctor`, destruction par geste ; une recette `ssh` de même.
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md` (Orca : pilote de recettes, docteur d'environnement, plugin Multipass,
  skill) ; `docs/features.md` (table ci-dessous) ; la note « J11 fini » dans la ligne de suivi des jalons s'il y en a
  une.
- [ ] **Step 3 :** suite complète une fois : build `nyris-daemon` et `nyris-pty-host`, `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace et Windows du démon, `cargo fmt
  --all --check`.
- [ ] **Step 4 :** commit « J11l : bout en bout, features.md ».

## `docs/features.md` : lignes de J11l

| Ligne | Après J11l | Tâche |
|---|---|---|
| 427 skills livrées | note « `nyris-per-workspace-env` (J11l) » ajoutée ; l'état de la ligne suit ses autres skills | 7 |
| 434 contributions de plugins | note « recettes de VM (J11l) » ; l'état suit les autres contributions | 1 |
| 457 `environment …` | `[x]` (hôtes gérés J11i, recettes J11l) | 7 |
| 460 `vm recipe doctor`, `vm env doctor` | `[x]` | 6 |
| 568 modèle d'hôte | `[~]` « local, appairé (J11f), SSH (J11i), VM (J11l) ; WSL J14 » | 5 |
| 590 environnements par recette | `[x]` (Vercel Sandbox, Fly, Modal, Docker par recettes de l'utilisateur, aucun SDK) | 2, 5 |
| 591 pilote `shell`, docteur de recette | `[x]` | 2, 6 |
| 592 docteur d'environnement, carte d'échec | `[x]` | 5, 6 |
| 593 plugin Multipass | `[x]` | 7 |
| J3 (`environmentRecipes`, `scripts.refresh`) | note « J11l » | 1, 4 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Fournisseurs à SDK (Vercel Sandbox, Fly, Modal) au-delà des recettes ; hôtes WSL | J14 |
| Coffre de secrets pour les identifiants des recettes | J14 |

## Self-review

- **Couverture** : §5.24 → 1 (recettes, `vmRecipes`), 2 (pilote, sortie, délais), 3 (confiance), 4 (jonction,
  `refresh`), 5 (cycle de vie, carte), 6 (docteurs), 7 (Multipass, skill, CLI) ; §5.28 J11l → 1 (`DoctorReport` repris
  de J11k). §7 : huit tâches, une pour une.
- **Pas à pas** : chaque tâche a son test rouge nommé, sa commande, un commit ; la tâche 1 vérifie ses numéros.
- **Types** : `Connect` (2) repris en 4 ; `Transport` (4) étend `install` et le pont de J11i ; `DoctorReport` (J11k)
  repris en 6.
- **Review Focus** : chaque ligne a son test (3, 2/4, 2, 4, 5).
- **Proportion** : aucun crate neuf ; le pilote unique `shell` et le pont de J11i suffisent à tout fournisseur.
