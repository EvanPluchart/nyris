# J14g — Confidentialité et diagnostics : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de la chaîne de sortie (spec §10.1, §14.1). Part de J14a fusionné (squelette de la fenêtre Réglages,
`scrub`, `net`, migration `0019`) ; tourne en parallèle de J14b, J14d, J14e. J14i l'attend (chaînes stables). Numéros :
table de `2026-12-28-j14a-socle.md` (`Request` 400 `diag_op`, `Response` 187 `diag_result`, `Event` 67 `diag_changed`,
capacité `diag.v1`).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14G`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « aucune télémétrie ; des journaux bornés, des rapports de plantage et de gel locaux, nettoyés, que l'humain
envoie lui-même ; un mode sans échec ; un paquet de diagnostic local ; des traces lisibles et exportables par fichier ;
des budgets de charge utile tenus par la CI » (spec §1, §5.13).

**Architecture :**
- **Protocole** : section `// J14g (diag.v1)` de `settings.proto` ; `Request` 400, `Response` 187, `Event` 67.
- **Runtime** : `crates/nyris-runtime/src/{crash.rs,log_writer.rs}` (crochet de panique commun aux quatre binaires,
  `MakeWriter` à plafond de taille, partagés).
- **Démon** : module neuf `crates/nyris-daemon/src/diag/{mod.rs,crashes.rs,native.rs,hangs.rs,traces.rs,bundle.rs}` ;
  `load/doctor.rs` de J11i étendu (Modify : `Facts` et `lines` gagnent les points de J14g) ; `db/diag.rs` (table `crash_reports` de `0019`) ; `logging.rs` (plafond, couche de traces).
- **App** : `crates/nyris-app/src/diag/{mod.rs,watchdog.rs,safe_mode.rs,banner.rs,feedback.rs,pages.rs}` (garde des gels,
  marqueur de première image, mode sans échec, bandeau de plantage, « Envoyer un avis », pages Confidentialité,
  Autorisations, Diagnostics par `register_block` de J14a) ; `main.rs` (crochet, marqueur, plafond du journal).
- **pty-host** : `crates/nyris-pty-host/src/main.rs` (crochet de panique, plafond du journal).
- **CLI** : `crates/nyris-cli/src/diag.rs` (et `doctor.rs` de J11i, Modify) : `nyris logs`, `nyris trace list|show|export`, `nyris diagnostics
  bundle|symbolize` ; `nyris doctor` **existe** (J11i) : J14g y ajoute ses lignes (réconciliation du 2026-12-28).
- **CI** : `proto/budgets.toml`, test `budgets_within_limits`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, tokio 1.54, `tracing` / `tracing-subscriber` /
`tracing-appender` 0.2 (au lock), `zip` (ajouté par J14e ; si J14e n'est pas fusionné, cette tâche l'ajoute à la même
version, `deflate` par `flate2`), `serde_json`, `prost`. Aucun autre crate neuf.

**Spec :** §2 objectif 7 ; §5.13 en entier ; §5.2 (`scrub`, journal de `net`) ; §5.12 (pages `Privacy`,
`Permissions`, `Diagnostics`) ; §5.22 ligne J14g ; §5.23 (`crash_reports`) ; §5.24 lignes J14g ; §6 (fil de garde,
`scrub`) ; §7 (bandeaux, aperçu du paquet) ; §8 ; §9 (`scrub_*` repris, `budgets_within_limits`) ; §11.1 l. 808–814,
827, 828 ; §11.3 (l. 808, 809, 810, 812) ; §12 Rulings 27–31 ; §14 R26 (attribution TCC, `Info.plist` du démon), R31,
R38.

**Sources (MIT) :** Orca `aa011193` : `src/main/telemetry/consent.ts` (`DO_NOT_TRACK`), `src/main/crash-reporting/`
(rapports au lancement suivant, invite de redémarrage), `src/main/hang-watchdog/` (seuils, rapport du gel précédent),
`src/main/observability/` (contenu du paquet), `src/main/star-nag/` (moments, non repris : remplacé),
`src/renderer/src/components/settings/developer-permissions/` (liste des autorisations macOS, test de réseau local).
T3Code (`docs/user/diagnostics.md`, `docs/internals/16_performance-regressions.md`) : d'après `docs/features.md`
l. 827–828 seulement, pas de code lu. En-tête de chaque fichier repris.

## Carte du parallélisme

Ordre : **1 → 2 → (3 ∥ 4) → 5 → 6 → 7 → 8 → 9 → 10 → 11**. 3 (démon : plantages, gels) et 4 (app : garde, sans échec)
touchent des fichiers disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{settings,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | runtime | 2 | `nyris-runtime/src/{crash.rs,log_writer.rs}`, `main.rs` des quatre binaires, `nyris-daemon/src/logging.rs` |
| 3 | démon | 3 | `nyris-daemon/src/diag/{crashes,native,hangs}.rs`, `db/diag.rs` |
| 3 | app | 4 | `nyris-app/src/diag/{watchdog,safe_mode}.rs`, `main.rs` |
| 4 | démon | 5, 6 | `diag/{traces,bundle}.rs`, `logging.rs` |
| 5 | app | 7, 8 | `nyris-app/src/diag/{banner,feedback,pages}.rs` |
| 6 | CLI | 9 | `nyris-cli/src/diag.rs`, `nyris-cli/src/doctor.rs` (J11i, Modify), guides |
| 7 | CI | 10 | `proto/budgets.toml`, `nyris-protocol/tests/budgets.rs` |
| 8 | seule | 11 | bout en bout, notices, `features.md` |

## Global Constraints

**Confidentialité (spec §5.13, mot pour mot)**
- « **aucune télémétrie, ni anonyme ni sur accord** » ; « l'état de `DO_NOT_TRACK` (respecté : il coupe aussi la
  vérification automatique des mises à jour) » ; « le journal des 30 derniers appels de `net` ».
- « Aucun envoi automatique, aucun Crashpad. » Rien n'est envoyé par Nyris : rapport, paquet, avis.
- Tout ce qui peut quitter la machine (rapport montré, « Copier », issue préremplie, paquet) passe par `scrub` de J14a
  ; les journaux restent locaux et gardent les chemins (« ni valeur de secret ni corps de requête »).
- Rapports `.ips` natifs : « seulement l'exception et les cadres, jamais `crashReporterKey` ni les UUID de machine »
  (règle de l'ancienne spec, reprise : ce serait un identifiant d'installation).

**Journaux et piles (R31)** : plafond « 10 fichiers de 10 Mio par processus » par un `MakeWriter` maison (tracing-appender
ne borne que le nombre) ; `app.log` et `pty-host.log` existent déjà (rien à créer) ; « piles : les symboles de débogage
… publiés à côté des paquets, le rapport garde des adresses et le module, et `nyris diagnostics symbolize` les résout
localement » ; « **pas de capture d'écran par Nyris** … l'avis joint des images choisies par l'humain ».

**Sans échec** : « L'app écrit un marqueur avant sa première image et l'efface après ; deux lancements de suite morts
avant elle → le troisième démarre « sans échec » (thème par défaut, plugins désactivés, fenêtres non restaurées, image de
fond retirée) avec un bandeau qui dit pourquoi et « Redémarrer normalement » ».

**Gels** : vérification toutes les 500 ms ; > 2 s noté (début, dernière commande, 1 000 dernières lignes du journal de
l'app) ; > 10 s et app tuée → rapport au lancement suivant ; « pas d'échantillonnage de la pile » ; le démon surveille sa
boucle `tokio` par une tâche témoin.

**Traces** : `<NYRIS_HOME>/traces/` JSONL, 7 jours, 200 Mio au plus ; « export OTLP par fichier (OTLP/JSON), sans envoi
réseau ».

**Avis** : titre et corps en paramètres de l'URL de nouvelle issue, 6 000 caractères au plus ; images copiées au
presse-papiers, jamais téléversées.

**Étoile** : « pas d'invite ; une ligne dans « À propos » et en bas des « Nouveautés » de la première mise à jour ».

**Interface** : bandeaux en couleur d'erreur ou d'information des jetons de J1, **jamais ambre** ; rôle d'alerte, lus à
l'apparition ; tailles par `zoom::scaled` ; textes français.

**Budgets (§6)** : fil de garde : un réveil toutes les 500 ms, aucune allocation en régime normal, < 0,1 % d'un cœur ;
lecture du marqueur et des rapports au lancement : comprise dans les 5 ms de la spec ; `scrub` < 50 ms pour 1 Mio ;
budgets de charge utile : dépassement > 10 % = échec de CI.

**Machine et tests** : portes de J14a ; porte Windows (tâches 1, 3, 5, 6) ; aucun test ne lance `nyris-app`
(`gpui::TestAppContext`) ; plantages provoqués dans un sous-processus de test (`std::process::Command` sur le binaire de
test avec une variable `NYRIS_TEST_PANIC=1` honorée **seulement** en `cfg(test)` ou build `debug_assertions`) ; horloges
injectées, jamais de `sleep` fixe ; aucun réseau.

## Review Focus

1. **Un rapport montré, copié ou mis dans le paquet ne contient ni chemin personnel, ni nom d'utilisateur, ni secret**
   (texte passé par `scrub`). → tâches 3, 6 (`crash_report_text_scrubbed`, `bundle_every_file_scrubbed`).
2. **Rien ne part de la machine sans geste** : aucun envoi, aucune URL appelée par le démon ou l'app pour un rapport ;
   « Ouvrir sur GitHub » ne fait qu'ouvrir le navigateur. → tâches 7, 8 (`feedback_never_uploads`,
   `no_network_on_crash`).
3. **Deux lancements morts avant la première image donnent un troisième sans échec**, et un lancement réussi remet le
   compteur à zéro. → tâche 4 (`safe_mode_after_two_dead_launches`, `first_frame_clears_marker`).
4. **Un `.ips` natif ne laisse passer ni `crashReporterKey` ni UUID de machine.** → tâche 3
   (`ips_drops_machine_identifiers`).
5. **Le plafond des journaux tient** : jamais plus de 10 fichiers de 10 Mio par processus. → tâche 2
   (`log_writer_caps_size_and_count`).

---

### Task 1 : contrat `diag.v1`

**Files :** Modify `proto/nyris/v1/{settings.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : section vide `// J14g (diag.v1)` de `settings.proto` (J14a), `OperationStarted`, `OperationDone`.
- Produces (`settings.proto`, section J14g) :
  - `DiagOp { oneof op { CrashList crash_list = 1; CrashGet crash_get = 2; CrashDismiss crash_dismiss = 3; TraceList
    trace_list = 4; TraceGet trace_get = 5; BundlePreview bundle_preview = 6; BundleWrite bundle_write = 7; reserved 8;
    HangReport hang_report = 9; } }` (le docteur est la requête 307 `doctor` de J11i) ;
  - `CrashList { bool include_dismissed = 1; }` ; `CrashGet { string id = 1; }` ; `CrashDismiss { string id = 1; }` ;
    `TraceList { int64 since_ms = 1; uint32 limit = 2; }` ; `TraceGet { string trace_id = 1; }` ; `BundlePreview {
    uint32 hours = 1; }` (défaut 24) ; `BundleWrite { string path = 1; repeated string excluded = 2; }` (opération
    longue) ; `DoctorRun {}` ; `HangReport { string process = 1; int64 started_at_ms = 2; uint32 duration_ms = 3; string
    last_command = 4; string log_tail = 5; }` (l'app envoie son gel précédent au démon pour l'indexer) ;
  - `CrashEntry { string id = 1; string process = 2; string kind = 3; string version = 4; int64 at_ms = 5; bool seen = 6;
    bool dismissed = 7; string summary = 8; }` ; `CrashText { string id = 1; string text = 2; }` (déjà nettoyé) ;
    `TraceEntry { string trace_id = 1; string name = 2; int64 start_ms = 3; uint32 duration_ms = 4; bool over_budget = 5;
    }` ; `TraceDetail { string trace_id = 1; string spans_json = 2; }` ; `BundleFile { string name = 1; uint64 bytes = 2;
    string preview = 3; }` ; ni `DoctorCheck` ni `DoctorReport` (réconciliation du 2026-12-28 :
    ce sont `DoctorLine` et `DoctorReport` de J11i, réponse 147 ; les contrôles de J14g y sont des `DoctorLine` de clés
    `install`, `path_cli`, `vault`, `update`, `policy`, `bin_current`, `disk`) ;
  - `DiagResult { oneof result { CrashEntries crashes = 1; CrashText crash = 2; TraceEntries traces = 3; TraceDetail
    trace = 4; BundleFiles bundle = 5; reserved 6; } }` (enveloppes `repeated`) ;
  - `DiagChanged { string crash_id = 1; string kind = 2; }` ;
  - `daemon.proto` : `Request` 400 `diag_op`, `Response` 187 `diag_result`, `Event` 67 `diag_changed` ; `CAP_DIAG =
    "diag.v1"` ;
  - `client.rs` : `diag_op(&self, op: v1::diag_op::Op) -> Result<v1::DiagResult, ClientError>` (`require(CAP_DIAG)`) ;
  - `server.rs` : `BundleWrite` réservé au genre `Desktop` local (geste humain : le chemin vient d'un sélecteur) ; bras
    400 → `unsupported` jusqu'aux tâches ; `DiagChanged` poussé aux seules connexions `diag.v1`.
- [ ] **Step 0 :** `grep -nE "= 400;|= 187;|= 67;" proto/nyris/v1/daemon.proto` → libres (sinon table de J14a).
- [ ] **Step 1 : tests rouges** : `diag_messages_roundtrip` (`DiagOp` de chaque variante relu à l'identique) ;
  `diag_methods_need_cap` ; `bundle_write_needs_desktop` (connexion CLI → `human_required`) ;
  `hello_ack_announces_diag`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 diag_ bundle_write_needs hello_ack_announces_diag` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : diag.v1 ».

### Task 2 : crochet de panique commun et journaux plafonnés

**Files :** Create `crates/nyris-runtime/src/{crash.rs,log_writer.rs}` ; Modify `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-daemon/src/logging.rs`, `crates/nyris-app/src/main.rs` (l. 58–66), `crates/nyris-pty-host/src/main.rs`
(l. 80–83), `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` des deux, `crates/nyris-runtime/tests/crash.rs`.

**Interfaces :**
- Consumes : `Paths::logs_dir` (`paths.rs`), `tracing_appender::non_blocking`.
- Produces :
  - `pub struct CappedWriter` (`log_writer.rs`) : fichier courant `<préfixe>.AAAA-MM-JJ[.N]`, rotation au changement de
    jour **ou** à 10 Mio, suppression des plus anciens au-delà de 10 fichiers par préfixe ; implémente
    `tracing_subscriber::fmt::MakeWriter` ; `pub fn capped(logs_dir: &Path, prefix: &str) -> io::Result<CappedWriter>`
    remplace `rolling::daily` dans les trois binaires (mêmes préfixes `daemon.log`, `app.log`, `pty-host.log`) ;
  - `crash.rs` : `pub fn install_panic_hook(process: &'static str, crashes_dir: PathBuf, ring: LogRing)` : écrit
    `<NYRIS_HOME>/crashes/<horodatage>-<processus>.json` `{ version, os, arch, process, message, location, backtrace
    (adresses et modules, `std::backtrace` forcé), log_tail (50 dernières lignes de `LogRing`), commands (20 dernières,
    app seulement) }` en écriture atomique, puis appelle le crochet précédent ; `pub struct LogRing` (anneau des N
    dernières lignes, alimenté par une couche `tracing` sans allocation par ligne au-delà de la capacité) ; `pub fn
    record_command(name: &'static str)` (app) ;
  - la CLI n'écrit pas de rapport (processus court) : crochet seulement pour un message propre.
- [ ] **Step 1 : tests rouges** : `log_writer_caps_size_and_count` (écrire 120 Mio en lignes, dossier temporaire →
  au plus 10 fichiers, chacun ≤ 10 Mio + une ligne) ; `log_writer_rotates_on_day` (horloge injectée) ;
  `panic_hook_writes_report` (sous-processus de test qui panique → un fichier JSON dans `crashes/`, `message` et
  `log_tail` présents) ; `panic_hook_chains_previous` ; `log_ring_keeps_last_50`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -- --test-threads=3 log_writer_ panic_hook_ log_ring` →
  FAIL.
- [ ] **Step 3 :** implémenter ; brancher dans les trois binaires. **Step 4 :** → PASS ; portes ; porte Windows.
  **Step 5 :** commit « runtime : crochet de panique et journaux plafonnés ».

### Task 3 : démon — index des plantages, rapports natifs, gels

**Files :** Create `crates/nyris-daemon/src/diag/{mod.rs,crashes.rs,native.rs,hangs.rs}`, `crates/nyris-daemon/src/
db/diag.rs` ; Modify `crates/nyris-daemon/src/{lib.rs,server.rs,main.rs}` ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/diag.rs` (neuf ; fixtures `tests/fixtures/diag/{sample.ips,sample-wer.txt}` écrites à la
main, sans donnée réelle).

**Interfaces :**
- Consumes : `crash_reports` (`0019`), `scrub::{scrub, ScrubContext}` (J14a), projets connus (`db/projects.rs`) pour
  `ScrubContext.project_paths`.
- Produces :
  - `crashes::scan(home) -> Vec<CrashRow>` au démarrage : fichiers de `crashes/` non indexés → lignes `crash_reports`
    (`kind: panic`) ; `DiagChanged` émis pour chacun ;
  - `native::scan(now) -> Vec<CrashRow>` : macOS `~/Library/Logs/DiagnosticReports/` (`.ips` dont le nom commence par
    `nyris-app`, `nyris-daemon`, `nyris-pty-host`, `nyris` ; des 7 derniers jours) ; Windows : dossier WER de
    l'utilisateur (`%LOCALAPPDATA%\CrashDumps` et `Microsoft\Windows\WER\ReportArchive`, rapports dont le module est un
    binaire de Nyris) ; Linux : rien ; `native::extract_ips(text) -> String` (seulement l'exception, le fil fautif et
    ses cadres ; **jamais** `crashReporterKey`, `sleepWakeUUID`, `deviceIdentifierForVendor` ni aucun champ d'UUID de
    machine) ;
  - `hangs::index(report: HangReport)` (rapport de l'app) ; `hangs::Witness` : tâche `tokio` qui se réveille toutes les
    500 ms ; retard > 2 s → note dans le journal ; > 10 s → `crash_reports` `kind: hang` avec la dernière requête en
    cours (nom de méthode du `Request`, jamais ses champs) ;
  - `DiagOp.CrashList`, `CrashGet` (texte = `scrub` du rapport, recalculé à chaque lecture, jamais stocké nettoyé ni
    brut en base : la base n'a que le chemin), `CrashDismiss` (colonne `dismissed`), `HangReport`.
- [ ] **Step 1 : tests rouges** : `crash_scan_indexes_once` (deux démarrages → une ligne) ;
  `crash_report_text_scrubbed` (rapport factice avec `/Users/evan/projets/x` et `ghp_…` → `~` ou `<projet:1>` et
  `<secret>`) ; `ips_drops_machine_identifiers` ; `ips_keeps_exception_and_frames` ; `wer_reads_nyris_modules_only` ;
  `daemon_witness_reports_stall` (horloge suspendue, tâche bloquée 11 s → ligne `hang`) ; `dismiss_hides_from_list` ;
  `no_network_on_crash` (aucun appel à `net` pendant `scan` : `net` factice qui compte les appels).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 crash_
  ips_ wer_ daemon_witness dismiss_hides no_network_on_crash` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : plantages
  et gels indexés ».

### Task 4 : app — garde des gels, marqueur de première image, mode sans échec

**Files :** Create `crates/nyris-app/src/diag/{mod.rs,watchdog.rs,safe_mode.rs}` ; Modify `crates/nyris-app/src/main.rs`,
le chargement des plugins (J8e), la restauration des fenêtres (`windows/`), l'image de fond (J14e : clé
`appearance.background_image` ignorée en sans échec), le thème ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces :
  - `safe_mode::Launch` : `<NYRIS_HOME>/app-launch.json` `{ dead_before_first_frame: u32, last_start_ms }` ; `fn
    begin(home) -> SafeMode` (incrémente avant la première image ; ≥ 2 → `SafeMode::On { reason }`), `fn
    first_frame(home)` (remet à 0) ; `SafeMode::On` : thème Atelier par défaut, plugins non chargés, fenêtres non
    restaurées (une fenêtre neuve), image de fond retirée, bandeau d'avertissement « Nyris a démarré sans échec : les deux
    derniers lancements se sont arrêtés avant d'afficher une fenêtre » avec « Redémarrer normalement » (remet le
    compteur et relance) et « Voir le rapport » ; le nom du GPU et l'API (lus par gpui si exposés, sinon
    `system_profiler` / `wgpu` non : laissé vide) entrent dans le rapport ;
  - `watchdog::Watchdog` : fil dédié, `AtomicU64` « dernier tour de boucle » écrit par une tâche de premier plan de gpui
    toutes les 250 ms ; le fil lit toutes les 500 ms ; > 2 s : écrit `<NYRIS_HOME>/hang-marker.json` `{ started_at_ms,
    last_command, log_tail }` ; retour à la normale : supprime le marqueur ; au lancement suivant, un marqueur présent
    de plus de 10 s → `HangReport` envoyé au démon puis supprimé ; aucune allocation dans la boucle de surveillance (le
    `log_tail` est copié depuis `LogRing` seulement au franchissement des 2 s).
- [ ] **Step 1 : tests rouges** : `safe_mode_after_two_dead_launches` ; `first_frame_clears_marker` ;
  `safe_mode_skips_plugins_and_restore` ; `safe_mode_banner_offers_normal_restart` ; `watchdog_marks_after_2s`
  (horloge injectée) ; `watchdog_clears_on_recovery` ; `previous_hang_sent_once`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 safe_mode_ first_frame watchdog_
  previous_hang` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « app : mode sans échec et garde des
  gels ».

### Task 5 : traces locales et export OTLP par fichier

**Files :** Create `crates/nyris-daemon/src/diag/traces.rs` ; Modify `crates/nyris-daemon/src/{logging.rs,server.rs}` ;
Test : `#[cfg(test)]`, `tests/diag.rs`.

**Interfaces :**
- Produces : une couche `tracing_subscriber::Layer` `TraceLayer` qui écrit les intervalles fermés (requêtes du serveur,
  opérations longues, appels git, appels de `net`) dans `<NYRIS_HOME>/traces/traces-AAAA-MM-JJ.jsonl` (`trace_id`,
  `span_id`, `parent`, `name`, `start_ms`, `duration_ms`, attributs **sans valeur de champ de requête**, seulement le
  nom de méthode, l'usage `net`, l'hôte) ; purge au-delà de 7 jours ou 200 Mio ; budget par méthode (table
  `BUDGETS_MS` : réponses ordinaires 50 ms, git 500 ms, `net` 10 s) → `over_budget` ; `DiagOp.TraceList`, `TraceGet` ;
  `pub fn to_otlp_json(spans: &[Span]) -> serde_json::Value` (forme `resourceSpans` / `scopeSpans` / `spans` d'OTLP/JSON,
  identifiants en hexadécimal, temps en nanosecondes texte) ; aucun envoi réseau.
- [ ] **Step 1 : tests rouges** : `trace_layer_writes_closed_spans` ; `trace_never_contains_request_fields` (requête
  `SettingsPatch` avec une valeur `s3cr3t` → absente du fichier) ; `trace_purge_7_days_200mib` ;
  `over_budget_flagged` ; `otlp_json_shape` (champs exigés par OTLP/JSON présents, golden) ; `trace_export_no_network`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 trace_
  over_budget otlp_json` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « démon : traces locales et OTLP par
  fichier ».

### Task 6 : paquet de diagnostic et `nyris doctor` (démon)

**Files :** Create `crates/nyris-daemon/src/diag/bundle.rs` ; Modify `crates/nyris-daemon/src/load/doctor.rs` (J11i),
`crates/nyris-daemon/{Cargo.toml,src/server.rs}` ; Test : `#[cfg(test)]`, `tests/diag.rs`.

**Interfaces :**
- Consumes : `InstallInfo` (J14b, si fusionné ; sinon `versions` seulement), `SettingsStore` et `Policy` (J14a),
  `VaultState` (J14d, si fusionné : noms seulement), `UpdateState` (J14c, si fusionné), `net` (version de `curl`, R23),
  capacités annoncées.
- Produces :
  - `bundle::preview(hours) -> Vec<BundleFile>` : `versions.json`, `capabilities.json`, `doctor.json`, `settings.json`
    (effectif ; références `vault:` gardées comme noms), `policy.json` (`json_redacted`), `logs/*.log` (24 dernières
    heures des trois processus), `crashes/*.txt` (texte nettoyé), `hangs/*.txt`, `traces/*.jsonl` ; **chaque fichier
    passé par `scrub`** avant l'aperçu ; `preview` limité à 4 Kio par fichier ;
  - `bundle::write(path, excluded)` : relit, renettoie, écrit l'archive `zip` (`deflate`) par fichier temporaire puis
    `rename` ; opération longue (`OperationStarted`, `OperationDone`) ; refuse un chemin dans `NYRIS_HOME` ;
  - `load/doctor.rs` de J11i étendu : `Facts` gagne ses champs et la sonde de production (`trait Probe` de J11i) les
    remplit ; `lines` ajoute les `DoctorLine` de J14g au `DoctorReport` de la requête 307 (rien de neuf au protocole) : contrôles `daemon`, `pty_host`, `install` (paquet, signature), `path_cli` (le
    `nyris` du `PATH` est-il celui de l'installation : résolution par `which` maison, comparaison canonique), `vault`
    (`store_state`), `update` (phase, dernière vérification), `policy` (source, ignorées), `curl` (chemin absolu,
    version ≥ `MIN_VERSION` de J10e, 7.76), `disk` (espace libre de `NYRIS_HOME`), `bin_current` (copie stable à jour, J14c) ; un contrôle dont
    le plan n'est pas fusionné → `state: "warn"`, `detail: "non disponible"`.
- [ ] **Step 1 : tests rouges** : `bundle_every_file_scrubbed` (fixtures avec chemin personnel, e-mail, `ghp_` dans
  journaux, réglages et rapports → aucun dans l'archive) ; `bundle_respects_exclusions` ; `bundle_refuses_inside_home` ;
  `bundle_preview_caps_4kib` ; `doctor_flags_foreign_cli_in_path` ; `doctor_curl_too_old_fails` ;
  `doctor_missing_plan_is_warn`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 bundle_
  doctor_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : paquet de
  diagnostic et doctor ».

### Task 7 : app — bandeau de plantage, aperçu du paquet, « Envoyer un avis »

**Files :** Create `crates/nyris-app/src/diag/{banner.rs,feedback.rs}` ; Modify `crates/nyris-app/src/{sidebar/view.rs,
menus.rs,commands.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces :
  - bandeau d'erreur « Nyris s'est arrêté (démon, 14:02) » à la connexion si `CrashList` a des entrées non vues (et sur
    `DiagChanged`) : « Voir le rapport » (fenêtre de texte modifiable, déjà nettoyé), « Copier » (texte modifié, renettoyé
    par `scrub` côté app), « Ouvrir une issue », « Ignorer » (`CrashDismiss`) ; rôle d'alerte ;
  - dialogue « Créer un paquet de diagnostic… » : aperçu par fichier (`BundlePreview`), cases d'exclusion, sélecteur
    d'emplacement, progression ;
  - « Envoyer un avis… » (bas de la barre de gauche, menu Aide, palette) : texte, case « Joindre l'environnement »
    (version, OS, architecture, langue, nettoyés), images **choisies par l'humain** (sélecteur de fichiers PNG/JPEG, 5 au
    plus, aperçu ; mention « vérifiez le contenu des images : Nyris ne les nettoie pas ») ; « Ouvrir sur GitHub » :
    `fn issue_url(title, body) -> String` (réutilise `nyris_runtime::quote::issue_command` si sa forme convient, sinon
    fonction voisine dans `quote.rs` ; corps tronqué à 6 000 caractères avec « … (tronqué) »), ouverture dans le
    navigateur du système et copie des images au presse-papiers ; aucun appel réseau.
- [ ] **Step 1 : tests rouges** (faux démon) : `crash_banner_on_unseen` ; `crash_banner_ignore_dismisses` ;
  `copy_rescrubs_edited_text` ; `bundle_dialog_lists_files_with_exclusions` ; `feedback_never_uploads` (aucun appel
  sortant : le faux démon et un faux ouvreur d'URL comptent les appels ; seul l'ouvreur est appelé) ;
  `feedback_url_truncates_6000` ; `feedback_no_screen_capture` (aucune API de capture appelée : le module n'en importe
  aucune, contrôle par `syn` sur `feedback.rs`) ; `banner_never_amber`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 crash_banner copy_rescrubs
  bundle_dialog feedback_ banner_never_amber` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « app : plantages, paquet, avis ».

### Task 8 : pages Confidentialité, Autorisations, Diagnostics ; ligne de l'étoile

**Files :** Create `crates/nyris-app/src/diag/pages.rs` ; Modify l'enregistrement des blocs (`register_block` de J14a),
`crates/nyris-app/src/menus.rs` (« À propos » : la ligne de l'étoile, si J14h n'est pas fusionné, posée ici dans la
fenêtre « À propos » de J4 et reprise par J14h) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces :
  - `Page::Privacy` : « Nyris n'envoie aucune télémétrie » ; ce qui sort et quand (vérification des mises à jour vers
    GitHub : adresse IP et version visibles ; appels de `net` à la demande ; agents, `gh`, `glab`, `git` qui sortent
    d'eux-mêmes) ; interrupteurs existants (mode des mises à jour par l'entrée du registre) ; état de `DO_NOT_TRACK` (lu
    dans l'environnement de connexion ; actif → « La vérification automatique des mises à jour est coupée ») ; les 30
    derniers appels de `net` (lus dans le journal du démon par `TraceList` filtré sur l'usage `net`) ;
  - `Page::Permissions` (macOS) : état d'Accessibilité (`AXIsProcessTrusted`), Enregistrement de l'écran
    (`CGPreflightScreenCaptureAccess`), Microphone (`AVCaptureDevice.authorizationStatus`, `objc2-avf-audio` ou appel
    C), Accès complet au disque (essai de lecture d'un fichier protégé connu, sans en lire le contenu), Automatisation,
    Réseau local ; « Ouvrir les réglages du système » (URL `x-apple.systempreferences:` de chaque panneau) ; **test de
    réseau local** (adresse et port saisis, connexion TCP 3 s, résultat) ; attribution TCC des terminaux (texte de
    R26 : le démon et le pty-host portent un `Info.plist` propre) ; au chemin B (`InstallInfo.signing == adhoc`) :
    « macOS redemande ces accès après chaque mise à jour : retirez l'ancienne entrée (−) puis rajoutez Nyris » ; Windows
    et Linux : ce qui s'applique (pare-feu ; groupes `input` et `video`) ;
  - `Page::Diagnostics` : lenteurs récentes (`TraceList` avec `over_budget`), rapports (liste, « Voir », « Ignorer »),
    « Créer un paquet de diagnostic… », « Ouvrir le dossier des journaux », résultat de `DoctorRun` ;
  - ligne « Nyris vous sert ? Une étoile sur GitHub aide le projet » (lien du dépôt) dans « À propos » ; la même ligne en
    bas des « Nouveautés » de la première mise à jour (J14h l'affiche, texte fourni ici dans le catalogue).
- [ ] **Step 1 : tests rouges** : `privacy_says_no_telemetry` ; `privacy_shows_do_not_track` ; `privacy_lists_net_calls` ;
  `permissions_adhoc_explains_reprompt` ; `local_network_test_reports` (faux port qui écoute dans le test) ;
  `diagnostics_page_lists_over_budget` ; `star_line_never_prompts` (aucune fenêtre, notification ni bandeau ne la
  contient hors « À propos » et « Nouveautés »).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 privacy_ permissions_ local_network_
  diagnostics_page star_line` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « Réglages : Confidentialité,
  Autorisations, Diagnostics ».

### Task 9 : CLI `nyris logs`, `trace`, `diagnostics`, `doctor`

**Files :** Create `crates/nyris-cli/src/diag.rs`, guides `crates/nyris-cli/guides/nyris-cli/{logs,trace,
diagnostics}.md` ; Modify la commande `nyris doctor` de J11i (lignes de J14g dans la sortie et le guide) ; Modify `crates/nyris-cli/src/main.rs` ; Test : `crates/nyris-cli/tests/diag.rs`.

**Interfaces :** `nyris logs [--follow] [--process daemon|app|pty-host] [--since 1h]` (lit les fichiers de `logs_dir`
directement, sans démon) ; `nyris trace list [--since 1h] [--json]`, `nyris trace show <id>`, `nyris trace export
--otlp-json <fichier> [--since]` ; `nyris diagnostics bundle <fichier>` (envoie l'AppCommand 41 `settings_open { page:
"diagnostics", action: "bundle:<fichier>" }` : l'aperçu et le geste se font dans l'app ; depuis un agent : 3) ; `nyris
diagnostics symbolize <rapport> [--symbols <dossier>]` (résout les adresses si les symboles de la version sont
présents, sinon le dit) ; `nyris doctor [--json]` (forme de `DoctorReport` ; code 0 si aucun `fail`, 1 sinon).
- [ ] **Step 1 : tests rouges** : `cli_logs_process_filter`, `cli_logs_since`, `cli_trace_export_otlp_file`,
  `cli_diagnostics_bundle_from_agent_exit_3`, `cli_doctor_json_shape`, `cli_doctor_exit_1_on_fail`,
  `cli_symbolize_without_symbols_explains`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test diag --
  --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter, écrire les guides. **Step 4 :** → PASS ; portes. **Step 5 :** commit « CLI : logs,
  trace, diagnostics, doctor ».

### Task 10 : budgets de charge utile (CI)

**Files :** Create `proto/budgets.toml`, `crates/nyris-protocol/tests/budgets.rs` ; Modify `.github/workflows/ci.yml`
(rien de neuf : `cargo test --workspace` le lance).

**Interfaces :** `budgets.toml` : une entrée par message type `{ name, bytes }` (instantané de terminal 80×24, liste de
500 espaces (`ProjectSnapshot`), événement d'état d'agent, `SettingsDoc` de 64 Kio, `UpdateState`, `DiagResult` de 50
rapports, `GitStatus` de 1 000 fichiers…) ; le test construit chaque message par une fonction de fixture déterministe
(`fixtures::budget_message(name)`), mesure `encoded_len()` et échoue si la taille dépasse le budget de plus de 10 %, avec
« <nom> : <taille> octets pour un budget de <b> (+<p> %) » ; un message de `budgets.toml` sans fixture → échec.
- [ ] **Step 1 : tests rouges** : `budgets_within_limits` ; `budgets_every_entry_has_fixture` ;
  `budgets_failure_message_names_message` (budget volontairement bas dans un test interne).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol --test budgets` → FAIL.
- [ ] **Step 3 :** écrire ; relever les tailles actuelles et poser les budgets à la taille mesurée + 10 % arrondie (noté
  dans le commit). **Step 4 :** → PASS. **Step 5 :** commit « CI : budgets de charge utile ».

### Task 11 : bout en bout, notices, `features.md` (seule)

**Files :** `crates/nyris-daemon/tests/diag_e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 :** bout en bout (vrai démon de test, `NYRIS_HOME` temporaire) : panique provoquée du démon → au
  redémarrage, `CrashList` la donne, `CrashGet` nettoyé, `DiagChanged` reçu ; `BundleWrite` → archive dont chaque entrée
  est relue et passée au détecteur de secrets (aucun) ; banc unique du fil de garde (coût CPU sur 60 s, noté) et de
  `scrub` sur 1 Mio.
- [ ] **Step 2 :** notices (fichiers d'Orca repris). `docs/features.md` : l. 808 `[x]` « sans objet : aucune télémétrie
  (J14 §11.3) » ; l. 809 `[x]` « paquet local, envoi remplacé » ; l. 810 `[x]` « repli GPU remplacé par le mode sans
  échec » ; l. 811, 813, 814, 827, 828 `[x]` ; l. 812 `[x]` « une ligne, aucune invite ».
- [ ] **Step 3 :** portes complètes ; porte Windows. **Step 4 :** commit « J14g : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Textes des pages et des bandeaux au catalogue de traduction | J14i |
| Fenêtre « À propos » complète (versions, canal, signature) | J14h (la ligne de l'étoile vient d'ici) |
| « Nouveautés » qui affichent la ligne de l'étoile | J14h |
| Publication des symboles de débogage à côté des paquets | J14b (étape à ajouter à `release.yml` par amendement) |
| Contrôles de `doctor` des plans suivants (service utilisateur, WSL) | J14h, J14j (ajout d'une `DoctorLine` au docteur de J11i) |

## Self-review

- **Couverture** : §5.13 télémétrie → 8 ; journaux → 2, 9 ; plantages → 2, 3, 7 ; sans échec → 4 ; gels → 3, 4 ;
  paquet → 6, 7, 9 ; avis → 7 ; étoile → 8 ; autorisations → 8 ; traces → 5, 8, 9 ; budgets → 10 ; protocole → 1 ;
  R31 → 2, 7, 9 ; R38 (`doctor`) → 6, 9 ; §11.1 l. 808–814, 827, 828 → 11.
- **Types** : `DiagOp` / `DiagResult` (T1) seuls messages du domaine ; `LogRing` (T2) alimente les rapports (T2), les gels
  (T4) ; `DoctorReport` (T6) montré par T8 et T9 ; `CrashRow` (T3) lu par T6.
- **Écart tranché** : la spec ne nomme pas de variante pour l'envoi du gel précédent de l'app au démon ; ajoutée
  `DiagOp.HangReport` (variante 9) dans le message propre du domaine, aucun numéro du bloc pris.
- **Proportion** : signatures, valeurs, assertions ; aucun corps de fonction.
