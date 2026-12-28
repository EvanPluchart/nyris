# J14q — Navigateur, carnets, partages, computer use sous Wayland : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, paire **(J14q ∥ J14s)**, après **(J14p ∥ J14t)**. J14q (10 tâches) part de `j3-projets`
**après la fusion de J14i** (coffre) et de J12 (navigateur, aperçus, computer use). Il tourne en parallèle de J14s : le
second fusionné garde les lignes des deux (liste de la table de J14a). Numéros, codes, portées et **Global
Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :**
- L'humain importe dans un profil Nyris les cookies, l'historique et la liste d'extensions de Chrome, Edge, Vivaldi ou
  Brave, sur les trois OS. Le profil importé reste fermé aux agents.
- Un gestionnaire de mots de passe par profil garde chaque mot de passe au trousseau. Il propose l'enregistrement et
  remplit au clic de l'humain, jamais pour un agent.
- Les carnets Jupyter exécutent leurs cellules dans les noyaux que l'utilisateur a déjà installés.
- Une skill, un artefact (fichier HTML ou Markdown) ou une page du navigateur se partagent par un **gist secret** de
  `gh`, après aperçu, détecteur de secrets et geste humain. Une skill partagée s'installe depuis l'URL du gist.
- Sous Wayland, le computer use clique, tape et fait défiler par le portail RemoteDesktop et `libei`.

**Architecture :**
- **Démon** :
  - `crates/nyris-daemon/src/browser/import/{mod.rs,sources.rs,chromium_db.rs,decrypt.rs,decrypt_macos.rs,
    decrypt_linux.rs,decrypt_windows.rs,history.rs,extensions.rs}` : sources, copie instantanée, déchiffrement,
    écriture dans le profil Nyris ;
  - `crates/nyris-daemon/src/browser/passwords/{mod.rs,capture.rs,fill.rs,csv.rs}` ;
  - `crates/nyris-daemon/src/notebook/{mod.rs,kernelspec.rs,connection.rs,wire.rs,session.rs}` ;
  - `crates/nyris-daemon/src/shares/{mod.rs,pack.rs,gh.rs}`.
- **Aide Linux** : `crates/nyris-computer/src/linux/{portal.rs,ei.rs}` (J12j), à côté de `wayland.rs`.
- **App** : `crates/nyris-app/src/browser/{import_dialog.rs,passwords.rs}`, `crates/nyris-app/src/settings_window/
  artefacts.rs` (page Artefacts), `crates/nyris-app/src/shares/share_dialog.rs`, exécution dans
  `crates/nyris-app/src/preview/notebook.rs` (J12e).
- **CLI** : `crates/nyris-cli/src/{browser.rs (cookie),shares.rs,skills.rs (install depuis un gist)}`.
- **Contrat** : section `// J14q` à la fin de `proto/nyris/v1/browser.proto` (J12a) et de `proto/nyris/v1/files.proto`
  (J12e), messages de partage dans `browser.proto` (section `// J14q`, rien d'autre ne les héberge).

**Tech Stack :** Rust 1.100.1.
- **Crates neufs nommés par la spec §3** : `zeromq` (pur Rust, protocole Jupyter, licence à vérifier : MIT attendue) ;
  `reis` (`libei` en pur Rust, licence à vérifier : MIT attendue). Aucun autre.
- **Déjà au lock, rendus directs** : `ring` (AES-GCM, PBKDF2-HMAC-SHA1, HMAC-SHA256), `aes` 0.9 et `cbc` 0.2
  (AES-128-CBC des cookies `v10`/`v11`), `rusqlite`, `security-framework` (trousseau macOS), `windows` 0.61
  (`CryptUnprotectData`), `zbus` (Secret Service, portail), `zeroize`, `base64`, `serde_json`.
- **Outils de l'utilisateur** : `gh` (transport A de J5), `jupyter`, Python de ses environnements. Nyris n'installe
  rien.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §4 « Surface
web » (gists), §5.24 en entier, §5.29 (`browser cookie`, `skills share`, `artifacts share|list|unshare`), §5.30
(`shares`, `browser_passwords_index`), §5.31, §6 (`share_gist`), §7 J14q, §8.2 J11 (l. 428, 454, 455, 697) et J12 (l.
491, 516, 709–712, 718, 720, 727), §8.5 (J12 décision 34, architecture §18), §9 décision 10. Plans amont : J12a
(`agent_access`, profils, CDP), J12c (contrôle d'un onglet par un agent), J12e (vue des carnets, export HTML), J12j
(aide Linux, raison Wayland), J8c (transaction d'installation des skills, `--approve`), J13a (`outbound::filter::
Filter`), J14i (`Vault`, `VaultPrompt`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/browser/{cookies,import,extensions}/`,
`src/main/browser-passwords/` (décision d'enregistrement, import CSV et Chromium, origine), `src/main/windows-dpapi/`,
`src/main/notebook/`, `src/main/artifacts/`, `src/cli/{skills,artifacts}/`. Formats de Chromium d'après leur code et
leurs fichiers d'exemple ; aucun profil de navigateur réel lu par un implémenteur. Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (dix tâches). Précisions :
- **Artefact = fichier.** `nyris artifacts share <fichier>` partage un fichier HTML ou Markdown de l'espace (la spec dit
  `<id>`) ; l'identifiant est celui de la ligne `shares` pour `unshare`. `update` d'Orca = republier le même gist
  (`gh gist edit`) ; `delete` = `unshare`.
- **Page partagée en HTML seulement.** Un gist ne porte que des fichiers texte (*à vérifier au Step 0 de T7* sur `gh
  gist create` d'un fichier binaire) : « Partager la page » publie l'instantané HTML de J12e ; l'export PDF reste local.
- **Les mots de passe ne quittent jamais le démon.** Le remplissage passe du démon au Chromium qu'il pilote, par CDP ;
  aucune requête ne rend un mot de passe (règle de J14i).

## Numéros (bloc de J14q dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 758 `browser_import_sources` (LOCAL_ONLY), 759 `browser_import` (LOCAL_ONLY + geste humain local), 760 `browser_cookie_refresh` (LOCAL_ONLY + geste humain local), 761 `browser_password_list` (LOCAL_ONLY), 762 `browser_password_op` (LOCAL_ONLY + app locale), 763 `browser_password_fill` (LOCAL_ONLY + app locale + geste humain), 764 `notebook_kernels` (READ), 765 `notebook_session` (CONTROL), 766 `notebook_execute` (CONTROL), 767 `share_preview` (CONTROL), 768 `share_publish` (HUMAN_GESTURE), 769 `share_list` (READ), 770 `share_remove` (HUMAN_GESTURE), 771 `computer_portal_reset` (LOCAL_ONLY) | — |
| `Response` | 363 `browser_import_sources`, 364 `browser_import_report`, 365 `browser_passwords`, 366 `notebook_kernels`, 367 `share_preview`, 368 `shares` | — |
| `Event` | 143 `notebook_output`, 144 `browser_password_offer` | — |
| `AppCommand` | — | — |
| Champs ajoutés (J0–J13) | 560 `string imported_from` du message de profil de J12a ; 561 `string gist_url` de la source d'installation de skill de J8c (dans son `oneof`) ; 562 `PortalState portal` de l'état de computer use de J12j | 563…569 |
| Migration | `0026_shares.sql` (`shares` et `browser_passwords_index`, spec §5.30) | — |

Les opérations sœurs sont repliées dans un `oneof` (`PasswordOp`, `NotebookSessionOp`) pour tenir dans le bloc.
Capacités : `browser.import.v1` (`CAP_BROWSER_IMPORT`) et `shares.v1` (`CAP_SHARES`). Codes (sortie 1) :
`browser_source_unreadable`, `browser_source_busy`, `browser_key_unavailable`, `browser_profile_busy`,
`password_agent_tab`, `password_origin_mismatch`, `password_not_found`, `jupyter_missing`, `kernel_not_found`,
`kernel_dead`, `kernel_input_unsupported`, `share_secret_found`, `share_too_large`, `share_not_found`, `gh_missing`,
`gist_invalid`, `portal_unavailable`, `portal_denied`. Ils s'ajoutent à `exit_for` de `crates/nyris-cli/src/output.rs`.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Profil et coffre** (J14p, J14i) : `<NYRIS_HOME>` se lit `profiles::home_for(profil servi)` ; le trousseau est
  `profiles::vault_service` (`dev.nyris.app.<profil>`) ; les noms du coffre de J14q portent le préfixe `navigateur/` (identifiant de profil de J12a, jamais
  son nom affiché, qui peut contenir une espace). Entrées **internes** : `Vault::set(…, kind, owner = "nyris")`, jamais résolubles par une référence `vault:<nom>`
  d'une configuration (amendement de J14i demandé : préfixes internes, refusés par `refs.rs`).
- **Gestes humains** : importer, rafraîchir les cookies, enregistrer, supprimer ou importer un mot de passe, remplir,
  publier ou retirer un partage, installer une skill depuis un gist. Depuis un terminal marqué par un agent
  (`agent_marked`), la CLI sort avec 3 (`confirmation_required`) ; `--yes` n'y suffit pas. Un geste local passe par la
  modale `ConfirmHuman { digest, summary }` (J8a) liée à l'empreinte de la requête exacte ; un geste distant exige
  `HumanProof` (J11a2).
- **Aucune base d'un navigateur ouverte en place** : copie instantanée dans `<NYRIS_HOME>/tmp/import-<id>/` (0700),
  ouverte en lecture seule, supprimée après l'import, même en erreur. **Rien n'est jamais écrit chez le navigateur
  source.**
- **Un profil importé est fermé aux agents** (`agent_access = false` de J12a), et la page le dit.
- **Aucune valeur de secret dans une réponse, un événement, un journal ou `argv`** (cookies, mots de passe, clés de
  déchiffrement, jeton de restauration du portail). Les valeurs vivent en `Zeroizing` et ne vont qu'au Chromium du
  profil, par CDP, ou au coffre.
- **Partage** : aperçu, puis détecteur de secrets de J13a (`Filter::scan` avec les valeurs du coffre en cache), puis
  geste humain. Un secret probable bloque avant tout appel à `gh`.
- **Aucune installation** : ni noyau, ni `ipykernel`, ni extension. Une extension s'ouvre dans le Chrome Web Store pour
  que l'humain l'installe.
- Textes d'interface en français, direction Atelier, accent unique `#e0a458` par les jetons de J1.
- Tests : faux `gh` (script qui écrit son `argv` et rend un JSON choisi), bases Chromium d'exemple dans
  `crates/nyris-daemon/tests/fixtures/chromium/` (créées par le test, chiffrées par des clés de test), faux noyau
  Jupyter (`crates/nyris-fake-kernel`, ZeroMQ), faux portail D-Bus sur un bus de session privé (`dbus-daemon
  --session --print-address` en CI Linux).

## Review Focus

1. **Un mot de passe qui sort du démon.** Réponses et événements parcourus par réflexion `prost` après enregistrement,
   remplissage et import : aucune valeur. Un remplissage sur un onglet qu'un agent pilote, dans un cadre d'une autre
   origine ou vers une origine voisine (`http` au lieu de `https`, sous-domaine) est refusé. → T5
   (`password_never_in_messages`, `fill_refused_agent_tab`, `fill_origin_exact`, `capture_off_when_agent_attached`).
2. **Un import qui échoue à moitié sans le dire.** Navigateur ouvert qui verrouille sa base (Windows), clé `app_bound`
   illisible (`v20`), trousseau refusé : refus avec la raison, rien d'écrit dans le profil ; jamais un import partiel
   annoncé comme complet. → T2 (`import_atomic_on_error`), T3 (`source_locked_refused`, `app_bound_said`).
3. **Un partage qui emporte plus que prévu.** Lien symbolique hors du dossier de la skill, fichier `.env`, valeur du
   coffre dans un fichier, mémoire privée d'un bot : refus avant `gh`. → T7 (`share_secret_blocks_before_gh`,
   `share_symlink_refused`, `share_refused_attachment_names`).
4. **Un gist hostile installé.** Manifeste avec `..`, chemin absolu, fichiers tronqués par l'API, gist de 50 Mio : refus
   avant la transaction de J8c. → T8 (`gist_manifest_paths_validated`, `gist_truncated_refused`).
5. **Un noyau qui bloque ou survit.** Cellule qui appelle `input()`, noyau qui ne répond plus, espace fermé : la cellule
   finit en erreur dite, le noyau est arrêté à la fermeture, aucun processus orphelin. → T6
   (`kernel_input_refused`, `kernel_shutdown_on_close`, `kernel_dead_detected`).

---

### Task 1 : contrats `browser.import.v1` et `shares.v1`, migration `0026_shares.sql`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14q T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14q' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C3)** : les entrées internes (préfixes `nyris.`, `forge/`, `proxy/`, `navigateur/`,
> `connecteur/`, `voix/`, `notify/`, ou `owner = "nyris"`) ne sont jamais résolues par une référence `vault:<nom>` :
> `refs::resolve` de J14i répond `vault_not_found` comme pour un nom absent ; le code interne les lit par
> `Vault::read` avec un nom littéral ; leur saisie passe par `VaultPrompt` (un `VaultSet` sous un nom interne n'est
> admis qu'en réponse à une invite ouverte par le démon pour ce nom).

**Files :** Create `crates/nyris-daemon/migrations/0026_shares.sql` (dossier relevé au Step 0) ; Modify
`proto/nyris/v1/{browser.proto,files.proto,computer.proto,daemon.proto}`, la source d'installation de skill de J8c
(fichier relevé au Step 0), `crates/nyris-daemon/src/{server.rs,db.rs}`, `crates/nyris-cli/src/output.rs` ; Test :
tests de `nyris-protocol` (`sensitive_requests_classified`, `every_request_has_explicit_scope`), `#[cfg(test)]` de
`db.rs`.

**Interfaces :**
- Consumes : table de J14a ; `(nyris.scope)` (J11a1) ; `MIGRATIONS` ; profils de J12a ; `Filter` (J13a).
- Produces :
  - `browser.proto`, section `// J14q` :
    - `enum BrowserVendor { BROWSER_VENDOR_UNSPECIFIED = 0; CHROME = 1; EDGE = 2; VIVALDI = 3; BRAVE = 4; }` ;
    - `ImportSource { string id = 1; BrowserVendor vendor = 2; string profile_name = 3; string profile_dir_label = 4;
      bool running = 5; bool cookies_readable = 6; string reason = 7; }` (`profile_dir_label` : nom du dossier, jamais
      le chemin) ;
    - `BrowserImportSources {}` → `BrowserImportSourcesResult { repeated ImportSource sources = 1; }` ;
    - `enum ImportDomain { IMPORT_DOMAIN_UNSPECIFIED = 0; COOKIES = 1; HISTORY = 2; EXTENSIONS = 3; PASSWORDS = 4; }` ;
    - `BrowserImport { string source_id = 1; string target_profile_id = 2; repeated ImportDomain domains = 3; bool
      new_profile = 4; string new_profile_name = 5; }` ;
    - `BrowserImportReport { string target_profile_id = 1; uint32 cookies = 2; uint32 history = 3; repeated
      ExtensionRef extensions = 4; uint32 passwords = 5; repeated string skipped = 6; }`, `ExtensionRef { string id =
      1; string name = 2; string store_url = 3; }` ;
    - `BrowserCookieRefresh { string target_profile_id = 1; }` (reprend la source rangée à l'import) ;
    - `PasswordEntry { string origin = 1; string username = 2; int64 last_used_at_ms = 3; }` ;
    - `BrowserPasswordList { string profile_id = 1; }` → `BrowserPasswords { repeated PasswordEntry entries = 1;
      repeated string never_origins = 2; }` ;
    - `BrowserPasswordOp { string profile_id = 1; oneof op { PasswordSave save = 2; PasswordDelete delete = 3;
      PasswordImportCsv import_csv = 4; PasswordNever never = 5; } }` ; `PasswordSave { string offer_id = 1; }`
      (enregistre l'offre tenue par le démon) ; `PasswordDelete { string origin = 1; string username = 2; }` ;
      `PasswordImportCsv { string path = 1; }` ; `PasswordNever { string offer_id = 1; }` ;
    - `BrowserPasswordFill { string tab_id = 1; string origin = 2; string username = 3; }` ;
    - `BrowserPasswordOffer { string offer_id = 1; string profile_id = 2; string tab_id = 3; string origin = 4; string
      username = 5; bool update = 6; }` (événement 144 ; jamais le mot de passe) ;
    - `ShareKind { SHARE_KIND_UNSPECIFIED = 0; SKILL = 1; ARTIFACT = 2; PAGE = 3; BOT = 4; }` ;
    - `SharePreview { ShareKind kind = 1; string object = 2; string update_share_id = 3; }` →
      `SharePreviewResult { string digest = 1; repeated ShareFile files = 2; uint64 total_bytes = 3; repeated
      ShareFinding findings = 4; bool blocked = 5; }`, `ShareFile { string path = 1; uint64 size = 2; string sha256 =
      3; }`, `ShareFinding { string path = 1; string kind = 2; uint32 line = 3; }` (jamais le texte trouvé) ;
    - `SharePublish { string digest = 1; }` → `Shares` (une entrée) ; `ShareList {}` → `Shares { repeated ShareEntry
      entries = 1; }` ; `ShareEntry { string id = 1; ShareKind kind = 2; string object = 3; string url = 4; int64
      created_at_ms = 5; int64 updated_at_ms = 6; }` ; `ShareRemove { string id = 1; }` ;
  - `files.proto`, section `// J14q` : `KernelSpec { string name = 1; string display_name = 2; string language = 3;
    string env_label = 4; }` ; `NotebookKernels { string workspace_id = 1; }` → `NotebookKernelsResult { repeated
    KernelSpec kernels = 1; string reason = 2; }` ; `NotebookSession { string session_id = 1; oneof op { KernelStart
    start = 2; bool interrupt = 3; bool restart = 4; bool shutdown = 5; } }` ; `KernelStart { string workspace_id = 1;
    string notebook_path = 2; string kernel_name = 3; }` ; `NotebookExecute { string session_id = 1; string cell_id =
    2; string code = 3; }` ; `NotebookOutput { string session_id = 1; string cell_id = 2; string output_json = 3; bool
    done = 4; uint32 execution_count = 5; }` (sortie au format nbformat 4, une par événement) ;
  - `computer.proto` : `enum PortalState { PORTAL_STATE_UNSPECIFIED = 0; NOT_WAYLAND = 1; UNAVAILABLE = 2; NOT_GRANTED
    = 3; GRANTED = 4; }`, champ 562 ; `ComputerPortalReset {}` ;
  - source d'installation de skill (J8c) : `string gist_url = 561` dans son `oneof` ;
  - profil de J12a : `string imported_from = 560` (« Chrome · Profil 1 »), affiché sur la page du profil ;
  - `daemon.proto` : variantes 758…771, 363…368, 143…144, portées du tableau ;
  - `0026_shares.sql` :
    - `CREATE TABLE shares (id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('skill','artifact','page','bot')),
      object TEXT NOT NULL, gist_id TEXT NOT NULL UNIQUE, url TEXT NOT NULL, files_sha256 TEXT NOT NULL, created_at_ms
      INTEGER NOT NULL, updated_at_ms INTEGER);` ;
    - `CREATE TABLE browser_passwords_index (profile_id TEXT NOT NULL, origin TEXT NOT NULL, username TEXT NOT NULL,
      vault_ref TEXT NOT NULL CHECK (vault_ref LIKE 'vault:%'), created_at_ms INTEGER NOT NULL, last_used_at_ms
      INTEGER, PRIMARY KEY (profile_id, origin, username));` ;
    - `CREATE TABLE browser_password_never (profile_id TEXT NOT NULL, origin TEXT NOT NULL, PRIMARY KEY (profile_id,
      origin));` ;
    - `CREATE TABLE browser_import_sources (profile_id TEXT PRIMARY KEY, vendor TEXT NOT NULL, source_profile TEXT NOT
      NULL, imported_at_ms INTEGER NOT NULL);` (pour `refresh`) ;
  - `CAPABILITIES` gagne `browser.import.v1` et `shares.v1` ; bras du `dispatch` en `unimplemented` jusqu'à leur tâche
    (`capability_missing` pour les clients) ;
  - `output.rs` : les codes de la section Numéros.
- [ ] **Step 0 :** dans `daemon.proto`, `grep -n` de 758…771, 363…368, 143…144 → libres ; 560…562 libres dans les
  messages visés ; noms réels du message de profil (J12a), de la source d'installation de skill (J8c) et de l'état de
  computer use (J12j) ; dernière migration = `0025` ou un trou réservé (J14o) ; un écart arrête la tâche.
- [ ] **Step 1 : tests rouges** : `migration_0026_tables` (tables créées, `CHECK` de `vault_ref` et de `kind`) ;
  `j14q_requests_classified` (lignes ajoutées à `sensitive_requests_classified`) ; `share_preview_digest_stable`
  (même contenu → même `digest`) ; `password_messages_have_no_value_field` (réflexion : aucun champ `password` ni
  `value` dans les messages de `// J14q`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 migration_0026 j14q_requests
  share_preview_digest password_messages` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy du workspace ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « navigateur et partages : contrats, capacités, migration 0026 ».

### Task 2 : sources et cookies sous macOS et Linux

**Files :** Create `crates/nyris-daemon/src/browser/import/{mod.rs,sources.rs,chromium_db.rs,decrypt.rs,
decrypt_macos.rs,decrypt_linux.rs}`, `crates/nyris-daemon/tests/browser_import.rs` ; Modify
`crates/nyris-daemon/{Cargo.toml,src/browser/mod.rs,src/server.rs}` ; Test : `#[cfg(test)]` des modules,
`tests/browser_import.rs`.

**Interfaces :**
- Consumes : profils et lancement de J12a (`browser::launch`, session CDP) ; `Vault` (J14i, seulement pour rien : les
  clés du navigateur ne sont jamais rangées) ; `confirm::human_gesture`.
- Produces :
  - `sources.rs` : `pub(crate) fn roots(os: Os, home: &Path, local_app_data: Option<&Path>) -> Vec<(BrowserVendor,
    PathBuf)>` (pur ; macOS `~/Library/Application Support/{Google/Chrome,Microsoft Edge,Vivaldi,BraveSoftware/
    Brave-Browser}`, Linux `~/.config/{google-chrome,microsoft-edge,vivaldi,BraveSoftware/Brave-Browser}`, Windows
    `%LOCALAPPDATA%\{Google\Chrome,Microsoft\Edge,Vivaldi,BraveSoftware\Brave-Browser}\User Data`) ;
    `pub(crate) fn profiles(local_state: &[u8]) -> Vec<(String /* dossier */, String /* nom */)>` (pur :
    `profile.info_cache`) ; `pub(crate) fn running(vendor, root) -> bool` (fichier `SingletonLock` sous macOS et Linux,
    processus sous Windows) ;
  - `chromium_db.rs` : `pub(crate) fn snapshot(files: &[&Path], dir: &Path) -> Result<PathBuf, v1::Error>` (copie de la
    base et de ses `-wal`/`-journal` dans le dossier 0700) ; `pub(crate) fn cookie_path(profile_dir) -> PathBuf`
    (`Network/Cookies`, sinon `Cookies`) ; `pub(crate) struct RawCookie { host_key, name, path, encrypted: Vec<u8>,
    value: String, expires_utc: i64, secure: bool, http_only: bool, same_site: i32 }` ; `pub(crate) fn read_cookies(db:
    &Path) -> Result<(Vec<RawCookie>, u32 /* meta.version */), v1::Error>` ;
  - `decrypt.rs` (pur) : `pub(crate) enum Key { Cbc { key: Zeroizing<[u8; 16]> }, Gcm { key: Zeroizing<[u8; 32]> } }`
    ; `pub(crate) fn cbc_key(password: &[u8], iterations: u32) -> Key` (PBKDF2-HMAC-SHA1, sel `saltysalt`, 16 octets ;
    macOS 1 003 itérations, Linux 1) ; `pub(crate) fn decrypt_value(key: &Key, enc: &[u8], meta_version: u32,
    host_key: &str) -> Result<Zeroizing<String>, DecryptError>` : préfixe `v10`/`v11` → AES-128-CBC, IV de 16 espaces,
    remplissage PKCS#7 ; sous `Gcm`, `v10` → nonce de 12 octets puis AES-256-GCM ; `v20` → `DecryptError::AppBound` ;
    quand `meta_version >= 24`, les 32 premiers octets du clair doivent égaler `SHA-256(host_key)` et sont retirés
    (sinon `DecryptError::Integrity`) ;
  - `decrypt_macos.rs` : `pub(crate) fn safe_storage_password(vendor) -> Result<Zeroizing<Vec<u8>>, v1::Error>`
    (élément générique « Chrome Safe Storage », « Microsoft Edge Safe Storage », « Vivaldi Safe Storage », « Brave Safe
    Storage » par `security-framework` ; le système demande l'accord ; refus → `browser_key_unavailable` « macOS a
    refusé l'accès à la clé de <navigateur> ») ;
  - `decrypt_linux.rs` : `pub(crate) async fn safe_storage_password(vendor) -> Result<Zeroizing<Vec<u8>>, v1::Error>`
    (Secret Service par `zbus` : attribut `application` = `chrome`, `chromium`, `brave`, `vivaldi`, relevé au Step 0 ;
    absent → mot de passe `peanuts` pour les valeurs `v10`, comme Chromium sans trousseau) ;
  - `mod.rs` : `pub(crate) async fn import(state, req: v1::BrowserImport) -> Result<v1::BrowserImportReport,
    v1::Error>` : source lue → copie instantanée → tous les cookies déchiffrés **avant** toute écriture (une erreur
    arrête tout : rien d'écrit) → profil cible créé si `new_profile` avec `agent_access = false` et `imported_from` →
    navigateur du profil lancé par J12a s'il dort → `Network.setCookies` par lots de 500 → ligne
    `browser_import_sources` → dossier temporaire supprimé ; `refresh` reprend la même source ; profil cible ouvert par
    un agent (J12c) → `browser_profile_busy`.
- [ ] **Step 0 :** attributs Secret Service des quatre navigateurs et noms exacts des éléments du trousseau macOS, lus
  dans le code de Chromium publié (BSD) ou sa documentation ; `meta.version` à partir de laquelle le préfixe
  `SHA-256(host_key)` existe ; aucun profil réel lu.
- [ ] **Step 1 : tests rouges** :
  - `roots_per_os`, `profiles_from_local_state` (fixture) ;
  - `decrypt_v10_cbc_macos`, `decrypt_v11_cbc_linux`, `decrypt_peanuts_fallback`, `decrypt_host_hash_stripped`,
    `decrypt_host_hash_mismatch`, `decrypt_v20_app_bound` (valeurs chiffrées par le test avec des clés connues) ;
  - `import_atomic_on_error` (une valeur indéchiffrable au milieu → rien d'envoyé à CDP, rapport d'erreur, dossier
    temporaire supprimé) ;
  - `import_snapshot_never_in_place` (la base source est copiée ; sa date de modification et ses octets ne changent
    pas) ;
  - `imported_profile_closed_to_agents` ; `import_from_agent_cli_refused` (terminal marqué → 3) ;
  - `cookies_set_via_cdp` (faux Chrome de J12a `nyris-fake-chrome` : `Network.setCookies` reçu avec les bons
    champs ; aucune valeur dans le journal du démon).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 roots_ profiles_ decrypt_ import_ imported_profile
  cookies_set` → FAIL.
- [ ] **Step 3 :** implémenter ; `aes`, `cbc` deviennent directs (versions du lock).
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : import des cookies sous macOS et Linux ».

### Task 3 : DPAPI et Windows

**Files :** Create `crates/nyris-daemon/src/browser/import/decrypt_windows.rs` ; Modify `crates/nyris-daemon/src/
browser/import/{mod.rs,sources.rs}` ; Test : `#[cfg(test)]` de `decrypt_windows.rs` (règles pures sur toutes les
plateformes, appels DPAPI en CI Windows).

**Interfaces :**
- Consumes : `decrypt::{Key, decrypt_value}` (T2).
- Produces :
  - `pub(crate) fn parse_local_state_key(local_state: &[u8]) -> Result<Vec<u8>, DecryptError>` (pur : `os_crypt.
    encrypted_key` en base64, préfixe `DPAPI` retiré) ; `pub(crate) fn app_bound_present(local_state) -> bool` (pur :
    `os_crypt.app_bound_encrypted_key`) ;
  - `#[cfg(windows)] pub(crate) fn unprotect(blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, v1::Error>`
    (`CryptUnprotectData`, sans invite ; échec → `browser_key_unavailable`) → `Key::Gcm` ;
  - `v20` (chiffrement lié à l'application) : la clé n'est lisible que par le service d'élévation du navigateur ; Nyris
    ne l'appelle pas et ne demande aucun droit : les cookies `v20` sont comptés dans `skipped` avec « Chrome protège
    ces cookies par une clé liée à son application : connectez-vous de nouveau dans Nyris », et la page de l'import le
    dit avant le clic quand `app_bound_present` ;
  - `running` sous Windows : base verrouillée en lecture → `browser_source_busy` « Fermez <navigateur> puis
    réessayez ».
- [ ] **Step 1 : tests rouges** : `local_state_key_parsed`, `local_state_key_bad_prefix`, `app_bound_said`
  (`app_bound_present` vrai → texte de l'avant-import et `skipped` rempli, aucune autre erreur) ; en CI Windows :
  `dpapi_roundtrip` (`CryptProtectData` du test puis `unprotect`), `source_locked_refused` (base ouverte en exclusif
  par le test).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 local_state_ app_bound_said` →
  FAIL ; tests Windows en CI.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy Windows du démon ; job CI Windows vert.
- [ ] **Step 5 :** commit « navigateur : clé DPAPI et cookies sous Windows ».

### Task 4 : historique, extensions, assistant d'import, CLI `browser cookie`

**Files :** Create `crates/nyris-daemon/src/browser/import/{history.rs,extensions.rs}`,
`crates/nyris-app/src/browser/import_dialog.rs` ; Modify `crates/nyris-daemon/src/browser/import/mod.rs`,
`crates/nyris-cli/src/{browser.rs,main.rs}`, `crates/nyris-cli/tests/browser.rs`, `crates/nyris-app/src/
settings_window/` (page Navigateur : « Importer depuis un navigateur ») ; Test : `#[cfg(test)]`, `tests/browser.rs`,
test de fenêtre headless.

**Interfaces :**
- Consumes : `import` (T2) ; `BrowserImportSources` ; arrêt du navigateur d'un profil (J12a).
- Produces :
  - `history.rs` : `pub(crate) fn read_history(db: &Path, max: usize) -> Vec<(String /* url */, String /* titre */,
    i64 /* dernière visite */, u32 /* visites */)>` (10 000 au plus, plus récentes d'abord) ; `pub(crate) fn
    write_history(profile_history_db: &Path, rows) -> Result<u32, v1::Error>` (tables `urls` et `visits` du profil
    Nyris, **navigateur du profil arrêté**, transaction unique ; profil ouvert → `browser_profile_busy`) ;
  - `extensions.rs` : `pub(crate) fn read_extensions(preferences: &[u8]) -> Vec<ExtensionRef>` (pur : `extensions.
    settings`, seulement `from_webstore` vrai et non désactivées par la politique ; `store_url` =
    `https://chromewebstore.google.com/detail/<id>`) ; rien n'est copié ;
  - `import_dialog.rs` : assistant en trois écrans : source (navigateur et profil, état « ouvert » ou « clé
    illisible »), domaines (cases Cookies, Historique, Extensions, Mots de passe ; le dernier n'est actif qu'après T5),
    profil cible (« Nouveau profil » par défaut, nom proposé « Chrome · Profil 1 ») ; aperçu des nombres ; bouton
    « Importer » (`ConfirmHuman`) ; fin : rapport, puis la liste des extensions avec « Ouvrir dans le Web Store » pour
    chacune ; texte fixe : « Ce profil reste fermé aux agents. Vous pouvez l'ouvrir aux agents dans ses réglages. » ;
  - CLI : `nyris browser cookie sources` (lecture), `nyris browser cookie import --from <vendeur>[:<profil>] [--to
    <profil Nyris>] [--domains cookies,history,extensions,passwords]`, `nyris browser cookie refresh <profil Nyris>`
    (humain : terminal marqué → 3) ; sorties texte et JSON de J8.
- [ ] **Step 1 : tests rouges** : `history_rows_capped`, `history_written_when_stopped`, `history_profile_busy`,
  `extensions_webstore_only` ; CLI `cookie_sources_json`, `cookie_import_agent_exit_3`, `cookie_refresh_reuses_source`
  ; app `import_dialog_keyboard` (Tab, flèches, Échap ; chaque case nommée), `import_dialog_states` (source ouverte,
  clé illisible, aucune source : « Aucun navigateur compatible trouvé »).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app -- --test-threads=3 history_ extensions_
  cookie_ import_dialog` → FAIL.
- [ ] **Step 3 :** implémenter ; chaînes en `fr.yml` et `en.yml` (J14g).
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : historique, extensions, assistant et CLI d'import ».

### Task 5 : gestionnaire de mots de passe

**Files :** Create `crates/nyris-daemon/src/browser/passwords/{mod.rs,capture.rs,fill.rs,csv.rs}`,
`crates/nyris-daemon/assets/browser/password-capture.js`, `crates/nyris-app/src/browser/passwords.rs`,
`crates/nyris-daemon/tests/browser_passwords.rs` ; Modify `crates/nyris-daemon/src/browser/{mod.rs,tabs.rs}`,
`crates/nyris-daemon/src/browser/import/mod.rs` (domaine `PASSWORDS`), `crates/nyris-app/src/settings_window/`
(page Navigateur > Mots de passe), barre d'outils de l'onglet navigateur (J12b) ; Test : modules, `tests/
browser_passwords.rs`, fenêtre headless.

**Interfaces :**
- Consumes : `Vault::{set, read, delete}` (J14i, appels internes du démon) ; état « piloté par un agent » d'un onglet
  (J12c) ; `decrypt` (T2, T3) pour `Login Data` ; `Filter` (J13a, les valeurs gardées en cache y entrent).
- Produces :
  - `password-capture.js` (script de page, servi au seul Chromium du profil par `Page.addScriptToEvaluateOnNewDocument`
    ; jamais exécuté par Nyris) : à l'événement `submit` d'un formulaire qui contient un champ `type=password` non
    vide, appelle la liaison CDP `nyrisPasswordSubmit(JSON.stringify({origin, username, password}))` ; rien d'autre ;
  - `capture.rs` : `pub(crate) fn install(tab, session)` : ajoute la liaison (`Runtime.addBinding`) et le script
    **seulement** si l'onglet est piloté par l'humain ; `pub(crate) fn uninstall(tab)` dès qu'un agent prend l'onglet
    (crochet de J12c) ; à l'appel de la liaison : origine du cadre principal vérifiée (l'origine annoncée par la page
    est ignorée), site dans `browser_password_never` → rien ; sinon offre tenue en mémoire 120 s
    (`Zeroizing<String>`), événement `BrowserPasswordOffer` (`update` vrai si l'identifiant existe déjà) ;
  - `mod.rs` : `PasswordOp::Save` → `Vault::set("navigateur/mdp/<identifiant du profil J12a>/<sha256(origine \0 identifiant)[..16]>", …)`,
    ligne de `browser_passwords_index` ; `Delete` ; `Never` ; `ImportCsv` (fichier choisi dans l'app, lu par le démon,
    colonnes `name,url,username,password[,note]` de Chrome, ligne fausse comptée dans `skipped`) ; import `PASSWORDS`
    depuis `Login Data` de la source (même copie instantanée et même déchiffrement que les cookies) ;
  - `fill.rs` : `pub(crate) async fn fill(state, req: v1::BrowserPasswordFill) -> Result<(), v1::Error>` : connexion
    locale de l'app et geste humain, sinon `vault_app_only` ; onglet piloté par un agent → `password_agent_tab` ;
    origine exacte (schéma, hôte, port) du cadre principal ≠ `req.origin` → `password_origin_mismatch` ; valeur lue au
    coffre et posée par `Runtime.callFunctionOn` dans le champ mot de passe actif du cadre principal (cadres d'une autre
    origine refusés) ; la valeur ne transite que par la socket CDP du Chromium du profil ;
  - `passwords.rs` (app) : bandeau d'offre dans l'onglet (« Enregistrer le mot de passe pour <hôte> ? » —
    « Enregistrer », « Jamais pour ce site », « Plus tard ») ; icône de clé dans la barre de l'onglet quand des
    identifiants existent pour l'origine (liste des identifiants, clic → remplir) ; page Mots de passe : liste par
    profil (site, identifiant, dernière utilisation), « Supprimer », « Importer un CSV », « Importer depuis un
    navigateur » ; jamais de bouton « Afficher ».
- [ ] **Step 1 : tests rouges** :
  - `password_never_in_messages` (réflexion sur toutes les réponses et tous les événements après capture, enregistrement,
    remplissage et import : aucune occurrence de la valeur, base de données comprise) ;
  - `capture_off_when_agent_attached` (agent prend l'onglet → liaison retirée ; un `submit` ne produit aucune offre) ;
  - `fill_refused_agent_tab`, `fill_origin_exact` (`http://` contre `https://`, port différent, sous-domaine, cadre
    d'une autre origine → refus) ;
  - `fill_from_cli_refused` (connexion CLI → `vault_app_only`) ;
  - `offer_expires_120s` (horloge de test) ; `never_site_no_offer` ;
  - `csv_import_rows` (fixture : 3 bonnes lignes, 1 sans URL → `skipped`) ; `login_data_import` (fixture chiffrée).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 password_ capture_ fill_ offer_ never_
  csv_import login_data` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « navigateur : gestionnaire de mots de passe au trousseau ».

### Task 6 : noyaux Jupyter

**Files :** Create `crates/nyris-daemon/src/notebook/{mod.rs,kernelspec.rs,connection.rs,wire.rs,session.rs}`,
`crates/nyris-fake-kernel/{Cargo.toml,src/main.rs}`, `crates/nyris-daemon/tests/notebook.rs` ; Modify
`crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/server.rs}`, `crates/nyris-app/src/preview/notebook.rs` (J12e : barre
du noyau, « Exécuter », « Tout exécuter », « Interrompre », « Redémarrer »), `Cargo.toml` racine (membre) ; Test :
modules, `tests/notebook.rs`, fenêtre headless.

**Interfaces :**
- Consumes : `terminals::login_env` (J2) ; règle des enfants durables (`provider-exec` de J12) ; vue des carnets de
  J12e.
- Produces :
  - `kernelspec.rs` : `pub(crate) fn parse_list(json: &[u8]) -> Vec<KernelSpecFull>` (pur : sortie de `jupyter
    kernelspec list --json`, `argv`, `display_name`, `language`, `resource_dir`) ; `pub(crate) async fn list(state,
    workspace) -> Result<Vec<KernelSpecFull>, v1::Error>` (environnement de connexion, 10 s ; absent → `jupyter_missing`
    « Installez Jupyter dans votre environnement Python pour exécuter les cellules ») ; un `.venv/` ou `venv/` de l'espace
    dont le Python importe `ipykernel` donne une entrée de plus « Python (.venv) » (`python -m ipykernel_launcher -f
    {connection_file}`), jamais installée ; un environnement conda actif (`CONDA_PREFIX`) est nommé dans `env_label` ;
  - `connection.rs` : `pub(crate) fn write(dir: &Path) -> ConnectionInfo` (cinq ports libres de `127.0.0.1`, clé HMAC
    de 32 octets par `getrandom`, `signature_scheme` `hmac-sha256`, fichier 0600 dans `<NYRIS_HOME>/kernels/`) ;
  - `wire.rs` (pur) : `pub(crate) fn sign(key, parts: &[&[u8]]) -> String` ; `pub(crate) fn encode(msg: &Message, key)
    -> Vec<Vec<u8>>` (délimiteur `<IDS|MSG>`) ; `pub(crate) fn decode(frames, key) -> Result<Message, WireError>`
    (signature fausse → refus) ;
  - `session.rs` : `pub(crate) struct KernelSession` : lance l'`argv` du noyau (`{connection_file}` remplacé) en enfant
    durable, prises `zeromq` (shell DEALER, iopub SUB, control DEALER, stdin DEALER, heartbeat REQ) ; `execute(cell_id,
    code)` → `execute_request` (`allow_stdin = false`) ; sorties `stream`, `display_data`, `execute_result`, `error`
    relayées en `NotebookOutput` (JSON nbformat 4) ; `input_request` → `kernel_input_unsupported` « Cette cellule
    attend une saisie : exécutez-la dans un terminal » ; heartbeat muet 10 s → `kernel_dead` ; `interrupt` par
    `interrupt_request` (ou signal selon `interrupt_mode`), `restart`, `shutdown` (`shutdown_request`, puis arrêt dur à
    5 s) ; fermeture de l'espace ou de l'onglet → `shutdown` ;
  - **Repli si `zeromq` échoue au Step 0** (licence hors liste ou faux noyau non joint) : le même `KernelSession`
    parle à un pont `python -m nyris_kernel_bridge` écrit dans `crates/nyris-daemon/assets/notebook/
    nyris_kernel_bridge.py`, lancé avec le Python de l'environnement, qui utilise le `jupyter_client` déjà installé
    (JSON par lignes sur stdin et stdout) ; aucun des deux n'est livré en double : le Step 0 choisit et le rapport le
    dit ;
  - `nyris-fake-kernel` : noyau minimal ZeroMQ (exécute `print(<n>)`, `1/0`, `input()`, `sleep`) pour les tests.
- [ ] **Step 0 :** licence et version de `zeromq` (crates.io) ; essai du faux noyau ; choix du chemin écrit au rapport.
- [ ] **Step 1 : tests rouges** : `kernelspec_parse` ; `jupyter_missing_said` ; `venv_kernel_detected` (faux Python
  qui répond à `import ipykernel`) ; `wire_sign_roundtrip`, `wire_bad_signature_refused` ; `kernel_execute_outputs`
  (faux noyau : `stream` puis `execute_result`, `done` vrai) ; `kernel_error_output` ; `kernel_input_refused` ;
  `kernel_dead_detected` ; `kernel_shutdown_on_close` (aucun processus restant après la fermeture de l'espace) ; app
  `notebook_toolbar_keyboard`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-fake-kernel` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3
  kernelspec_ jupyter_missing venv_kernel wire_ kernel_ notebook_toolbar` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « carnets : exécution par les noyaux Jupyter de l'utilisateur ».

### Task 7 : partages par gist secret (skills, artefacts, page)

**Files :** Create `crates/nyris-daemon/src/shares/{mod.rs,pack.rs,gh.rs}`, `crates/nyris-daemon/tests/shares.rs`,
`crates/nyris-cli/src/shares.rs`, `crates/nyris-app/src/shares/share_dialog.rs` ; Modify `crates/nyris-daemon/src/
{lib.rs,server.rs}`, `crates/nyris-cli/src/{main.rs,skills.rs}`, menus de l'onglet navigateur (J12b, « Partager la
page ») et de l'explorateur (J9c, « Partager l'artefact ») ; Test : modules, `tests/shares.rs`, CLI.

**Interfaces :**
- Consumes : `Filter::scan`, `attachment_refused` (J13a) ; `Vault::cached_values` (J14i) ; export HTML de J12e
  (`preview/export.rs`) ; dossiers des skills (J8c) ; transport `gh` de J5 (binaire localisé, environnement réduit).
- Produces :
  - `pack.rs` : `pub(crate) struct Pack { pub files: Vec<(String /* nom de gist */, String /* chemin d'origine */,
    Vec<u8>)>, pub manifest: Manifest }` ; `pub(crate) fn pack(kind, object: &Path) -> Result<Pack, v1::Error>` :
    fichiers réguliers seulement (lien symbolique → refus `share_symlink`), noms refusés par `attachment_refused`,
    fichiers texte UTF-8 seulement, 1 Mio par fichier, 10 Mio et 100 fichiers en tout (`share_too_large`) ; un gist
    n'a pas de dossiers : chaque fichier devient `<index>-<nom de base>` et `nyris-share.json` (`Manifest { version: 1,
    kind, name, files: [{ gist_name, path, sha256 }] }`) garde les chemins ; une page = un fichier
    `page.html` produit par l'export de J12e ;
  - `pub(crate) fn preview(pack, filter) -> v1::SharePreviewResult` : `digest` = SHA-256 du manifeste ; chaque fichier
    passé par `filter.scan` ; un `Hit` → `ShareFinding` (chemin, sorte, ligne ; jamais le texte) et `blocked` vrai ;
  - `gh.rs` : `pub(crate) async fn create(files_dir, desc) -> Result<(String /* id */, String /* url */), v1::Error>`
    (`gh gist create --desc <d> <fichiers…>`, gist secret par défaut, vérifié au Step 0 ; jamais `--public`) ;
    `edit(id, files_dir)` ; `delete(id)` (`gh gist delete <id> --yes`) ; `gh` absent → `gh_missing` « Installez gh et
    connectez-vous (gh auth login) » ;
  - `mod.rs` : `SharePreview` (aperçu gardé 10 min par `digest`) ; `SharePublish { digest }` : geste humain (local :
    `ConfirmHuman` dont le résumé liste les fichiers ; distant : `HumanProof`), aperçu introuvable ou `blocked` →
    `share_secret_found` « Un secret probable bloque le partage : <fichier>:<ligne> », puis `gh` dans un dossier 0700
    supprimé après, ligne `shares`, URL rendue (l'app la copie) ; `update_share_id` → `edit` ; `ShareRemove` → `delete`
    puis ligne retirée ; `ShareList` ;
  - CLI : `nyris skills share <nom>`, `nyris artifacts share <fichier>`, `nyris artifacts list`, `nyris artifacts
    unshare <id>` ; `share` montre l'aperçu puis ouvre la confirmation dans l'app (terminal marqué → 3) ;
  - `share_dialog.rs` : liste des fichiers et tailles, constats en rouge avec « Ouvrir », texte fixe « Un gist secret
    n'est pas répertorié, mais quiconque a le lien peut le lire. », bouton « Publier le gist secret » (désactivé si
    `blocked`), fin : lien copié et « Ouvrir ».
- [ ] **Step 0 :** `gh gist create --help` : gist secret par défaut, et refus d'un fichier binaire (écrit au rapport).
- [ ] **Step 1 : tests rouges** (faux `gh`) : `share_gist` (skill d'exemple → `argv` sans `--public`, manifeste et
  fichiers numérotés, ligne `shares`) ; `share_secret_blocks_before_gh` (skill avec `ghp_…` → `blocked`, faux `gh`
  jamais appelé) ; `share_vault_value_blocks` (valeur du coffre en cache dans un fichier) ; `share_symlink_refused` ;
  `share_refused_attachment_names` (`.env`, `id_ed25519`) ; `share_limits` ; `share_publish_needs_human` (CLI d'agent →
  3 ; lien sans preuve → refus) ; `share_update_edits` ; `share_remove_deletes` ; `page_share_html_only`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 share_ page_share` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « partages : gists secrets pour les skills, les artefacts et les pages ».

### Task 8 : page Artefacts et installation d'une skill depuis un gist

**Files :** Create `crates/nyris-app/src/settings_window/artefacts.rs`, `crates/nyris-daemon/src/shares/install.rs` ;
Modify `crates/nyris-daemon/src/skills/` (transaction de J8c : source `gist_url`), `crates/nyris-cli/src/skills.rs`,
`crates/nyris-app/src/skills/install_dialog.rs` (J12h) ; Test : `#[cfg(test)]` de `install.rs`, `crates/nyris-cli/
tests/skills.rs`, fenêtre headless.

**Interfaces :**
- Consumes : `ShareList`, `ShareRemove` (T7) ; transaction d'installation de J8c (`--approve`) ; `gh api`.
- Produces :
  - `artefacts.rs` (`PageId::Artefacts` de J14c) : tableau Sorte · Objet · Lien · Date ; « Copier le lien », « Ouvrir »,
    « Retirer le partage » (`ConfirmHuman`) ; état vide « Aucun partage. Partagez une skill, un artefact ou une page
    depuis son menu. » ;
  - `install.rs` : `pub(crate) fn parse_gist_url(s: &str) -> Option<String /* id */>` (pur :
    `https://gist.github.com/<compte>/<id hex>` et `https://gist.github.com/<id hex>` seulement) ; `pub(crate) async
    fn fetch(id) -> Result<Pack, v1::Error>` (`gh api gists/<id>` ; fichier marqué `truncated` → `gist_invalid`
    « Gist trop gros pour être installé » ; 10 Mio en tout) ; `pub(crate) fn unpack(json) -> Result<Vec<(PathBuf,
    Vec<u8>)>, v1::Error>` (manifeste obligatoire, `kind == skill`, chaque `path` relatif sans `..` ni racine ni `\`,
    `sha256` vérifié ; sinon `gist_invalid`) ; le résultat entre dans la transaction de J8c comme une source locale ;
  - CLI : `nyris skills install <URL de gist> [--approve]` (sans `--approve` : aperçu, comme J8c).
- [ ] **Step 1 : tests rouges** : `gist_url_forms` ; `gist_manifest_paths_validated` (`../x`, `/etc/x`, `a\b`) ;
  `gist_checksum_mismatch` ; `gist_truncated_refused` ; `gist_install_roundtrip` (faux `gh` rend le gist produit par
  `share_gist` → skill installée identique octet pour octet) ; app `artefacts_page_states`, `artefacts_page_keyboard`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app
  -- --test-threads=3 gist_ artefacts_page` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « partages : page Artefacts et installation depuis un gist ».

### Task 9 : entrées du computer use sous Wayland (portail RemoteDesktop, `libei`)

**Files :** Create `crates/nyris-computer/src/linux/{portal.rs,ei.rs}`, `crates/nyris-computer/tests/portal.rs` ;
Modify `crates/nyris-computer/{Cargo.toml,src/linux/{mod.rs,wayland.rs}}`, `crates/nyris-daemon/src/computer/
{mod.rs,helper.rs}` (jeton de restauration au coffre), `crates/nyris-app/src/settings_window/computer.rs` (état du
portail, « Réinitialiser l'accord ») ; Test : `#[cfg(test)]`, `tests/portal.rs` (faux portail sur un bus privé, CI
Linux).

**Interfaces :**
- Consumes : aide Linux de J12j (`dispatch.rs`, raisons de refus de `nyris-runtime/src/computer/refused.rs`, fenêtre
  visée par AT-SPI) ; `Vault` (J14i : entrée `navigateur/portail-wayland`).
- Produces :
  - `portal.rs` : `pub(crate) async fn start(restore: Option<String>) -> Result<(PortalSession, Option<String> /*
    nouveau jeton */), PortalError>` : `org.freedesktop.portal.RemoteDesktop` par `zbus` : `CreateSession`,
    `SelectDevices` (clavier et pointeur, `persist_mode` 2, `restore_token`), `Start` (le système montre son
    dialogue une fois), `ConnectToEIS` (version ≥ 2) → descripteur ; portail absent ou sans `ConnectToEIS` →
    `PortalError::Unavailable` ; refus de l'utilisateur → `Denied` ;
  - `ei.rs` : client `reis` : appareils pointeur absolu, bouton, défilement, clavier ; `pub(crate) fn text_to_keys(text,
    keymap) -> Result<Vec<Key>, char>` (pur : par la table xkb que l'EIS donne ; un caractère hors table → refus
    « caractère non disponible dans la disposition du clavier ») ;
  - `wayland.rs` : sous Wayland, `click`, `type`, `scroll`, `drag`, `hotkey` passent par `ei.rs` après la vérification
    de J12j (fenêtre visée active, validations) ; sans portail, la raison reste « Wayland : saisie non prise en charge
    par ce compositeur » ;
  - démon : le jeton rendu par l'aide est rangé au coffre (`navigateur/portail-wayland`), jamais dans un fichier ni un
    journal ; `ComputerPortalReset` (local) l'efface et ferme la session ; champ `portal` dans l'état ;
  - page Computer use : « Portail Wayland : accordé / non accordé / indisponible » et « Réinitialiser l'accord ».
- [ ] **Step 0 :** licence et version de `reis` ; versions du portail (`ConnectToEIS`) sur GNOME et KDE récents, notées
  au rapport.
- [ ] **Step 1 : tests rouges** : `text_to_keys_azerty_us` (tables d'exemple) ; `portal_unavailable_reason`
  (faux portail sans `ConnectToEIS`) ; `portal_denied` ; `restore_token_to_vault` (jeton jamais dans un fichier du
  `NYRIS_HOME`, ni dans le journal) ; `portal_reset_clears_token` ; `inputs_refused_when_target_not_focused`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon -- --test-threads=3 text_to_keys
  portal_ restore_token inputs_refused` → FAIL (tests de bus en CI Linux).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : saisie sous Wayland par le portail et libei ».

### Task 10 : bout en bout, grille UX et accessibilité de J14h, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/{browser_import.rs,shares.rs,notebook.rs}`, `docs/ux-pass.md` (lignes
des écrans de J14q), `docs/features.md`, `THIRD_PARTY_NOTICES.md` (`zeromq`, `reis`, régénéré par l'outil de J14a
T11), `crates/nyris-cli/guides/nyris-cli/{browser.md,skills.md}` ; Test : les tests de bout en bout.

**Interfaces :**
- Consumes : tout le plan ; grille de J14h T1.
- Produces : tests de bout en bout ; lignes de `docs/ux-pass.md` ; lignes cochées.
- [ ] **Step 1 : tests** : `browser_import_e2e` (fixture macOS et Linux chiffrée → faux Chrome reçoit cookies ;
  historique écrit ; rapport) ; `share_e2e` (skill → aperçu → publication → liste → installation sur un second
  `NYRIS_HOME` → retrait) ; `notebook_e2e` (faux noyau, trois cellules) ; `capability_gates_j14q` (sans
  `browser.import.v1` ni `shares.v1` : pages masquées, CLI refusée avec la phrase de J8a).
- [ ] **Step 2 :** grille de J14h sur l'assistant d'import, la page Mots de passe, le bandeau d'offre, la barre du
  noyau, le dialogue de partage, la page Artefacts et l'état du portail : états vides, chargement, erreur, clavier,
  rôles, contraste ; une ligne par écran dans `docs/ux-pass.md`.
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace
  ; clippy Windows du démon.
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous, lignes retrouvées par leur texte) ; publication RC (spec §7).
- [ ] **Step 5 :** commit « navigateur, carnets, partages, Wayland : bout en bout et features.md ».

## `docs/features.md` : lignes de J14q

| Ligne (texte) | Tâche | Après J14q |
|---|---|---|
| 428 « Share skills behind an unlisted link » `[cloud]` | T7 | `[x]` (« gist secret de `gh`, sans service ») |
| 454 `skills … share … install` (parties `share` et installation depuis un lien) | T7, T8 | `[x]` |
| 455 `artifacts share|update|unshare|list|delete` `[cloud]` | T7, T8 | `[x]` (« gists secrets ; `update` = republier ») |
| 491 commandes cachées du navigateur (partie `cookie import|refresh|sources`) | T4 | `[x]` si J12 a fait le reste, sinon partie notée |
| 516 carnets Jupyter avec noyaux Python et détection d'environnement | T6 | `[x]` |
| 697 `share.onorca.dev artifacts` `[cloud]` | T7 | `[x]` (« remplacé par les gists secrets ») |
| 709 import des cookies de Chrome, Edge, Vivaldi (partie import) | T2–T4 | `[x]` (profils, identité et clés USB : J12) |
| 710 import de l'historique et des extensions | T4 | `[x]` (« extensions réinstallées depuis le Web Store ») |
| 711 gestionnaire de mots de passe | T5 | `[x]` |
| 712 DPAPI pour l'import des cookies | T3 | `[x]` (« cookies `v20` liés à l'application : non lisibles, dit ») |
| 718 « Share browser page as artifact » `[cloud]` | T7 | `[x]` (« instantané HTML en gist secret ») |
| 720, 727 computer use (partie Wayland) | T9 | `[x]` |
| 760 artefacts publics (partie artefacts) | T7 | partie notée ; le partage d'un bot : J14r |

> **Amendement (pré-vol J14, C17)** : ligne 730 (Windows : binaire de hooks, lanceur de la CLI, notifications,
> registre, DPAPI/ACL) : J14q, dernier de J14a T5, J14i T8 (ACL), J14j T3 et J14q T3, la passe à `[x]` avec les quatre
> notes.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `ShareKind::BOT` : paquet du dossier d'un bot sans mémoire privée ni secrets | J14r |
| Partage d'un bot et installation depuis le téléphone (mêmes requêtes, portées CONTROL et HUMAN_GESTURE) | J14u, J14v |
| Entrée « Partages » du client web | J14z |
| Pages « Partager » et « Mots de passe » dans la documentation | J14w |
| Chaînes de J14q dans les neuf autres langues | J14y |

## Self-review

- **Couverture de la spec** : §5.24 point par point → import et profil fermé (T2–T4), DPAPI et `app_bound` (T3),
  historique et extensions (T4), CLI `cookie` (T4), mots de passe, invite, remplissage, CSV et Chromium, jamais pour un
  agent (T5), noyaux, `kernelspec`, environnements, sorties dans J12e (T6), gists, détecteur, geste, lien copié,
  retrait, page Artefacts, installation (T7, T8), Wayland, portail, jeton au coffre, raison sans portail (T9). §5.30
  (T1), §5.29 (T4, T7, T8), §6 `share_gist` (T7).
- **Gestes humains** : import, `refresh`, opérations de mot de passe, remplissage, publication, retrait, installation :
  tous testés depuis un terminal marqué (3) ou un lien sans preuve.
- **Types** : `ShareKind`, `SharePreviewResult.digest` → `SharePublish.digest` (T1 → T7) ; `PasswordOp` (T1 → T5) ;
  `KernelSession` (T6) ; `Pack`, `Manifest` (T7 → T8, puis J14r).
- **Numéros** : 14 requêtes, 6 réponses, 2 événements, 3 champs, migration `0026` : dans le bloc, aucune extension.
