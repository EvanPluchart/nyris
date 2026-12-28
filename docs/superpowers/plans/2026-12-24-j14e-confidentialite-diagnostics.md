# J14e — Confidentialité, journaux, plantages, gels, avis : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**. J14e (9 tâches) part
de `j3-projets` **après la fusion de J14b**, en parallèle de J14c. Le second fusionné des deux garde les lignes des deux
(liste de la table de J14a). Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** rien ne quitte la machine sans passer par `scrub`, et rien ne part tout seul.
- Les journaux tournent par taille. `nyris logs` les lit.
- Un plantage (panique Rust ou rapport natif du système) devient un rapport local nettoyé, proposé au lancement suivant
  par un bandeau.
- Deux lancements morts avant la première image → mode sans échec.
- Un fil de garde note les gels de l'app et du démon.
- « Créer un paquet de diagnostic… » écrit une archive nettoyée, après un aperçu.
- « Envoyer un avis… » ouvre une issue GitHub préremplie dans le navigateur.
- Pages Confidentialité, Autorisations et Diagnostics ; traces locales et export OTLP en fichier ; budgets de charge
  utile vérifiés en CI.

**Architecture :**
- **Runtime** (`crates/nyris-runtime/src/`, pur ou presque, partagé par l'app, le démon, le pty-host et la CLI) :
  - `secret_shapes.rs` : formes de jetons de la couche 2 de J13a, **déplacées ici** (une seule liste) ;
  - `scrub.rs` : `scrub(text, &ScrubCtx)` ;
  - `crash.rs` : crochet de panique, format des rapports, marqueurs ;
  - `log_ring.rs` : couche `tracing` qui garde les dernières lignes en mémoire ;
  - `log_files.rs` : écrivain par taille (10 fichiers de 10 Mio) ;
  - `issue.rs` : URL de nouvelle issue (6 000 signes au plus).
- **Démon** (`crates/nyris-daemon/src/diagnostics/`) : `mod.rs` (requêtes), `index.rs` (table `crash_reports`,
  lecture du dossier `crashes/`), `native.rs` (rapports `.ips` et WER), `bundle.rs` (paquet), `traces.rs` (couche
  JSONL), `otlp.rs` (pur), `watchdog.rs`, `net_test.rs`.
- **App** : `crates/nyris-app/src/diagnostics/{banner.rs,safe_mode.rs,watchdog.rs,feedback.rs}` et les pages
  `settings_window/{privacy.rs,permissions.rs,diagnostics.rs}`.
- **CLI** : `crates/nyris-cli/src/diagnostics.rs` (`logs`, `trace`, `diagnostics bundle`).
- **Contrat** : `proto/nyris/v1/diagnostics.proto`, créé ici (section `// J14e`), importé par `daemon.proto`.

**Tech Stack :** Rust 1.100.1, `tracing` 0.1.45, `tracing-subscriber` 0.3.24, `tracing-appender` 0.2.6, `regex`,
`zip` (ajouté par J14c), `flate2`, `serde_json`, `std::backtrace`, gpui 0.3. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.13, §5.29 (`nyris logs`, `nyris trace`, `nyris diagnostics bundle`), §5.30 (`crash_reports`), §5.31
  (`diagnostics.proto`), §5.32 (5 ms au lancement, garde sans allocation) ;
- §6 : `scrub`, `diagnostic_bundle_scrubbed`, `payload_budgets`, mode sans échec, bandeau, « Envoyer un avis » ;
- §7 J14e ; §8.1 l. 808–814 (sauf 812), 827, 828 ; §9.

Contrôle du constructeur : `.superpowers/sdd/j14-spec-builder-check.md`.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
`src/main/observability/`, `src/main/crash-reporting/`, `src/main/hang-watchdog/` (idées et seuils, crédités),
`src/renderer/src/components/sidebar/` (formulaire d'avis), `src/renderer/src/components/settings/` (page des
autorisations). t3 : `docs/user/diagnostics.md`, `docs/internals/16_performance-regressions.md` (idées seulement).
Aucun code GPL n'est lu.

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- **`zip` en écriture.** La spec nomme `zip` « lecture seule » pour les `.vsix` de J14c. Le paquet de diagnostic est un
  `.zip` : J14e active l'écriture du même crate (aucun crate neuf ; `deflate` par `flate2`, déjà au lock). Point
  ouvert, signalé au rapport.
- **Aperçu du paquet en CLI.** J14e n'a pas de case `AppCommand` dans la table. `nyris diagnostics bundle <fichier>`
  montre donc l'aperçu dans le terminal (liste des fichiers, tailles) et demande `Écrire ? [o/N]` ; `--yes` le passe.
  L'aperçu dans l'app reste celui du menu.
- **`nyris logs`** lit les fichiers localement (`Paths::logs_dir`), sans requête : les journaux sont ceux de la machine
  de la CLI.
- **Champs 440…449** : aucun n'est pris (réserve).

## Numéros (bloc de J14e dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 656 `crash_list` (READ), 657 `crash_get` (LOCAL_ONLY), 658 `crash_dismiss` (LOCAL_ONLY), 659 `trace_list` (READ), 660 `trace_get` (LOCAL_ONLY), 661 `diagnostic_bundle` (LOCAL_ONLY), 662 `local_network_test` (LOCAL_ONLY), 663 `scrub_text` (LOCAL_ONLY) | 664…665 |
| `Response` | 311 `crash_list`, 312 `scrubbed_text` (`CrashGet`, `ScrubText`), 313 `trace_list`, 314 `trace_detail`, 315 `bundle_preview`, 316 `network_test` | — |
| `Event` | 127 `crash_recorded`, 128 `slow_request` | — |
| `AppCommand` | aucun | — |
| Champs ajoutés (J0–J13) | aucun | 440…449 |
| Migration | `0021_crash_reports.sql` | — |

Capacité : `diagnostics.v1` (`CAP_DIAGNOSTICS`). Codes (sortie 1) : `crash_not_found`, `trace_not_found`,
`bundle_unwritable`, `network_test_failed`. Ils s'ajoutent à la liste de J14a (amendement porté par ce commit de plan).

## Amendements aux plans amont (portés par J14e)

- **J13a T6 (`outbound/filter.rs`)** : la liste des formes de la couche 2 (préfixes, AKIA, AIza, Telegram, PEM, JWT,
  ligne `NOM=valeur`) déménage dans `nyris-runtime/src/secret_shapes.rs` à J14e T2. `Filter` l'importe ; ses tests
  restent verts sans changement de comportement. Les préfixes ajoutés par la spec §5.13 (`ghr_`, `sk_live_`, `hf_`,
  `npm_`) profitent aussi au filtre sortant de J13.
- **J14b** (santé) : la tâche 4 de J14e fixe la priorité entre le mode sans échec et le compteur `app_launches` de
  J14b (voir Global Constraints).

## Global Constraints

Toutes celles de J14a, et en plus :
- **Rien ne part seul.** Aucun module de `diagnostics/` n'appelle `net::fetch`, `curl` ni une socket sortante. Seuls
  font exception l'essai de réseau local (T7), qui se connecte à l'adresse saisie par l'humain, et l'ouverture d'une URL
  dans le navigateur du système (avis). Test `diagnostics_no_network` (T9) : `grep` des appels interdits dans
  `diagnostics/`.
- **`scrub` sur tout ce qui sort** : texte d'un rapport montré pour copie ou issue, paquet de diagnostic, corps d'avis,
  « Copier les informations ». Les fichiers locaux (`crashes/`, `logs/`, `traces/`) restent bruts : ils ne quittent pas
  la machine.
- **Les valeurs du coffre** ne sont jamais lues pour nettoyer. `ScrubCtx.known_values` reçoit seulement les valeurs
  déjà en mémoire du démon (cache de J14i, filtre de J13a). Lire toutes les entrées du coffre ferait une invite du
  trousseau par entrée. J14i peut fusionner avant ou après J14e : sans J14i, la liste vient du seul `Filter` de J13a.
- **Fichiers du système lus en test** : jamais `~/Library/Logs/DiagnosticReports` ni le dossier WER réel. Chaque
  lecteur prend sa racine en paramètre ; les tests utilisent des exemples dans un `HOME` temporaire. Aucun
  implémenteur ne lit `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un trousseau ou un
  identifiant.
- **Rapports natifs** : un fichier `.ips` ou `.wer` lu par le démon est un fichier ordinaire (`symlink_metadata`), à
  l'utilisateur (Unix), de 4 Mio au plus. Seuls l'exception et les cadres du fil planté sont gardés ;
  `crashReporterKey`, UUID de machine, numéro de série et nom de l'ordinateur ne sont jamais copiés.
- **Priorité santé / sans échec** : `pending.json` présent et dans la fenêtre de santé de J14b → J14b décide (retour
  arrière) et le mode sans échec n'est pas pris. Un retour arrière remet le marqueur de lancement à zéro.
- **Garde des gels** : réveil toutes les 500 ms ; en régime normal, aucune allocation (atomiques et tableaux fixes).
- **Budget au lancement** (spec §5.32) : lecture du marqueur et de la liste des rapports ≤ 5 ms ; le démon indexe
  `crashes/` et les rapports natifs **après** sa poignée de main, jamais avant.
- **Textes d'interface** en français, accent unique `#e0a458`, direction « Atelier ».

## Review Focus

1. **Un secret qui sort de la machine.** Rapport de plantage qui contient `ghp_…`, `/Users/evan/projets/x`,
   `https://h/p?token=…`, `user:pass@`, un e-mail, `100.101.1.2`, `\\wsl.localhost\Ubuntu\home\x`, une valeur connue
   du coffre : tout est remplacé ; l'aperçu du paquet est octet pour octet ce qui est écrit. → T2 (`scrub_cases`), T6
   (`diagnostic_bundle_scrubbed`, `bundle_preview_matches_archive`), T7 (`feedback_url_scrubbed`).
2. **Un rapport du système piégé.** `.ips` avec `crashReporterKey`, `sleepWakeUUID`, numéro de série ; fichier de
   50 Mio ; lien symbolique vers `~/.ssh/id_ed25519` : champs retirés, taille et lien refusés sans lecture. → T3
   (`ips_fields_kept`, `native_report_bounds`).
3. **Le mode sans échec contre la santé de J14b.** Deux marqueurs avec `pending.json` dans la fenêtre : retour arrière,
   pas de mode sans échec ; deux marqueurs sans `pending.json` : mode sans échec ; « Redémarrer normalement » remet à
   zéro. → T4 (`safe_mode_after_two_markers`, `pending_update_wins_over_safe_mode`).
4. **La garde ne coûte rien et ne ment pas.** Aucune allocation en régime normal ; un gel de 3 s guéri ne laisse rien ;
   un gel de 12 s tué laisse un rapport avec la durée et l'action. → T5 (`watchdog_no_alloc`, `hang_marker_lifecycle`).
5. **Rien ne grossit sans fin, rien ne part.** Journaux bornés à 10×10 Mio par processus, traces à 7 jours et 200 Mio,
   paquet sans requête réseau. → T6 (`log_rotation_bounds`), T8 (`traces_pruned`), T9 (`diagnostics_no_network`).

---

### Task 1 : contrat `diagnostics.proto`, capacité `diagnostics.v1`, migration `0021_crash_reports.sql`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14e T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14e' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Create `proto/nyris/v1/diagnostics.proto`, `crates/nyris-daemon/migrations/0021_crash_reports.sql` (dossier
relevé au Step 0) ; Modify `proto/nyris/v1/{daemon.proto}`, `crates/nyris-protocol/build.rs` (si la liste des fichiers
y est écrite), `crates/nyris-daemon/src/{server.rs,db.rs}`, `crates/nyris-cli/src/output.rs` ; Test : tests de
`nyris-protocol`, `#[cfg(test)]` de `db.rs`.

**Interfaces :**
- Consumes : la table de J14a ; `(nyris.scope)` (J11a1) ; `MIGRATIONS` (`db.rs`) ; `OperationStarted` (J5a).
- Produces :
  - `diagnostics.proto` (`package nyris.v1` ; en-tête : capacité `diagnostics.v1`, crédit Orca et t3, règle « créateur
    1–19, autres plans `20 + 10 × rang` »), section `// J14e` :
    - `enum CrashKind { CRASH_KIND_UNSPECIFIED = 0; PANIC = 1; NATIVE = 2; HANG = 3; }` ;
    - `CrashEntry { string id = 1; string process = 2; CrashKind kind = 3; int64 created_at_ms = 4; string version =
      5; bool seen = 6; bool dismissed = 7; string summary = 8; uint64 hang_ms = 9; string hang_action = 10; }`
      (`summary` : une ligne nettoyée) ;
    - `CrashList { bool unseen_only = 1; }` → `CrashListResult { repeated CrashEntry entries = 1; }` ;
    - `CrashGet { string id = 1; }`, `ScrubText { string text = 1; }` → `ScrubbedText { string text = 1; uint32
      replaced = 2; }` ;
    - `CrashDismiss { repeated string ids = 1; bool seen_only = 2; }` (`seen_only` : marque vu sans ignorer) ;
    - `TraceSpan { string trace_id = 1; string span_id = 2; string parent_id = 3; string name = 4; int64
      start_unix_ns = 5; int64 end_unix_ns = 6; map<string, string> attrs = 7; }` ;
    - `TraceSummary { string trace_id = 1; string root = 2; int64 start_unix_ns = 3; uint64 duration_us = 4; uint64
      budget_us = 5; }` ;
    - `TraceList { uint32 limit = 1; bool over_budget_only = 2; }` → `TraceListResult { repeated TraceSummary traces =
      1; repeated TraceSummary slow = 2; }` ;
    - `TraceGet { string trace_id = 1; }` → `TraceDetail { repeated TraceSpan spans = 1; }` ;
    - `DiagnosticBundle { bool preview = 1; string path = 2; }` : `preview` → `BundlePreview { repeated BundleFile files
      = 1; uint64 total_bytes = 2; }`, `BundleFile { string name = 1; uint64 bytes = 2; string sample = 3; }`
      (`sample` : 2 Kio nettoyés) ; sinon `OperationStarted` (kind `diagnostic-bundle`) ;
    - `LocalNetworkTest { string host = 1; uint32 port = 2; }` → `NetworkTestResult { bool ok = 1; string outcome = 2;
      uint32 elapsed_ms = 3; string hint = 4; }` (`outcome` : `connected`, `refused`, `timeout`, `no_route`,
      `denied`) ;
    - `CrashRecorded { CrashEntry entry = 1; }`, `SlowRequest { TraceSummary trace = 1; }`.
  - `daemon.proto` : `import "nyris/v1/diagnostics.proto";` ; variantes 656…663, 311…316, 127, 128 avec leurs portées
    (tableau des numéros).
  - `0021_crash_reports.sql` : `CREATE TABLE crash_reports (id TEXT PRIMARY KEY, process TEXT NOT NULL, kind TEXT NOT
    NULL CHECK (kind IN ('panic','native','hang')), created_at_ms INTEGER NOT NULL, version TEXT NOT NULL, seen INTEGER
    NOT NULL DEFAULT 0, dismissed INTEGER NOT NULL DEFAULT 0, summary TEXT NOT NULL, hang_ms INTEGER, hang_action
    TEXT);` (le texte reste dans `crashes/`, §5.30).
  - `server.rs` : `CAP_DIAGNOSTICS = "diagnostics.v1"` ; 656…663 rendent `capability_missing` jusqu'à leur tâche.
  - `output.rs` : `crash_not_found`, `trace_not_found`, `bundle_unwritable`, `network_test_failed` → 1.
- [ ] **Step 0 :** numéros 656…665, 311…316, 127…128 libres ; `0021` libre et `0019_update.sql` de J14b présent
  (`ls` du dossier des migrations) ; J14b fusionné ; relever le nom de la réponse vide habituelle (`grep -n "Ack\|Empty"
  proto/nyris/v1/daemon.proto`) pour `CrashDismiss`.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` (656, 659 → READ ; 657, 658, 660…663 →
  LOCAL_ONLY) ; `every_request_has_explicit_scope` ; `migration_0021_applies` (base de J14b → `crash_reports` créée,
  `schema_migrations` à jour, CHECK de `kind` refuse `oops`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  scope migration_0021` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon
  (`nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`, la
  commande de J14a, reprise par toutes les tâches qui touchent le démon).
- [ ] **Step 5 :** commit « diagnostics : contrat diagnostics.proto, capacité, migration crash_reports ».

### Task 2 : `scrub` (liste étendue du §5.13) et ses tests

**Files :** Create `crates/nyris-runtime/src/{secret_shapes.rs,scrub.rs}` ; Modify `crates/nyris-runtime/{Cargo.toml,
src/lib.rs}`, `crates/nyris-daemon/src/outbound/filter.rs` (J13a), `crates/nyris-daemon/src/diagnostics/mod.rs`
(`ScrubText`, contexte) ; Test : `#[cfg(test)]` de `scrub.rs` et `secret_shapes.rs`, tests de `filter.rs` inchangés.

**Interfaces :**
- Consumes : formes de la couche 2 de `filter.rs` (J13a T6) ; `Db` (projets, espaces, branches, hôtes SSH, remotes) ;
  `Filter` (valeurs tenues en mémoire, J13a) ; cache du coffre (J14i, s'il est fusionné).
- Produces :
  - `secret_shapes.rs` : `pub fn shapes() -> &'static [Shape]` (`Shape { kind: &'static str, re: Regex }`, compilées
    une fois, `OnceLock`) ; liste de J13a **plus** `ghr_`, `sk_live_`, `hf_`, `npm_`, `xapp-` (déjà là), jeton
    Telegram `\d+:[A-Za-z0-9_-]{35}` ; `pub fn high_entropy(token: &str) -> bool` (32 signes et plus, entropie de
    Shannon ≥ 4,0 bits par signe, **SHA git de 40 hexadécimaux exemptés**, et toute chaîne de seuls hexadécimaux de 40
    ou 64 signes exemptée aussi) ;
  - `filter.rs` : `use nyris_runtime::secret_shapes` ; plus aucune liste locale ;
  - `scrub.rs` :
    - `pub struct ScrubCtx { pub home: PathBuf, pub user: String, pub full_name: Option<String>, pub host: String,
      pub projects: Vec<PathBuf>, pub repos: Vec<String>, pub branches: Vec<String>, pub spaces: Vec<String>, pub
      ssh_aliases: Vec<String>, pub known_values: Vec<Zeroizing<String>> }` ; `impl Drop` efface `known_values` ;
    - `pub fn scrub(text: &str, ctx: &ScrubCtx) -> (String, u32 /* remplacements */)`. Ordre fixe :
      1. valeurs connues (exactes) → `<secret>` ;
      2. formes de `secret_shapes` et jetons à forte entropie → `<secret>` ;
      3. URL : `user:pass@` retirés ; requête et fragment retirés (`https://h/p?…#…` → `https://h/p`) ; URL à capacité
         (sujets ntfy, routes `/h/`, gists secrets `gist.github.com/<u>/<id>`) → `<lien>` ;
      4. chemins des projets connus → `<projet:N>` (N stable dans l'appel, par ordre de première rencontre) ;
      5. dossier personnel → `~` (y compris `C:\Users\x`, ses formes échappées `C:\\Users\\x` et les noms courts
         `X~1`, `\\wsl.localhost\<distro>\home\x`, `/mnt/c/Users/x`) ; `/Volumes/<nom>` → `/Volumes/<volume>` ;
      6. autres chemins absolus hors du système et du paquet (préfixes gardés : `/usr`, `/System`, `/Library`, `/bin`,
         `/lib`, `/opt/homebrew`, `C:\Windows`, `C:\Program Files`, le dossier d'installation de Nyris) → `<chemin>` ;
      7. e-mails → `<email>` ; IPv4, IPv6 (toutes, y compris 100.64/10 et privées) → `<ip>` ; `*.ts.net` et alias SSH
         connus → `<hôte>` ;
      8. noms de dépôts dans les URL distantes → `<dépôt>` ; branches et espaces connus (mots entiers) → `<branche>`,
         `<espace>` ;
      9. nom d'utilisateur, nom complet → `<utilisateur>` ; nom de la machine → `<machine>` ;
    - variables d'environnement : `pub fn env_names_only(env: &[(String, String)]) -> Vec<String>` (jamais de valeur).
  - `diagnostics/mod.rs` : `pub(crate) fn scrub_ctx(state) -> ScrubCtx` (dossier, `whoami` par `libc::getpwuid`
    (`pw_name`, `pw_gecos`) ou `GetUserNameExW(NameDisplay)`, `gethostname`, projets et noms de la base, valeurs du
    `Filter` et du cache du coffre) ; `ScrubText` servi.
- [ ] **Step 0 :** `regex` est au `[workspace.dependencies]` (sinon l'ajouter, version du lock) ; `filter.rs` de J13a
  existe et sa liste de formes est celle de son plan ; `zeroize` et `libc` déjà dépendances de `nyris-runtime` ou du
  lock.
- [ ] **Step 1 : tests rouges** : `scrub_cases` (un cas par puce du §5.13 : dossier personnel macOS, Linux, Windows et
  ses formes échappées et courtes, UNC WSL, `/mnt/c`, `/Volumes`, utilisateur, nom complet, machine, chemin de projet
  → `<projet:1>` deux fois le même N, autre chemin absolu, chemin système gardé, requête d'URL, `user:pass@`, chaque
  préfixe de jeton, PEM, JWT, chaîne à forte entropie, SHA git de 40 signes **gardé**, e-mail, IPv4 privée, CGNAT,
  IPv6, `*.ts.net`, alias SSH, dépôt d'une URL distante, branche, espace, sujet ntfy, gist secret, valeur connue du
  coffre ; texte sans rien à retirer → identique et `replaced == 0`) ; `env_names_only_no_values` ;
  `filter_shapes_unchanged` (les tests de `filter.rs` de J13a passent tels quels).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 scrub
  env_names filter` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « diagnostics : scrub et formes de secrets partagées avec le filtre de J13 ».

### Task 3 : crochet de panique, rapports du système, bandeau

**Files :** Create `crates/nyris-runtime/src/{crash.rs,log_ring.rs,issue.rs}`,
`crates/nyris-daemon/src/diagnostics/{index.rs,native.rs}`, `crates/nyris-app/src/diagnostics/{mod.rs,banner.rs}`,
`crates/nyris-daemon/tests/fixtures/crash/{daemon.ips,app.wer}` ; Modify les `main.rs` de `nyris-app`, `nyris-daemon`,
`nyris-pty-host`, `nyris-cli`, `crates/nyris-daemon/src/logging.rs`, `crates/nyris-app/src/{main.rs,commands.rs}` ;
Test : `#[cfg(test)]` de chaque fichier créé, `TestAppContext` du bandeau.

**Interfaces :**
- Consumes : `Paths` (`<NYRIS_HOME>`) ; `scrub` (T2) ; `CrashList`, `CrashGet`, `CrashDismiss` (T1) ; registre des
  commandes (J1) ; `AppRelay` (J8a) pour rien ici.
- Produces :
  - `log_ring.rs` : `pub struct LogRing` (capacité fixe, 1 000 lignes formatées de 512 octets au plus, tableau
    préalloué) ; `impl<S: Subscriber> Layer<S> for LogRing` ; `pub fn last(&self, n: usize) -> Vec<String>` ;
  - `crash.rs` :
    - `pub fn install(process: &'static str, crashes_dir: PathBuf, ring: &'static LogRing, actions: Option<&'static
      ActionRing>)` : `std::panic::set_hook` qui écrit `crashes/<AAAAMMJJ-HHMMSS>-<processus>.json` (version, OS,
      architecture, message, emplacement, `Backtrace::force_capture()`, 50 dernières lignes, dernières actions de
      l'app), puis appelle le crochet précédent ; écriture directe (`File::create`, 0600), sans `tracing` ;
    - `pub struct ActionRing` (32 noms `&'static str`, atomiques) ; `pub fn record(&self, name: &'static str)` ;
    - `pub struct CrashFile { … }` (`serde`) et `pub fn read(path) -> io::Result<CrashFile>` (4 Mio au plus) ;
  - `issue.rs` : `pub fn issue_url(repo: &str, title: &str, body: &str) -> String` (encodage des paramètres ;
    `title` + `body` coupés pour que l'URL entière fasse 6 000 signes au plus, coupe marquée « [coupé] ») ;
  - `native.rs` :
    - `pub(crate) fn scan_macos(dir: &Path, since_ms: i64) -> Vec<NativeReport>` : fichiers `.ips` dont le nom commence
      par un binaire de Nyris (`Nyris`, `nyris-daemon`, `nyris-pty-host`, `nyris`) ; garde des fichiers lus (Global
      Constraints) ; garde `exception`, `termination`, et les cadres du fil `triggered` (image, symbole, décalage) ;
    - `pub(crate) fn scan_windows(dir: &Path, since_ms: i64) -> Vec<NativeReport>` : `Report.wer` (UTF-16) des dossiers
      `AppCrash_nyris*` ; garde `Sig[*]` (module, version, code, décalage) ;
    - Linux : rien (`RLIMIT_CORE` 0 de J10) ;
    - chaque rapport gardé est réécrit en `crashes/<horodatage>-<processus>-native.json` ;
  - `index.rs` : `pub(crate) fn refresh(state)` (lancé **après** la poignée de main : lit `crashes/`, insère les
    nouveaux dans `crash_reports`, émet `CrashRecorded`) ; `CrashList`, `CrashGet` (texte passé par `scrub`),
    `CrashDismiss` servis ; 50 rapports gardés au plus, les plus anciens supprimés ;
  - `banner.rs` : au lancement, `CrashList { unseen_only: true }` ; bandeau « Nyris s'est arrêté (démon, 14:02) » (le
    plus récent ; « et 2 autres » s'il y en a) → « Voir le rapport » (feuille avec le texte nettoyé, modifiable),
    « Copier », « Ouvrir une issue » (`issue_url` dans le navigateur du système), « Ignorer » (`CrashDismiss`) ;
    commande cachée `debug.panic` (« Provoquer une panique (test) », visible si `NYRIS_DEBUG_COMMANDS=1`).
- [ ] **Step 0 :** relever les chemins réels des rapports au moment du plan d'exécution (macOS :
  `~/Library/Logs/DiagnosticReports/`, nom `<binaire>-<date>.ips` ; Windows : `%LOCALAPPDATA%\Microsoft\Windows\WER\
  ReportArchive\`) **dans la documentation d'Apple et de Microsoft**, jamais en lisant ceux de la machine ; former les
  exemples de test à partir de cette documentation ; vérifier que les binaires de publication gardent assez de symboles
  pour `Backtrace` (`[profile.release] debug`, `strip` dans `Cargo.toml`) et le dire au rapport ; repo de l'issue :
  constante de J14a (`grep -rn "github.com/.*nyris" crates/nyris-runtime/src`).
- [ ] **Step 1 : tests rouges** : `panic_hook_writes_report` (panique dans un fil de test → fichier présent, champs
  remplis, 50 lignes au plus) ; `log_ring_bounded` ; `ips_fields_kept` (exemple avec `crashReporterKey`,
  `sleepWakeUUID`, numéro de série → aucun dans la sortie) ; `native_report_bounds` (5 Mio refusé, lien symbolique
  refusé sans lecture) ; `wer_fields_kept` ; `crash_index_refresh` (deux fichiers → deux lignes, relancé → pas de
  doublon) ; `crash_get_scrubbed` ; `issue_url_bounded` (corps de 20 000 signes → URL ≤ 6 000, « [coupé] ») ;
  `crash_banner_flow` (app : bandeau, « Ignorer » → `CrashDismiss` envoyé).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-app --
  --test-threads=3 panic_hook log_ring ips_ native_report wer_ crash_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « diagnostics : crochet de panique, rapports natifs, bandeau de plantage ».

### Task 4 : mode sans échec

> **Amendement (pré-vol J14, C15)** : le chemin du marqueur vit dans `nyris-runtime` (`Paths::launch_marker()`) ;
> `safe_mode::reset` l'utilise, et cette tâche ajoute à l'étape 8 de `crates/nyris-daemon/src/update/rollback.rs`
> (J14b T6) `remove_file(paths.launch_marker())` (`NotFound` ignoré). Le démon précédent ne peut pas appeler
> `nyris-app`.

**Files :** Create `crates/nyris-app/src/diagnostics/safe_mode.rs` ; Modify `crates/nyris-app/src/main.rs`, les
chargeurs relevés au Step 0 (thème de J14c, plugins de J8e et J12g, restauration des fenêtres de J4, image de fond de
J14c) ; Test : `#[cfg(test)]` de `safe_mode.rs`, `TestAppContext`.

**Interfaces :**
- Consumes : `Paths` ; `pending.json` et la fenêtre de santé de J14b (`health::read_pending`, nom relevé au Step 0) ;
  `crash.rs` (T3) ; GPU : ce que gpui 0.3 expose (`Window::gpu_specs` ou équivalent, relevé au Step 0).
- Produces :
  - `safe_mode.rs` :
    - `pub fn on_start(paths: &Paths) -> StartMode` (pur sur les fichiers, ≤ 5 ms) : lit `state/launch-marker`
      (`{ "count": n }`) ; `pending.json` dans la fenêtre de santé → `StartMode::Normal` (J14b décide) ; `n ≥ 2` →
      `StartMode::Safe { reason }` ; puis écrit `n + 1` avant la première fenêtre ;
    - `pub fn first_frame_painted(paths)` : supprime le marqueur (appelé par `window.on_next_frame` après la première
      peinture de la première fenêtre) ;
    - `pub fn reset(paths)` : appelé par « Redémarrer normalement » et par le retour arrière de J14b (amendement :
      `rollback` appelle `safe_mode::reset`) ;
    - `pub struct SafeMode(pub bool)` (global gpui) lu par : le thème (défaut), les plugins (aucun chargé), la
      restauration (aucune fenêtre restaurée), l'image de fond (retirée) ;
  - bandeau « Mode sans échec : Nyris n'a pas pu s'afficher deux fois de suite. Thème par défaut, plugins désactivés,
    fenêtres non restaurées. » → « Redémarrer normalement », « Voir le rapport » ; le rapport (T3) gagne la carte
    graphique et l'API de rendu.
- [ ] **Step 0 :** nom de la fonction de J14b qui lit `pending.json` et des champs de la fenêtre de santé ; point
  d'entrée de chaque chargeur à couper ; API de gpui 0.3 pour la carte graphique (`grep -rn "gpu_specs\|GpuSpecs"
  ~/.cargo/registry/src/*/gpui-0.3.0/src`).
- [ ] **Step 1 : tests rouges** : `safe_mode_after_two_markers` ; `pending_update_wins_over_safe_mode` ;
  `marker_cleared_on_first_frame` ; `reset_clears_marker` ; `safe_mode_skips_loaders` (app : thème par défaut, aucun
  plugin, aucune fenêtre restaurée) ; `start_mode_under_5ms` (100 lectures, médiane < 5 ms).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 safe_mode pending_update marker_
  reset_clears start_mode` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : mode sans échec après deux lancements morts avant la première image ».

### Task 5 : gels de l'app et du démon (marqueur, durée, action en cours)

**Files :** Create `crates/nyris-app/src/diagnostics/watchdog.rs`, `crates/nyris-daemon/src/diagnostics/watchdog.rs` ;
Modify `crates/nyris-app/src/{main.rs,commands.rs}`, `crates/nyris-app/src/daemon_state.rs` (nom de la requête en
cours), `crates/nyris-daemon/src/{main.rs,server.rs}` ; Test : `#[cfg(test)]` des deux fichiers.

**Interfaces :**
- Consumes : `LogRing`, `CrashFile` (T3) ; boucle de gpui (minuteur du premier plan) ; `tokio::task::spawn_blocking`.
- Produces :
  - app `watchdog.rs` :
    - `static BEAT: AtomicU64` (ms monotones), mis à jour toutes les 250 ms par une tâche du premier plan
      (`cx.spawn` + minuteur) ;
    - `static CURRENT: Mutex<&'static str>` : nom de la commande (registre de J1) ou de la requête en cours, posé par
      `commands.rs` et `daemon_state.rs` ;
    - fil `nyris-watchdog` : réveil toutes les 500 ms ; `now - BEAT > 2 s` → début du gel noté, marqueur
      `crashes/<horodatage>-app-hang.json` écrit (début, action, 1 000 dernières lignes de `LogRing`) puis réécrit
      chaque seconde avec la durée ; gel fini → marqueur supprimé, une ligne `warn!` « gel de 3,2 s pendant : … » ;
    - au lancement suivant (T3, `refresh`) : un marqueur de gel de 10 s ou plus devient un rapport `HANG` (« gel
      précédent, 34 s, pendant : ouvrir le graphe git ») ; moins de 10 s → supprimé ;
  - démon `watchdog.rs` : même garde pour la boucle `tokio` (tâche battante) ; `pub(crate) fn blocking<T>(name:
    &'static str, f: impl FnOnce() -> T) -> JoinHandle<T>` enveloppe `spawn_blocking` et inscrit l'appel dans 64 cases
    fixes (nom, début) ; un appel bloquant au-delà de 2 s est signalé de même ; les sites `spawn_blocking` du démon
    passent par lui (relevés au Step 0) ;
  - aucun échantillonnage de pile (décision de la spec).
- [ ] **Step 0 :** `grep -rn "spawn_blocking" crates/nyris-daemon/src` (liste des sites) ; vérifier qu'un allocateur de
  comptage est permis dans un test (`#[global_allocator]` dans un binaire de test séparé `tests/watchdog_alloc.rs`).
- [ ] **Step 1 : tests rouges** : `watchdog_no_alloc` (allocateur de comptage, 20 réveils sans gel → 0 allocation dans
  le fil de garde) ; `hang_marker_lifecycle` (gel simulé de 3 s guéri → aucun fichier ; gel de 12 s « tué » → marqueur
  avec durée et action ; `refresh` → rapport `HANG`) ; `short_hang_marker_dropped` ; `daemon_blocking_slot_flagged`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 watchdog_
  hang_marker short_hang daemon_blocking` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « diagnostics : garde des gels de l'app et du démon ».

### Task 6 : journaux, paquet de diagnostic

> **Amendement (pré-vol J14, C13)** : T6 n'attend pas J14c. Si `zip` n'est pas au `[workspace.dependencies]`, cette
> tâche l'ajoute (`default-features = false`, feature deflate par `flate2` ; `ZipWriter` n'exige rien de plus) ; le
> second fusionné de J14c et J14e garde une ligne, la version la plus haute et l'union des features.

**Files :** Create `crates/nyris-runtime/src/log_files.rs`, `crates/nyris-daemon/src/diagnostics/bundle.rs`,
`crates/nyris-cli/src/diagnostics.rs` ; Modify `crates/nyris-daemon/src/logging.rs`, `crates/nyris-app/src/{main.rs,
menus.rs,commands.rs}`, `crates/nyris-pty-host/src/main.rs`, `crates/nyris-cli/src/main.rs`, `Cargo.toml` racine
(feature d'écriture de `zip`) ; Test : `#[cfg(test)]` des fichiers créés, `assert_cmd` de la CLI.

**Interfaces :**
- Consumes : `scrub`, `scrub_ctx` (T2) ; `crash_reports` (T3) ; traces (T8, si fusionnées avant : sinon le paquet les
  ajoute à T8) ; `OperationStarted` / `OperationProgress` (J5a) ; `nyris doctor --json` (J11k) ; capacités du démon ;
  `settings.json` (lecture seule).
- Produces :
  - `log_files.rs` : `pub struct SizeRolling` (`io::Write`, `MakeWriter`) : `<processus>.log`, puis `.1.log` à
    `.9.log` ; bascule à 10 Mio ; 10 fichiers au plus ; utilisé par l'app, le démon et le pty-host à la place de
    `rolling::daily` ; les anciens fichiers datés (`daemon.log.AAAA-MM-JJ`) de plus de 7 jours sont supprimés une fois ;
  - menu Aide : « Ouvrir le dossier des journaux » (`cx.reveal_path(logs_dir)`), « Créer un paquet de diagnostic… »
    (aperçu `DiagnosticBundle { preview: true }` dans une feuille → choix du fichier par le dialogue du système →
    `DiagnosticBundle { path }`) ;
  - `bundle.rs` : `pub(crate) fn plan(state) -> Vec<BundleItem>` puis `pub(crate) async fn write(state, path)` : le
    même `plan` sert l'aperçu et l'écriture ; contenu : `versions.json` (app, démon, pty-host, CLI, protocole),
    `os.json`, `capabilities.json`, `doctor.txt` (sortie de `nyris doctor --json` lancé en enfant, 10 s au plus),
    `settings.json` (les `vault:` restent des noms), `logs/` des 24 dernières heures, `crashes/`, `traces/` (24 h) —
    chaque texte passé par `scrub` ; archive `.zip` (deflate) écrite dans un fichier temporaire 0600 voisin puis
    renommée ; chemin hors d'un dossier existant inscriptible → `bundle_unwritable` ; 200 Mio au plus ;
  - CLI `diagnostics.rs` :
    - `nyris logs [--follow] [--process daemon|app|pty-host] [--lines N]` (défaut : démon, 200 lignes ; `--follow`
      relit toutes les 250 ms et suit la bascule) ;
    - `nyris diagnostics bundle <fichier> [--yes]` (aperçu dans le terminal, `Écrire ? [o/N]` hors `--yes` ; JSON : la
      liste des fichiers et le résultat).
- [ ] **Step 0 :** confirmer que `tracing-appender` 0.2.6 ne tourne que par date (`Rotation::{MINUTELY, HOURLY, DAILY,
  NEVER}` et `max_log_files`), sinon l'utiliser au lieu de `SizeRolling` ; `zip` est au `Cargo.lock` (ajouté par
  J14c) : **si J14c n'est pas encore fusionné, T6 l'attend** (décision du coordinateur : `zip` écrit le paquet s'il est
  déjà au lock) ; nom de la feature d'écriture à cette version ; `nyris doctor --json` existe (J11k, `crates/nyris-cli/src/doctor.rs`) ; chemin de la CLI connu du
  démon (`NYRIS_CLI`, J8a).
- [ ] **Step 1 : tests rouges** : `log_rotation_bounds` (écrire 120 Mio → 10 fichiers de 10 Mio au plus) ;
  `old_dated_logs_purged` ; `diagnostic_bundle_scrubbed` (journal, rapport et réglages semés de secrets du Review
  Focus 1 → aucun dans l'archive ; `vault:github` gardé en nom) ; `bundle_preview_matches_archive` ;
  `bundle_unwritable_path` ; CLI : `logs_tail_and_process`, `logs_follow_rotation`, `diagnostics_bundle_json`,
  `diagnostics_bundle_needs_confirmation` (sans tty ni `--yes` → rien écrit, sortie 3 avec `confirmation_required`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 log_rotation old_dated diagnostic_bundle bundle_ logs_ diagnostics_bundle` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « diagnostics : journaux par taille, nyris logs, paquet de diagnostic nettoyé ».

### Task 7 : « Envoyer un avis », pages Confidentialité et Autorisations

**Files :** Create `crates/nyris-app/src/diagnostics/feedback.rs`, `crates/nyris-app/src/settings_window/{privacy.rs,
permissions.rs}`, `crates/nyris-daemon/src/diagnostics/net_test.rs` ; Modify `crates/nyris-app/src/{menus.rs,
commands.rs,sidebar/…}` (entrée de la barre de gauche relevée au Step 0), `crates/nyris-app/src/settings_window/
{mod.rs,registry.rs}` (J14c) ; Test : `#[cfg(test)]` des fichiers créés, `TestAppContext`.

**Interfaces :**
- Consumes : `issue_url` (T3) ; `ScrubText` (T2) ; `PageId::{Privacy, Permissions}` et `ENTRIES` (J14c) ; statuts des
  autorisations de l'aide de J12i (`permissions.rs`) et de l'aide de J13 (Accès complet au disque) ; journal des appels
  `net_log` (J12h) ; capture de fenêtre de J12i (`capture.rs`) si l'autorisation d'Enregistrement de l'écran est
  donnée.
- Produces :
  - `feedback.rs` : formulaire « Envoyer un avis » (barre de gauche, menu Aide) : texte ; case « Joindre
    l'environnement » (version, OS, architecture, langue) ; « Joindre une capture de Nyris… » (fenêtres de Nyris par la
    capture de J12i, seulement si l'autorisation est là ; sinon le bouton dit pourquoi) et « Joindre une image… »
    (fichier) ; recadrage ; avertissement « Vérifiez le contenu de l'image : elle n'est pas nettoyée. » ; « Ouvrir sur
    GitHub » : titre et corps passés par `ScrubText`, `issue_url`, ouverture dans le navigateur du système, images
    copiées dans le presse-papiers (« Collez les images dans l'issue ») ;
  - `privacy.rs` : page Réglages > Confidentialité : « Nyris n'envoie aucune télémétrie, ni anonyme ni sur accord. » ;
    ce qui sort et quand (vérification des mises à jour vers GitHub : adresse IP et version visibles par GitHub ;
    `net::fetch` à la demande ; agents, `gh`, `glab` et `git` qui sortent d'eux-mêmes), avec les interrupteurs
    existants (mode de mise à jour de J14b, aperçus de liens de J12h) et le lien vers le journal des appels de J12h ;
  - `permissions.rs` : page Réglages > Autorisations :
    - macOS : Accessibilité et Enregistrement de l'écran (J12), Accès complet au disque (aide de J13), Automatisation,
      Microphone, Réseau local — état et « Ouvrir les réglages du système » (URL `x-apple.systempreferences:` de chaque
      volet) ; « Attribution des terminaux » : texte qui explique qu'un outil lancé dans un terminal de Nyris demande
      l'accès au nom de Nyris (processus responsable) ;
    - Windows : règle du pare-feu de l'écoute de J11b ; Linux : appartenance aux groupes `input` et `video`
      (`getgroups`) ;
    - **essai de réseau local** : champ « adresse:port », bouton « Essayer » → `LocalNetworkTest` ;
  - `net_test.rs` : connexion TCP du démon (3 s), `outcome` ; refus par la confidentialité du réseau local de macOS
    (`EHOSTUNREACH` sur une adresse privée) → `denied` et l'indice TN3179 ; jamais de données envoyées ;
  - entrées du registre de J14c pour les deux pages (mots-clés français et anglais).
- [ ] **Step 0 :** API de capture de J12i et son autorisation ; images dans le presse-papiers de gpui 0.3
  (`ClipboardEntry::Image` ou équivalent) ; crate d'image déjà au lock pour le recadrage (`grep -n '^name = "image"'
  Cargo.lock`) ; entrée de la barre de gauche (J3b) où placer « Envoyer un avis… » ; statut du micro sans crate neuf
  (`objc2-av-foundation` au lock ou non : sinon « état inconnu » et le bouton seul).
- [ ] **Step 1 : tests rouges** : `feedback_url_scrubbed` (corps avec jeton et chemin → URL sans eux, ≤ 6 000
  signes) ; `feedback_env_fields` (environnement joint : quatre champs, aucun chemin) ; `privacy_page_lists_outbound`
  (app : les quatre sorties nommées) ; `permissions_page_rows` (macOS : six lignes ; Linux : groupes ; Windows :
  pare-feu ; selon `cfg`) ; `local_network_test_outcomes` (port fermé local → `refused` ; port ouvert → `connected` ;
  adresse non routable → `timeout` en 3 s) ; `sensitive_requests_classified` (662 LOCAL_ONLY, inchangé).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 feedback_
  privacy_page permissions_page local_network_test` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « app : Envoyer un avis, pages Confidentialité et Autorisations, essai de réseau local ».

### Task 8 : traces locales, export OTLP en fichier, page Diagnostics ; budgets de charge utile en CI

**Files :** Create `crates/nyris-daemon/src/diagnostics/{traces.rs,otlp.rs,budgets.rs}`,
`crates/nyris-app/src/settings_window/diagnostics.rs`, `proto/budgets.toml`,
`crates/nyris-protocol/tests/payload_budgets.rs` ; Modify `crates/nyris-daemon/src/{logging.rs,server.rs}`, les sites
`git` et `net::fetch` (portée d'un intervalle), `crates/nyris-cli/src/{main.rs,diagnostics.rs}`,
`.github/workflows/ci.yml` ; Test : `#[cfg(test)]` des fichiers créés, `assert_cmd`.

**Interfaces :**
- Consumes : `tracing` ; `dispatch` de `server.rs` ; identifiants de trace de J11 (relevés au Step 0) ; scénarios du
  protocole (architecture §6).
- Produces :
  - `traces.rs` : couche `tracing` qui écrit les intervalles fermés `request`, `operation`, `git`, `net` dans
    `traces/<AAAA-MM-JJ>.jsonl` (une ligne par intervalle : `trace_id`, `span_id`, `parent_id`, `name`, début, fin,
    attributs **d'une liste fermée** : `method`, `kind`, `host`, `usage`, `status`, `bytes`, `op` ; jamais d'argument
    libre) ; purge au démarrage et chaque heure : plus de 7 jours, puis les plus anciens au-delà de 200 Mio ;
  - `budgets.rs` : `pub(crate) fn budget_us(method: &str) -> u64` (lectures 50 ms, écritures 250 ms, opérations
    longues exclues ; exceptions relevées au Step 0 dans l'architecture §2 et la spec §5.32) ; un dépassement émet
    `SlowRequest` ;
  - `TraceList`, `TraceGet` servis (lecture des fichiers JSONL, 7 jours au plus) ;
  - `otlp.rs` : `pub(crate) fn to_otlp_json(spans: &[TraceSpan]) -> serde_json::Value` (pur : `resourceSpans` →
    `scopeSpans` → `spans`, `traceId` et `spanId` hexadécimaux, temps en nanosecondes en chaînes, attributs
    `stringValue`, ressource `service.name = nyris-daemon` et la version) ;
  - CLI : `nyris trace list [--slow]`, `nyris trace show <id>`, `nyris trace export --otlp-json <fichier> [--id
    <id>]` (fichier écrit en 0600 ; rien n'est envoyé) ;
  - page Réglages > Diagnostics (`PageId` ajoutée à la fin de la liste de J14c si absente, relevé au Step 0) :
    lenteurs récentes, requêtes au-delà de leur budget, identifiants de trace cliquables (ouvre le détail), « Ouvrir le
    dossier des journaux », « Créer un paquet de diagnostic… » ;
  - `proto/budgets.toml` : `[scenario] bytes = N` pour : instantané de terminal 80×24, liste de 500 espaces, événement
    d'état d'agent, page de la page Tâches, liste de 200 messages de chat, diff de 1 000 lignes ;
  - `payload_budgets.rs` : construit chaque scénario (exemples fixes), encode, compare à `budgets.toml` ; plus de 10 %
    au-dessus → échec avec le nom, la taille et le budget ; `UPDATE_BUDGETS=1` réécrit le fichier (premier passage et
    baisses voulues) ; job CI `payload-budgets`.
- [ ] **Step 0 :** chercher des scénarios golden du protocole (`grep -rln golden crates/nyris-protocol proto docs`) ;
  absents → `payload_budgets.rs` les construit lui-même (exemples fixes) et le dit au rapport ; identifiants de trace
  que J11 montre (`grep -n "trace_id" docs/superpowers/plans/2026-12-24-j11*.md`) : les reprendre tels quels ; liste
  des `PageId` de J14c.
- [ ] **Step 1 : tests rouges** : `trace_spans_written` (requête de test → ligne JSONL avec `method`, sans argument) ;
  `trace_attrs_closed_list` (un champ `token` sur un intervalle → absent du fichier) ; `traces_pruned` (8 jours et
  250 Mio simulés → 7 jours, ≤ 200 Mio) ; `otlp_json_shape` (golden) ; `slow_request_emitted` ; CLI :
  `trace_list_show_export` ; `payload_budgets` (vert au premier passage ; un scénario gonflé de 11 % → échec avec le
  message).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-protocol -p nyris-cli --
  --test-threads=3 trace_ traces_ otlp_ slow_request payload_budgets` → FAIL.
- [ ] **Step 3 :** implémenter ; premier passage `UPDATE_BUDGETS=1` pour écrire `budgets.toml`, relu à la main.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « diagnostics : traces locales, export OTLP par fichier, page Diagnostics, budgets de
  charge utile ».

### Task 9 : bout en bout, `features.md`

**Files :** Create `crates/nyris-daemon/tests/diagnostics.rs` ; Modify `docs/features.md`,
`THIRD_PARTY_NOTICES.md` (crédits d'Orca et de t3 : seuils de la garde, formulaire d'avis) ; Test : le fichier créé.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées.
- [ ] **Step 1 : tests** :
  - `diagnostics_e2e` : démon de test → panique provoquée dans un fil de test de l'app simulée → fichier → `refresh` →
    `CrashList` → `CrashGet` nettoyé → `CrashDismiss` ;
  - `bundle_e2e` : paquet écrit, relu par `zip`, aucun secret semé ;
  - `diagnostics_no_network` : aucun appel `net::fetch`, `curl`, `TcpStream::connect` hors de `net_test.rs` dans
    `crates/nyris-daemon/src/diagnostics/` (test qui lit les sources) ;
  - `capability_gates_pages` : sans `diagnostics.v1` (démon ancien simulé), les pages Diagnostics et Autorisations
    (essai) sont masquées et la CLI refuse avec la phrase de J8a.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète,
  une fois) ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** `docs/features.md` (tableau ci-dessous) ; grille UX de J14h passée sur les écrans neufs (une ligne
  par écran dans `docs/ux-pass.md` si le fichier existe déjà, sinon notée au rapport pour J14h).
- [ ] **Step 4 :** commit « diagnostics : bout en bout, features.md ».

## `docs/features.md` : lignes de J14e

| Ligne | Contenu | Tâche | Après J14e |
|---|---|---|---|
| 808 | Télémétrie avec accord | T7 (page Confidentialité) | annotée « sans objet : aucune télémétrie (spec §5.13) » |
| 809 | Paquet de diagnostic et dossier des journaux | T6 | `[x]` (« envoi remplacé par un fichier choisi ») |
| 810 | Plantages, repli GPU, récupération du rendu | T3, T4 | `[x]` (« mode sans échec au lieu du repli GPU ») |
| 811 | Garde des gels, rapports des gels précédents | T5 | `[x]` |
| 813 | Avis depuis la barre de gauche | T7 | `[x]` |
| 814 | Page des autorisations (développeur) | T7 | `[x]` |
| 827 | Traces locales, page Diagnostics, export OTLP | T8 | `[x]` (« export par fichier ») |
| 828 | Budgets de charge utile | T8 | `[x]` |

La ligne 812 (étoile) est à J14f.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Valeurs du cache du coffre versées à `ScrubCtx.known_values` (sans lecture du trousseau) | J14i T2 |
| Chaînes des pages Confidentialité, Autorisations, Diagnostics et du bandeau extraites au catalogue | J14g T3 |
| Grille UX et accessibilité (clavier, rôles) des écrans neufs | J14h |
| Échantillonnage de la pile du fil gelé | coupé (spec §5.13, question 15) |
| Écriture `zip` pour le paquet de diagnostic (point ouvert) | coordinateur |

## Self-review

- **Couverture de la spec** : §5.13 point par point → télémétrie (T7, page), journaux (T6), `scrub` et toutes ses
  puces (T2), plantages et rapports natifs (T3), mode sans échec (T4), gels (T5), paquet (T6), avis (T7), autorisations
  et essai réseau (T7), traces et OTLP (T8), budgets (T8) ; l'étoile est à J14f. §5.29 : `logs`, `trace`,
  `diagnostics bundle` (T6, T8). §5.30 : `crash_reports` (T1). §5.32 : 5 ms (T4), garde sans allocation (T5).
- **Numéros** : dans le bloc de J14e ; 664…665 et 440…449 en réserve.
- **Pas de place-holder** : chaque tâche nomme fichiers, fonctions, tests et commandes ; les inconnues sont au Step 0
  avec leur repli.
- **Cohérence des noms** : `ScrubCtx`, `scrub`, `LogRing`, `ActionRing`, `issue_url`, `SizeRolling`, `StartMode`,
  `SafeMode` gardent le même nom d'une tâche à l'autre.
