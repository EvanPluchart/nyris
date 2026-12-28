# J11j — Environnements à recettes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10), dans l'ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 →
(J11k2 ∥ J11l) → (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**. **J11j** (ce plan, 8 tâches) part de
`main` **après la fusion de J11f** (pont, `Transport`, démon géré) et donc de J11e (`Hosts`, routage, `HostStateChanged`,
emplacements par hôte), J11g et J11i (`Doctor`, `DoctorReport`, stationnement), **en parallèle de J11h** (un agent lourd
chacun ; table de fusion plus bas). C'est, avec J11h, la dernière tranche du bureau de J11.

**Goal :** « Les environnements à recettes (VM, conteneurs) par un pilote de scripts, leurs docteurs, le plugin
Multipass livré » (spec §2, objectif 10). À la fin de J11j, « Exécuter sur : Multipass Ubuntu LTS » crée un espace dont
la machine se construit sous les yeux (terminal du script `create`), se rejoint par `multipass exec` et le pont stdio de
J11f, sans aucune offre d'appairage ; ses agents et terminaux tournent dans la machine ; « Mettre en veille » et
« Réveiller » la suspendent et la reprennent, `scripts.refresh` part au réveil si le dépôt de la machine a pris du retard ;
« Détruire la machine » se confirme par un geste humain ; une recette non approuvée ou modifiée ne tourne jamais ;
`nyris vm recipe doctor` et `nyris vm env doctor` disent ce qui manque ; la skill `nyris-per-workspace-env` apprend à un
agent à écrire une recette.

**Architecture :**
- **Protocole** : section `// J11j (environments.v1)` de `proto/nyris/v1/hosts.proto` ; bras 308–310 et 148 de
  `daemon.proto` ; `Workspace.environment_id` (64), `Workspace.environment_state` (65) (`project.proto`) ;
  `WorkspaceCreate.environment_recipe` (33) (`worktree.proto`) ; capacité `environments.v1` (`CAP_ENVIRONMENTS`).
- **Démon** : module neuf `crates/nyris-daemon/src/environments/` : `mod.rs` (bras, état `Environments` dans `State`),
  `recipes.rs` (recettes du dépôt et des plugins), `driver.rs` (pilote `shell` : un script dans un terminal visible),
  `output.rs` (lecture de `$NYRIS_ENV_RESULT`), `join.rs` (jonction par le pont, `scripts.refresh`), `lifecycle.rs`,
  `doctor.rs` ; `crates/nyris-daemon/src/db/environments.rs` ; `projects/{config.rs,trust.rs}` (J3c : clés
  `environmentRecipes`, `scripts.refresh`, sorte de confiance) ; `hosts/ssh/install.rs` (J11f : plateformes musl, R23) ;
  `load/doctor.rs` de J11i (cibles `DOCTOR_TARGET_RECIPE` et `DOCTOR_TARGET_ENVIRONMENT`).
- **Runtime** : `crates/nyris-runtime/src/plugin_manifest.rs` (J8e : `vmRecipes` en profil `declarative`),
  `bundled_plugins.rs` (J8e : plugin `nyris.multipass`), `bundled_skills.rs` (J8c : skill `nyris-per-workspace-env`) ;
  fichiers livrés `crates/nyris-runtime/plugins/nyris.multipass/`, `crates/nyris-runtime/skills/nyris-per-workspace-env/`.
- **CLI** : `crates/nyris-cli/src/{environment.rs,vm.rs}` (`environment.rs` posé par J11f T11).
- **App** : `crates/nyris-app/src/environments/{mod.rs,card.rs}` ; « Exécuter sur » de J11e (`hosts/run_on.rs`), clés
  `SpaceRef` et `hosts::link_of` (`hosts/{space_ref.rs,mod.rs}`), sections de machines (`sidebar/machines.rs`)
  ; dialogue de suppression d'espace (J3, `sidebar/delete.rs`) ; menu d'un espace (`sidebar/menu.rs`).
- **Tests** : `crates/nyris-daemon/tests/environments.rs` ; faux `multipass` (script écrit par le test) ; faux `ssh` de
  J11f (`crates/nyris-fake-ssh`) pour les recettes jointes par `ssh` ; un démon réel joue la machine sous un `HOME`
  temporaire.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`,
`serde_json` et `yaml-rust2` (déjà dans le démon, J3c). **Aucun crate neuf.** Outils : `multipass` (plugin livré
seulement, jamais lancé par les tests hors un test `#[ignore]`), `ssh` (J11f), en CI `x86_64-unknown-linux-musl` et
`aarch64-unknown-linux-musl` (démons gérés statiques, R23).

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 10 ;
§3 (numéros, crédits : « champs d'`environmentRecipes`, `scripts.initialize` et `scripts.refresh`, limites d'`orca.yaml`
(256 recettes) ») ; §4 « Joindre une machine en SSH » (même pont pour les recettes) ; §5.10 (règles) ; §5.11 (confiance
d'une recette = geste humain) ; §5.18 (« Exécuter sur ») ; §5.23 (pont, jetons fixes, `-o HostName`, démon géré) ; §5.26
(stationnement, `Doctor`) ; **§5.27 en entier** ; §5.29 lignes `environment` et `vm` ; §5.30 (`environments`,
`remote_hosts.environment_id`) ; §5.31 ligne J11j et codes `env_recipe_untrusted`, `env_failed`, `env_invalid_output` ;
§5.33 (ambre d'un environnement qui se construit) ; §8 (« Recette qui lance du code non relu ») ; §9
(`recipe_parse_limits`, `environment_recipe_untrusted`, `environment_exec_bridge`) ; §10 ; §11 l. 568, 590–593 et
reports de J3 et J8 ; **§15 R23** (et R5, R8, R26). Plans amont : `2026-12-28-j11f-hotes-ssh.md` (`Transport`, `SshCall`,
`check_destination`, `install`, pont), `2026-12-28-j11e-*.md` (`Hosts`, routage, « Exécuter sur », `HostStateChanged`),
`2026-12-28-j11i-*.md` (`Doctor`, `DoctorReport`, stationnement), `2026-12-28-j11a2-*.md` (`scope.rs`,
`ensure_j11_columns`) ; J3c (`trust.rs`, `config.rs`), J8c (skills livrées), J8e (plugins), J5 (git), J6 (détection des
agents) dans leurs versions du 2026-12-24.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` :
`src/shared/workspace-setup/orca-yaml-hook-types.ts` (`OrcaVmRecipe` : `id`, `name`, `create`, `suspend`, `resume`,
`destroy`, `destroyDisabled`, `timeoutSeconds`, `passEnv`, `description`), `src/shared/workspace-setup/orca-yaml.ts`
(256 recettes, diagnostics non bloquants), `src/shared/remote-runtime/ephemeral-vm-recipes/ephemeral-vm-recipe-env.ts`
(variables de base gardées sous `passEnv`), `src/main/environment-providers/shell-recipe-driver.ts` (une machine créée
dont le résultat est rejeté est détruite, pas laissée), `src/main/environment-doctor/repo-tool-requirements.ts`
(`Cargo.toml` → `cargo`, `go.mod` → `go`, `uv.lock` → `uv`, `Gemfile` → `bundle`, `pyproject.toml` et
`requirements.txt` → Python, `package.json` → `node`), `resources/plugins/launch/stablyai.orca-multipass-recipes/`
(Ubuntu 24.04, 4 CPU, 8 Go, 40 Go), `skills/orca-per-workspace-env/`, `src/cli/specs/vm.ts`. Lus pour les valeurs et le
comportement ; aucun code copié. Notices en tâche 8.

**Écarts du plan avec la spec :**
1. Ruling: **une recette suit la forme d'Orca (`id`, `name`, `create`, `suspend`, `resume`, `destroy` au premier niveau,
   chacun une ligne de commande lancée dans le checkout principal), plus trois clés de Nyris : `driver` (`shell`, seul
   admis), `status`, `dryRun` ; une recette d'Orca se lit donc telle quelle** — pourquoi : la spec dit « scripts
   (chemins du dépôt) » sans forme ; reprendre celle d'Orca garde les `orca.yaml` existants — coût si faux : une recette
   qui appelle un fichier du dépôt l'écrit en commande (`./scripts/vm-create.sh`).
2. Ruling: **le contenu approuvé d'une recette est le texte canonique de toutes les recettes du fichier (triées par
   `id`) suivi du contenu de chaque fichier du dépôt nommé par le premier mot d'une commande (`./x`, `scripts/x`) ; la
   sorte de confiance `environmentRecipes` n'est jamais couverte par « Toujours pour ce projet »** — pourquoi : changer
   le script appelé doit redemander autant que changer la commande ; une recette crée des machines payantes, comme
   `git-checkout` qu'Orca exclut aussi — coût si faux : un geste de plus après chaque modification d'un script de recette.
3. Ruling: **l'espace d'un environnement est une ligne de l'espace du démon qui porte le projet (sans worktree, chemin
   = checkout principal) : elle porte `environment_id`, `environment_state` et les terminaux des scripts ; à `ready`,
   l'emplacement du projet et un espace de même nom et branche sont créés sur la machine par le tunnel (J11e), dont
   l'identifiant est gardé dans `environments.remote_workspace_id` (colonne ajoutée par `ensure_j11_columns()`, R26,
   écrite dans la table du §5.30) ; l'app ouvre onglets, terminaux et agents de cet espace sur l'hôte de
   l'environnement ; la machine d'un environnement n'a pas de section à elle dans la barre de gauche** — pourquoi : la
   carte de construction existe avant la machine, et l'utilisateur voit un seul espace sous son projet — coût si faux :
   `hosts::link_of` de J11e reçoit, pour un tel espace, la clé `SpaceRef` de l'espace distant (tâche 5).
4. Ruling: **un environnement joint par `ssh` utilise `-o UserKnownHostsFile=<NYRIS_HOME>/ssh/env-<id>.known_hosts -o
   StrictHostKeyChecking=accept-new` et `-o IdentityFile=<chemin absolu> -o IdentitiesOnly=yes` si la recette en donne
   un ; le fichier est effacé à la destruction** — pourquoi : la machine vient d'être créée par une recette approuvée,
   personne ne peut comparer son empreinte ; la clé est ensuite épinglée et un changement refusé ; le `known_hosts` de
   l'utilisateur n'est pas touché — coût si faux : un intermédiaire présent dans la minute de la création serait accepté.
5. Ruling: **une recette dont `create` ou `resume` n'écrit pas `$NYRIS_ENV_RESULT` échoue (`env_invalid_output`,
   « La recette doit écrire son résultat dans $NYRIS_ENV_RESULT »), et la machine créée est détruite** — pourquoi : R23
   interdit de lire la sortie du terminal ; une recette d'Orca qui imprime son JSON s'adapte d'une redirection ; règle
   d'Orca pour une machine rejetée — coût si faux : une recette d'Orca à retoucher.
6. Ruling: **délai par script : `timeoutSeconds` d'Orca (nombre ou table par mode) ; absent ou invalide → 600 s, borne
   3 600 s ; un délai dépassé arrête le script (terminal tué) ; après un `create` commencé, `destroy` est lancé**
   — pourquoi : Orca laisse un script sans délai quand la valeur est fausse, Nyris ne laisse rien tourner sans fin —
   coût si faux : une recette de plus d'une heure doit se découper.
7. Ruling: **le plugin Multipass suit la spec (`multipass launch|stop|start|delete|info --format json`) ; `suspend` y est
   `multipass stop`** — pourquoi : la spec le nomme ; Orca prend `suspend` (mémoire gardée) — coût si faux : les
   terminaux de la machine se ferment à la veille (le démon de J0 les restaure au réveil, sans leurs processus).

## Numéros (table du §10, recopiée telle quelle)

| Ressource | J11e | J11f | J11g | **J11h** | J11i | **J11j** | Réserve |
|---|---|---|---|---|---|---|---|
| `Request` | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | **308–310** | 313–318 |
| `Response` | 140–141 | 142–144 | 145 | 146 | 147 | **148** | 150–154 |
| `Event` | 48–50 | 51 | — | — | — | **—** | 52–54 |
| `AppCommand` | 31–32 | — | — | — | — | — | 33–34 |
| Champs partagés | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | `TerminalInfo.parked` 39, lancement du pty-host | **`Workspace` 64–65, `WorkspaceCreate` 33** | voir §3 |
| Migration | — | — | — | — | — | **—** (`0016` de J11a2 ; `remote_workspace_id` par `ensure_j11_columns`) | — |
| Capacité | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | **`environments.v1`** | — |

**Requêtes et réponse de J11j :** `Request` 308 `environment_list` (`EnvironmentList`), 309 `environment_create`
(`EnvironmentCreate`), 310 `environment_action` (`EnvironmentAction` : `suspend`, `resume`, `destroy`, `recover`,
`refresh`) ; `Response` 148 `environments` (`Environments`) ; `Workspace.environment_id` 64, `Workspace.environment_state`
65 ; `WorkspaceCreate.environment_recipe` 33. Aucun événement : les changements partent par `HostStateChanged { kinds:
["environments"] }` (49, J11e) et `ProjectsChanged` (J3) pour la ligne d'espace. Docteurs par `Doctor` (307) et
`DoctorReport` (147) de J11i, cibles `DOCTOR_TARGET_RECIPE` et `DOCTOR_TARGET_ENVIRONMENT`.

**Règles :** une case vide n'ajoute rien ; un plan qui manque de place prend dans la réserve par un amendement écrit
dans la table du §10, dans son plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ;
si un numéro a été pris par un plan amont à sa fusion, la tâche 1 renumérote et met à jour les tables avant tout le
reste. Codes : `env_recipe_untrusted`, `env_failed`, `env_invalid_output` ; réutilisés : `ssh_destination_invalid`,
`install_*`, `ssh_unsupported_platform` (J11f), `human_required`, `confirmation_required` (J8).

**Portées (R5, posées par la tâche 1 dans `link/scope.rs`) :**

| Requête | Règle |
|---|---|
| `environment_list` | `Read` |
| `environment_create` ; `environment_action { suspend, resume, refresh }` | `Control` (la première installation du démon géré dans la machine est couverte par la confiance de la recette, geste humain déjà fait) |
| `environment_action { destroy, recover }` | `HumanGesture` |
| `WorkspaceCreate { environment_recipe }` | celle de `WorkspaceCreate` (J11a2 : `Control`) |
| `HookTrust { kind: "environmentRecipes" }` | celle de `HookTrust` (J11a2 : `HumanGesture`, confiance d'une recette, §5.11) |

## Lignes de `docs/features.md`

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 427 skills livrées (report J8) | T7 (`nyris-per-workspace-env`) | T8 : note « `nyris-per-workspace-env` (J11j) » ; l'état de la ligne suit ses autres skills |
| 434 contributions de plugins (report J8) | T1 (`vmRecipes`) | T8 : note « recettes de VM (J11j) » ; l'état suit les autres contributions |
| 457 `environment …` | T7 (recettes) ; hôtes gérés J11f | T8 `[x]` |
| 460 `vm recipe doctor`, `vm env doctor` (report J8) | T6 | T8 `[x]` |
| 568 modèle d'hôte | T5 (VM) ; J11e, J11f, J11g | T8 `[x]` (« local, appairé J11e, SSH J11f, WSL J11g, VM J11j ») si J11e, J11f et J11g sont fusionnés, sinon `[~]` avec ce renvoi |
| 590 environnements par recette | T2, T5 | T8 `[x]` (« Vercel Sandbox, Fly, Modal, Docker, SSH par recettes de l'utilisateur, sans SDK ») |
| 591 pilote `shell`, docteur de recette | T2, T6 | T8 `[x]` |
| 592 docteur d'environnement, carte d'échec | T5, T6 | T8 `[x]` |
| 593 plugin Multipass livré | T7 | T8 `[x]` |

## Fusion avec J11h (fichiers partagés)

Les deux plans partent de `main` après J11f (et J11e, J11g, J11i) et tournent ensemble ; le second fusionné garde les
lignes des deux (règle de J6).

| Fichier | J11h ajoute | J11j ajoute |
|---|---|---|
| `proto/nyris/v1/hosts.proto` | section `// J11h (federation.v1)` | section `// J11j (environments.v1)` |
| `proto/nyris/v1/daemon.proto` | bras 303–305, 311, 146 | bras 308–310, 148 |
| `proto/nyris/v1/{project.proto,worktree.proto}` | — | `Workspace` 64–65, `WorkspaceCreate` 33 |
| `crates/nyris-protocol/src/lib.rs` | `CAP_FEDERATION` | `CAP_ENVIRONMENTS` |
| `crates/nyris-daemon/src/server.rs` | `ClientCaps.federation`, bras, `mutates` | `ClientCaps.environments`, bras, `mutates` |
| `crates/nyris-daemon/src/link/scope.rs` | règles 303–305, 311 | règles 308–310 |
| `crates/nyris-daemon/src/db.rs` (`ensure_j11_columns`) | ses ajouts éventuels | `environments.remote_workspace_id` |
| `crates/nyris-runtime/src/client.rs` | méthodes `federation.v1` | méthodes `environments.v1` |
| `crates/nyris-runtime/src/bundled_skills.rs` (J8c) | skills de J11h s'il en livre | `nyris-per-workspace-env` |
| `crates/nyris-cli/src/main.rs` | `orchestration worker-start --on`, `skills`, `agent continue-on`, `mcp-server`, `host list|name|rm|test` | `vm`, verbes de recettes d'`environment` |
| `crates/nyris-app/src/{commands.rs,sidebar/menu.rs}` | « Poursuivre sur… », délégation | « Mettre en veille », « Réveiller », « Détruire la machine… » |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | ses lignes | ses lignes |

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8**, une voie (un agent lourd ; J11h tourne à côté avec le sien).

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 contrat et recettes | 1 | `proto/nyris/v1/{hosts.proto,daemon.proto,project.proto,worktree.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/{src/client.rs,src/plugin_manifest.rs}`, `nyris-daemon/src/{server.rs,lib.rs,link/scope.rs,projects/config.rs,environments/{mod.rs,recipes.rs}}` |
| 2 pilote, confiance, jonction | 2, 3, 4 | `nyris-daemon/src/{environments/{driver.rs,output.rs,join.rs},projects/trust.rs,hosts/ssh/{exec.rs,install.rs}}`, `.github/workflows/server-release.yml` |
| 3 cycle de vie et docteurs | 5, 6 | `nyris-daemon/src/{environments/{lifecycle.rs,doctor.rs},db/environments.rs,db.rs}`, doctor de J11i, `nyris-app/src/{environments/*,sidebar/{delete.rs,menu.rs}}`, « Exécuter sur » de J11e, `nyris-cli/src/vm.rs` |
| 4 livrés et CLI | 7 | `nyris-runtime/{plugins/nyris.multipass/*,skills/nyris-per-workspace-env/SKILL.md,src/bundled_plugins.rs,src/bundled_skills.rs}`, `nyris-cli/src/environment.rs` |
| 5 fin | 8 | `nyris-daemon/tests/environments.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- Un seul agent lourd dans son worktree et son `target/`.
- Aucune vraie machine dans les tests : recettes de test qui écrivent `$NYRIS_ENV_RESULT` et désignent un faux
  `multipass` (script du test qui joue `exec` en lançant la commande sous un `HOME` temporaire) ou le faux `ssh` de J11f ;
  un seul test `#[ignore]` lance le vrai Multipass, à la main.

**Fichiers que J11j crée :** `crates/nyris-daemon/src/environments/{mod.rs,recipes.rs,driver.rs,output.rs,join.rs,
lifecycle.rs,doctor.rs}`, `crates/nyris-daemon/src/db/environments.rs`, `crates/nyris-daemon/tests/environments.rs`,
`crates/nyris-app/src/environments/{mod.rs,card.rs}`, `crates/nyris-cli/src/vm.rs`, `crates/nyris-cli/tests/vm.rs`,
`crates/nyris-runtime/plugins/nyris.multipass/{nyris-plugin.json,recipes/ubuntu-lts.json,LICENSE}`,
`crates/nyris-runtime/skills/nyris-per-workspace-env/SKILL.md`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11j.

**Recettes (§5.27)**
- « Recettes (Orca `environmentRecipes` d'`orca.yaml`, lu par J3 sans effet jusqu'ici) : nom, pilote (`shell`),
  scripts `create`, `suspend`, `resume`, `destroy`, `status` […], délai ; limites d'Orca (256 recettes, champs de
  64 Kio) ; lues dans le checkout principal ; aussi apportées par un plugin (contribution `vmRecipes`, profil
  `declarative` de J8e). »
- « Pilote `shell` (l. 591) : chaque script tourne dans un terminal visible de l'espace (sortie lisible, annulable) ;
  `create` et `resume` écrivent […] un objet JSON : `{"ssh": {"host", "port"?, "user"?, "identity_file"?, "jump"?}}` ou
  `{"exec": ["docker", "exec", "-i", "<id>"]}`. » R23 : « Les scripts `create` et `resume` écrivent leur JSON dans le
  fichier `$NYRIS_ENV_RESULT` (chemin donné par le démon), jamais sur la sortie du terminal ; les démons gérés Linux sont
  publiés aussi en binaires statiques musl (conteneurs Alpine). »
- « un environnement se joint par le pont stdio (§5.23), par `ssh` ou par une commande d'exécution (`docker exec -i`,
  `multipass exec`, `kubectl exec -i`), jamais par une offre d'appairage automatique ».
- « les scripts d'une recette sont du contenu du dépôt : ils passent par la confiance de J3c (`hook_trust`, empreinte,
  geste humain) avant le premier lancement et à chaque changement ».
- « Cycle de vie (l. 590) : « Exécuter sur : <recette> » dans le dialogue de nouvel espace ; états `provisioning`,
  `ready`, `suspended`, `failed` (carte « La machine n'a pas pu être construite » avec la fin du journal) ;
  `Workspace.environment_id` (64) et `environment_state` (65) ; clic droit « Mettre en veille » (stationne d'abord les
  terminaux), « Réveiller » ; la suppression de l'espace propose « Détruire la machine » (destructif) ;
  `scripts.refresh` se lance au réveil si le dépôt de l'environnement a reculé de la branche. »
- « Docteurs (l. 591, 592) : `nyris vm recipe doctor [<recette>]` (champs, scripts présents et approuvés, sortie JSON
  d'un `create --dry-run` si la recette le permet) ; `nyris vm env doctor` (dans l'environnement : `git`, outils du
  dépôt, CLI d'agents et leur connexion, sans lire d'identifiant) ; même forme que `nyris doctor`. »
- « Plugin livré Multipass (l. 593) : plugin `declarative` de J8e, recette Ubuntu par `multipass
  launch|stop|start|delete|info --format json`, jointe par `multipass exec`. » « Skill `nyris-per-workspace-env` (J8
  l. 427) : guide de l'agent pour écrire une recette, la passer au docteur et l'utiliser. »

**Pont et données (§5.23, §5.30)**
- « la commande exécutée sur l'hôte ne contient que des jetons fixes […] ; une destination donnée par l'utilisateur ou
  une recette passe par `-o HostName=…` » ; R8 : les deux jetons fixes `~/.nyris/bin/nyris bridge --stdin-delegation`
  puis `~/.nyris/server/current/nyris bridge --stdin-delegation`, « chacun par `sh -c 'exec …'` avec une chaîne
  constante ».
- `environments` : « `id`, `workspace_id`, `project_id`, `recipe`, `recipe_hash`, `state`, `connect` (JSON), `host_id`,
  `last_error`, `created_at_ms`, `suspended_at_ms` » ; `remote_hosts.kind` `environment`, `environment_id`. R26 : « un
  plan J11 suivant qui découvre un besoin de schéma l'ajoute à `ensure_j11_columns()` de `db.rs` […] et l'écrit dans la
  table du §5.30 ».
- Protocole : « Opérations longues (`…`, `environment_create`, …) : réponse `OperationStarted` de J3, progression
  `OperationProgress`, fin `OperationDone`. » « Écritures par la `WriteGate` de J3. »

**Sécurité** : « Recette qui lance du code non relu → confiance de J3c par empreinte » (§8) ; aucun secret en base,
journal, argument ou variable d'environnement ; la sortie d'une recette est une donnée hostile (destinations par
`check_destination` de J11f, `exec` en tableau, jamais une chaîne pour un shell) ; le docteur d'environnement ne lit
aucun fichier d'identifiants d'agent (§5.10, interdits).

**Interface** : direction « Atelier » (graphite `#0e0f11`, barre de gauche `#121316`) ; « un seul accent ambre
`#e0a458`, réservé au focus, au non-lu […], à un setup en cours (installation d'un démon géré, environnement qui se
construit, mise en place sur un hôte) et à la ligne de dépôt » ; textes en français ; **toute taille fixe par
`nyris_ui::zoom::scaled(px, cx)`** ; aucun raccourci global par défaut.

**Machine et tests** : portes de J9a (`uptime` d'abord ; `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host
-p nyris-cli -p nyris-fake-ssh` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 … -- --test-threads=3` ;
`nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check` ; porte Windows du
démon et de la CLI par le faux compilateur C) ; `HOME`, `NYRIS_HOME` temporaires, `NYRIS_SECRET_STORE=file` ; aucun
processus laissé (terminaux des scripts tués, démon de la machine arrêté) ; attentes à échéance, jamais de `sleep` fixe ;
horloge simulée pour les délais ; aucun code GPL lu ; aucune commande réseau.

## Review Focus

1. **Une recette qui tourne sans approbation** : recette neuve, ou un caractère changé dans sa commande ou dans le script
   du dépôt qu'elle appelle → `env_recipe_untrusted`, aucun terminal ouvert ; « Toujours pour ce projet » ne la couvre
   pas ; `scripts.refresh` de même. → tâche 3 (`environment_recipe_untrusted`, `recipe_script_file_change_reasks`,
   `recipe_not_covered_by_always`, `refresh_needs_trust`).
2. **Une sortie de recette qui injecte** : `{"ssh": {"host": "-oProxyCommand=x"}}`, `"user": "a b"`, `"jump": "-J…"`,
   `"identity_file": "-i"` → `env_invalid_output` ; `{"exec": "docker exec -i x"}` (chaîne) → refusé ; tableau →
   arguments passés tels quels, jetons fixes ajoutés, aucun shell local. → tâches 2, 4 (`output_ssh_validated`,
   `output_exec_array_only`, `environment_exec_bridge`).
3. **Une machine laissée en route** : sortie absente, invalide, ou délai dépassé après un `create` commencé → `destroy`
   lancé, état `failed`, fin du journal gardée. → tâche 2 (`invalid_output_destroys`, `timeout_destroys`).
4. **Un appairage glissé** : aucune `PairOfferCreate`, `PairRequest` ni écoute réseau pendant une jonction ; l'hôte entre
   au registre en `kind = environment` par le pont ; le résultat lu vient du fichier, pas du terminal. → tâches 4, 2
   (`never_pairing_offer`, `result_never_from_terminal`).
5. **Une destruction sans geste** : `environment_action { destroy }` par un appareil `control` sans preuve ou une CLI
   distante → `human_required` (sortie 3) ; supprimer l'espace sans cocher « Détruire la machine » garde la machine ;
   `destroyDisabled` grise l'action. → tâche 5 (`destroy_needs_gesture`, `workspace_delete_keeps_machine_by_default`,
   `destroy_disabled_respected`).

---

### Task 1 : contrat `environments.v1`, lecture d'`environmentRecipes`, `scripts.refresh` et `vmRecipes` (seule)

**Files :** Create `crates/nyris-daemon/src/environments/{mod.rs,recipes.rs}`, `crates/nyris-daemon/tests/environments.rs`
; Modify `proto/nyris/v1/{hosts.proto,daemon.proto,project.proto,worktree.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/{client.rs,plugin_manifest.rs}`, `crates/nyris-daemon/src/{server.rs,lib.rs,link/scope.rs,
projects/config.rs}` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `config.rs`, `recipes.rs`,
`plugin_manifest.rs`, `scope.rs`, `tests/environments.rs`.

**Interfaces :**
- Consumes : `RepoConfig`, `parse`, `field`, `list`, `text_of`, `MAX_LIST` (256), `MAX_FIELD` (64 Kio) de
  `projects/config.rs` (J3c, sur `main`) ; `checkout_kind` (checkout principal, J3c) ; manifeste de plugin
  (`plugin_manifest.rs`, J8e T2 : profils, `declarative_digest`, message « `vmRecipes` → J11 ») ; plugins installés et
  actifs (J8e, `db/plugins.rs` — nom à relire) ; `link::scope::{rule, Rule}` (J11a2 T4) ; `OperationStarted` (J3).
- Produces :
  - `hosts.proto`, section `// J11j (environments.v1)` :
    - `enum EnvironmentState { ENVIRONMENT_STATE_UNSPECIFIED = 0; ENVIRONMENT_STATE_PROVISIONING = 1;
      ENVIRONMENT_STATE_READY = 2; ENVIRONMENT_STATE_SUSPENDED = 3; ENVIRONMENT_STATE_FAILED = 4; }` ;
    - `Recipe { string id = 1; string name = 2; string description = 3; string driver = 4; string source = 5; string file
      = 6; bool trusted = 7; string trust_hash = 8; bool can_suspend = 9; bool can_destroy = 10; bool dry_run = 11;
      repeated string diagnostics = 12; }` (`source` : `repo` ou `plugin:<clé>` ; `can_suspend` : `suspend` et `resume`
      présents ; `can_destroy` : `destroy` présent et `destroyDisabled` faux) ;
    - `Environment { string id = 1; string workspace_id = 2; string project_id = 3; string recipe = 4; string source = 5;
      EnvironmentState state = 6; string host_id = 7; string remote_workspace_id = 8; string last_error = 9; repeated
      string log_tail = 10; string build_terminal_id = 11; int64 created_at_ms = 12; int64 suspended_at_ms = 13; }`
      (`log_tail` : 40 dernières lignes du terminal du dernier script) ;
    - `EnvironmentList { string project_id = 1; }` (vide : tous) ; `Environments { repeated Environment items = 1;
      repeated Recipe recipes = 2; }` (`recipes` : seulement si `project_id` est posé) ;
    - `EnvironmentCreate { string project_id = 1; string recipe = 2; string workspace_name = 3; string branch = 4; }`
      (réponse `OperationStarted`) ;
    - `enum EnvironmentActionKind { ENVIRONMENT_ACTION_KIND_UNSPECIFIED = 0; ENVIRONMENT_ACTION_KIND_SUSPEND = 1;
      ENVIRONMENT_ACTION_KIND_RESUME = 2; ENVIRONMENT_ACTION_KIND_DESTROY = 3; ENVIRONMENT_ACTION_KIND_RECOVER = 4;
      ENVIRONMENT_ACTION_KIND_REFRESH = 5; }` ; `EnvironmentAction { string environment_id = 1; EnvironmentActionKind
      action = 2; }` (réponse `OperationStarted`).
  - `project.proto` : `Workspace { … string environment_id = 64; EnvironmentState environment_state = 65; }` ;
    `worktree.proto` : `WorkspaceCreate { … string environment_recipe = 33; }` (recette du projet de l'espace ; posée :
    la création passe par `environments::create`).
  - `daemon.proto` : `oneof method` 308 `environment_list`, 309 `environment_create`, 310 `environment_action` ;
    `Response` 148 `environments` ; commentaire de `HelloAck.capabilities` pour `environments.v1`.
  - `nyris-protocol` : `pub const CAP_ENVIRONMENTS: &str = "environments.v1";`.
  - `client.rs` (`require(CAP_ENVIRONMENTS)`) : `environment_list(&self, project_id: &str) -> Result<v1::Environments,
    ClientError>` ; `environment_create(&self, c: v1::EnvironmentCreate) -> Result<String /* op_id */, _>` ;
    `environment_action(&self, id: &str, a: v1::EnvironmentActionKind) -> Result<String, _>`.
  - `config.rs` : `RepoConfig { …, environment_recipes: Vec<RecipeDef>, recipe_diagnostics: Vec<String>, refresh:
    Option<String> }` ; `pub(crate) struct RecipeDef { pub id: String, pub name: String, pub description:
    Option<String>, pub driver: String, pub create: String, pub suspend: Option<String>, pub resume: Option<String>,
    pub destroy: Option<String>, pub status: Option<String>, pub destroy_disabled: bool, pub dry_run: bool, pub
    timeouts: Timeouts, pub pass_env: Option<Vec<String>> }` ; `pub(crate) struct Timeouts { create, suspend, resume,
    destroy, status: u32 }` (secondes, règle de l'écart 6) ; lecture : `id` (`[a-z0-9-]{1,64}`, unique), `name`,
    `create` obligatoires, sinon diagnostic et recette écartée (non bloquant, règle d'Orca) ; `driver` absent → `shell`,
    autre → écartée (« pilote inconnu ») ; caractère de contrôle autre que `\n` dans une commande → écartée ; plus de 256
    recettes → erreur de fichier (`file_error` de J3c) ; champ de plus de 64 Kio → erreur de fichier ;
    `scripts.refresh` lu dans `refresh` (même règles de contrôle que `scripts.setup`).
  - `plugin_manifest.rs` (J8e) : `contributes.vmRecipes: [{ "path": "recipes/<x>.json" }]` admis en profil `declarative`
    (refusé en `data`) ; chaque fichier lu sous la règle des chemins de J8e (relatif, sans `..`, sans lien sortant),
    même forme que `RecipeDef` (plus `schemaVersion: 1`) ; compté dans `declarative_digest` ; le message « `vmRecipes` →
    J11 » de `plugin_invalid` disparaît.
  - `recipes.rs` : `pub(crate) struct RecipeEntry { pub def: RecipeDef, pub source: RecipeSource }` ; `pub(crate) enum
    RecipeSource { Repo { file: String }, Plugin { key: String, digest: String, bundled: bool } }` ; `pub(crate) fn
    recipes_for(state, project_id: &str) -> Result<Vec<RecipeEntry>, v1::Error>` (dépôt d'abord, lu dans le checkout
    principal, puis plugins actifs ; un `id` en double : celui du dépôt gagne, diagnostic pour l'autre).
  - `environments/mod.rs` : `pub(crate) struct Environments` (champ `State.environments`), bras 308 (liste ; `recipes`
    avec `trusted` calculé en tâche 3, faux jusque-là), 309 et 310 → `unsupported` jusqu'à leur tâche.
  - `server.rs` : `CAPABILITIES` gagne `CAP_ENVIRONMENTS` ; `ClientCaps.environments` ; `mutates()` gagne
    `environment_create`, `environment_action`. `scope.rs` : règles de la table « Portées ».
- [ ] **Step 0 : numéros libres** : `= 30[89];|= 310;` dans `oneof method`, `= 148;` dans `Response`, `= 6[45];` dans
  `Workspace` (`project.proto`), `= 33;` dans `WorkspaceCreate` (`worktree.proto`) → aucun pris (sinon renuméroter dans
  le bloc, mettre à jour les tables, puis continuer).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `environments_messages_roundtrip` ; `workspace_without_env_reads` (un `Workspace` de J3 →
    `environment_id` vide, état `UNSPECIFIED`).
  - `config.rs` : `recipe_parse_limits` (257 recettes → erreur de fichier ; un champ de 64 Kio + 1 → erreur ; recette
    sans `create` → écartée avec diagnostic, les autres gardées ; `driver: docker` → écartée) ;
    `parses_orca_recipe_as_is` (la recette de la fixture `ORCA` de J3c, complétée par `create`, se lit) ;
    `parses_timeouts_number_and_map` ; `parses_scripts_refresh` ; `recipe_control_char_refused`.
  - `plugin_manifest.rs` : `vm_recipes_declarative` (admis en `declarative`, refusé en `data`, digest changé par une
    commande changée) ; `vm_recipe_path_escape_refused`.
  - `scope.rs` : `scope_rule_exhaustive` étendu ; `environment_action_rule_by_kind`.
  - `tests/environments.rs` : `environments_capability_announced` ; `recipe_list_repo_then_plugins`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 environments_
  workspace_without recipe_ parses_ vm_recipe scope_rule environment_action_rule` → FAIL.
- [ ] **Step 3 :** écrire les protos, la lecture, la contribution, les règles.
- [ ] **Step 4 :** → PASS ; les tests de J3c et J8e restent verts (celui du message « J11 » est mis à jour) ; portes ;
  porte Windows.
- [ ] **Step 5 :** commit « protocole : environments.v1, recettes du dépôt et des plugins ».

### Task 2 : pilote `shell` — scripts dans un terminal visible, `$NYRIS_ENV_RESULT`, délais

**Files :** Create `crates/nyris-daemon/src/environments/{driver.rs,output.rs}` ; Modify
`crates/nyris-daemon/src/environments/mod.rs` ; Test : `#[cfg(test)]` de `driver.rs`, `output.rs`,
`tests/environments.rs`.

**Interfaces :**
- Consumes : création d'un terminal du démon avec `TerminalCreate { cwd, argv, env, workspace_id, tab_title }` (J0, J2)
  et sa fin (code de sortie, J2) ; dernières lignes d'un terminal (`TerminalLastOutput`, J2) ; environnement de
  connexion (J2, `login_env`) ; `check_destination` (J11f T2).
- Produces (en-tête : Orca `shell-recipe-driver.ts`, `ephemeral-vm-recipe-env.ts`) :
  - `driver.rs` :
    - `pub(crate) enum Step { Create, Suspend, Resume, Destroy, Status, DryRun }` ;
    - `pub(crate) const BASE_ENV: &[&str]` (liste d'Orca : `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `LC_*`,
      `TERM`, `TZ`, `TMPDIR`, `XDG_*`, variables Windows) ; `pub(crate) fn step_env(base: &[(String, String)], pass_env:
      Option<&[String]>, vars: &StepVars) -> Vec<(String, String)>` (pure : `passEnv` absent → tout l'environnement de
      connexion ; présent → `BASE_ENV` et les noms ou préfixes `X_*` listés ; plus `NYRIS_ENV_ID`, `NYRIS_ENV_NAME`
      (`nyris-<8 hex>`), `NYRIS_PROJECT_ID`, `NYRIS_WORKSPACE_NAME`, `NYRIS_BRANCH`, `NYRIS_REPO_URL`, `NYRIS_ENV_RESULT`,
      `NYRIS_ENV_DRY_RUN=1` pour `DryRun`) ;
    - `pub(crate) struct StepOut { pub code: i32, pub result: Option<Vec<u8>>, pub tail: Vec<String> }` ;
    - `pub(crate) async fn run_step(state, env: &EnvRow, recipe: &RecipeEntry, step: Step, approved: &Approved) ->
      Result<StepOut, v1::Error>` : fichier de résultat neuf `<NYRIS_HOME>/environments/<id>/result-<step>.json` créé
      vide en 0600 (dossier 0700) ; terminal visible de l'espace de l'environnement, `cwd` = checkout principal,
      `argv` = shell de connexion `-c <commande approuvée>` (aucune donnée variable dans la commande : les valeurs
      passent par l'environnement), titre « <recette> : <create|…> » ; délai de `Timeouts` → terminal tué, `env_failed`
      « Délai dépassé (<n> s) » ; code non nul → `env_failed` avec les 40 dernières lignes ; résultat lu dans le fichier
      (64 Kio au plus), jamais dans la sortie du terminal ; fichier effacé après lecture ; `Status` facultatif ;
      `Approved` (J3c) exigé : la tâche 3 en est la seule source.
  - `output.rs` :
    - `pub(crate) enum Connect { Ssh { host: String, port: Option<u16>, user: Option<String>, identity_file:
      Option<PathBuf>, jump: Option<String> }, Exec(Vec<String>) }` ;
    - `pub(crate) fn parse(bytes: Option<&[u8]>) -> Result<Connect, v1::Error>` : absent ou vide → `env_invalid_output`
      (texte de l'écart 5) ; objet JSON à exactement une clé `ssh` ou `exec` ; `ssh` : `host`, `user`, `jump` par
      `check_destination`, `port` 1–65 535, `identity_file` absolu sans `-` en tête ; `exec` : tableau de 1 à 64
      chaînes de 4 Kio au plus, sans octet nul, le premier non vide et sans `-` en tête ; tout le reste →
      `env_invalid_output` ;
    - `pub(crate) fn to_json(c: &Connect) -> String` (forme gardée dans `environments.connect`).
  - Règle d'échec : `create` commencé puis délai, code non nul après écriture d'un résultat, ou résultat invalide →
    `destroy` lancé (si la recette en a un et que `destroyDisabled` est faux) avant l'état `failed` ; l'erreur de
    `destroy` s'ajoute au message.
- [ ] **Step 1 : tests rouges** :
  - `output.rs` : `output_ssh_validated` (`-oProxyCommand=x`, `a b`, `-J`, port 0, `identity_file: "-i"`, relatif →
    refus ; forme correcte → `Connect::Ssh`) ; `output_exec_array_only` (chaîne → refus ; tableau vide, 65 éléments,
    élément de 4 Kio + 1, octet nul → refus) ; `output_one_key_only` ; `output_missing_file_message`.
  - `driver.rs` : `step_env_pass_env` (`passEnv: ["AWS_*"]` → `AWS_REGION` gardé, `GITHUB_TOKEN` retiré, `PATH`
    gardé ; absent → tout) ; `env_name_shape`.
  - `tests/environments.rs` : `step_runs_in_visible_terminal` (terminal listé dans l'espace, titre, `cwd`) ;
    `result_never_from_terminal` (recette qui imprime un JSON valide sans écrire le fichier → `env_invalid_output`) ;
    `invalid_output_destroys` (le faux `destroy` est appelé, état `failed`) ; `timeout_destroys` (horloge simulée,
    délai 2 s) ; `failure_keeps_log_tail_40` (script qui écrit 100 lignes puis échoue → `log_tail` = les 40 dernières) ;
    `result_file_0600_removed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  output_ step_env env_name step_runs result_never invalid_output timeout_destroys failure_keeps result_file` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « environnements : pilote shell, résultat par fichier, machine détruite en cas d'échec ».

### Task 3 : confiance des recettes (J3c)

**Files :** Modify `crates/nyris-daemon/src/{projects/trust.rs,environments/{recipes.rs,driver.rs,mod.rs}}`, invite de
confiance de J3c dans l'app (`crates/nyris-app/src/sidebar/trust.rs`) ; Test : `#[cfg(test)]` de `trust.rs`,
`trust.rs` (app), `tests/environments.rs`.

**Interfaces :**
- Consumes : `trust::{hash, is_trusted, Approved}`, `KINDS`, `HookTrust` et son bras d'approbation (J3c, sur `main`) ;
  empreinte `declarative` d'un plugin approuvé (J8e) et plugins livrés (`bundled`, J8e T9).
- Produces :
  - `trust.rs` : `pub(crate) const RECIPES_KIND: &str = "environmentRecipes"; pub(crate) const REFRESH_KIND: &str =
    "refresh";` ajoutés à `KINDS` ; `pub(crate) fn recipes_content(defs: &[RecipeDef], root: &Path) -> String` (écart 2 :
    recettes triées par `id`, chaque champ sous un en-tête `# environmentRecipes[<id>].<champ>`, puis pour chaque
    premier mot de commande qui désigne un fichier ordinaire du checkout (lu par `open_regular` de J3d, 64 Kio au plus)
    un bloc `# file <chemin>` et son contenu ; un en-tête imité dans une commande → recette écartée) ; `is_trusted` :
    « Toujours pour ce projet » ne couvre ni `RECIPES_KIND` ni `REFRESH_KIND` ;
    `pub(crate) fn approved_recipe(db, checkout_id, file, defs, root, id) -> Result<Approved, v1::Error>` (seule
    source d'`Approved` pour le pilote ; empreinte **courante** relue juste avant chaque lancement ; sinon
    `env_recipe_untrusted`, « Approuvez les recettes de <fichier> ») ;
  - recette de plugin : approuvée par l'empreinte `declarative` installée et approuvée (J8e) ; plugin livré : par son
    empreinte embarquée ; `Recipe.trusted`, `trust_hash` remplis par `recipes_for` ;
  - app : l'invite de confiance de J3c montre la sorte « Recettes d'environnement » avec le contenu exact de
    `recipes_content` (commandes et fichiers appelés), « Approuver » = `HookTrust { kind: "environmentRecipes", hash }`.
- [ ] **Step 1 : tests rouges** :
  - `trust.rs` : `recipes_content_stable` (ordre des recettes du fichier sans effet) ; `recipe_header_forgery_refused`.
  - `tests/environments.rs` : `environment_recipe_untrusted` (recette neuve → `env_recipe_untrusted`, aucun terminal) ;
    `recipe_change_reasks` (un caractère de `create`) ; `recipe_script_file_change_reasks` (`create:
    ./scripts/vm.sh`, le fichier change) ; `recipe_not_covered_by_always` ; `plugin_recipe_trusted_by_install` ;
    `refresh_needs_trust`.
  - app : `trust_prompt_lists_recipe_files` (faux démon).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 recipes_content recipe_header environment_recipe_untrusted recipe_ plugin_recipe refresh_needs
  trust_prompt_lists` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J3c verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « environnements : recettes approuvées par empreinte, redemandées à chaque changement ».

### Task 4 : jonction par le pont (`ssh` ou `exec`), démon géré, musl, `scripts.refresh`

**Files :** Create `crates/nyris-daemon/src/environments/join.rs` ; Modify `crates/nyris-daemon/src/{environments/mod.rs,
hosts/ssh/{exec.rs,install.rs,bridge.rs},link/tunnel.rs,db.rs}`, `.github/workflows/server-release.yml` ; Test :
`#[cfg(test)]` de `join.rs`, `install.rs`, `tests/environments.rs`.

**Interfaces :**
- Consumes : `Transport::{Ssh, Exec}`, `remote_argv`, `SshCall`, `Remote::{Probe, Bridge, Install}`, `argv` (J11f T2) ;
  `install`, `platform`, `Platform` (J11f T5) ; `open_bridge` et le branchement par sorte d'hôte de `link/tunnel.rs`
  (J11f T6, J11b T7) ; registre `remote_hosts` (`RemoteHostRow`, `Db::remote_host_upsert`, J11b T6) ; appel du démon local vers un
  hôte distant `hosts::remote` (J11e, son écart 6) pour `ProjectSetupCreate { clone }` (J11e T10) et `WorkspaceCreate`
  (J3) sur la machine ; `ensure_j11_columns()` (J11a2 T2) ; requêtes git de J5 par le tunnel (récupération et retard
  sur l'amont — noms à relire).
- Produces :
  - `db.rs` : `ensure_j11_columns()` gagne `ALTER TABLE environments ADD COLUMN remote_workspace_id TEXT` (idempotent ;
    `j11_columns_idempotent` reste vert) ; la table du §5.30 de la spec est mise à jour dans le même commit.
  - `exec.rs` (J11f) : `SshCall { …, identity_file: Option<PathBuf>, known_hosts: Option<PathBuf> }` → `-o
    IdentityFile=…`, `-o IdentitiesOnly=yes`, `-o UserKnownHostsFile=…`, `-o StrictHostKeyChecking=accept-new` (écart
    4) ; golden de J11f inchangé pour les cibles ordinaires.
  - `install.rs` (J11f, R23) : `Platform::{LinuxX64Musl, LinuxArm64Musl}` ; `pub(crate) fn platform_from(uname_sm: &str,
    libc_probe: &str) -> Result<Platform, v1::Error>` (sonde fixe `sh -c 'ldd --version 2>&1 | head -n 1; ls
    /etc/alpine-release 2>/dev/null'` ; `musl` ou `alpine-release` → plateforme musl) ; `server-release.yml` :
    archives `linux-x64-musl`, `linux-arm64-musl` (cibles `*-unknown-linux-musl`, liaison statique) dans le même
    `nyris-release.json` (`kind: server`, J11f).
  - `join.rs` :
    - `pub(crate) fn transport_of(env_id: &str, c: &Connect, home: &Path) -> Transport` (pure : `Ssh` → `SshCall`
      d'alias `nyris-env-<8 hex>`, destination par `-o HostName`, `known_hosts` de l'écart 4 ; `Exec` → le tableau tel
      quel) ;
    - `pub(crate) async fn join(state, env: &EnvRow, c: &Connect, op: &OpHandle) -> Result<JoinOut, v1::Error>` :
      sondes `--version` par `remote_argv` (jetons fixes de R8) ; aucun démon → `install(Source::Here` si même
      plateforme, sinon `Release)` ; session de pont (inscription de la clé de machine, R3) ; ligne `remote_hosts {
      kind: environment, environment_id, host_id, reconnect_on_launch: 0 }` ; `environments.connect` (JSON validé),
      `host_id` ; emplacement du projet sur la machine (`ProjectSetupCreate { method: clone, url: remote du checkout
      principal }`, J11e) puis espace (même nom, branche) → `remote_workspace_id` ; état `ready`. **Aucune** offre
      d'appairage, aucune écoute ;
    - `pub(crate) async fn refresh_if_behind(state, env: &EnvRow) -> Result<bool, v1::Error>` : sur la machine, par le
      tunnel, récupération de l'amont puis retard de la branche de l'espace ; retard > 0 → `scripts.refresh` approuvé
      (tâche 3) lancé dans un terminal de l'espace distant (`TerminalCreate { argv: [shell, "-c", <approuvé>] }`) ; rend
      vrai s'il a été lancé.
- [ ] **Step 1 : tests rouges** :
  - `join.rs` : `transport_of_ssh_uses_hostname` (alias synthétique, `-o HostName`, `accept-new`, `known_hosts` sous
    `<NYRIS_HOME>/ssh/`) ; `transport_of_exec_verbatim`.
  - `install.rs` : `platform_musl_detected` (`Linux x86_64` + `musl libc (x86_64)` → `LinuxX64Musl` ; glibc →
    `LinuxX64`).
  - `tests/environments.rs` : `environment_exec_bridge` (faux `multipass` : `argv` relevé = `["multipass", "exec",
    "nyris-…", "--", "sh", "-c", "exec ~/.nyris/bin/nyris bridge --stdin-delegation"]` puis le jeton géré, aucun shell
    local, démon de la machine joint, `kind = environment`) ; `join_via_ssh_bridge` (faux `ssh` de J11f) ;
    `never_pairing_offer` (aucune ligne d'offre, aucune `PairRequest`, aucune écoute ouverte pendant la jonction) ;
    `environment_remote_workspace_created` (espace distant de même nom ; `remote_workspace_id` gardé) ;
    `refresh_when_behind_only` (dépôt de la machine à jour → rien ; en retard d'un commit → terminal `refresh`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  transport_of platform_musl environment_exec_bridge join_via never_pairing environment_remote refresh_when j11_columns`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J11f verts (`ssh_argv_golden` inchangé) ; portes ; porte Windows.
- [ ] **Step 5 :** commit « environnements : jonction par le pont, démons gérés musl, scripts.refresh ».

### Task 5 : cycle de vie et interface (états, veille, réveil, destruction, carte d'échec, « Exécuter sur »)

**Files :** Create `crates/nyris-daemon/src/{environments/lifecycle.rs,db/environments.rs}`,
`crates/nyris-app/src/environments/{mod.rs,card.rs}` ; Modify `crates/nyris-daemon/src/{environments/mod.rs,db.rs,
projects/create.rs}` (`WorkspaceCreate.environment_recipe`), `crates/nyris-app/src/{main.rs,sidebar/{menu.rs,delete.rs,
card.rs,machines.rs},commands.rs,hosts/{run_on.rs,mod.rs}}` (J11e) ; Test : `#[cfg(test)]` de ces fichiers, `tests/environments.rs`.

**Interfaces :**
- Consumes : `operations::start`, `OpHandle` (J3) ; vérification des gestes humains (J11b T5) ; `Terminals::park_now(id)` (J11i T4) ; `HostStateChanged` (49, J11e) ; `ProjectsChanged` (J3) ; `Hosts`,
  `hosts::link_of(space, cx)` et les clés `SpaceRef` (`"<host_id>:<workspace_id>"`, J11e T2) ; `run_on.rs` (J11e T5) ; dialogue de suppression (J3, `sidebar/delete.rs`).
- Produces :
  - `db/environments.rs` : `pub(crate) struct EnvRow { pub id, pub workspace_id, pub project_id, pub recipe, pub
    recipe_hash, pub state: String, pub connect: Option<String>, pub host_id: Option<String>, pub remote_workspace_id:
    Option<String>, pub last_error: Option<String>, pub created_at_ms: i64, pub suspended_at_ms: Option<i64> }` ;
    `Db::env_insert`, `env_get`, `env_list(project_id: Option<&str>)`, `env_set_state(id, state, last_error)`,
    `env_set_joined(id, connect, host_id, remote_workspace_id)`, `env_delete(id)`.
  - `lifecycle.rs` :
    - bras 309 et `WorkspaceCreate { environment_recipe }` : recette connue et approuvée (sinon `env_recipe_untrusted`
      avant toute ligne) ; ligne d'espace locale (écart 3), `environments` en `provisioning`, opération longue (`create`,
      jonction, `ready` ; ou `failed`) ; progression « Construction », « Jonction », « Installation », « Mise en place » ;
    - bras 310 : `suspend` (terminaux de l'espace distant stationnés par `park_now` sur la machine, sessions vers elle fermées, script `suspend`,
      `suspended`, `suspended_at_ms`) ; `resume` (`resume`, nouvelle lecture du résultat, jonction, `refresh_if_behind`,
      `ready`) ; `refresh` (`refresh_if_behind` forcé) ; `recover` (`status` s'il existe, puis jonction ; sinon `resume`)
      ; `destroy` (`destroy`, ligne `remote_hosts` retirée, `known_hosts` de l'environnement effacé, `environments`
      effacée ; `destroyDisabled` → `invalid_argument` « Cette recette interdit la destruction ») ;
    - chaque changement → `Workspace.environment_state` à jour, `ProjectsChanged` et `HostStateChanged { environments
      }`.
  - app :
    - « Exécuter sur » (J11e) gagne les recettes du projet (`Environments.recipes`) : « <nom> » si approuvée, « <nom> —
      Approuver… » sinon (ouvre l'invite de confiance) ;
    - `card.rs` : carte d'un espace d'environnement : « Construction… » (ambre, setup en cours), « Prête », « En
      veille », « La machine n'a pas pu être construite » avec les 40 dernières lignes en police du terminal,
      « Réessayer » (`recover`), « Détruire… » ; lignes de 24 px et marges par `zoom::scaled` ; état lu en mot par le
      lecteur d'écran ;
    - menu d'un espace d'environnement : « Mettre en veille », « Réveiller », « Mettre à jour le dépôt »
      (`refresh`), « Détruire la machine… » ;
    - `delete.rs` : supprimer un espace d'environnement propose la case « Détruire la machine » (décochée par défaut,
      grisée si `can_destroy` est faux) ; cochée → `environment_action { destroy }` puis suppression ;
    - hôte d'un espace (J11e) : `pub(crate) fn env_space_key(ws: &v1::Workspace, envs: &[v1::Environment]) ->
      Option<String>` (pure) : `environment_id` posé et état `READY` → `SpaceRef::key(Some(host_id),
      remote_workspace_id)` ; les vues de l'espace passent cette clé à `hosts::link_of` ; `sidebar/machines.rs` (J11e
      T4) saute les hôtes `kind = environment` (écart 3) ; la machine reste dans l'élément « Machines » de la barre
      d'état et dans la palette.
- [ ] **Step 1 : tests rouges** :
  - `tests/environments.rs` : `create_states_sequence` (`provisioning` → `ready`, événements dans l'ordre) ;
    `suspend_then_resume_rejoins` ; `destroy_needs_gesture` (appareil `control` sans preuve → `human_required` ; CLI
    distante → sortie 3) ; `destroy_disabled_respected` ; `recover_after_failure`.
  - app (faux démon) : `failure_card_shows_tail` ; `run_on_lists_recipes` (approuvée, à approuver) ;
    `workspace_delete_keeps_machine_by_default` ; `env_workspace_routes_to_env_host` (onglet ouvert dans l'espace →
    `TerminalCreate` envoyé au `Link` de la machine avec `remote_workspace_id`) ; `env_host_has_no_sidebar_section` ;
    `card_zoom_200_no_overflow`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 create_states suspend_then destroy_ recover_after failure_card run_on_lists workspace_delete_keeps
  env_workspace_routes env_host_has_no card_zoom` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « environnements : cycle de vie, veille, réveil, destruction, carte d'échec ».

### Task 6 : docteurs `vm recipe doctor`, `vm env doctor`

**Files :** Create `crates/nyris-daemon/src/environments/doctor.rs`, `crates/nyris-cli/src/vm.rs`,
`crates/nyris-cli/tests/vm.rs` ; Modify `crates/nyris-daemon/src/load/doctor.rs` (J11i T6), `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `doctor.rs`, `crates/nyris-cli/tests/vm.rs`,
`tests/environments.rs`.

**Interfaces :**
- Consumes : `Doctor { DoctorTarget target; string name }` (307), `DoctorReport` (147), `DoctorLine { key, state, value,
  reason }`, `DoctorState::{OK, WARN, FAIL, SKIP}`, `lines(target, facts)` et `trait Probe` (J11i T6, `load/doctor.rs`,
  qui rend `unsupported` pour `RECIPE` et `ENVIRONMENT` jusqu'ici), `doctor_text::{label, text}` (runtime, J11i T6) ; détection des agents de J6 (présence et état de connexion, sans lire de
  fichier d'identifiants) ; `run_step(DryRun)` (tâche 2) ; `approved_recipe` (tâche 3) ; tunnel vers la machine (J11b).
- Produces (en-tête : Orca `src/main/environment-doctor/`, `repo-tool-requirements.ts`) :
  - cible `DOCTOR_TARGET_RECIPE` (`name` = identifiant de la recette ; sur le démon du projet) : une ligne par point
    (clés `recipe.fields`, `recipe.scripts`, `recipe.files`, `recipe.trust`, `recipe.dry_run`) : recette lue et ses diagnostics ; chaque commande
    déclarée non vide ; fichiers appelés présents ; approbation à jour ; `dryRun: true` et approuvée → `create` lancé
    avec `NYRIS_ENV_DRY_RUN=1` dont le résultat doit se lire (`output::parse`) sans qu'aucune machine ne soit créée
    (la recette s'y engage ; Nyris ne lance pas `destroy` après un essai) ; sinon « essai à blanc non proposé » ;
  - cible `DOCTOR_TARGET_ENVIRONMENT` (`name` = identifiant de l'environnement ; envoyée par le tunnel au démon de la
    machine, qui la sert pour lui-même) : `git` ; outils du dépôt d'après ses fichiers
    (`pub(crate) const MARKERS: &[(&str, &str)]` : `Cargo.toml` → `cargo`, `go.mod` → `go`, `uv.lock` → `uv`, `Gemfile`
    → `bundle`, `pyproject.toml` et `requirements.txt` → `python3`, `package.json` → `node` et le gestionnaire de son
    fichier de verrou) ; CLI d'agents installées et connectées (J6) ; jamais un fichier d'identifiants lu ni montré ;
  - CLI : `nyris vm recipe doctor [<recette>] [--project <p>] [--json]`, `nyris vm env doctor [<environnement>]
    [--json]` ; même sortie que `nyris doctor` (codes de J8 : 0 tout vert, 1 un point en échec).
- [ ] **Step 1 : tests rouges** : `doctor.rs` : `repo_markers_detected` ; `tests/environments.rs` :
  `recipe_doctor_lines` ; `recipe_doctor_dry_run_json` (essai qui écrit un résultat valide → ligne verte ; invalide →
  ligne en échec, rien créé) ; `recipe_doctor_untrusted_no_run` ; `env_doctor_repo_tools` ; `env_doctor_no_secrets`
  (faux `~/.claude/.credentials.json` et `~/.codex/auth.json` sur la machine : absents du rapport, jamais ouverts) ;
  `cli/tests/vm.rs` : `vm_recipe_doctor_json` ; `vm_env_doctor_text` ; `vm_without_cap`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 repo_markers recipe_doctor env_doctor vm_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « docteurs des recettes et des environnements ».

### Task 7 : plugin Multipass livré, skill `nyris-per-workspace-env`, CLI des recettes

**Files :** Create `crates/nyris-runtime/plugins/nyris.multipass/{nyris-plugin.json,recipes/ubuntu-lts.json,LICENSE}`,
`crates/nyris-runtime/skills/nyris-per-workspace-env/SKILL.md`, `crates/nyris-cli/tests/environment.rs` ; Modify
`crates/nyris-runtime/src/{bundled_plugins.rs,bundled_skills.rs}` (J8e, J8c), `crates/nyris-cli/src/{environment.rs,
main.rs}` ; Test : `#[cfg(test)]` de `bundled_plugins.rs`, `bundled_skills.rs`, `crates/nyris-cli/tests/environment.rs`,
`tests/environments.rs`.

**Interfaces :**
- Consumes : `BundledPlugin`, `BUNDLED_PLUGINS` (J8e T9) ; `BundledSkill`, `BUNDLED` (J8c T3) ; `environment.rs` (J11f
  T11, verbes des hôtes gérés) ; sortie et consentement de la CLI (J8a).
- Produces :
  - `nyris.multipass` (profil `declarative`, `contributes.vmRecipes: [{"path": "recipes/ubuntu-lts.json"}]`) ; recette
    `multipass-ubuntu-lts` (« Multipass Ubuntu LTS », en-tête : Orca `stablyai.orca-multipass-recipes`) : `create` =
    `multipass launch 24.04 --name "$NYRIS_ENV_NAME" --cpus 4 --memory 8G --disk 40G && printf
    '{"exec":["multipass","exec","%s","--"]}' "$NYRIS_ENV_NAME" > "$NYRIS_ENV_RESULT"` ; `suspend` = `multipass stop
    "$NYRIS_ENV_NAME"` ; `resume` = `multipass start "$NYRIS_ENV_NAME" && printf … > "$NYRIS_ENV_RESULT"` ; `destroy` =
    `multipass delete --purge "$NYRIS_ENV_NAME"` ; `status` = `multipass info "$NYRIS_ENV_NAME" --format json` ;
    `timeoutSeconds: {"create": 900}` ; `LICENSE` avec la notice MIT d'Orca (texte venu du clone, jamais de mémoire) ;
    ajouté à `BUNDLED_PLUGINS` (installé au démarrage comme les livrés de J8e).
  - `SKILL.md` (`name: nyris-per-workspace-env`, `description` : écrire, essayer et utiliser une recette d'environnement
    par espace ; `when_to_use`) : forme d'une recette (clés de l'écart 1, `timeoutSeconds`, `passEnv`), résultat dans
    `$NYRIS_ENV_RESULT` (`ssh` ou `exec`, exemples Docker `{"exec": ["docker", "exec", "-i", "<id>"]}` et SSH),
    variables `NYRIS_ENV_*`, approbation par l'humain, `nyris vm recipe doctor`, lecture de la carte d'échec, aucune
    clé ni jeton écrit dans une recette ; ajoutée à `BUNDLED` (64 Kio au plus, règles de J8c).
  - CLI : `nyris environment create <recette> [--project <p>] [--name <n>] [--branch <b>]`, `environment suspend <id>`,
    `environment resume <id>`, `environment destroy <id>` (geste humain : sortie 3 sans humain, `--yes` exigé en local,
    J8) ; `environment list|show|status` montrent hôtes gérés (J11f) et environnements à recettes ; texte et `--json` ;
    démon sans `environments.v1` → phrase de J8a.
- [ ] **Step 1 : tests rouges** : `bundled_plugins.rs` : `multipass_plugin_manifest_valid` (`parse`, `check_tree`,
  profil `declarative`, recette lue par `RecipeDef`) ; `bundled_skills.rs` : `per_workspace_env_skill_bundled` (frontmatter
  valide, taille) ; `tests/environments.rs` : `multipass_create_writes_exec` (faux `multipass` qui note ses arguments :
  `launch 24.04 --name nyris-…` puis le résultat `exec` lu) ; `bundled_recipe_trusted` ;
  `real_multipass` (`#[ignore]`, à la main) ; `cli/tests/environment.rs` : `environment_create_suspend_resume` ;
  `environment_destroy_exit_3` ; `environment_list_json_both_kinds`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 multipass_ per_workspace_env bundled_recipe environment_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J8c et J8e verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « plugin Multipass livré, skill nyris-per-workspace-env, nyris environment create ».

### Task 8 : bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/environments.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`tests/environments.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; enregistreur de goldens (J11a1 T7).
- Produces : le scénario qui suit le « Livré ».
- [ ] **Step 1 : test `j11j_end_to_end`** (faux `multipass`, démon réel pour la machine) : recette `exec` du dépôt
  refusée tant qu'elle n'est pas approuvée ; `HookTrust` ; `WorkspaceCreate { environment_recipe }` → terminal `create`
  visible, `provisioning` puis `ready` ; machine jointe par `exec` et le pont, démon géré envoyé depuis la machine, espace
  distant créé ; un terminal ouvert dans l'espace tourne sur la machine ; `suspend` puis `resume` avec un commit en
  retard → `refresh` lancé ; `Doctor { DOCTOR_TARGET_ENVIRONMENT }` → `git` `OK` ; `destroy` par geste humain → machine détruite,
  hôte retiré du registre. Même parcours court pour une recette `ssh` (faux `ssh` de J11f). Goldens `environments.v1`
  (`Environments`, `EnvironmentAction`) pour J11m et J11n.
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : champs d'`environmentRecipes` et
  diagnostics, 256 recettes, variables de base de `passEnv`, machine rejetée détruite, marqueurs d'outils du docteur,
  recette Multipass (24.04, 4 CPU, 8 Go, 40 Go), skill `per-workspace-env`. `docs/features.md` : la table « Lignes » de
  ce plan.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli
  -p nyris-fake-ssh`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  clippy du workspace, porte Windows, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J11j : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY avec Multipass installé, `NYRIS_HOME`
de test : sur un dépôt de test, « Nouvel espace » > « Exécuter sur : Multipass Ubuntu LTS » : la construction se lit
dans le terminal, la carte passe de « Construction… » (ambre) à « Prête » ; un terminal de l'espace montre `uname -a`
d'Ubuntu ; `nyris vm env doctor` liste `git` et les outils du dépôt ; « Mettre en veille » puis « Réveiller » ;
supprimer l'espace en cochant « Détruire la machine » : `multipass list` ne la montre plus ; une recette Docker écrite à
la main (`docker run -d …` puis `{"exec": ["docker", "exec", "-i", "<id>"]}`) se rejoint de même ; VoiceOver lit l'état
de la carte.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Écran « Nouvel espace » du téléphone : « Exécuter sur : <recette> », carte d'échec, veille et réveil | J11m, J11n |
| Fournisseurs à SDK (Vercel Sandbox, Fly, Modal) au-delà des recettes de l'utilisateur | hors J11 (recettes suffisent, §5.27) ; à rouvrir par une spec si demandé |
| Identifiants des recettes dans un coffre (clé matérielle) | J14 |

## Self-review

- **Couverture de la spec** : §5.27 recettes → 1 ; pilote `shell` et résultat (R23) → 2 ; jonction par le pont, jamais
  d'offre → 4 ; confiance → 3 ; cycle de vie, états, `Workspace` 64–65, veille, réveil, destruction, `scripts.refresh`
  → 4, 5 ; docteurs → 6 ; plugin Multipass, skill → 7 ; R23 musl → 4 ; §5.29 `environment` (recettes), `vm` → 6, 7 ;
  §5.30 `environments` (+ `remote_workspace_id` par R26) → 4, 5 ; §5.33 ambre → 5. Tests du §9 : `recipe_parse_limits`
  → 1 ; `environment_recipe_untrusted` → 3 ; `environment_exec_bridge` → 4 ; CLI de chaque verbe (`vm`,
  `environment` des recettes) → 6, 7 ; bout en bout → 8.
- **Types** : `RecipeDef`, `Timeouts` (1) repris en 2, 3, 6, 7 ; `RecipeEntry`, `RecipeSource` (1) en 3, 5 ; `Connect`,
  `parse` (2) en 4, 6 ; `run_step`, `Step` (2) en 5, 6 ; `approved_recipe` (3) en 2, 4, 6 ; `EnvRow` (5) en 2, 4 ;
  `Transport`, `SshCall`, `install`, `Platform`, `open_bridge` de J11f ; noms amont : `Doctor`, `DoctorTarget`, `DoctorLine`,
  `park_now` (J11i, alignés) ; git par le tunnel (J5), plugins (J8e), skills (J8c) ; alignés sur J11e (`SpaceRef`,
  `hosts::link_of`, `hosts::remote`, `run_on.rs`), J11b (`RemoteHostRow`) et J11f.
- **Review Focus** : cinq scénarios, chacun relié à son test (3, 2/4, 2, 4/2, 5).
- **Proportion** : signatures, valeurs, ordres de contrôle et assertions ; aucun corps de fonction ; aucun crate neuf.
