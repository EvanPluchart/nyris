# J14o — Projets multi-dépôts et finitions des projets : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14o (9 tâches) **exige J14i** (secrets de projet) et avance à côté de J14n. T4 (revues
croisées) se sert du trait `Forge` de J14n T1 : si J14o passe avant, T4 utilise l'énumération de J5d et le rapport le
dit. Le second fusionné des deux garde les lignes des deux. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** un projet peut couvrir plusieurs dépôts. Une tâche crée un worktree par membre sous un dossier commun, et les
commits, les PR et les revues se font sur tous les membres à la fois. Le plan livre aussi :
- `worktree.include` et les préréglages sparse ;
- les détecteurs de scripts de setup d'autres outils ;
- les sources de worktrees externes et leur visibilité par défaut ;
- l'éditeur des statuts et le menu emoji ;
- les variables et secrets de projet, au coffre.

**Architecture :**
- **Démon** : `projects/` (J3) gagne :
  - `projects/multi.rs` : membres, disposition, dossiers de tâche ;
  - `projects/include.rs` et `projects/sparse.rs` ;
  - `projects/setup_detect.rs` ;
  - `projects/statuses.rs` ;
  - `projects/env.rs` : variables et secrets de projet ;
  - `projects/scan.rs` (J3d) : profondeur portée à 4, sous-modules.
- **Données** : migration `0025_projects_multi.sql`.
- **App** :
  - réglages du projet (membres, disposition, sparse, variables) ;
  - dialogue de nouvel espace (préréglage sparse) ;
  - éditeur des statuts ;
  - menu `:shortcode:`.

**Tech Stack :** Rust 1.100.1, `ignore` (J3d), `git`, `serde_json` ; table emojibase (MIT) générée dans
`crates/nyris-runtime/src/emoji_table.rs` par un script versionné. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.22 entière, §5.8 (flux du terminal vers le téléphone et le client web), §5.16 (coffre) ;
- §7 J14o ;
- §8.2 :
  - J3 : l. 132, 133, 136, 141 ; sources, visibilité, statuts, emoji, secrets ; détecteurs de setup ;
    `worktree.include` ;
  - J5 : l. 220 (revues multi-dépôts), l. 240 ;
- §9.

**Sources (MIT) :**
- Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
  - `src/main/project-groups/` ;
  - `src/main/worktree-include-file.ts` (déjà suivi en J3c) ;
  - `src/renderer/src/components/sparse*` ;
  - `src/shared/workspace-setup/setup-script-import-*.ts` ;
  - `src/renderer/src/components/new-workspace/` (emoji en mots) ;
- emojibase (MIT) pour la table des emoji.
Aucun code GPL n'est lu.

**Écart avec la spec §7 :**
- **l. 132 est déjà `[x]`.** J3d l'a cochée : groupes, « Ajouter un dossier… », profondeur 3. T2 porte la profondeur
  à 4 (spec §5.22) et propose les dépôts trouvés comme membres d'un projet multi-dépôts. La ligne reste `[x]`, et la
  note est mise à jour.

## Numéros (bloc de J14o dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 726 `project_members_set` (CONTROL), 727 `task_folder_create` (CONTROL), 728 `task_folder_remove` (CONTROL), 729 `cross_commit` (CONTROL), 730 `cross_pr_open` (CONTROL), 731 `cross_reviews_get` (READ), 732 `setup_detect` (READ), 733 `setup_import` (HUMAN_GESTURE), 734 `statuses_set` (CONTROL), 735 `project_env_get` (READ), 736 `project_env_set` (HUMAN_GESTURE ; secret : LOCAL_ONLY + geste humain local), 737 `sparse_presets_get` (READ) | — |
| `Response` | 347 `task_folder`, 348 `cross_op`, 349 `cross_reviews`, 350 `setup_detected`, 351 `project_env`, 352 `sparse_presets` | — |
| `Event` | 139 `task_folder_changed`, 140 `statuses_changed` | — |
| `ProjectSettings` / `…Set` | 34/23 `members` (`repeated ProjectMember`), 35/24 `task_layout` (`<racine>/<membre>` par défaut), 36/25 `sparse_presets` (`repeated SparsePreset`), 37/26 `worktree_sources` (`repeated string`), 38/27 `external_visibility_default`, 39/28 `env_in_terminals` (bool : poser les variables du projet dans les terminaux de l'espace) | — |
| Champs ajoutés (J0–J13) | 540 `Workspace.task_folder_id` (J3), 541 `WorkspaceCreate.sparse_preset` (J3c), 542 `WorkspaceCreate.members` (J3c, sous-ensemble des membres) | 543…549 |
| Migration | `0025_projects_multi.sql` | — |

Capacité : `projects.multi.v1` (`CAP_PROJECTS_MULTI`). Codes (sortie 1) : `member_not_repo`, `task_folder_partial`
(un membre a échoué, les autres gardés et listés), `sparse_unsupported`, `include_outside_repo`, `setup_import_unsafe`,
`env_literal_secret` (déjà défini par J14l). Ils s'ajoutent à la liste de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Une opération par membre, sans tout-ou-rien caché.** Créer, committer, ouvrir les PR : chaque membre est traité et
  son résultat listé. Un échec partiel garde ce qui a réussi, le dit (`task_folder_partial`) et propose « Réessayer
  les membres en échec ».
- **Suppression par inode** (J3 §8) : un dossier de tâche n'est supprimé que si l'inode de chaque worktree est celui
  créé par Nyris, et après le contrôle de travail non poussé de J3c, membre par membre.
- **`worktree.include` copie, ne lie jamais.** Un chemin qui sort du dépôt source (`..`, lien symbolique, absolu) est
  refusé (`include_outside_repo`).
- **Secrets de projet** :
  - nommés `projet/<id>/<NOM>` au coffre (convention amendée de J14i) ;
  - jamais écrits dans `orca.yaml` ni `nyris.yaml` (la clé `secrets:` n'y liste que des noms) ;
  - même règle `looks_secret` que J14l ;
  - posés dans les terminaux de l'espace seulement si l'humain l'a choisi, avec l'avertissement de §5.8 : « Ce que le
    terminal affiche part dans son flux, vers le téléphone et le client web ».
- **Import d'un script de setup** : montré en entier, importé par un geste humain, jamais lancé à l'import. La
  confiance de J3c s'applique ensuite.
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458`, direction « Atelier ».
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Un dossier de tâche supprimé de travers.** Un membre avec du travail non poussé bloque sa suppression, pas celle
   des autres. Un dossier remplacé (inode différent) n'est jamais supprimé. → T3 (`task_folder_remove_per_member`,
   `task_folder_inode_guard`).
2. **Un `worktree.include` qui sort du dépôt.** `../secret`, `/etc/passwd`, lien symbolique vers l'extérieur : refusés.
   La copie d'un fichier ne suit pas un lien. → T5 (`include_outside_repo_refused`, `include_copies_not_links`).
3. **Un secret écrit dans `orca.yaml` ou montré en clair.** `secrets:` relu ne contient que des noms ; le terminal
   n'a les valeurs que si `env_in_terminals`. → T8 (`project_secrets_never_in_yaml`,
   `project_env_terminals_opt_in`).
4. **Une PR croisée liée à la mauvaise.** Les descriptions de PR listent les PR sœurs par URL, mises à jour après la
   dernière création. → T4 (`cross_pr_links_siblings`).
5. **Un script importé lancé sans confiance.** L'import pose le script dans la configuration locale ; aucun lancement
   avant la confiance de J3c. → T6 (`setup_import_not_run`).

---

### Task 1 : contrat `projects.multi.v1`, migration

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14o T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14o' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Create `proto/nyris/v1/projects_multi.proto`, `crates/nyris-daemon/migrations/0025_projects_multi.sql` ;
Modify `proto/nyris/v1/{project.proto,daemon.proto}`, `crates/nyris-daemon/src/{server.rs,projects/mod.rs}`,
`crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`, `#[cfg(test)]`.

**Interfaces :**
- Consumes : la table de J14a ; `ProjectSettings` et `…Set` (J3) ; `Workspace` (J3).
- Produces :
  - `ProjectMember { string id = 1; string path = 2 /* relatif à la racine du projet */; string kind = 3 /* repo |
    submodule */; string default_base = 4; }` ; `SparsePreset { string name = 1; repeated string dirs = 2; }` ;
  - messages de 726 à 737, réponses 347 à 352, événements 139 et 140 ; `ProjectSettings` 34 à 39 et `…Set` 23 à 28 ;
    champs 540 à 542 ;
  - `0025_projects_multi.sql` : `task_folders (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
    path TEXT NOT NULL, branch TEXT NOT NULL, created_at INTEGER NOT NULL)` ; `task_folder_members (task_folder_id TEXT
    NOT NULL REFERENCES task_folders(id) ON DELETE CASCADE, member_id TEXT NOT NULL, workspace_id TEXT REFERENCES
    workspaces(id), inode INTEGER, state TEXT NOT NULL, PRIMARY KEY (task_folder_id, member_id))` ;
    `project_statuses (project_id TEXT, id TEXT, name TEXT NOT NULL, color INTEGER, icon TEXT, rank INTEGER NOT NULL,
    PRIMARY KEY (project_id, id))` ;
  - `CAP_PROJECTS_MULTI` ; codes → 1.
- [ ] **Step 0 :** numéros libres ; noms des tables `projects` et `workspaces` ; où vivent aujourd'hui les statuts de
  J3d (`settings.json` ?).
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope` ;
  `migration_0025`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 scope
  migration_0025` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : contrat projects.multi.v1, dossiers de tâche ».

### Task 2 : groupes et scan

**Files :** Modify `crates/nyris-daemon/src/projects/scan.rs` (J3d), `crates/nyris-app/src/sidebar/folder.rs` ;
Test : `#[cfg(test)]` de `scan.rs`.

**Interfaces :**
- Consumes : parcours `ignore` de J3d (`.gitignore` respecté, dossiers sautés, 100 dépôts au plus).
- Produces :
  - profondeur 4 (spec) au lieu de 3 ; sous-modules lus par `.gitmodules` et marqués ;
  - après le scan, choix « Projets séparés », « Groupe adossé au dossier » (J3d) ou **« Un projet multi-dépôts »** (T3)
    avec les dépôts cochés comme membres.
- [ ] **Step 1 : tests rouges** : `scan_depth_4` ; `scan_submodules_marked` ; `scan_respects_gitignore` (inchangé) ;
  app : `scan_offers_multi_repo`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 scan_` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : scan à quatre niveaux, sous-modules, projet multi-dépôts proposé ».

### Task 3 : projet multi-dépôts et dossiers de tâche

**Files :** Create `crates/nyris-daemon/src/projects/multi.rs` ; Modify la création et la suppression d'espaces (J3c),
le dialogue de nouvel espace et les réglages du projet dans l'app ; Test : `#[cfg(test)]`, dépôts temporaires.

**Interfaces :**
- Consumes : création de worktree et contrôle de travail non poussé (J3c) ; suppression par inode (J3) ; bases par
  membre.
- Produces :
  - `project_members_set` (726) : chaque membre doit être un dépôt (`member_not_repo`) ;
  - `task_folder_create` (727) : dossier `<racine de tâche>/<nom>` ; pour chaque membre choisi, un worktree
    `<dossier>/<membre>` sur la même branche, depuis la base du membre ; un espace par membre, lié par
    `task_folder_id` (540) ; `TaskFolderChanged` ;
  - `task_folder_remove` (728) : membre par membre, contrôle de J3c, puis garde par inode ; le dossier commun est
    supprimé seulement s'il est vide ;
  - espace dossier non git (l. 133) : déjà fait en J3d pour un projet dossier ; un dossier de tâche peut contenir un
    membre dossier simple (copié, pas de worktree).
- [ ] **Step 0 :** fonctions de création et de suppression de J3c (noms) ; garde par inode de J3.
- [ ] **Step 1 : tests rouges** : `task_folder_create_all_members` ; `task_folder_partial_keeps_success` ;
  `task_folder_remove_per_member` ; `task_folder_inode_guard` ; `member_not_repo_refused`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 task_folder_
  member_not_repo` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : projets multi-dépôts, dossiers de tâche ».

### Task 4 : commits, PR et revues croisés

**Files :** Create `crates/nyris-daemon/src/projects/cross.rs`, `crates/nyris-app/src/review/cross.rs` ; Test :
`#[cfg(test)]`, faux `gh`.

**Interfaces :**
- Consumes : commit de J5a ; création de PR de J5d (`create.rs`, `find_template`) ou trait `Forge` de J14n ;
  `OperationStarted` (J5a).
- Produces :
  - « Committer partout » (729) : même message, un commit par membre qui a des changements ; résultats par membre ;
  - « Ouvrir les PR » (730) : une PR par membre ; après la dernière, chaque description est mise à jour avec la liste
    des PR sœurs (« PR liées : <url>, … ») ;
  - revues multi-dépôts (731, l. 220) : la page de revue liste les PR du dossier de tâche ensemble, avec leur état et
    leurs vérifications.
- [ ] **Step 0 :** J14n est-il fusionné (trait `Forge`) ? Sinon l'énumération de J5d.
- [ ] **Step 1 : tests rouges** : `cross_commit_only_changed_members` ; `cross_pr_links_siblings` ;
  `cross_pr_partial_failure_listed` ; `cross_reviews_grouped`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 cross_` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : commits, PR et revues sur tous les membres ».

### Task 5 : `worktree.include` et sparse

**Files :** Create `crates/nyris-daemon/src/projects/{include.rs,sparse.rs}` ; Modify la création d'espace (J3c), le
dialogue de nouvel espace ; Test : `#[cfg(test)]`, dépôts temporaires.

**Interfaces :**
- Consumes : `RepoConfig` (J3c : clé `worktree.include` lue, jamais appliquée jusqu'ici) ; création de worktree.
- Produces :
  - `include.rs` : `pub(crate) fn copy_includes(src_root, dst_root, patterns) -> Result<Vec<PathBuf>, v1::Error>`
    (motifs de `worktree.include`, fichiers non suivis seulement, copie simple sans suivre les liens, chemins hors du
    dépôt refusés) ; appliqué à chaque worktree neuf, dossiers de tâche compris ;
  - `sparse.rs` : `git sparse-checkout init --cone` puis `set <dirs>` à la création ; préréglages par dépôt (36/25,
    737) ; choix dans le dialogue (541 ; l. 136, l. 141) ; git trop ancien → `sparse_unsupported`.
- [ ] **Step 0 :** version minimale de git pour `sparse-checkout --cone` ; point d'appel de la création dans J3c.
- [ ] **Step 1 : tests rouges** : `include_copies_untracked` ; `include_copies_not_links` ;
  `include_outside_repo_refused` ; `sparse_cone_dirs` ; `sparse_preset_in_dialog`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 include_
  sparse_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : worktree.include, préréglages sparse ».

### Task 6 : détecteurs de setup

**Files :** Create `crates/nyris-daemon/src/projects/setup_detect.rs` ; Modify la page du projet ; Test :
`#[cfg(test)]`, fixtures `tests/fixtures/setup/`.

**Interfaces :**
- Consumes : forme `setup-script-imports` d'Orca, déjà suivie pour Conductor en J3c ; confiance de J3c.
- Produces :
  - `pub(crate) fn detect(root: &Path) -> Vec<Detected { source, path, script }>` : Superset, Codex, cmux, Cursor, Capy,
    Copilot, devcontainer (`postCreateCommand`, `onCreateCommand`) ; fichiers relevés au Step 0 ;
  - invite « Importer le script de setup de <source> » : script montré en entier, import (733, geste humain) dans la
    configuration locale du projet ; jamais lancé à l'import ; un script qui n'est pas du texte → `setup_import_unsafe`.
- [ ] **Step 0 :** fichiers lus par chaque détecteur (Orca `setup-script-import-*.ts`, MIT).
- [ ] **Step 1 : tests rouges** : `detect_<source>` (sept) ; `setup_import_not_run` ; `setup_import_needs_gesture`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 detect_ setup_import`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : détecteurs de scripts de setup ».

### Task 7 : sources, visibilité, éditeur des statuts, emoji

**Files :** Create `crates/nyris-daemon/src/projects/statuses.rs`, `crates/nyris-runtime/src/emoji_table.rs`,
`scripts/gen-emoji-table.py` (lit un `data.json` d'emojibase téléchargé à la main ; date et version en tête),
`crates/nyris-app/src/projects/{statuses_editor.rs,emoji_menu.rs}` ; Modify la recherche des worktrees externes
(J3d) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : worktrees externes et visibilité (J3d : `external_visibility`, `shown_external_paths`) ; statuts de J3d ;
  nom de branche depuis le nom d'espace (J3c).
- Produces :
  - sources de worktrees (37/26) : dossiers en plus où chercher des worktrees externes ; défaut global de visibilité
    (38/27) ;
  - `statuses.rs` (734) : ajouter, renommer, couleur, icône, ordre ; ce qui était lu dans `settings.json` est migré
    une fois dans `project_statuses` ; `StatusesChanged` ;
  - `emoji_table.rs` : `pub fn by_shortcode(s: &str) -> Option<&'static str>`, `pub fn words(emoji: &str) ->
    Option<&'static str>` ;
  - menu `:shortcode:` dans les champs de nom ; branche : un emoji devient ses mots (`🐛 fix` → `bug-fix`).
- [ ] **Step 0 :** où J3d range les statuts et la visibilité ; règle de nom de branche de J3c.
- [ ] **Step 1 : tests rouges** : `worktree_sources_scanned` ; `visibility_default_applied` ; `statuses_crud_order` ;
  `statuses_migrated_once` ; `emoji_shortcode` ; `branch_from_emoji_name`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-app --
  --test-threads=3 worktree_sources visibility_default statuses_ emoji_ branch_from_emoji` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : sources de worktrees, éditeur des statuts, emoji ».

### Task 8 : variables et secrets de projet

> **Amendement (pré-vol J14, C4)** : `ProjectEnvSet` (736), pour une valeur de secret, porte une valeur de secret : il
> suit les règles de `VaultSet` — garde du bras `vault::require_local_app(conn)` (connexion locale, genre effectif
> `Desktop` de J8a T4, geste humain local ; sinon `vault_app_only`), message ajouté à `skip_debug` dans
> `crates/nyris-protocol/build.rs` avec un `Debug` écrit à la main qui imprime `<secret>`, tampon `zeroize`. Ni le
> téléphone ni la CLI n'envoient de valeur (la CLI ouvre `VaultPrompt`). Tests : `<requête>_value_app_only`,
> `<requête>_debug_redacted`.

**Files :** Create `crates/nyris-daemon/src/projects/env.rs` ; Modify les réglages du projet dans l'app, le lancement
des scripts de setup (J3c) et des terminaux de l'espace ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `looks_secret`, `validate`, `resolve` (J14l T2) ; coffre (J14i) ; `Filter` (J13a) ; `RepoConfig.secrets`
  (J3c : liste de noms).
- Produces :
  - page du projet : variables `NOM = valeur | vault:projet/<id>/<NOM>` ; un nom listé dans `secrets:` d'`orca.yaml` ou
    de `nyris.yaml` est demandé (« Ce projet attend <NOM> ») ;
  - 736 : une valeur de secret va au coffre (LOCAL_ONLY + geste humain local, règle de J14a) ; valeur littérale d'un
    nom secret → `env_literal_secret` ;
  - pose : toujours dans les scripts de setup ; dans les terminaux de l'espace si `env_in_terminals` (39/28), réglage
    accompagné de l'avertissement de §5.8 ; valeurs ajoutées au `Filter` ;
  - jamais d'écriture dans `orca.yaml` ni `nyris.yaml`.
- [ ] **Step 1 : tests rouges** : `project_env_setup_scripts` ; `project_env_terminals_opt_in` ;
  `project_secrets_never_in_yaml` ; `project_secret_write_local_only` ; `project_secret_masked_in_stream`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 project_env
  project_secret` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « projets : variables et secrets de projet ».

### Task 9 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/` (fichier `projects_multi.rs`), `docs/features.md`, `docs/ux-pass.md`,
`THIRD_PARTY_NOTICES.md` (emojibase) ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `multi_repo_e2e` (dossier scanné → projet multi-dépôts → tâche → commit partout → PR liées
  par un faux `gh` → suppression) ; `capability_gates_projects_multi`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (membres, dossier de tâche, revues croisées, sparse, statuts, emoji, variables) dans
  `docs/ux-pass.md`.
- [ ] **Step 4 :** `docs/features.md` ; commit « projets multi-dépôts : bout en bout, features.md » ; RC par le flux
  de J14a.

## `docs/features.md` : lignes de J14o

| Ligne | Contenu | Tâche | Après J14o |
|---|---|---|---|
| 132 | Groupes, scan | T2 | `[x]` (déjà) ; note « profondeur 4, sous-modules : J14o » |
| 133 | Espaces dossier, dossiers de tâche | T3 | `[x]` |
| 136 | Dialogue de création (… préréglage sparse) | T5 | `[x]` si les autres parts sont cochées |
| 141 | Préréglages sparse | T5 | `[x]` |
| 220 | Piles, revues multi-dépôts… | T4 | **partiel** : revues multi-dépôts ici, piles natives par J14n |
| 240 | Projets multi-dépôts, commits croisés | T3, T4 | `[x]` |

Reports annotés (spec §8.2 J3) : sources de worktrees, visibilité, éditeur des statuts, emoji, détecteurs de setup,
`worktree.include`, variables et secrets → « J14o ».

> **Amendement (pré-vol J14, C17)** : ligne 220 : le second fusionné de J14n et J14o la passe à `[x]` avec les deux
> notes (piles natives : J14n ; revues multi-dépôts : J14o).

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Revues croisées sur le trait `Forge`, si J14o passe avant J14n | J14n (bascule de `cross.rs`) |
| Profils : les dossiers de tâche vivent sous le `NYRIS_HOME` du profil | J14p |

## Self-review

- **Couverture** : §5.22, point par point. Scan (T2), membres et dossiers de tâche (T3), opérations croisées (T4),
  include et sparse (T5), détecteurs (T6), sources, statuts et emoji (T7), variables et secrets (T8).
- **Numéros** : dans le bloc de J14o ; `0025_projects_multi.sql` ; `ProjectSettings` 34–39/23–28.
- **Pas de place-holder** : chaque fichier lu par un détecteur et l'emplacement actuel des statuts sont au Step 0.
- **Cohérence** : `copy_includes`, `detect`, `task_folder_*`, `project_statuses` gardent le même nom partout.
