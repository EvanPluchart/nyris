# J14c — Mises à jour, santé et retour arrière : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième plan de la chaîne de sortie (spec §10.1). Part de J14a et J14b fusionnés ; tourne en parallèle
de J14f et J14h. Dès sa fusion, chaque fusion sur `main` produit une Nightly que le programme de mise à jour pose.
Numéros : table de `2026-12-28-j14a-socle.md` (`Request` 395–396, `Response` 184, `Event` 66, capacité `update.v1`).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14C`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « Nyris vérifie chaque mise à jour avant de la poser, garde la version précédente, y revient seul si la
nouvelle ne démarre pas, et ne ferme aucun terminal sans accord » (spec §1, §5.6, §5.7).

**Architecture :**
- **Protocole** : section `// J14c (update.v1)` d'`update.proto` ; `Request` 395 `update_op`, 396 `daemon_restart` ;
  `Response` 184 `update_state` ; `Event` 66 `update_changed`.
- **Démon** : module neuf `crates/nyris-daemon/src/update/{mod.rs,check.rs,download.rs,apply_macos.rs,
  apply_windows.rs,apply_linux.rs,pending.rs,rollback.rs,schedule.rs,restart.rs,blocking.rs}` ; `db/update.rs`
  (tables `update_channels`, `update_skipped`, `update_downloads` de `0019`) ; `main.rs` (lecture de `pending.json`
  avant la base) ; `db.rs` (copie `VACUUM INTO` avant migration).
- **Runtime** : `nyris_runtime::release` (J14b) ; `crates/nyris-runtime/src/stable_copy.rs` (bascule `bin/current`).
- **App** : `crates/nyris-app/src/update/{mod.rs,pill.rs,banner.rs,page.rs}` (pastille, barre d'état, bandeaux, page
  Mises à jour) ; `status_bar.rs` (élément « Mise à jour ») ; `sidebar/` (pastille en bas).
- **CLI** : `crates/nyris-cli/src/update.rs` : `nyris update status|check|install|rollback|channel`, `nyris daemon
  restart [--pty-host]`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, tokio 1.54, rusqlite 0.44 ; `net::fetch` (J14a) ;
`nyris_runtime::release` (J14b) ; `sha2` ; macOS `codesign`, `spctl`, `ditto` (outils du système, lancés sans shell) ;
Windows `WinVerifyTrust` (`windows` 0.57). Aucun crate neuf.

**Spec :** §2 objectif 3 ; §4.2, §4.6 ; §5.1 ; §5.5 (lecture, fraîcheur, après téléchargement) ; §5.6 en entier ;
§5.7 en entier ; §5.22 lignes J14c ; §5.23 (tables de J14c) ; §5.24 lignes J14c ; §6 (vérification, pose) ; §7
(pastille) ; §8 (mises à jour) ; §9 (`update_apply_*`, `migration_copy_before_upgrade`) ; §11.1 l. 786, 798, 802–804 ;
§12 Rulings 6, 10, 16–22 ; §13 Q9.

**Sources (MIT) :** Orca `aa011193` : `src/shared/updater/{automatic-update-mode,update-delay,release-channel}.ts`
(modes, délais, canaux), `src/main/updater/lifecycle/{updater-scheduling,automatic-install-blocking-work,
updater-install-admission}.ts` (cadence 24 h, nouvel essai 1 h doublé jusqu'à 6 h, travail qui bloque la pose
automatique), `updater-daemon-protocol-hold` (règle de retenue), `releases/updater-release-delay.ts` (« une date inconnue
échoue fermée »), `local-builds/`, `macos-update-requirement/`. En-tête de chaque fichier repris.

## Amendements de la relecture (spec §14, font foi sur les tâches)

- **R26 — tâche 0 (avant tout)** : essai jetable sur macOS 14 et 15 (à faire par le propriétaire ou sur un runner `macos-latest`) : un binaire ad hoc peut-il renommer `/Applications/Nyris.app` (protection « App Management ») ? Résultat écrit dans `docs/release/README.md` ; refus → la pose macOS au chemin B passe en `notify` + ouverture du `.dmg` (branche de la tâche 5, test `app_management_refusal_falls_back`).
- **R1 — copie stable et identité de l'app** (tâche 4 étendue) : `Paths::bin_dir()` (R2 : `data_local_dir`, partagé ; `$NYRIS_HOME/bin` si `NYRIS_HOME` explicite) ; l'app, à chaque lancement, compare `bin/current` à sa version (`install.json`) et copie puis bascule si `current` est plus ancien ou absent ; `client::daemon_binary()` et `pty_host::default_binary()` lancent `bin/current/…` s'il existe, sinon le voisin ; `hook_binary()` vise `bin/current/nyris` ; `bin/apps.json` (racines d'app admises, chemins canoniques) écrit par la pose et par l'app, lu par la règle d'identité de J8a (test `app_identity_from_apps_json`, `daemon_binary_prefers_current`, `app_copies_when_current_older`).
- **R1 — `--boot` et sentinelle** (tâche 8) : `bin/boot/nyris-daemon --boot` (copié une fois, jamais remplacé par une pose ordinaire) lit `bin/boot.json` (démarrages ratés de `current` dans la fenêtre) et lance `bin/current` ou, au troisième échec dans les 15 min, `bin/previous` ; le service utilisateur (J14h) et l'app lancent toujours `--boot` ; aucune dépendance à un « `OnFailure` » de launchd.
- **R6** : `trust.json` (à côté de `bin/`, dossier `update/`) garde `keys_seq`, le plus haut `published_at` par canal, les versions écartées et le niveau de signature installé, écriture atomique ; `update_channels` et `update_skipped` ne sont plus que l'affichage ; test `restore_db_does_not_lower_replay_guard`.
- **R5** : « migration de moins de 15 min » se lit dans `schema_migrations.applied_at` (posé par J14a) ; « plus récent » par ensemble et `READS_NEWER: &[i64]` compilé (tâche 3).
- **R7** : `UpdateOp` : la variante 7 `UpdateMarkOk` est **retirée** (numéro réservé) ; 9 `AppIdle { int64 idle_since_ms = 1; repeated string blocking = 2; }` (remplace `UpdateIdle`) ; 10 `ApplyAck { bool accept = 1; string reason = 2; }` ; phase `apply_requested` ; le démon tient seul les compteurs de lancement de l'app (succès = poignée de main de l'app) ; tests `app_refuses_apply_when_blocked`, `apply_requested_then_ack`.
- **R24** : comparaison de versions par canal (`newer_in_channel` de J14b) ; changer de canal attend que le canal visé dépasse l'installée ou passe par un geste humain.
- **R14** : la page Mises à jour s'enregistre par `register_block(Page::Updates, …)` de J14a (plus d'attente de J14e).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → (5 ∥ 6 ∥ 7) → 8 → 9 → 10 → 11 → 12**. 5, 6, 7 (pose par OS) sont disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{update,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon | 2, 3, 4 | `nyris-daemon/src/{update/{check,download,schedule,pending}.rs,db/update.rs,db.rs,main.rs}` |
| 3 | démon | 5, 6, 7 | `update/apply_{macos,windows,linux}.rs`, `nyris-runtime/src/stable_copy.rs` |
| 4 | démon | 8, 9 | `update/{rollback,restart,blocking}.rs` |
| 5 | app | 10 | `nyris-app/src/{update/*,status_bar.rs,sidebar/*,settings_window/*}` |
| 6 | CLI | 11 | `nyris-cli/src/update.rs`, guide |
| 7 | seule | 12 | bout en bout, notices, `features.md` |

## Global Constraints

**Vérification (spec §5.5, §5.6)**
- « signature par la clé du canal, non révoquée ; `schema` connu ; `channel` égal au canal demandé ; `version`
  strictement plus grande que l'installée, sauf retour arrière humain ; `published_at` ≤ maintenant + 1 jour et ≥ le plus
  haut `published_at` déjà vu ; … chaque `signing` ≥ celui de la version installée » : par `verify_manifest` de J14b,
  jamais réécrit.
- « sans fraîcheur valide, pas de pose ».
- « revérifier juste avant la pose (somme, puis signature du système au chemin A), puis déplacer et faire le `rename` ».
- Au chemin B, `codesign --verify` d'une signature ad hoc « ne compte pas ».

**Pose et santé (spec §5.6, §5.7)** : ordre macOS (1)–(5) mot pour mot ; « relance l'app par son chemin absolu » ;
`pending.json` `{ from, to, posed_at, daemon_starts, app_launches, daemon_ok, app_ok }` ; fenêtre de 15 min ; trois
démarrages du démon, deux lancements de l'app ; « le démon précédent (macOS, Linux) ou le lanceur stable (Windows),
jamais la version posée » ; « copie `VACUUM INTO` par l'exécuteur de migrations lui-même » ; « schéma plus récent par
ensemble ».

**Terminaux** : aucune pose ni aucun retour qui ferme un terminal sans geste ; règle de retenue du pty-host ; `nyris
daemon restart` garde les terminaux.

**Réglages** : `update.mode` (`off` | `notify` défaut | `auto`), `update.delay_days` (0, 1, 3, 7, 14, 30 ; ≤ 90),
`update.channel` (`stable` défaut | `rc` | `nightly`) ; politique : `updates.mode`, `updates.allowed_channels` (J14a)
s'appliquent ; `DO_NOT_TRACK` coupe la vérification automatique (spec §5.13).

**Gestes humains** : `install`, `rollback`, `channel`, `install --local`, `daemon restart --pty-host` : sortie 3 depuis un
agent.

**Interface** : pastille et bandeaux en couleurs d'information, d'avertissement ou d'erreur, **jamais ambre** ; tailles
par `zoom::scaled` ; textes français.

**Budgets (§6)** : 1 vérification par 24 h ; manifeste ≤ 64 Kio en 10 s ; paquet ≤ 400 Mio en 30 min ; somme de 200 Mio
< 2 s ; nouvelle app peinte < 10 s après la fermeture ; lecture de `pending.json` < 5 ms.

**Machine et tests** : portes de J14a ; porte Windows sur toute tâche du démon ; tous les tests de pose travaillent dans
un `NYRIS_HOME` et une fausse racine d'installation temporaires, avec un faux `codesign` / `ditto` (binaire de test de
`nyris-fake-forge`) ; aucun test ne remplace une vraie app ni ne touche le réseau.

## Review Focus

1. **Un paquet remplacé entre la vérification et la pose n'est jamais posé.** → tâche 5
   (`apply_reverifies_and_refuses_swapped_bundle`).
2. **Trois démarrages ratés du démon dans la fenêtre font revenir la version précédente, exécutée par le démon
   précédent ; hors fenêtre, rien ne revient seul.** → tâche 8 (`daemon_crash_loop_rolls_back`,
   `no_auto_rollback_after_window`).
3. **Un agent qui réécrit `pending.json` ne fait revenir qu'à la version gardée, et seulement dans la fenêtre.** → tâche
   8 (`forged_pending_cannot_go_older`).
4. **La base est copiée avant toute migration**, quel que soit le chemin de la mise à jour. → tâche 3
   (`migration_copy_before_upgrade`).
5. **Aucune pose ne ferme un terminal** ; un pty-host d'un nouveau protocole attend le geste ou l'absence de terminaux. →
   tâche 9 (`pty_host_not_replaced_with_live_terminals`, `restart_keeps_terminals`).

---

### Task 1 : contrat `update.v1`

**Files :** Modify `proto/nyris/v1/{update.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Produces (`update.proto`, section `// J14c (update.v1)`) :
  - `UpdateOp { oneof op { UpdateStatusReq status = 1; UpdateCheck check = 2; UpdateDownload download = 3; UpdateApply
    apply = 4; UpdateRollback rollback = 5; UpdateSetChannel set_channel = 6; UpdateMarkOk mark_ok = 7;
    UpdateInstallLocal install_local = 8; UpdateIdle idle = 9; } }` ; `UpdateCheck { bool manual = 1; }` ; `UpdateDownload { string version =
    1; }` ; `UpdateApply { string version = 1; bool restart_app = 2; }` ; `UpdateRollback { bool restore_db = 1; }` ;
    `UpdateSetChannel { string channel = 1; }` ; `UpdateMarkOk { string who = 1; }` (`"app"`) ; `UpdateInstallLocal {
    string app_path = 1; bool accept_unsigned = 2; }` ; `UpdateIdle { int64 idle_since_ms = 1; }` (envoyé
    par l'app, mode `auto`) ;
  - `UpdateState { string installed = 1; string channel = 2; string mode = 3; uint32 delay_days = 4; string phase = 5; /*
    idle | checking | available | downloading | verifying | ready | applying | failed | blocked_os | security_required */
    string available = 6; string notes_url = 7; uint64 bytes_done = 8; uint64 bytes_total = 9; string error_code = 10;
    string error_detail = 11; int64 last_check_at = 12; string previous = 13; bool can_rollback = 14; bool
    rollback_restores_db = 15; int64 db_copy_at = 16; string min_os_required = 17; bool pty_restart_needed = 18; uint32
    live_terminals = 19; bool local_build = 20; string blocked_by = 21; }` ;
  - `DaemonRestart { bool pty_host = 1; bool dry_run = 2; }` (réponse `ok` ; `dry_run` → `UpdateState` avec
    `live_terminals` et `pty_restart_needed`) ; `UpdateChanged { UpdateState state = 1; }` ;
  - `daemon.proto` : `Request` 395, 396 ; `Response` 184 ; `Event` 66 ; `CAP_UPDATE = "update.v1"` ;
  - `client.rs` : `update_op(&self, op: v1::update_op::Op) -> Result<v1::UpdateState, ClientError>`,
    `daemon_restart(&self, pty_host: bool, dry_run: bool) -> Result<Option<v1::UpdateState>, _>` ;
  - `server.rs` : `UpdateApply`, `UpdateRollback`, `UpdateSetChannel`, `UpdateInstallLocal`, `DaemonRestart { pty_host:
    true }` refusés depuis un agent ou une CLI d'agent (`human_required`) ; bras → `unsupported` jusqu'aux tâches.
- [ ] **Step 1 : tests rouges** : `update_messages_roundtrip` ; `update_methods_need_cap` ; `update_apply_needs_human`
  (connexion d'agent → `human_required`) ; `hello_ack_announces_update`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 update_ hello_ack_announces_update` → FAIL.
- [ ] **Step 3–4 :** écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : update.v1 ».

### Task 2 : vérifier (cadence, canaux, délai, fraîcheur, version minimale)

**Files :** Create `crates/nyris-daemon/src/update/{mod.rs,check.rs,schedule.rs}`, `crates/nyris-daemon/src/db/
update.rs` ; Modify `crates/nyris-daemon/src/net/hosts.rs` (hôtes de stockage réels de l'usage `Update`) ; Test :
`#[cfg(test)]`, `crates/nyris-daemon/tests/update.rs` (neuf, faux `curl` de J14a).

**Interfaces :**
- Consumes : `net::fetch(Usage::Update)`, `release::{verify_manifest, verify_freshness, verify_rotation, Trust, Seen}`,
  `InstallInfo` (J14b), `SettingsStore` et `Policy` (J14a).
- Produces :
  - `pub struct Updater { … }` (un par démon) ; `Updater::check(&self, manual: bool) -> Result<UpdateState, UpdateError>` :
    lit `keys.json` (rotation, `seq` gardé dans `meta` `update.keys_seq`), le manifeste et sa signature, puis
    `freshness.json`, aux URL fixes `https://github.com/<propriétaire>/nyris/releases/download/channel-<canal>/<fichier>`
    (propriétaire compilé) ; met à jour `update_channels` ;
  - délai : `fn offered(manifest, delay_days, now) -> bool` (« date inconnue échoue fermée », `security` passe outre) ;
    `min_os` comparé à `InstallInfo.os_version` → phase `blocked_os` et avis unique par version ; `min_safe_version` →
    `security_required` ;
  - `schedule.rs` : première vérification 2 min après le démarrage, puis 24 h ; échec : 1 h, 2 h, 4 h, 6 h ; `off`, la
    politique ou `DO_NOT_TRACK` → aucune vérification automatique (« Vérifier maintenant » reste) ; horloge injectée ;
  - `UpdateChanged` diffusé à chaque changement de phase.
- [ ] **Step 0 :** relever sur une publication RC réelle de J14b (ou, à défaut, la documentation de GitHub) les hôtes
  vers lesquels `releases/download` redirige ; les écrire dans `hosts.rs` avec un commentaire daté.
- [ ] **Step 1 : tests rouges** : `check_offers_newer_stable` ; `check_ignores_rc_on_stable` ;
  `rc_to_stable_never_goes_down` (installé `1.1.0-rc.2`, Stable `1.0.3` → rien) ; `delay_hides_fresh_release` ;
  `unknown_date_fails_closed` ; `security_bypasses_delay` ; `no_freshness_no_offer` (phase `failed`, code
  `update_stale`) ; `min_os_blocks_and_notifies_once` ; `schedule_backoff_1_2_4_6h` ; `off_mode_never_checks` ;
  `do_not_track_stops_auto_checks` ; `policy_channel_not_allowed` ; `rotation_applied_and_seq_kept`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test update --
  --test-threads=3 check_ rc_to_stable delay_ unknown_date security_ no_freshness min_os schedule_ off_mode
  do_not_track policy_channel rotation_` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « mises à jour : vérification ».

### Task 3 : télécharger, vérifier, préparer ; copie de la base avant migration

**Files :** Create `crates/nyris-daemon/src/update/download.rs` ; Modify `crates/nyris-daemon/src/db.rs` ; Test :
`tests/update.rs`, `tests/db.rs`.

**Interfaces :**
- Produces :
  - `Updater::download(&self, version) -> Result<PathBuf, UpdateError>` : `net::fetch(Dest::File { resume: true })` dans
    `<NYRIS_HOME>/update/<version>/` (0700), `max_bytes` = `size` du manifeste, `max_time` 30 min ; puis taille, SHA-256,
    signature du système (tâche 5/6 : `os_verify(path, installed_signing) -> Result<(), UpdateError>`, au chemin B
    rien) ; préparation (macOS `ditto -x -k` dans le même dossier) ; ligne `update_downloads` tenue à jour ; échec →
    dossier supprimé ;
  - `db.rs` : avant d'appliquer une migration, si la base contient déjà des tables (pas une base neuve) :
    `VACUUM INTO '<NYRIS_HOME>/update/previous/nyris.db'` (fichier précédent remplacé ; heure écrite dans `meta`
    `update.db_copy_at`) ; « plus récent par ensemble » : une base dont `schema_migrations` contient une version absente
    de `MIGRATIONS` n'est pas ouverte (`DbError::NewerSchema`), sauf binaire compilé avec `reads_newer_schema`.
- [ ] **Step 1 : tests rouges** : `download_resumes_after_cut` ; `download_bad_sha_deleted` ;
  `download_too_large_refused` ; `migration_copy_before_upgrade` (base à la plus haute version moins une → ouverte →
  `update/previous/nyris.db` existe et a l'ancien schéma) ; `fresh_db_not_copied` ; `unknown_migration_refuses_open`
  (une ligne `schema_migrations` 99 → `NewerSchema`).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « mises à jour : téléchargement et
  copie de la base ».

### Task 4 : `pending.json` et santé (démon et app)

**Files :** Create `crates/nyris-daemon/src/update/pending.rs`, `crates/nyris-runtime/src/stable_copy.rs` ; Modify
`crates/nyris-daemon/src/main.rs` ; Test : `#[cfg(test)]`, `tests/update.rs`.

**Interfaces :**
- Produces :
  - `pub struct Pending { from: String, to: String, posed_at: i64, daemon_starts: u32, app_launches: u32, daemon_ok: bool,
    app_ok: bool }` ; `pending::read(home) -> Option<Pending>` (illisible → ignoré et journalisé) ; `pending::bump_daemon
    (home)` (écriture atomique) ; `pending::mark(home, who)` ; supprimé quand les deux sont vrais ;
  - `main.rs` : avant d'ouvrir la base, `bump_daemon` ; `daemon_ok` posé après la poignée de main avec le pty-host et les
    migrations ;
  - le démon compte les lancements de l'app qu'il fait lui-même (relance après pose) : sans `UpdateMarkOk { who: "app" }`
    dans les 60 s → `app_launches` +1 ; l'app envoie `UpdateMarkOk` après sa première image si `pending` existe
    (`UpdateState.phase == applying` à la connexion) ;
  - `stable_copy.rs` : `pub fn install(home, version, binaries: &[&Path]) -> io::Result<()>` (copie dans
    `bin/<version>/`) ; `pub fn switch(home, version) -> io::Result<()>` (`bin/previous` ← cible actuelle de
    `bin/current`, puis `bin/current` → `bin/<version>` : lien créé à côté puis `rename` ; Windows : fichier `current`
    texte) ; `pub fn current(home) -> Option<String>`.
- [ ] **Step 1 : tests rouges** : `pending_roundtrip` ; `pending_bump_atomic` ; `pending_removed_when_healthy` ;
  `app_not_marked_counts_failure` (horloge injectée) ; `switch_keeps_previous` ; `switch_is_atomic` (lien temporaire puis
  `rename` : à aucun moment `bin/current` n'est absent).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « mises à jour :
  santé et copie stable ».

### Task 5 : pose sur macOS (rôle de ShipIt)

**Files :** Create `crates/nyris-daemon/src/update/apply_macos.rs` ; Test : `tests/update.rs` (`#[cfg(target_os =
"macos")]` pour les appels réels de `codesign` ; la logique sur faux outils partout).

**Interfaces :**
- Produces : `apply_macos(ctx: &ApplyCtx) -> Result<(), UpdateError>` : attendre la fin de l'app (pid connu de la
  connexion `Desktop`, 10 s ; au-delà : `update_app_still_running`) → revérifier (somme de l'archive, `codesign --verify
  --deep --strict`, `spctl --assess --type execute` et identifiant d'équipe compilé au chemin A) → `rename(/Applications/
  Nyris.app → <NYRIS_HOME>/update/previous/Nyris.app)` (même volume, sinon `/Applications/.Nyris-previous.app`) →
  `rename(.Nyris-<v>.app → Nyris.app)` → `stable_copy::install` + `switch` → `pending.json` → relance de l'app par
  `<racine>/Contents/MacOS/nyris-app` → arrêt propre du démon ; `/Applications` non inscriptible → mode `notify`,
  « Installer » ouvre le `.dmg` (`open <dmg>`) ; `os_verify` pour la tâche 3.
- [ ] **Step 1 : tests rouges** (fausse racine) : `apply_moves_previous_and_installs` ;
  `apply_reverifies_and_refuses_swapped_bundle` (le `.app` préparé modifié après la vérification → refus, rien déplacé) ;
  `apply_waits_for_app_exit` ; `apply_readonly_applications_falls_back_to_notify` ; `apply_relaunches_by_absolute_path`
  (le faux lanceur reçoit le chemin absolu) ; `team_id_mismatch_refused` (faux `codesign -dv`).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « mises à jour : pose sur macOS ».

### Task 6 : pose sur Windows

**Files :** Create `crates/nyris-daemon/src/update/apply_windows.rs` ; Test : `#[cfg(test)]` (logique portable),
`#[cfg(windows)]` pour `WinVerifyTrust`.

**Interfaces :**
- Produces : `apply_windows(ctx)` : revérifier l'installateur (somme ; `WinVerifyTrust` et sujet compilé au chemin A,
  délai 30 s → `update_os_signature_blocked`, message de la spec) → lancer `<setup>.exe /S` (pas de shell) → l'installateur
  écrit `app-<v>\` et bascule `current` ; le démon fait `stable_copy` dans `%LOCALAPPDATA%\Nyris\bin\<version>\` ;
  « Redémarrer pour mettre à jour » relance l'app tout de suite ; aucune fenêtre fermée avant.
- [ ] **Step 1 : tests rouges** : `windows_apply_runs_setup_silently` (faux installateur qui écrit `app-<v>\` et
  `current`) ; `windows_verify_timeout_distinct_message` (faux vérificateur lent, horloge injectée) ;
  `windows_bad_sha_never_runs_setup`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; porte Windows. **Step 5 :** commit « mises à jour : pose sur
  Windows ».

### Task 7 : pose sur Linux, paquets gérés, paquet remplacé

**Files :** Create `crates/nyris-daemon/src/update/apply_linux.rs` ; Test : `#[cfg(test)]`, `tests/update.rs`.

**Interfaces :**
- Produces : AppImage : `rename(<préparé> → <chemin de l'AppImage>)` après avoir gardé `<chemin>.previous` (même
  dossier ; dossier non inscriptible → `notify`) ; `.deb`, `.rpm`, `brew` : phase `available` avec `blocked_by:
  "package_manager"` et la commande à montrer (`sudo apt update && sudo apt install nyris`, `sudo dnf upgrade nyris`,
  `brew upgrade --cask nyris`) ; « paquet remplacé » : `fn installed_version_on_disk(info: &InstallInfo) ->
  Option<String>` (lu dans `install.json` voisin, qui porte aussi `version`), comparé toutes les 60 s par l'app (tâche 10).
- [ ] **Step 1 : tests rouges** : `appimage_apply_keeps_previous` ; `deb_shows_command_never_sudo` ;
  `installed_version_on_disk_reads_install_json`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « mises à jour : Linux et paquets
  gérés ».

### Task 8 : retour arrière (automatique et à la main)

**Files :** Create `crates/nyris-daemon/src/update/rollback.rs` ; Modify `main.rs` ; `crates/nyris-launcher/src/
stable.rs` (J14b : seuil de trois échecs, ici branché sur `pending.json`) ; Test : `tests/update.rs`.

**Interfaces :**
- Produces :
  - démarrage du démon : si `pending.daemon_starts >= 3 && !daemon_ok && now - posed_at < 15 min` **et que le binaire
    qui tourne est celui de `bin/previous`** (relancé par launchd, systemd ou la tâche planifiée après trois échecs de
    `bin/current`) → `rollback::automatic(ctx)` : rebascule `bin/current` → précédente, repose le paquet gardé (macOS
    `update/previous/Nyris.app`, AppImage `.previous`, Windows `current` du lanceur), restaure la base si la migration
    (`update.db_copy_at`) date de moins de 15 min, ligne `update_skipped`, relance de l'app précédente par son chemin
    absolu ; deux échecs de l'app dans la fenêtre → même chose ;
  - entrées de service : le plist launchd, l'unité systemd et la tâche planifiée (J0 ; **réécrites par J11c** avec le
    chemin absolu du démon : J14c les réécrit par `launchd_plist`, `systemd_unit` et la tâche de J11c, en passant
    `bin/boot/nyris-daemon --boot` comme binaire ; réconciliation du 2026-12-28, M3) gagnent le repli sur
    `bin/previous` au troisième échec de `bin/current` (`ThrottleInterval`/compteur dans un petit script de démarrage
    **écrit en Rust** : sous-commande cachée `nyris-daemon --boot` qui choisit le binaire, jamais un script shell) ;
  - `UpdateRollback { restore_db }` (humain) : pose la version gardée ; base migrée et copie présente → `restore_db`
    obligatoire et le dialogue de la tâche 10 ; copie absente → possible seulement si le manifeste gardé de la version
    précédente dit `reads_newer_schema`, sinon `update_rollback_needs_db_copy` ;
  - après restauration : liste des entrées du coffre sans ligne (`vault_entries`) mise dans `UpdateState.error_detail`
    pour la page Secrets (J14d la lit si elle est fusionnée) ;
  - nettoyage : `bin/<v>/` sans processus (pid enregistrés) supprimés sauf la précédente ; téléchargements > 30 jours ;
    copie de la base supprimée 7 jours après la santé.
- [ ] **Step 1 : tests rouges** : `daemon_crash_loop_rolls_back` ; `app_two_failures_roll_back` ;
  `no_auto_rollback_after_window` ; `db_not_restored_if_migration_older_than_15min` ; `forged_pending_cannot_go_older`
  (`pending.json` réécrit avec `to` = une vieille version → retour seulement vers `bin/previous`) ;
  `manual_rollback_without_copy_refused` ; `rollback_marks_version_skipped` ; `cleanup_keeps_previous`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « mises à jour :
  retour arrière ».

### Task 9 : pty-host, redémarrages, mode `auto`, verrou, build locale

**Files :** Create `crates/nyris-daemon/src/update/{restart.rs,blocking.rs}` ; Modify `crates/nyris-daemon/src/
{pty_host.rs,main.rs}` ; Test : `tests/update.rs`, `tests/restart.rs` (neuf).

**Interfaces :**
- Produces :
  - `DaemonRestart { pty_host: false }` : le démon se relance depuis `bin/current` (exec du même binaire après
    fermeture du socket selon les règles 1 à 3 de l'architecture §5) et reprend le pty-host par le *handover* de J2 ;
    `{ pty_host: true }` : `dry_run` d'abord (terminaux vivants, agents relancés par J6), puis arrêt du pty-host, lancement
    du nouveau depuis `bin/current`, relance des agents sur leur session ;
  - règle de retenue : `fn hold(daemon_protocol: u32, running_pty_protocol: u32) -> bool` : pose ou retour refusés si le
    protocole du démon cible est plus bas que celui du pty-host qui tourne (`update_pty_hold`, « Redémarrer les
    terminaux d'abord ») ; nouveau `pty_protocol` → `pty_restart_needed` et prise de la main quand `live_terminals == 0`
    ;
  - `blocking.rs` (mode `auto`, Orca `automatic-install-blocking-work`) : `fn blocked(state: &WorkState) ->
    Option<&'static str>` — brouillon de composer non vide (J7), tampon d'éditeur modifié (`EditorBuffersDirty` de J9b),
    opération longue en cours, programme autre que le shell au premier plan de l'espace actif ; inactivité 10 min : l'app
    envoie `UpdateIdle { idle_since_ms }` (variante 9 d'`UpdateOp`, tâche 1) une fois par minute tant qu'aucune entrée
    clavier ni souris n'arrive, et le démon pose quand `now - idle_since_ms ≥ 10 min` et que rien ne bloque ;
  - verrou `<NYRIS_HOME>/daemon/db.lock` (`flock` / `LockFileEx`) pris avant la base ; un second démon attend ;
  - `UpdateInstallLocal` (macOS) : vérifie protocole du démon et du pty-host du `.app` choisi (lecture de
    `Contents/Resources/install.json` et `nyris-daemon --protocol-version`), signature (ad hoc seulement avec
    `accept_unsigned`), puis pose par la tâche 5 ; « À propos » lit `local_build`.
- [ ] **Step 1 : tests rouges** : `restart_keeps_terminals` (vrai démon de test, un terminal vivant : après
  `DaemonRestart`, même `terminal_id`, sortie continue) ; `pty_host_not_replaced_with_live_terminals` ;
  `pty_restart_dry_run_counts` ; `hold_refuses_lower_protocol` ; `auto_mode_blocked_by_dirty_editor` ;
  `auto_mode_waits_10min_idle` ; `second_daemon_waits_for_lock` ; `local_build_incompatible_protocol_refused`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « mises à jour :
  redémarrages, mode auto, build locale ».

### Task 10 : app — pastille, barre d'état, bandeaux, page Mises à jour

**Files :** Create `crates/nyris-app/src/update/{mod.rs,pill.rs,banner.rs,page.rs}` ; Modify `crates/nyris-app/src/
{status_bar.rs,sidebar/mod.rs,settings_window/mod.rs,commands.rs,menus.rs}` ; Test : `#[cfg(test)]` de chacun.

**Interfaces :**
- Consumes : `UpdateState`, `UpdateChanged`, `client.update_op`, `daemon_restart`, page `Updates` (si J14e est fusionnée
  : entrée de l'énumération `Page` ; sinon une section de la fenêtre de J1, déplacée par J14e).
- Produces :
  - pastille en bas de la barre de gauche et élément de barre d'état « Mise à jour » : « Mise à jour 1.2.0 — 43 % »,
    « Redémarrer pour mettre à jour », « Mise à jour de sécurité requise » (erreur) ; un clic ouvre les notes ; jamais
    ambre (test de jetons) ; annoncée une fois au lecteur d'écran ;
  - bandeaux : « Nyris a été remplacé sur le disque (1.3.0) — Redémarrer » (relecture toutes les 60 s de
    `installed_version_on_disk`) ; « Nyris 1.4 demande macOS 15 ; vous restez en 1.3 » ; « Retour à 1.2.0 : la version
    1.3.0 ne démarrait pas » ;
  - page Mises à jour : mode, délai, canal (verrous de la politique montrés), « Vérifier maintenant » (⌥-clic → build
    locale, macOS), état, « Installer », « Revenir à la version précédente » (dialogue de la spec §5.7 avec l'âge de la
    copie), « Redémarrer le démon », « Redémarrer les terminaux » (dit combien et lesquels ont un agent relancé),
    commande du gestionnaire de paquets quand `blocked_by == "package_manager"` ;
  - commandes de palette : « Vérifier les mises à jour », « Redémarrer pour mettre à jour », « Revenir à la version
    précédente » ; menu de l'app : « Vérifier les mises à jour… » ;
  - notification « Mise à jour disponible » une fois par version (mécanisme de J6c) ;
  - après sa première image, si `phase == applying` : `UpdateMarkOk { who: "app" }`.
- [ ] **Step 1 : tests rouges** (faux démon) : `pill_shows_progress_then_restart` ; `pill_never_amber` ;
  `bundle_replaced_banner` ; `min_os_banner_once` ; `rollback_dialog_says_what_is_lost` ; `restart_terminals_lists_agents`
  ; `app_marks_ok_after_first_frame` ; `update_commands_registered` (décompte de la catégorie mis à jour).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 pill_ bundle_replaced min_os_banner
  rollback_dialog restart_terminals app_marks_ok update_commands` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « app : pastille et page Mises à jour ».

### Task 11 : CLI `nyris update`, `nyris daemon restart`

**Files :** Create `crates/nyris-cli/src/update.rs`, `crates/nyris-cli/guides/nyris-cli/update.md` ; Modify
`main.rs` ; Test : `crates/nyris-cli/tests/update.rs`.

**Interfaces :** `nyris update status` (`--json` : `UpdateState`), `check`, `install [--local <app>] [--accept-unsigned]`,
`rollback [--restore-db]`, `channel <stable|rc|nightly>` ; `nyris daemon restart [--pty-host] [--dry-run]` ; gestes
humains : sortie 3 depuis un agent ; `--pty-host` sans `--yes` montre le `dry_run` et demande confirmation (humain).
- [ ] **Step 1 : tests rouges** : `cli_update_status_json`, `cli_update_install_from_agent_exit_3`,
  `cli_rollback_without_copy_explains`, `cli_daemon_restart_dry_run_lists_terminals`, `cli_update_without_cap`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « CLI : update et daemon restart ».

### Task 12 : bout en bout, notices, `features.md` (seule)

**Files :** `crates/nyris-daemon/tests/update_e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 :** bout en bout sur une fausse racine : publication factice N+1 signée par une clé de test injectée
  (`Trust` de test, jamais compilé dans un binaire livré : `#[cfg(test)]`) servie par le faux `curl` → check → download →
  apply (Linux AppImage factice) → démarrage du démon N+1 → santé → `pending.json` supprimé ; puis N+2 qui plante trois
  fois → retour vers N+1 ; mesure « fermeture → nouvelle app peinte » notée comme non vérifiée (pas d'app en CI).
- [ ] **Step 2 :** notices d'Orca (fichiers repris listés). **Step 3 :** `docs/features.md` : l. 786, 798, 803, 804
  `[x]` ; l. 802 `[x]` avec « pont Windows sans objet (J14 §11.3) » ; l. 184 (barre d'état) : « mises à jour → J14c,
  fait ». **Step 4 :** portes complètes ; porte Windows. **Step 5 :** commit « J14c : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Réconciliation du coffre après une restauration (lecture de la liste) | J14d |
| Page Mises à jour déplacée dans l'énumération `Page` | J14e (si J14c fusionne avant) |
| Mises à jour à distance (un appareil appairé pose une mise à jour) | relève de J11 ; J14k la rattache |
| Notes « Nouveautés » ouvertes une fois après la santé | J14h (lit `UpdateState.previous`) |

## Self-review

- **Couverture** : §5.5 lecture → 2, 3, 5, 6 ; §5.6 réglages et cadence → 2 ; téléchargement → 3 ; pastille → 10 ; pose
  macOS → 5 ; Windows → 6 ; Linux → 7 ; pty-host et redémarrages → 9 ; mode `auto` → 9 ; verrou → 9 ; paquet remplacé →
  7, 10 ; version minimale → 2, 10 ; canaux → 2 ; build locale → 9, 10 ; §5.7 entier → 3, 4, 8 ; §5.22 → 11 ; §9 → 3,
  5, 8, 12.
- **Types** : `UpdateState` (T1) seul état montré par l'app et la CLI ; `Pending` (T4) lu par T8 ; `ApplyCtx` (T5) repris
  par T6, T7 ; `os_verify` (T5, T6) appelé par T3.
- **Inactivité** : portée par `UpdateIdle` (variante 9, tâche 1), seule source de l'instant d'inactivité du mode `auto`.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
