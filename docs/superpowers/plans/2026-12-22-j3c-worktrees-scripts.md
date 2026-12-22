# J3c — Worktrees et scripts : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J3 compte quatre plans, J3a → J3b → (J3c ∥ J3d) (spec §7). **J3c** (ce plan, 13 tâches) crée et
supprime des worktrees depuis Nyris, clone un dépôt, lit `nyris.yaml` / `orca.yaml`, demande la confiance, lance les
scripts de setup et d'archive dans un PTY du démon et ajoute les commandes rapides par projet. J3d (organisation :
groupes, parcours de dossier, glisser-déposer, Alt-↑/↓, statuts, détails, lignée, worktrees externes, veille,
icônes, filtres, éditeur des raccourcis `sidebar::`) tourne en parallèle ; la carte ci-dessous dit qui possède quoi.

**Goal :** ⌘N crée un worktree nommé, basé et préparé (fichiers partagés, setup approuvé) sans quitter le clavier ;
⌘⇧⌫ le supprime proprement (archive, terminaux, branche) ; un script qu'Orca a déjà fait approuver tourne sans
nouvelle question ; rien ne s'exécute sans approbation.

**Architecture :** tout vit dans le démon. Créer, supprimer, cloner sont des **opérations** : la requête rend
`OperationStarted { op_id }` en quelques millisecondes, une tâche tokio fait le travail, publie
`OperationProgress` puis `OperationDone`, et l'instantané `ProjectList` liste les opérations en cours (une app
reconnectée retrouve la ligne en attente). Les scripts tournent dans des terminaux d'espace (`workspace_id`, donc
`background`) : le setup dans un terminal « Setup » visible, l'archive dans un terminal attendu 120 s. L'état du
setup est **par espace** (`Workspace.setup_state`), suivi par `TerminalExited`. L'app (dialogues, lignes en
attente, invites, réglages) ne fait qu'appeler le runtime et peindre l'instantané.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, `serde_json`, `sha2` 0.11, `regex`, `uuid` v7,
gpui `=0.3.0`, gpui-kit `1.0.0`. **Une seule dépendance nouvelle : `yaml-rust2 = "0.13.2"`** (MIT ou Apache-2.0,
démon seulement). `toml = "1.2.3"`, déjà dans l'arbre par `nyris-app`, est ajouté au démon pour Conductor (aucun
crate nouveau dans `Cargo.lock`). Ni `rand`, ni `unicode-normalization`.

**Spec :** `docs/superpowers/specs/2026-12-21-j3-projets-sidebar-design.md` (§5.2 `0007`, §5.4 opérations et codes,
§5.6 cloner, §5.7 en entier, §5.8 en entier, §5.10 ⌘N / ⌘⇧⌫ / Suppr, §5.11 commandes rapides par projet, §6
« Git », « Protocole », « Confiance », « Scripts », §7 « J3c », §9 décisions 6, 7, 8, 13, 14). Plans modèles :
`2026-12-21-j3a-socle-projets.md` (git, codes d'erreur, harnais `Home`), `2026-12-22-j3b-barre-laterale.md` (barre,
`menu::target`, `error_text`, `SPEC`). Pré-vol de J3b : `.superpowers/sdd/2026-12-22-j3b-barre-laterale/preflight.md`
(classes C5, C6, C7, C20). Relevés : `.superpowers/research/orca-projects-core.md` §3.3, §5–7, §10–12.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local d'Orca (chemin donné au dispatch), commit
`aa011193`. Utiles : `src/shared/worktree/naming/*` (créatures, paliers), `src/main/ipc/worktrees/paths/
worktree-name-sanitization.ts`, `src/shared/browser/downloads/browser-download-filename.ts:83` (noms de
périphériques), `src/main/git/git-default-base-ref.ts`, `worktree-create-base.ts`, `runtime-local-worktree-create.ts`,
`src/shared/workspace-setup/hooks/{orca-hook-setup-config.ts,orca-hook-trust-entries.ts}`,
`src/main/workspace-hooks/{created-worktree-setup-trust.ts,setup-runner-script-text.ts,setup-hook-env-vars.ts,
worktree-symlinks.ts,worktree-include-file.ts}`, `src/main/repo-clone-lifecycle.ts`,
`src/shared/workspace-setup/{setup-script-import-conductor.ts,setup-script-package-manager-suggestion.ts}`,
`delete-worktree-flow.ts`, `execute-worktree-removal.ts`. Chaque fichier qui reprend une valeur ou une règle le dit
dans son en-tête ; notices en tâche 13.

## Carte du parallélisme

Ordre : **1 → (voie A : 2 → 3 → 4 → 7 → 5 → 6 → 8 → 9 ∥ voie B : 10 → 11 → 12) → 13.** Le pipeline (5) passe
après ses briques (3, 4, 7) et les fichiers partagés (6) s'y branchent ensuite : à chaque porte, tout item nouveau a
déjà un appelant hors test (règle de la tâche 1) ; l'app travaille sur des instantanés et des événements simulés, puis la tâche 13
branche le tout de bout en bout.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | contrat : `proto/nyris/v1/{worktree.proto,project.proto,daemon.proto}`, `nyris-protocol/src/lib.rs`, `migrations/0007_worktrees.sql`, `db.rs`, `db/projects.rs`, `projects/{mod.rs,operations.rs}` + modules vides, `server.rs`, `terminals/mod.rs` (`settings_path`), `runtime/src/client.rs`, `sidebar/card.rs`, `sidebar/view.rs` (un appel) |
| 2 | **A** (démon) | 2, 3, 4, 7, 5, 6, 8, 9 | `projects/{config,naming,creatures,bases,shared_files,trust,runner,create,delete,clone}.rs`, `projects/git.rs`, `projects/orca_import.rs`, `tests/worktrees.rs`, `nyris-daemon/Cargo.toml` |
| 2 | **B** (app) | 10, 11, 12 | `sidebar/{new_workspace,pending,trust,delete,clone,project_settings,setup_invite}.rs`, `sidebar/{mod,model,plan,view,menu}.rs`, `shell.rs`, `commands.rs`, `keymap/defaults.rs`, `settings.rs` |
| 3 | seule | 13 | `terminal/quick_commands.rs`, `projects/config.rs`, `shell.rs` (test), docs, notices |

- **Plafond machine commun à J3c et J3d** : deux agents lourds au plus **au total**. Les voies A et B ne tournent en
  même temps que si J3d n'a aucun agent lourd en cours ; sinon J3c avance une voie à la fois (A d'abord). Chaque
  voie dans son worktree git et son propre `target/`, fusionnées A puis B.
- **Tâche 1 est la seule à toucher le contrat partagé** : elle câble chaque requête nouvelle dans `server.rs`
  (`dispatch`, `mutates`, `forwards`) vers une fonction de son module qui rend `unknown_method` ; chaque tâche de la
  voie A remplace le corps de **sa** fonction sans retoucher `server.rs` (aucun code mort aux portes, C6). La voie B
  ne touche jamais le démon.
- J3b : sa vague de correctifs finale doit être fusionnée avant la tâche 1 (elle touche `sidebar/*`). J3c ne vise
  dans `sidebar/{view,card,plan,menu}.rs` que des fonctions publiques nommées ici, jamais des numéros de ligne.

**Numéros réservés** (J3d commence après) :

| Message | J3c | J3d à partir de |
|---|---|---|
| `Request` (oneof) | 33–44 | 45 |
| `Response` (oneof) | 16–21 | 22 |
| `Event` (oneof) | 10–11 | 12 |
| `ProjectSnapshot` | 6 | 7 |
| `Workspace` | 32–33 | 34 |
| `Checkout` | 11 | 12 |
| `Project`, `ProjectUpdate`, `WorkspaceUpdate` | aucun | 13, 10, 11 |
| Migration | `0007` | `0008` |

**Fichiers que J3c possède** (J3d n'y touche pas) : `proto/nyris/v1/worktree.proto`, `migrations/0007_worktrees.sql`,
`crates/nyris-daemon/src/projects/{operations,config,naming,creatures,bases,shared_files,trust,runner,create,delete,
clone}.rs`, `crates/nyris-daemon/tests/worktrees.rs`, `crates/nyris-app/src/sidebar/{new_workspace,pending,trust,
delete,clone,project_settings,setup_invite}.rs`, `crates/nyris-app/src/terminal/quick_commands.rs`.
**Partagés** (J3c par ajouts en fin de bloc, en tâche 1 ou par une ligne d'appel) : `server.rs`, `daemon.proto`,
`project.proto`, `client.rs`, `db.rs`, `db/projects.rs`, `projects/{mod,git,orca_import}.rs`,
`sidebar/{mod,model,plan,view,card,menu}.rs`, `commands.rs`, `keymap/defaults.rs`, `shell.rs`, `settings.rs`,
`docs/features.md`, `THIRD_PARTY_NOTICES.md`.

## Global Constraints

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni aucune autre
  crate GPL de Zed, ni Kitty, ni Ghostty ; le dire à chaque sous-agent. Code et valeurs d'Orca permis (MIT), cités
  dans l'en-tête du fichier qui les reprend.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`. Dépendance
  nouvelle : `yaml-rust2 = "0.13.2"` seulement (tâche 2).
- **Démon vérité** : l'app n'écrit rien que par `nyris_runtime::client::Connection` ; aucun état optimiste, la barre
  se relit sur `ProjectsChanged`, les lignes en attente viennent de `ProjectSnapshot.operations`.
- **Protocole en ajout seul** : aucun champ renuméroté ni retiré ; numéros du tableau ci-dessus. Capacité
  `CAP_WORKTREE = "project.worktree.v1"`, annoncée par le démon **et** le client ; `OperationProgress` /
  `OperationDone` ne partent qu'aux connexions qui l'annoncent (`ClientCaps::forwards`, comme `ProjectsChanged` pour
  `project.v1`). Sans elle (démon J3b), ⌘N, « + », ⌘⇧⌫, Suppr, « Cloner » et « Réglages du projet » montrent le
  toast d'indisponibilité existant (`ProjectsModel::unavailable`) : jamais un bouton mort.
- **Migration `0007`** : seulement `CREATE TABLE` et `ALTER TABLE … ADD COLUMN` ; jamais `INSERT OR REPLACE` (il
  efface en cascade) ; `ON CONFLICT … DO UPDATE` pour les écritures.
- **Scripts** : uniquement dans un PTY du démon (`Terminals::create` avec `workspace_id`, donc `background`), jamais
  dans l'app ni par `std::process` hors git ; tout script de dépôt non approuvé ne tourne pas (anti-objectif §2) ;
  un script local saisi dans Nyris ne demande pas de confiance. Délais et chemins de mise à mort testés.
- **Git** : toujours par `projects::git::git` (`--`, `GIT_TERMINAL_PROMPT=0`, `LC_MESSAGES=C`, variables de
  localisation retirées) ; écritures sous `write_lock(checkout)`, **jamais deux fois imbriqué** (le verrou n'est pas
  réentrant) ; mode long sans délai mais annulable (tâche 4).
- **Tests sans données du propriétaire** : dépôts synthétiques seulement (`test_git::repo`), `HOME` (et
  `USERPROFILE` sous Windows) posé sur le dossier temporaire du test, `XDG_CONFIG_HOME` retiré (C20),
  `workspaces.dir` écrit dans un `settings.json` temporaire ; jamais `~/nyris/workspaces` réel, jamais le profil Orca
  réel. Tests des lanceurs bash : `#[cfg(unix)]` ; textes de lanceur et chemins : fonctions pures testées sur les
  trois OS. Goldens et textes attendus comparés après `replace("\r\n", "\n")` (échec CRLF de J3b sous Windows).
- **Interface en français**, libellés exacts donnés par chaque tâche ; direction « Atelier » : couleurs par
  `cx.theme()`, ambre `#e0a458` (`primary`/`ring`) réservé au focus, au non-lu et au setup en cours (◐), rouge du
  thème (`danger`) pour ✕ et les erreurs.
- **Raccourcis** par `pick(mac, other)`, `use_key_equivalents = false` ; chaque liaison a sa ligne `SPEC`. J3c
  n'ajoute **aucun** chiffre : `keymap::uses_key_equivalents` et `load_defaults` sont inchangés.
- Tests : `nyris-app` est un binaire, tests dans le crate (`#[cfg(test)]`) ; tests au démon réel :
  `#[cfg(all(test, unix))]` (C5), `test_support::Daemon`, binaires construits avant
  (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1` ; GPUI :
  `allow_parking()`, `window.activate_window()` avant tout focus, attendre le focus du lancement avant d'ouvrir un
  dialogue. Attente d'un état réel avec échéance, jamais un `sleep` seul. Démon : tests de bout en bout dans
  `crates/nyris-daemon/tests/worktrees.rs` (harnais `Home` de `tests/projects.rs`, copié ou rendu commun).
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; jamais
  plus d'une app GPUI à la fois — les implémenteurs ne lancent jamais `nyris-app` (tests sans tête seulement) ;
  aucun processus laissé derrière soi (les terminaux de test sont tués par le démon de test à sa fin).
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **La veille `notify` voit le worktree avant ses métadonnées** : `git worktree add` réveille la découverte, qui peut
   insérer une ligne `origin = external` au même chemin avant l'étape 5 ; l'index unique `workspaces_live_path` ferait
   échouer l'écriture. L'étape 5 adopte la ligne existante (même règle que `add::write_root`) →
   `create_adopts_row_inserted_by_watcher` (Task 5). Symétrique : la suppression efface elle-même sa ligne, la veille
   ne peint jamais « Dossier introuvable » → `delete_leaves_no_gone_card` (Task 8).
2. **Démon arrêté pendant un setup** : `setup_state = running` resterait vrai pour toujours. Au démarrage, un espace
   `running` dont le terminal `setup_terminal_id` est fini ou inconnu passe à `failed` (vivant : suivi repris) →
   `setup_state_reconciled_at_startup` (Task 7).
3. **Fichier de configuration changé dans la branche de base** : l'aperçu a fait approuver le script du checkout
   principal, le nouveau worktree en porte un autre ; le setup est sauté avec `setup_trust_mismatch`, jamais
   exécuté → `changed_setup_in_branch_is_skipped` (Task 5).
4. **⌘⇧⌫ tapé dans un champ du dialogue « Nouvel espace »** (ou ⌘N avec le dialogue déjà ouvert) : rien n'est
   supprimé, aucun second dialogue ; les gestionnaires racine ne font rien quand `window.has_active_dialog(cx)` →
   `shortcuts_inert_while_dialog_open` (Task 11).
5. **Annuler pendant `git worktree add`** : l'opération finit en `cancelled`, ni dossier, ni branche créée, ni ligne,
   ni nom retiré ne restent ; le verrou de l'emplacement est rendu (une création suivante passe) →
   `cancel_during_add_leaves_nothing` (Task 5, `git` lent simulé, `#[cfg(unix)]`).

---

### Task 1 : contrat des opérations, de la création et de `0007`

**Files :** Create `proto/nyris/v1/worktree.proto`, `crates/nyris-daemon/migrations/0007_worktrees.sql`,
`crates/nyris-daemon/src/projects/operations.rs`, et vides (une ligne `//!` + la fonction stub appelée par
`server.rs`) `projects/{config,naming,creatures,bases,shared_files,trust,runner,create,delete,clone}.rs` ; Modify
`proto/nyris/v1/{project.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-daemon/src/{db.rs,
db/projects.rs,server.rs,terminals/mod.rs,projects/mod.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-app/src/sidebar/{card.rs,view.rs}` ; Test : `#[cfg(test)]` de `operations.rs`, `db/projects.rs`,
`server.rs`, `card.rs`, `client.rs`.

**Interfaces :**
- Consumes : `Projects::{new, changed, events, snapshot}`, `ClientCaps::{from_hello, forwards}`, `WriteGate`,
  `Terminals::events`, `Db::{in_transaction, workspace_upsert}`.
- Produces :
  - `worktree.proto` (package `nyris.v1`, importé par `daemon.proto` et `project.proto`) :
    `Operation { op_id=1, kind=2 ("create"|"delete"|"clone"), project_id=3, workspace_id=4, label=5, phase=6,
    optional uint32 percent=7, message=8, Error error=9, WorkspaceCreate retry=10 }` ;
    `OperationStarted { op_id=1 }` ; `OperationProgress { op_id=1, phase=2, optional uint32 percent=3, message=4 }` ;
    `OperationResult { project_id=1, workspace_id=2, repeated string warnings=3, branch_kept=4, saved_branch=5,
    setup_skipped=6 }` ; `OperationDone { op_id=1, oneof outcome { OperationResult result=2; Error error=3 } }` ;
    `OperationCancel { op_id=1 }` ;
    `WorkspaceCreate { project_id=1, name=2, branch=3, existing_branch=4, base_ref=5, setup=6 (""|"run"|"skip"),
    approved_setup_hash=7, always_trust=8, parent_id=9, comment=10, activate=11 }` ;
    `WorkspaceCreatePreview { project_id=1, name=2, branch=3, existing_branch=4, base_ref=5 }` ;
    `SetupInfo { source=1 (""|"local"|"file"|"both"), file=2, script=3, hash=4, trusted=5, policy=6, file_error=7 }` ;
    `CreatePreview { name=1, branch=2, path=3, base_ref=4, SetupInfo setup=5 }` ;
    `RefSearch { project_id=1, query=2 }` ; `Ref { name=1, remote=2 (bool), is_default=3 }` ;
    `RefList { repeated Ref refs=1 }` ;
    `WorkspaceDeleteCheck { workspace_id=1 }` ; `DeleteCheck { mode=1 ("worktree"|"main"|"folder"), path=2,
    branch=3, dirty=4, repeated string dirty_files=5, live_terminals=6, archive_script=7, archive_hash=8,
    archive_trusted=9, archive_file=10 }` ;
    `WorkspaceDelete { workspace_id=1, force=2, ignore_archive_failure=3, approved_archive_hash=4 }` ;
    `BranchDelete { project_id=1, branch=2 }` ;
    `ProjectClone { url=1, parent=2, name=3, dry_run=4 }` ; `ClonePlan { name=1, path=2 }` ;
    `ProjectSettingsGet { project_id=1 }` ; `FileCommand { name=1, command=2 }` ;
    `ProjectSettings { base_ref=1, detected_base=2, local_setup=3, local_archive=4, setup_run_policy=5,
    command_source=6, setup_agent_startup_policy=7, file=8, file_error=9, file_setup=10, file_archive=11,
    repeated FileCommand commands=12, commands_hash=13, commands_trusted=14, detected_setup=15,
    detected_setup_source=16, setup_invite_dismissed=17, always_trusted=18 }` ;
    `ProjectSettingsSet { project_id=1, optional base_ref=2, optional local_setup=3, optional local_archive=4,
    optional setup_run_policy=5, optional command_source=6, optional setup_invite_dismissed=7 }` ;
    `HookTrust { project_id=1, file=2, kind=3 ("setup"|"archive"|"commands"), hash=4, always=5 }` ;
    `SetupRun { workspace_id=1, approved_hash=2 }`.
  - `project.proto` : `ProjectSnapshot.operations = 6` (`repeated Operation`, remplace le commentaire « J3c, à partir
    de 6 ») ; `Workspace.setup_state = 32` (`""`, `running`, `succeeded`, `failed`), `Workspace.setup_terminal_id =
    33` ; `Checkout.always_trusted = 11` (bool).
  - `daemon.proto` : `Request` 33 `operation_cancel`, 34 `workspace_create`, 35 `workspace_create_preview`,
    36 `ref_search`, 37 `workspace_delete_check`, 38 `workspace_delete`, 39 `branch_delete`, 40 `project_clone`,
    41 `project_settings_get`, 42 `project_settings_set`, 43 `hook_trust`, 44 `setup_run` ; `Response` 16
    `operation_started`, 17 `create_preview`, 18 `ref_list`, 19 `delete_check`, 20 `clone_plan`, 21
    `project_settings` ; `Event` 10 `operation_progress`, 11 `operation_done` ; commentaire des capacités de
    `HelloAck` complété.
  - `nyris-protocol` : `pub const CAP_WORKTREE: &str = "project.worktree.v1";` ; démon : dans `CAPABILITIES` ;
    runtime : annoncée dans le `Hello` à côté de `CAP_PROJECT`.
  - `0007_worktrees.sql` : `hook_trust(checkout_id TEXT NOT NULL REFERENCES checkouts(id) ON DELETE CASCADE, file
    TEXT NOT NULL, kind TEXT NOT NULL, hash TEXT NOT NULL, approved_at INTEGER NOT NULL, PRIMARY KEY (checkout_id,
    file, kind, hash))` ; `retired_names(checkout_id TEXT PRIMARY KEY REFERENCES checkouts(id) ON DELETE CASCADE,
    names_json TEXT NOT NULL DEFAULT '[]', exhausted_tiers INTEGER NOT NULL DEFAULT 0)` ; `ALTER TABLE checkouts ADD
    COLUMN always_trusted_at INTEGER` ; `ALTER TABLE workspaces ADD COLUMN setup_state TEXT NOT NULL DEFAULT ''` ;
    `ALTER TABLE workspaces ADD COLUMN setup_terminal_id TEXT`. Ajoutée à `MIGRATIONS`.
  - `db/projects.rs` : `CheckoutRow.always_trusted_at: Option<i64>`, `WorkspaceRow.{setup_state: String,
    setup_terminal_id: Option<String>}` (lus et écrits par les upserts existants, lus par `snapshot`). Les méthodes
    `Db` des tables nouvelles arrivent avec leur premier appelant (tâches 3, 7, 8).
  - **Règle anti-code-mort (C6)** : tout item `pub(crate)` ajouté par une tâche a un appelant hors test à la porte de
    cette tâche ; sinon il arrive avec son premier consommateur. Seule exception : `OpCtx` porte
    `#[allow(dead_code)] // ponytail: champs lus par les tâches 3, 5, 7` (pas un `cfg_attr`), retiré par la tâche 5.
  - `operations.rs` : `pub(crate) struct Operations` (dans `Projects`, construit par `Projects::new` sans changer sa
    signature) avec, en tâche 1, `list(&self) -> Vec<v1::Operation>` (dans l'instantané) et `cancel(&self, op_id:
    &str) -> Result<(), v1::Error>` (inconnue : `not_found`) ; `start` / `progress` / `done` / `cancel_all` arrivent en
    tâche 5. `pub(crate) struct OpCtx { pub projects: Arc<Projects>, pub terminals: Arc<Terminals>, pub writes:
    WriteGate, pub settings: PathBuf }`. Règle : une opération ne tient le `WriteGate` que pendant chaque écriture en
    base, jamais pendant git ou un script.
  - `Terminals::settings_path(&self) -> &Path` (le `settings.json` du démon, lu pour bâtir `OpCtx`) ;
    `server::close_workspaces` rendue `pub(crate)`.
  - `server.rs` : chaque requête 33–44 routée vers `create::start`, `create::preview`, `bases::search`,
    `delete::check`, `delete::start`, `delete::branch_delete`, `clone::start`, `config::settings_get`,
    `config::settings_set`, `trust::approve`, `runner::setup_run`, `Operations::cancel` — signatures
    `async fn(ctx: &OpCtx, req: v1::X) -> Result<v1::response::Kind, v1::Error>` ; les stubs (`_ctx, _req`) rendent
    `unknown_method` ; au démarrage, appel de `runner::watch_setups(ctx: OpCtx)` (stub vide) ; à l'arrêt, avant la
    fermeture de la base, `operations::shutdown(&ctx).await` (stub vide, rempli en tâche 5) ; requêtes 34, 38, 39, 40, 42, 43, 44 dans `mutates` ; `OperationProgress` / `OperationDone`
    dans `forwards` sous `CAP_WORKTREE`.
  - `Projects::snapshot` : `Workspace.setup_state` / `setup_terminal_id`, `Checkout.always_trusted`,
    `ProjectSnapshot.operations`.
  - runtime `Connection` (chacune `require(CAP_WORKTREE)`) : `operation_cancel(op_id)`,
    `workspace_create(req) -> String /* op_id */`, `workspace_create_preview(req) -> v1::CreatePreview`,
    `ref_search(project_id, query) -> Vec<v1::Ref>`, `workspace_delete_check(id) -> v1::DeleteCheck`,
    `workspace_delete(req) -> String`, `branch_delete(project_id, branch)`, `project_clone(req) ->
    Result<CloneReply, ClientError>` (`CloneReply::{Plan(v1::ClonePlan), Started(String)}`),
    `project_settings_get(project_id) -> v1::ProjectSettings`, `project_settings_set(req)`, `hook_trust(req)`,
    `setup_run(workspace_id, approved_hash)`.
  - `sidebar/card.rs` : `pub fn dot(ws: &v1::Workspace) -> Dot` lit `ws.setup_state` (`running` → `SetupRunning` ◐,
    `failed` → `SetupFailed` ✕, sinon vivacité) ; l'argument checkout disparaît, l'appel de `view.rs` suit.
- [ ] **Step 1 : tests rouges**
  - `db/projects.rs` : `migration_0007_applies_on_0006_base` (base `0006` avec un espace → après migration,
    `setup_state == ""`, `always_trusted_at == None`, tables `hook_trust` et `retired_names` vides).
  - `operations.rs` : `cancel_unknown_is_not_found` ; `snapshot_lists_no_operation` (`ProjectList` →
    `operations` vide).
  - `server.rs` : `hello_announces_worktree_cap` ; `worktree_requests_are_routed` (chaque requête 33–44 → réponse
    `unknown_method`, jamais une déconnexion).
  - `card.rs` : `dot_states` réécrit (setup `running` → ◐ même sans terminal, `failed` → ✕, `""` et un terminal →
    ●, `""` sans terminal → ○).
  - `client.rs` : `worktree_calls_need_capability` (démon sans la capacité → `ClientError` d'indisponibilité, aucun
    octet envoyé).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter (contrat, migration, registre, stubs) ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat des worktrees : opérations, migration 0007, setup par espace ».

### Task 2 : lecteur `nyris.yaml` / `orca.yaml`, scripts locaux, configuration effective

**Files :** Modify `crates/nyris-daemon/Cargo.toml` (`yaml-rust2 = "0.13.2"`, `toml = "1.2.3"`),
`crates/nyris-daemon/src/projects/config.rs` ; Test : `#[cfg(test)]` de `config.rs`.

**Interfaces :**
- Consumes : `Db::{checkouts, checkout_upsert}` (`hook_settings_json`), `OpCtx`.
- Produces :
  - `pub(crate) const MAX_FILE: usize = 256 * 1024; MAX_FIELD: usize = 64 * 1024; MAX_LIST: usize = 256;`
  - `pub(crate) struct RepoConfig { pub file: String /* "nyris.yaml"|"orca.yaml" */, pub setup: Option<String>,
    pub archive: Option<String>, pub setup_agent_startup_policy: Option<String>, pub default_tabs: Vec<Tab>,
    pub shared_directories: Vec<String>, pub commands: Vec<(String, String)> }` ; `Tab { title: Option<String>,
    command: Option<String> }`.
  - `pub(crate) fn parse(file: &str, text: &str) -> Result<RepoConfig, String>` : événements `yaml-rust2`
    (`Parser::new_from_str`) ; refusés avec message : alias, ancre (anchor_id ≠ 0), clé en double à n'importe quel
    niveau, fichier > 256 Kio, scalaire > 64 Kio, liste > 256 ; clés hors J3 ignorées sans erreur (`issueCommand`,
    `environmentRecipes`, `scripts.initialize`, `scripts.refresh`, `secrets`, `worktree.include`) ; `scripts.setup`
    et `scripts.archive` : chaîne ; `worktree.sharedDirectories` : liste de chaînes ; `commands` : liste de
    `{name, command}` (autres champs ignorés) ; `defaultTabs` : liste de `{title?, command?}`.
  - `pub(crate) fn read(root: &Path) -> Option<Result<RepoConfig, String>>` : `nyris.yaml` s'il existe, sinon
    `orca.yaml`, jamais les deux fusionnés ; aucun fichier → `None`.
  - `pub(crate) struct LocalHooks { setup, archive: String, setup_run_policy /* ask|run-by-default|skip-by-default,
    défaut run-by-default */, command_source /* local-only|shared-only|run-both, "" = local s'il existe sinon le
    fichier */, setup_agent_startup_policy, setup_invite_dismissed: bool }` lu depuis `hook_settings_json` (forme
    `RepoHookSettings` d'Orca : `{mode, setupRunPolicy, setupAgentStartupPolicy, commandSourcePolicy, scripts:
    {setup, archive}}`, plus la clé Nyris `setupInviteDismissed`) ; écriture qui garde les clés inconnues.
  - `pub(crate) enum ScriptSource { Local(String), File(String), Both(String, String), None }` ;
    `pub(crate) fn effective_setup(local: &LocalHooks, file: Option<&RepoConfig>) -> ScriptSource` (et
    `effective_archive`).
  - `pub(crate) fn suggest_setup(root: &Path) -> Option<(String /* script */, String /* source */)>` :
    `.conductor/settings.toml` + `.conductor/settings.local.toml` (clé par clé, `[scripts] setup`), sinon
    `conductor.json` (`scripts.setup`), source `conductor` ; sinon, avec `package.json` : champ `packageManager`
    (`pnpm@9` → `pnpm install`), sinon verrous `pnpm-lock.yaml` → `pnpm install`, `bun.lock`/`bun.lockb` → `bun
    install`, `yarn.lock` → `yarn install`, `package-lock.json`/`npm-shrinkwrap.json` → `npm install` ; plusieurs
    gestionnaires → `None` ; aucun verrou → `npm install` ; source `lockfile`.
  - `config::settings_get` / `settings_set` (stubs de la tâche 1) remplis : base (`checkouts.base_ref`, détectée par
    la tâche 4 : en attendant, chaîne vide), scripts locaux, politiques, fichier (nom, erreur, scripts, commandes),
    suggestion de setup, `setup_invite_dismissed`, `always_trusted`. `commands_hash` / `commands_trusted` : tâche 7.
- [ ] **Step 1 : tests rouges** (`config.rs`) : `parses_orca_keys` (fichier d'Orca complet → setup, archive,
  `sharedDirectories`, 2 `commands`, 2 `defaultTabs`) ; `rejects_alias_anchor_duplicate` (trois fichiers → `Err`
  dont le message nomme `alias`, `anchor`, `duplicate key`) ; `rejects_oversize` (257 Kio, champ de 65 Kio, liste de
  257) ; `nyris_yaml_wins_over_orca_yaml` (les deux présents → `file == "nyris.yaml"`, setup de `nyris.yaml`
  seulement) ; `block_scalar_kept_verbatim` (`setup: |` sur trois lignes → trois lignes) ;
  `effective_setup_matrix` (local seul, fichier seul, les deux avec `run-both`, `local-only`, `shared-only`, `""`) ;
  `hook_settings_roundtrip_keeps_unknown` (`{"mode":"auto","x":1}` → écrit → `x` gardé) ; `suggest_setup_cases`
  (Conductor TOML avec surcharge locale → script local ; `conductor.json` ; `pnpm-lock.yaml` → `pnpm install` ;
  `packageManager: "bun@1.1.0"` → `bun install` ; `yarn.lock` + `package-lock.json` → `None` ; `package.json` seul →
  `npm install` ; sans `package.json` → `None`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : lecteur nyris.yaml / orca.yaml et scripts locaux ».

### Task 3 : nommage, préfixe, collisions, noms retirés

**Files :** Modify `crates/nyris-daemon/src/projects/{naming.rs,creatures.rs,create.rs}`,
`crates/nyris-daemon/src/db/projects.rs` ; Test : `#[cfg(test)]` de `naming.rs`.

**Interfaces :**
- Consumes : `Db::{workspaces, checkouts}`, `git::git` (lecture de config, `check-ref-format`), `OpCtx.settings`.
- Produces :
  - `Db::retired(&self, checkout_id: &str) -> rusqlite::Result<(Vec<String>, u32)>`.
  - `create::preview` (stub de la tâche 1) rempli pour le nom, la branche et le chemin (`plan_name`) ; base et setup
    vides jusqu'aux tâches 4 et 7.
  - `creatures.rs` : `pub(crate) const CREATURES: &[&str]` = listes primaire puis secondaire d'Orca
    (`marine-creature-names-{primary,secondary}.ts`, 2 × ~275 noms, ordre et casse d'origine).
  - `naming.rs` :
    - `pub(crate) fn sanitize(input: &str, windows: bool) -> String` : marques combinantes en bord de segment
      retirées, tout hors `[\p{L}\p{M}\p{N}._-]` → `-` (`regex`), suites de `-` fusionnées, `..` → `.`, bords `.`/`-`
      retirés, puis sous Windows préfixe `_` si le radical (avant le premier `.`, espaces de fin ôtés) est `CON`,
      `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9` (casse ignorée). Les emoji deviennent `-` puis disparaissent ;
      chaîne vide possible.
    - `pub(crate) fn branch_segment(s: &str, windows: bool) -> String` = `sanitize` puis `-?.lock$` → `-lock`.
    - `pub(crate) fn pick_creature(used: &HashSet<String>, exhausted_tiers: u32, random: &mut dyn FnMut(usize) ->
      usize) -> String` : palier `exhausted_tiers + 1` ; au palier 1 le nom en minuscules, au palier n `nom-n` ;
      tirage uniforme parmi les libres du palier (`random(len)`), palier suivant si aucun. Le hasard de production :
      `uuid::Uuid::now_v7()` mélangé à un compteur (aucune dépendance).
    - `pub(crate) fn prefix_name(n: u32, prefix: &str) -> String` (`tache-1`, `tache-2`…).
    - `pub(crate) async fn branch_prefix(root: &Path, setting: &BranchPrefix, imported: Option<&str>) -> Option<String>`
      avec `enum BranchPrefix { GitUsername, Custom(String), None }` : `git config github.user`, puis
      `user.username`, puis `imported` (`git_username` de l'emplacement), puis `user.name` s'il passe
      `branch_segment` sans changer ; rien → `None`.
    - `pub(crate) struct Planned { pub display: String, pub dir: String, pub branch: String, pub path: PathBuf }` ;
      `pub(crate) fn plan_name(typed: &str, used: &HashSet<String>, retired: &[String], taken: &dyn Fn(&Path, &str) ->
      bool, root: &Path, repo: &str, prefix: Option<&str>, windows: bool) -> Result<Planned, v1::Error>` : nom tapé
      nettoyé (vide après nettoyage → créature, le nom affiché garde le texte tapé, emoji compris) ; chemin
      `<root>/<repo>/<dir>` ; branche `<prefix>/<dir>` ; collision de chemin (existe sur disque) ou de branche
      (`taken`) ou nom retiré → `-2`, `-3`… jusqu'à 100 essais, puis `invalid_name` ; chemin hors de `<root>/<repo>`
      après normalisation → `invalid_name`.
    - `pub(crate) fn validate_branch(root: &Path, b: &str) -> Result<(), v1::Error>` : pas de `-` en tête, `git
      check-ref-format --branch` → sinon `invalid_name`.
    - `pub(crate) fn workspaces_root(settings: &Path, checkout: &CheckoutRow, home: &Path) -> PathBuf` :
      `checkouts.worktree_root`, sinon `workspaces.dir` de `settings.json` (`~` développé avec `home`), sinon
      `<home>/nyris/workspaces`. Le seul endroit où `home` est résolu en production : `std::env::home_dir()`.
    - Réglages lus (`settings.json`, clé `workspaces`) : `naming` (`creatures` défaut | `prefix`), `naming_prefix`,
      `branch_prefix` (`git-username` défaut | `custom` | `none`), `branch_prefix_custom`, `dir`,
      `refresh_base_on_create`, `confirm_delete` (lu par l'app). `pub(crate) fn workspace_settings(settings: &Path) ->
      WorkspaceSettings`.
  - Noms retirés : pas de compactage en J3c (`exhausted_tiers` lu, jamais incrémenté ; `ponytail:` noté, 550 noms par
    palier).
- [ ] **Step 1 : tests rouges** (`naming.rs`) : `sanitize_cases` (`"Fix login 🚀"` → `"Fix-login"`, `"a..b"` →
  `"a.b"`, `"--x--"` → `"x"`, `"é"` gardé, `"🚀"` → `""`, `"con"` → `"_con"` si windows et `"con"` sinon,
  `"aux.txt"` → `"_aux.txt"` si windows) ; `branch_lock_suffix` (`"wip.lock"` → `"wip-lock"`) ;
  `creature_pick_skips_used_and_tiers` (tous les noms du palier 1 utilisés → résultat finit par `-2` ;
  `exhausted_tiers = 2` → palier 3 ; `random` constant 0 → le premier libre de `CREATURES` en minuscules) ;
  `plan_collisions_and_retired` (dossier `nautilus` existant, `nautilus-2` retiré → `nautilus-3`, branche
  `evan/nautilus-3`) ; `plan_gives_up_after_100` ; `plan_rejects_escape` (racine de dépôt `..` → `invalid_name`) ;
  `emoji_only_name_falls_back_to_creature` (affiché `🚀`, dossier = une créature) ; `prefix_naming` (`naming =
  prefix`, `tache` → `tache-1` puis `tache-2` si pris) ; `branch_prefix_order` (dépôt temporaire, `HOME` temporaire :
  `github.user` gagne ; sans lui `user.username` ; sans lui l'importé ; `user.name = "Evan P"` → `None`) ;
  `workspaces_root_order` (`worktree_root` > `workspaces.dir` (`~/x` → `<home>/x`) > `<home>/nyris/workspaces`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : noms d'espace, créatures marines, préfixe de branche ».

### Task 4 : bases (détection, défaut, recherche)

**Files :** Modify `crates/nyris-daemon/src/projects/{bases.rs,config.rs,create.rs}` ; Test : `#[cfg(test)]` de
`bases.rs`.

**Interfaces :**
- Consumes : `git::git`, `Db::checkouts`.
- Produces :
  - `bases.rs` :
    - `pub(crate) async fn detect(root: &Path) -> String` : cible de `refs/remotes/origin/HEAD`, puis `origin/main`,
      `origin/master`, `main`, `master` s'ils existent ; sans distant, `init.defaultBranch` si la branche existe,
      sinon la branche de HEAD ; cache de 5 min par racine (`Mutex<HashMap<PathBuf, (Instant, String)>>`).
    - `pub(crate) async fn resolve(root: &Path, explicit: &str, checkout_base: Option<&str>) -> Result<String,
      v1::Error>` : explicite (doit exister → sinon `invalid_argument`), sinon `checkouts.base_ref` s'il résout
      encore, sinon `detect`.
    - `bases::search` (stub de la tâche 1) : `query` taillée, `*?[]\` retirés, minuscules ; branches locales et
      distantes (`for-each-ref refs/heads refs/remotes`), `<distant>/HEAD` exclu, sous-chaîne, 25 résultats au plus,
      `is_default` sur la base détectée.
  - `config::settings_get` remplit `detected_base` ; `create::preview` remplit `base_ref` (`resolve`).
- [ ] **Step 1 : tests rouges** (`bases.rs`) : `detect_order` (clone local d'un dépôt d'origine : `origin/HEAD` →
  `origin/main` ; sans `origin/HEAD` mais `origin/master` → lui ; sans distant, `init.defaultBranch = trunk` et
  branche `trunk` → `trunk` ; sinon branche de HEAD) ; `stale_checkout_base_falls_back` (`base_ref = "gone"` → base
  détectée) ; `search_limits_and_filters` (30 branches → 25 ; `"Fe*at"` → cherche `feat` ; `origin/HEAD` absent des
  résultats ; un résultat `is_default`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : bases des worktrees ».

### Task 7 : confiance, import des confiances d'Orca, lanceur de setup

**Files :** Modify `crates/nyris-daemon/src/projects/{trust.rs,runner.rs,orca_import.rs,config.rs,create.rs}`,
`crates/nyris-daemon/src/db/projects.rs` ; Test :
`#[cfg(test)]` de `trust.rs`, `runner.rs`, `orca_import.rs` ; `crates/nyris-daemon/tests/worktrees.rs` (créé ici,
harnais `Home` avec `HOME`/`USERPROFILE` temporaires).

**Interfaces :**
- Consumes : `RepoConfig`, `effective_setup`, `Terminals::{create, events, list}`, `OpCtx`.
- Produces :
  - `Db::trust_hashes(&self, checkout_id: &str, file: &str, kind: &str) -> rusqlite::Result<Vec<String>>` (plus
    récent d'abord) ; `trust_add(&self, checkout_id, file, kind, hash: &str, at: i64) -> rusqlite::Result<()>` (garde
    les 20 plus récents par `(checkout_id, file, kind)`, `ON CONFLICT DO UPDATE`) ; `set_always_trusted(&self,
    checkout_id: &str, at: Option<i64>)` ; `workspace_set_setup(&self, id: &str, state: &str, terminal_id:
    Option<&str>)`.
  - `create::preview` remplit `SetupInfo` (checkout **principal** : source, fichier, script, empreinte, `trusted`,
    politique, erreur du fichier).
  - `trust.rs` :
    - `pub(crate) fn setup_content(setup: Option<&str>, tabs: &[Tab]) -> String` : `[setup.trim()]` puis, pour chaque
      onglet d'indice `i` (à partir de 0) ayant une commande, `"# defaultTabs[{i+1}]"` + `" {titre}"` si titre +
      `"\n"` + `command.trim()` ; entrées vides ôtées ; jointes par `"\n\n"` (formule d'Orca, index **1-based**).
    - `pub(crate) fn archive_content(archive: &str) -> String` = `archive.trim()`.
    - `pub(crate) fn commands_content(cmds: &[(String, String)]) -> String` : `"# commands[{i+1}] {name}\n{command.trim()}"`
      joints par `"\n\n"` (forme Nyris, Orca n'en a pas).
    - `pub(crate) fn hash(content: &str) -> String` = sha256 de `content.trim()`, hexadécimal minuscule.
    - `pub(crate) fn is_trusted(db: &Db, checkout_id: &str, file: &str, kind: &str, hash: &str) -> bool` :
      `always_trusted_at` posé, ou `hash` parmi les 20 de `(checkout, file, kind)`.
    - `trust::approve` (stub) : `HookTrust` → `trust_add` (et `set_always_trusted(now)` si `always`).
    - `commands_hash` / `commands_trusted` ajoutés à `config::settings_get`.
  - `orca_import.rs` : `ui.trustedOrcaHooks` lu (`{repoId: {all?: {approvedAt}, setup|archive|commands?:
    {contentHash, approvedAt, previousContentHashes?}}}`) ; pour chaque dépôt importé : chaque empreinte (dernière
    puis précédentes, ≤ 128 caractères, 20 au plus) → `hook_trust(checkout, "orca.yaml", kind, hash, approvedAt)` ;
    `all` présent et identifiant de dépôt sur un seul hôte → `always_trusted_at = all.approvedAt`. En ajout seul :
    une confiance déjà présente n'est pas réécrite (règle de relance de J3a).
  - `runner.rs` :
    - `pub(crate) fn runner_text(script: &str, title: &str, windows: bool) -> String` : POSIX
      `"#!/usr/bin/env bash\nset -e\n"`, puis `printf '\033]0;%s\007' '<title>'` (titre du terminal par OSC 0 :
      `TerminalCreate` n'a pas de titre et le contrat ne bouge pas ; l'empreinte couvre le script, pas le lanceur), puis
      `set <options>` si le script commence par un shebang qui en porte, puis le corps (CRLF → LF) et `"\n"` ;
      Windows : `.cmd` d'Orca (`@echo off`, `setlocal EnableExtensions DisableDelayedExpansion`, `call` devant chaque
      ligne de commande, `exit /b %errorlevel%`, fins `\r\n`, `title <title>` en tête).
    - `pub(crate) async fn write_runner(worktree: &Path, script: &str) -> Result<PathBuf, v1::Error>` : chemin
      `git rev-parse --git-path nyris/setup-runner.sh` (`.cmd` sous Windows), jamais dans l'arbre de travail, mode 0755.
    - `pub(crate) fn setup_env(root: &Path, worktree: &Path, name: &str, workspace_id: &str) -> Vec<(String, String)>` :
      `NYRIS_ROOT_PATH`, `NYRIS_WORKTREE_PATH`, `NYRIS_WORKSPACE_NAME`, `NYRIS_WORKSPACE_ID`, `ORCA_ROOT_PATH`,
      `ORCA_WORKTREE_PATH`, `ORCA_WORKSPACE_NAME`, `ORCA_WORKSPACE_ID`, `ORCA_WORKTREE_ID`, `CONDUCTOR_ROOT_PATH`,
      `CONDUCTOR_WORKSPACE_PATH`, `CONDUCTOR_WORKSPACE_NAME` ; nom = basename du dossier.
    - `pub(crate) async fn start_setup(ctx: &OpCtx, ws: &WorkspaceRow, script: &str) -> Result<String /* terminal */,
      v1::Error>` : lanceur écrit, `Terminals::create { cwd: worktree, argv: ["bash", runner] (Windows : ["cmd", "/c",
      runner]), env: setup_env, workspace_id }`, titre « Setup » (par le lanceur) ; `workspace_set_setup(id, "running", Some(term))`.
    - `pub(crate) fn watch_setups(ctx: OpCtx)` : tâche lancée au démarrage ; sur `TerminalExited { terminal_id, code }`
      d'un `setup_terminal_id` : `code == Some(0)` → `succeeded`, sinon `failed` ; `ProjectsChanged`. Au démarrage,
      chaque espace `running` : terminal vivant → suivi ; fini ou inconnu → `failed`, par
      `pub(crate) fn reconcile(db: &Db, live: &HashSet<String>) -> rusqlite::Result<usize>`.
    - `runner::setup_run` (stub) : `SetupRun { workspace_id, approved_hash }` : script effectif relu depuis le
      worktree ; script de fichier non approuvé et `approved_hash` différent de son empreinte →
      `setup_trust_mismatch` ; égal → `trust_add` puis `start_setup` ; terminal Setup précédent fini → remplacé
      (« Relancer le setup »), encore vivant → `conflict`.
- [ ] **Step 1 : tests rouges**
  - `db/projects.rs` : `trust_keeps_twenty_newest` (22 `trust_add` → 20 lignes, les deux plus anciennes absentes,
    ordre plus récent d'abord).
  - `trust.rs` : `orca_setup_hash_vector` (setup `"  pnpm install\n"`, onglets `[{title: "Dev", command: " pnpm dev "},
    {command: ""}, {command: "make"}]` → contenu exact `"pnpm install\n\n# defaultTabs[1] Dev\npnpm dev\n\n#
    defaultTabs[3]\nmake"` et l'empreinte sha256 attendue écrite en dur dans le test, calculée une fois par
    `printf '%s' … | shasum -a 256` ; vérifié dans `orca-hook-setup-config.ts` : l'indice est la position d'origine
    de l'onglet, `map` avant `filter`, un onglet sans commande ne laisse aucune entrée ; Orca ne livre aucun vecteur
    littéral à `aa011193`) ; `archive_and_commands_content` ; `trusted_by_hash_or_always` ;
    `file_rename_asks_again` (approuvé pour `orca.yaml`, lu dans `nyris.yaml` → non approuvé).
  - `orca_import.rs` (profil synthétique du test, jamais le réel) : `imports_orca_trust` (dépôt à 2 empreintes de setup
    et une d'archive → 3 lignes `hook_trust` `file = "orca.yaml"` ; `all` sur un hôte → `always_trusted_at` posé ;
    même `repoId` sur deux hôtes → `all` ignoré) ; `reimport_keeps_existing_trust`.
  - `runner.rs` : `setup_state_reconciled_at_startup` (`reconcile` : espace `running` au terminal inconnu → `failed`,
    au terminal vivant → inchangé) ; `runner_text_posix_and_cmd` (les deux formes, sur les trois OS ; `#!/bin/bash -eu` → ligne `set -eu` ;
    CRLF → LF) ; `env_has_all_aliases` (12 clés).
  - `tests/worktrees.rs` (`#[cfg(unix)]`) : `setup_runs_in_background_terminal` (`TerminalList` : le terminal Setup a
    `workspace_id` de l'espace et `background == true` ; le script écrit `$ORCA_WORKSPACE_NAME` et
    `$CONDUCTOR_ROOT_PATH` dans un fichier, valeurs attendues) ; `setup_failure_marks_failed` (`exit 3` → `failed`) ;
    `setup_interrupted_marks_failed` (terminal tué → `failed`) ; `rerun_setup_replaces_finished_terminal`.
    L'espace de ces tests vient d'un `git worktree add` fait par le test puis découvert (J3a), le setup lancé par
    `SetupRun` avec l'empreinte approuvée : le pipeline n'existe pas encore.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : confiance des scripts, import d'Orca, lanceur de setup ».

### Task 5 : pipeline de création

**Files :** Modify `crates/nyris-daemon/src/projects/{create.rs,operations.rs,bases.rs,git.rs}`,
`crates/nyris-daemon/tests/worktrees.rs` ; Test : `#[cfg(test)]` de `create.rs`, `operations.rs`, `git.rs`,
`bases.rs`, `tests/worktrees.rs`.

**Interfaces :**
- Consumes : tâches 2, 3, 4, 7 ; `git::{git, write_lock}`, `add::write_root` (règle d'adoption),
  `Db::{workspace_upsert, retired}`.
- Produces :
  - `git.rs` : `Mode::Long` = écriture sans délai : prend `write_lock` lui-même comme `Mode::Write`,
    `kill_on_drop(true)` (abandonner le futur tue git), mêmes variables et `--`. Aucun appel existant ne change de
    mode. Le verrou d'opération par emplacement (ci-dessous) n'entoure jamais un second `write_lock`.
  - `operations.rs` : `pub(crate) struct OpHandle { pub op_id: String, … }` ; `Operations::start(&self, kind: &str,
    project_id: &str, label: &str, retry: Option<v1::WorkspaceCreate>) -> OpHandle` ; `OpHandle::progress(&self,
    phase: &str, percent: Option<u32>, message: &str)` ; `OpHandle::cancelled(&self)` (futur du jeton) ;
    `OpHandle::done(self, outcome: Result<v1::OperationResult, v1::Error>)` (succès : retirée de la liste ; échec :
    gardée avec `error` jusqu'à `OperationCancel`, qui vaut « Fermer ») ; `cancel` étendu (en cours : jeton annulé,
    fin en `cancelled` ; échouée : retirée) ; `operations::shutdown` rempli (`cancel_all` puis attente, 5 s au plus) ;
    chaque changement publie l'événement et `ProjectsChanged`. `#[allow(dead_code)]` d'`OpCtx` retiré.
  - `bases.rs` : `pub(crate) enum Refresh { Updated, SkippedDirtyWorktree, SkippedNotFastForward, SkippedError }` ;
    `pub(crate) async fn refresh(root: &Path, base: &str) -> Refresh` (seulement si
    `workspaces.refresh_base_on_create` ; base `<r>/<b>` : avance rapide de la branche locale `<b>` — `merge
    --ff-only` si elle est extraite et l'arbre propre, sinon `update-ref` si ancêtre ; jamais d'erreur rendue) ;
    `pub(crate) async fn fetch_base(root: &Path, base: &str) -> Result<(), String>` (`git fetch <r> <b>` en mode long
    sous `tokio::time::timeout` de 60 s ; échec → avertissement, la création continue sur la ref locale).
  - `create::start` (stub) : vérifications synchrones puis `OperationStarted` :
    1. projet `kind = folder` → espace dossier de plus au même chemin (ligne `kind = folder`, `origin = nyris`), fini
       sans git ;
    2. politique de setup : script de fichier non approuvé, `setup == ""`, politique ≠ `skip-by-default`, aucune
       `approved_setup_hash` → `setup_decision_required` **avant tout git** ; politique `ask` et `setup == ""` → idem ;
    3. tâche lancée, sérialisée par emplacement (`Mutex` par `checkout_id`, distinct de `write_lock`) :
       « Préparation » (base, nom, branche, chemin) → « Récupération de la base » (`fetch_base`, `refresh`) →
       « Création » (`git worktree add --no-track -b <branche> <chemin> <base>` en mode long ; `existing_branch` :
       `git worktree add <chemin> <branche>` et `preserve_branch = true` ; puis `git config --local branch.<b>.base
       <base>` et `push.autoSetupRemote true` s'il manque à toute portée) → (fichiers partagés : tâche 6) → métadonnées (`origin = nyris`, `instance_id` neuf, `base_ref`, `parent_id`, `comment`,
       `manual_order` en tête ; ligne de la veille adoptée par `pub(crate) fn write_metadata(db: &Db, row: WorkspaceRow)
       -> rusqlite::Result<String>`) → « Setup » : config relue **dans le nouveau worktree** ;
       empreinte ≠ approuvée → setup sauté, `setup_skipped = "setup_trust_mismatch"` ; sinon `start_setup` si
       `setup = run` ou politique `run-by-default` ; `approved_setup_hash` + `always_trust` → `trust_add` /
       `set_always_trusted` ;
    4. `OperationDone` dès le setup **lancé** (la carte porte ensuite ◐) ; `activate` → `WorkspaceActivate` interne ;
    5. échec ou annulation après `worktree add` : `git worktree remove --force` et `git branch -D` de ce qui a été
       créé, ligne effacée ; annulation → erreur `cancelled`.
  - Codes nouveaux : `setup_decision_required`, `branch_exists` (`existing_branch` déjà extraite ailleurs, ou `branch`
    explicite existante), `setup_trust_mismatch` (dans `OperationResult.setup_skipped`), `cancelled`.
- [ ] **Step 1 : tests rouges** (`tests/worktrees.rs`, `HOME` et `workspaces.dir` temporaires, sauf mention)
  - Faux `git` des tests d'annulation (`#[cfg(unix)]`) : script qui fait `exec sleep 30` pour `worktree add` (ou
    `clone`) et `exec <vrai git> "$@"` sinon ; installé par `git::set_env` (PATH du test en tête) dans les tests du
    crate, par le `PATH` du démon de test dans `tests/` — jamais le `PATH` du processus de test.
  - `git.rs` `long_mode_dropped_kills_git` (futur abandonné après 200 ms → le PID du `sleep` disparu sous 2 s) ;
    `operations.rs` `failed_operation_stays_until_dismissed` (`done(Err(git_failed))` → `list()` la garde avec
    `error.code == "git_failed"` ; `cancel` → liste vide) et `done_publishes_once` ; `bases.rs` `refresh_statuses`
    (`updated` sur avance rapide ; `skipped_dirty_worktree` avec un fichier modifié ; `skipped_not_fast_forward` sur
    divergence ; distant injoignable → `skipped_error`).
  - `operation_events_need_worktree_cap` (client avec `project.v1` sans `project.worktree.v1` : aucun
    `OperationProgress` pendant une création ; avec : reçus).
  - `create_basic` (projet sans fichier, nom vide → créature ; dossier `<dir>/<dépôt>/<créature>` ; branche
    `<préfixe>/<créature>` ; `git config branch.<b>.base` = base ; `OperationProgress` reçus dans l'ordre
    `Préparation`, `Récupération de la base`, `Création`, `Setup` ; carte `origin == "nyris"` en tête) ;
  - `create_without_remote` et `create_with_remote` (base `origin/main` ; `push.autoSetupRemote` posé) ;
  - `name_and_branch_collision` (dossier et branche `nautilus` existants → `nautilus-2`) ;
  - `existing_branch_preserved` (onglet Branche → `preserve_branch == true`, pas de `-b`) ;
  - `setup_decision_required_before_git` (fichier non approuvé, aucune décision → erreur synchrone, `git worktree
    list` inchangé, aucun dossier) ;
  - `changed_setup_in_branch_is_skipped` (approuvé sur `main`, la base porte un autre `orca.yaml` →
    `setup_skipped == "setup_trust_mismatch"`, aucun terminal Setup) ;
  - `approved_orca_setup_runs_without_prompt` (confiance importée d'un profil synthétique, `orca.yaml` identique →
    pas d'erreur, terminal Setup lancé) ;
  - `create.rs` `#[cfg(test)]` : `create_adopts_row_inserted_by_watcher` (ligne `external` insérée au chemin, puis
    `write_metadata` → une seule ligne, `origin == "nyris"`, même `id`) ;
  - `cancel_during_add_leaves_nothing` (`#[cfg(unix)]`, `git` lent simulé pour `worktree add`) ;
  - `failed_operation_listed_for_retry` (base inexistante → `OperationDone` en erreur, `ProjectSnapshot.operations`
    garde l'opération avec `retry` rempli) ;
  - `folder_project_adds_folder_workspace` ; `shutdown_cancels_running_creation` (arrêt du démon pendant un add lent
    → arrêt sous 10 s, rien laissé).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : création de worktree en opération annulable ».

### Task 6 : dossiers partagés et `.worktreeinclude`

**Files :** Modify `crates/nyris-daemon/src/projects/{shared_files.rs,create.rs}` (une étape du pipeline) ; Test :
`#[cfg(test)]` de `shared_files.rs`, `tests/worktrees.rs`.

**Interfaces :**
- Consumes : `RepoConfig.shared_directories` (du checkout **principal**), `git::git` (`check-ignore`).
- Produces :
  - `pub(crate) fn safe_relative(p: &str) -> Option<String>` : `\` → `/`, `./` de tête et `/` de fin retirés ; refusés :
    absolu, lettre de lecteur, `..`, `.`, vide, `.git` ; `pub(crate) fn shared_dirs(list: &[String]) -> Vec<String>`
    (100 premiers sûrs, doublons ôtés).
  - `pub(crate) async fn link_shared(primary: &Path, worktree: &Path, dirs: &[String]) -> Vec<String>` (avertissements)
    : lien symbolique (jonction sous Windows) seulement si la source est un dossier existant ignoré par git et que la
    cible n'existe pas.
  - `pub(crate) struct Budget { pub bytes: u64, pub entries: u64 }` ; `pub(crate) const BUDGET: Budget = Budget {
    bytes: 2 << 30, entries: 50_000 };`
  - `pub(crate) fn include_entries(text: &str) -> Vec<String>` : fichier ≤ 256 Kio, 1000 entrées au plus, une ligne =
    un chemin littéral, `#` commentaire, lignes avec `!`, `*` ou `?` sautées, `safe_relative` appliqué.
  - `pub(crate) async fn copy_includes(primary: &Path, worktree: &Path, budget: Budget) -> Vec<String>` : chaque
    entrée existante et ignorée par git est copiée — macOS même volume : `cp -c -R -n` (clone APFS) ; sinon copie
    récursive Rust qui n'écrase jamais (`create_new`) ; budget dépassé → arrêt, avertissement ; tout échec non bloquant.
  - `create.rs` : après « Création », `link_shared` puis `copy_includes(BUDGET)` ; avertissements dans
    `OperationResult.warnings`.
- [ ] **Step 1 : tests rouges** : `safe_relative_cases` (`"./node_modules/"` → `node_modules`, `"a\\b"` → `a/b`,
  `"/etc"`, `"C:\\x"`, `"../x"`, `"."`, `""`, `".git"` → `None`) ; `links_only_ignored_dirs` (`node_modules` ignoré →
  lien ; `src` suivi par git → avertissement, pas de lien ; cible existante → gardée) ; `include_parsing` (commentaire,
  `!x`, `*.env` sautés ; 1001 lignes → 1000) ; `copy_never_overwrites` (`.env` déjà présent dans le worktree → contenu
  inchangé) ; `copy_respects_budget` (budget `{bytes: 10, entries: 50_000}` → avertissement, copie arrêtée ; `{bytes:
  2 << 30, entries: 2}` → 2 entrées) ; `copy_skips_tracked` (fichier suivi listé → non copié) ;
  `tests/worktrees.rs` `create_links_and_copies` (`node_modules` partagé → lien dans le nouveau worktree ; `.env`
  listé dans `.worktreeinclude` → copié ; un dossier non ignoré → avertissement dans `OperationResult.warnings`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : dossiers partagés et .worktreeinclude ».

### Task 8 : suppression

**Files :** Modify `crates/nyris-daemon/src/projects/{delete.rs,runner.rs}`, `crates/nyris-daemon/src/db/projects.rs`,
`crates/nyris-daemon/tests/worktrees.rs` ; Test : `tests/worktrees.rs`, `#[cfg(test)]` de `delete.rs`, `runner.rs`.

**Interfaces :**
- Consumes : `runner::{runner_text, write_runner, setup_env}`, `server::close_workspaces`, `Terminals::{create,
  events, kill, scrollback, live_by_workspace}`, `Db::workspace_delete`, disposition `ws:<id>`.
- Produces :
  - `Db::retire(&self, checkout_id: &str, name: &str) -> rusqlite::Result<()>` (idempotent).
  - `runner.rs` : `pub(crate) async fn run_archive(ctx: &OpCtx, ws: &WorkspaceRow, script: &str, timeout: Duration) ->
    Result<(), String /* dernières 40 lignes */>` : lanceur `nyris/archive-runner.sh`, titre « Archive », terminal
    d'espace, attente de `TerminalExited` ; délai → `Terminals::kill` (groupe de processus puis SIGKILL à 2 s) et
    `Err("timeout …")` ; code ≠ 0 → `Err(sortie)` lue par `scrollback`. `pub(crate) const ARCHIVE_TIMEOUT: Duration =
    Duration::from_secs(120);`
  - `delete::check` (stub) : `DeleteCheck` : `mode` (`main` pour le checkout principal, `folder`, sinon `worktree`) ;
    `git status --porcelain -z` → `dirty`, `dirty_files` (50 au plus) ; `live_terminals` ; script d'archive effectif
    (local ou fichier du **checkout principal**) avec empreinte et confiance.
  - `delete::start` (stub) : `main`/`folder` → `invalid_argument` (l'app retire ou oublie, menus de J3b) ; sale sans
    `force` → `dirty_worktree` synchrone ; sinon `OperationStarted`, puis :
    1. archive : script local, ou de fichier approuvé, ou `approved_archive_hash` égal à son empreinte (→ `trust_add`)
       → `run_archive(ARCHIVE_TIMEOUT)` ; échec sans `ignore_archive_failure` → `archive_hook_failed` avec la sortie
       dans le message ; script de fichier non approuvé et non approuvé ici → sauté, avertissement
       `archive_untrusted` ;
    2. terminaux fermés (`close_workspaces`), `git worktree remove [--force]`, ligne et disposition `ws:<id>` effacées
       dans la même transaction, enfants remontés à la racine (`parent_id` vidé) ;
    3. branche : HEAD détachée portant des commits absents de toute branche → `git branch nyris/sauvegarde-<nom>
       <sha>`, `saved_branch` ; sinon branche supprimée si `merge-base --is-ancestor <b> <base>` et `<b>` n'est pas la
       branche par défaut, sinon `branch_kept = <b>` ; `preserve_branch` → toujours gardée ;
    4. nom de dossier retiré (`retire`) si l'espace avait été nommé par Nyris.
  - `delete::branch_delete` (stub) : `git branch -D <b>` sous `write_lock` ; branche extraite ailleurs → `conflict`.
- [ ] **Step 1 : tests rouges** : `db/projects.rs` `retire_is_idempotent` ; `archive_timeout_kills_group`
  (`#[cfg(unix)]`, délai de test 1 s, script `sleep 60 & sleep 60` → `Err` contenant `timeout`, aucun `sleep`
  survivant sous 5 s) ; `dirty_refused_without_force` (`dirty_worktree`, fichier listé dans `DeleteCheck`) ;
  `force_removes_dirty` ; `merged_branch_deleted` ; `unmerged_branch_kept` (`branch_kept` rempli, branche présente) ;
  `detached_commits_saved` (`saved_branch` commence par `nyris/sauvegarde-`, le commit y est) ;
  `archive_failure_blocks` (`exit 1` → `archive_hook_failed`, worktree présent ; relance avec
  `ignore_archive_failure` → supprimé) ; `untrusted_archive_skipped` (fichier non approuvé → script non exécuté,
  avertissement, worktree supprimé) ; `approved_archive_runs` (`approved_archive_hash` correct → marqueur écrit par
  le script) ; `delete_leaves_no_gone_card` (après `OperationDone`, attendre une relecture de la veille : aucun espace
  `gone_at` au chemin) ; `children_lifted_to_root` ; `name_retired_after_delete` (création suivante sans nom ne
  reprend pas la créature) ; `terminals_closed_on_delete` (terminal vivant de l'espace → `TerminalExited`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : suppression de worktree, archive et branches ».

### Task 9 : clonage

**Files :** Modify `crates/nyris-daemon/src/projects/{clone.rs,git.rs}`, `crates/nyris-daemon/tests/worktrees.rs` ; Test :
`#[cfg(test)]` de `clone.rs`, `tests/worktrees.rs`.

**Interfaces :**
- Consumes : `git::Mode::Long`, `add::register(.., "cloned")`, `add::known`, `Operations`.
- Produces :
  - `git.rs` : `pub(crate) async fn git_progress(cwd, args, operands, on_line: impl FnMut(&str)) -> Result<String,
    v1::Error>` (mode long ; lit stderr par morceaux coupés sur `\r` et `\n`, pour `--progress`).
  - `pub(crate) fn name_from_url(url: &str) -> Option<String>` : dernier segment, `.git` ôté, forme scp
    (`git@host:org/repo.git`) comprise, `sanitize` appliqué.
  - `pub(crate) fn pick_target(parent: &Path, name: &str) -> Option<PathBuf>` : `<parent>/<nom>` s'il est libre (absent
    ou dossier vide), sinon `<nom>-2`…`<nom>-21`, sinon `None` → `target_not_empty`.
  - `pub(crate) fn parse_progress(line: &str) -> Option<(String, u32)>` (`Receiving objects:  42% (…)` → `("Réception",
    42)` ; `Resolving deltas` → « Résolution » ; `Counting objects` → « Comptage »).
  - `clone::start` (stub) : `dry_run` → `ClonePlan` ; projet déjà déclaré au même chemin et de même `origin` → résultat
    immédiat avec son id ; sinon `OperationStarted`, `git clone --progress -- <url> <cible>` en mode long, phases et
    pourcentages, puis `register` ; échec ou annulation : dossier retiré seulement si nous l'avons créé et que son
    identité n'a pas changé (Unix : `(dev, ino)` ; ailleurs : date de création + absence de fichier hors `.git`
    étranger au clone).
- [ ] **Step 1 : tests rouges** : `name_from_url_cases` (`https://x/org/repo.git` → `repo`, `git@github.com:org/My
  Repo.git` → `My-Repo`, `file:///tmp/a/` → `a`, `""` → `None`) ; `target_suggestions` (`repo` et `repo-2` pris →
  `repo-3` ; 21 pris → `None`) ; `progress_lines` ; `clone_local_repo` (URL `file://` d'un dépôt temporaire → projet
  `setup_method == "cloned"`, `OperationDone` avec `project_id`) ; `clone_failure_cleans_own_dir` (URL invalide →
  dossier absent) ; `clone_never_removes_foreign_dir` (dossier vide préexistant choisi comme cible, échec → dossier
  toujours là) ; `cancel_clone_cleans` (`#[cfg(unix)]`, `git` lent simulé) ; `clone_known_returns_existing`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : clonage d'un dépôt en opération ».

### Task 10 : app — dialogue « Nouvel espace » et lignes en attente

**Files :** Create `crates/nyris-app/src/sidebar/{new_workspace.rs,pending.rs}` ; Modify
`crates/nyris-app/src/sidebar/{mod.rs,model.rs,plan.rs,view.rs}`, `crates/nyris-app/src/{shell.rs,commands.rs}`,
`crates/nyris-app/src/keymap/defaults.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `Connection::{workspace_create_preview, workspace_create, ref_search, operation_cancel}`,
  `ProjectsModel::{snapshot, supported, unavailable, set_snapshot}`, `Shell::{activate_workspace, current_space}`,
  `menu::target`, `error_text`, gpui-kit `Dialog`, `Input`.
- Produces :
  - `commands.rs` : `NewWorkspace` « Nouvel espace » (catégorie « Projets ») ; `keymap/defaults.rs` : `cmd-n` /
    `ctrl-shift-n` global, lignes `SPEC`.
  - `new_workspace.rs` : `pub fn open(project_id: Option<String>, window: &mut Window, cx: &mut App)` ; dialogue
    « Nouvel espace » : « Projet » (liste filtrable, projet de l'espace courant par défaut ; projets sans emplacement
    local exclus) ; onglets « Nom » (champ, placeholder = nom proposé par `workspace_create_preview`) et « Branche »
    (recherche `ref_search`) ; « Partir de » (base, recherche, 25 résultats, défaut marqué « par défaut ») ;
    « Avancé » replié : « Branche » explicite, « Lancer le setup » (case, d'après `SetupInfo.policy`), « Parent »,
    « Note » ; case « Créer d'autres » (le dialogue reste ouvert, champ vidé) ; boutons « Annuler » / « Créer » ;
    ⌘Entrée (`PressEnter { secondary: true }`) crée, Échap ferme. Aperçu relu 150 ms après la dernière frappe.
    `pub fn request(&self) -> v1::WorkspaceCreate` (pure, testée) ; l'envoi réel est testé en tâche 13.
    `setup_decision_required` ou `SetupInfo.trusted == false` avec un setup de fichier : en tâche 10, message dans le
    dialogue « Script de setup non approuvé » et « Créer » sans setup seulement ; la tâche 11 remplace ce message
    par l'appel de `trust::prompt`.
  - `pending.rs` : `pub fn pending_rows(ops: &[v1::Operation]) -> Vec<Row>` ; `plan.rs` : `Row::Pending { op_id,
    project_id, label, phase, percent, error }` placée en tête de son projet ; vue : libellé, phase (« Préparation »,
    « Récupération de la base », « Création », « Setup »), barre de progression ambre si `percent`, bouton
    « Annuler » ; en échec : message `error_text`, « Réessayer » (renvoie `retry` puis ferme l'ancienne) et « Fermer »
    (`operation_cancel`).
  - En-tête « PROJETS » : bouton « + » (`sidebar-new`, a11y « Nouvel espace ») à côté de ⊕ ; ⌘N et « + » ouvrent le
    dialogue, ou `unavailable` sans `CAP_WORKTREE` ; rien si `window.has_active_dialog(cx)`.
  - Activation à la fin : sur `OperationDone` d'un `op_id` lancé par ce dialogue et `activate` coché (défaut), l'app
    active l'espace si l'utilisateur n'a pas changé d'espace entre-temps.
- [ ] **Step 1 : tests rouges** (événements et instantanés simulés, aucun démon)
  - `pending.rs` : golden `goldens/pending.txt` (une création en phase `Création` 40 %, une en échec) comparé après
    normalisation CRLF.
  - `new_workspace.rs` (GPUI) : `cmd_n_opens_dialog_with_current_project` ; `cmd_enter_creates` (⌘Entrée → `request()` :
    `project_id`, nom tapé, `activate == true` ; dialogue fermé) ;
    `escape_closes` ; `create_more_keeps_dialog` ; `no_capability_shows_toast` (instantané sans `CAP_WORKTREE` →
    toast, aucun dialogue) ; `plus_button_opens_dialog` (clic `sidebar-new`).
  - `pending.rs` : `pending_row_actions` (`pub fn action(op: &v1::Operation, button: Button) -> PendingAction` :
    Annuler → `Cancel(op_id)` ; en échec, Réessayer → `Retry(retry, op_id)`, Fermer → `Cancel(op_id)`).
  - `keymap/defaults.rs` : `defaults_cover_spec_table` avec `cmd-n` / `ctrl-shift-n` ; `no_default_chord_shadows_a_single_key`
    vert.
  - `commands.rs` : `every_command_has_label_and_category` avec `projets == 25` (voir tâche 12 pour le total).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : dialogue Nouvel espace et lignes en attente ».

### Task 11 : app — invite de confiance, dialogue de suppression, toasts

**Files :** Create `crates/nyris-app/src/sidebar/{trust.rs,delete.rs}` ; Modify `crates/nyris-app/src/sidebar/{mod.rs,
menu.rs,view.rs,new_workspace.rs}`, `crates/nyris-app/src/{shell.rs,commands.rs,settings.rs}`,
`crates/nyris-app/src/keymap/defaults.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `Connection::{hook_trust, workspace_delete_check, workspace_delete, branch_delete, setup_run}`,
  `menu::{target, confirm, remove_project, forget, workspace_items}`, `menus::show_toast`, `settings::{load, save}`.
- Produces :
  - `trust.rs` : `pub fn prompt(info: &v1::SetupInfo, on: impl Fn(TrustChoice, &mut Window, &mut App) + 'static,
    window, cx)` ; `pub enum TrustChoice { RunAndTrust, Skip, Always }` ; dialogue « Exécuter le script de setup ? » :
    fichier (`orca.yaml`), script complet (police mono, défilant), empreinte abrégée (12 caractères), boutons
    « Exécuter et faire confiance », « Ne pas exécuter », « Toujours pour ce projet ». Choix → `WorkspaceCreate` avec
    `setup` / `approved_setup_hash` / `always_trust`.
  - `delete.rs` : `pub fn delete_workspace(id: &str, window, cx)` : `DeleteCheck` ; `main` → confirmation de J3b
    « Retirer de Nyris, le dossier reste sur le disque » (`menu::remove_project`) ; `folder` → `menu::forget` ;
    sinon dialogue « Supprimer l'espace » : chemin, état (« Vérification… », « Aucun changement non commité », « Les
    changements non commités seront perdus » + fichiers), « N terminaux seront fermés », archive non approuvée :
    « Le script d'archive n'est pas approuvé : il ne sera pas exécuté » + bouton « Approuver et exécuter » (script
    montré) ; boutons « Supprimer » (sale : « Forcer ») ; case « Ne plus demander » visible seulement si rien n'est
    sale, écrit `workspaces.confirm_delete = false` dans `settings.json` (`Settings::set_root_value`, ajouté) ;
    `confirm_delete == false` et propre → suppression sans dialogue.
  - Issue (`OperationDone`) : `archive_hook_failed` → dialogue « Le script d'archive a échoué » avec la sortie et
    « Supprimer quand même » (`ignore_archive_failure`) ; `branch_kept` → toast « Espace supprimé, branche gardée »
    avec action « Supprimer la branche » (`branch_delete`) ; `saved_branch` → toast « Commits sauvés dans
    <branche> » ; `setup_skipped == "setup_trust_mismatch"` → toast « Setup sauté : le script a changé dans la
    branche » avec « Revoir » (invite puis `setup_run`).
  - `commands.rs` : `DeleteWorkspace` « Supprimer l'espace », `RunSetup` « Relancer le setup » (vise
    `menu::target`, désactivé sans setup) ; menu de carte : « Relancer le setup », « Supprimer l'espace… » ;
    `keymap/defaults.rs` : `cmd-shift-backspace` / `ctrl-shift-backspace` global ; `delete` dans `Sidebar` sur les
    trois OS et, sous macOS seulement, `backspace` dans `Sidebar` (Suppr d'un clavier Mac = fn-⌫ ; un dialogue suit
    toujours) ; lignes `NoAction` `delete` et `backspace` dans `SidebarEdit` et `SidebarMenu` (C7) ; lignes `SPEC`.
  - `shell.rs` : gestionnaires racine `NewWorkspace`, `DeleteWorkspace`, `RunSetup` ne font rien si
    `window.has_active_dialog(cx)`.
- [ ] **Step 1 : tests rouges**
  - `trust.rs` : `prompt_shows_script_and_short_hash` ; `always_sets_flag` (choix → `always_trust == true` et
    `approved_setup_hash` = empreinte).
  - `delete.rs` : `dirty_shows_force_and_files` ; `clean_offers_dont_ask_again` (case présente ; cochée → `settings.json`
    temporaire contient `"confirm_delete": false`) ; `main_checkout_offers_remove_from_nyris` ; `archive_failure_dialog`
    (`OperationDone` simulé en `archive_hook_failed` → « Supprimer quand même » renvoie `ignore_archive_failure`) ;
    `branch_kept_toast_action` (toast puis action → `branch_delete`) ; `saved_branch_toast`.
  - `shell.rs` : `shortcuts_inert_while_dialog_open` (dialogue « Nouvel espace » ouvert, ⌘⇧⌫ et ⌘N tapés dans le champ
    Nom → aucun dialogue de suppression, toujours un seul dialogue, le champ garde son texte) ; `delete_key_in_sidebar_opens_delete` ;
    `delete_key_stops_at_edit_and_menu` (champ de renommage : `backspace` efface un caractère, aucun dialogue) ;
    `every_command_is_wired` vert.
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (nouvelles lignes) ; `no_dead_keys_in_defaults` vert.
  - `commands.rs` : `projets == 27`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : confiance des scripts, suppression d'espace et toasts ».

### Task 12 : app — clonage, réglages du projet, invite de setup détecté

**Files :** Create `crates/nyris-app/src/sidebar/{clone.rs,project_settings.rs,setup_invite.rs}` ; Modify
`crates/nyris-app/src/sidebar/{mod.rs,view.rs,add.rs,menu.rs}`, `crates/nyris-app/src/{shell.rs,commands.rs}` ; Test :
`#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `Connection::{project_clone, project_settings_get, project_settings_set, ref_search, hook_trust}`.
- Produces :
  - `commands.rs` : `CloneRepository` « Cloner un dépôt… », `ProjectSettings` « Réglages du projet… » (total
    « Projets » de J3c : 24 + 5 = **29** ; à la fusion avec J3d, l'assertion vaut 29 + les commandes « Projets » de
    J3d, et `SPEC` garde les lignes des deux plans) ; entrées de menu : « Cloner un dépôt… » dans le menu ⊕ (à côté d'« Ajouter
    un projet » et « Créer un dépôt »), « Réglages du projet… » dans le menu de projet.
  - `clone.rs` : dialogue « Cloner un dépôt » : « URL », « Dossier parent » (défaut : dernier parent utilisé, sinon
    `~/projects`), « Nom » (proposé par `dry_run`) ; « Cloner » → ligne en attente (phases « Réception »,
    « Résolution », pourcentage) ; fin → projet actif.
  - `project_settings.rs` : dialogue « Réglages du projet » : « Base par défaut » (recherche, « Détectée : <base> »),
    « Script de setup » et « Script d'archive » (zones de 4 à 14 lignes), « Exécution du setup » (`Demander`,
    `Exécuter par défaut`, `Ne pas exécuter par défaut`), « Source des scripts » (`Local seulement`, `Fichier
    seulement`, `Les deux`, `Automatique`), ligne d'état du fichier (« orca.yaml lu », ou l'erreur en rouge),
    « Faire toujours confiance à ce projet » (case, `hook_trust { always }`) ; « Enregistrer ».
  - `setup_invite.rs` : carte en pied de barre pour le projet de l'espace courant sans setup (ni local ni fichier) avec
    `detected_setup` et `setup_invite_dismissed == false` : « Setup détecté (<source>) : <script> », « Revoir » (zone
    modifiable, « Enregistrer le setup local ») et « Ignorer » (`setup_invite_dismissed = true`).
- [ ] **Step 1 : tests rouges** : `clone.rs` `clone_request` (URL, parent, nom proposé → `ProjectClone` exact, `dry_run == false`) ; `project_settings.rs`
  `settings_roundtrip` (zones remplies → `request()` = `ProjectSettingsSet` exact ; politiques en `ask` / `run-by-default` /
  `skip-by-default`) ; `file_error_shown` ; `setup_invite.rs` `invite_shown_only_without_setup` (avec setup → aucune
  carte ; `dismissed` → aucune) ; `review_saves_local_setup` ; `ignore_dismisses` ; `commands.rs` `projets == 29`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : clonage, réglages du projet et invite de setup ».

### Task 13 : commandes rapides par projet, bout en bout, notices

**Files :** Modify `crates/nyris-app/src/terminal/quick_commands.rs`, `crates/nyris-app/src/shell.rs` (test),
`crates/nyris-daemon/src/projects/config.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : `#[cfg(test)]`
de `quick_commands.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `Connection::project_settings_get` (`commands`, `commands_trusted`, `commands_hash`, `file`),
  `hook_trust`, `trust::prompt`.
- Produces :
  - `quick_commands.rs` : `QuickCommand.project: Option<String>` (clé `"project"` de `quick_commands`) ;
    `pub fn for_workspace(settings: &Settings, project_id: Option<&str>, file: &[v1::FileCommand], trusted: bool) ->
    Vec<QuickCommand>` : globales (sans `project`), puis celles du projet, puis celles du fichier si `trusted` ; menu
    ouvert sur le panneau actif : `project_id` de son `workspace_id`. Commandes du fichier non approuvées : une entrée
    « Commandes de <fichier> non approuvées — revoir » qui ouvre l'invite (`kind = commands`, contenu de
    `commands_content`).
  - Test de bout en bout de l'app au démon réel : ⌘N, nom tapé, ⌘Entrée → ligne en attente puis carte de l'espace
    active ; ⌘⇧⌫ → dialogue, « Supprimer » → carte partie.
  - `docs/features.md` : lignes 131 (clonage), 135, 142, 143, 144 cochées ou partielles avec renvoi (`setupAgentStartupPolicy`
    → J6, `defaultTabs` → J4, modes « smart » → J5) ; ligne « Quick Commands par projet » cochée.
  - `THIRD_PARTY_NOTICES.md` : section Orca complétée (fichiers listés en tête de ce plan) ; `yaml-rust2` (MIT ou
    Apache-2.0).
- [ ] **Step 1 : tests rouges** : `quick_commands.rs` `project_entries_follow_globals` (globale, projet `p1`,
  projet `p2`, fichier approuvé → ordre globale, `p1`, fichier pour un espace de `p1`) ; `untrusted_file_commands_hidden` ;
  `shell.rs` `#[cfg(all(test, unix))]` `create_and_delete_end_to_end` (démon réel, dépôt synthétique, `workspaces.dir`
  temporaire).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « commandes rapides par projet et clôture de J3c ».

---

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| `setupAgentStartupPolicy` (« attendre le setup avant l'agent », spec §5.8) | J6 ; lu, gardé et montré dans les réglages |
| `defaultTabs` lancés à la création (spec §5.8) | J4 ; déjà dans l'empreinte de confiance |
| Modes de création « smart », GitHub, Linear, PR, issue (features.md l. 137) | J5 |
| Compactage des noms retirés par palier (`exhausted_tiers` incrémenté) | quand un palier de 550 noms sera épuisé ; colonne lue dès J3c |
| `nyris worktree new|rm` en CLI | J8 (CLI complète) |
| Lanceur Windows éprouvé sur une vraie machine, mise à mort par groupe sous Windows | vérification manuelle ; tests Unix seulement |
| Éditeur des raccourcis `sidebar::` | J3d |

## Décisions du planificateur

1. **Setup par espace** (`workspaces.setup_state`, `Workspace.setup_state = 32`) et non par emplacement (spec §5.2,
   §5.8) : un setup tourne dans un worktree ; `Checkout.setup_state` de J3a reste l'état de mise en place de
   l'emplacement (J11). `dot(ws)` lit l'espace.
2. **Confiance importée d'Orca** : empreintes importées telles quelles (`file = orca.yaml`) et `all` → « toujours »
   sur un hôte unique. La confiance implicite d'Orca à l'échelle du dépôt (une approbation de n'importe quelle sorte
   suffit, `isOrcaHookRepoTrusted`) **n'est pas** importée : un script approuvé dans Orca tourne sans question (même
   empreinte), un script changé depuis redemande, alors qu'Orca l'aurait lancé.
3. **Index `defaultTabs[i]` 1-based** (code d'Orca `index + 1`), là où la spec écrit `[i]` : sinon chaque confiance
   importée serait fausse.
4. **Contenu de confiance `commands` défini par Nyris** (`# commands[i] <nom>` + commande, 1-based) : Orca n'a pas de
   formule à `aa011193` ; une confiance `commands` importée ne correspond donc pas, une invite de plus par projet.
5. **Archive dans un terminal d'espace** (PTY du démon, tué par groupe de processus au délai) au lieu du processus
   détaché d'Orca ; sortie lue par `scrollback`.
6. **Archive non approuvée** : non exécutée, la suppression continue avec un avertissement ; le dialogue propose
   « Approuver et exécuter ». Orca fait de même puis propose une revue.
7. **`RunApprovedSetup` → `SetupRun { workspace_id, approved_hash }`**, qui sert aussi « Relancer le setup » :
   `TerminalRelaunch` relance un shell, pas le lanceur.
8. **`OperationDone` au lancement du setup**, pas à sa fin : la ligne en attente devient carte, ◐ prend le relais.
9. **`git worktree add` et `git clone` sans délai, annulables** (mode long) ; `fetch` de la base borné à 60 s et
   jamais bloquant. Opérations non persistées : un démon tué en pleine création laisse au pire un worktree que la
   veille montre en externe.
10. **Suppr sous macOS = `delete` et `backspace`** dans la barre (fn-⌫ et ⌫), confirmé par un dialogue ; `delete`
    seul ailleurs.
11. **Pas de NFC** (aucune `unicode-normalization`) : nom gardé tel que tapé ; une collision de normalisation est
    rattrapée par le test d'existence sur disque (APFS l'ignore) et les suffixes.
12. **Conductor TOML lu par `toml` 1.2.3**, déjà dans `Cargo.lock` : « une seule dépendance nouvelle » reste vrai.
13. **Racine des worktrees** résolue en un seul endroit (`workspaces_root`) ; tests sur `HOME` temporaire.
14. **Plafond de deux agents lourds partagé avec J3d** : les voies A et B ne vont ensemble que si J3d est au repos.
15. **Capacité `project.worktree.v1` distincte** alors que la spec §5.4 range les opérations sous `project.v1` : un
    démon J3b annonce déjà `project.v1` sans savoir créer ; la capacité nouvelle évite un bouton mort face à lui.
16. **Titre « Setup » / « Archive » posé par le lanceur** (OSC 0, `title` sous Windows) : `TerminalCreate` n'a pas
    de champ titre, le contrat de J2 ne bouge pas.
17. **Ordre de la voie A 2 → 3 → 4 → 7 → 5 → 6 → 8 → 9** (spec : 2 à 9 dans l'ordre) : chaque brique arrive avec son
    premier appelant hors test, sinon `clippy -D warnings` refuse le code mort (C6).

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J3 vérifications manuelles (à faire) ». Sur son Mac, AZERTY, `NYRIS_HOME`
temporaire, Orca ouvert à côté.

- ⌘N depuis un terminal, depuis la barre, bouton « + » ; ⌘Entrée crée, Échap ferme ; « Créer d'autres ».
- Dépôt avec `orca.yaml` déjà approuvé dans Orca : aucune invite, terminal « Setup » visible, `echo $ORCA_ROOT_PATH`
  juste ; dépôt neuf : invite (script complet, empreinte), « Toujours pour ce projet ».
- Dépôt sans fichier ; projet dossier (espace dossier de plus) ; annuler une création longue (gros dépôt) ;
  Réessayer après une base invalide.
- ⌘⇧⌫ et fn-⌫ / ⌫ dans la barre : dépôt sale (liste, Forcer), branche non fusionnée (toast, « Supprimer la
  branche »), commits détachés (« Commits sauvés dans … »), archive en échec puis « Supprimer quand même ».
- « Relancer le setup » après un échec ; quitter Nyris pendant un setup long, relancer : ◐ ou ✕ cohérent.
- Cloner une URL GitHub (progression, annulation) ; Réglages du projet (base, scripts locaux, politiques) ; invite
  de setup détecté sur un projet pnpm ; commandes rapides `orca.yaml` après approbation.
- Windows : setup `.cmd` réel, archive au délai (groupe tué).
