# J5e — Entretien des espaces : ports, espace disque, nettoyage automatique : plan d'implémentation

> **Amendement (dérive J4/J5a, 2026-12-25)** : plan recalé sur le code de `main` (`30e9210`), sur `j4c-fenetres`, sur le
> plan J5a amendé (`docs-j5a-derive`, `6a9fc15`) et sur les plans J5b, J5c et J5d amendés, d'après
> `.superpowers/sdd/2026-12-24-j5e-entretien/drift.md` (8 dérives), les reports C7, C8, C10, C11, C14 de la pré-vol et
> les décisions du propriétaire de `progress.md`. Changements : base = `main` après la fusion de J4c, J5a, J5b et J5c,
> rebase final sur `main` (`j3-projets` y est fusionnée, PR #9) ; **aucun manifeste touché** (`windows-sys` porte déjà
> `Win32_System_Threading`) ; `Db::space_forget` appelée dans `mutate::forget_rows`, le seul point par où passent les
> cinq chemins qui retirent un espace (tâche 3) ; preuves git par `reader(ctx, workspace_id)` de J5a, sans
> `Scm::trust_of` ; `setting_get` / `setting_put` de J5a (tâche 4) ; **`CleanupRun` hors de `mutates()`** :
> réévaluation et `delete::start` hors de la barrière, `git branch -D` sous un `write_lock` attendu contre
> `WriteGate::closing()`, refus `conflict` de `delete::start` = cible sautée (cause `busy`), journal par
> `journal::begin` et `OP_BRANCH_DELETE` (tâche 5) ; vue `space` par la fabrique de J5b T5 et `kind_label` (tâche 7) ;
> menus figés par `menu_tree_matches_spec`, décomptes « Git » 31 puis 32, « Espaces » 2 puis 3 ; rafraîchissement des
> revues par `Forge::refresh_project` de J5d, sans attente (tâche 8) ; toute taille par `zoom::scaled`. Le compte
> « Fenêtres » n'est pas asserté en J5. Les numéros de ligne cités sont ceux de `30e9210` ou de `j4c-fenetres` :
> chercher par nom.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Numéros (à lire d'abord).** J5e part de la fin des plages données en tête du plan J5d
(`2026-12-24-j5d-hebergeurs.md` : « J5e part de `Request` 78, `Response` 41, `Event` 13, `Workspace` 39 »). Cela
redonne exactement le bloc de la spec §5.5. Hors de ce bloc, J5e n'ajoute **aucun** champ à un message partagé et
**aucune** migration : `0010` est à J5d, et la décision 22 de la spec interdit une migration parallèle.
La politique, les refus et le report vont dans `daemon_settings` (J5a, `0009`). Les tailles vont dans
`workspace_space` (`0009`).

| Message | J5e |
|---|---|
| `Request` (oneof) | 78 `ports_list`, 79 `port_kill`, 80 `space_scan`, 81 `space_report_get`, 82 `cleanup_policy_set`, 83 `cleanup_preview`, 84 `cleanup_run` |
| `Response` (oneof) | 41 `ports`, 42 `space_report`, 43 `cleanup_plan` |
| `Event` (oneof) | 13 `upkeep_changed` (le `PortsChanged` de la spec, élargi : décision 3) |
| `Workspace` (`project.proto`) | 39 `repeated uint32 ports`, 40 `optional uint64 disk_bytes` |
| Migration | aucune |
| Capacité | `workspace.upkeep.v1` (`CAP_UPKEEP`) |

Nouveau fichier `proto/nyris/v1/upkeep.proto` (feuille sans import), importé par `daemon.proto`. Les champs 39 et 40
sont scalaires : `project.proto` ne l'importe pas.

**Découpage :** J5 compte cinq plans, **J5a → (J5b ∥ J5c) → (J5d ∥ J5e)** (spec §7). **J5e** (ce plan, 8 tâches)
démarre **depuis `main` après la fusion de J4c, J5a (plan amendé), J5b et J5c**. Il tourne **à côté de J5d** avec un
seul agent lourd, donc ses tâches se suivent une à une. Il **fusionne après J5d**, et sa dernière tâche commence par se
rebaser sur `main` avec J5d fusionné.

**Goal :**
- Le panneau Ports (⌘⇧I) liste, par espace, les serveurs à l'écoute. On les ouvre dans le navigateur, on copie leur
  URL et on les arrête sans jamais tuer un PID réattribué. Les cartes affichent « 3 ports », et ⌘J trouve un espace
  par son port.
- L'onglet « Espace disque » trie les espaces par taille et montre ce que leur suppression libérerait.
- Le nettoyage automatique applique les règles d'Orca. Rien ne part sans un « Supprimer définitivement » donné dans
  l'app. Un espace neuf n'est jamais « fusionné », et un `.env` ignoré n'est jamais perdu.

**Architecture :**
- Démon : nouveau module `crates/nyris-daemon/src/upkeep/`, en trois parties.
  - `ports/` : scanner par OS, attribution, identité de processus, service à cadence.
  - `space.rs` : parcours Rust.
  - `cleanup/` :
    - `rules.rs`, `policy.rs` : fonctions pures recopiées d'Orca ;
    - `at_risk.rs` : fichiers ignorés à risque ;
    - `evidence.rs` : preuves git, en arrière-plan et neutralisées ;
    - `plan.rs` : plan, calendrier, exécution.
- Changements : `UpkeepChanged { kinds }` dit quoi relire. Les nombres légers vivent dans l'instantané
  (`Workspace.ports`, `.disk_bytes`) ; les listes se lisent par requête.
- Suppressions : par `projects::delete::start` (J3c), tel quel.
- App :
  - `ports_panel.rs` : troisième panneau de la barre de droite ;
  - `space/` : feuille `view` de sorte `space`, avec le dialogue de nettoyage et ses règles ;
  - un élément « Espace disque » dans la barre d'état ;
  - un compteur sur les cartes et des mots-clés dans ⌘J.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `libc` (Unix), `windows-sys` 0.61
(Windows), gpui `=0.3.0` (`uniform_list`), gpui-kit `1.0.0` (`Dialog`, `Checkbox`, `Switch`, `NumberInput`,
`Popover`). **Aucun crate nouveau, aucun manifeste touché** : `nyris-daemon/Cargo.toml:41` donne déjà à `windows-sys`
la feature `Win32_System_Threading` (`OpenProcess`, `GetProcessTimes`, `QueryFullProcessImageNameW`,
`TerminateProcess`). Les commandes système sont appelées par chemin absolu :
- `/usr/sbin/lsof` et `/bin/ps` sous macOS ;
- `%SystemRoot%\System32\netstat.exe` sous Windows.

**Spec :** `docs/superpowers/specs/2026-12-24-j5-git-design.md` :
- §5.4 (`daemon_settings`, `workspace_space`) ; §5.5 (ligne J5e) ;
- §5.6 (bande de droite) ; §5.17 et §5.18 en entier ; §5.19 (Ports, « Espaces ») ;
- §5.21 (ports) ; §5.22 (Ports) ; §5.23 (vue `space` restaurée) ;
- §6 (règles de nettoyage, ports, espace disque, 3 OS) ; §7 « J5e » ; §8 (l. 153, 154, 156, 173, 184) ;
- §9, décisions 19, 20 et 22.

§5.16 (historique du shell) n'est pas dans J5e : c'est J5a, tâche 13. Contrôle du constructeur :
`.superpowers/sdd/j5-spec-builder-check.md` (A3 et B §5.18 : règle « PR fusionnée » et valeurs d'Orca). Plans
socles : J5a (`2026-12-24-j5a-socle-git.md`), J5c (quarantaine, tâche 4), J5d (`ReviewSummary`, `review_cache`,
`GitWatch.visible`, menu de la bande, `status_bar::Item::Forge`).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)**, clone local donné au dispatch :
- `src/main/ports/{local-workspace-platform-port-scanner.ts,local-workspace-port-attribution.ts,
  workspace-port-path-index.ts,workspace-port-scan-timeout-backoff.ts,darwin-process-metadata.ts,
  linux-socket-owners.ts}`, `src/shared/process-observation/lsof-nonblocking-args.ts` ;
- `src/main/workspaces/space-analysis/workspace-reclaimable-bytes.ts` ;
- `src/shared/workspace-cleanup/{workspace-cleanup.ts,workspace-cleanup-policy.ts,workspace-cleanup-evaluation.ts}` ;
- `src/main/ipc/workspace-cleanup/{workspace-cleanup-git-evidence.ts,workspace-cleanup-merge-evidence.ts,
  workspace-cleanup-candidate.ts}` ;
- `src/main/git/worktrees/removal/{worktree-at-risk-local-files.ts,regenerable-local-paths.ts}`,
  `src/shared/worktree/removal/at-risk-local-files.ts` ;
- `src/shared/git/branches/git-branch-tree-proof.ts` (preuve d'un squash par `merge-tree`) ;
- `src/renderer/src/store/slices/workspace-cleanup/workspace-cleanup-local-evidence.ts` (vivacité des terminaux).

Chaque fichier qui reprend une règle ou une valeur d'Orca le dit dans son en-tête. Les notices sont posées en
tâche 8.

## Carte

Ordre strict : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8**. Un seul agent lourd à la fois, puisque J5d tourne à côté (spec §7).

| Tâches | Côté | Fichiers touchés |
|---|---|---|
| 1 | contrat, seule | `proto/nyris/v1/{upkeep.proto,daemon.proto,project.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/projects/mod.rs` |
| 2–5 | démon | `nyris-daemon/{src/upkeep/*,src/lib.rs,src/server.rs,src/terminals/{mod.rs,session.rs},src/projects/{mod.rs,mutate.rs,delete.rs},src/scm/graph/preview.rs,src/db/upkeep.rs,src/db.rs,tests/upkeep.rs}` |
| 6–7 | app | `nyris-app/src/{ports_panel.rs,space/*,right_bar.rs,status_bar.rs,view_slot.rs,sidebar/{card.rs,view.rs},jump/model.rs,daemon_link.rs,commands.rs,keymap/defaults.rs,menus.rs,shell.rs,main.rs}` |
| 8 | fin, après rebase sur J5d | `nyris-daemon/src/upkeep/cleanup/evidence.rs`, tests de bout en bout, bancs, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |

**Fichiers que J5e crée** :
- `proto/nyris/v1/upkeep.proto` ;
- `crates/nyris-daemon/src/upkeep/{mod.rs,ports/mod.rs,ports/scan.rs,ports/attribute.rs,ports/identity.rs,space.rs,
  cleanup/mod.rs,cleanup/policy.rs,cleanup/rules.rs,cleanup/at_risk.rs,cleanup/evidence.rs,cleanup/plan.rs}`,
  `crates/nyris-daemon/src/db/upkeep.rs`, `crates/nyris-daemon/tests/upkeep.rs` ;
- `crates/nyris-app/src/ports_panel.rs`, `crates/nyris-app/src/space/{mod.rs,cleanup_dialog.rs,rules_dialog.rs}`.

## Global Constraints

Celles de J5a valent toutes :
- ne jamais ouvrir de code GPL, ni rien sous `~/Library/Application Support/orca`, ni les fichiers d'authentification
  de `gh` ou `glab` ; le dire à chaque sous-agent ;
- démon vérité ; `redact` ; tests git isolés (`test_git`, `Home::desktop_git()`) ; C6 ; aucun `sleep` dans un test ;
- interface en français ; raccourcis par `pick` avec leur ligne `SPEC` ;
- machine : `uptime`, `nice -n 10`, `-j 3`, `--test-threads=3`, aucun processus laissé derrière soi ;
- portes de chaque tâche et commits signés `EvanPluchart` (voir J5a).

S'y ajoutent les valeurs de la spec pour J5e :

- **Scanner** (spec §5.17, commandes d'Orca, décision 5) :
  - **macOS** : `lsof -nP -b -O -w -iTCP -sTCP:LISTEN -FpcnT`, plus `lsof -b -O -w -a -p <pids> -d cwd -Fn`, plus
    `ps -ww -o pid=,command= -p <pids>` pour la ligne de commande ;
  - **Linux** : `/proc/net/tcp` et `/proc/net/tcp6` (état `0A`, uid du démon seulement), inodes rapprochés par
    `/proc/*/fd`, puis `comm`, `cmdline` et `cwd` ;
  - **Windows** : `netstat -ano` ; garder les lignes `TCP` dont l'adresse distante est `0.0.0.0:0` ou `[::]:0` (la
    colonne d'état est traduite), puis le chemin de l'image (`QueryFullProcessImageNameW`).
  - Chaque commande a **4 s** au plus. C'est une lecture locale : elle est tuée à l'échéance.
- **Attribution** (règle d'Orca, spec décision 19) : le dossier du processus est dans le worktree, sinon sa ligne de
  commande contient le chemin du worktree. Les deux chemins sont d'abord **résolus** (`canonicalize`, `\\?\` retiré,
  casse repliée sous Windows) : lsof rend `/private/var` là où le dossier temporaire dit `/var`. Une correspondance
  ne compte qu'à une **frontière de chemin**, et **l'espace le plus profond gagne**. Sous Windows, il n'y a ni dossier
  courant ni ligne de commande : l'image sous le worktree tient lieu des deux.
- **Cadence** :
  - toutes les **30 s** tant qu'une fenêtre est visible (décision 4) ;
  - une relecture **1 s** après qu'une URL `localhost:<port>` paraît dans un terminal ;
  - après un scan trop long, recul de **60 s**, doublé à chaque fois, jusqu'à **5 min** (Orca
    `WorkspacePortScanTimeoutBackoff`), puis remise à zéro au premier succès ;
  - `UpkeepChanged{ports}` n'est poussé que si le résultat change.
- **`PortKill`** :
  - refusé sauf si la paire (PID, instant de départ) correspond encore **et** si le PID figure parmi les ports
    attribués du dernier scan ;
  - jamais un PID ≤ 1, ni le démon, ni le pty-host ;
  - SIGTERM sous Unix, `TerminateProcess` sous Windows ;
  - un nouveau scan suit 1 s après.
- **Disque** (spec §5.18) :
  - parcours Rust sans suivre les liens ;
  - taille sur disque `st_blocks × 512` sous Unix, longueur du fichier sous Windows ;
  - liens physiques dédupliqués par (périphérique, inode), avec **200 000 entrées au plus dans la table des liens**
    (décision 7) ;
  - un espace à la fois, en file `background`, **120 s** au plus par espace ;
  - « récupérable » à la façon d'Orca :
    - un fichier à un seul lien compte ;
    - un fichier à N liens ne compte que si ses N liens sont dans l'espace ;
    - les worktrees logés dedans sont exclus ;
    - `node_modules/.pnpm` est exclu quand `node_modules/.modules.yaml` existe ;
  - mesure à la demande et une fois par jour.
- **Nettoyage** (spec §5.18, décision 20) : le Review Focus et la tâche 4 donnent les règles, l'ordre d'Orca, la grâce
  d'une heure et les valeurs.
  - **Calendrier** : 2 min après le démarrage, puis toutes les heures. Au démarrage, un dernier passage de plus de
    12 h compte comme dû.
  - **Confirmation** : rien n'est détruit sans `CleanupRun` envoyé par un client. Seule l'action « mettre en veille »
    tourne sans question.
- **Preuves git** : chaque appel passe par `GitCmd` de J5a, en file `Background`, avec le `Reader.neutral` de
  `reader(ctx, workspace_id)` (J5a T3 : version, `classify`, `background_args` ; configuration locale neutralisée),
  lu une fois par espace évalué. La preuve d'un squash passe par la quarantaine de J5c, et `blocking_keys(&r.classified,
  r.approved)` doit être vide : sinon il n'y a pas de preuve, seulement l'ascendance.
- **Arrêt jamais retenu** (décision du propriétaire, comme `ScanFolder` et `ProjectClone`, `server.rs:1311-1353`) :
  aucun gestionnaire ne tient la `WriteGate` ni n'attend un `write_lock` sans `select!` contre
  `WriteGate::closing()` (J5a T6) ; une suite d'appels git ou de suppressions court hors de `mutates()`, et seules
  les écritures locales prennent `ctx.writes.enter()`.
- **Capacité absente** : le client rend `unknown_method` (`client.rs:416`) ; l'app masque Ports et Espace disque.
- **Interface à l'échelle** : toute taille de l'interface neuve passe par `nyris_ui::zoom::scaled`, avec un test à
  `set_ui_zoom(2.0)` par tâche app ; un menu ajouté à la barre met `menu_tree_matches_spec` (`menus.rs:373`) à jour au
  même commit ; le compte « Fenêtres » n'est pas asserté.
- **Budgets** (§5.21, tâche 8) : un scan de ports en **≤ 500 ms** sous macOS avec 200 processus à l'écoute (banc
  `#[ignore]`).

## Review Focus

1. **Un PID réattribué n'est jamais tué**, et un processus que le dernier scan n'a pas attribué non plus →
   `kill_refuses_reassigned_pid`, `kill_refuses_unattributed` (Task 2).
2. **Un espace neuf n'est jamais « fusionné »**. Tant que la règle « Inchangé » est désactivée, il n'est jamais
   proposé →
   `fresh_workspace_never_merged` (Task 4).
3. **L'ordre des protections est le tableau `PROTECTIONS` d'Orca** ; la règle des bots saute `ignored-files` et
   `unpushed-commits` ; sans statut propre frais, l'espace reste gardé (`git-unknown`) → `protections_follow_orca`,
   `bot_rule_skips_ignored_and_unpushed`, `no_fresh_status_keeps` (Task 4).
4. **Un `.env` ignoré absent de l'emplacement principal bloque** ; un `node_modules/` ignoré ne bloque pas ; une copie
   identique ne bloque pas ; une vérification incomplète bloque → `env_file_blocks`, `regenerable_never_blocks`,
   `identical_copy_saved`, `incomplete_counts_as_risk` (Task 4).
5. **Rien ne meurt sans `CleanupRun`** : le passage horaire dresse le plan et prévient l'app ; un espace dont
   l'empreinte a changé depuis l'aperçu est sauté ; « Plus tard » ne repose pas la même question →
   `schedule_never_deletes`, `run_skips_changed_fingerprint`, `later_snoozes_same_plan` (Task 5).

---

### Task 1 : contrat — `upkeep.proto`, capacité, méthodes du client, champs d'espace (seule)

**Files :** Create `proto/nyris/v1/upkeep.proto` ; Modify `proto/nyris/v1/{daemon.proto,project.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/projects/mod.rs` ; Test : `#[cfg(test)]` de `client.rs` et de `projects/mod.rs`.

**Interfaces :**
- Produces :
  - `upkeep.proto` (en-tête : capacité `workspace.upkeep.v1`, chaînes vides = absent, feuille sans import) :
    - Ports :
      - `PortsList { string workspace_id = 1; bool rescan = 2; }` (vide = tous les espaces ; `rescan` relit avant de
        répondre) ;
      - `Port { string workspace_id = 1; uint32 port = 2; string address = 3; uint32 pid = 4; uint64 start = 5;
        string process = 6; string command = 7; string matched_by = 8; }` (`matched_by` : `cwd`, `command` ou
        `image`) ;
      - `Ports { repeated Port items = 1; int64 scanned_at = 2; int64 backoff_until = 3; }` (seuls les ports
        attribués à un espace) ;
      - `PortKill { uint32 pid = 1; uint64 start = 2; }` → `Empty ok`.
    - Espace disque :
      - `SpaceScan { repeated string workspace_ids = 1; }` (vide = tous) → `OperationStarted` ;
      - `SpaceReportGet {}` ;
      - `SpaceEntry { string workspace_id = 1; uint64 bytes = 2; uint64 reclaimable_bytes = 3; int64 scanned_at =
        4; bool incomplete = 5; }` ;
      - `SpaceReport { repeated SpaceEntry items = 1; uint64 total_bytes = 2; }`.
    - Nettoyage :
      - `CleanupTimeRule { bool enabled = 1; uint32 after_days = 2; }` ;
      - `CleanupPolicy { bool bot_workspaces = 1; bool merged = 2; CleanupTimeRule unchanged = 3; CleanupTimeRule
        inactive = 4; string inactive_action = 5; string keep_when = 6; bool automation_runs = 7; bool
        orchestration_workers = 8; }` (`inactive_action` : `delete` | `sleep` ; `keep_when` : `uncommitted` |
        `any-local-files`) ;
      - `CleanupPolicySet { CleanupPolicy policy = 1; }` → `Empty ok` ;
      - `CleanupPreview { bool refresh = 1; }` ;
      - `CleanupCandidate { string workspace_id = 1; string action = 2; string reason = 3; string keep_cause = 4;
        repeated string blockers = 5; repeated string ignored_paths = 6; uint32 ignored_count = 7; bool
        ignored_complete = 8; string fingerprint = 9; uint32 waiting_elapsed_days = 10; uint32 waiting_after_days =
        11; bool dismissed = 12; uint64 reclaimable_bytes = 13; }` (`action` : `delete` | `sleep` | `keep`) ;
      - `KeptBranch { string project_id = 1; string branch = 2; string sha = 3; string proof = 4; }` (`proof` :
        `base` | `review`) ;
      - `CleanupPlan { CleanupPolicy policy = 1; repeated CleanupCandidate items = 2; repeated KeptBranch branches =
        3; int64 evaluated_at = 4; bool pending = 5; }` (`pending` : un plan attend la réponse d'un client) ;
      - `CleanupTarget { string workspace_id = 1; string fingerprint = 2; }` ;
      - `CleanupRun { repeated CleanupTarget delete = 1; repeated KeptBranch branches = 2; repeated CleanupTarget
        dismiss = 3; bool later = 4; }` → `Empty ok`.
    - Événement : `UpkeepChanged { repeated string kinds = 1; repeated string workspace_ids = 2; }` (`kinds` :
      `ports`, `space`, `cleanup`).
  - `daemon.proto` : `import "nyris/v1/upkeep.proto";` et oneofs aux numéros de la table d'en-tête.
    `project.proto` : `Workspace.ports = 39` (`repeated uint32`, triés, sans doublon) et `Workspace.disk_bytes = 40`
    (`optional uint64`, absent tant que non mesuré). `build.rs` liste `upkeep.proto`.
  - `nyris-protocol` : `pub const CAP_UPKEEP: &str = "workspace.upkeep.v1";`.
  - `client.rs` : `ports_list(&self, ws: &str, rescan: bool) -> Result<v1::Ports, ClientError>`, `port_kill(&self,
    pid: u32, start: u64) -> Result<(), _>`, `space_scan(&self, ids: Vec<String>) -> Result<String /* op_id */, _>`,
    `space_report_get(&self) -> Result<v1::SpaceReport, _>`, `cleanup_policy_set(&self, p: v1::CleanupPolicy) ->
    Result<(), _>`, `cleanup_preview(&self, refresh: bool) -> Result<v1::CleanupPlan, _>`, `cleanup_run(&self, req:
    v1::CleanupRun) -> Result<(), _>`. Chacune passe par `require(CAP_UPKEEP)`.
  - `projects/mod.rs` : l'instantané remplit `ports` et `disk_bytes` à vide (les tâches 2 et 3 les branchent).
- [ ] **Step 1 : tests rouges** :
  - `client.rs` : `upkeep_methods_need_cap` (faux démon sans `workspace.upkeep.v1` → `ClientError` de capacité, sans
    trame envoyée) ; `upkeep_round_trip` (faux démon qui rend `Ports`, `SpaceReport`, `CleanupPlan`).
  - `projects/mod.rs` : `snapshot_maps_rows` étendu (`ports` vide, `disk_bytes` absent).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « protocole : contrat de l'entretien des espaces ».

### Task 2 : ports — scanner sur 3 OS, attribution, identité, service, `PortsList`, `PortKill`

**Files :** Create `crates/nyris-daemon/src/upkeep/{mod.rs,ports/mod.rs,ports/scan.rs,ports/attribute.rs,
ports/identity.rs}`, `crates/nyris-daemon/tests/upkeep.rs` ; Modify `crates/nyris-daemon/src/{lib.rs,server.rs,
terminals/{mod.rs,session.rs},projects/mod.rs}` (aucun manifeste) ; Test : `#[cfg(test)]` de `scan.rs`,
`attribute.rs`, `identity.rs`, `ports/mod.rs`, `server.rs`, et `tests/upkeep.rs`.

**Interfaces :**
- Consumes : `Projects::{changed, publish, snapshot}`, `Projects.active` (J3), l'union des ensembles `GitWatch` de J5a
  (`Scm::watch`), `ClientCaps` (J5a), le fil de `terminals/session.rs` (J3).
- Produces :
  - `identity.rs` (en-tête : copie de `nyris-pty-host/src/process_tree.rs`, la même règle d'Orca
    `process_start_identity`) : `pub(crate) struct ProcId { pid: u32, start: u64 }` ; `pub(crate) fn start_of(pid:
    u32) -> Option<u64>`. L'instant de départ vient de :
    - `proc_pidinfo(PROC_PIDTBSDINFO)` sous macOS ;
    - le 22e champ de `/proc/<pid>/stat` sous Linux, avec la même `parse_stat` ;
    - `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` puis `GetProcessTimes` sous Windows (création en FILETIME).

    S'y ajoutent `pub(crate) fn alive(id: ProcId) -> bool` et `pub(crate) fn terminate(id: ProcId) ->
    Result<(), v1::Error>`. `terminate` relit l'identité juste avant de signaler et n'envoie jamais rien à un PID ≤ 1,
    à `std::process::id()` ni au PID du pty-host. Une identité qui ne correspond plus donne `not_found` « process
    gone ».
  - `scan.rs` (en-tête : Orca `local-workspace-platform-port-scanner.ts`, `darwin-process-metadata.ts`,
    `linux-socket-owners.ts`, `lsof-nonblocking-args.ts`) :
    - `pub(crate) struct Listener { pid: u32, port: u16, address: String, process: String, cwd: Option<PathBuf>,
      command: Option<String>, image: Option<PathBuf> }` ;
    - fonctions pures (`#[cfg(any(target_os = …, test))]`) :
      - `parse_lsof(out: &str) -> Vec<Listener>` (enregistrements `p`, `c`, `n`, `T` ; adresse `*:3000` → `0.0.0.0`) ;
      - `parse_lsof_cwd(out: &str) -> HashMap<u32, PathBuf>` ;
      - `parse_ps(out: &str) -> HashMap<u32, String>` ;
      - `parse_proc_net(text: &str, uid: u32) -> Vec<(u16, String, u64 /* inode */)>` (état `0A` ; IPv4 et IPv6 en
        hexadécimal petit-boutiste) ;
      - `parse_netstat(out: &str) -> Vec<(u16, String, u32)>` ;
    - `pub(crate) async fn scan() -> Result<Vec<Listener>, ScanError>` ; `ScanError::{TimedOut, Failed(String)}` ;
      sur un autre OS, `Ok(vec![])`. Les commandes sont listées dans les Global Constraints : chemin absolu, 4 s,
      `kill_on_drop(true)`, sortie passée par `redact` avant `tracing`. Les doublons (même PID et même port, en
      IPv4 et IPv6) sont fusionnés.
  - `attribute.rs` (en-tête : Orca `local-workspace-port-attribution.ts`, `workspace-port-path-index.ts`) :
    `pub(crate) fn attribute(l: &Listener, spaces: &[(String /* id */, PathBuf /* chemin résolu */)]) ->
    Option<(String, &'static str)>` (pure). Elle cherche dans cet ordre :
    1. le dossier courant : l'espace le plus profond qui en est un préfixe à une frontière de chemin ;
    2. la ligne de commande : le chemin d'espace le plus long qu'elle contient, suivi de la fin, d'un séparateur,
       d'une espace ou d'un guillemet ;
    3. l'image : la même règle que le dossier courant.

    S'y ajoute `pub(crate) fn resolve(p: &Path) -> PathBuf` (`canonicalize`, repli sur le chemin tel quel, `\\?\`
    retiré, casse repliée sous Windows).
  - `ports/mod.rs` (en-tête : Orca `workspace-port-scan-timeout-backoff.ts`) :
    - `pub(crate) struct Backoff` (pure : `record_timeout(now) -> Instant`, 60 s doublés jusqu'à 5 min ; `success()`) ;
    - `pub(crate) struct PortService` (global dans `upkeep::Upkeep`), qui garde le dernier `Ports` et la table des
      identités attribuées. Sa tâche boucle sur ces réveils :
      - 30 s si `upkeep::visible(ctx)` ;
      - 1 s après un signal `local_url` des terminaux ;
      - une demande `rescan`.
    - Un résultat changé produit `UpkeepChanged { kinds: ["ports"], workspace_ids }`. Si l'ensemble des ports d'un
      espace a changé, l'instantané est republié (`projects.changed()`).
    - `pub(crate) fn ports_of(&self, ws: &str) -> Vec<u32>` est lue par `snapshot` pour `Workspace.ports`.
  - `upkeep/mod.rs` :
    - `pub(crate) struct Upkeep { ports: PortService, … }`, porté par le contexte du serveur ;
    - `pub(crate) fn shown(ctx) -> HashSet<String>` : les valeurs de `Projects.active` (J3), unies aux ensembles
      `GitWatch` de J5a ; la fusion avec J5d y ajoute `GitWatch.visible`, voir Merge notes ;
    - `pub(crate) fn visible(ctx) -> bool` = `!shown(ctx).is_empty()`.
  - `terminals` : `Terminals::local_url() -> Arc<tokio::sync::Notify>`. Le fil de `session.rs` appelle
    `notify_one` quand une tranche du PTY contient `localhost:`, `127.0.0.1:` ou `[::1]:` suivi d'un chiffre, au plus
    une fois par terminal toutes les 5 s. Ce n'est **pas** le canal `Activity` : un serveur qui écrit son URL à chaque
    requête noierait `Started` et `Typed`, que `activity.rs` lit pour `last_activity_at`. La fonction pure s'appelle
    `mentions_local_port(&[u8]) -> bool`. Une URL coupée entre deux tranches est manquée ; le scan de 30 s la
    rattrape (décision 6).
  - `server.rs` :
    - `CAPABILITIES` gagne `CAP_UPKEEP`, et `ClientCaps.upkeep` est lu du `Hello` ;
    - `ClientCaps::forwards` n'envoie `UpkeepChanged` qu'aux clients `workspace.upkeep.v1` ;
    - bras 78 (`PortsList`) et 79 (`PortKill`, dans `mutates`, la `WriteGate` refuse quand le démon s'arrête ; un
      signal et une lecture d'identité, jamais d'attente longue).
- [ ] **Step 1 : tests rouges** :
  - `scan.rs` (entrées enregistrées) : `lsof_records` (deux processus, IPv4 et IPv6 du même port fusionnés, `*:5173`
    → `0.0.0.0`) ; `proc_net_rows` (lignes `0A` gardées, `01` sautées, uid étranger sauté, IPv6 `::1`) ;
    `netstat_rows` (une ligne `ABHÖREN` en allemand gardée par son adresse distante `0.0.0.0:0`, une ligne UDP
    sautée, `[::]:0` gardée) ; `ps_and_cwd_rows`.
  - `attribute.rs` : `cwd_wins_deepest` (espaces `/r` et `/r/wt/a`, dossier `/r/wt/a/src` → `a`) ;
    `boundary_only` (`/repo` ne prend pas `/repo-2/x`) ; `command_fallback` (`node /r/wt/a/server.js` sans dossier
    courant → `a`, `command`) ; `image_on_windows` ; `resolved_paths_match` (dossier temporaire résolu, lien
    `/var` → `/private/var` simulé par un lien symbolique).
  - `identity.rs` : `start_is_stable` (le test lui-même, lu deux fois, même valeur) ; `parses_linux_stat` (copié).
  - `ports/mod.rs` (horloge passée) : `backoff_60s_to_5min` (délais 60, 120, 240, 300, 300 ; `success` remet à zéro) ;
    `cadence_30s_only_when_visible` ; `local_url_rescans_after_1s` ; `unchanged_result_is_silent`.
  - `terminals` : `mentions_local_port_cases` (`http://localhost:5173/` oui, `localhost` sans port non,
    `127.0.0.1:8080` oui, `host:80` non) ; `local_url_throttled` (dix tranches avec une URL en 1 s → un seul signal ;
    `last_activity_at` inchangé).
  - `server.rs` : `upkeep_changed_only_to_upkeep_clients` ; `hello_announces_upkeep_cap`.
  - `tests/upkeep.rs`, un test par OS (aucun `#[cfg]` qui le saute sur l'un des trois) :
    - `listener_attributed_listed_killed`. Le processus d'aide est le binaire de test relancé avec un filtre exact et
      `NYRIS_LISTEN_HELPER=<fichier>`. Il écoute sur `127.0.0.1:0`, écrit son port dans le fichier, puis lit stdin
      jusqu'à la fin, sans dormir. Sous macOS et Linux, son dossier courant est dans un worktree de test ; sous
      Windows, l'exécutable est copié dans le worktree.
    - Ce qu'on vérifie : `PortsList` le rend attribué à l'espace ; `Workspace.ports` contient le port ; `PortKill
      { pid, start }` l'arrête ; un nouveau `PortsList` ne le rend plus.
  - `kill_refuses_reassigned_pid` : `PortKill { pid, start: start + 1 }` → `not_found`, et le processus vit toujours.
  - `kill_refuses_unattributed` : un écouteur hors de tout worktree → `invalid_argument`, et il vit toujours.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes (CI sur les trois OS).
- [ ] **Step 5 :** commit « démon : ports par espace, scanner sur trois systèmes, arrêt sûr ».

### Task 3 : espace disque — parcours, `SpaceScan`, `SpaceReportGet`, `Workspace.disk_bytes`

**Files :** Create `crates/nyris-daemon/src/upkeep/space.rs`, `crates/nyris-daemon/src/db/upkeep.rs` ; Modify
`crates/nyris-daemon/src/{upkeep/mod.rs,db.rs,server.rs,projects/{mod.rs,mutate.rs}}` ; Test : `#[cfg(test)]` de `space.rs`,
`db/upkeep.rs`, `mutate.rs`, `tests/upkeep.rs`.

**Interfaces :**
- Consumes : `Admission`, `Queue::Background` (J5a), `operations::start` (J3c), `git::worktrees` (J3), la table
  `workspace_space` (`0009`).
- Produces :
  - `space.rs` (en-tête : Orca `workspace-reclaimable-bytes.ts`) :
    - `pub(crate) const MAX_LINKED: usize = 200_000; SCAN_LIMIT: Duration = Duration::from_secs(120);` ;
    - `pub(crate) struct Measure { bytes: u64, reclaimable: u64, incomplete: bool }` ;
    - `pub(crate) fn measure(root: &Path, exclude: &[PathBuf], deadline: Instant) -> Measure` (synchrone, appelée dans
      `spawn_blocking` sous un permis `Background`). Les règles :
      - les liens symboliques ne sont jamais suivis ;
      - un dossier compte son propre bloc ;
      - sous Unix, `MetadataExt::{blocks, nlink, dev, ino}` ;
      - sous Windows, `len()`, sans déduplication (décision 8) ;
      - un inode à plusieurs liens compte une fois dans `bytes`, et dans `reclaimable` seulement si tous ses liens
        ont été vus ;
      - au-delà de `MAX_LINKED` inodes liés, le parcours continue sans les noter et marque `incomplete` ;
      - l'échéance marque aussi `incomplete`, et rend ce qui a été compté ;
      - `exclude` reçoit les worktrees logés dans l'espace (`git worktree list`), plus `node_modules/.pnpm` quand
        `node_modules/.modules.yaml` existe.
  - `db/upkeep.rs` :
    - `Db::space_put(&self, ws: &str, m: &Measure, at: i64)` ;
    - `Db::space_all(&self) -> Vec<(String, u64, u64, i64)>` ;
    - `Db::space_forget(&self, ids: &[String])`, appelée **une fois** dans `mutate::forget_rows(db: &Db, ids:
      &[String])` (`mutate.rs:512`), par où passent les cinq chemins qui retirent une ligne d'espace (`add.rs`,
      `create.rs`, `delete.rs`, deux dans `mutate.rs`) : `workspace_space.workspace_id` n'a pas de clé étrangère.
      Même point que `notes_forget` de J5b T8.

    `incomplete` n'est pas gardé en base, puisque `0009` n'a pas la colonne : un résultat incomplet est rangé tel quel
    et marqué dans `SpaceReport` jusqu'à la mesure suivante (mémoire du démon).
  - `upkeep/mod.rs` :
    - `SpaceService` : une file d'espaces mesurés un à un. Chaque mesure range sa ligne, pousse
      `UpkeepChanged{space}`, puis appelle `projects.changed()` (`disk_bytes`).
    - Passage quotidien : au démarrage, puis toutes les 24 h, pour chaque espace dont `scanned_at` a plus de 24 h.
  - `server.rs` :
    - bras 80 : `SpaceScan`, dans `mutates`. Il ouvre une opération J3c `kind: "space_scan"`, libellé « Mesure de
      l'espace disque », progression « 3 / 12 », annulable entre deux espaces, et rend `OperationStarted` (l'app ne
      la montre pas en carte à gauche : tâche 7) ;
    - bras 81 : `SpaceReportGet` rend toutes les lignes de `workspace_space` des espaces encore connus, avec `total`.
  - `snapshot` : `Workspace.disk_bytes` = `bytes` de la ligne, absent sans ligne.
- [ ] **Step 1 : tests rouges** :
  - `space.rs` (dossier temporaire, Unix) :
    - `hard_links_counted_once` (fichier de 64 Kio lié deux fois dans l'espace → compté une fois dans `bytes`, et en
      entier dans `reclaimable`) ;
    - `outside_link_not_reclaimable` (un second lien hors de l'espace → dans `bytes`, pas dans `reclaimable`) ;
    - `symlinks_not_followed` (lien vers un gros fichier extérieur → 0) ;
    - `nested_worktree_excluded` ; `pnpm_store_excluded` ;
    - `deadline_marks_incomplete` (échéance passée → `incomplete`) ;
    - `linked_cap_marks_incomplete` (plafond abaissé par un paramètre de test).
  - `space.rs` (Windows) : `windows_sizes_by_length`.
  - `db/upkeep.rs` : `space_round_trip`, `forget_drops_row`.
  - `mutate.rs` : `workspace_removal_drops_space_row` (ligne `workspace_space` posée, espace retiré par `forget_rows`
    → ligne partie).
  - `tests/upkeep.rs` : `space_scan_reports_and_snapshots` (`SpaceScan` → opération finie, `SpaceReportGet` contient
    l'espace, l'instantané porte `disk_bytes`, et `UpkeepChanged{space}` reçu).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : espace disque par espace, liens physiques comptés une fois ».

### Task 4 : nettoyage, côté lecture — règles d'Orca, fichiers ignorés, preuves, `CleanupPreview`, `CleanupPolicySet`

**Files :** Create `crates/nyris-daemon/src/upkeep/cleanup/{mod.rs,policy.rs,rules.rs,at_risk.rs,evidence.rs}` ;
Modify `crates/nyris-daemon/src/{upkeep/mod.rs,db/upkeep.rs,server.rs,projects/delete.rs,scm/graph/preview.rs,
terminals/mod.rs}` ; Test : `#[cfg(test)]` de `policy.rs`, `rules.rs`, `at_risk.rs`, `evidence.rs`, `tests/upkeep.rs`.

**Interfaces :**
- Consumes :
  - J5a : `GitCmd`, `Queue::Background`, `reader(ctx, workspace_id) -> Result<Reader, v1::Error>` et `Reader { path,
    checkout_id, classified, approved, neutral }` (T3 ; appelé une fois par espace évalué : un dépôt jamais relevé a
    ainsi son `Classified` et son état d'approbation, ce que `Scm::trust_of`, cache rempli par `classify` seul, ne
    donne pas), `read_status(ws, true, &reader.neutral)`, `Db::setting_get` / `setting_put` (T5, `db/scm.rs`, report
    C7) ;
  - J5c : `preview::blocking_keys` ;
  - J3 et J3c : `bases::{detect, pin}` (même résolution que `delete::merged` ; lectures de références seulement, qui
    ne lisent pas l'index et ne lancent aucune commande configurée), la logique de mode de `delete::target`,
    `Terminals::probe` ;
  - `upkeep::shown`, la table `daemon_settings`.
- Produces :
  - `policy.rs` (en-tête : Orca `workspace-cleanup-policy.ts`) :
    - `pub(crate) struct Rules { bot_workspaces: bool, merged: bool, unchanged: TimeRule, inactive: TimeRule,
      inactive_action: InactiveAction, automation_runs: bool, orchestration_workers: bool, keep_when: KeepWhen }` ;
    - `TimeRule { enabled, after_days }`, `InactiveAction::{Delete, Sleep}`, `KeepWhen::{Uncommitted,
      AnyLocalFiles}` ;
    - `pub(crate) const MIN_DAYS: u32 = 1; MAX_DAYS: u32 = 3650;` ;
    - `Rules::default()` reprend Orca, à un écart près : bots activé, le reste désactivé, inchangé 1 jour, inactif
      30 jours avec « supprimer », et **`keep_when = AnyLocalFiles`** (l'écart de la spec) ;
    - `pub(crate) fn normalize(v: &serde_json::Value) -> Rules` : chaque champ réparé seul, un champ absent ou
      invalide prend sa valeur par défaut, et N est arrondi puis borné ;
    - `Rules::{to_proto, from_proto}` ;
    - `pub(crate) fn has_enabled(&self) -> bool`, `has_enabled_general(&self) -> bool` ;
    - lecture et écriture de `daemon_settings` clé `cleanup` par `Db::setting_get` et `Db::setting_put` de J5a
      (`db/scm.rs`).
  - `rules.rs` (en-tête : Orca `workspace-cleanup.ts`, `workspace-cleanup-evaluation.ts`), entièrement pur :
    - `pub(crate) const CLASSIFIER_VERSION: u32 = 2; GRACE: Duration = 1 h;` ;
    - `pub(crate) enum Blocker` avec les 20 valeurs d'Orca :
      - `MainWorktree`, `FolderRepo`, `Pinned`, `ActiveWorkspace`, `RunningTerminal`, `TerminalLivenessUnknown` ;
      - `DirtyEditorBuffer`, `LiveAgent`, `BotWorkActive`, `BotWorkspaceShared` ;
      - `BotStorageUnverified`, `OpenPr`, `SshDisconnected`, `GitStatusError`, `DirtyFiles` ;
      - `IgnoredFiles`, `UnpushedCommits`, `UnknownBase`, `Dismissed`.

      `id()` rend les chaînes d'Orca (`main-worktree`, …). `recent-visible-context` n'y est pas : Orca le calcule
      côté client et ne s'en sert pas comme protection, et rien ne le produit avant J9 (Reports). Une variante jamais
      construite hors test ferait échouer clippy (`-D warnings`).
    - `pub(crate) enum KeepCause` ne garde que les causes que Nyris produit : `not-removable`, `rules-off`, `pinned`,
      `no-rule-matched`, `waiting`, `recently-active`, les causes de `PROTECTIONS`, `git-unknown`,
      `uncommitted-changes`, `archive-script` et `busy` (tâche 5 ; `busy` est propre à Nyris : une opération vit sur
      l'espace au moment de `CleanupRun`, jamais un bloquant de l'aperçu ni une entrée de `PROTECTIONS`). Les causes
      d'Orca liées au réglage par projet, à l'archivage
      et aux espaces dossier multi-dépôts n'y sont pas.
    - `pub(crate) const PROTECTIONS: [(Blocker, KeepCause); 15]`, dans l'ordre exact d'Orca :
      1. `active-workspace` ;
      2. `live-agent` ;
      3. `bot-work-active`, `bot-workspace-shared`, `bot-storage-unverified` ;
      4. `open-pr` ;
      5. `running-terminal`, `terminal-liveness-unknown` ;
      6. `dirty-editor-buffer` ;
      7. `dirty-files`, `unpushed-commits`, `ignored-files` ;
      8. `unknown-base`, `git-status-error`, `ssh-disconnected`.
    - `MergeEvidence { head_in_base: bool, ahead: u32, merged_review: Option<(u32 /* numéro */, bool /*
      contains_head */)> }`. Un tuple et non une structure : avant la tâche 8, rien hors test n'en construit.
    - `pub(crate) fn merge_reasons(m: Option<&MergeEvidence>) -> Vec<Reason>` reprend la règle d'Orca :
      - « fusionné » si la PR fusionnée contient HEAD, **ou** si HEAD est dans la base **et** (`ahead > 0` **ou** une
        PR fusionnée existe) ;
      - sinon « inchangé » si `ahead == 0` ;
      - sinon rien.
    - `pub(crate) fn fingerprint(branch, head, clean: Option<bool>, last_activity_ms: i64) -> String` (version, branche,
      HEAD, `clean`, `dirty` ou `unknown`, jour de la dernière activité).
    - `pub(crate) struct Input { reasons: Vec<Reason>, blockers: Vec<Blocker>, last_activity_ms: i64, git_checked:
      bool, git_clean: Option<bool>, bot_associated: bool }`.
    - `pub(crate) enum Verdict { Delete(Reason), Sleep(Reason), Keep { cause: KeepCause, reason: Option<Reason>,
      waiting: Option<(u32, u32)> } }`.
    - `pub(crate) fn evaluate(i: &Input, rules: &Rules, now_ms: i64) -> Verdict` suit pas à pas `evaluateWorkspaceCleanup`
      d'Orca :
      1. jamais supprimable (`main-worktree`, `folder-repo`) ;
      2. aucune règle active (`rules-off`) ;
      3. épinglé ;
      4. règles : bots, fusionné, inchangé et inactif, ces deux derniers avec leur délai ; sinon `waiting`, la règle la
         plus proche de son seuil ;
      5. **grâce d'une heure** (`recently-active`) ;
      6. protections dans l'ordre de `PROTECTIONS`. La règle des bots saute `ignored-files` et `unpushed-commits`.
         Pour les autres règles, `ignored-files` ne compte que si `keep_when = AnyLocalFiles` ;
      7. sans statut propre frais, `git-unknown` ; statut sale, `uncommitted-changes` ;
      8. sinon l'action : `inactive` avec `Sleep` → `Sleep`, toute autre règle → `Delete`.
    - `Dismissed` est un masque et non une protection, comme chez Orca. `collect` le pousse quand un refus rangé
      correspond, pour que l'aperçu affiche « Écarté ». Un espace écarté avec la même empreinte et la
      même `CLASSIFIER_VERSION` reste dans l'aperçu, marqué `dismissed`, et n'entre jamais dans le plan à confirmer.
  - `at_risk.rs` (en-tête : Orca `worktree-at-risk-local-files.ts`, `regenerable-local-paths.ts`,
    `at-risk-local-files.ts`) :
    - `pub(crate) struct AtRisk { count: u32, sample: Vec<String> /* 3, `.env*` d'abord */, paths: Vec<String> /* ≤
      200 */, complete: bool }` ;
    - `pub(crate) fn is_regenerable(rel: &str) -> bool` couvre la liste d'Orca : les 36 dossiers, les fichiers jetables
      (`.DS_Store`, `Thumbs.db`, `desktop.ini`, `.eslintcache`) et les suffixes (`.pyc`, `.pyo`, `.tsbuildinfo`,
      `.log`). Elle contient les 9 dossiers de la spec (décision 9) ;
    - `pub(crate) async fn read(ws: &Path, main: Option<&Path>, neutral: &Neutral) -> AtRisk` :
      - la liste vient de `ls-files -z --others --ignored --exclude-standard --directory --no-empty-directory`, par
        `GitCmd` en `Background` ;
      - plafonds : 8 s, 5 000 chemins listés, 1 000 entrées visitées, 32 Mio comparés, 4 Mio par fichier ;
      - un lien symbolique est sauvé ; un fichier identique à l'emplacement principal est sauvé ;
      - un dossier est comparé entrée par entrée ;
      - un plafond atteint, une échéance ou un échec donnent `complete: false`, ce qui compte comme à risque.
    - `pub(crate) fn has_risk(a: &AtRisk) -> bool` = `count > 0 || !complete`.
  - `evidence.rs` (en-tête : Orca `workspace-cleanup-git-evidence.ts`, `workspace-cleanup-merge-evidence.ts`,
    `workspace-cleanup-candidate.ts`, `workspace-cleanup-local-evidence.ts`) :
    - Aucune lecture de revue avant la tâche 8 : `collect` ne pousse jamais `open-pr` et laisse `merged_review` à
      `None`. Seule la moitié locale de « PR fusionnée » marche donc (spec §7). La tâche 8 ajoute la lecture.
    - `pub(crate) async fn collect(ctx, ws: &v1::Workspace, rules: &Rules) -> Candidate` construit les bloquants :
      - `main-worktree` et `folder-repo`, par le mode calculé sur les lignes de la base : la logique de
        `delete::target` en sort sous le nom `pub(crate) fn mode_of(ws: &WorkspaceRow, checkout: Option<&CheckoutRow>,
        project: &ProjectRow) -> &'static str`, que `target` appelle. **Jamais `delete::check`** dans l'aperçu : il
        lance un `git status` et lit le script d'archive par le lanceur de J3, hors `background_args` ;
      - `pinned` ;
      - `active-workspace`, si l'espace est dans `upkeep::shown` ;
      - `running-terminal`, si un terminal vivant de l'espace est `Busy` (`Terminals::probe`) ;
      - `terminal-liveness-unknown`, si l'un d'eux est `Unknown` ;
      - puis, seulement quand une règle active peut viser l'espace (Orca `shouldReadWorkspaceCleanupGitEvidence`),
        les preuves git ci-dessous.
    - Preuves git, toutes en `Background` avec le `Reader.neutral` de l'espace (`reader(ctx, &ws.id)` ; un refus de
      `reader` donne `git-status-error`) :
      - **statut** : `read_status` ; un échec donne `git-status-error` ;
      - **base** : `base_ref` de l'espace, sinon la base du projet, sinon la branche par défaut ; introuvable → pas
        de `MergeEvidence` ;
      - **avance** : `ahead = rev-list --count <base>..HEAD` ;
      - **`head_in_base`** = `ahead == 0` ou (`refs/heads/<branche>` égale HEAD **et** `merge-tree --write-tree
        <base> refs/heads/<branche>` en quarantaine rend l'arbre de la base). La preuve n'est tentée que si
        `blocking_keys` est vide ;
      - **non poussé**, dans l'ordre :
        1. HEAD déjà dans la base ou dans une PR fusionnée → rien ;
        2. sinon, avance sur l'amont > 0 → `unpushed-commits` ;
        3. sinon, statut sale → rien ;
        4. sinon `rev-list --count HEAD --not --remotes` : `> 0` donne `unpushed-commits` ; un échec, une échéance
           ou un HEAD illisible donnent `unknown-base` (Orca `readWorkspaceCleanupUnpushedCommitCount`) ;
      - `dirty-files` si le statut n'est pas propre ;
      - `ignored-files` si `has_risk(at_risk::read(ws, main, &reader.neutral))`.
    - `last_activity` = `max(last_activity_at, created_at)`.
    - Toute commande git écrite par J5e passe par `GitCmd` avec `Reader.neutral` ; les commandes qui lisent l'index ou
      fusionnent (`status`, `ls-files`, `merge-tree`) n'ont pas d'autre chemin.
  - `scm/graph/preview.rs` (J5c) : la quarantaine sort de `merge_preview` sous le nom `pub(crate) async fn
    in_quarantine(checkout: &Path, args: &[&str], limit: Duration) -> Result<Output, v1::Error>`. `merge_preview`
    l'appelle, et son comportement ne change pas.
  - `terminals/mod.rs` : `pub(crate) fn live_in(&self, ws: &str) -> Vec<String>` (créée ici : J3 n'a que
    `live_by_workspace() -> HashMap<String, u32>` et `live_count` ; terminaux non sortis de l'espace).
  - `cleanup/mod.rs` :
    - `pub(crate) async fn preview(ctx, refresh: bool) -> v1::CleanupPlan` :
      - `refresh: false` rend le dernier plan gardé en mémoire, **sans lancer git** ; après un redémarrage, il est vide
        (`evaluated_at = 0`) jusqu'au passage suivant. L'app l'appelle à chaque connexion et à chaque
        `UpkeepChanged{cleanup}` ;
      - `refresh: true` évalue maintenant, un espace à la fois, et range le résultat comme dernier plan ;
    - aucune règle générale active **et** aucun espace de bot → aucun espace évalué, sans lancer git. Aucun espace
      n'est de bot avant J13, et `bot_associated` vaut toujours faux. Les branches gardées (tâche 5) restent listées
      par `refresh: true` quelle que soit la politique.
  - `server.rs` : bras 82 (`CleanupPolicySet`, dans `mutates`, normalisé puis rangé, `UpkeepChanged{cleanup}`) et bras
    83 (`CleanupPreview`).
- [ ] **Step 1 : tests rouges** :
  - `policy.rs` : `defaults_are_orca_except_keep_when` ; `normalize_repairs_each_field` (`after_days: 0` → 1, `9999`
    → 3650, `2.6` → 3, `inactive_action: "x"` → `delete`, champ absent → défaut, `bot_workspaces` absent → vrai).
  - `rules.rs` :
    - `fresh_workspace_never_merged` (HEAD dans la base, `ahead = 0`, aucune PR → raison `unchanged`, jamais
      `merged` ; avec seulement « PR fusionnée » active → `Keep{no-rule-matched}`) ;
    - `merged_cases` (PR fusionnée qui contient HEAD → `merged` même si `head_in_base` est faux ; `head_in_base` et
      `ahead = 2` → `merged` ; `head_in_base`, `ahead = 0` et une PR fusionnée → `merged`) ;
    - `protections_follow_orca` (pour chaque paire voisine de `PROTECTIONS`, avec les deux bloquants présents, la
      cause est celle du premier ; le tableau est égal, valeur pour valeur, à celui d'Orca recopié dans le test) ;
    - `bot_rule_skips_ignored_and_unpushed` (raison bot, bloquants `ignored-files` et `unpushed-commits` →
      `Delete(bot)` ; avec `dirty-files` → `Keep{uncommitted-changes}`) ;
    - `ignored_blocks_only_with_any_local_files` ;
    - `no_fresh_status_keeps` (`git_checked` faux → `Keep{git-unknown}`) ;
    - `grace_one_hour` (activité il y a 59 min → `recently-active`) ;
    - `waiting_closest` (inchangé 3 jours sur 5 et inactif 10 sur 30 → `waiting (3, 5)`) ;
    - `not_removable_first`, `pinned_before_rules`, `sleep_action` ;
    - `dismissed_masks_same_fingerprint_only`.
  - `at_risk.rs` (vrai git) :
    - `env_file_blocks` (`.env` ignoré, absent du principal → `count 1`, `sample [".env"]`) ;
    - `regenerable_never_blocks` (`node_modules/`, `target/`, `.DS_Store` ignorés → `count 0`) ;
    - `identical_copy_saved` (`.env` identique dans le principal → 0) ;
    - `incomplete_counts_as_risk` (plafond abaissé → `complete: false`, `has_risk`) ;
    - `symlink_saved`.
  - `evidence.rs` (vrai git, dépôt distant nu en `file://`) :
    - `squash_proof_in_quarantine` (branche fusionnée par squash dans la base → `head_in_base`, et `count-objects`
      inchangé) ;
    - `unapproved_driver_skips_proof` (`merge.x.driver` local non approuvé → `head_in_base` faux, aucun témoin écrit) ;
    - `unpushed_and_unknown_base` (commit local jamais poussé, dépôt sans distant → `unpushed-commits` ; même dépôt
      avec un délai de lecture abaissé à zéro par un paramètre de test → `unknown-base`) ;
    - `busy_terminal_blocks` (sonde `Busy` simulée → `running-terminal`, `Unknown` → `terminal-liveness-unknown`) ;
    - `preview_cached_without_git` (`refresh: false` deux fois → même plan, aucun processus git) ;
    - `no_git_when_rules_off` (politique par défaut, aucun bot → aucun processus git lancé, compté par un faux `git`
      en tête du `PATH`).
  - `tests/upkeep.rs` : `preview_names_env_first` (espace inactif avec `.env` et `notes.txt` ignorés, règle
    « Inactif » à 1 jour, horloge du démon avancée par le réglage de test → `keep_cause: ignored-files`,
    `ignored_paths[0] == ".env"`) ; `policy_set_round_trip`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : règles de nettoyage d'Orca, fichiers ignorés à risque, aperçu ».

### Task 5 : nettoyage, côté écriture — calendrier, plan en attente, `CleanupRun`, veille, branches gardées

**Files :** Create `crates/nyris-daemon/src/upkeep/cleanup/plan.rs` ; Modify
`crates/nyris-daemon/src/{upkeep/{mod.rs,cleanup/mod.rs},db/upkeep.rs,server.rs}` ; Test :
`#[cfg(test)]` de `plan.rs`, `server.rs`, `tests/upkeep.rs`.

**Interfaces :**
- Consumes : `cleanup::{preview, collect, evaluate}` (tâche 4), `delete::{start, check}` (J3c), J5a T5 :
  `journal::{begin, OP_BRANCH_DELETE, label}`, `Pending::finish` et `RefMove` (report C14), `Terminals::live_in`
  (tâche 4), `Terminals::{probe, kill}` (J3 ; `kill(&self, req: v1::TerminalKill)`), `can_sleep` (règle de J3d,
  recopiée côté démon), `WriteGate::{enter, closing}` (J5a T6), `write_lock` (J5a).
- Produces :
  - `plan.rs` :
    - `pub(crate) const FIRST_RUN: Duration = 2 min; EVERY: Duration = 1 h; MAX_GAP: Duration = 12 h;` ;
    - `pub(crate) struct Pending { targets: Vec<CleanupTarget>, branches: Vec<KeptBranch>, hash: String }`. `hash`
      est le SHA-256 des paires (espace, empreinte) et des branches triées (`orca_import::sha256_hex`).
    - Passage planifié : il dresse le plan (`preview`), puis :
      1. il exécute les verdicts `Sleep` tout de suite : chaque terminal vivant et `Idle` de l'espace est fermé par
         `Terminals::kill(v1::TerminalKill { terminal_id, .. })`, et jamais l'espace montré (règle de J3d) ;
      2. il garde les verdicts `Delete` non écartés et les branches gardées dans `Pending` ;
      3. si `Pending` n'est pas vide **et** si son `hash` diffère du report rangé, il le marque en attente et pousse
         `UpkeepChanged{cleanup}`. Tant qu'aucune règle générale n'est active, le passage ne demande rien pour des
         branches seules : elles restent dans l'aperçu manuel.

      Le passage ne supprime jamais rien. `last_run_at` est rangé dans `daemon_settings` clé `cleanup.state`, sous
      `ctx.writes.enter()` (refus `db` à l'arrêt : le passage s'arrête là).
    - `CleanupPlan.pending` vaut vrai tant qu'un plan attend.
  - Branches gardées (spec, J3 décision 13). Une branche entre dans l'aperçu si :
    - elle est locale (`refs/heads/*`) et sans espace ;
    - elle n'est pas extraite ailleurs (`git worktree list`) ;
    - ce n'est pas la branche par défaut ;
    - sa fusion est prouvée : ancêtre de la branche par défaut (`proof: base`), ou PR fusionnée qui contient sa
      pointe (`proof: review`, après la tâche 8). Chacune porte son sha.
    - La preuve d'ascendance est écrite dans `plan.rs` (`merge-base --is-ancestor` par `GitCmd`, base par
      `bases::{detect, pin}`) : `delete::merged` prend un `&WorkspaceRow`, qu'une branche sans espace n'a pas, et
      reste inchangée.
  - `CleanupRun` (bras 84, **hors de `mutates()`**, comme `ProjectClone`) : `ctx.writes.enter()` d'abord, lâché aussitôt
    (arrêt commencé → `db`) ; la réponse `Empty ok` part dès la prise en compte, et le lot court dans une tâche
    détachée. Chaque écriture locale (réglages, journal) prend `ctx.writes.enter()` ; un refus `db` arrête le lot :
    - `later` : `hash` du plan en attente rangé comme report (`cleanup.state.snoozed`), plus d'attente ; le même plan
      n'est plus reproposé, un plan qui change l'est au passage suivant ;
    - `dismiss` : chaque (espace, empreinte) est rangé dans `daemon_settings` clé `cleanup.dismissed`, avec
      `CLASSIFIER_VERSION` ; un espace oublié en est retiré ;
    - `delete` :
      - chaque cible est réévaluée avec des preuves fraîches (`collect` puis `evaluate`), hors de la barrière ;
      - elle n'est supprimée que si le verdict est encore `Delete` **et** si l'empreinte est égale ; sinon elle est
        sautée, avec un `tracing::info!` ;
      - `delete::check` est appelé ici seulement, après la confirmation de l'utilisateur, comme pour une suppression
        manuelle. Un script d'archive non approuvé saute la cible avec la cause `archive-script` (Orca) : elle ne se
        supprime alors que par la vue `space` et le dialogue de J3c ;
      - la suppression passe par `delete::start(ctx, WorkspaceDelete { workspace_id, force: false,
        ignore_archive_failure: false, approved_archive_hash: <celui de check, s'il est approuvé> })`. Chaque
        suppression a donc sa carte d'opération J3c, ses refus et son script d'archive. Refus de `delete::start` :
        `conflict` (une opération vit sur l'espace, `git-*` abandonnée comprise : J5a la garde « en cours » jusqu'à
        la vraie fin de git) → cible **sautée, cause `busy`**, jamais une erreur de lot ; `invalid_argument` (principal
        ou dossier) et `dirty_worktree` → sautée avec la cause du refus ;
      - chaque cible sautée (empreinte changée, script d'archive, `busy`) garde sa cause dans le dernier plan en
        mémoire, visible dans l'aperçu jusqu'au passage suivant ;
    - `branches` :
      - chaque branche est relue (même sha, toujours sans espace, preuve toujours vraie) ;
      - elle est supprimée par `git branch -D` sous `write_lock`, à la façon de `delete::branch_delete` : `enter()`,
        puis l'attente du `write_lock` en `select!` contre `ctx.writes.closing()` (l'arrêt gagne → le lot s'arrête,
        `db`) ;
      - la suppression est inscrite au journal de J5a sous l'espace principal de son emplacement :
        `journal::begin(main_path, main_id, journal::OP_BRANCH_DELETE, journal::label(journal::OP_BRANCH_DELETE, "x"),
        &["refs/heads/x"])` avant, `Pending::finish(ctx)` après (`RefMove { before: Some(sha), after: None }` → `SetRef`
        de `undo::plan`) ; ⌘Z la rend ;
    - à la fin du lot, `UpkeepChanged{cleanup}` part.
  - `upkeep/mod.rs` : la tâche du calendrier tourne sur l'horloge tokio (pausable en test). Au démarrage, si
    `last_run_at` a plus de 12 h, le passage part à 2 min, comme d'habitude (décision 11).
  - `delete.rs` : `check` et `start` sont réutilisés tels quels.
- [ ] **Step 1 : tests rouges** :
  - `plan.rs` (horloge passée, faux `collect`) :
    - `schedule_2min_then_hourly` ;
    - `schedule_never_deletes` (verdict `Delete` → `pending`, aucun appel à `delete::start`) ;
    - `later_snoozes_same_plan` (`later`, puis un passage au même `hash` → pas d'attente ; une empreinte changée →
      attente) ;
    - `sleep_runs_without_asking` (verdict `Sleep`, deux terminaux `Idle` → tous deux fermés, aucune attente ;
      l'espace montré n'est jamais touché) ;
    - `dismissed_leaves_pending`.
  - `tests/upkeep.rs` (vrai git, démon de test par `Home::desktop_git()`) :
    - `CleanupRun` répond avant le lot : chaque test ci-dessous attend d'abord le `UpkeepChanged{cleanup}` de fin de
      lot, puis vérifie ;
    - `run_deletes_confirmed` : espace « inchangé » depuis 2 jours, règle active, horloge avancée ; `CleanupPreview`,
      puis `CleanupRun{delete}` ; l'opération J3c finit, l'espace et son dossier sont partis ;
    - `run_skips_changed_fingerprint` : un commit fait entre l'aperçu et `CleanupRun` → fin de lot, rien n'est
      supprimé ;
    - `untrusted_archive_skipped` : un script d'archive non approuvé → fin de lot, cible sautée, cause
      `archive-script` dans l'aperçu suivant ;
    - `kept_branch_deleted_and_undone` : branche fusionnée sans espace → listée, supprimée, puis `GitUndo` la rend au
      même sha ;
    - `unmerged_branch_never_listed` ;
    - `busy_workspace_skipped` (une `GitRemoteOp` abandonnée vit sur l'espace : `CleanupRun{delete}`, fin de lot →
      espace gardé, cause `busy` dans l'aperçu suivant, les autres cibles supprimées) ;
    - **`shutdown_during_cleanup_run_returns_within_budget`** (lot de deux cibles, `write_lock` d'un emplacement tenu
      par une poussée abandonnée vers un faux `ssh` qui dort, `CleanupRun{branches}` en cours, `Shutdown` → le démon
      sort dans le `harness::wait` de 4 s sous `SHUTDOWN_WAIT`, comme `shutdown_not_blocked_by_abandoned_push` de J5a) ;
    - `server.rs` `cleanup_run_does_not_hold_the_gate` (calqué sur `clone_request_does_not_hold_the_gate` :
      `assert!(!mutates(Some(&run)))`, puis, lot en cours sur une réévaluation qui attend, `state.writes.hold()`
      s'obtient sous 1 s).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : nettoyage planifié, toujours confirmé, branches gardées ».

### Task 6 : app — panneau Ports, cartes, indices ⌘J, ⌘⇧I

**Files :** Create `crates/nyris-app/src/ports_panel.rs` ; Modify `crates/nyris-app/src/{right_bar.rs,daemon_link.rs,
sidebar/{card.rs,view.rs},jump/model.rs,commands.rs,keymap/defaults.rs,menus.rs,shell.rs,main.rs (mod)}` ; Test :
`#[cfg(test)]` de `ports_panel.rs`, `card.rs`, `jump/model.rs`, `commands.rs`, `menus.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `RightBar`, `Panel` (J5a) et le menu de réordonnancement de la bande (J5d tâche 8),
  `Connection::{ports_list, port_kill}`, `UpkeepChanged` relayé par `Link`, `Workspace.ports`, `cx.open_url`,
  `cx.write_to_clipboard`, `menu::confirm` (J3c), `SpaceItem.keywords` (J4d).
- Produces :
  - `right_bar.rs` : `Panel::Ports` (`id()` `"ports"`, `label()` « Ports »), troisième icône dans l'ordre de la spec
    (Modifications, Revue, Ports) ; `right.panel = "ports"`. Démon sans `workspace.upkeep.v1` → icône absente (même
    règle que les autres panneaux).
  - `ports_panel.rs` :
    - `pub(crate) struct PortsPanel` (entité par fenêtre) : `ports_list("", false)` à l'ouverture et à chaque
      `UpkeepChanged{ports}` ; une liste nommée « Ports » groupée par espace, celui de la fenêtre d'abord ;
    - chaque ligne montre `:3000`, l'adresse, le processus et la commande, avec un bouton ⋯ ;
    - `pub(crate) fn url_of(p: &v1::Port) -> String` (pure) → `http://localhost:<port>` ;
    - les actions :
      - « Ouvrir dans le navigateur » ;
      - « Copier l'URL » ;
      - « Arrêter le processus… », qui demande `confirm` « Arrêter node (PID 4242) ? » puis appelle
        `port_kill(pid, start)`. Un refus `not_found` donne le toast « Le processus a déjà changé : rien n'a été
        arrêté » ;
    - les états vides : « Aucun serveur à l'écoute dans cet espace » ; en recul, « Analyse ralentie : prochain essai
      à 14:32 ».
  - `card.rs` : `pub(crate) fn ports_label(n: usize) -> Option<String>` → `None`, « 1 port », « 3 ports ». `view.rs`
    le rend en fin du bloc de la carte, après la pastille de PR de J5d. AccessKit : « 3 ports à l'écoute ».
  - `jump/model.rs` : les mots-clés d'un `SpaceItem` gagnent `3000`, `:3000` et `localhost:3000` pour chaque port.
  - `commands.rs` : « Git » +1, `TogglePortsPanel` « Ouvrir Ports » (spec §5.19 : la catégorie « Git » ouvre
    Modifications, Revue et Ports).
  - `keymap/defaults.rs` : `cmd-shift-i` / `ctrl-shift-i`, global → `TogglePortsPanel` ; une ligne `SPEC`.
  - `menus.rs` : Affichage gagne « Ports » ; `menu_tree_matches_spec` mis à jour au même commit.
  - Tailles du panneau et du compteur par `zoom::scaled`.
- [ ] **Step 1 : tests rouges** :
  - `ports_panel.rs` : `url_is_localhost` ; `grouped_current_first` (faux démon, deux espaces) ;
    `ports_panel_scales_with_zoom` (`set_ui_zoom(2.0)`) ;
    `kill_asks_then_sends_identity` (confirmation, puis `PortKill { pid, start }` reçu par le faux démon) ;
    `kill_refused_toast` ; `refreshes_on_upkeep_changed`.
  - `card.rs` : `ports_label_forms`.
  - `jump/model.rs` : `port_finds_space` (« 5173 » → l'espace qui l'écoute en tête).
  - `shell.rs` : `cmd_shift_i_opens_ports` ; `old_daemon_has_no_ports_icon` ; `every_command_is_wired` ;
    `defaults_cover_spec_table` (ligne Ports).
  - `commands.rs` : « Git » == **31** (30 après J5b et J5c, + 1) ; J5e T8, second à fusionner, réécrit en 32
    (report C11) ; aucun autre décompte, « Fenêtres » compris.
  - `menus.rs` : `menu_tree_matches_spec` (Affichage avec « Ports »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : panneau Ports, compteur des cartes, ports dans ⌘J ».

### Task 7 : app — vue « Espace disque », barre d'état, dialogue de nettoyage, règles

**Files :** Create `crates/nyris-app/src/space/{mod.rs,cleanup_dialog.rs,rules_dialog.rs}` ; Modify
`crates/nyris-app/src/{view_slot.rs,status_bar.rs,daemon_link.rs,commands.rs,menus.rs,shell.rs,main.rs (mod),
sidebar/pending.rs}` ; Test : `#[cfg(test)]` de `space/*`, `view_slot.rs`, `status_bar.rs`, `commands.rs`, `menus.rs`,
`shell.rs`, `sidebar/pending.rs`.

**Interfaces :**
- Consumes :
  - la fabrique de J5b T5 **telle qu'écrite là** (report C2) : `view_slot::make_view(kind, id, extra: &Map<String,
    Value>, doc: &Entity<SpaceDoc>, window, cx: &mut Context<TabArea>) -> Option<AnyView>`, `kind_label`, et
    `Doc::{insert_tab, activate}` ; `nyris_ui::zoom::scaled` ;
  - `Connection::{space_scan, space_report_get, cleanup_preview, cleanup_policy_set, cleanup_run}` ;
  - `UpkeepChanged`, `Workspace.{disk_bytes, last_activity_at, branch}`, `Workspace.review` (J5d, pour la colonne
    PR) ;
  - le dialogue de suppression de J3c (`sidebar/delete.rs`), `status_bar::{Item, Prefs}` (J4d), `Dialog`,
    `Checkbox`, `Switch`, `NumberInput` (gpui-kit).
- Produces :
  - `view_slot.rs` : bras `"space"` de `make_view` (→ `SpaceView`) et `kind_label` gagne `"space" => "Espace
    disque"` (titre d'onglet ; sans lui, le repli donnerait « Space »).
  - `space/mod.rs` : vue `space` (titre d'onglet « Espace disque »), restaurée comme toute feuille `view`.
    - Une table virtualisée (`uniform_list`), triée par taille décroissante. Colonnes : espace, projet, branche, PR
      (`#412` si J5d est là, vide sinon), dernière activité (« il y a 3 j »), taille, récupérable. « ≥ » précède un
      chiffre `incomplete`.
    - Cases de sélection. « Supprimer… » passe par le dialogue de suppression de J3c, un espace après l'autre, avec
      ses confirmations et son script d'archive. Le principal et les espaces dossier n'ont pas de case.
    - Barre d'outils : « Mesurer » (`space_scan([])`), « Aperçu du nettoyage… » et « Règles… ». La progression de
      l'opération `space_scan` (« 3 / 12 », « Annuler ») s'affiche dans cette vue, lue de `ProjectSnapshot.operations`.
  - `sidebar/pending.rs` : `pending_rows` filtre aussi `kind == "space_scan"`, comme `delete` et `git-*` : aucune
    carte en attente à gauche pour une mesure (décision du propriétaire).
    - `pub(crate) fn format_bytes(b: u64) -> String` (pure, unités françaises : « 812 Ko », « 12,4 Go ») ;
      `pub(crate) fn open_space(shell, window, cx)`.
  - `cleanup_dialog.rs` : `pub(crate) fn open_cleanup(plan: v1::CleanupPlan, window, cx)`. Titre : « Supprimer 3
    espaces ? » ; s'il n'y a que des branches, « Supprimer 2 branches ? ».
    - Une ligne par cible : case cochée, nom, projet, raison (« PR #412 fusionnée », « Inchangé depuis 3 jours »,
      « Inactif depuis 40 jours »), taille récupérable.
    - Section « Branches fusionnées sans espace », avec des cases.
    - Section repliée « Gardés (5) » : cause en texte (« Fichiers ignorés : .env, local.json »), avec un bouton
      « Ouvrir l'espace ».
    - « Supprimer définitivement » envoie `cleanup_run { delete: cochés, branches: cochées, dismiss: décochés }`.
      « Plus tard » envoie `cleanup_run { later: true }`. Échap vaut « Plus tard ».
    - Ouverture automatique : sur `UpkeepChanged{cleanup}`, ou à la connexion, `cleanup_preview(false)`. Si
      `pending` est vrai, le dialogue s'ouvre **une seule fois** dans la dernière fenêtre complète active, jamais
      pendant qu'un autre dialogue est ouvert : il est différé jusqu'à sa fermeture.
  - `rules_dialog.rs` : « Nettoyage automatique ». Il lit `CleanupPlan.policy` et envoie `cleanup_policy_set`.
    - Interrupteurs :
      - « Espaces de bot » (activé ; note « Sans effet avant les bots ») ;
      - « PR fusionnée » ;
      - « Inchangé depuis N jours » ;
      - « Inactif depuis N jours », avec « Supprimer » ou « Mettre en veille » ;
      - « Garder les espaces qui ont des fichiers ignorés » (activé).
    - N va de 1 à 3 650 (`NumberInput` borné).
    - Une ligne de texte rappelle « Rien n'est supprimé sans votre confirmation ».
  - `status_bar.rs` : `Item::Disk` (`id` `"disk"`, libellé « Espace disque »). Il affiche « Espaces : 12,4 Go », la
    somme des `disk_bytes` connus ; il est masqué si aucun n'est mesuré. Un clic ouvre la vue. Il entre dans le menu à
    cocher de J4d.
  - `commands.rs` : catégorie « Espaces » +2 : `OpenDiskSpace` « Espace disque » et `OpenCleanupPreview` « Aperçu du
    nettoyage » (dialogue ouvert depuis `cleanup_preview(true)`, même sans plan en attente). Aucun raccourci.
  - `menus.rs` : Affichage gagne « Espace disque » ; `menu_tree_matches_spec` mis à jour au même commit.
  - Tailles de la table, du dialogue et de l'élément de barre par `zoom::scaled`.
- [ ] **Step 1 : tests rouges** :
  - `view_slot.rs` : `space_tab_titled` (`kind_label("space")` → « Espace disque » ; `make_view("space", ..)` →
    `Some`).
  - `space/mod.rs` : `format_bytes_fr` ; `sorted_by_size` ; `incomplete_shows_ge` ; `main_has_no_checkbox` ;
    `delete_goes_through_j3c_dialog` (faux démon : `WorkspaceDeleteCheck`, puis `WorkspaceDelete` avec la
    confirmation de J3c) ; `space_view_restores` (onglet fermé puis harnais relancé → vue `space` revenue) ;
    `space_table_scales_with_zoom` (`set_ui_zoom(2.0)`) ; `scan_progress_in_view` (opération `space_scan` en cours
    → « 3 / 12 » dans la vue).
  - `sidebar/pending.rs` : `space_scan_has_no_pending_card` (opérations `space_scan`, `delete` et `create` →
    seule `create` donne une ligne).
  - `cleanup_dialog.rs` : `title_counts` ; `unchecked_rows_dismissed` (`CleanupRun.dismiss` porte la ligne décochée
    et son empreinte) ; `later_sends_later` ; `escape_is_later` ; `pending_opens_once` (deux `UpkeepChanged` → un
    seul dialogue) ; `waits_for_other_dialog`.
  - `rules_dialog.rs` : `bounds_1_to_3650` ; `round_trip_policy` ; `bots_on_by_default`.
  - `status_bar.rs` : `disk_item_sums_and_hides`.
  - `shell.rs` : `every_command_is_wired`. `commands.rs` : « Espaces » == **2** (J5e seul ; J5e T8 réécrit en 3,
    report C10). `menus.rs` : `menu_tree_matches_spec` (Affichage avec « Espace disque »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : espace disque, dialogue de nettoyage, règles ».

### Task 8 : fusion avec J5d, bout en bout, banc des ports, notices, `features.md`

**Files :** Modify `crates/nyris-daemon/src/upkeep/{mod.rs,cleanup/evidence.rs,cleanup/plan.rs}`,
`crates/nyris-daemon/tests/upkeep.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : `tests/upkeep.rs`,
`shell.rs`.

**Interfaces :**
- Consumes (J5d, fusionné avant cette tâche) : `Workspace.review` (`ReviewSummary`), `Project.forge` (`ForgeRef`),
  `Db::cache_get(provider, host, repo, number)` (`CacheRow.head_sha`), `Forge::refresh_project(&self, project_id)`
  (J5d T4, sans attente, report C8) et
  `GitWatch.visible` gardé par `Scm::watch` (J5d T4).
- Produces :
  - **Rebase** de la branche J5e sur `main` avec J5d fusionné ; les conflits sont réglés selon les Merge notes.
  - `evidence.rs` : `pub(crate) struct ReviewFacts { state: String, number: u32, head_sha: Option<String>, fresh:
    bool }` et `pub(crate) fn review_facts(ctx, ws: &v1::Workspace) -> Option<ReviewFacts>` :
    - `state` et `number` viennent de `Workspace.review` ;
    - `head_sha` vient de `cache_get` ;
    - `fresh` = `!stale` et `fetched_at` de moins de 1 h ;
    - `collect` pousse `open-pr` pour `open` ou `draft` (même vieilli : un état ouvert connu garde l'espace) ;
    - `merged_review` = `(number, head_sha == HEAD)` pour `merged` frais. Un état qui n'est pas frais est inconnu,
      jamais « fusionné » ;
    - le passage planifié et `CleanupPreview { refresh: true }` appellent `Forge::refresh_project` **par projet**
      (un seul par projet qui a un candidat au résumé vieilli), sans l'attendre : l'état frais sert au passage
      suivant (décision 19).
  - Branches gardées : `proof: review` pour une PR fusionnée dont `head_sha` est la pointe de la branche.
  - `upkeep::shown` ajoute `GitWatch.visible` (J5d).
  - Bancs (`#[ignore]`, chiffres au rapport final) : `ports_scan_200_listeners` (macOS ; 200 processus d'aide de la
    tâche 2 ; un scan ≤ 500 ms).
  - Notices : chaque source d'Orca de l'en-tête, créditée dans `THIRD_PARTY_NOTICES.md`.
  - `docs/features.md` : lignes cochées :
    - l. 153, nettoyage automatique (CLI en J8) ;
    - l. 154, espace disque ;
    - l. 156, ports (`nyris ports` en J8, transfert en J11) ;
    - l. 173, sorte d'onglet « espace disque » ;
    - l. 184, barre d'état « Espace disque ».
- [ ] **Step 1 : tests rouges** :
  - `tests/upkeep.rs` :
    - `merged_pr_rule_reads_review_cache` (faux `gh` de J5d : PR fusionnée dont `head_sha` est HEAD, `ahead = 1`
      après un squash → raison `merged`) ;
    - `stale_review_never_merged` (`stale: true` → pas `merged`, seulement la moitié locale) ;
    - `open_pr_blocks` (PR ouverte → `keep_cause: open-pr`) ;
    - `visible_window_drives_port_cadence` (`GitWatch.visible` non vide → scan toutes les 30 s ; vide et aucun
      espace actif → aucun scan) ;
    - `ports_after_merge_end_to_end` (la tâche 2, rejouée sur la branche fusionnée).
  - `commands.rs` : décomptes finaux « Git » == **32**, « Espaces » == **3**, « Hébergeurs » == 7 (reports C10,
    C11) ; `shell.rs` : `every_command_is_wired` ; `menus.rs` : `menu_tree_matches_spec` (Affichage avec « Revue »,
    « Ports », « Espace disque » ; Git avec « Créer la PR »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes ; CI verte sur macOS, Linux et
  Windows.
- [ ] **Step 5 :** commit « entretien : fusion avec les hébergeurs, bout en bout, notices ».

## Merge notes

J5e démarre depuis `main` après la fusion de J4c, J5a (plan amendé, `docs-j5a-derive`, `6a9fc15`), J5b et J5c, tourne
à côté de J5d et fusionne après lui, rebasé sur `main`. Chaque implémenteur relit le fichier avant d'y toucher et vise
des fonctions nommées, jamais des numéros de ligne. Relire en particulier `scm/mod.rs` (`reader`), `journal.rs`
(`OP_*`, `begin`), `operations.rs` (`is_git`, abandon), `projects/mutate.rs` (`forget_rows`), `view_slot.rs` et
`tab_area.rs` (fabrique de J5b T5), `menus.rs` (`menu_tree_matches_spec`) et `windows/` (J4c).

- **Numéros** : la table d'en-tête. J5d prend 70–77, 35–40 et `Workspace` 35–38, ce qui laisse le bloc de J5e
  disjoint. Si J5d a pris l'un de ces numéros entre-temps, J5e, qui fusionne en second, renumérote à la valeur libre
  suivante, puisque le protocole n'est pas publié entre les deux fusions.
- **`daemon.proto`, `project.proto`, `client.rs`, `server.rs` (`CAPABILITIES`, `ClientCaps`, `forwards`,
  `mutates`)** : J5d et J5e ajoutent chacun leurs lignes, et le second à fusionner garde les deux.
- **`right_bar.rs`** : J5d pose le menu de réordonnancement de la bande et l'icône Revue ; J5e ajoute `Panel::Ports`
  en troisième. Si J5e arrive au panneau avant la fusion de J5d, il ajoute sa variante à la bande de J5a, et la fusion
  la range dans le menu de J5d.
- **`status_bar.rs`** : `Item::Forge` (J5d) et `Item::Disk` (J5e), à la fin de `ALL`, dans cet ordre.
- **`view_slot.rs`** : la fabrique de J5b T5 (forme écrite là) gagne `review` (J5d) et `space` (J5e) ; `kind_label`
  gagne `"space" => "Espace disque"` ; on additionne les bras.
- **`menus.rs`** : Affichage gagne « Revue » (J5d), « Ports » et « Espace disque » (J5e) ; « Git » (macOS) gagne
  « Créer la PR » (J5d). `menu_tree_matches_spec` porte les deux ajouts après la fusion.
- **Décomptes de `commands.rs`** (reports C10, C11) : la catégorie « Espaces » n'existe pas avant J5d et J5e, qui la
  créent tous deux. Totaux après les deux fusions :
  - « Espaces » = 1 (J5d) + 2 (J5e) = **3** ;
  - « Git » = 30 (J5a 17, J5b 11, J5c 2) + 1 (J5d) + 1 (J5e) = **32** ;
  - « Hébergeurs » = 7 (J5d).

  Le second à fusionner (J5e T8) additionne. Aucun autre décompte n'est asserté, « Fenêtres » compris.
- **`sidebar/card.rs`, `sidebar/view.rs`** : la pastille de PR (J5d) puis le compteur de ports (J5e), chacun ajouté en
  fin de bloc.
- **`jump/model.rs`** : J5d ajoute `#412` aux mots-clés, J5e les ports ; on additionne.
- **`scm/graph/preview.rs` (J5c)** : J5e en extrait `in_quarantine`, et `merge_preview` l'appelle sans changer de
  comportement. Un appel de J5d à la quarantaine (s'il en a) passe par la même fonction.
- **`Scm::watch`** : J5d y garde `selected` et `visible` ; J5e les lit en tâche 8 sans y toucher avant.
- **`projects/delete.rs` (J3c)** : J5e en sort `mode_of` (appelée par `target`). **`projects/mutate.rs`** :
  `forget_rows` appelle `Db::space_forget` (J5e), à côté de `notes_forget` (J5b T8) ; on additionne.
- **`daemon_settings`** : J5a T5 en pose l'accès (`Db::setting_get` / `setting_put`, `db/scm.rs`) ; J5d y range
  `forge.orca_links_copied` et `forge.refresh`, J5e `cleanup`, `cleanup.state`, `cleanup.dismissed`. Clés disjointes.
- **`server.rs` (`mutates`)** : ni `ReviewAction` (J5d) ni `CleanupRun` (J5e) n'y sont ; à la fusion, vérifier que
  ni l'un ni l'autre n'y est revenu.

## Reports : où ils vont

| Report | Sort |
|---|---|
| `nyris workspace cleanup`, `nyris ports` | J8 (spec §8) |
| Transfert des ports vers une autre machine ; noms d'hôte par worktree | J11 ; J12 |
| Règles « exécutions d'automatisation » et « travailleurs d'orchestration » | J10 et J6 : champs posés, désactivés, sans effet |
| Bloquants `live-agent`, `bot-*`, `dirty-editor-buffer`, `ssh-disconnected` | J6, J13, J9, J11 : dans `PROTECTIONS`, jamais produits avant |
| Bloquant `recent-visible-context` (onglets d'éditeur ou de navigateur visités depuis moins de 24 h, Orca) | J9 ou J12 : absent de l'énum jusque-là (décision 10) |
| Politique de nettoyage par projet (Orca `RepoWorkspaceCleanupPolicy`) | hors spec ; à demander au propriétaire |
| Déduplication des liens physiques sous Windows | quand `std` stabilisera `windows_by_handle` (décision 8) |

## Décisions du planificateur

1. **8 tâches au lieu de 6.** Le contrat passe en tâche 1 : la voie app en dépend, et il ne se découpe pas par
   fonction. Le nettoyage de la spec (tâche 5) se coupe en deux, une lecture (4) et une écriture (5). L'app de la
   spec (tâches 2 et 4) se coupe aussi en deux, Ports (6) et Espace disque avec le nettoyage (7). La spec ne donnait
   pas de tâche au dialogue de confirmation ni aux règles, alors que la décision 20 suppose que le propriétaire peut
   activer « PR fusionnée ».
2. **Numéros : le bloc de la spec**, confirmé par la tête du plan J5d. Le report « `Request` 100+, `Response` 55+ »
   n'a pas servi, puisque la table de J5d était déjà là au moment d'écrire.
3. **`UpkeepChanged { kinds }` remplace `PortsChanged`** au numéro 13 (la spec dit ses noms indicatifs). L'app doit
   apprendre qu'un plan de nettoyage attend, et la spec ne donne qu'un `Event` à J5e. Sans lui, il faudrait que l'app
   interroge le démon toutes les heures, alors que le calendrier est au démon.
4. **« Fenêtre visible » et « espace actif »** se lisent dans l'ensemble `upkeep::shown` :
   - l'espace actif de chaque connexion (`Projects.active`) ;
   - les ensembles `GitWatch` de J5a ;
   - après la fusion, `GitWatch.visible` de J5d.

   Aucune requête nouvelle. *Coût* : avant la fusion, une seconde fenêtre (J4c) ne compte que par son espace actif.
5. **Commandes d'Orca plutôt que la lettre de la spec, à trois endroits** :
   - `lsof -b -O` : sans eux, un montage réseau mort laisse des processus impossibles à tuer ;
   - `netstat -ano` sans `-p TCP` : ce drapeau fait perdre l'IPv6 ;
   - le filtre par adresse distante, parce que la colonne d'état est traduite.

   S'y ajoute `ps` sous macOS pour la ligne de commande : `lsof -Fc` ne rend qu'un nom court.
6. **La relance à 1 s est détectée dans le démon** par une recherche de sous-chaîne dans le flux du PTY, et non par la
   détection de liens de J2c1, qui vit dans l'app et ne s'active qu'au survol. Le démon voit tout le flux, même app
   fermée. *Coût* : une URL coupée entre deux tranches attend le scan de 30 s.
7. **Le plafond de 200 000 entrées porte sur la table des liens physiques**, comme le dit la spec. Orca plafonne
   chaque entrée visitée, et un gros `node_modules` y rend la taille inconnue. Au-delà du plafond, le parcours
   continue et marque `incomplete`.
8. **Windows sans déduplication des liens physiques** : `number_of_links` et `file_index` sont instables dans `std`,
   et aucun crate nouveau n'est permis. La taille est la longueur du fichier, comme le dit la spec.
9. **Liste régénérable : celle d'Orca en entier**, à la place des 9 dossiers nommés par la spec, qu'elle contient.
   Elle compte 36 dossiers, les fichiers jetables (`.DS_Store`, `Thumbs.db`, `desktop.ini`, `.eslintcache`) et les
   suffixes `.pyc`, `.pyo`, `.tsbuildinfo` et `.log`. Avec 9 dossiers seulement, un `.DS_Store` ignoré, écrit par le
   Finder et différent de celui de l'emplacement principal, bloquerait l'espace pour toujours sous macOS. **À relire
   par le propriétaire.**
10. **Ordre des bloquants : le tableau `PROTECTIONS` d'Orca**, qui teste le code. La liste de la spec s'en écarte sur
    deux points, faute d'avoir vu l'évaluateur :
    - `recent-visible-context` n'est pas une protection chez Orca : il est calculé côté client, et il ne peut pas se
      produire avant J9 ou J12 ;
    - `dismissed` est un masque par empreinte et version, pas une protection.

    L'évaluateur reprend aussi deux étapes que la spec ne nomme pas : `waiting` et la grâce d'une heure.
11. **« Jamais plus de 12 h d'écart »** : `last_run_at` est rangé. Au démarrage, un passage dû part à 2 min comme
    d'habitude, sans rattrapage en rafale.
12. **« Plus tard » range le `hash` du plan en attente.** Le même ensemble (espace, empreinte) n'est plus reproposé,
    et un plan qui change l'est au passage suivant. Une ligne décochée au moment de « Supprimer définitivement » est
    écartée avec son empreinte (`dismiss`), comme le « Ignorer » d'Orca.
13. **`CleanupRun` réévalue chaque cible avec des preuves fraîches** et saute toute empreinte changée, ainsi que tout
    espace où vit une opération (`conflict` de `delete::start` → cause `busy`, amendement). Il supprime par
    `delete::start` de J3c, ce qui garde le script d'archive et son empreinte approuvée. `delete::check` n'est appelé
    qu'ici, après confirmation : dans l'aperçu horaire, il lancerait `git status` et lirait le script par le lanceur
    de J3, hors neutralisation. Un script non approuvé garde l'espace (cause `archive-script` d'Orca) : il ne se
    supprime que par la vue et le dialogue de J3c.
14. **« Mettre en veille » est exécuté par le démon** : J3d le fait dans l'app, et l'app peut être fermée. Le démon
    ferme les terminaux `Idle` de l'espace par `Terminals::kill`, jamais ceux de l'espace montré. Un terminal `Busy`
    bloque déjà par `running-terminal`.
15. **Annulation des branches gardées** : le journal de J5a est indexé par espace, donc l'entrée va sous l'espace
    principal de l'emplacement.
16. **`PortKill` exige une attribution fraîche**, comme Orca exige une attribution récente avant SIGTERM : le PID
    doit figurer dans le dernier scan. Le signal est SIGTERM, sans SIGKILL ensuite.
17. **Test des ports sous Windows : l'exécutable d'aide est copié dans le worktree.** Sans dossier courant ni ligne de
    commande, l'image est le seul indice d'attribution que la spec donne.
18. **J5d est câblé en tâche 8, après rebase.** Jusque-là, aucune lecture de revue : il n'y a ni `open-pr` ni preuve
    de PR, et seule la moitié locale de « PR fusionnée » marche (spec §7). `ReviewFacts` naît en tâche 8 : définie
    plus tôt, elle ne serait jamais construite hors test, et clippy échouerait. Un état de revue de plus d'une heure,
    ou `stale`, compte comme inconnu ; il ne sert jamais à conclure « fusionné ».
19. **Rafraîchir sans attendre, par projet.** La note de fusion de J5d dit que `CleanupPreview` envoie `ForgeRefresh`
    « avant de conclure ». Ici, le rafraîchissement est demandé sans l'attendre, et l'état frais sert au passage
    suivant : attendre une lecture réseau rendrait l'aperçu lent hors ligne. La demande se fait par projet, pour que
    50 espaces inactifs restent sous les 20 lectures comptées par 5 min et par hôte de J5d.
20. **`CleanupPreview { refresh: false }` ne lance jamais git** : il rend le dernier plan en mémoire. L'app l'appelle à
    chaque connexion et à chaque événement, et une évaluation complète coûte jusqu'à 8 s de comparaison de fichiers
    par espace.
21. **Le signal d'URL locale ne passe pas par `Activity`**, mais par un `Notify` limité à un signal par terminal toutes
    les 5 s : un serveur qui écrit son URL à chaque requête ferait perdre des `Started` et des `Typed`, donc fausserait
    `last_activity_at`, l'entrée de la règle « Inactif ».
22. **`CleanupRun` hors de `mutates()`** (amendement, décision du propriétaire) : un lot enchaîne réévaluations (jusqu'à
    8 s par espace), `delete::start` et `git branch -D` sous `write_lock` ; dans `WriteGate::run`, l'arrêt du démon
    attendrait tout le lot, voire une poussée abandonnée qui tient le verrou. Le lot court dans une tâche, seules les
    écritures locales prennent la barrière, et l'attente du verrou se fait contre `WriteGate::closing()`.
23. **`busy` = cause de saut, pas un bloquant** (amendement) : une opération en cours se lit au moment de `CleanupRun`.
    En faire un bloquant de l'aperçu ajouterait une entrée hors du tableau `PROTECTIONS` d'Orca, que
    `protections_follow_orca` fige valeur pour valeur.
24. **Oubli d'un espace par `mutate::forget_rows`** (amendement) : c'est le seul point par où passent les cinq chemins
    qui retirent un espace, et `workspace_space` n'a pas de clé étrangère.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J5 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- Lancer `npm run dev` dans un espace. Dans les 30 s (ou 1 s après l'URL affichée), la carte montre « 1 port » et ⌘⇧I
  le liste. Ouvrir dans le navigateur, puis Arrêter.
- ⌘J, taper « 5173 » : l'espace vient en tête.
- Onglet « Espace disque » : tri, « Mesurer », puis la suppression d'un espace par le dialogue de J3c.
- Activer « Inchangé depuis 1 jour », attendre le passage (ou relancer le démon) : le dialogue « Supprimer N
  espaces ? » s'ouvre. Tester « Plus tard », puis « Aperçu du nettoyage » et « Supprimer définitivement ».
- Un espace avec un `.env` ignoré : gardé, avec « Fichiers ignorés : .env ».
- Une PR fusionnée sur GitHub (après J5d) : la règle « PR fusionnée » la propose.
- VoiceOver sur le panneau Ports et sur le dialogue ; thèmes clair et sombre.
