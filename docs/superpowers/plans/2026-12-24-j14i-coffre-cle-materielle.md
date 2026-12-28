# J14i — Coffre de secrets et clé matérielle : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J14i (9 tâches) part de `j3-projets` **après la fusion de J14a**, sur le second agent, en parallèle de
la chaîne **J14b → … → J14h**. Il fusionne entre deux plans de la chaîne. Le second fusionné garde les lignes des deux
(liste de la table de J14a, qui nomme J14i). Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** les secrets de Nyris vivent dans le trousseau du système. Aucune requête du protocole ne rend une valeur.
- Une référence `vault:<nom>` remplace une variable d'environnement dans les sources de J8, J10, J11 et J13.
- Le démon donne le secret au seul enfant qui en a besoin : à `curl` par son entrée standard, au serveur MCP ou à
  l'agent par son environnement, comme le dit la page Secrets.
- La clé de machine de J11 devient une clé matérielle non copiable hors de la machine. Ce sera le Secure Enclave non
  permanent sous macOS, ou CNG P-256 sous Windows ; Linux garde le fichier 0600.
- La clé du lien est chiffrée au repos par une clé du coffre.
- Les anciennes clés en fichiers sont migrées, avec un avis unique.
- Sous Windows, les droits du dossier d'installation sont vérifiés et réparables.

**Architecture :**
- **Démon** (`crates/nyris-daemon/src/vault/`) :
  - `mod.rs` (requêtes, cache) et `store.rs` (magasin `keyring` injecté) ;
  - `refs.rs` (résolution de `vault:<nom>`) et `curl_stdin.rs` (configuration `-K -`) ;
  - `hwkey/{mod.rs,macos.rs,windows.rs,file.rs}` (clé de machine : `Signer` de J11a2) ;
  - `migrate.rs` (clés en fichiers → coffre, enclave ou CNG ; rotation chez les pairs) ;
  - `acl.rs` (Windows).
- **App** : `crates/nyris-app/src/settings_window/secrets.rs` (page Secrets, saisie masquée).
- **CLI** : `crates/nyris-cli/src/vault.rs`.
- **Contrat** : `proto/nyris/v1/vault.proto`, créé ici (sections `// J14i`, puis `// J14l` pour J14l), importé par
  `daemon.proto`.

**Tech Stack :** Rust 1.100.1.
- **Crate neuf nommé par la spec §3** : `keyring` 4.x, feature `v1`, « MIT OR Apache-2.0 ». Sous macOS il passe par
  `apple-native-keyring-store` (trousseau fichier) ; sous Windows par `windows-native-keyring-store` (Gestionnaire
  d'identifiants) ; sous Linux par `zbus-secret-service-keyring-store` (Secret Service en pur Rust par `zbus`).
  `keyring-core` vient avec.
- **Déjà au lock** : `zeroize` 1.9.2, `ring` (P-256, AES-256-GCM), `security-framework` 3.7.0 (Secure Enclave, à
  vérifier), `windows` (NCrypt), `zbus`.
- **Interdits** : `tss-esapi` et toute bibliothèque TPM liée au lien (spec §3, contrôle du constructeur, question 6).
  Aucun autre crate.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.8 entière, §3 (crates), §5.29 (`nyris vault`), §5.30 (`vault_entries`, `key_hw`, `key_ref`), §5.31
  (`vault.proto`), §5.32 (cache de 60 s), §5.13 (valeurs du coffre dans `scrub`) ;
- §6 : `vault_never_returns`, `vault_curl_stdin`, magasin d'essai de `keyring-core` ;
- §7 J14i ; §8.1 l. 815–817 ; §8.2 J11 (clés en fichiers → coffre et clé matérielle ; TPM sous Linux coupé, §8.5) ;
- §9.

Contrôle du constructeur : `.superpowers/sdd/j14-spec-builder-check.md`, question 6 (Secure Enclave hors d'atteinte du
démon copié, ce que le matériel protège, Windows Hello, TPM sous Linux).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
`src/main/macos-keychain/`, `src/main/linux-secret-service/` (idées : service, nommage, absence de trousseau),
`src/renderer/src/components/settings/` (avis de chiffrement hérité, droits du dossier). Documentation de `keyring-rs`
pour l'API. Aucun code GPL n'est lu.

**Écart avec la spec §7 :**
- **`curl` par stdin avancé de T8 à T3.** Une source de tickets de J10 qui prend une référence `vault:` à T3 en a
  besoin tout de suite : sans lui, la valeur passerait par l'environnement, ce qui est interdit. T8 garde l'ACL de
  Windows, la phrase de garantie et une relecture adverse du chemin de `curl`.
- **Le démon garde le blob** de la clé du Secure Enclave. La spec dit « l'app ». C'est le démon qui signe les tunnels
  de J11a2 : si seule l'app tenait le blob, les tunnels tomberaient dès qu'elle est fermée.
- **`devices.key_ref` n'est pas créée.** Un appareil distant ne nous donne pas de référence de clé, seulement
  `key_hw`. `remote_hosts` reçoit `key_hw` et `key_ref` : `key_ref` est la clé de **cette** machine enregistrée chez
  l'hôte. Elle sert à suivre la rotation de T7.
- **Rotation de la clé de machine chez les pairs (T7).** Une clé de l'enclave ou du TPM ne s'importe pas : c'est une
  clé neuve. Chaque hôte où la machine est appairée reçoit `DeviceKeyRotate`, signé par l'ancienne et la nouvelle clé.
  L'ancienne clé reste au coffre tant qu'un hôte ne l'a pas reçue.
- **Page Secrets avant J14c.** Si J14c n'est pas fusionné, la page entre dans la fenêtre Réglages existante comme une
  section ; le recensement de J14c T1 la reprend. S'il l'est, elle prend `PageId::Secrets`.

## Numéros (bloc de J14i dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 678 `vault_set` (LOCAL_ONLY + app locale, genre effectif de J8a + geste humain local), 679 `vault_delete` (LOCAL_ONLY + geste humain local), 680 `vault_list` (READ), 681 `vault_test` (LOCAL_ONLY), 682 `vault_prompt` (LOCAL_ONLY), 683 `hw_key_status` (READ), 684 `install_acl` (LOCAL_ONLY ; `repair` + geste humain local), 685 `device_key_rotate` (READ ; bras : sa propre ligne et deux signatures) | — |
| `Response` | 323 `vault_list`, 324 `vault_test`, 325 `hw_key_status`, 326 `install_acl` | — |
| `Event` | 130 `vault_changed` | — |
| `AppCommand` | 39 `app_vault_prompt` | — |
| Champs ajoutés (J0–J13) | 480 `key_hw` du message de demande d'appairage (J11a2), 481 `key_hw` du message `Device` (J11a1), noms relevés au Step 0 | 482…489 |
| Migration | `0022_vault.sql` | — |

Capacité : `vault.v1` (`CAP_VAULT`, avec un état `unavailable`). Codes (sortie 1) : `vault_unavailable`,
`vault_locked`, `vault_app_only`, `vault_not_found`, `vault_name_invalid`, `vault_value_too_large`,
`vault_test_unsupported`, `hw_key_unavailable`, `acl_repair_failed`, `key_rotate_refused`. Ils s'ajoutent à la liste
de J14a (amendement porté par ce commit de plan).

## Global Constraints

Toutes celles de J14a. En plus, **contraintes liantes du coordinateur**, mot pour mot :
- « **aucune requête ne rend jamais une valeur** » ;
- « **les secrets vont à `curl` par stdin** » ;
- « **un coffre par machine** » ;
- « **une clé non permanente du Secure Enclave dans les deux chemins** » ;
- « **pas de `tss-esapi`** ».

Et en plus :
- **Une valeur ne sort jamais du démon autrement que vers son enfant.**
  - Ni réponse, ni événement, ni journal, ni trace, ni erreur, ni base, ni fichier en clair : la base ne garde que les
    noms.
  - `VaultSet` est déclaré `skip_debug` dans la génération `prost`. Son `Debug` écrit à la main imprime
    `value: <secret>`.
  - Après l'écriture, la valeur est effacée (`zeroize`), et le tampon de la trame aussi.
- **Une valeur ne traverse jamais le lien de J11.**
  - `VaultSet` est `SCOPE_LOCAL_ONLY`. Son bras exige en plus :
    - le **genre effectif** `Desktop` calculé par J8a T4 (pid au socket, ascendance, `classify`), jamais le seul
      `Hello`. Un `Hello` de bureau venu d'un terminal hébergé ou d'un descendant d'agent est rabaissé à `Cli`
      (`desktop_hello_from_pty_is_cli`) ;
    - et `confirm::human_gesture` sur la connexion locale ;
    - sinon `vault_app_only`.
  - La CLI n'écrit jamais de secret : `nyris vault set` ouvre la saisie dans l'app.
  - Limite dite sur la page : un code local du même utilisateur peut se présenter comme l'app. La promesse du §5.8 ne
    couvre pas un code local.
- **Le trousseau bloque et peut ouvrir une invite.** Il le fait au chemin B après une mise à jour, ou quand le Secret
  Service est verrouillé sous SSH.
  - Chaque appel passe par `spawn_blocking`, avec 10 s au plus. Un délai dépassé donne `vault_locked` : « Le trousseau
    ne répond pas : déverrouillez-le ».
  - Aucun appel au trousseau dans le chemin de démarrage du démon.
- **Magasin injecté.** `Vault` reçoit son magasin. Les tests passent le magasin d'essai de `keyring-core` (`mock`, nom
  vérifié au Step 0 de T2) et n'appellent jamais `set_default_store`, parce que les tests tournent avec
  `--test-threads=3`.
  - Les essais contre le vrai trousseau sont `#[ignore]`, gardés par `NYRIS_VAULT_REAL_TESTS=1`, et ne tournent qu'en
    CI.
  - **Le trousseau du propriétaire n'est jamais touché par un implémenteur.** Aucun implémenteur ne lit
    `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un trousseau ou un identifiant de sa
    machine.
- **Cache** : 60 s au plus dans le démon, en `Zeroizing`, effacé à la mise en veille (crochet existant relevé au Step 0
  de T2, sinon rapporté à J14t) et à l'arrêt.
- **`Hello` ou un pair ne choisit pas la clé** : `DeviceKeyRotate` n'agit que sur la ligne `devices` de la session qui
  l'envoie. Les deux signatures, ancienne et nouvelle clé, sont exigées.
- **Textes d'interface** en français, accent unique `#e0a458`, direction « Atelier ». La valeur n'est jamais montrée,
  pas même masquée.

## Review Focus

1. **Une valeur qui revient par le protocole.** Toutes les réponses et tous les événements sont parcourus par
   réflexion `prost` sur une base semée de valeurs connues : aucune n'apparaît. Un `VaultSet` journalisé en `Debug`
   montre `<secret>`. → T1 (`vault_set_debug_redacted`), T9 (`vault_never_returns`).
2. **Une valeur qui passe par l'environnement ou l'argv d'un `curl`.** Faux `curl` qui écrit son argv, son
   environnement et son stdin : la valeur n'est que dans le stdin, avec ou sans corps ; un corps binaire passe par un
   fichier 0600 supprimé ensuite. → T3 (`vault_curl_stdin`, `vault_curl_body_and_secret`), T8 (relecture adverse).
3. **Un `VaultSet` venu d'ailleurs que l'app locale.** Lien (machine de bureau liée), CLI d'un agent, CLI d'un humain,
   `Hello` de bureau envoyé depuis un terminal marqué : refusés (`local_only`, `vault_app_only`). → T1 (`vault_set_scope`), T4 (`vault_set_cli_opens_app`).
4. **Une rotation de clé de machine qui ouvre une porte.** `DeviceKeyRotate` sur une autre ligne que la sienne, sans la
   signature de l'ancienne clé, ou rejoué : refusé ; un hôte injoignable garde l'ancienne clé jusqu'à sa rotation. → T7
   (`key_rotate_own_row_only`, `key_rotate_needs_both_signatures`, `old_key_kept_until_all_rotated`).
5. **Une migration qui perd une clé.** Coupure au milieu de la migration de `host.key` : au relancement, soit
   l'ancienne, soit la nouvelle forme est lue, jamais aucune ; fichier écrasé puis supprimé seulement après relecture de
   la nouvelle forme. → T7 (`migration_crash_safe`, `migration_notice_once`).

---

### Task 1 : contrat `vault.proto`, capacité `vault.v1`, migration `0022_vault.sql`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14i T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14i' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C4)** : la liste `skip_debug` de `build.rs` est partagée : J14l (705), J14n (714), J14o
> (736) et J14p (750) y ajoutent leurs messages porteurs de valeur, et réutilisent la garde de `VaultSet`, exposée ici
> sous le nom `vault::require_local_app(conn)`.

**Files :** Create `proto/nyris/v1/vault.proto`, `crates/nyris-daemon/migrations/0022_vault.sql` (dossier relevé au
Step 0), `crates/nyris-daemon/src/vault/mod.rs` ; Modify `proto/nyris/v1/{daemon.proto,cli.proto,link.proto}`,
`crates/nyris-protocol/build.rs` (`skip_debug` de `VaultSet`), `crates/nyris-protocol/src/lib.rs` (`Debug` écrit à la
main), `crates/nyris-daemon/src/{server.rs,db.rs}`, `crates/nyris-cli/src/output.rs` ; Test : tests de
`nyris-protocol`, `#[cfg(test)]` de `db.rs`.

**Interfaces :**
- Consumes : la table de J14a ; `(nyris.scope)` (J11a1) ; `MIGRATIONS` ; tables `devices` (J11a1), `remote_hosts`
  (`0016_link.sql`), sources de tickets (J10a) et connecteurs tenus en variable (J13f).
- Produces :
  - `vault.proto` (`package nyris.v1` ; en-tête : capacité `vault.v1`, promesse « aucune requête ne rend une valeur »,
    règle « créateur 1–19, J14l `20 + 10 × 11` = 130–139 »), section `// J14i` :
    - `enum VaultKind { VAULT_KIND_UNSPECIFIED = 0; TOKEN = 1; OAUTH = 2; PASSWORD = 3; API_KEY = 4; KEY = 5; }` ;
    - `enum VaultState { VAULT_STATE_UNSPECIFIED = 0; AVAILABLE = 1; UNAVAILABLE = 2; LOCKED = 3; }` ;
    - `VaultEntry { string name = 1; VaultKind kind = 2; string owner = 3; int64 created_at_ms = 4; int64
      last_used_at_ms = 5; int64 rotate_after_ms = 6; bool present = 7; }` (`present` : la valeur existe encore au
      trousseau ; jamais la valeur) ;
    - `VaultSet { string name = 1; bytes value = 2; VaultKind kind = 3; string owner = 4; }` ;
    - `VaultDelete { string name = 1; }`, `VaultList {}`, `VaultTest { string name = 1; }`, `VaultPrompt { string name =
      1; VaultKind kind = 2; string owner = 3; }` ;
    - `VaultListResult { VaultState state = 1; string reason = 2; repeated VaultEntry entries = 3; string backend =
      4; }` (`backend` : `macos-keychain`, `windows-credential-manager`, `secret-service`) ;
    - `VaultTestResult { bool tested = 1; bool ok = 2; string message = 3; }` ;
    - `HwKeyStatus {}` → `HwKeyStatusResult { string kind = 1; bool hardware = 2; string detail = 3; uint32
      hosts_pending_rotation = 4; }` (`kind` : `secure-enclave`, `cng-tpm`, `cng-software`, `file`) ;
    - `InstallAcl { bool repair = 1; }` → `InstallAclResult { repeated AclFinding findings = 1; bool repaired = 2; }`,
      `AclFinding { string path = 1; string principal = 2; string right = 3; }` ;
    - `DeviceKeyRotate { bytes new_public_key = 1; bytes sig_old = 2; bytes sig_new = 3; bool key_hw = 4; int64
      issued_at_ms = 5; }` (les deux signatures couvrent `"nyris-key-rotate/v1" ‖ device_id ‖ new_public_key ‖
      issued_at_ms`) ;
    - `VaultChanged { string name = 1; bool removed = 2; }` ;
  - `daemon.proto` : `import "nyris/v1/vault.proto";` ; variantes 678…685, 323…326, 130 avec les portées du tableau ;
  - `cli.proto` : `AppVaultPrompt { string name = 1; VaultKind kind = 2; string owner = 3; }` (39) ;
  - champs 480 et 481 : `bool key_hw` sur le message de demande d'appairage et sur `Device` ;
  - `build.rs` : `config.skip_debug(["nyris.v1.VaultSet"])` ; `impl Debug for VaultSet` (nom, genre, propriétaire,
    `value: <secret>`) ;
  - `0022_vault.sql` :
    - `CREATE TABLE vault_entries (name TEXT PRIMARY KEY CHECK (length(name) BETWEEN 1 AND 128), kind TEXT NOT NULL
      CHECK (kind IN ('token','oauth','password','api_key','key')), owner TEXT NOT NULL, created_at_ms INTEGER NOT
      NULL, last_used_at_ms INTEGER, rotate_after_ms INTEGER);` ;
    - `ALTER TABLE devices ADD COLUMN key_hw INTEGER NOT NULL DEFAULT 0;` ;
    - `ALTER TABLE remote_hosts ADD COLUMN key_hw INTEGER NOT NULL DEFAULT 0;` ;
    - `ALTER TABLE remote_hosts ADD COLUMN key_ref TEXT;` ;
    - `ALTER TABLE <sources de tickets de J10a> ADD COLUMN vault_ref TEXT;` (le `CHECK` de `token_env` reste ;
      `token_env` garde le nom de la variable que `curl` lit, et `vault_ref` non vide dit d'où vient la valeur) ;
    - même colonne pour la table des connecteurs tenus en variable de J13f ;
  - `server.rs` : `CAP_VAULT = "vault.v1"` ; 678…685 rendent `capability_missing` jusqu'à leur tâche ;
  - `output.rs` : les dix codes → 1.
- [ ] **Step 0 :**
  - numéros 678…685, 323…326, 130, `AppCommand` 39 et champs 480…489 libres ; `0022` libre ;
  - noms réels de la table des sources de tickets (J10a : `token_env … CHECK (token_env GLOB '[A-Z_]*')`) et de la
    table des connecteurs de J13f (`grep -n "CREATE TABLE" docs/superpowers/plans/2026-12-24-j13f-*.md`) ;
  - nom du message de demande d'appairage (J11a2) et de `Device` (J11a1) ;
  - **journalisation des requêtes** : `grep -n '{:?}\|?req\|?request' crates/nyris-daemon/src/server.rs` ; tout site
    qui imprime une requête entière passe par le `Debug` écrit à la main.
- [ ] **Step 1 : tests rouges** :
  - `sensitive_requests_classified` (678, 679, 681, 682, 684 → LOCAL_ONLY ; 680, 683 → READ ; 685 → READ) ;
  - `every_request_has_explicit_scope` ;
  - `vault_set_debug_redacted` (`format!("{:?}", VaultSet { value: b"hunter2…" })` ne contient pas la valeur) ;
  - `migration_0022_applies` (base de J14a ou plus récente → tables et colonnes ; `vault_entries.kind = 'x'` refusé) ;
  - `vault_set_scope` (lien → `local_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  scope vault_set_debug migration_0022 vault_set_scope` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon
  (`nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`).
- [ ] **Step 5 :** commit « coffre : contrat vault.proto, capacité vault.v1, migration 0022 ».

### Task 2 : coffre par `keyring` (trois OS), état `unavailable`

> **Amendement (pré-vol J14, C3)** : la convention gagne `connecteur/` (J14r), `voix/` (J14s) et `notify/apns/`
> (J14v). `vault::names::is_internal(name)` est vrai pour les préfixes `nyris.`, `forge/`, `proxy/`, `navigateur/`,
> `connecteur/`, `voix/`, `notify/` et pour toute ligne dont `owner` vaut `"nyris"` (valeur posée par chaque écriture
> interne du démon). `VaultSet` sous un nom interne n'est admis qu'en réponse à un `AppVaultPrompt` en attente, ouvert
> par le démon pour ce nom exact (10 min) ; sinon `vault_name_invalid`. `agent/`, `chat/` et `projet/` restent des
> noms de l'utilisateur. Test : `vault_set_internal_needs_prompt`.

**Files :** Create `crates/nyris-daemon/src/vault/store.rs` ; Modify `crates/nyris-daemon/{Cargo.toml,src/vault/
mod.rs,src/server.rs,src/main.rs}`, `Cargo.toml` racine (`keyring` au `[workspace.dependencies]`),
`crates/nyris-daemon/src/diagnostics/mod.rs` (J14e, si fusionné : `known_values`), `crates/nyris-daemon/src/outbound/
filter.rs` (J13a : valeurs du cache) ; Test : `#[cfg(test)]` de `store.rs` et `mod.rs`, `tests/vault.rs`.

**Interfaces :**
- Consumes : `keyring` 4.x (`v1`) et `keyring-core` ; `Filter::build` (J13a) ; `ScrubCtx` (J14e) ; crochet de mise en
  veille (relevé au Step 0).
- Produces :
  - `store.rs` :
    - `pub(crate) struct Vault { store: Arc<…magasin de keyring-core…>, cache: Mutex<HashMap<String, (Instant,
      Zeroizing<String>)>>, state: VaultState }` ;
    - `pub(crate) fn platform() -> Result<Vault, Unavailable>` : magasin de la plateforme, construit une fois et
      **après** la poignée de main ; Linux sans Secret Service joignable sur le bus de session, ou démon géré lancé
      par SSH sans session graphique → `Unavailable { reason }` ;
    - `pub(crate) fn with_store(store) -> Vault` (tests) ;
    - `pub(crate) async fn set(&self, name, value: Zeroizing<Vec<u8>>, kind, owner)` : nom `[A-Za-z0-9._@:/-]{1,128}`, sans `/` au
      début ni à la fin, sans `//` ni segment `.` ou `..`, sinon `vault_name_invalid`. **Convention de nommage**
      (amendement du 2026-12-25, pour les plans de parité) : préfixes `projet/<id>/` (J14o), `forge/<genre>/<hôte>/<utilisateur>` (J14n),
      `agent/<agent>/` et `chat/<id>/` (J14l), `proxy/` (J14p), `navigateur/` (J14q) ; noms internes `nyris.link.*`
      (T7) ; un nom sans préfixe est un secret de l'utilisateur ; Windows : plus de 2 560 octets → `vault_value_too_large` (« Le Gestionnaire
      d'identifiants de Windows limite une valeur à 2 560 octets ») ; service `dev.nyris.app` pour le profil par défaut et `dev.nyris.app.<profil>` pour un profil nommé (J14p : deux
      profils ne partagent jamais une entrée), compte `<nom>` ; ligne
      `vault_entries` ; `VaultChanged` ;
    - `pub(crate) async fn read(&self, name) -> Result<Zeroizing<String>, v1::Error>` (**interne**, jamais servi :
      cache 60 s, `last_used_at_ms` mis à jour) ;
    - `pub(crate) async fn delete(&self, name)` ; `pub(crate) fn list(&self) -> VaultListResult` (base + `present`
      vérifié par entrée, sans lire la valeur quand le magasin le permet, sinon `present` non vérifié) ;
    - `pub(crate) fn cached_values(&self) -> Vec<Zeroizing<String>>` (pour `Filter` et `ScrubCtx`, sans lecture du
      trousseau) ; `pub(crate) fn wipe_cache(&self)` (mise en veille, arrêt) ;
    - chaque appel au magasin : `spawn_blocking` et 10 s au plus, sinon `vault_locked` ;
  - `mod.rs` : `VaultSet` (connexion locale, genre effectif `Desktop` de J8a T4 et `human_gesture`, sinon
    `vault_app_only` ; état `UNAVAILABLE` →
    `vault_unavailable` avec « Aucun trousseau sur cette machine : posez la variable dans le profil de votre shell »),
    `VaultDelete` (geste humain local, sinon `confirmation_required`), `VaultList` servis ; jamais de fichier en clair
    en repli.
- [ ] **Step 0 :**
  - version de `keyring` 4.x et licences de `keyring`, `keyring-core` et des trois magasins ; `cargo deny` ou la liste
    de J14a T11 les admet ;
  - nom du magasin d'essai de `keyring-core` (`mock` ou `sample`) et façon de construire une entrée sur un magasin
    donné **sans** `set_default_store` ;
  - comportement du magasin Secret Service sans bus de session : erreur rapide ou attente ; le délai de 10 s couvre
    l'attente ;
  - le démon géré de J11i, lancé par SSH, n'ouvre pas le trousseau de session : `unavailable` attendu, à vérifier en CI
    Linux par un démon lancé sans `DBUS_SESSION_BUS_ADDRESS` ;
  - crochet de mise en veille existant (`grep -rn "sleep\|NSWorkspaceWillSleep\|PrepareForSleep" crates/`).
- [ ] **Step 1 : tests rouges** (magasin d'essai) : `vault_set_read_delete` ; `vault_name_rules` (préfixes admis, `forge/jira/h:8080/user@x.com` admis, `a//b`, `/a`, `a/../b`, 129 signes refusés) ;
  `vault_service_per_profile` ;
  `vault_value_limit_windows` (règle pure, toutes plateformes) ; `vault_cache_expires` (horloge de `tokio`
  `test-util`) ; `vault_cache_wiped` ; `vault_unavailable_refuses_set` (magasin absent → `vault_unavailable` et la
  phrase) ; `vault_locked_timeout` (magasin d'essai qui bloque 11 s → `vault_locked`) ; `vault_app_only` (connexion
  locale `CLIENT_KIND_CLI` → refus ; `Hello` `CLIENT_KIND_DESKTOP` envoyé depuis le pid d'un terminal marqué → refus)
  ; `vault_delete_needs_human` ; `vault_values_feed_filter` ; essais réels
  `#[ignore]` : `vault_real_roundtrip` (CI seulement, `NYRIS_VAULT_REAL_TESTS=1`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 vault_` → FAIL.
- [ ] **Step 3 :** implémenter ; job CI `vault-real` (macOS, Windows, Ubuntu avec `gnome-keyring` déverrouillé dans un
  bus de session de test).
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « coffre : magasin keyring injecté, cache, état unavailable ».

### Task 3 : références `vault:` dans les sources de J8, J10, J11, J13 ; environnement du seul enfant ; `curl` par stdin

> **Amendement (pré-vol J14, C3)** : `refs::resolve` est la seule porte des résolutions venues d'une configuration
> (sources de tickets de J10e, définitions et `check` de J8d, variables de J11 et J13f, puis J14k T11, J14l T2, J14p
> T8) : un nom interne (`vault::names::is_internal`) répond `vault_not_found`, exactement comme un nom absent. Test :
> `internal_name_never_resolves` (chaque préfixe, `owner = "nyris"`, chaque site).

**Files :** Create `crates/nyris-daemon/src/vault/{refs.rs,curl_stdin.rs}` ; Modify `crates/nyris-daemon/src/net/
curl.rs` (J12h), `crates/nyris-daemon/src/trackers/` (J10e), `crates/nyris-daemon/src/mcp/check.rs` (J8d), les sites de
J11 et de J13f relevés au Step 0, `crates/nyris-runtime/src/mcp.rs` (référence dans la définition neutre) ; Test :
`#[cfg(test)]` des deux fichiers créés, `tests/vault.rs` avec un faux `curl`.

**Interfaces :**
- Consumes : `Vault::read` (T2) ; `net/curl.rs` (`args`, `env`, `call`) ; `strip_token_envs` (J10e) ; `secret_env_names`
  (J13f) ; `nyris-fake-tracker` (J10e).
- Produces :
  - `refs.rs` :
    - `pub enum SecretRef { Env(String), Vault(String) }` ; `pub fn parse_ref(s: &str) -> Option<SecretRef>` (pur :
      `vault:<nom>` ou nom de variable `[A-Z_][A-Z0-9_]*`) ;
    - `pub(crate) async fn resolve(state, r: &SecretRef, login_env) -> Result<Zeroizing<String>, v1::Error>` ; absent
      → l'erreur du site (`tracker_env_missing` pour une variable, `vault_not_found` pour le coffre) ;
  - `curl_stdin.rs` :
    - `pub fn config_quote(s: &str) -> String` (pur : guillemets de la syntaxe de configuration de `curl`, échappement
      de `\\`, `"`, `\t`, `\n`, `\r`, `\v`) ;
    - `pub fn stdin_config(var: &str, value: &str, body: Option<&Body>) -> Zeroizing<String>` (pur) : `variable =
      "<VAR>=<valeur citée>"`, puis `data-binary = "<corps cité>"` pour un corps texte de 1 Mio au plus, ou `data-binary
      = "@<fichier>"` pour un corps binaire ou plus gros ;
  - `net/curl.rs` : `Call.token_env` devient `Call.secret: SecretRef` ; pour `SecretRef::Vault` :
    - argv : `-K -` à la place de `--variable %<VAR>` et de `--data-binary @-`, puis `--expand-header` /
      `--expand-user` inchangés (ils ne portent que `{{<VAR>}}`) ;
    - stdin : `stdin_config` ;
    - environnement : `env()` sans la variable ;
    - corps binaire : fichier temporaire 0600 dans `<NYRIS_HOME>/tmp/`, supprimé après la sortie de `curl`, même en
      erreur ;
    - `SecretRef::Env` garde le chemin de J10e tel quel ;
  - sources de tickets (J10e) : `vault_ref` non vide → `SecretRef::Vault` ;
  - MCP (J8d) : la définition neutre de Nyris accepte `vault:<nom>` pour une variable. Claude et Codex lancent
    eux-mêmes leurs serveurs MCP : leurs fichiers gardent donc la forme de J8d, `${NOM}` ou `env_vars = ["NOM"]`.
    Jamais `vault:x` littéral, qui casserait le serveur, et jamais la valeur.
    - La valeur n'atteint le serveur que par l'environnement de l'agent (J14l, variables par agent) ou par
      `nyris mcp exec` (J14p).
    - L'essai de `check` (J8d) la résout pour son seul enfant, par son environnement ;
  - J11 et J13f : chaque variable de secret relevée au Step 0 accepte `vault:<nom>` ;
  - les autres enfants ne reçoivent jamais la valeur. `strip_token_envs` et `secret_env_names` gagnent les noms des
    variables résolues depuis le coffre.
- [ ] **Step 0 :**
  - inventaire des sites qui prennent une variable de secret : `grep -rn "token_env\|_env\b\|env_name\|secret_env_names"
    crates/nyris-daemon/src` ; chaque site entre dans la liste de la tâche, au rapport ;
  - le `curl` de la CI accepte `variable = "NOM=valeur"` dans un fichier de configuration lu par `-K -` (8.3 ou plus
    récent) : essai sur `nyris-fake-tracker`.
- [ ] **Step 1 : tests rouges** :
  - `parse_ref_cases` ; `config_quote_cases` (guillemet, barre oblique inverse, saut de ligne, tabulation, UTF-8) ;
  - `vault_curl_stdin` : faux `curl` qui écrit son argv, son environnement et son stdin dans un fichier ; source de
    tickets en `vault:linear` ; la valeur n'apparaît que dans le stdin ;
  - `vault_curl_body_and_secret` (POST GraphQL avec corps : un seul stdin, configuration avec `variable` et
    `data-binary`) ;
  - `vault_curl_binary_body_tempfile` (fichier 0600 créé puis supprimé, aussi en erreur) ;
  - `vault_curl_roundtrip_real` (vrai `curl` contre `nyris-fake-tracker` : en-tête et corps reçus) ;
  - `env_ref_unchanged` (une source en variable passe comme en J10e) ; `mcp_vault_ref_written_as_ref` (le fichier de Claude de test contient `${NOM}`, ni `vault:`
    ni la valeur ; l'enfant de `check` reçoit la valeur) ;
  - `vault_value_not_in_other_children` (terminal lancé après une résolution : sa variable d'environnement absente).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -- --test-threads=3
  parse_ref config_quote vault_curl env_ref mcp_vault vault_value_not` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « coffre : références vault:, secret au seul enfant, curl par stdin ».

### Task 4 : page Secrets, CLI `vault`

**Files :** Create `crates/nyris-app/src/settings_window/secrets.rs`, `crates/nyris-cli/src/vault.rs` ; Modify
`crates/nyris-app/src/settings_window/{mod.rs,registry.rs}` (J14c, si fusionné), `crates/nyris-app/src/
{commands.rs,daemon_state.rs}`, `crates/nyris-cli/src/main.rs`, `crates/nyris-daemon/src/vault/mod.rs` (`VaultTest`,
`VaultPrompt`), `crates/nyris-daemon/src/lifecycle/uninstall.rs` (J14f, si fusionné : étape `vault`) ; Test :
`#[cfg(test)]` de `secrets.rs`, `TestAppContext`, `assert_cmd`.

**Interfaces :**
- Consumes : `VaultList`, `VaultSet`, `VaultDelete`, `VaultTest`, `VaultPrompt` ; `AppRelay::send` (J8a) ; essais des
  propriétaires (sources de tickets J10e, connecteurs J13f, forges : fonctions d'essai relevées au Step 0).
- Produces :
  - `secrets.rs` (page Réglages > Secrets) :
    - en tête, la phrase de garantie posée à T8 ;
    - liste : nom, genre, propriétaire, dernière utilisation, « Remplacer… », « Supprimer… », « Tester » ; jamais la
      valeur, pas même masquée ;
    - « Ajouter un secret… » et « Remplacer… » : saisie masquée (champ de gpui-kit en mode mot de passe), valeur
      tenue en `Zeroizing<String>`, champ vidé et historique d'annulation effacé à la fermeture ; « Enregistrer » →
      `VaultSet` ;
    - état `UNAVAILABLE` : la phrase « Aucun trousseau sur cette machine : posez la variable dans le profil de votre
      shell » et aucun bouton d'écriture ; `LOCKED` : « Le trousseau est verrouillé » ;
  - `VaultTest` : le propriétaire fait un appel d'essai (source de tickets : son essai J10e ; connecteur : le sien) ;
    propriétaire sans essai → `vault_test_unsupported` ; réponse sans valeur ;
  - `VaultPrompt` : relaie `AppVaultPrompt` à l'app (`app_unavailable` si fermée) ; l'app ouvre la saisie masquée
    préremplie du nom ;
  - CLI `vault.rs` : `nyris vault list` (texte, JSON), `nyris vault rm <nom>` (geste humain : un agent sort avec 3),
    `nyris vault test <nom>`, `nyris vault set <nom> [--kind] [--owner]` (« Saisissez la valeur dans la fenêtre de
    Nyris » ; jamais de valeur lue sur stdin ni en argument) ;
  - J14f fusionné avant : l'étape `vault` du plan de désinstallation liste et retire les entrées de Nyris.
- [ ] **Step 0 :** J14c fusionné ou non (voir l'écart) ; mode mot de passe du champ de gpui-kit 1.0.0 (`grep -rn
  "masked\|password" ~/.cargo/registry/src/*/gpui-kit-1.0.0/src | head`) ; fonctions d'essai des propriétaires.
- [ ] **Step 1 : tests rouges** : `secrets_page_never_shows_value` (app : `VaultList` de test → aucun champ de valeur
  dans l'arbre de la vue) ; `secrets_page_unavailable_state` ; `secret_input_cleared_on_close` ; `vault_test_owner_call`
  ; `vault_test_unsupported` ; CLI : `vault_list_json`, `vault_rm_needs_human`, `vault_set_cli_opens_app` (faux client
  app → `AppVaultPrompt` reçu ; aucune valeur dans la requête), `vault_set_cli_no_stdin_value`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -p nyris-cli --
  --test-threads=3 secrets_page secret_input vault_test vault_list vault_rm vault_set_cli` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « coffre : page Secrets, CLI vault ».

### Task 5 : Secure Enclave non permanent (macOS, deux chemins)

**Files :** Create `crates/nyris-daemon/src/vault/hwkey/{mod.rs,macos.rs,file.rs}` ; Modify
`crates/nyris-daemon/Cargo.toml` (`security-framework` direct, version du lock) ; Test : `#[cfg(test)]` de `mod.rs` et
`file.rs` ; essais `#[ignore]` de `macos.rs`.

**Interfaces :**
- Consumes : `Signer` (J11a2 : `public_key`, `sign`) ; `MachineKey` et `machine_key(dir)` (J11a1 T5 :
  `link/client.key`, PKCS#8) ; `ring::signature::ECDSA_P256_SHA256_ASN1` (vérification).
- Produces :
  - `hwkey/mod.rs` :
    - `pub(crate) enum HwKey { SecureEnclave(macos::SeKey), Cng(windows::CngKey), File(MachineKey) }` ;
    - `impl Signer for HwKey` (signature DER ASN.1, comme `MachineKey`) ;
    - `pub(crate) fn load_or_create(dir: &Path) -> HwKey` : **par défaut `File`** (comportement de J11) ; macOS → essai
      `SecureEnclave`, repli `File` avec la raison dans `HwKeyStatus.detail` ; Windows → T6 ;
  - `macos.rs` (selon le Step 0) :
    - création d'une clé P-256 du Secure Enclave **non permanente** (`kSecAttrTokenIDSecureEnclave`,
      `kSecAttrIsPermanent = false`, aucun groupe d'accès, aucun droit `keychain-access-groups`) ;
    - le démon garde le blob opaque de l'enclave dans `link/client.se` (0600, version `0x01` ‖ blob ‖ publique) ;
    - rechargement depuis le blob ; signature `ecdsaSignatureMessageX962SHA256` ;
    - aucune politique d'autorisation : la clé reste **utilisable par tout processus de l'utilisateur sur la même
      machine**, et non copiable hors d'elle ;
  - `HwKeyStatus` servi (`kind`, `hardware`, `detail`).
- [ ] **Step 0 : vérification d'entrée** (spec §5.8, *à vérifier au début de J14i*) :
  - un binaire nu, sans profil d'approvisionnement, signé comme au chemin A (Developer ID, *hardened runtime*) et comme
    au chemin B (ad hoc) peut-il créer une clé non permanente de l'enclave ?
  - **voie depuis Rust** : `security-framework` 3.7 (`GenerateKeyOptions` avec le jeton Secure Enclave, `SecKey`), et
    le blob : attribut `toid` (`kSecAttrTokenOID`) lu par `SecKeyCopyAttributes`, puis rechargé par
    `SecKeyCreateWithData` avec le jeton de l'enclave. C'est ce que `dataRepresentation` de CryptoKit enveloppe. Si
    l'une des deux étapes n'a pas d'équivalent, **repli : fichier 0600** (le comportement de J11), dit au rapport et
    à la page ;
  - les machines virtuelles macOS de la CI n'ont pas d'enclave : les essais réels sont `#[ignore]` et
    `NYRIS_SE_REAL_TESTS=1`. **Action du propriétaire** : les lancer une fois sur son Mac, après une build de chaque
    chemin.
- [ ] **Step 1 : tests rouges** : `hwkey_file_default` (sans enclave → `File`, signature vérifiée par `ring`) ;
  `hwkey_signer_der` (signature de `HwKey` acceptée par `verify_p256` de J11a1) ; `se_blob_format` (en-tête, longueurs,
  version inconnue → erreur, jamais recréée en silence) ; `#[ignore]` `se_real_create_sign_reload`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 hwkey_ se_blob` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « clé de machine : Secure Enclave non permanent, repli fichier ».

### Task 6 : CNG P-256 et Windows Hello (algorithme vérifié d'abord)

**Files :** Create `crates/nyris-daemon/src/vault/hwkey/windows.rs` ; Modify `crates/nyris-daemon/Cargo.toml`
(features `windows` : `Win32_Security_Cryptography`, et `Security_Credentials` seulement si Hello est retenu) ; Test :
`#[cfg(all(test, windows))]` de `windows.rs` (CI Windows).

**Interfaces :**
- Consumes : `HwKey`, `Signer` (T5).
- Produces :
  - `windows.rs` :
    - `pub(crate) struct CngKey { name: String, provider: Provider }` ; `enum Provider { Platform, Software }` ;
    - création : `NCryptOpenStorageProvider(MS_PLATFORM_CRYPTO_PROVIDER)` (TPM), puis `NCryptCreatePersistedKey`
      (`BCRYPT_ECDSA_P256_ALGORITHM`, nom `Nyris-machine-<instance>`, portée de l'utilisateur), puis
      `NCryptFinalizeKey` ; export non permis ;
    - sans TPM → `Provider::Software` (`MS_KEY_STORAGE_PROVIDER`, clé de l'utilisateur protégée par DPAPI, `kind =
      cng-software`) ;
    - signature : `NCryptSignHash` sur le SHA-256, `r ‖ s` (64 octets) converti en DER ;
    - publique : `NCryptExportKey(BCRYPT_ECCPUBLIC_BLOB)` converti en SEC1 de 65 octets ;
  - **Windows Hello** : retenu **seulement** si `KeyCredentialManager` crée une clé P-256. Sinon CNG sans Hello, et le
    rapport le dit.
- [ ] **Step 0 :**
  - algorithme de `KeyCredentialManager.RequestCreateAsync`, d'après la documentation de Microsoft. RSA-2048 attendu :
    dans ce cas, Hello n'est pas retenu et `Security_Credentials` n'est pas ajouté ;
  - noms des constantes et des fonctions dans la version de `windows` du lock ;
  - les machines de la CI Windows ont-elles un TPM ? Sinon, les tests passent par `Provider::Software`, qui suit le même
    chemin de code.
- [ ] **Step 1 : tests rouges** (Windows) : `cng_create_sign_verify` (fournisseur logiciel en CI, signature vérifiée
  par `ring`) ; `cng_der_conversion` (pur, toutes plateformes : `r ‖ s` → DER, zéros de tête) ;
  `cng_public_sec1` (pur) ; `cng_key_not_exportable`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 cng_` → FAIL (les tests purs
  localement, les autres en CI Windows).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « clé de machine : CNG P-256 (TPM ou logiciel), Hello selon l'algorithme ».

### Task 7 : migration des clés en fichiers, avis, délégations signées par la clé matérielle

> **Amendement (pré-vol J14, C7)** : cette tâche remplit `Lost.vault_orphans` d'`after_restore::diff` (J14b T6) : noms
> présents dans `vault_entries` de la base vivante et absents de la copie ; l'élément du trousseau reste, la page
> Secrets les liste sous « Secrets sans ligne après le retour », supprimables. Test : `rollback_lists_vault_orphans`.

**Files :** Create `crates/nyris-daemon/src/vault/migrate.rs` ; Modify `crates/nyris-daemon/src/link/keys.rs`
(J11a1), les sites qui construisent le `Signer` des tunnels (J11a2, J11f), `crates/nyris-daemon/src/server.rs`
(`DeviceKeyRotate`), `crates/nyris-app/src/` (avis unique) ; Test : `#[cfg(test)]` de `migrate.rs`, `tests/vault.rs`.

**Interfaces :**
- Consumes : `HostIdentity`, `load_or_create`, `machine_key` (J11a1) ; `link/relay.key` (J11b) ; `Vault` (T2) ;
  `HwKey` (T5, T6) ; `remote_hosts`, `devices` (`key_hw`, `key_ref`) ; sessions vers les hôtes (J11a2 `Tunnels`).
- Produces :
  - `migrate.rs` (au premier démarrage avec `vault.v1` disponible, après la poignée de main) :
    - inventaire des fichiers de clés : `link/host.key`, `link/client.key`, `link/relay.key`, et ceux relevés au Step 0
      ;
    - `host.key` (X25519 et secret) : reste une clé logicielle ; il devient `link/host.key.enc` (version `0x02`,
      AES-256-GCM de `ring`, nonce aléatoire, clé de chiffrement de 32 octets au coffre sous le nom
      `nyris.link.host-kek`) ; lecture : `.enc` d'abord, puis l'ancien format ;
    - `relay.key` → coffre (`nyris.link.relay-key`) ;
    - `client.key` :
      - macOS et Windows : une `HwKey` neuve devient la clé de machine ; l'ancienne PKCS#8 va au coffre
        (`nyris.link.client-key-previous`) ;
      - Linux : rien ne change (repli logiciel, TPM coupé, §8.5) ;
    - ordre sûr : écrire la nouvelle forme, la relire et la vérifier, puis seulement écraser l'ancien fichier
      (zéros, `fsync`) et le supprimer ; une coupure laisse l'une ou l'autre forme lisible ;
    - `daemon_settings` `vault.migration` : `{ done, moved: [noms] }` ; l'app montre une fois l'avis « Clés déplacées
      dans le trousseau : host.key, relay.key, client.key (clé de l'enclave) » ;
    - coffre indisponible → aucune migration, aucun avis ;
  - **rotation chez les pairs** :
    - pour chaque `remote_hosts` dont `key_ref` n'est pas la clé courante, à la prochaine session ouverte :
      `DeviceKeyRotate` signé par l'ancienne clé et par la nouvelle ; puis `key_ref` mis à jour ;
    - quand plus aucun hôte n'attend, `nyris.link.client-key-previous` est retirée du coffre ;
    - `HwKeyStatus.hosts_pending_rotation` dit combien d'hôtes attendent ;
  - bras `DeviceKeyRotate` (côté hôte) : session du lien d'un appareil de genre machine ; n'agit que sur **sa** ligne
    `devices` ; vérifie `sig_old` par la clé enregistrée et `sig_new` par la clé neuve ; `issued_at_ms` à 5 min près,
    sans rejeu (dernier `issued_at_ms` gardé) ; met à jour la clé publique et `key_hw` ; sinon `key_rotate_refused` ;
  - **signataire par hôte** : `pub(crate) fn signer_for(host: &RemoteHost) -> &dyn Signer`.
    - Tant que `remote_hosts.key_ref` vaut l'ancienne clé, la session vers cet hôte est ouverte avec l'ancienne
      PKCS#8 (`nyris.link.client-key-previous`), la seule que l'hôte connaît. C'est dans cette session que part
      `DeviceKeyRotate`.
    - L'hôte confirme, puis `key_ref` passe à la clé courante et les sessions suivantes signent avec `HwKey`.
    - Un hôte appairé après la migration ne connaît que `HwKey`.
  - **délégations** : les tunnels de J11a2 et J11f prennent le signataire de `signer_for`. Une fois la rotation faite,
    les délégations de J11 §5.11 sont signées par la clé matérielle.
- [ ] **Step 0 :** `grep -rn "private::open\|0o600" crates/nyris-daemon/src` (autres fichiers de clés : les ajouter à
  l'inventaire, ou dire pourquoi ils restent) ; sites qui construisent le `Signer` des tunnels.
- [ ] **Step 1 : tests rouges** :
  - `migration_moves_keys` (magasin d'essai, fichiers de test → coffre et `.enc` ; anciens fichiers absents) ;
  - `migration_crash_safe` (coupure simulée à chaque étape → relance lisible, rien de perdu) ;
  - `migration_notice_once` ; `migration_skipped_when_unavailable` ;
  - `host_key_enc_roundtrip` (version inconnue → `InvalidData`, jamais recréée en silence) ;
  - `key_rotate_own_row_only` ; `key_rotate_needs_both_signatures` ; `key_rotate_replay_refused` ;
  - `old_key_kept_until_all_rotated` (deux hôtes, un injoignable → l'ancienne reste ; il revient → rotation, l'ancienne
    part) ;
  - `first_session_after_migration_uses_old_key` (hôte de test qui ne connaît que l'ancienne clé : la session s'ouvre,
    la rotation passe, la session suivante signe avec `HwKey`) ;
  - `tunnel_signed_by_hwkey` (`HwKey::File` en test : la preuve de la session est vérifiée par l'hôte).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 migration_ host_key_enc
  key_rotate old_key tunnel_signed` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « coffre : migration des clés en fichiers, rotation chez les pairs, délégations matérielles
  ».

### Task 8 : ACL du dossier d'installation sous Windows ; relecture du chemin de `curl` ; phrase de garantie

**Files :** Create `crates/nyris-daemon/src/vault/acl.rs` ; Modify `crates/nyris-daemon/tests/windows_acl.rs` (J12a),
`crates/nyris-app/src/settings_window/secrets.rs`, `crates/nyris-app/src/` (bandeau « Réparer les droits ») ; Test :
`#[cfg(all(test, windows))]` de `acl.rs`, `windows_acl.rs` (CI Windows), tests de la page.

**Interfaces :**
- Consumes : dossier d'installation par utilisateur de J14a T5 (`%LOCALAPPDATA%\Programs\Nyris`, relevé au Step 0) ;
  `NYRIS_HOME` ; `windows-sys` (`Win32_Security_Authorization`, déjà au runtime) ; `confirm::human_gesture`.
- Produces :
  - `acl.rs` : `pub(crate) fn findings(path: &Path) -> Vec<AclFinding>` (DACL lue par `GetNamedSecurityInfoW` ; toute
    entrée d'autorisation qui donne l'écriture, la modification ou le contrôle total à un autre principal que
    l'utilisateur, `SYSTEM` et `Administrators` → constat) ; `pub(crate) fn repair(path)` (DACL protégée : utilisateur,
    `SYSTEM`, `Administrators` en contrôle total, héritage coupé, par `SetNamedSecurityInfoW`) ; `InstallAcl` servi
    (`repair` : geste humain local) ; vérifié au lancement, après la poignée de main ;
  - app : bandeau « Le dossier de Nyris est modifiable par d'autres comptes » → « Réparer les droits » ;
  - page Secrets : phrase de garantie en tête, mot pour mot du §5.8 adapté à la page : « Nyris ne rend jamais la valeur
    d'un secret par son protocole. Le trousseau protège les secrets au repos. Sous Windows et Linux, un programme lancé
    par votre compte peut les lire. Un secret donné à un agent ou à un terminal est lisible par ce programme. » ; puis
    la liste des usages : « à curl par son entrée standard ; aux serveurs MCP et aux agents par leur environnement » ;
    sous macOS, la phrase sur la clé : « La clé de cette machine ne peut pas être copiée hors d'elle ; un programme de
    votre compte sur cette machine peut s'en servir. » ;
  - **relecture adverse du chemin de `curl`** (T3) : un relecteur tente :
    - de faire passer la valeur par l'argv, l'environnement, un message d'erreur de `curl` ou le fichier de corps ;
    - un nom de variable qui casse la configuration, et une valeur contenant `"\n-K /etc/passwd` ;
    chaque tentative devient un test.
- [ ] **Step 0 :** dossier d'installation réel de J14a T5 ; test `pipe_and_data_dir_acl` de J12a (forme à étendre).
- [ ] **Step 1 : tests rouges** : `acl_findings_cases` (Windows : dossier de test avec une entrée `Everyone:(M)` →
  constat ; après `repair` → aucun) ; `install_acl_repair_needs_human` ; `secrets_page_guarantee_text` ;
  `curl_config_injection_refused` (valeur avec saut de ligne et guillemet : une seule option `variable` produite ; nom de
  variable hors `[A-Z_][A-Z0-9_]*` refusé avant `curl`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 acl_
  install_acl secrets_page_guarantee curl_config_injection` → FAIL (tests Windows en CI).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « coffre : droits du dossier sous Windows, phrase de garantie, relecture de curl ».

### Task 9 : bout en bout, relecture adverse, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/vault.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` (`keyring`, ses
magasins et `keyring-core`, régénéré par l'outil de J14a T11) ; Test : `tests/vault.rs`.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; rapport de relecture adverse.
- [ ] **Step 1 : tests** :
  - `vault_never_returns` : magasin d'essai semé de valeurs connues ; chaque variante de `Request` de `vault.proto`,
    `daemon.proto` et des fichiers de J14 appelée par un client de test (lien compris) ; chaque `Response` et `Event`
    reçu parcouru par réflexion `prost` (tous les champs `string` et `bytes`) → aucune valeur ;
  - `vault_e2e` : `VaultSet` par l'app de test → source de tickets en `vault:` → appel de `nyris-fake-tracker` par le
    vrai `curl` → `VaultTest` → `VaultDelete` → `present = false` ;
  - `vault_not_over_link` : `VaultList` par le lien → noms seulement ; `VaultSet` → `local_only` ;
  - `capability_gates_vault` (sans `vault.v1`, page masquée et CLI refusée avec la phrase de J8a ; avec `unavailable`,
    page en lecture et la phrase).
- [ ] **Step 2 :** **relecture adverse** par un relecteur qui n'a pas écrit le code, sur le diff du plan entier. Cibles
  :
  - fuite par `Debug`, journal, trace (J14e), erreur, `scrub` ;
  - `VaultSet` hors de l'app ;
  - rotation rejouée ;
  - migration coupée ;
  - `curl`.
  Chaque constat devient un test ou une correction, et le rapport les liste.
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète,
  une fois) ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous).
- [ ] **Step 5 :** commit « coffre : bout en bout, relecture adverse, features.md ».

## `docs/features.md` : lignes de J14i

| Ligne | Contenu | Tâche | Après J14i |
|---|---|---|---|
| 815 | Stockage sûr des secrets (trousseau macOS, Secret Service, safeStorage) | T2, T4 | `[x]` (« safeStorage d'Electron : sans objet ») |
| 816 | Client Secret Service sous Linux | T2 | `[x]` (« par `keyring` et `zbus` ») |
| 817 | Avis de chiffrement hérité, droits du dossier d'installation | T7, T8 | `[x]` |

Report de J11 (spec §8.2) : la case de J11 « clés en fichiers → coffre et clé matérielle » est annotée « J14i T5–T7 ;
TPM sous Linux coupé (§8.5) ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Variables par agent et par chat, clés d'API des agents au coffre (section `// J14l` de `vault.proto`, champs 130–139) | J14l |
| `nyris mcp exec` qui résout `vault:` pour le seul serveur lancé | J14p |
| Comptes de forges (`forge_accounts`, référence `vault:`) | J14n |
| Mots de passe du navigateur (`browser_passwords_index`, référence `vault:`) | J14q |
| Effacement du cache à la mise en veille, si aucun crochet n'existe avant | J14t |
| Valeurs du cache versées à `ScrubCtx.known_values`, si J14e fusionne après J14i | J14e T2 |
| Chaînes de la page Secrets au catalogue | J14g (si J14i fusionne avant J14g T3 ; sinon J14i les écrit au catalogue) |
| Essais réels du Secure Enclave sur le Mac (chemins A et B) | action du propriétaire |

## Self-review

- **Couverture de la spec** : §5.8 point par point → stockage et limites (T2), table (T1), protocole et portées (T1,
  T2, T4), promesse (T1, T9), un coffre par machine (T1 portée, T9), usage et `curl` par stdin (T3), clé matérielle
  macOS (T5), Windows et Hello (T6), Linux repli (T5 `File`), délégations (T7), migration et avis (T7), ACL (T8), page
  et CLI (T4, T8). §5.30 (T1), §5.32 cache (T2). Contraintes du coordinateur : citées et testées.
- **Numéros** : bloc de J14i entièrement pris (678…685) ; 482…489 en réserve.
- **Pas de place-holder** : les vérifications d'entrée de la spec (enclave depuis un binaire sans profil, voie Rust,
  algorithme de Hello, Secret Service sous SSH) sont au Step 0 de leur tâche, chacune avec son repli.
- **Cohérence des noms** : `Vault`, `SecretRef`, `stdin_config`, `HwKey`, `CngKey`, `DeviceKeyRotate` gardent le même
  nom d'une tâche à l'autre.
