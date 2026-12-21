# J3a — Socle du démon des projets : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J3 compte quatre plans, dans l'ordre J3a → J3b → (J3c ∥ J3d) (spec §7). **J3a** (ce plan, 11 tâches)
pose le socle du démon : base `0006`, module git, découverte des worktrees, protocole `project.v1`, ajout et création de
dépôts, mutations, dispositions par espace `ws:<id>`, vivacité et non-lu, import d'Orca, runtime et CLI. Il se teste
sans interface, par la CLI. La barre de gauche est J3b ; worktrees et scripts J3c ; organisation J3d.

**Goal :** que le démon connaisse projets, groupes, emplacements et espaces, les relise depuis git, les importe d'Orca
sans toucher à ses fichiers, rattache des terminaux et une disposition à chaque espace, et serve tout cela à la CLI et
demain à l'app, sans casser un client J2.

**Architecture :** git reste la vérité sur l'existence des worktrees (approche A, spec §4) ; la base du démon garde les
métadonnées, jointes par chemin normalisé à chaque relecture. Un service `Projects` (`crates/nyris-daemon/src/projects/`)
tient la base, la révision et les faits git en mémoire ; `server.rs` ne fait que répartir. Les terminaux d'un espace
sont `background` avec `workspace_id` : un client J2 ne les adopte jamais. Le protocole gagne deux capacités,
`project.v1` et `layout.workspace.v1`, filtrées par connexion.

**Tech Stack :** Rust 1.100.1, tokio 1.54 (`process`), prost, rusqlite 0.44 (bundled), `serde_json`, `uuid` v7, `notify`
9.0.0 et `sha2` 0.11 (déjà au `Cargo.lock`, ajoutés au démon). Aucune dépendance nouvelle : `yaml-rust2` 0.13.2 (MIT ou
Apache-2.0, vérifié sur crates.io) n'entre qu'en J3c avec le lecteur `nyris.yaml`.

**Spec :** `docs/superpowers/specs/2026-12-21-j3-projets-sidebar-design.md` (§3, §5.1–5.6, §5.3, §6, §7 « J3a », §9
décisions 1–4, 9, 12, 19, 20). Relevés : `.superpowers/research/nyris-state-and-orca-data.md`,
`.superpowers/research/orca-projects-core.md`, `.superpowers/research/builder-check.md`. Plan modèle :
`2026-12-21-j2c2-plateformes-et-imports.md`.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone à
`/private/tmp/claude-502/s/059139923432/scratchpad/orca` (commit `aa011193`) ; s'il a disparu, `git clone
https://github.com/stablyai/orca.git` puis `git checkout aa011193`. Chaque valeur reprise cite son fichier.

## Carte du parallélisme

| Phase | Voie | Tâches, dans l'ordre | Fichiers touchés (aucun en commun entre voies d'une même phase) |
|---|---|---|---|
| 1 | seule | 1 → 4 | migration, `db.rs`, `db/projects.rs`, `Cargo.toml` du démon, `Cargo.lock` ; puis protos, `nyris-protocol`, `server.rs`, `projects/mod.rs` et fichiers vides des sous-modules, `runtime/{client.rs,layout.rs}` (constantes), `terminals/mod.rs` (une ligne), `tests/projects.rs`, `tests/mux.rs` |
| 2 | **A** (git) | 2 → 3 → 5 | `projects/{git.rs,test_git.rs,discovery.rs,add.rs}` |
| 2 | **B** (import, dispositions) | 9 → 7 → 8 | `projects/{orca_import.rs,activity.rs}`, `tests/fixtures/orca_schema.sql`, `terminals/{mod.rs,session.rs}`, `runtime/layout.rs`, `tests/projects.rs` |
| 3 | seule | 6 → 10 → 11 | `server.rs`, `projects/{mod.rs,mutate.rs}`, `tests/common/mod.rs`, `tests/projects.rs` ; `runtime/client.rs`, `nyris-cli` ; notices, `features.md` |

- Phase 2 : deux implémenteurs en même temps au plus, chacun dans son propre worktree git, fusionnés A puis B à la
  fin de la phase. La spec §7 prévoit trois voies (git, import, dispositions) ; la règle machine (deux agents lourds au
  plus) les ramène à deux, l'import ouvrant la voie B.
- Une voie de phase 2 ne touche jamais `server.rs`, `db.rs`, les protos ni un `Cargo.toml` : la tâche 4 a figé le
  contrat (messages, numéros, modules, signatures du service) ; la tâche 6 câble tout.

## Global Constraints

- **Jamais de code des crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni de Kitty ni de Ghostty, ni
  ouverts ni lus** ; le dire à chaque sous-agent. Code et valeurs d'Orca permis (MIT), crédités dans
  `THIRD_PARTY_NOTICES.md` (tâche 11).
- **Jamais une écriture, un verrou ni un fichier créé dans le dossier d'Orca** : SQLite n'ouvre jamais ses fichiers,
  même en `mode=ro` ; seule la copie instantanée est ouverte (spec §3, décision 19).
- **Tests synthétiques seulement** : aucun test ne lit les vraies données d'Orca ni un vrai chemin du propriétaire ;
  tout test d'import passe un dossier temporaire (`ImportOrca.user_data`, `--from`). Aucun nom de dépôt, hôte ou
  chemin du propriétaire dans le code, les tests ou les commits (dépôt public).
- **Protocole additif** : `Request` 21–32, `Response` 13–15, `Event` 9, `TerminalCreate.workspace_id` 7,
  `TerminalInfo.workspace_id` 9 (tâche 4) ; aucun champ existant renuméroté ni retiré. Capacités `project.v1`
  (`nyris_protocol::CAP_PROJECT`) et `layout.workspace.v1` (`CAP_LAYOUT_WORKSPACE`), annoncées par le démon dans
  `HelloAck` et par le client dans `Hello`. Une méthode que le démon n'annonce pas échoue côté client en
  `unknown_method` sans rien envoyer.
- **Migration `0006_projects.sql`** : seulement `CREATE TABLE`, `CREATE INDEX` et `ALTER TABLE … ADD COLUMN`, sûre sur
  une base `0005` avec terminaux et dispositions ; jamais modifiée une fois publiée. Un démon J2 relancé sur une base
  `0006` marche encore (il ignore la version 6 et les nouvelles colonnes).
- **Jamais `INSERT OR REPLACE`** sur `project_groups`, `projects`, `checkouts`, `workspaces` : les clés étrangères sont
  actives et un `REPLACE` supprimerait les enfants en cascade ; toujours `INSERT … ON CONFLICT(id) DO UPDATE`.
- **Git par sa CLI** (`tokio::process`), jamais libgit2 ni `gix` ; tout appel passe par `projects/git.rs`. Git ≥ 2.36
  (`worktree list -z`). Le verrou de la base (`std::sync::Mutex`) n'est jamais tenu pendant un `await` ni un appel git.
- Codes d'erreur stables (message anglais, l'app traduit) : `not_found`, `not_a_git_repository`, `dubious_ownership`,
  `git_missing`, `git_timeout`, `git_failed`, `invalid_name`, `invalid_argument`, `target_not_empty`,
  `git_identity_missing`, `unknown_project`, `unknown_group`, `unknown_workspace`, `invalid_parent`, `group_too_deep`,
  `not_gone`, `orca_not_found`, `orca_busy`, `orca_unreadable`, `db`.
- Identifiants UUIDv7 (`uuid::Uuid::now_v7`) pour groupes, projets, emplacements, espaces et `instance_id` ; dates en
  ms depuis l'époque Unix (`db::now_ms`). `host_id` des emplacements : `local` en J3 (spec §5.1).
- Tests git : dépôts temporaires créés par l'aide de test avec `GIT_CONFIG_NOSYSTEM=1` et `GIT_CONFIG_GLOBAL` vers un
  fichier temporaire (identité, `commit.gpgsign=false`), commits `--no-verify` : ni crochets ni signature du
  propriétaire. Chemins attendus comparés par `path_key` (macOS : `/var` → `/private/var`).
- Tests avec démon : binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`),
  `NYRIS_REQUIRE_DAEMON_TESTS=1` ; attente de signaux réels (événement, état), jamais de `sleep` fixe ; tout processus
  lancé par un test est tué à la fin.
- Machine : `uptime` avant un build complet, `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3`, aucun processus
  laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS, Linux,
  Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Relecture git en échec** (dépôt absent du disque, git introuvable, « dubious ownership ») : aucun espace marqué
   `gone_at`, aucun terminal touché, l'emplacement apparaît `missing` → `failed_listing_marks_nothing_gone` (Task 3).
2. **Mise à jour d'une ligne qui a des enfants** : un projet réécrit garde emplacement, espaces et dispositions →
   `upsert_keeps_children` (Task 1).
3. **Relance de l'import après des modifications dans Nyris** : aucun champ connu de Nyris ne change ; un worktree
   découvert vierge reçoit les métadonnées d'Orca → `reimport_never_overwrites_known_fields`,
   `reimport_adopts_blank_discovered_worktree` (Task 9).
4. **Même dossier écrit autrement** (slash final, `.`, lien symbolique, casse sous macOS et Windows, préfixe `\\?\`
   de Windows) : une seule clé de chemin → `path_key_normalizes_spelling` (Task 4), `add_dedups_four_ways` (Task 5).
5. **Base J2 mise à jour avec des terminaux vivants** : `main` les garde tous, aucune autre disposition ne les adopte →
   `migration_0006_on_0005_database_keeps_rows` (Task 1), `main_adopts_terminals_without_workspace` (Task 7).

---

### Task 1 : migration `0006` et méthodes `Db`

**Files :** Create `crates/nyris-daemon/migrations/0006_projects.sql`, `crates/nyris-daemon/src/db/projects.rs` (sous-module
de `db.rs`) ; Modify `crates/nyris-daemon/src/db.rs`, `crates/nyris-daemon/Cargo.toml` (`notify = "9"`,
`sha2.workspace = true`), `Cargo.lock` ; Test `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `db::open`, `MIGRATIONS` (`db.rs:9-15`), `Db { conn, host_id }`, `layout_get` / `layout_set`.
- Produces :
  - Migration (colonnes de la spec §5.2, plus ordres et provenance) :

```sql
CREATE TABLE project_groups (
  id TEXT PRIMARY KEY, name TEXT NOT NULL,
  parent_group_id TEXT REFERENCES project_groups(id) ON DELETE SET NULL,
  path TEXT,                              -- groupe adossé à un dossier
  created_from TEXT NOT NULL,             -- manual | folder-scan | orca
  rank REAL,                              -- NULL : devant les autres (Orca rootProjectOrder absent)
  tab_order INTEGER NOT NULL DEFAULT 0,   -- départage (Orca tabOrder)
  collapsed INTEGER NOT NULL DEFAULT 0, color TEXT, hook_settings_json TEXT,
  orca_id TEXT UNIQUE, imported_at INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL,   -- git | folder
  badge_color TEXT NOT NULL, icon_json TEXT,
  group_id TEXT REFERENCES project_groups(id) ON DELETE SET NULL,
  group_rank REAL,                        -- rang dans le groupe, ou à la racine sans groupe
  hidden_at INTEGER, external_visibility TEXT NOT NULL DEFAULT 'hide', agent_trust TEXT,
  orca_id TEXT UNIQUE,                    -- Repo.id d'Orca
  orca_project_id TEXT,                   -- Project.id d'Orca (github:…, git:…, repo:…)
  imported_at INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE checkouts (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  host_id TEXT NOT NULL, path TEXT NOT NULL,
  setup_state TEXT NOT NULL DEFAULT 'ready', setup_method TEXT NOT NULL,
  base_ref TEXT, worktree_root TEXT, git_username TEXT,
  hook_settings_json TEXT NOT NULL DEFAULT '{}', shown_external_paths_json TEXT NOT NULL DEFAULT '[]',
  UNIQUE (project_id, host_id), UNIQUE (host_id, path));
CREATE TABLE workspaces (
  id TEXT PRIMARY KEY,
  checkout_id TEXT REFERENCES checkouts(id) ON DELETE CASCADE,
  group_id TEXT REFERENCES project_groups(id) ON DELETE CASCADE,
  path TEXT NOT NULL, kind TEXT NOT NULL,  -- main | worktree | folder
  instance_id TEXT NOT NULL, origin TEXT NOT NULL,   -- nyris | orca | external
  display_name TEXT, display_name_pinned INTEGER NOT NULL DEFAULT 0, comment TEXT NOT NULL DEFAULT '',
  pinned INTEGER NOT NULL DEFAULT 0, unread INTEGER NOT NULL DEFAULT 0, status TEXT,
  manual_order REAL, sort_order INTEGER NOT NULL DEFAULT 0,   -- Orca manualOrder, sortOrder
  last_activity_at INTEGER NOT NULL, created_at INTEGER NOT NULL, base_ref TEXT,
  preserve_branch INTEGER NOT NULL DEFAULT 0,
  parent_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL, parent_instance_id TEXT,
  links_json TEXT NOT NULL DEFAULT '[]', gone_at INTEGER, extra_json TEXT NOT NULL DEFAULT '{}',
  orca_id TEXT UNIQUE, imported_at INTEGER,
  CHECK ((checkout_id IS NULL) <> (group_id IS NULL)));
CREATE UNIQUE INDEX workspaces_live_path ON workspaces (checkout_id, path)
  WHERE kind <> 'folder' AND gone_at IS NULL;
ALTER TABLE terminals ADD COLUMN workspace_id TEXT;
```

  - Aucune contrainte `CHECK` sur les valeurs d'énumération (J11 en ajoutera sans migration) ; `db::open` pose
    `PRAGMA foreign_keys = ON` après `Connection::open`, hors transaction.
  - `db/projects.rs` : `GroupRow`, `ProjectRow`, `CheckoutRow`, `WorkspaceRow`, chacun `#[derive(Debug, Clone,
    PartialEq, Default)]`, un champ `pub` par colonne (texte nullable → `Option<String>`, booléens → `bool`, `REAL` →
    `Option<f64>`, JSON → `String`).
  - `impl Db` : `groups`, `projects`, `checkouts`, `workspaces(&self) -> rusqlite::Result<Vec<…Row>>` (toutes les
    lignes, `gone_at` compris) ; `workspace(&self, id: &str) -> rusqlite::Result<Option<WorkspaceRow>>` ;
    `group_upsert`, `project_upsert`, `checkout_upsert`, `workspace_upsert(&self, row: &…Row) -> rusqlite::Result<()>`
    (`ON CONFLICT(id) DO UPDATE`) ; `group_delete`, `project_delete`, `workspace_delete(&self, id: &str) ->
    rusqlite::Result<()>` ; `layout_delete(&self, name: &str) -> rusqlite::Result<()>` ; `meta_get(&self, key: &str) ->
    rusqlite::Result<Option<String>>`, `meta_set(&self, key: &str, value: Option<&str>) -> rusqlite::Result<()>` (`None`
    supprime) ; `in_transaction<T>(&self, f: impl FnOnce(&Db) -> rusqlite::Result<T>) -> rusqlite::Result<T>`
    (`unchecked_transaction`, validée si `Ok`).
  - Terminaux : `TerminalRow.workspace_id: Option<String>` lu par `terminals()` ; `terminal_insert_in(&self, id, cwd,
    background, workspace_id: Option<&str>)`, `terminal_insert` la délègue avec `None` (appels existants inchangés).
  - `pub(crate) fn now_ms() -> i64` (l'actuelle, rendue visible au crate).

- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migrations_create_tables_and_are_idempotent` mis à jour (versions
  `[1, 2, 3, 4, 5, 6]`, tables `project_groups`, `projects`, `checkouts`, `workspaces` en plus) ;
  `migration_0006_on_0005_database_keeps_rows` (base construite à la main : SQL `0001`…`0005` par `include_str!`,
  `schema_migrations` 1–5, terminal `a` cwd `/tmp`, disposition `main` = `m` version 1 ; `db::open` → `terminals()`
  rend `a` avec `workspace_id == None`, `layout_get("main") == ("m", 1)`, version 6 appliquée) ;
  `project_rows_roundtrip` (groupe imbriqué dans un groupe, projet dans le groupe, emplacement, espaces `main` et
  `worktree` : relus égaux après réouverture) ; `upsert_keeps_children` (projet réécrit par `project_upsert` avec un
  autre nom → son emplacement et ses deux espaces existent encore) ; `deletes_cascade_and_ungroup` (groupe supprimé →
  `projects[0].group_id == None` ; projet supprimé → aucun emplacement ni espace) ; `orca_id_unique_when_present` (deux
  projets `orca_id: None` acceptés ; deux `Some("r1")` → erreur de contrainte) ; `live_path_unique_but_gone_reusable`
  (deux espaces `worktree` vivants au même chemin → erreur ; le premier `gone_at` posé → le second passe ; deux espaces
  `folder` au même chemin passent) ; `meta_and_layout_delete` (`meta_set("active_workspace", Some("w"))` relu, `None`
  efface ; `layout_delete("ws:x")` puis `layout_get` → `("", 0)`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → échecs attendus
  (version 6, types absents).
- [ ] **Step 3 :** migration, `PRAGMA foreign_keys`, `db/projects.rs`, `terminal_insert_in`, dépendances du démon.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : base des projets (migration 0006) ».

### Task 4 : protocole `project.v1`, capacités par connexion, service `Projects`, `ProjectList`

**Files :** Create `proto/nyris/v1/project.proto`, `crates/nyris-daemon/src/projects/mod.rs`, fichiers vides (une ligne
`//!`) `crates/nyris-daemon/src/projects/{git,test_git,discovery,add,mutate,activity,orca_import}.rs`,
`crates/nyris-daemon/tests/projects.rs` ; Modify `proto/nyris/v1/{daemon.proto,terminal.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-daemon/src/{lib.rs,server.rs}`,
`crates/nyris-daemon/src/terminals/mod.rs` (`event_sender`), `crates/nyris-runtime/src/{client.rs,layout.rs}`,
`crates/nyris-daemon/tests/mux.rs`.

**Interfaces :**
- Consumes : rangées et méthodes `Db` (Task 1), `Terminals::publish` / `events` (`terminals/mod.rs:367-374`),
  `handshake` / `serve` / `push_events` (`server.rs:226-430`), `layout_name` (`server.rs:519-530`),
  `Connection::named_layouts` (`client.rs:376-387`).
- Produces :
  - `project.proto` (importé par `daemon.proto`, ajouté à `build.rs`) :

```proto
message ProjectList {}
message ProjectSnapshot { uint64 revision = 1; repeated ProjectGroup groups = 2; repeated Project projects = 3;
  repeated Workspace workspaces = 4; string active_workspace_id = 5; }   // opérations en cours : J3c, à partir de 6
message ProjectGroup { string id = 1; string name = 2; string parent_group_id = 3; string path = 4;
  string created_from = 5; optional double rank = 6; int64 tab_order = 7; bool collapsed = 8; string color = 9; }
message Project { string id = 1; string name = 2; string kind = 3; string badge_color = 4; string icon_json = 5;
  string group_id = 6; optional double group_rank = 7; optional int64 hidden_at = 8; string external_visibility = 9;
  string agent_trust = 10; string orca_id = 11; repeated Checkout checkouts = 12; }
message Checkout { string id = 1; string host_id = 2; string path = 3; string setup_state = 4; string setup_method = 5;
  string base_ref = 6; string worktree_root = 7; string git_username = 8; repeated string shown_external_paths = 9;
  bool missing = 10; }                                                   // missing : chemin absent du disque
enum WorkspaceVisibility { WORKSPACE_VISIBILITY_UNSPECIFIED = 0; WORKSPACE_VISIBILITY_VISIBLE = 1;
  WORKSPACE_VISIBILITY_HIDDEN_EXTERNAL = 2; WORKSPACE_VISIBILITY_HIDDEN_SCRATCH = 3; }
message Workspace { string id = 1; string project_id = 2; string checkout_id = 3; string group_id = 4; string path = 5;
  string kind = 6; string instance_id = 7; string origin = 8; string display_name = 9; bool display_name_pinned = 10;
  string comment = 11; bool pinned = 12; bool unread = 13; string status = 14; optional double manual_order = 15;
  int64 sort_order = 16; int64 last_activity_at = 17; int64 created_at = 18; string base_ref = 19;
  bool preserve_branch = 20; string parent_id = 21; string parent_instance_id = 22; repeated string links = 23;
  optional int64 gone_at = 24; string branch = 25; string head = 26; bool detached = 27; bool locked = 28;
  bool prunable = 29; WorkspaceVisibility visibility = 30; uint32 live_terminals = 31; }
message StringList { repeated string items = 1; }
message ProjectAdd { string path = 1; bool as_folder = 2; }
message ProjectCreate { string parent = 1; string name = 2; string kind = 3; }        // kind "" = git
message ProjectRemove { string project_id = 1; }
message ProjectUpdate { string project_id = 1; optional string name = 2; optional string badge_color = 3;
  optional string icon_json = 4; optional string group_id = 5; optional double group_rank = 6; optional bool hidden = 7;
  optional string external_visibility = 8; StringList shown_external_paths = 9; }   // group_id "" = racine
message GroupUpdate { string group_id = 1; optional string name = 2; optional string parent_group_id = 3;
  optional double rank = 4; optional bool collapsed = 5; optional string color = 6; } // group_id "" = création
message GroupRemove { string group_id = 1; }
message WorkspaceUpdate { string workspace_id = 1; optional string display_name = 2; optional bool display_name_pinned = 3;
  optional bool pinned = 4; optional bool unread = 5; optional string comment = 6; optional string status = 7;
  optional double manual_order = 8; optional string parent_id = 9; StringList links = 10; }  // "" = effacer
message WorkspaceForget { string workspace_id = 1; }
message WorkspaceActivate { string workspace_id = 1; }                                  // "" = hors projet (main)
message ProjectRefresh { string project_id = 1; }                                       // "" = tous
message ImportOrca { bool dry_run = 1; repeated string orca_ids = 2; string user_data = 3; }
enum OrcaImportBucket { ORCA_IMPORT_BUCKET_UNSPECIFIED = 0; ORCA_IMPORT_BUCKET_NEW = 1; ORCA_IMPORT_BUCKET_KNOWN = 2;
  ORCA_IMPORT_BUCKET_MISSING = 3; ORCA_IMPORT_BUCKET_ERROR = 4; }
message OrcaImportItem { string orca_id = 1; string kind = 2; string name = 3; string path = 4;
  OrcaImportBucket bucket = 5; string error = 6; }                      // kind : group | project | workspace
message OrcaImportReport { bool dry_run = 1; string profile_id = 2; repeated OrcaImportItem items = 3;
  repeated string warnings = 4; }
message Created { string id = 1; bool already_known = 2; }
message ProjectsChanged { uint64 revision = 1; }
```

  - `daemon.proto` : `Request` 21 `project_list`, 22 `project_add`, 23 `project_create`, 24 `project_remove`,
    25 `project_update`, 26 `group_update`, 27 `group_remove`, 28 `workspace_update`, 29 `workspace_forget`,
    30 `workspace_activate`, 31 `project_refresh`, 32 `import_orca` ; `Response` 13 `ProjectSnapshot project_snapshot`,
    14 `Created created`, 15 `OrcaImportReport orca_import_report` ; `Event` 9 `ProjectsChanged projects_changed` ;
    commentaire de `HelloAck.capabilities` complété des deux capacités. `terminal.proto` : `TerminalCreate { …; string
    workspace_id = 7; }` (vide : hors espace), `TerminalInfo { …; string workspace_id = 9; }`. `ScanFolder` (J3d) et
    les `Operation*` (J3c) ne sont pas numérotés ici.
  - `nyris_protocol::CAP_PROJECT = "project.v1"`, `CAP_LAYOUT_WORKSPACE = "layout.workspace.v1"` (doc : annoncées par
    le démon et par le client) ; ajoutées à `CAPABILITIES` et au `Hello` du runtime (`client.rs:606`).
  - `server.rs` : `struct ClientCaps { layout_named: bool, layout_workspace: bool, project: bool }` tiré de
    `Hello.capabilities`, remplace `named: bool` dans `handshake`, `serve`, `push_events` ; `fn forwards(&self, event:
    &v1::Event) -> bool` : `ProjectsChanged` seulement avec `project` ; `LayoutChanged` de nom `ws:*` ou `ui.sidebar`
    seulement avec `layout_workspace` ; autre nom que `main` seulement avec `layout_named`. Sur `Lagged`, en plus des
    sorties renvoyées, `push_events` envoie `ProjectsChanged { revision: courante }` aux clients `project` (il reçoit
    `Arc<Projects>`) : une rafale d'événements de terminaux ne laisse jamais la barre périmée.
  - `layout_name(name: String, db: &Db) -> Result<String, v1::Error>` : `""` → `main` ; `main`, `floating`,
    `ui.sidebar` acceptés ; `ws:<id>` accepté si `db.workspace(id)` existe (`gone_at` compris), sinon
    `unknown_workspace` ; tout autre nom → `invalid_name`.
  - Runtime `layout.rs` : `SIDEBAR = "ui.sidebar"`, `pub fn workspace_layout(id: &str) -> String` (`ws:<id>`), `pub fn
    layout_workspace_id(name: &str) -> Option<&str>`. `named_layouts` : un nom `ws:*` ou `ui.sidebar` exige
    `CAP_LAYOUT_WORKSPACE`, sinon `unknown_method` sans envoi.
  - `Terminals::event_sender(&self) -> broadcast::Sender<v1::Event>`.
  - `projects/mod.rs` (sous-modules déclarés : `git`, `discovery`, `add`, `mutate`, `activity`, `orca_import`,
    `#[cfg(test)] test_git`) :
    - `pub(crate) struct Projects { db: Arc<Mutex<Db>>, events: broadcast::Sender<v1::Event>, revision: AtomicU64,
      git: Mutex<HashMap<String, GitFacts>>, active: Mutex<HashMap<u64, String>> }` (champs visibles des sous-modules) ;
      `GitFacts { branch: String /* court, "" si détachée */, head: String, detached: bool, locked: bool, prunable: bool }`.
    - `Projects::new(db, events) -> Arc<Projects>` (testable sans pty-host : `broadcast::channel(16).0`) ; `db(&self)
      -> MutexGuard<'_, Db>` (poison toléré comme `lock_db`) ; `changed(&self)` (révision +1, publie
      `ProjectsChanged { revision }`) ; `events(&self) -> broadcast::Receiver<v1::Event>` ; `disconnected(&self, conn:
      u64)` (retire l'espace actif de la connexion) ; `snapshot(&self, live: &HashMap<String, u32>) ->
      rusqlite::Result<v1::ProjectSnapshot>` (lignes → messages, `missing` = `!Path::is_dir`, faits git de `git`,
      `visibility` par `classify`, `live_terminals` de `live`, `active_workspace_id` = `meta_get("active_workspace")`).
    - `pub(crate) fn path_key(path: &Path) -> String` : `canonicalize`, sinon le chemin absolu tel quel, puis
      `fold(&s, cfg!(any(target_os = "macos", windows)), cfg!(windows))` ; `fn fold(s: &str, fold_case: bool,
      windows: bool) -> String` (pur) : préfixe `\\?\` (et `\\?\UNC\` → `\\`) retiré si `windows`, `\` → `/` si
      `windows`, minuscules si `fold_case`, slash final retiré sauf à la racine.
    - `pub(crate) fn classify(ws: &WorkspaceRow, project: &ProjectRow, checkout: &CheckoutRow) ->
      v1::WorkspaceVisibility` (un espace de groupe, sans emplacement, est toujours visible), dans l'ordre (spec §5.3, Orca `worktree/visibility/ownership.ts`,
      `agent-scratch-worktrees.ts:9-12`) : `origin` `nyris` ou `orca` → visible ; `kind` `main` ou `folder` → visible ;
      chemin sous `<checkout>/.claude/worktrees/` ou `<checkout>/.gsd-workspaces/` (directement sous la racine) →
      `HIDDEN_SCRATCH` ; sinon externe : visible si `external_visibility == "show"` ou chemin dans
      `shown_external_paths_json` (comparé par `path_key`), sinon `HIDDEN_EXTERNAL`.
    - `pub(crate) fn err(code: &str, message: impl Into<String>) -> v1::Error`.
  - `State.projects: Arc<Projects>` créé dans `run_with` avec `terminals.event_sender()` ; `serve` appelle
    `projects.disconnected(conn_id)` à la fin ; `handle` : `ProjectList` → `snapshot(&HashMap::new())` (la tâche 6
    passe la vraie vivacité) ; les autres méthodes J3a → `unknown_method` jusqu'à la tâche 6. `LayoutGet` / `LayoutSet`
    passent par le nouveau `layout_name`.

- [ ] **Step 1 : tests rouges** : `projects/mod.rs` `path_key_normalizes_spelling` (`fold(r"\\?\C:\Users\X\", true,
  true) == "c:/users/x"`, `fold("/a/B/", false, false) == "/a/B"`, `fold("/", false, false) == "/"` ; dossier réel
  `d` : `path_key(d/.)` et `path_key(d/)` = `path_key(d)` ; `#[cfg(unix)]` lien symbolique vers `d` → même clé ;
  `#[cfg(target_os = "macos")]` casse changée → même clé) ; `classify_follows_spec_order` (les sept cas ci-dessus, dont
  un `.claude/worktrees` d'origine `external` → `HIDDEN_SCRATCH` et un `sub/.claude/worktrees/x` → externe) ;
  `snapshot_maps_rows` (lignes semées → groupes, projet avec `checkouts[0].missing == true` pour un chemin absent,
  espace avec `live_terminals == 2` pour `live = {id: 2}`, `active_workspace_id == "w"`) ;
  `changed_bumps_revision_and_publishes` (deux `changed` → `ProjectsChanged` 1 puis 2) ; `server.rs`
  `caps_filter_events` (sans `project` : `ProjectsChanged` refusé ; sans `layout_workspace` : `LayoutChanged` `ws:x` et
  `ui.sidebar` refusés ; sans `layout_named` : `floating` refusé ; `main` toujours passé) ; `lagged_client_gets_projects_changed`
  (`push_events` sur un canal de capacité 1 débordé → le client `project` reçoit `ProjectsChanged` à la révision
  courante, un client sans la capacité non) ; `tests/projects.rs` (démon
  réel, `Home` comme `tests/terminals.rs`, aide `seed(&paths, |db| …)` qui écrit par `nyris_daemon::db::open` avant le
  lancement) : `hello_ack_announces_project_caps`, `project_list_on_fresh_daemon` (aucun groupe ni projet,
  `active_workspace_id == ""`), `workspace_layout_needs_existing_workspace` (`ws:nope` → `unknown_workspace` ; espace
  semé → `layout_set_in("ws:<id>")` version 1 ; `ui.sidebar` accepté ; `Ui.sidebar` → `invalid_name`),
  `old_client_never_sees_workspace_layouts` (`Hello` brut avec seulement `layout.named.v1`, comme
  `old_client_never_sees_floating_changes` : `ui.sidebar` puis `main` écrits → le premier `LayoutChanged` reçu est
  `main`) ; `tests/mux.rs` `workspace_layout_without_capability_fails_unsent` (faux démon sans la capacité :
  `layout_set_in("ws:x")` et `layout_get_in("ui.sidebar")` → `unknown_method`, rien reçu).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `nice -n 10 cargo test -j 3
  -p nyris-daemon -p nyris-runtime -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** protos, constantes, `ClientCaps`, `layout_name`, `projects/mod.rs`, câblage de `ProjectList`.
- [ ] **Step 4 :** mêmes commandes → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « protocole : projets et dispositions par espace (project.v1, layout.workspace.v1) ».

### Task 2 : module git (voie A)

**Files :** Modify `crates/nyris-daemon/src/projects/{git.rs,test_git.rs}`.

**Interfaces :**
- Consumes : `path_key`, `err` (Task 4).
- Produces :
  - `pub(crate) enum Mode { Read, Write }` ; `pub(crate) async fn git(cwd: &Path, args: &[&str], operands: &[&OsStr],
    mode: Mode) -> Result<String, v1::Error>` (stdout) : `tokio::process::Command::new("git")`, `current_dir(cwd)`,
    `GIT_TERMINAL_PROMPT=0` toujours, `GIT_OPTIONAL_LOCKS=0` en `Read`, `stdin` nul, `kill_on_drop(true)` (annuler =
    lâcher le futur), `--` puis `operands` s'il y en a (chemin ou URL venus de l'utilisateur) ; délai **15 s**
    (`GIT_TIMEOUT`) ; `Write` prend d'abord `write_lock(cwd)`. Le mode sans délai du clonage vient en J3c.
  - `async fn run(cmd: Command, limit: Duration) -> Result<Output, v1::Error>` (interne, testé) ; `fn
    failure_code(stderr: &str) -> &'static str` (pur) : contient `dubious ownership` → `dubious_ownership`, `not a git
    repository` → `not_a_git_repository`, sinon `git_failed` ; message = stderr tel quel. `cwd` qui n'est pas un
    dossier → `not_found` **avant** le lancement (un `current_dir` absent ferait aussi `NotFound` au lancement, pris à
    tort pour git absent) ; lancement `NotFound` → `git_missing` ; délai dépassé → `git_timeout`.
  - `pub(crate) async fn write_lock(checkout: &Path) -> tokio::sync::OwnedMutexGuard<()>` : un verrou par `path_key`.
  - `pub(crate) struct WorktreeEntry { pub path: PathBuf, pub head: String, pub branch: Option<String> /* refs/heads/… */,
    pub bare: bool, pub detached: bool, pub locked: bool, pub prunable: bool }` ; `pub(crate) fn
    parse_worktree_list(z: &[u8]) -> Vec<WorktreeEntry>` : attributs séparés par NUL, fiches par NUL vide ;
    `worktree <p>`, `HEAD <sha>`, `branch <ref>`, `bare`, `detached`, `locked[ <raison>]`, `prunable[ <raison>]` ;
    attribut inconnu ignoré ; la première fiche est le checkout principal.
  - `pub(crate) async fn worktrees(checkout: &Path) -> Result<Vec<WorktreeEntry>, v1::Error>` (`worktree list
    --porcelain -z`) ; `toplevel(path) -> Result<PathBuf, v1::Error>` (`rev-parse --show-toplevel`) ;
    `common_dir(path) -> Result<PathBuf, v1::Error>` (`rev-parse --path-format=absolute --git-common-dir`).
  - `#[cfg(test)]` : `thread_local!` d'environnement ajouté par `git()` ; `test_git.rs` : `pub(crate) fn
    isolated_env(dir: &Path) -> Vec<(String, String)>` (`GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=<dir>/gitconfig`
    avec `user.name`, `user.email = nyris@example.invalid`, `commit.gpgsign = false`), `pub(crate) fn set_env(vars)`
    (remplit le `thread_local`, tests `#[tokio::test]` sur un seul fil), `pub(crate) fn repo(dir: &Path) -> PathBuf`
    (`git init -q -b main` + commit vide `--no-verify`), `pub(crate) fn sh_git(dir: &Path, args: &[&str])` (échec =
    panique). Les deux aides lancent git avec `isolated_env`.

- [ ] **Step 1 : tests rouges** (`git.rs`) : goldens `porcelain_main_and_linked`, `porcelain_detached_locked_prunable`
  (`locked raison` et `prunable gitdir file points to non-existent location` lus), `porcelain_bare`,
  `porcelain_ignores_unknown_attributes`, `porcelain_path_with_newline` (octets littéraux, chemins `/r/…`
  synthétiques) ; `failure_code_maps_git_messages` ; `#[cfg(unix)] slow_command_times_out_and_is_killed` (`run` de
  `sleep 30` avec 50 ms → `git_timeout`, processus disparu) ; `command_env_and_separator` (`Read` : les deux variables,
  derniers arguments `--`, `<opérande>`) ; `write_lock_serializes_same_checkout` (second verrou du même chemin écrit
  autrement : `try_lock` échoue tant que le premier vit ; autre chemin : libre) ; `worktrees_lists_real_repo` (dépôt +
  `worktree add ../wt -b feat` → deux fiches, la première au chemin du dépôt, la seconde `branch ==
  Some("refs/heads/feat")`) ; `toplevel_from_subdir_and_not_a_repo` (sous-dossier → racine ; dossier simple →
  `not_a_git_repository`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon projects::git -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter `git.rs` et `test_git.rs`.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : module git (environnement, délais, lecteur porcelain) ».

### Task 3 : découverte des worktrees (voie A)

**Files :** Modify `crates/nyris-daemon/src/projects/discovery.rs`.

**Interfaces :**
- Consumes : `git::{worktrees, common_dir, WorktreeEntry}`, `Projects` (`db`, `git`, `changed`, `events`), `path_key`,
  méthodes `Db` (Task 1), `test_git` (Task 2).
- Produces :
  - `pub(crate) async fn refresh_checkout(projects: &Projects, checkout_id: &str) -> Result<bool, v1::Error>` :
    projet `folder` → rien ; sinon `worktrees(path)`. **En cas d'erreur, rien n'est écrit** et l'erreur est rendue.
    Sinon, pour chaque fiche, jointure par `path_key` avec les espaces vivants (`gone_at` nul) de l'emplacement : trouvé
    → faits git en mémoire ; absent → nouvel espace (`kind` `main` pour la première fiche, `worktree` sinon,
    `origin = external`, nouvel `id` et `instance_id`, `last_activity_at = created_at = now`). Espace vivant que git ne
    liste plus → `gone_at = now` (un `prunable` reste listé). Un chemin réutilisé reçoit donc toujours une ligne neuve.
    Rend `true` et appelle `changed()` seulement si une ligne ou un fait a changé.
  - `pub(crate) async fn refresh_all(projects: &Projects) -> Vec<(String, v1::Error)>` (erreurs par emplacement,
    journalisées).
  - `pub(crate) struct Debounce` : `push(&mut self, key: String, now: Instant)`, `due(&mut self, now: Instant) ->
    Vec<String>` (clé due **300 ms** après son dernier événement, `DEBOUNCE`), `next_deadline(&self) -> Option<Instant>`.
  - `pub(crate) fn spawn_watch(projects: Arc<Projects>) -> JoinHandle<()>` : `refresh_all` d'abord ; un
    `notify::RecommendedWatcher` sur `<common-dir>` (non récursif) et `<common-dir>/worktrees` (récursif, armé dès
    qu'il existe) de chaque emplacement git ; événements retenus : nom de fichier `HEAD`, ou entrée directe de
    `worktrees/` créée ou retirée ; `Debounce` puis `refresh_checkout`. L'ensemble surveillé est recalculé à chaque
    `ProjectsChanged`. Lancée par la tâche 6.

- [ ] **Step 1 : tests rouges** (`discovery.rs`, dépôts réels) : `refresh_inserts_main_and_external_rows` (emplacement
  semé sans espace, dépôt + worktree lié → deux espaces, `main` et `worktree`, `origin == "external"`, quatre
  identifiants distincts, faits `branch == "main"` et `"feat"`) ; `refresh_joins_by_normalized_path` (espace semé avec
  le chemin écrit `…/wt/` → aucun doublon) ; `removed_worktree_gets_gone_at` (`git worktree remove` → `gone_at`
  posé, rien d'autre ne change) ; `reused_path_gets_new_identity` (retiré puis recréé au même chemin → nouvel `id` et
  `instance_id`, l'ancienne ligne reste `gone_at`) ; `failed_listing_marks_nothing_gone` (dossier du dépôt renommé →
  erreur `not_found`, jamais `git_missing` ; aucun `gone_at`, aucun `ProjectsChanged`) ; `refresh_publishes_only_on_change` (seconde relecture sans
  changement → `false`, aucun événement) ; `debounce_waits_300ms_after_last_event` (événements à t0 et t0+200 ms → rien
  dû à t0+450 ms, dû à t0+500 ms) ; `watcher_sees_worktree_add_and_head_change` (`spawn_watch`, puis `git worktree add`
  en dehors → `ProjectsChanged` et nouvelle ligne dans les 15 s ; `git switch -c autre` dans le worktree → fait
  `branch == "autre"`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon projects::discovery -- --test-threads=3` → échecs.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : découverte des worktrees et veille git ».

### Task 5 : ajouter, créer, retirer un projet (voie A)

**Files :** Modify `crates/nyris-daemon/src/projects/add.rs`.

**Interfaces :**
- Consumes : `git::{git, toplevel, worktrees}`, `discovery::refresh_checkout`, `Projects`, `path_key`, `test_git`.
- Produces :
  - `pub(crate) async fn add(projects: &Projects, path: &Path, as_folder: bool) -> Result<v1::Created, v1::Error>`
    (Orca `src/main/ipc/repos/local-repo-registration.ts:19-112`) : chemin absolu existant, sinon `not_found` ; git :
    `toplevel(path)` (sous-dossier → racine ; non dépôt → `not_a_git_repository`, l'app propose « Ajouter comme
    dossier ») ; doublons, dans l'ordre, rendus `already_known = true` : `path_key` du chemin donné, puis de la racine,
    égal à celui d'un emplacement (couvre même chemin, même racine, même `realpath`) ; puis premier worktree de
    `worktrees(racine)` (checkout principal) déjà déclaré (on rend ce projet). Un dossier déjà déclaré comme dépôt est
    rendu tel quel. Nouveau projet : `name` = nom du dossier, `badge_color` automatique, `external_visibility = "hide"`
    (spec §5.11) ; emplacement `host_id = "local"`, `setup_method = "imported-existing-folder"` ; espace de la racine
    (`main` pour git, `folder` pour un dossier, `origin = nyris`) ; puis `refresh_checkout`, `changed()`.
  - Couleur automatique : `AUTO_COLORS = ["#8b5cf6", "#ec4899", "#ef4444", "#f97316", "#eab308", "#22c55e",
    "#14b8a6"]` (Orca `src/shared/repository/appearance/repo-badge-color.ts:1-21`, jamais le neutre `#737373`) : la
    première absente des projets existants, sinon `AUTO_COLORS[nombre de projets % 7]` ; posée à l'ajout, jamais
    recalculée.
  - `pub(crate) async fn create(projects: &Projects, parent: &Path, name: &str, kind: &str) -> Result<v1::Created,
    v1::Error>` (Orca `src/main/ipc/repos/repo-creation-handlers.ts:80-255`) : nom vide, contenant `/` ou `\`, `.` ou
    `..` → `invalid_name` ; parent absolu et dossier, sinon `not_found` ; cible déjà déclarée → rendue
    (`already_known`) ; dossier non vide → `target_not_empty` ; vide accepté, absent créé (`create_dir`, non
    récursif). `kind` `""`/`git` : `git var GIT_COMMITTER_IDENT` dans le parent d'abord (échec →
    `git_identity_missing`, rien de créé), puis `git init`, `git commit --allow-empty -m "Initial commit"` ; en cas
    d'échec, on retire le dossier seulement si on l'a créé, sinon seulement `.git`. Puis comme `add`, avec
    `setup_method = "provisioned"`. Synchrone en J3a (les opérations longues sont J3c).
  - `pub(crate) fn remove(projects: &Projects, project_id: &str) -> Result<Vec<String>, v1::Error>` : `unknown_project`
    si absent ; dans une transaction : dispositions `ws:<id>` de ses espaces effacées, `active_workspace` effacé s'il
    en faisait partie, projet supprimé (cascade) ; rend les identifiants d'espaces (la tâche 6 ferme leurs
    terminaux) ; ne touche jamais au disque ; `changed()`.

- [ ] **Step 1 : tests rouges** (`add.rs`, `set_env(isolated_env(..))`) : `add_git_repo_creates_project_checkout_main`
  (nom, `kind == "git"`, couleur `#8b5cf6`, `external_visibility == "hide"`, `host_id == "local"`, espace `main`
  `origin == "nyris"`, `ProjectsChanged` reçu) ; `add_subfolder_resolves_toplevel` ; `add_dedups_four_ways` (même
  chemin ; `…/repo/./` ; `#[cfg(unix)]` lien symbolique vers le dépôt ; chemin d'un worktree lié → même `id`,
  `already_known`, un seul projet) ; `add_non_git_needs_folder` (`not_a_git_repository` ; `as_folder` → `kind ==
  "folder"`, espace `folder` au chemin) ; `auto_colors_never_recolor` (huit ajouts → `AUTO_COLORS` dans l'ordre puis
  `#8b5cf6` ; couleurs des premiers inchangées) ; `create_git_repo` (`git rev-parse HEAD` réussit dans la cible,
  `setup_method == "provisioned"`) ; `create_refuses_bad_names` (`""`, `a/b`, `a\b`, `.`, `..` → `invalid_name`,
  rien de créé) ; `create_target_rules` (non vide → `target_not_empty`, fichier intact ; dossier vide accepté ; même
  cible deux fois → `already_known`) ; `create_without_identity_rolls_back` (`GIT_CONFIG_GLOBAL` avec `[user]
  useConfigOnly = true` → `git_identity_missing`, cible absente ; dossier vide préexistant gardé sans `.git`) ;
  `remove_project_keeps_disk` (dispositions `ws:` effacées, `active_workspace` effacé, identifiants rendus, dossier
  toujours là).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon projects::add -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : ajouter, créer et retirer un projet ».

### Task 9 : import d'Orca (voie B)

**Files :** Modify `crates/nyris-daemon/src/projects/orca_import.rs` ; Create
`crates/nyris-daemon/tests/fixtures/orca_schema.sql` (schéma de `profile-state.db` d'après Orca
`src/main/persistence/profile-state/database/profile-state-database-schema.ts:8-73`, sans données).

**Interfaces :**
- Consumes : `Projects`, méthodes `Db`, `path_key`, `now_ms`, `sha2::Sha256`, `serde_json`, `crate::private`.
- Produces :
  - `pub(crate) fn default_user_data() -> Option<PathBuf>` : macOS `~/Library/Application Support/orca`, Linux
    `$XDG_CONFIG_HOME/orca` sinon `~/.config/orca`, Windows `%APPDATA%\orca` (Orca
    `src/main/persistence/loading-store/user-data-path.ts:7-24`).
  - `pub(crate) fn locate(user_data: &Path) -> Result<(String, PathBuf), v1::Error>` : `orca-profile-index.json` →
    `activeProfileId` → `<user_data>/profiles/<id>` ; absent → `orca_not_found`.
  - `pub(crate) fn snapshot_copy(profile: &Path, into: &Path, between: &dyn Fn(u32)) -> Result<u32 /* essais */,
    v1::Error>` : `(taille, mtime)` de `profile-state.db` et `-wal` relevés, `.db` copié, `between(essai)` (crochet de
    test), `-wal` copié s'il existe, jamais le `-shm` ; relevés refaits ; différence → nouvel essai ; puis ouverture
    **en lecture-écriture de la copie** et `PRAGMA quick_check` = `ok`, sinon nouvel essai ; **3 essais au plus**, puis
    `orca_busy`. `into` : dossier privé 0700 sous `std::env::temp_dir()`, effacé à la fin.
  - `pub(crate) struct Domains(HashMap<String, serde_json::Value>)` ; `pub(crate) fn read_domains(copy: &Path) ->
    Result<(Domains, Vec<String> /* avertissements */), v1::Error>` : une transaction ; domaines `repos`, `projects`,
    `projectGroups`, `folderWorkspaces`, `worktreeMeta`, `worktreeLineageById`, `ui`, `settings`. Domaine découpé : les
    parties font foi si `parts_meta.legacy_revision == documents.revision` et que chaque `part_key` est un tableau d'un
    seul élément ; le texte recomposé (ci-dessous) doit avoir `sha256` (hex minuscule) `== parts_meta.content_hash`,
    sinon le document, avec un avertissement. Sans `.authority` et avec `<profil>/orca-data.json`, ce JSON (mêmes
    clés racines) remplace la base.

    Recomposition d'un domaine de profondeur 1 (Orca `profile-state-document-parts.ts:98-146`,
    `emitProfileStateDomainPayload`) :

```
parties lues ORDER BY ordinal ; aucune → "{}"
sinon "{" + join(",", pour chaque partie : serde_json::to_string(&clé) + ":" + payload brut) + "}"
```

  - `pub(crate) fn plan(domains: &Domains, nyris: &Existing, selected: &[String]) -> ImportPlan` (pur ; `Existing` =
    lignes Nyris lues) et `pub(crate) fn apply(db: &Db, plan: &ImportPlan) -> rusqlite::Result<Vec<String /*
    emplacements à relire */>>` (une transaction) ; `pub(crate) fn import(projects: &Projects, req: v1::ImportOrca) ->
    Result<(v1::OrcaImportReport, Vec<String>), v1::Error>` (copie, lecture, plan, puis `apply` si `!dry_run` ;
    `user_data` vide → `default_user_data()`) ; bloquante : la tâche 6 l'appelle dans `spawn_blocking` et câble la
    relecture git qui suit.
  - Correspondances (spec §5.6, Orca `src/shared/...` cités) :
    - `projectGroups` → groupe : `created_from = "orca"`, parent par `parentGroupId` (parents d'abord ; cycle →
      racine), `path` = `parentPath`, `rank` = `rootProjectOrder`, `tab_order` = `tabOrder`, `collapsed` = `isCollapsed`
      ou clé `project-group:<id>` dans `ui.collapsedGroups`, `color`, `hook_settings_json`.
    - `repos` → projet + emplacement + rien d'autre (les espaces viennent de `worktreeMeta` et de la relecture) :
      `name` = `displayName`, `kind` (absent → `git`), `badge_color` normalisée (`#rgb`/`#rrggbb` minuscule, sinon
      `#737373`), `group_id`, `group_rank` = `projectGroupOrder` s'il est fini, sinon `index × 1000` (Orca
      `root-project-order.ts:15-40`), `hidden_at`, `agent_trust` = `agentWorkspaceTrust`, `orca_id` = `id`,
      `orca_project_id` = `projects[].id` dont `sourceRepoIds` contient le dépôt, `created_at` = `addedAt` ;
      `external_visibility` effective (Orca `external-worktree-visibility.ts:59-85`) : `externalWorktreeVisibility`,
      sinon `settings.worktreeVisibilityDefaults.external`, sinon `show` si `externalWorktreeVisibilityLegacy` (absent
      = vrai) sinon `hide`. Emplacement : `path`, `setup_method` = `projectHostSetupMethod` sinon `legacy-repo`,
      `base_ref` = `worktreeBaseRef`, `worktree_root` = `worktreeBasePath` (relatif → résolu depuis `path`),
      `git_username`, `hook_settings_json`, `shown_external_paths_json` = `importedExternalWorktreePaths`.
    - Icône `repoIcon` gardée en JSON ; `image` en `data:image/png` ou `data:image/webp` de 400 Kio au plus gardée,
      autre `data:` ou plus grosse retirée ; `https:` gardée (affichée en lettres jusqu'en J5).
    - `worktreeMeta` (clé `<repoId>::<chemin>`, champs absents = défauts) → espace du projet de `repoId` : `kind`
      `main` si `path_key` = celui du dépôt, sinon `worktree` ; `origin = "orca"` seulement si une des clés
      `orcaCreatedAt`, `orcaCreationWorkspaceLayout`, `createdAt`, `createdWithAgent`, `pushTarget`, `sparseBaseRef`,
      `sparsePresetId`, `preserveBranchOnDelete` est vraie (Orca `ownership.ts:227-238`), sinon `external` ;
      `instance_id` = `instanceId` (sinon neuf), `display_name`, `display_name_pinned`, `comment`, `unread` =
      `isUnread`, `pinned` = `isPinned`, `status` = `workspaceStatus`, `manual_order`, `sort_order`,
      `last_activity_at`, `created_at` = `createdAt` / `orcaCreatedAt` / maintenant, `base_ref`, `preserve_branch` =
      `preserveBranchOnDelete`, `orca_id` = la clé, toutes les autres clés dans `extra_json`. Chemin absent du disque →
      élément `MISSING`, non importé.
    - `worktreeLineageById` → `parent_id` / `parent_instance_id` d'un espace importé dans ce même passage, si le parent
      est connu de Nyris par `orca_id`.
    - `folderWorkspaces` → espace `folder` du groupe (`group_id`), `path` = `folderPath`, mêmes champs, `orca_id`.
    - `ui` → disposition `ui.sidebar` écrite **seulement si elle n'existe pas** : `{"version": 1, "orca": {"groupBy",
      "sortBy", "projectOrderBy", "collapsed": ["group:<id Nyris>" | "project:<id Nyris>"], "workspaceStatuses",
      "worktreeCardProperties"}}` ; J3b en tire ses défauts.
  - Seaux et relance (décision 20) : projet `KNOWN` si son `orca_id` est connu ou si `path_key(path)` égale un
    emplacement ; groupe `KNOWN` par `orca_id` ; espace `KNOWN` par `orca_id` ou par `path_key` d'un espace vivant de
    l'emplacement, **sauf** un espace découvert vierge (`origin = external`, `orca_id` et `imported_at` nuls, nom,
    note, statut, parent et ordre manuel vides, ni épinglé ni non lu), qui reçoit les métadonnées d'Orca en gardant
    son `id`. Un `KNOWN` n'est jamais modifié. Chemin de dépôt absent → `MISSING`. Sélection : `orca_ids` vide = tous
    les `NEW` ; sinon exactement ces dépôts et dossiers (un `MISSING` choisi est importé, son emplacement `missing`) ;
    les groupes nécessaires suivent ; les espaces suivent leur projet.

- [ ] **Step 1 : tests rouges** (`orca_import.rs`, profil synthétique sous `tempdir` : `orca-profile-index.json`,
  `profiles/<id>/profile-state.db` créé depuis `orca_schema.sql` en WAL, `.authority` ; aide `put_document`,
  `put_parts` qui calcule les empreintes) : `locate_reads_active_profile` (`activeProfileId: "p2"`) et
  `missing_profile_is_orca_not_found` ; `assembled_depth1_matches_orca_text` (parties `["a"]` → `{"x":1}`, `["b"]` →
  `2` → texte `{"a":{"x":1},"b":2}`, sha256
  `d5980dfbdaa0860a88426506d9e4e532770d5020d4fe71bd71ea065b0e322e21` ; aucune partie → `{}`,
  `44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a`) ; `parts_win_when_legacy_revision_matches` ;
  `stale_parts_fall_back_to_document` (`legacy_revision` 6, document 7) ; `bad_parts_hash_falls_back_to_document`
  (+ avertissement) ; `wal_only_rows_are_read_and_orca_dir_untouched` (connexion d'écriture gardée ouverte avec
  `wal_autocheckpoint=0`, une ligne qui n'existe que dans le `-wal` → importée ; liste des fichiers et sha256 de chacun
  identiques avant et après ; second cas Orca fermé, sans `-wal` ni `-shm` → toujours aucun après) ;
  `copy_retries_when_source_changes` (`between(1)` écrit dans la source → 2 essais, la ligne écrite est lue) ;
  `copy_gives_up_after_three_attempts` (écriture à chaque essai → `orca_busy`, base Nyris vide) ; `preview_buckets`
  (`dry_run` : dépôt existant `NEW`, dépôt à chemin absent `MISSING`, dépôt déjà déclaré par chemin `KNOWN`, deux
  groupes imbriqués `NEW`, worktree à chemin absent `MISSING` ; aucune ligne écrite) ; `import_maps_fields` (couleur,
  icônes PNG gardée, `https:` gardée, GIF et > 400 Kio retirées, groupe parent, `group_rank` explicite et `index ×
  1000`, trois cas d'`external_visibility`, `instance_id` gardé, `origin` `orca` avec `createdAt` et `external` sans,
  `extra_json` garde `linkedPR`, lignée avec `parent_instance_id`, espace dossier dans son groupe, `orca_id` et
  `imported_at` posés ; un `worktreeMeta` réduit à `displayName` → `pinned` et `unread` faux, `comment` vide, `instance_id`
  neuf) ; `reimport_never_overwrites_known_fields` (après import, nom et note changés dans Nyris, nom
  changé dans Orca, nouveau dépôt dans Orca → relance : valeurs Nyris gardées, nouveau dépôt importé, anciens `KNOWN`) ;
  `reimport_adopts_blank_discovered_worktree` (espace vierge au chemin d'un `worktreeMeta` → métadonnées reprises,
  même `id`) ; `selection_rules` (défaut : `MISSING` non importé ; `orca_ids` le nommant → importé) ;
  `ui_sidebar_written_once` (vide → écrite, `collapsed` en identifiants Nyris ; version existante → intacte).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon projects::orca_import -- --test-threads=3` → échecs.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : import d'Orca par copie instantanée, relançable en ajout seul ».

### Task 7 : terminaux d'espace, adoption `ws:`, `WorkspaceActivate` (voie B)

**Files :** Modify `crates/nyris-daemon/src/terminals/{mod.rs,session.rs}`, `crates/nyris-runtime/src/layout.rs`,
`crates/nyris-daemon/src/projects/activity.rs`, `crates/nyris-daemon/tests/projects.rs`.

**Interfaces :**
- Consumes : `TerminalCreate.workspace_id`, `TerminalInfo.workspace_id` (Task 4), `terminal_insert_in`,
  `TerminalRow.workspace_id`, `Db::workspace`, `meta_set` (Task 1), `Projects` (`active`, `changed`).
- Produces :
  - `Meta.workspace_id: Option<String>` (`session.rs`), posé après `Terminal::start` (signature inchangée) dans
    `create` et la restauration ; `list()` remplit `TerminalInfo.workspace_id`.
  - `Terminals::create` : `workspace_id` non vide → espace inconnu = `unknown_workspace` **avant toute attente ou
    écriture** ; `background` forcé à vrai ; `cwd` vide → chemin de l'espace (au lieu de `$HOME`) ; inscrit par
    `terminal_insert_in(…, Some(id))`.
  - Runtime : `terminals_for(name, terminals)` : `main` → terminaux sans espace ; `floating` → `background` sans
    espace ; `ws:<id>` → `workspace_id == id` ; autre nom → aucun. `reconcile` (signature inchangée, l'appel de
    `workspace.rs:769` ne bouge pas) adopte un terminal vivant absent de l'arbre s'il n'est pas `background` **ou** s'il
    a un `workspace_id`. Un client J2 garde son ancienne règle (aucun `background` adopté) : les terminaux d'espace ne
    surgissent jamais dans sa principale.
  - `impl Projects` (`activity.rs`) : `pub(crate) fn activate(&self, conn: u64, workspace_id: &str) -> Result<(),
    v1::Error>` : `""` → `active_workspace` effacé, connexion retirée de `active` ; sinon espace inconnu →
    `unknown_workspace` ; `meta_set("active_workspace", id)`, `unread = false`, `last_activity_at = now`, `active[conn]
    = id`, `changed()`. Câblé par la tâche 6.

- [ ] **Step 1 : tests rouges** : `layout.rs` `workspace_layout_adopts_only_its_terminals` (terminaux `a` principal,
  `f` flottant, `w1` et `w2` d'espaces `1` et `2` → `reconcile(None, terminals_for("ws:1"))` = `["w1"]`) ;
  `main_adopts_terminals_without_workspace` (`main` → `["a"]`, jamais `w1` ni `f`) ; `floating_never_adopts` inchangé
  et vert ; `activity.rs` `activate_sets_meta_and_clears_unread` (espace non lu → lu, `active_workspace` posé,
  `last_activity_at` avancé, `ProjectsChanged`), `activate_unknown_refused`, `activate_empty_returns_to_main` ;
  `tests/projects.rs` `workspace_terminal_is_background_in_workspace_dir` (espace semé au dossier `P` → terminal créé
  avec `workspace_id` et `cwd` vide : `background`, `workspace_id`, `cwd == P` dans `TerminalList`) ;
  `unknown_workspace_terminal_refused` (`unknown_workspace`, liste vide) ; `workspace_terminal_survives_daemon_restart`
  (`shutdown` puis nouveau démon → même `workspace_id`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : terminaux et dispositions par espace ».

### Task 8 : vivacité, non-lu, activité (voie B)

**Files :** Modify `crates/nyris-daemon/src/terminals/mod.rs`, `crates/nyris-daemon/src/projects/activity.rs`.

**Interfaces :**
- Consumes : `Meta.workspace_id` (Task 7), `Projects` (`active`, `changed`, `db`), événements `TerminalBell` et
  `TerminalExited`.
- Produces :
  - `terminals/mod.rs` : `pub(crate) enum Activity { Started(String), Typed(String) }` (identifiant d'espace) ;
    `Terminals::activity(&self) -> broadcast::Receiver<Activity>` ; `create` envoie `Started` pour un terminal
    d'espace, `input` envoie `Typed` après une frappe acceptée ; `live_by_workspace(&self) -> HashMap<String, u32>`
    (terminaux non sortis par espace) ; `workspace_of(&self, terminal_id: &str) -> Option<String>`.
  - `activity.rs` : `pub(crate) const ACTIVITY_EVERY: Duration = Duration::from_secs(10)` (Orca `sort-stamps.ts`) ;
    `pub(crate) fn stamp_due(last: Option<Instant>, now: Instant) -> bool` ; `pub(crate) async fn run(projects:
    Arc<Projects>, mut events: broadcast::Receiver<v1::Event>, mut activity: broadcast::Receiver<Activity>,
    workspace_of: impl Fn(&str) -> Option<String> + Send + 'static)` : `TerminalBell` d'un terminal d'espace qu'aucune connexion n'a
    actif → `unread = true` + `changed()` ; `Typed` → `last_activity_at = now` si `stamp_due` pour cet espace
    (`tokio::time::Instant`), sans `changed()` (la sortie d'un agent bavard ne remonte rien) ; `Started` →
    `last_activity_at` daté + `changed()` ; `TerminalExited` d'un terminal d'espace → `changed()` (vivacité). Lancée
    par la tâche 6.

- [ ] **Step 1 : tests rouges** : `terminals/mod.rs` `live_by_workspace_counts_running_only` (aide `bare()` + `add()` :
  deux terminaux de l'espace `w`, un sorti → `{"w": 1}`), `typed_activity_for_workspace_terminals_only` ;
  `activity.rs` (`run` alimenté par des canaux de test) `bell_in_inactive_workspace_sets_unread`,
  `bell_in_active_workspace_stays_read` (`activate(1, w)` d'abord), `bell_outside_workspaces_ignored`,
  `typing_stamps_activity_at_most_every_10s` (`tokio::time::pause` : deux `Typed` à 2 s d'écart → une écriture ;
  après 10 s → une seconde), `start_and_exit_publish_projects_changed`, `stamp_due_every_10s` (pur).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon activity -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : vivacité, non-lu et activité des espaces ».

### Task 6 : mutations et câblage

**Files :** Modify `crates/nyris-daemon/src/projects/{mutate.rs,mod.rs}`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-daemon/tests/{common/mod.rs,projects.rs}`.

**Interfaces :**
- Consumes : tout ce qui précède : `add::{add, create, remove}`, `discovery::{refresh_checkout, refresh_all,
  spawn_watch}`, `orca_import::import`, `Projects::activate`, `activity::run`, `Terminals::{live_by_workspace,
  workspace_of, activity, list, kill}`.
- Produces :
  - `mutate.rs` : `project_update(&Projects, v1::ProjectUpdate) -> Result<(), v1::Error>` (`unknown_project` ;
    couleur normalisée comme Orca, sinon `invalid_argument` ; `icon_json` objet JSON avec `type` texte, 400 Kio au plus ;
    `group_id` `""` → racine, sinon groupe existant ou `unknown_group` ; `hidden` → `hidden_at` posé / effacé ;
    `external_visibility` `show` | `hide` ; `shown_external_paths` sur l'emplacement local) ; `group_update(&Projects,
    v1::GroupUpdate) -> Result<v1::Created, v1::Error>` (`group_id` vide → création, nom requis, `created_from =
    "manual"` ; parent : pas de cycle (`invalid_parent`), profondeur **6 niveaux** au plus, groupe compris
    (`group_too_deep`), spec §5.1) ; `group_remove(&Projects, &str)` (projets et sous-groupes rattachés au parent du
    groupe retiré, racine sans parent ; espaces dossier du groupe supprimés et leurs dispositions effacées) ;
    `workspace_update(&Projects, v1::WorkspaceUpdate)` (`display_name` `""` → automatique ; parent : même projet, pas de
    cycle, sinon `invalid_parent` ; `parent_instance_id` = `instance_id` courant du parent ; `""` retire le parent ;
    `links` remplace la liste) ; `workspace_forget(&Projects, &str) -> Result<(), v1::Error>` (seulement un espace
    `gone_at` ou `folder`, sinon `not_gone` ; disposition `ws:` effacée, ligne supprimée). Chaque mutation réussie
    appelle `changed()` et met `updated_at` à jour.
  - `server.rs` : chaque méthode J3a répartie (`Created`, `Ok`, `ProjectSnapshot`, `OrcaImportReport`) ;
    `ProjectList` avec `terminals.live_by_workspace()` ; `ProjectRemove` et `WorkspaceForget` ferment par
    `Terminals::kill` les terminaux dont `workspace_id` est l'un des espaces oubliés ; `WorkspaceActivate` →
    `activate(conn.id, …)` ; `ProjectRefresh` → `refresh_checkout` / `refresh_all` ; `ImportOrca` → `import`, puis
    `refresh_checkout` des emplacements rendus ; ces méthodes attendent `wait_restored` quand elles touchent les
    terminaux. `run_with` lance `spawn_watch` et `activity::run` (avec `move |t| terminals.workspace_of(t)`) et les
    interrompt à l'étape 4 de l'arrêt, avec le superviseur, avant de lâcher la base.
  - `tests/common/mod.rs` : `pub fn git_repo(dir: &Path) -> PathBuf` et `pub fn git(dir, args)` (même environnement
    isolé que `test_git`).

- [ ] **Step 1 : tests rouges** : `mutate.rs` `project_update_fields`, `group_create_nest_and_limits` (création → id ;
  septième niveau → `group_too_deep` ; cycle → `invalid_parent`), `group_remove_lifts_members`,
  `workspace_update_fields`, `set_parent_rules` (autre projet ou cycle → `invalid_parent` ; `parent_instance_id` copié ;
  `""` retire), `forget_only_gone_or_folder` ; `tests/projects.rs` `mutations_publish_projects_changed` (requêtes
  brutes `conn.request(Method::ProjectAdd…)` : `Created`, puis `ProjectsChanged`, puis le projet dans `ProjectList`) ;
  `project_remove_closes_workspace_terminals` (terminal de l'espace principal → sorti puis oublié ; dossier intact) ;
  `startup_refresh_discovers_worktrees` (base semée avec un dépôt qui a un worktree lié → au lancement, deux espaces
  avec `branch` renseigné) ; `activate_reaches_snapshot` (`WorkspaceActivate` → `active_workspace_id`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `nice -n 10 cargo test -j 3
  -p nyris-daemon -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** mêmes commandes → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « démon : mutations des projets, groupes et espaces, câblage ».

### Task 10 : méthodes du runtime et CLI `nyris project`

**Files :** Modify `crates/nyris-runtime/src/client.rs`, `crates/nyris-cli/src/main.rs`,
`crates/nyris-daemon/tests/mux.rs` ; Create `crates/nyris-cli/tests/project.rs`.

**Interfaces :**
- Consumes : messages de la tâche 4, `Connection::{request, supports, layout_get_in, layout_set_in}`, `add_to_layout`
  et `within` de la CLI.
- Produces :
  - `Connection` : `project_list() -> Result<v1::ProjectSnapshot, ClientError>`, `project_add(path: &str, as_folder:
    bool) -> Result<v1::Created, _>`, `project_create(parent, name, kind)`, `project_remove(id)`,
    `project_update(v1::ProjectUpdate)`, `group_update(v1::GroupUpdate) -> Result<v1::Created, _>`, `group_remove(id)`,
    `workspace_update(v1::WorkspaceUpdate)`, `workspace_forget(id)`, `workspace_activate(id)`, `project_refresh(id)`,
    `import_orca(v1::ImportOrca) -> Result<v1::OrcaImportReport, _>` ; chacune échoue en `unknown_method` sans envoi si
    le démon n'annonce pas `CAP_PROJECT`. `terminal_create` avec un `workspace_id` non vide échoue de même sans
    `CAP_LAYOUT_WORKSPACE` : un démon J2 ignorerait le champ 7 et mettrait le terminal dans `main`.
  - Délais de la CLI : `project add` 20 s (au-dessus des 15 s de git), `import-orca` 60 s. `<CHEMIN>` et `--from`
    passent par `std::path::absolute`, comme `term new` : `nyris project add .` marche.
  - CLI (`Command::Project`) : `nyris project list [--json]` (texte : une ligne par projet `nom  kind  chemin  id`, puis
    par espace `  ●|○ nom  branche  id`, `✕` si `gone` ; JSON : `{"groups":[…],"projects":[{"id","name","kind","path",
    "group_id","workspaces":[{"id","path","kind","branch","live_terminals","unread","gone"}]}],"active_workspace_id"}`) ;
    `nyris project add <CHEMIN> [--folder] [--json]` (affiche l'id, suivi de « (déjà déclaré) » s'il l'était) ;
    `nyris project rm <ID>` ; `nyris project import-orca [--dry-run] [--from <DOSSIER>] [--json]` (comptes par seau,
    noms des absents, avertissements). `nyris term new --workspace <ID>` (incompatible avec
    `--background`) : crée le terminal avec `workspace_id` (`cwd` vide sans `DOSSIER`) et l'ajoute à la disposition
    `ws:<ID>` par `add_to_layout` ; démon sans `CAP_LAYOUT_WORKSPACE` → erreur claire.

- [ ] **Step 1 : tests rouges** : `tests/mux.rs` `project_methods_without_capability_fail_unsent` (faux démon :
  `project_list`, `project_add`, `import_orca`, et `terminal_create` avec `workspace_id` → `unknown_method`, rien
  reçu) ; `tests/project.rs` (pty-host et démon lancés par le test, `NYRIS_HOME` temporaire, comme `tests/term.rs`)
  `project_add_list_rm` (`nyris project add .` lancé dans un dépôt temporaire → affiche un id ; `list --json` le contient ; second `add` → même id et « (déjà déclaré) » ; `rm` → liste vide,
  dossier intact) ; `term_new_in_workspace` (espace principal du projet → `term list --json` porte `workspace_id`, la
  disposition `ws:<id>` contient le terminal, `main` inchangée) ; `import_orca_dry_run_writes_nothing` (`--from` profil
  synthétique → sortie avec « À importer », `list --json` vide).
- [ ] **Step 2 :** construire les binaires, puis `nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon --test mux
  -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** mêmes commandes → verts ; portes de la tâche.
- [ ] **Step 5 :** commit « CLI : nyris project et term new --workspace ».

### Task 11 : bout en bout, notices, clôture de J3a

**Files :** Modify `crates/nyris-daemon/tests/projects.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Interfaces :**
- Consumes : tout J3a.
- Produces : J3a clos ; les lignes J3 de `docs/features.md` restent ouvertes jusqu'à J3b (la barre), sauf la ligne
  « Per-host project setups » annotée « modèle fait en J3a (emplacements `host_id`, `setup_state`, `setup_method`) ;
  mise en place sur une autre machine → J11 » (spec §8).

- [ ] **Step 1 : tests rouges** (`tests/projects.rs`) : `j2_client_sees_nothing_new` (`Hello` brut avec seulement
  `layout.named.v1` ; un client J3 ajoute un projet, écrit `ws:<id>` et `ui.sidebar`, crée un terminal d'espace → le
  client J2 ne reçoit ni `ProjectsChanged` ni `LayoutChanged` hors `main`, et voit ce terminal `background: true` dans
  `TerminalList`) ; `import_then_reimport_is_idempotent` (profil synthétique par `ImportOrca.user_data` : premier import
  → N projets ; second → aucun nouveau, tout `KNOWN` ; projet renommé dans Nyris puis relance → nom gardé) ;
  `import_leaves_orca_dir_untouched` (empreinte : liste des fichiers et sha256, avant et après aperçu puis import, avec
  une connexion d'écriture ouverte) ; `gone_worktree_keeps_terminal` (terminal dans l'espace d'un worktree lié ;
  `git worktree remove --force` hors de Nyris → après `ProjectRefresh`, `gone_at` posé et le terminal toujours vivant ;
  `WorkspaceForget` → terminal fermé).
- [ ] **Step 2 :** rouge puis vert : `nice -n 10 cargo test -j 3 -p nyris-daemon --test projects --
  --test-threads=3` ; suite complète avec `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy, fmt ; CI verte sur les trois OS.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca, une puce « valeurs et règles seulement, code écrit pour
  Nyris » par reprise : doublons d'ajout (`local-repo-registration.ts`), création de dépôt
  (`repo-creation-handlers.ts`), couleurs automatiques (`repo-badge-color.ts:1-21`), comparaison de chemins
  (`cross-platform-path.ts`), classement et brouillons d'agents (`ownership.ts:227-238`,
  `agent-scratch-worktrees.ts:9-12`), visibilité externe (`external-worktree-visibility.ts:59-85`), format du profil et
  recomposition des parties (`profile-state-database-schema.ts`, `profile-state-document-parts.ts:98-146`,
  `profile-state-document-parts-storage.ts:85-154`), ordre des rangs (`root-project-order.ts:15-40`), activité
  (`sort-stamps.ts`).
- [ ] **Step 4 :** vérification à la main par le propriétaire, **non faite, à faire** (notée dans le rapport) :
  `NYRIS_HOME` temporaire, `nyris project import-orca --dry-run` sur son vrai profil, Orca ouvert : 20 projets dont
  8 absents, 2 groupes imbriqués, une vingtaine de worktrees ; Orca intact ensuite.
- [ ] **Step 5 :** commit « projets : bout en bout, notices et clôture de J3a ».

---

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| Opérations longues (`OperationStarted`, `Progress`, `Done`, `Cancel`), « opérations en cours » de l'instantané (spec §5.4) | J3c tâche 1 ; `ProjectSnapshot` libre à partir du champ 6 |
| Mode git sans délai, annulable (clonage, fetch) (spec §5.3) | J3c (clonage) ; l'annulation par abandon du futur existe déjà (`kill_on_drop`) |
| `ui.trustedOrcaHooks` → confiances (spec §5.6.2) | J3c tâche 7, avec la migration `0007` ; l'import se relance |
| Noms retirés (`retired_names`, spec §5.2) | J3c tâche 3 (`0007`) ; ceux d'Orca non importés (décision 6 de la spec) |
| `ScanFolder` et groupes adossés à un dossier (spec §5.4, §5.11) | J3d tâche 2 |
| Format complet du document `ui.sidebar` (spec §5.9) | J3b tâche 1 ; J3a n'écrit que `{"version": 1, "orca": {…}}` à l'import |
| Ordre manuel départagé par `sortOrder` (builder-check) | colonne `workspaces.sort_order`, lue par le planificateur de J3b |
| Espaces dossier au même chemin (builder-check) | index d'unicité limité aux `main` / `worktree` vivants (Task 1) |
| Visibilité externe à l'import (builder-check) | ordre du code d'Orca, pas celui du relevé (Task 9, décision 9) |
| Ligne `features.md` « Per-host project setups » | annotée en Task 11 (modèle J3a, reste J11) |

## Décisions du planificateur

1. **Deux voies au lieu de trois en phase 2** : la règle machine limite à deux implémenteurs lourds ; l'import ouvre la
   voie B devant les dispositions, avec lesquelles il ne partage aucun fichier.
2. **Contrat figé par la tâche 4** : tous les messages J3a, leurs numéros, les sous-modules vides et les signatures du
   service ; les voies ne touchent ni `server.rs`, ni les protos, ni la base ; la tâche 6 câble. Le classement des
   worktrees (§5.3, listé en tâche 3 par la spec) devient une fonction pure de la tâche 4, appliquée à chaque
   instantané : un changement de visibilité d'un projet se voit sans relecture git.
3. **Provenance (conflit §5.2 / §5.6.5)** : `orca_id` partout (groupes, projets, espaces), unique s'il est présent ;
   pour un projet c'est le `Repo.id` d'Orca (clé des `worktreeMeta` et des commandes rapides), et `orca_project_id`
   garde en plus le `Project.id`. La colonne `orca_repo_id` de §5.2 devient donc `orca_id`.
4. **« Importé d'Orca → toujours visible » (conflit §5.3 / fidélité à Orca)** : `origin = orca` seulement avec les
   métadonnées fortes d'Orca (`ownership.ts:227-238`), sinon `external` avec ses métadonnées : Nyris montre alors
   exactement les worktrees qu'Orca montrait.
5. **Espace découvert vierge adopté à la relance** : un `git worktree add` fait par Orca après le premier import
   apparaît d'abord `external` dans Nyris ; la relance lui donne les métadonnées d'Orca. Il n'a aucun champ que Nyris
   connaisse, la décision 20 de la spec tient.
6. **Seam d'emplacement d'Orca dans la requête** (`ImportOrca.user_data`, `--from`) plutôt qu'une variable
   d'environnement : les tests passent un dossier synthétique sans toucher à l'environnement du démon, et un profil
   `orca-dev` s'importe aussi.
7. **Copie jugée stable par `(taille, mtime)`** des deux fichiers, plus stricte que la taille seule de la spec : un
   point de contrôle réécrit des pages sans changer la taille. Copie ouverte en lecture-écriture (elle est à Nyris ;
   SQLite y rejoue le `-wal` et crée son propre `-shm`).
8. **JSON hérité seulement sans `.authority`** (`<profil>/orca-data.json`), jamais le `orca-data.json` racine d'avant
   les profils.
9. **Visibilité externe effective dans l'ordre du code d'Orca** : champ du dépôt, puis
   `settings.worktreeVisibilityDefaults.external`, puis le booléen hérité.
10. **Ordres d'Orca gardés en colonnes** (`rank`, `tab_order`, `group_rank` calculé `index × 1000`, `manual_order`,
    `sort_order`) : `0006` ne changera plus, J3b ordonne comme Orca sans relire `extra_json`.
11. **Statuts** : identifiants par défaut de Nyris = ceux d'Orca (`todo`, `in-progress`, `in-review`, `completed`),
    gardés tels quels à l'import ; libellés et réglage en J3d.
12. **Clés étrangères activées** (`PRAGMA foreign_keys = ON`) et cascades en base plutôt que dans le code ; d'où
    l'interdiction de `INSERT OR REPLACE`.
13. **Aucun `CHECK` d'énumération** dans `0006` : J11 ajoutera des valeurs (`setup_method`, `host_id`) sans
    reconstruire de table.
14. **Comparaison de chemins** : `canonicalize`, puis minuscules sous macOS et Windows, `/` et préfixe `\\?\` retiré
    sous Windows ; Linux exact (comme Orca). Pas de normalisation Unicode NFC, qu'Orca fait sous macOS
    (`cross-platform-path.ts:81-87`) : `canonicalize` rend déjà une forme cohérente pour un chemin qui existe, et
    aucune dépendance n'entre en J3a.
15. **`ProjectCreate` synchrone** et sans opération : `git init` et un commit vide tiennent dans le délai de 15 s.
16. **Unicité d'un chemin d'espace** limitée aux `main` / `worktree` vivants : un worktree disparu garde sa ligne
    (`gone_at`) et un nouveau au même chemin en reçoit une neuve.
17. **Relecture en échec n'écrit rien** : un dépôt absent (8 sur 20 chez le propriétaire) ne voit jamais ses espaces
    marqués disparus.
18. **`WorkspaceForget` ajouté** (numéro 29) : la spec nomme l'action « Oublier » (§5.3) sans message ; il n'oublie
    qu'un espace disparu ou dossier.
19. **Vivacité et non-lu tenus par une tâche du démon** abonnée aux événements des terminaux ; la frappe ne publie
    rien, seuls la création, la sortie et la sonnerie publient `ProjectsChanged`.
20. **Git ≥ 2.36 exigé** (`worktree list -z`, `--path-format`), présent sur les trois runners de CI.
