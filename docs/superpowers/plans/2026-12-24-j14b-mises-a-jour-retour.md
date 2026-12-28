# J14b — Mises à jour et retour arrière : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième plan de la chaîne de sortie, **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**.
J14b (13 tâches) part de `j3-projets` **après la fusion de J14a**. Table des numéros, codes d'erreur, portées et
**Global Constraints** : `2026-12-24-j14a-empaquetage-signature.md`, reprises ici sans changement.

**Goal :** le démon vérifie, télécharge et pose les mises à jour sur macOS, Windows et Linux (AppImage). Il copie la
base avant toute migration, quelle que soit la voie de la mise à jour, surveille la santé de la nouvelle version
pendant 15 minutes et revient à la précédente si elle casse. Ce retour est exécuté par le code de la version
précédente, jamais par la version posée. Les canaux Stable, RC et Nightly, la build locale, la mise à jour à distance
et la CLI `nyris update` sont servis.

**Architecture :**
- **Runtime** (`nyris-runtime`, partagé avec le lanceur Windows de J14a) :
  - `release/policy.rs` : fonctions pures. Elles acceptent le manifeste, la fraîcheur et la rotation, choisissent la
    version et appliquent la règle de retenue du pty-host ;
  - `release/pending.rs` : `pending.json` et `trust.json`, avec écriture atomique.
- **Démon** : module neuf `crates/nyris-daemon/src/update/` :
  - `mod.rs` : état et requêtes ;
  - `schedule.rs`, `fetch.rs`, `os_sig.rs`, `store.rs`, `install_kind.rs` ;
  - `pose_macos.rs`, `pose_windows.rs`, `pose_appimage.rs` ;
  - `health.rs`, `sentinel.rs`, `rollback.rs`, `after_restore.rs`, `cleanup.rs`, `local_build.rs`.
  Il touche aussi `db.rs` (copie avant migration), `pty_host.rs` (protocoles admis, prise différée), `main.rs` (santé
  au démarrage, mode `--update-sentinel`, verrou de journal) et `server.rs` (requêtes, capacité `update.v1`).
- **La pose et le retour passent par une sentinelle.** Le démon qui pose (version N−1) lance
  `bin/<N−1>/nyris-daemon --update-sentinel` avant de se retirer. La sentinelle vit pendant la fenêtre de santé,
  surveille la nouvelle version et, si elle casse, exécute le retour. Le code du retour vit donc dans le démon précédent,
  comme le veut la spec §5.6.
- **App** : module neuf `crates/nyris-app/src/update/{mod.rs,pill.rs,page.rs,banner.rs,dialogs.rs}`. Il modifie
  `status_bar.rs`, la barre de gauche, `notify.rs` et `settings_window/mod.rs` (section « Mises à jour »).
- **CLI** : `nyris update …` et `nyris daemon restart [--pty-host]`.
- **Lanceur Windows** (`crates/nyris-launcher`, J14a) : il compte les lancements de l'app et revient au paquet
  précédent.

**Tech Stack :** Rust 1.100.1, `nyris_runtime::release` (J14a), `net::fetch` et `net::download` (J12h, J14a),
`rusqlite` 0.44 (`VACUUM INTO`), `libc::flock` et `windows-sys` (`LockFileEx`, `WinVerifyTrust`), gpui 0.3 et
gpui-kit 1.0. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.4 (vérification), §5.5, §5.6, §5.7, §5.31, §6 ;
- tests nommés au §6 : `update_end_to_end`, `update_bad_signature`, `update_bad_checksum`, `update_os_signature`,
  `update_crash_loop_rollback`, `update_auto_rollback_guarded`, `update_keys`, `update_protocol_hold`,
  `migration_snapshot`, `update_pty_host_deferred`, `update_signing_floor`, `update_agent_refused`,
  `update_remote_proof`, `journal_lock` ;
- §7 J14b ; §8.1 l. 786, 798, 802, 803, 804 ; §8.2 (J4 §8, J6 l. 337, J11 l. 483, 585, 614, 650, 732) ;
- §9 décisions 3, 4, 5, 6, 7, 8, 9, 10, 32, 33, 34, 35, 36.

Contrôle du constructeur : `.superpowers/sdd/j14-spec-builder-check.md` (questions 3, 4, 16).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca`, `src/main/updater*`.
Ce qui en est repris : cadence et nouvel essai, délais 0 à 30 jours, `updater-daemon-protocol-hold`,
`automatic-install-blocking-work`, `macos-update-requirement` et `local-builds`. Les mêmes valeurs sont créditées dans
`THIRD_PARTY_NOTICES.md` (section Orca de `packaging/notices/manual.md`).

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- **Qui relance le démon précédent.** La spec dit « launchd, systemd ou la tâche planifiée le relancent par
  `bin/previous` quand `bin/current` échoue trois fois ». launchd n'a pas d'`OnFailure`, et une tâche planifiée Windows
  non plus. Deux chemins portent donc ce rôle sur les trois OS :
  - la **sentinelle** (démon précédent), lancée par le démon qui pose ; elle couvre un démon qui meurt avant `main`
    (bibliothèque manquante) ;
  - les premières lignes de `main` du nouveau démon : elles comptent `daemon_starts` (spec §5.6) et, au troisième
    échec, **remplacent le processus** par `bin/previous/nyris-daemon --update-sentinel --rollback-now`. Ce chemin
    couvre le redémarrage de la machine pendant la fenêtre.
  Dans les deux cas, le retour est exécuté par le binaire précédent.
- **Windows : lancements de l'app comptés par le lanceur stable**, qui lance l'app ; le démon ne la lance pas sous
  Windows. Le lanceur est du code stable, hors de la version posée : la règle « jamais compté par l'app » tient.
- **Anti-retour hors de la base.** Le plus haut `seq` de `keys.json`, le plus haut `published_at` par canal, les
  versions écartées et le niveau de signature installé vivent dans `<NYRIS_HOME>/update/trust.json`, pas dans SQLite.
  Une base restaurée ne les fait donc jamais redescendre.
- **Verrou de journal** : un seul fichier verrou à côté de la base (`nyris.db.lock`). Il couvre la base et les journaux
  de terminaux, puisque seul le démon qui le tient écrit les deux. SQLite garde ses propres verrous sur `nyris.db` : un
  `flock` posé sur ce fichier même se mêlerait aux siens.
- **Inactivité en mode `auto`** : l'app la signale (`UpdateAppIdle`), et c'est elle qui accepte ou refuse de quitter
  (`AppQuitForUpdate`), selon le travail non enregistré qu'elle seule connaît.
- **Code ajouté** : `update_blocked` (pose refusée par l'app : travail non enregistré ; sortie 1), inscrit dans la
  table de J14a.

## Numéros (bloc de J14b dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 634 `update_status`, 635 `update_check`, 636 `update_download`, 637 `update_apply`, 638 `update_rollback`, 639 `update_mark_ok`, 640 `update_settings_set`, 641 `update_install_local`, 642 `daemon_restart`, 643 `update_notes_get`, 644 `update_app_idle` | 645 |
| `Response` | 299 `update_state`, 300 `update_notes`, 301 `daemon_restart_plan` | 302…304 |
| `Event` | 122 `update_progress`, 123 `update_state_changed`, 124 `update_notice` | — |
| `AppCommand` | 30 `app_quit_for_update` | 31 |
| Migration | `0019_update.sql` | — |
| Champs ajoutés (J0–J13) | aucun pris | 410…419 |

**Portées** (`(nyris.scope)`) :
- `SCOPE_READ` : `update_status`, `update_check`, `update_notes_get` ;
- `SCOPE_HUMAN_GESTURE` : `update_download`, `update_apply`, `update_rollback`, `update_settings_set` ;
- `SCOPE_LOCAL_ONLY` : `update_mark_ok`, `update_app_idle`, `update_install_local` (plus un geste humain vérifié dans
  le gestionnaire), `daemon_restart` (geste humain vérifié quand `pty_host` est vrai).

## Global Constraints

Toutes celles de J14a, et en plus (amendement du 2026-12-25, profils de J14p) : l'état de mise à jour (`update/`,
`pending.json`, `trust.json`, `bin/`) est **celui de la machine**, sous le `NYRIS_HOME` du profil par défaut, partagé par
tous les profils nommés, puisque le paquet de l'app est unique ; seuls l'app et le démon du profil par défaut comptent la santé
dans `pending.json` (`daemon_starts`, `app_launches`), pour que les démons des profils nommés n'atteignent pas le seuil
à leur place ; la base, ses instantanés et `update_state` restent par profil. Puis, mot pour
mot de la spec :
- « une mise à jour posée sans que sa signature, sa somme et la signature du système aient été vérifiées ; une version
  plus ancienne posée sans geste humain ; une base migrée sans copie » : anti-objectifs.
- « le retour automatique n'est possible que dans les 15 minutes après la pose, et ne restaure la base que si la
  migration date de moins de 15 minutes ; passé ce délai, la décision revient à l'humain ».
- « Ce qu'un agent peut faire, dit franchement : provoquer, dans la fenêtre, un retour vers la version précédente
  gardée ; rien de plus ancien, rien après 15 minutes. »
- « le code du retour vit dans le démon précédent (macOS, Linux) ou dans le lanceur stable (Windows), jamais dans la
  version posée ».
- « aucune pose ni aucun retour (automatique ou à la main) vers un démon dont le protocole est plus bas que celui du
  pty-host qui tourne ».
- « Installer », « Redémarrer pour mettre à jour » et « Revenir à la version précédente » sont des gestes humains
  (`nyris update install|rollback` sort avec 3 depuis un agent).
- Nyris ne demande jamais `sudo`.
- Aucun implémenteur ne pose une mise à jour sur sa propre machine, ne touche `/Applications`, ni ne lance
  `Nyris.app`. Les tests posent dans un faux dossier d'applications sous `NYRIS_HOME` temporaire. Les dossiers de test
  ne sont admis que sous la feature `test-keys` du démon.

## Review Focus

1. **Un retour exécuté par la version cassée, ou provoqué hors des règles.** Un `pending.json` réécrit par un agent
   (compteurs à 3, `posed_at` dans le futur, `from` qui vise une version plus ancienne que la précédente gardée) : rien
   après 15 minutes, jamais plus ancien que `bin/previous`, `posed_at` futur ignoré. Le chemin qui retourne passe
   toujours par `bin/previous/nyris-daemon`, et le démon cassé relancé pendant le retour n'ouvre jamais la base
   restaurée. → T6 (`update_auto_rollback_guarded`, `pending_tampered_ignored`, `rollback_runs_previous_binary`), T10
   (`blocked_daemon_exits_after_rollback`).
2. **Une base migrée sans copie, ou restaurée hors fenêtre.** Démarrage sur un schéma plus ancien par `brew upgrade` :
   copie faite avant toute migration, sinon pas de migration. Restauration seulement si la migration date de moins de
   15 minutes. → T7 (`migration_snapshot`, `snapshot_failure_blocks_migration`), T6 (`restore_only_in_window`).
3. **Un paquet remplacé entre la vérification et la pose.** Le `.app` préparé est revérifié juste avant le `rename`.
   Un fichier changé après le téléchargement fait échouer la pose sans rien toucher. → T4
   (`pose_reverifies_before_rename`).
4. **Une version plus vieille qui revient par la base ou par le canal.** Base restaurée : `trust.json` garde le plus
   haut `seq` et le plus haut `published_at`. RC → Stable ne redescend pas. Version écartée jamais reproposée. → T2
   (`update_keys`, `rc_to_stable_never_downgrades`), T8 (`discarded_survives_restore`).
5. **Un geste humain contourné.** `UpdateApply` depuis un agent (3), sur un lien sans `HumanProof`, `UpdateInstallLocal`
   depuis un lien, `daemon restart --pty-host` depuis un agent. → T12 (`update_agent_refused`, `update_remote_proof`,
   `local_build_local_only`), T9 (`pty_host_restart_needs_gesture`).

---

### Task 1 : contrat `update.proto`, capacité `update.v1`, migration `0019_update.sql` (seule)

**Files :**
- Create `proto/nyris/v1/update.proto`, `crates/nyris-daemon/migrations/0019_update.sql` ;
- Modify `proto/nyris/v1/daemon.proto`, `proto/nyris/v1/cli.proto`, `crates/nyris-protocol/build.rs` (si les
  fichiers y sont listés) ;
- Modify `crates/nyris-daemon/src/{server.rs,db.rs}`, `crates/nyris-cli/src/output.rs` ;
- Test : tests de `nyris-protocol` (`every_request_has_explicit_scope`, `sensitive_requests_classified`), `db.rs`.

**Interfaces :**
- Consumes : la table de J14a ; `(nyris.scope)` (J11a1) ; `MIGRATIONS` (`db.rs`).
- Produces :
  - `update.proto` (`package nyris.v1` ; en-tête : capacité `update.v1`, crédit Orca, règle « créateur 1–19, J14f
    70–79 », section `// J14b`) :
    - énumérations :
      - `UpdateMode { UPDATE_MODE_UNSPECIFIED = 0; OFF = 1; NOTIFY = 2; AUTO = 3; }` ;
      - `UpdateChannel { …_UNSPECIFIED = 0; STABLE = 1; RC = 2; NIGHTLY = 3; }` ;
      - `UpdatePhase { …_UNSPECIFIED = 0; IDLE = 1; CHECKING = 2; DOWNLOADING = 3; READY = 4; POSING = 5;
        HEALTH_WINDOW = 6; HELD = 7; FAILED = 8; DISABLED = 9; }` ;
    - `UpdateState`, champs 1 à 19 :
      - versions : `installed_version` 1, `channel` 2, `mode` 3, `delay_days` 4, `phase` 5, `offered_version` 6 ;
      - téléchargement : `downloaded` 7, `total` 8 ;
      - retenue : `hold_code` 9 (code d'erreur ou raison), `hold_detail` 10 (texte français) ; `security` 11 ;
      - cadence : `last_check_ms` 12, `next_check_ms` 13 ;
      - version précédente : `previous_version` 14, `previous_db_copy` 15, `previous_reads_newer_schema` 16 ;
      - pty-host : `pending_pty_protocol` 17 (0 = aucun), `live_terminals` 18 ;
      - `install_note` 19 (`.deb`/`.rpm`/`dev`/`local` : la raison d'une pose impossible ici) ;
    - requêtes :
      - `UpdateStatus {}` ; `UpdateCheck {}` ; `UpdateDownload {}` ;
      - `UpdateApply { string version = 1; }` ; `UpdateRollback { bool restore_db = 1; }` ;
      - `UpdateMarkOk { string bundle_path = 1; string bundle_version = 2; }` ;
      - `UpdateSettingsSet { UpdateMode mode = 1; uint32 delay_days = 2; UpdateChannel channel = 3; }` (0 ou
        `UNSPECIFIED` = inchangé) ;
      - `UpdateInstallLocal { string app_path = 1; bool accept_unsigned = 2; }` ;
      - `DaemonRestart { bool pty_host = 1; bool dry_run = 2; }` ;
      - `UpdateNotesGet { string version = 1; }` ;
      - `UpdateAppIdle { uint32 idle_s = 1; bool blocking_work = 2; }` ;
    - réponses et événements :
      - `UpdateNotes { string version = 1; string markdown = 2; string url = 3; }` ;
      - `DaemonRestartPlan { uint32 terminals = 1; repeated string agent_terminals = 2; bool done = 3; }` ;
      - `UpdateProgress { string version = 1; uint64 downloaded = 2; uint64 total = 3; }` ;
      - `UpdateStateChanged { UpdateState state = 1; }` ;
      - `UpdateNotice { string kind = 1; string text = 2; repeated string items = 3; string url = 4; }`. `kind` vaut
        `rolled_back`, `min_os`, `stale`, `security`, `bundle_replaced`, `pty_host_pending` ou `deb_rpm`.
  - `daemon.proto` : `import "nyris/v1/update.proto";`, et les variantes de la table ci-dessus, chacune avec sa
    `(nyris.scope)`.
  - `cli.proto` : `AppQuitForUpdate { string version = 1; }` en `AppCommand` 30 ; réponse de l'app par
    `AppCommandDone` (J8a), `ok = false` si du travail n'est pas enregistré.
  - `0019_update.sql` : table `update_state`, une seule ligne (`id INTEGER PRIMARY KEY CHECK (id = 1)`). Colonnes :
    `channel TEXT NOT NULL DEFAULT 'stable'`, `mode TEXT NOT NULL DEFAULT 'notify'`, `delay_days INTEGER NOT NULL
    DEFAULT 0`, `last_check_ms INTEGER`, `failures INTEGER NOT NULL DEFAULT 0`, `notified_version TEXT`,
    `min_os_notified TEXT`, `local_build INTEGER NOT NULL DEFAULT 0`, `app_bundle_path TEXT`. Puis `INSERT OR IGNORE`
    de la ligne 1.
  - `server.rs` : `CAP_UPDATE = "update.v1"` dans `CAPABILITIES` ; chaque variante rend `capability_missing` jusqu'à
    sa tâche ; `mutates` vrai pour 636, 637, 638, 640, 641, 642.
  - `output.rs` : les dix codes de J14b → 1.
- [ ] **Step 0 :** les numéros 634…645, 299…304, 122…124, `AppCommand` 30…31 et la migration `0019` sont libres
  (`grep -n "= 63[4-9];\|= 64[0-5];" proto/nyris/v1/daemon.proto`, de même pour les autres) ; J14a est fusionné
  (`crates/nyris-runtime/src/release/mod.rs` existe).
- [ ] **Step 1 : tests rouges** :
  - `sensitive_requests_classified` : une ligne par variante neuve, avec sa portée ;
  - `migration_0019_single_row` : une seconde ligne → refus de `CHECK` ;
  - `update_capability_listed`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  scope migration_0019 update_capability` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy du workspace ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « mises à jour : contrat update.proto, capacité update.v1, migration 0019 ».

### Task 2 : vérification du manifeste et choix de version (fonctions pures)

**Files :** Create `crates/nyris-runtime/src/release/{policy.rs,pending.rs}` ; Modify
`crates/nyris-runtime/src/release/mod.rs` ; Test : `#[cfg(test)]` de `policy.rs`, `pending.rs`.

**Interfaces :**
- Consumes : `Manifest`, `Freshness`, `KeysFile`, `KeySet`, `compiled`, `keys_for`, `verify_signature`,
  `verify_rotation`, `parse_*`, `Signing::rank`, `Version`, `ReleaseError` (J14a T1).
- Produces :
  - `pending.rs` (fichiers sous `<NYRIS_HOME>/update/`, écrits par fichier temporaire, puis `fsync`, puis `rename`) :
    - `pub struct Trust { pub keys_seq: u64, pub keys: Option<KeysFile>, pub max_published_at: BTreeMap<Channel,
      i64>, pub discarded: BTreeSet<String>, pub installed_signing: Option<Signing> }`, avec `load(dir)` et
      `save(dir)`. Fichier absent → défaut ; fichier illisible → défaut, plus une ligne de journal ;
    - `pub enum PoseKind { MacApp, WindowsApp, AppImage, DaemonOnly, LocalBuild }` ;
    - `pub struct Pending { pub from: String, pub to: String, pub kind: PoseKind, pub posed_at: i64, pub
      daemon_starts: u32, pub app_launches: u32, pub daemon_ok: bool, pub app_ok: bool, pub db_migrated_at:
      Option<i64> }`, avec `load`, `save`, `remove`, `pub fn bump_daemon_starts(dir) -> io::Result<Option<Pending>>`,
      `pub fn bump_app_launches(dir)` ;
    - `pub const HEALTH_WINDOW_S: i64 = 900;`, `pub const DAEMON_STARTS_MAX: u32 = 3;`, `pub const
      APP_LAUNCHES_MAX: u32 = 2;` ;
    - `pub fn in_window(p: &Pending, now: i64) -> bool` : `posed_at <= now && now < posed_at + HEALTH_WINDOW_S`. Un
      `posed_at` dans le futur rend `false`.
  - `policy.rs` :
    - `pub fn effective_keys(compiled: &KeySet, trust: &Trust) -> KeySet` : clés de `keys.json` accepté, plus les
      clés compilées, moins `REVOKED` et `revoked` du fichier ;
    - `pub fn accept_rotation(bytes, sig, trust: &Trust, compiled: &KeySet) -> Result<Option<KeysFile>,
      ReleaseError>` : clés de secours seules. `seq` plus bas → `Signature` (« rotation plus ancienne ») ; égal →
      `Ok(None)` ; plus haut → `Ok(Some)`, et l'appelant sauve `trust` ;
    - `pub struct Ctx { pub channel: Channel, pub installed: Version, pub installed_signing: Signing, pub platform:
      Platform, pub arch: Arch, pub now: i64, pub delay_days: u32, pub os: OsInfo, pub running_pty_protocol: u32 }` ;
    - `pub struct OsInfo { pub macos: Option<(u32, u32)>, pub windows_build: Option<u32>, pub glibc: Option<(u32,
      u32)> }` ;
    - `pub fn accept_manifest(bytes, sig, keys: &KeySet, trust: &Trust, ctx: &Ctx) -> Result<Manifest,
      ReleaseError>`. Contrôles, dans l'ordre :
      1. signature par `keys_for(ctx.channel)`, usage `Manifest` ;
      2. `parse_manifest` ;
      3. `channel == ctx.channel` ;
      4. `published_at <= now + 86_400` et `>= max_published_at[channel]` ;
      5. `expires_at > now`, sinon `Stale` ;
      6. pour le paquet de la plateforme : `signing.rank(platform) >= installed_signing.rank(platform)`, sinon
         `Signature` (« signature plus faible que la version installée »).
    - `pub fn accept_freshness(bytes, sig, keys: &KeySet, m_sha256: &str, channel: Channel, now: i64) -> Result<(),
      ReleaseError>` : clé de fraîcheur, usage `Freshness`, même canal et même somme, `expires_at > now`. Sinon
      `Stale` (« Aucune publication récente vérifiée »).
    - `pub enum Hold { NotNewer, Discarded, Delay { until: i64 }, UnknownDate, MinOs { needs: String }, ProtocolHold,
      NoArtifact }` ;
    - `pub enum Choice { Offer { security: bool }, Hold(Hold) }` ;
    - `pub fn choose(m: &Manifest, trust: &Trust, ctx: &Ctx) -> Choice`. Ordre des règles :
      1. version installée ≥ celle du manifeste → `NotNewer` ; c'est ce qui empêche RC → Stable de redescendre ;
      2. version écartée → `Discarded` ;
      3. pas de paquet pour cette plateforme (`artifact_for`) → `NoArtifact` ;
      4. `min_os` au-dessus de l'OS → `MinOs` ;
      5. `protocol_hold` → `ProtocolHold` ;
      6. `security` vrai, ou `min_safe_version` au-dessus de la version installée → `Offer { security: true }`, **sans
         délai** ;
      7. `published_at == 0` → `UnknownDate` ; plus jeune que le délai → `Delay` ;
      8. sinon `Offer { security: false }`.
    - `pub fn protocol_hold(m: &Manifest, running_pty_protocol: u32) -> bool` : vrai si le pty-host qui tourne n'est
      pas dans `min_pty_protocol..=pty_protocol` du démon visé. Sert aussi au retour (T7, T8).
    - `pub fn artifact_for(m: &Manifest, p: Platform, a: Arch, appimage: bool) -> Option<&Artifact>`. macOS : `zip`
      `universal` ; Windows : `exe` de l'architecture ; Linux : `appimage` si `appimage`, sinon `None`.
    - `pub fn os_ok(min: &MinOs, os: &OsInfo, p: Platform) -> bool` : comparaison numérique. Une valeur illisible du
      manifeste rend `false` (refus prudent).
- [ ] **Step 1 : tests rouges** (clés de test de J14a, feature `release-test-keys`) :
  - `update_keys` (forme pure du §6) :
    - manifeste `stable` signé par la clé Nightly → `Signature` ;
    - `keys.json` de `seq` plus bas → refus ;
    - clé révoquée compilée → refus, même sans `keys.json` ;
    - fraîcheur expirée → `Stale` ;
    - `published_at` plus vieux que le plus haut vu → refus ;
    - `security: true` passe le délai ;
  - `update_signing_floor` : `developer-id` installé et paquet `adhoc` → refus ; `adhoc` installé et paquet
    `developer-id` → accepté ;
  - `rc_to_stable_never_downgrades` : `1.3.0-rc.2` installé, Stable `1.2.5` → `NotNewer` ; Stable `1.3.0` → `Offer` ;
  - `delay_and_unknown_date` ;
  - `min_os_hold` ;
  - `protocol_hold_rule` : pty-host 2 qui tourne, démon visé `min_pty_protocol = 3` → hold ; démon visé `1..=1` →
    hold ; démon visé `1..=2` → libre ;
  - `freshness_wrong_sha` ;
  - `pending_window` : `posed_at` futur → hors fenêtre ; 899 s → dans la fenêtre ; 900 s → hors ;
  - `trust_roundtrip_atomic` : un fichier temporaire laissé par une écriture coupée n'est pas lu.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime --features release-test-keys -- --test-threads=3
  release::policy release::pending` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « mises à jour : vérification du manifeste et choix de version ».

### Task 3 : planification, téléchargement, vérifications de taille, de somme et du système

**Files :**
- Create `crates/nyris-daemon/src/update/{mod.rs,schedule.rs,fetch.rs,os_sig.rs,store.rs,install_kind.rs}` ;
- Modify `crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/server.rs}` ;
- Test : `#[cfg(test)]` de chaque fichier, `crates/nyris-daemon/tests/update.rs` (démon réel, faux `curl`).

**Interfaces :**
- Consumes : `policy::*`, `pending::Trust` (T2) ; `net::fetch` et `net::download` (`Usage::Update`) ; `State` ;
  la table `update_state` (T1) ; `release::keys::{APPLE_TEAM_ID, AUTHENTICODE_SUBJECT, SELFSIGNED_LEAF_SHA256,
  build_signing}`.
- Produces :
  - Feature `test-keys` du démon : celle de J14a T9, reprise ; les tests d'intégration de J14b la demandent
    (`required-features`).
  - `install_kind.rs` : `pub(crate) enum InstallKind { MacApp { bundle: PathBuf }, WindowsNsis { root: PathBuf },
    AppImage { path: PathBuf }, Deb, Rpm, Dev }`. `pub(crate) fn detect(state) -> InstallKind` se décide ainsi :
    - `bundle_path` connu, qui finit par `.app`, avec `CFBundleIdentifier` = `dev.nyris.app` → `MacApp` ;
    - `install_root()` (J14a) → `WindowsNsis` ;
    - `$APPIMAGE` dans l'environnement du démon au lancement → `AppImage` ;
    - binaire sous `/usr/lib/nyris/` → `Deb` si `/var/lib/dpkg/info/nyris.list` existe, sinon `Rpm` ;
    - sinon `Dev` : mises à jour coupées, `install_note = "dev"`.
  - `store.rs` :
    - `update_dir(paths)` = `<data_dir>/update` (0700) ;
    - `version_dir(v)` = `update/<version>/` (0700) ; nom validé (`Version::from_str`, jamais un `..`) ;
    - lecture et écriture de `update_state` ;
    - `trust()` et `save_trust()`.
  - `schedule.rs` :
    - `pub(crate) fn next_check(last_ms: Option<i64>, failures: u32, started_ms: i64, now_ms: i64) -> i64`. Première
      vérification à `started + 2 min`, puis toutes les 24 h. Après un échec : 1 h, doublé à chaque échec, jusqu'à
      6 h ;
    - `pub(crate) fn spawn(state)` : tâche `tokio` qui dort jusqu'à `next_check`, rien si `mode == off`, puis
      `check(state)`. Réveillée par `UpdateSettingsSet` et `UpdateCheck`.
  - `fetch.rs` :
    - `pub(crate) async fn check(state) -> Result<UpdateState, v1::Error>`. Déroulé :
      1. `channel-keys/keys.json{,.sig}`, puis `accept_rotation` ; absent → clés compilées seules ;
      2. `channel-<c>/nyris-release.json{,.sig}` et `freshness.json{,.sig}` par `net::fetch` (`Usage::Update`,
         `max_bytes` = `MANIFEST_MAX`, 10 s) ;
      3. `accept_manifest`, `accept_freshness`, `choose` ;
      4. `trust.max_published_at` mis à jour **seulement après** l'acceptation ;
      5. une signature fausse arrête tout jusqu'à la prochaine vérification (`phase = FAILED`, `hold_code =
         update_signature`) ;
      6. hors ligne → `update_offline`, `failures += 1`.
    - `pub(crate) async fn download(state, m: &Manifest, a: &Artifact) -> Result<PathBuf, v1::Error>`. Déroulé :
      1. `net::download` dans `version_dir/<a.name>`, avec `max_bytes = a.size` et 30 min ;
      2. événements `UpdateProgress`, un par Mio au plus ;
      3. taille, puis SHA-256 ;
      4. notes : `notes.name`, avec la somme de `m.notes` ;
      5. manifeste et signature gardés dans `version_dir` (relus avant la pose) ;
      6. préparation : macOS `ditto -x -k <zip> <version_dir>/prepared/` ; Windows : rien ; AppImage : rien ;
      7. `os_sig::verify` ;
      8. tout échec supprime `version_dir` → `update_checksum`, `update_os_signature` ou `net_*`.
  - `os_sig.rs` :
    - `pub(crate) async fn verify(prepared: &Path, signing: Signing, platform: Platform) -> Result<(), ReleaseError>`.
      Selon le niveau de signature :
      - `DeveloperId` : `codesign --verify --deep --strict`, `spctl --assess --type execute`, et `codesign -dv` dont
        `TeamIdentifier` vaut `APPLE_TEAM_ID` ;
      - `Selfsigned` : `codesign --verify --deep --strict`, et SHA-256 du certificat feuille égal à
        `SELFSIGNED_LEAF_SHA256` ;
      - `Adhoc` et Linux : rien (le manifeste seul fait foi, spec §5.4) ;
      - `Authenticode` : `WinVerifyTrust` (`WINTRUST_ACTION_GENERIC_VERIFY_V2`) dans un fil à part, délai 30 s, et
        sujet égal à `AUTHENTICODE_SUBJECT`. Au délai : `OsSignature("Vérification Authenticode bloquée : révocation
        injoignable ou outil de sécurité")`.
    - Outils lus par chemin absolu (`/usr/bin/codesign`, `/usr/sbin/spctl`). Sous `#[cfg(feature = "test-keys")]`
      seulement, `NYRIS_UPDATE_TOOLS_DIR` les remplace par de faux outils.
  - `server.rs` : `UpdateStatus`, `UpdateCheck`, `UpdateDownload` et `UpdateNotesGet` servis. Le Markdown des notes est
    lu dans `version_dir`, 256 Kio au plus.
- [ ] **Step 1 : tests rouges.** Faux `curl` de J12h, qui sert `tests/fixtures/update/<scénario>/`. Les fichiers sont
  signés au moment du test par les clés de test, avec `ring` (aide `fixtures::sign`) :
  - `schedule_cadence` : 2 min, 24 h, 1 h → 2 h → 4 h → 6 h → 6 h ;
  - `check_offers_newer` ;
  - `update_bad_signature` : rien de téléchargé, `phase = FAILED` ;
  - `update_bad_checksum` : `version_dir` supprimé ;
  - `update_os_signature` : faux `codesign` qui sort 1 au chemin `developer-id` → supprimé ;
  - `update_host_refused_redirect` : le paquet redirigé vers un hôte hors liste → `net_host_refused` ;
  - `mode_off_no_request` : faux `curl` jamais appelé ;
  - `trust_updated_only_after_accept` ;
  - `install_kind_detect` (cas `Dev`, `Deb`, `AppImage` par variables simulées).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys`
  puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --features test-keys --
  --test-threads=3 update::` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « mises à jour : cadence, téléchargement, sommes, signature du système ».

### Task 4 : pose sous macOS (préparation, attente de l'app, `rename`, copie stable, `bin/current`, relance)

**Files :**
- Create `crates/nyris-daemon/src/update/pose_macos.rs`, `crates/nyris-runtime/src/release/stable.rs` ;
- Modify `crates/nyris-runtime/src/{client.rs,paths.rs}`, le fichier de `hook_binary()` (J6a),
  `crates/nyris-cli/src/service.rs` (J11b), `crates/nyris-daemon/src/{main.rs,server.rs}` ;
- Test : `#[cfg(test)]` de `stable.rs`, `crates/nyris-daemon/tests/update.rs`.

**Interfaces :**
- Consumes : `download` (T3) ; `Pending` (T2) ; `AppRelay::send` (J8a) ; résultat « Gestion des apps » de J14a T12
  (`docs/release/README.md`).
- Produces :
  - `stable.rs` (copie stable des binaires dans `<data_dir>/bin/`) :
    - `pub fn bin_dir(paths) -> PathBuf` ;
    - `pub fn current(paths) -> Option<PathBuf>` ; `pub fn previous(paths) -> Option<PathBuf>` ;
    - `pub fn install(paths, version: &str, from_dir: &Path) -> io::Result<PathBuf>` : copie `nyris-daemon`,
      `nyris-pty-host` et `nyris` dans `bin/<version>/` (0700, binaires 0755), sans écraser un dossier présent ;
    - `pub fn switch(paths, version: &str) -> io::Result<()>`. `bin/previous` reçoit l'ancienne cible de `current`.
      Unix : lien créé à côté, puis `rename` ; Windows : fichier texte `current` écrit par `write_current` (J14a T5) ;
    - `pub fn ensure_current(paths, bundled_dir: &Path, bundled_version: &Version) -> io::Result<()>` : si `current`
      manque ou est plus ancien que la version empaquetée, `install` puis `switch`. C'est la voie d'un `brew
      upgrade`, d'un glisser à la main ou d'un premier lancement.
  - `client.rs` :
    - `daemon_binary()` : `NYRIS_DAEMON_BIN`, puis, si le binaire courant est empaqueté (`option_env!("NYRIS_PACKAGED")`
      posé par la CI de J14a), `ensure_current` puis `bin/current/nyris-daemon` ; sinon le voisin (développement) ;
    - `ensure_daemon` : après la poignée de main, si le démon qui tourne est plus ancien que la version empaquetée,
      `DaemonRestart {}`, puis nouvel essai. Les terminaux sont gardés : ils vivent dans le pty-host.
  - `hook_binary()` : macOS et Linux empaquetés → `bin/current/nyris` ; Windows : inchangé (J14a).
  - `service.rs` (J11b) : le plist launchd et l'unité systemd lancent `<data_dir>/bin/current/nyris-daemon` dans une
    installation empaquetée.
  - `pose_macos.rs` : `pub(crate) async fn pose(state, v: &str) -> Result<(), v1::Error>`. Déroulé :
    1. si `/Applications/Nyris.app` n'est pas inscriptible par l'utilisateur (`access(W_OK)` sur le dossier parent et
       le paquet), ou si J14a T12 a relevé que « Gestion des apps » bloque le `rename` d'un paquet ad hoc : mode
       `notify` forcé, et « Installer » ouvre le `.dmg` téléchargé (`open <dmg>`), qui est alors demandé au
       téléchargement → `update_bundle_unwritable` ;
    2. attente de la fermeture des connexions de l'app (10 s), sinon `update_blocked` ;
    3. **revérification** : somme de l'archive contre le manifeste gardé ; signature du système au chemin A sur
       `prepared/Nyris.app` ;
    4. `rename(prepared/Nyris.app → <dossier des apps>/.Nyris-<v>.app)`. Hors du même volume : copie par `ditto`, puis
       nouvelle vérification de la signature sur la copie ;
    5. `rename(Nyris.app → <data_dir>/update/previous/Nyris.app)` si même volume, sinon
       `<dossier des apps>/.Nyris-previous.app` ; puis `rename(.Nyris-<v>.app → Nyris.app)` ;
    6. `stable::install(v, Nyris.app/Contents/MacOS)`, puis `switch` ;
    7. manifeste de la version partante copié dans `update/previous/nyris-release.json` (pour
       `reads_newer_schema`, T8) ;
    8. `pending.json` `{ from, to: v, kind: MacApp, posed_at: now, … }` ;
    9. sentinelle lancée (T6) ;
    10. relance de l'app par `<dossier des apps>/Nyris.app/Contents/MacOS/nyris-app` (chemin absolu, jamais `open
        -a`) ;
    11. sortie propre du démon. launchd, ou la CLI, ou l'app relance `bin/current`, qui reprend le pty-host par le
        *handover* de J2.
    Le dossier des apps est le parent de `bundle_path` (`UpdateMarkOk`). Sous `test-keys`, la variable
    `NYRIS_UPDATE_APPS_DIR` le remplace.
  - `UpdateApply` : geste humain (`confirm::human_gesture`, sinon `confirm::refusal`), version égale à l'offre prête,
    puis pose selon `InstallKind` (T5).
- [ ] **Step 1 : tests rouges** (démon réel, faux dossier des apps, faux `Nyris.app` construit par le test avec un
  `Info.plist` et de faux binaires) :
  - `stable_install_and_switch` : `current` et `previous` justes ; un second `switch` ne perd pas `previous` ;
  - `ensure_current_after_manual_replace` : paquet plus récent → nouvelle copie et bascule ; même version → rien ;
  - `pose_reverifies_before_rename` : l'archive est modifiée après le téléchargement → pose refusée,
    `/Applications/Nyris.app` intact ;
  - `pose_macos_swaps_bundle` : ancien paquet dans `update/previous/`, nouveau en place, `pending.json` écrit, l'app
    relancée par chemin absolu (le faux `nyris-app` écrit son `argv[0]`) ;
  - `pose_unwritable_falls_back_to_notify` ;
  - `update_apply_needs_gesture` : depuis une connexion d'agent → `confirmation_required`.
- [ ] **Step 2 :** construction comme en T3, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p
  nyris-runtime -p nyris-daemon --features nyris-daemon/test-keys -- --test-threads=3 stable_ ensure_current pose_
  update_apply` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « mises à jour : pose macOS, copie stable du démon, bin/current ».

### Task 5 : pose sous Windows, AppImage ; `.deb` et `.rpm` en avis

**Files :** Create `crates/nyris-daemon/src/update/{pose_windows.rs,pose_appimage.rs}` ; Modify
`crates/nyris-daemon/src/update/mod.rs`, `crates/nyris-launcher/src/{lib.rs,bin/nyris-launcher.rs}` ; Test :
`#[cfg(test)]`, `crates/nyris-daemon/tests/update.rs`, `crates/nyris-launcher/tests/health.rs`.

**Interfaces :**
- Consumes : `InstallKind` (T3) ; `stable` (T4) ; `read_current`, `write_current` (J14a T5) ; `Pending` (T2).
- Produces :
  - `pose_windows.rs` : `pub(crate) async fn pose(state, v) -> Result<(), v1::Error>`. Déroulé :
    1. revérification de l'installateur (somme, puis Authenticode au chemin A) ;
    2. `<installateur> /S` ; attente de la fin, 5 min au plus ; code ≠ 0 → `update_os_signature` si la signature est
       en cause, sinon `net_failed` ;
    3. `current` du lanceur vaut maintenant `app-<v>` (contrôlé) ;
    4. `stable::install(v, <racine>\app-<v>)` (dans `%LOCALAPPDATA%\Nyris\bin\<v>\`), puis `switch` ;
    5. `pending.json` (`kind: WindowsApp`, `from` = l'ancien `app-<version>`) ; sentinelle (T6) ;
    6. aucune fenêtre fermée. « Redémarrer pour mettre à jour » relance par `<racine>\Nyris.exe`.
  - Lanceur (`nyris-launcher`, sans argument de réglage), avant de lancer l'app :
    - `pending.json` présent, de genre `WindowsApp`, dans la fenêtre, `app_ok` faux → `bump_app_launches`. À
      `APP_LAUNCHES_MAX`, **retour du paquet** : `write_current(from)`, version écartée ajoutée à `trust.json`, avis
      `rolled_back` écrit dans `update/rolled_back.json`, puis lancement de l'app précédente ;
    - le démon n'est pas touché ici : sa sentinelle s'en charge (T6) ;
    - le lanceur lit `pending.json` et `trust.json` par `nyris_runtime::release::pending` : un seul code.
  - `pose_appimage.rs` :
    1. `<chemin>.nyris-<v>` écrit à côté de l'AppImage (même dossier ; non inscriptible → `update_bundle_unwritable`) ;
    2. revérification de la somme ;
    3. `chmod 0755` ;
    4. `rename(<chemin> → <chemin>.previous)`, puis `rename(<chemin>.nyris-<v> → <chemin>)` ;
    5. binaires du démon tirés de la nouvelle AppImage (`<chemin> --appimage-extract 'usr/lib/nyris/*'` dans un
       dossier temporaire 0700), puis `stable::install` et `switch` ;
    6. `pending.json` (`kind: AppImage`) ; sentinelle ; relance de l'app par `<chemin>`.
  - `.deb` et `.rpm` : aucune pose. `install_note = "deb"` (ou `"rpm"`) et avis `deb_rpm` avec la commande montrée
    (« Mettre à jour avec apt : `sudo apt update && sudo apt install nyris` », ou `sudo dnf upgrade nyris`). Nyris ne
    lance jamais la commande. `UpdateApply` → `update_unavailable`. La copie avant migration (T7) couvre ce chemin.
- [ ] **Step 1 : tests rouges** :
  - `pose_appimage_swaps_file` (faux AppImage : script qui répond à `--appimage-extract`) ; `.previous` présent ;
  - `deb_rpm_notice_only` : `UpdateApply` → `update_unavailable`, aucune commande lancée (faux `sudo` jamais appelé) ;
  - `launcher_counts_and_rolls_back` (`tests/health.rs`, sur les trois OS : le lanceur prend la racine en argument
    sous `cfg(test)`). Deux lancements sans `app_ok` → `current` revient à `from` ; hors fenêtre → rien ;
  - `pose_windows_runs_silent_installer` (`#[cfg(windows)]`, faux installateur qui écrit `app-<v>` et `current`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-launcher
  --features nyris-daemon/test-keys -- --test-threads=3 pose_ deb_rpm launcher_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon et du lanceur ; le travail
  Windows de la CI est vert.
- [ ] **Step 5 :** commit « mises à jour : pose Windows et AppImage ; deb et rpm en avis ».

### Task 6 : santé — fenêtre de 15 min, lancements comptés, retour exécuté par le démon précédent, restauration et réconciliation

> **Amendement (pré-vol J14, C7)** : `Lost.vault_orphans` est rempli par J14i T7 et `Lost.mcp_tokens` par J14z T13
> (amendements posés dans ces plans). Avec les profils nommés (J14p), l'étape 6 restaure la copie de **chaque** profil
> dont la copie est dans la fenêtre, verrou de journal de ce profil pris avant le `rename` (extension écrite par J14p
> T2) ; avant J14p, le seul profil par défaut.
>
> **Amendement (pré-vol J14, C15)** : l'étape 8 supprime aussi le marqueur de lancement du mode sans échec
> (`remove_file(paths.launch_marker())`, `NotFound` ignoré) ; ligne ajoutée par J14e T4. Le retour ne dépend jamais de
> `nyris-app`.

**Files :**
- Create `crates/nyris-daemon/src/update/{health.rs,sentinel.rs,rollback.rs,after_restore.rs}` ;
- Modify `crates/nyris-daemon/src/{main.rs,server.rs}` ;
- Test : `crates/nyris-daemon/tests/update_health.rs`.

**Interfaces :**
- Consumes : `Pending`, `in_window`, `Trust` (T2) ; `stable::{current, previous, switch}` (T4) ; les poses (T4, T5) ;
  `protocol_hold` (T2).
- Produces :
  - `main.rs`, **après** `Paths::resolve`, et **avant** `logging::init` et `db::open`. Appel de
    `health::on_start(&paths)` :
    - lit `update/pending.json` et incrémente `daemon_starts` (écriture atomique) ;
    - si `daemon_starts >= DAEMON_STARTS_MAX`, `daemon_ok` faux, `in_window`, et si le binaire courant est celui de
      `to` : `exec` de `bin/previous/nyris-daemon --update-sentinel --rollback-now` (Unix `execv` ; Windows : lancement
      détaché, puis sortie). Rien d'autre n'est fait par ce binaire ;
    - les options `--update-sentinel [--rollback-now] [--manual]` sont lues avant tout le reste.
  - `health.rs` :
    - `pub(crate) fn mark_daemon_ok(paths)` : appelé après la poignée de main avec le pty-host et `db::open`
      (migrations faites) ;
    - `UpdateMarkOk` : `bundle_version == to` → `app_ok` ; `bundle_path` gardé dans `update_state` ;
    - les deux vrais → `pending.json` **supprimé**, `trust.installed_signing` mis à jour, `healthy_at` écrit dans
      `update/previous/nyris.db.json` (T7, pour le délai de 7 jours).
  - `sentinel.rs` : `pub fn run(paths, rollback_now: bool, manual: bool) -> !`. Processus détaché, journal à part
    (`logs/update-sentinel.log`) :
    - `rollback_now` → `rollback::run` puis sortie ;
    - sinon, boucle toutes les 5 s, jusqu'à la fin de la fenêtre ou la suppression de `pending.json` (version saine) :
      - **app** (macOS, AppImage) : après chaque lancement de l'app par la pose ou par la sentinelle, `app_launches +=
        1`. Sans `app_ok` dans les 60 s, un échec est compté, puis l'app est relancée une fois. À `APP_LAUNCHES_MAX`
        échecs → `rollback::run` ;
      - **démon** : `daemon_starts >= 3` avec `daemon_ok` faux, ou aucun démon joignable sur la socket depuis 2 min →
        `rollback::run`.
  - `rollback.rs` : `pub(crate) fn run(paths, manual: bool, restore_db: bool) -> Result<(), RollbackError>`.
    Exécuté par le binaire précédent seulement. Déroulé :
    1. le démon cassé est arrêté (`SIGTERM`, puis `SIGKILL` après 5 s), par le pid inscrit dans son verrou de version
       (`daemon-v{N}.lock`). T10 ajoute ici la prise du **verrou de journal** avant toute écriture sur la base ;
    2. automatique : `in_window`, sinon rien ;
    3. `protocol_hold` du manifeste de `from` (`update/previous/nyris-release.json`) contre le pty-host qui tourne :
       retenue → avis `pty_host_pending` « Redémarrer les terminaux d'abord », rien d'autre ;
    4. `stable::switch(from)` ;
    5. paquet : macOS, `rename(Nyris.app → update/discarded/Nyris-<to>.app)` puis `rename(update/previous/Nyris.app →
       Nyris.app)` ; AppImage, `.previous` remis en place ; Windows, rien (le lanceur, T5) ;
    6. base : copie présente, et `db_migrated_at` dans les 15 min (automatique) ou `restore_db` (à la main) → les
       différences sont relevées (`after_restore::diff`), puis `rename(copie → nyris.db)` et `nyris.db-wal` et
       `nyris.db-shm` supprimés ;
    7. `to` ajouté à `trust.discarded` ;
    8. `pending.json` supprimé ; `update/rolled_back.json` `{ from: to, to: from, at, db_restored, lost: … }` ;
    9. relance de l'app précédente par chemin absolu ;
    10. sortie : launchd, ou le prochain client, relance `bin/current`, désormais la version précédente.
  - `after_restore.rs` :
    - `pub(crate) struct Lost { pub devices: Vec<String>, pub mcp_tokens: Vec<String>, pub vault_orphans:
      Vec<String> }` ;
    - `pub(crate) fn diff(live: &Connection, snapshot: &Connection) -> Lost`. Les **appareils appairés** sont faits
      ici : noms présents dans la base vivante et absents de la copie (table des appareils de J11a2, relevée au
      Step 0). `mcp_tokens` (J14z) et `vault_orphans` (J14i) sont remplis par leurs plans, par amendement de cette
      fonction ;
    - au premier démarrage après un retour, le démon lit `rolled_back.json` et émet `UpdateNotice { kind:
      "rolled_back", items }` : « Nyris est revenu à 1.2.3. Appareils à appairer de nouveau : … ».
- [ ] **Step 0 :** relever le nom de la table des appareils appairés (`grep -rn "CREATE TABLE" crates/nyris-daemon/migrations/
  | grep -i device`).
- [ ] **Step 1 : tests rouges** (`tests/update_health.rs`). Deux versions de faux démons : le binaire de test, lancé
  avec `NYRIS_FAKE_VERSION` et un mode qui panique, sous `test-keys` seulement :
  - `update_crash_loop_rollback` : le nouveau démon panique au démarrage. Au troisième, `exec` de `bin/previous` ;
    `current` revient ; base restaurée ; version écartée ;
  - `update_auto_rollback_guarded` :
    - compteurs sous les seuils → rien ;
    - compteurs forcés après 15 min → rien ;
    - app qui meurt à `exec` deux fois → retour (compté par la sentinelle) ;
    - le retour est exécuté par le binaire de `bin/previous` (son `argv[0]` est journalisé) ;
    - version saine → `pending.json` supprimé ;
  - `pending_tampered_ignored` : `posed_at` futur → rien ; `from` qui vise une autre version que `bin/previous` → rien
    (le retour vise toujours `bin/previous`) ;
  - `restore_only_in_window` : migration vieille de 16 min → paquet revenu, base gardée, avis qui le dit ;
  - `rollback_runs_previous_binary` ;
  - `after_restore_lists_devices`.
- [ ] **Step 2 :** construction comme en T3, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p
  nyris-daemon --features test-keys --test update_health -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « mises à jour : santé, sentinelle, retour par le démon précédent ».

### Task 7 : copie avant migration dans l'exécuteur de migrations ; règle de retenue du pty-host

> **Amendement (pré-vol J14, C6)** : les schémas se comparent par ensemble, jamais par maximum. `db::open` calcule
> `unknown = applied − MIGRATIONS` : non vide → la base n'est pas ouverte (journal « base plus récente que cette
> version », sortie 1, `update_schema_newer` au client), sauf si le binaire est compilé avec `READS_NEWER_SCHEMA =
> true`, la constante que J14a T9 écrit en `reads_newer_schema`. `nyris.db.json` gagne les listes `applied` et
> `pending` (`schema_from`/`schema_to` restent, pour l'affichage). `db_schema` du manifeste est informatif : aucun
> code ne le compare. Tests ajoutés : `unknown_migration_refuses_open`, `out_of_order_pending_snapshotted` (base qui a
> 0022 sans 0019 → copie faite, 0019 appliquée).

**Files :** Modify `crates/nyris-daemon/src/db.rs`, `crates/nyris-daemon/src/update/{mod.rs,rollback.rs}` ; Test :
`#[cfg(test)]` de `db.rs`, `crates/nyris-daemon/tests/update.rs`.

**Interfaces :**
- Consumes : `db::open`, `MIGRATIONS` ; `Pending` (T2) ; `protocol_hold` (T2).
- Produces :
  - `db.rs` :
    - `pub fn open(path: &Path) -> rusqlite::Result<Db>` garde sa signature. Il appelle `open_with_snapshot(path,
      path.parent().map(|d| d.join("update/previous")))` ;
    - `pub fn open_with_snapshot(path, snapshot_dir: Option<PathBuf>) -> rusqlite::Result<Db>`. Après
      `schema_migrations`, et avant la boucle :
      - `applied` = ensemble des versions présentes ; `pending` = versions de `MIGRATIONS` absentes ;
      - si `applied` n'est pas vide (base existante) et `pending` non plus :
        1. `remove_file(<dir>/nyris.db)` s'il existe (une seule copie) ;
        2. `VACUUM INTO '<dir>/nyris.db'`, hors transaction ;
        3. droits 0600 ;
        4. `<dir>/nyris.db.json` `{ schema_from: max(applied), schema_to: max(MIGRATIONS), at, healthy_at: null }` ;
        5. si `pending.json` existe, `db_migrated_at = at`.
      - **un échec de la copie arrête l'ouverture** (erreur rendue, aucune migration faite) : le démon journalise
        « copie avant migration impossible » et sort 1 ;
    - base neuve : pas de copie.
  - Règle de retenue appliquée **à la pose** (`UpdateApply`, mode `auto`) et **au retour** (automatique et à la
    main) : `protocol_hold` du manifeste visé contre `pty_host::running_protocol()` (T9) → `update_protocol_hold`,
    avec le texte « Redémarrer les terminaux d'abord ».
- [ ] **Step 1 : tests rouges** :
  - `migration_snapshot` : base à la migration 7, `open` avec `MIGRATIONS` à 19. La copie existe en 0600, elle porte
    le schéma 7 (`schema_migrations` relu), et `nyris.db.json` est juste. Une seconde ouverture ne refait pas de copie ;
  - `fresh_db_no_snapshot` ;
  - `snapshot_failure_blocks_migration` : dossier de la copie en lecture seule → erreur, base toujours au schéma 7 ;
  - `update_protocol_hold` (§6) : pty-host au protocole N vivant (faux protocole sous `test-keys`), retour vers un démon
    N−1 → refusé avec « Redémarrer les terminaux d'abord » ; pose vers un démon dont `min_pty_protocol > N` → refusée.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --features test-keys --
  --test-threads=3 snapshot update_protocol_hold` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; la suite de `db.rs` reste verte ; clippy du workspace ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « base : copie avant migration ; retenue du pty-host à la pose et au retour ».

### Task 8 : retour à la main, versions écartées, nettoyage des versions

**Files :** Create `crates/nyris-daemon/src/update/cleanup.rs` ; Modify
`crates/nyris-daemon/src/update/{mod.rs,rollback.rs}`, `crates/nyris-daemon/src/server.rs` ; Test :
`crates/nyris-daemon/tests/update.rs`.

**Interfaces :**
- Consumes : `rollback::run` (T6) ; `nyris.db.json` (T7) ; `Trust` (T2).
- Produces :
  - `UpdateRollback { restore_db }` (geste humain). Les cas, dans l'ordre :
    - pas de `bin/previous` → `update_no_previous` ;
    - retenue du pty-host → `update_protocol_hold` ;
    - copie de base présente et `restore_db` vrai → retour avec restauration ;
    - `restore_db` faux → admis seulement si `reads_newer_schema` du manifeste précédent, sinon
      `update_schema_newer` ;
    - sans copie → retour sans restauration si `reads_newer_schema`, sinon `update_schema_newer` (« La version
      précédente ne lit pas la base actuelle, et sa copie a été supprimée ») ;
    - exécution : le démon lance `bin/previous/nyris-daemon --update-sentinel --rollback-now --manual`, répond, puis
      sort. Le binaire précédent fait le retour.
  - `UpdateState.previous_*` remplis pour le dialogue de l'app : version, présence de la copie, âge de la migration.
  - Versions écartées : `trust.discarded` n'est jamais vidé par une restauration (fichier hors base) ; `choose` les
    saute (T2).
  - `cleanup.rs`, une fois par jour et au démarrage :
    - `bin/<v>` qui n'est ni `current` ni `previous`, et qu'aucun processus vivant n'exécute → supprimé. Les pid
      vivent dans `bin/<v>/.pids`, écrit par le démon et le pty-host au lancement, chaque pid vérifié par `kill(pid,
      0)` ou `OpenProcess` ;
    - `update/<version>/` de plus de 30 jours → supprimé ;
    - `update/previous/nyris.db` → supprimé 7 jours après `healthy_at` ;
    - `update/previous/Nyris.app` et `update/discarded/*` → supprimés quand `pending.json` n'existe plus et que 7
      jours ont passé depuis la santé ;
    - Windows : `app-<v>\` hors `current` et hors précédent → supprimé, par le lanceur (`--setup cleanup`).
- [ ] **Step 1 : tests rouges** :
  - `manual_rollback_with_restore` ;
  - `manual_rollback_without_copy_needs_reads_newer` ;
  - `discarded_survives_restore` : retour, base restaurée, `choose` saute encore la version ;
  - `cleanup_keeps_current_previous_and_running` ;
  - `db_copy_deleted_after_7_days`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --features test-keys --
  --test-threads=3 manual_rollback discarded_ cleanup_ db_copy` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « mises à jour : retour à la main, versions écartées, nettoyage ».

### Task 9 : pty-host différé, `nyris daemon restart [--pty-host]`

**Files :**
- Modify `crates/nyris-daemon/src/pty_host.rs`, `crates/nyris-runtime/src/paths.rs`, `crates/nyris-protocol/src/lib.rs`,
  `crates/nyris-daemon/src/{server.rs,main.rs}`, `crates/nyris-cli/src/main.rs`, `.github/workflows/ci.yml` ;
- Test : `crates/nyris-daemon/tests/update.rs`, `crates/nyris-cli/tests/`.

**Interfaces :**
- Consumes : `PtyHostClient`, `connect_or_launch`, `default_binary` ; *handover* de J2 ; `stable::current` (T4).
- Produces :
  - `nyris-protocol` : `pub const MIN_PTY_HOST_MAJOR: u32 = 1;`, le plus vieux protocole de pty-host que ce démon
    parle. La CI de J14a le publie en `min_pty_protocol`, à la place de la variable `vars.NYRIS_MIN_PTY_PROTOCOL`
    (amendement de J14a T9 porté ici).
  - `paths.rs` : `pty_host_endpoint_v(m)`, `pty_host_token_path_v(m)`, `pty_host_lock_path_v(m)`. Les fonctions sans
    `_v` appellent `_v(PTY_HOST_MAJOR)`.
  - `pty_host.rs` :
    - `pub async fn connect_any(paths, bin) -> io::Result<(PtyHostClient, u32)>` : essaie les sockets de
      `PTY_HOST_MAJOR` jusqu'à `MIN_PTY_HOST_MAJOR`. Le premier pty-host vivant est repris (*handover*) ; aucun →
      lancement de `bin` ;
    - `pub(crate) fn running_protocol(state) -> u32` ;
    - **prise différée** : si le pty-host repris parle un protocole plus bas que `PTY_HOST_MAJOR`, le nouveau n'est
      pas lancé. `pending_pty_protocol = PTY_HOST_MAJOR` et avis `pty_host_pending`. Le nouveau prend la main quand le
      nombre de terminaux vivants tombe à 0 (vérifié à chaque fermeture de terminal), ou au prochain démarrage sans
      pty-host vivant (redémarrage de la machine), ou sur le geste ci-dessous.
  - `DaemonRestart { pty_host, dry_run }` :
    - `pty_host` faux : le démon répond, puis sort proprement. Les terminaux restent dans le pty-host, et le client
      relance `bin/current` ;
    - `pty_host` vrai : geste humain (sinon `confirm::refusal`). `dry_run` → `DaemonRestartPlan` (nombre de
      terminaux, ceux qui ont un agent relancé par la reprise de J6). Sinon arrêt du pty-host, puis lancement du
      nouveau depuis `bin/current`, puis relance des agents (reprise de J6) ; `done = true`.
  - CLI : `nyris daemon restart [--pty-host] [--yes]`. Avec `--pty-host` : plan imprimé (« 3 terminaux se fermeront ;
    agents relancés : … »), puis confirmation sur un terminal interactif sauf `--yes`. Depuis un agent → 3.
  - `ci.yml`, travail `pty-host-compat` :
    - construit `nyris-pty-host` de la dernière étiquette `v*` admise (`git worktree add` de l'étiquette dans
      `target/compat`) ;
    - lance `update_pty_host_deferred` avec `NYRIS_PTY_HOST_BIN` pointé sur ce binaire ;
    - tant qu'aucune étiquette n'existe, l'étape **sort 0 en l'écrivant** (« aucune publication : compatibilité non
      jouée ») : jamais un succès muet.
- [ ] **Step 1 : tests rouges** :
  - `update_pty_host_deferred` (§6) : un faux pty-host N−1 (binaire de test sous `test-keys`, qui annonce `major = 0`
    sur `pty-host-v0`, avec `MIN_PTY_HOST_MAJOR` abaissé sous `test-keys`). Le démon N le reprend avec ses terminaux,
    `pending_pty_protocol` est posé, et le nouveau n'est pas pris tant qu'un terminal vit. Fermeture du dernier → pris ;
  - `pty_host_restart_needs_gesture` : depuis un agent → 3 ;
  - `daemon_restart_keeps_terminals` ;
  - `restart_plan_lists_agents`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --features
  nyris-daemon/test-keys -- --test-threads=3 pty_host daemon_restart restart_plan` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « pty-host : protocoles admis, prise différée, daemon restart --pty-host ».

### Task 10 : verrou de journal

**Files :** Create `crates/nyris-daemon/src/journal_lock.rs` ; Modify `crates/nyris-daemon/src/{main.rs,lib.rs}`,
`crates/nyris-runtime/src/paths.rs` ; Test : `crates/nyris-daemon/tests/journal_lock.rs`.

**Interfaces :**
- Consumes : `Paths` ; `libc` (déjà au lock) ; `windows-sys` (`Win32_Storage_FileSystem`, `LockFileEx`).
- Produces :
  - `paths.rs` : `pub fn journal_lock_path(&self) -> PathBuf` = `<data_dir>/nyris.db.lock`.
  - `journal_lock.rs` :
    - `pub struct JournalLock { file: File }` ; `pub fn acquire(paths) -> io::Result<JournalLock>` ;
    - le verrou est exclusif et bloquant (`flock(LOCK_EX)` ou `LockFileEx(LOCKFILE_EXCLUSIVE_LOCK)`). Il est pris dans
      un fil, avec une ligne de journal toutes les 10 s (« en attente du verrou de journal, tenu par le pid … ») ;
    - le pid du détenteur est écrit dans le fichier une fois le verrou pris (lu par le retour, T6) ;
    - verrou rendu par le système à la mort du processus.
  - `main.rs` : `acquire` **avant** `db::open` et avant l'ouverture de tout journal de terminal ; le `JournalLock` vit
    jusqu'à la fin de `run`.
  - **Contrôle après le verrou** (`pub fn still_current(paths) -> bool`, appelé juste après `acquire`) : dans une
    installation empaquetée, le dossier du binaire courant (`bin/<v>/`) doit être la cible de `bin/current`, et `<v>`
    ne doit pas être dans `trust.discarded`. Sinon le processus rend le verrou et **remplace son image par
    `bin/current/nyris-daemon`** (`execv` ; Windows : lancement détaché puis sortie), sans ouvrir la base. Pourquoi :
    pendant un retour, launchd ou `ensure_daemon` relance le démon de `to`, qui attend le verrou tenu par la
    sentinelle ; sans ce contrôle, il reprendrait la main après le retour et migrerait la base restaurée. Le verrou par protocole (`daemon-v{N}.lock`) reste à côté : il empêche deux démons d'une
    même version de répondre, le verrou de journal empêche deux démons de versions différentes d'écrire.
- [ ] **Step 1 : tests rouges** — `blocked_daemon_exits_after_rollback` : un démon de `to` attend le verrou tenu par
  une sentinelle ; la sentinelle bascule `bin/current` vers `from`, écarte `to` et rend le verrou ; le démon bloqué
  n'ouvre pas la base (son schéma ne bouge pas) et passe la main à `bin/current`. Puis `journal_lock` (§6) : un premier démon tient le verrou ; un second démon (autre
  `PROTOCOL_VERSION` simulé sous `test-keys`, même `NYRIS_HOME`) n'ouvre pas la base pendant 3 s (la date de
  modification de `nyris.db` ne bouge pas, et son journal dit « en attente ») ; le premier sort, le second prend la
  main.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --features test-keys --test
  journal_lock -- --test-threads=3` (les deux tests) → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : verrou de journal exclusif ».

### Task 11 : app — pastille, barre d'état, notification, bandeau de sécurité, notes, page Mises à jour, « paquet remplacé sur le disque »

**Files :**
- Create `crates/nyris-app/src/update/{mod.rs,pill.rs,page.rs,banner.rs,dialogs.rs}` ;
- Modify `crates/nyris-app/src/{status_bar.rs,notify.rs,commands.rs,main.rs}`, la barre de gauche (`sidebar/mod.rs`),
  `crates/nyris-app/src/settings_window/mod.rs` (`Section::Updates`), `keymap/defaults.rs` si une commande y est
  liée ;
- Test : `#[cfg(test)]` de chaque fichier (`gpui::TestAppContext`).

**Interfaces :**
- Consumes : `UpdateState`, `UpdateProgress`, `UpdateStateChanged`, `UpdateNotice` (T1) ; `TextView::markdown` (J9) ;
  `notify.rs` (J6) ; `status_bar.rs` (J4) ; jetons `NyrisTokens` (J1).
- Produces (textes en français ; accent `#e0a458` par les jetons seulement) :
  - `UpdateModel` (entité gpui) : état, événements, actions `check`, `download`, `apply`, `rollback`, `set_settings`.
  - `pill.rs` : pastille dans la barre de gauche et dans la barre d'état :
    - « Mise à jour 1.2.0 » avec la progression ;
    - puis « Redémarrer pour mettre à jour » ;
    - un clic ouvre les notes (`TextView::markdown` de `UpdateNotes`) ;
    - phase `HELD` : la raison en infobulle.
  - Notification « Nyris 1.2.0 est disponible » : une fois par version (`notified_version`), par `notify.rs`.
  - `banner.rs` :
    - **sécurité** (`security`) : « Mise à jour de sécurité : Nyris 1.2.1 corrige une faille. Installer maintenant »,
      non masquable tant que la version installée est sous `min_safe_version` ;
    - **paquet remplacé** : l'app relit toutes les 60 s la version de son propre paquet (`NyrisVersion` de
      `Info.plist`, `current` sous Windows, `mtime` de l'AppImage). Si elle a changé : « Nyris a été remplacé sur le
      disque (1.3.0) — Redémarrer » ;
    - avis `stale` « Aucune publication récente vérifiée », `min_os` « Nyris 1.4 demande macOS 15 ; vous restez en 1.3 »
      (lien des notes, une fois par publication), `rolled_back` (liste des appareils à appairer de nouveau),
      `pty_host_pending` (« Une mise à jour des terminaux attend : Redémarrer les terminaux »), `deb_rpm` (la commande
      à copier).
  - `page.rs`, Réglages > Mises à jour :
    - mode : Désactivé / Me prévenir / Automatique ;
    - délai : 0, 1, 3, 7, 14, 30 jours ;
    - canal : Stable / RC / Nightly (T12) ;
    - « Vérifier maintenant » (⌥-clic sous macOS : T12) ;
    - version installée, dernière vérification ;
    - « Revenir à la version précédente » ;
    - « Redémarrer les terminaux » (plan de `DaemonRestart { dry_run }`, puis confirmation).
  - `dialogs.rs`, dialogue du retour :
    - avec copie : « Les changements faits depuis la mise à jour (il y a 2 h) seront perdus : projets ajoutés,
      réglages, historique » ;
    - « Revenir sans restaurer la base », seulement si `previous_reads_newer_schema` ;
    - refus expliqué sinon.
  - **Mode `auto`** : l'app envoie `UpdateAppIdle { idle_s, blocking_work }` toutes les 60 s quand la phase est
    `READY`. `blocking_work` = composer non vide ou fichier modifié non enregistré dans une fenêtre. Sur
    `AppQuitForUpdate`, l'app revérifie : travail non enregistré → `AppCommandDone { ok: false }` ; sinon elle ferme ses
    fenêtres et quitte.
  - Au lancement : `UpdateMarkOk { bundle_path, bundle_version }` après le premier rendu de la fenêtre principale.
  - Accessibilité : la pastille et les bandeaux ont un rôle et un libellé (J1 §5.4) ; la progression a une valeur
    textuelle.
- [ ] **Step 1 : tests rouges** :
  - `pill_states` (`READY` → « Redémarrer pour mettre à jour ») ;
  - `notification_once_per_version` ;
  - `security_banner_not_dismissible` ;
  - `bundle_replaced_detected` (version lue par une fonction injectable) ;
  - `auto_quit_refused_with_unsaved_work` ;
  - `rollback_dialog_texts` ;
  - `mark_ok_sent_after_first_frame` ;
  - `every_command_is_wired` (décompte mis à jour).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 update::` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : pastille, notification, bandeaux, page Mises à jour ».

### Task 12 : canaux Stable, RC, Nightly ; build locale par ⌥-clic ; mise à jour à distance avec `HumanProof` ; CLI `update`

**Files :**
- Create `crates/nyris-daemon/src/update/local_build.rs`, `crates/nyris-cli/src/update.rs` ;
- Modify `crates/nyris-daemon/src/update/mod.rs`, `crates/nyris-daemon/src/server.rs`,
  `crates/nyris-app/src/update/page.rs`, `crates/nyris-cli/src/main.rs`, `packaging/macos/Info.plist.in` (J14a) ;
- Test : `crates/nyris-daemon/tests/update.rs`, `crates/nyris-cli/tests/update.rs`.

**Interfaces :**
- Consumes : `UpdateSettingsSet` ; la pose macOS (T4) ; `HumanProof` et `confirm::human_gesture` (J11a1, J11a2) ;
  `agent_marked` et `exit_for` (J8a).
- Produces :
  - **Canaux** :
    - `UpdateSettingsSet { channel }` (geste humain) relance une vérification ;
    - RC → Stable : aucune version proposée tant que Stable ne dépasse pas l'installée (règle de T2) ;
    - choisir Nightly sur une installation au chemin A : la page dit « Les Nightly sont signées ad hoc : une
      installation signée ne les pose pas. Installez une Nightly à la main depuis la page des publications ; elle se
      mettra ensuite à jour seule ». C'est le plancher `signing` de J14a ;
    - les démons gérés de J11i suivent le canal de la machine qui les installe (`release_for` de J14a T9 lit le canal
      dans `update_state`).
  - **Build locale** (macOS seulement) : `UpdateInstallLocal { app_path, accept_unsigned }`, portée `LOCAL_ONLY` plus
    geste humain. Contrôles, dans l'ordre :
    1. `app_path` est un `.app` dont `CFBundleIdentifier` vaut `dev.nyris.app` ;
    2. `NyrisProtocol` et `NyrisPtyProtocol` de son `Info.plist` : le démon qui tourne doit pouvoir lui céder la main,
       et le pty-host qui tourne doit être dans la plage de la build. Sinon `update_local_refused` ;
    3. `codesign -dv` : signature ad hoc admise seulement si `accept_unsigned` (dialogue « Build non signée : le
       trousseau et les autorisations seront redemandés »).
    Puis pose par T4 (`kind: LocalBuild`, retour compris). `local_build = 1` ; « À propos » affiche « build locale » ;
    la prochaine publication signée est de nouveau proposée.
    `Info.plist.in` gagne `NyrisProtocol` (`PROTOCOL_VERSION`) et `NyrisPtyProtocol` (`PTY_HOST_MAJOR`, et
    `MIN_PTY_HOST_MAJOR` dans `NyrisMinPtyProtocol`), remplis par `scripts/macos-dev-app.sh`.
  - App : ⌥-clic sur « Vérifier maintenant » ouvre un sélecteur de `.app` (`cx.prompt_for_paths`), puis le dialogue.
  - **À distance** : `update.v1` passe sur le lien.
    - `UpdateStatus` et `UpdateCheck` en lecture ;
    - `UpdateApply` exige `HumanProof`, par `scope::admit` de J11a1 (`HumanGesture` → `human_gesture` →
      `human_proven`) ;
    - le démon distant pose comme en local : s'il a une app, `AppRelay::send(AppQuitForUpdate { version }, 15_000)`.
      Refus de l'app → `update_blocked` (« Travail non enregistré sur <machine> ») ; pas d'app → pose directe ;
    - `UpdateInstallLocal` n'est jamais servi sur un lien (`LOCAL_ONLY`).
  - **CLI** `crates/nyris-cli/src/update.rs`, formes du §5.29 :
    - `nyris update status [--json]` ; `nyris update check` ;
    - `nyris update install [--local <chemin.app>] [--accept-unsigned]` ;
    - `nyris update rollback [--keep-db]` ;
    - `nyris update channel <stable|rc|nightly>` ; `nyris update mode <off|notify|auto> [--delay <jours>]`.
    `install`, `rollback`, `channel` et `mode` depuis un agent → 3 (`confirmation_required`), avant tout appel.
- [ ] **Step 1 : tests rouges** :
  - `update_agent_refused` (§6) : `nyris update install` depuis un terminal marqué → 3 ; de même pour `rollback`,
    `channel` et `install --local` ;
  - `update_remote_proof` (§6) : `UpdateApply` sur un lien sans `HumanProof` → `human_required` ; avec une preuve
    valide → pose (faux dossier des apps) ;
  - `local_build_local_only` : `UpdateInstallLocal` sur un lien → `local_only` ;
  - `local_build_protocol_checked` : `NyrisPtyProtocol` hors plage → `update_local_refused` ;
  - `local_build_unsigned_needs_accept` ;
  - `remote_apply_blocked_by_app` ;
  - `channel_switch_rechecks` ;
  - `cli_update_status_json` (golden).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --features
  nyris-daemon/test-keys -- --test-threads=3 update_agent update_remote local_build remote_apply channel_switch
  cli_update` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « mises à jour : canaux, build locale, pose à distance, CLI update ».

### Task 13 : bout en bout, relecture adverse, `features.md`

**Files :** Create `crates/nyris-daemon/tests/update_e2e.rs` ; Modify `docs/features.md`, `THIRD_PARTY_NOTICES.md`
(régénéré), `docs/release/README.md` (section « Mises à jour : ce que fait le démon »).

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `update_end_to_end` (§6). Déroulé :
    1. manifeste d'exemple signé par les clés de test ;
    2. faux `curl` qui sert l'archive d'un faux `Nyris.app`, dont les binaires sont ceux du workspace, renommés en
       version N+1 par `NYRIS_FAKE_VERSION` ;
    3. téléchargement, vérifications, pose dans le faux dossier des apps, bascule de `bin/current` ;
    4. démon relancé depuis la nouvelle copie ; il reprend le pty-host avec ses terminaux (un terminal ouvert avant la
       pose répond encore à `echo` après) ;
    5. `UpdateMarkOk` du faux app, puis `pending.json` supprimé.
  - Relecture adverse : skill `security-audit` sur le diff de J14b (spec §7). Les constats graves sont corrigés ici ;
    les autres vont aux « Reports ».
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire `update_end_to_end` → FAIL tant que le faux paquet n'est pas assemblé par l'aide de test.
- [ ] **Step 2 :** aide d'assemblage (`tests/support/fake_bundle.rs`) → PASS.
- [ ] **Step 3 : suite complète, une fois** :
  - `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features nyris-daemon/test-keys` ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-launcher
    --features nyris-daemon/test-keys -- --test-threads=3` ;
  - clippy du workspace ; clippy Windows du démon et du lanceur ; `cargo fmt --all --check` ;
  - travaux de CI verts (`pty-host-compat` compris, dit « non joué » tant qu'aucune étiquette n'existe).
- [ ] **Step 4 :** relecture adverse, corrections.
- [ ] **Step 5 :** commit « J14b : bout en bout, relecture, features.md ».

## `docs/features.md` : lignes de J14b

| Ligne | Après J14b | Tâche |
|---|---|---|
| 786 mises à jour automatiques | `[x]` « vérification signée (clé par canal, fraîcheur, rotation), pose macOS, Windows, AppImage ; deb et rpm par le gestionnaire ; santé 15 min et retour par la version précédente ; copie de base avant migration (J14b) » | 2–8 |
| 798 pastille de mise à jour, paquet remplacé | `[x]` « pastille dans la barre de gauche et la barre d'état, notes, bandeau « remplacé sur le disque » (J14b) » | 11 |
| 802 programme de mise à jour intégré | `[x]` « Désactivé, Me prévenir, Automatique ; délai 0–30 jours ; Stable, RC, Nightly ; pose de type ShipIt ; pont Windows d'Orca sans objet (J14 §5.7) (J14b) » | 3, 4, 11, 12 |
| 803 build locale par ⌥-clic | `[x]` « macOS, protocoles vérifiés, signature ad hoc confirmée, retour compris (J14b) » | 12 |
| 804 avis de version minimale de macOS | `[x]` « `min_os` sur les trois OS, avis une fois par publication (J14b) » | 2, 11 |
| 483 `terminal-daemon status\|restart` | `[x]` « `nyris daemon restart [--pty-host]`, état dans `nyris update status` (J14b) » | 9 |
| 585 serveurs distants : mise à jour | `[x]` « appairage, liste et état (J11) ; mise à jour d'une machine appairée avec `HumanProof` (J14b) » (dernière partie, spec §8.2) | 12 |
| 614 écart de versions, canaux | `[x]` « écart de versions et reprise des fils (J11) ; canaux Stable, RC, Nightly, mise à jour du serveur depuis le client (J14b) » (dernière partie, spec §8.2) | 12 |
| 650 mise à jour d'un hôte depuis le téléphone | note « app de bureau d'une machine appairée (J14b) ; CLI d'agents : J14l ; écrans : J14u, J14v » ; case ouverte | 12 |
| 732 verrou de journal, `provider-exec` | `[x]` « `provider-exec` (J12) ; verrou de journal (J14b) » (dernière partie, spec §8.2) | 10 |

Reports des jalons précédents tenus ici : barre d'état et pastille (J4 §8) → T11 ; notification de mise à jour (J6
l. 337) → T11 ; pty-host mis à jour sans fermer les terminaux (J11 l. 483) → T9.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `after_restore::diff` : jetons OAuth MCP perdus depuis la pose | J14z |
| `after_restore::diff` : entrées du trousseau sans ligne, à garder ou supprimer | J14i |
| Section « Mises à jour » rangée dans le registre des réglages et la recherche | J14c T1, T2 |
| Désinstallation : `bin/`, `update/`, `Nyris.exe --setup uninstall` | J14f |
| Mise à jour de l'app Android et iOS par leurs magasins (hors de ce programme) | J14u, J14v |
| Passer une installation signée en Nightly sans geste manuel (décision du propriétaire) | coordinateur |

## Self-review

- **Couverture** :
  - §5.4 vérification → 2, 3 ;
  - §5.5 : réglage et cadence → 3 ; téléchargement et préparation → 3 ; pastille et notes → 11 ; macOS → 4 ; Windows
    et AppImage → 5 ; `.deb` et `.rpm` → 5 ; pty-host et retenue → 7, 9 ; mode `auto` → 11, 12 ; verrou → 10 ; paquet
    remplacé → 11 ; gestes → 4, 8, 12 ; à distance → 12 ;
  - §5.6 : copie → 7 ; états, fenêtre, santé, qui exécute → 6 ; ce qu'un agent peut faire → Review Focus 1 ; après
    restauration → 6 ; retour à la main → 8 ; nettoyage → 8 ; version écartée → 2, 8 ;
  - §5.7 : canaux → 12 ; `min_os` → 2, 11 ; build locale → 12 ;
  - §6, les quatorze tests nommés : chacun a sa tâche.
- **Types** : `Trust`, `Pending`, `in_window`, `accept_manifest`, `accept_freshness`, `choose`, `protocol_hold` (2) ;
  `InstallKind`, `check`, `download`, `os_sig::verify` (3) ; `stable::{install, switch, ensure_current}` (4) ;
  `rollback::run`, `after_restore::diff` (6) ; `open_with_snapshot` (7) ; `connect_any`, `running_protocol`,
  `MIN_PTY_HOST_MAJOR` (9) ; `JournalLock` (10). Mêmes noms d'une tâche à l'autre.
- **Numéros** : dans le bloc de J14b ; réserve 645, 302…304, `AppCommand` 31, champs 410…419.
- **Review Focus** : cinq lignes, chacune avec ses tests dans la tâche propriétaire.
- **Proportion** : signatures, règles et listes fermées ; aucun corps de fonction.
