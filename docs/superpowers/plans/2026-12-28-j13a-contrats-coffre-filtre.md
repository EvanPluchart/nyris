# J13a — Contrats, coffre, `curl`, filtre de sortie : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** premier des neuf plans de J13, **J13a → J13b → (J13c ∥ J13d) → (J13e ∥ J13f) → (J13g ∥ J13h) →
J13i** (spec §7). J13a (10 tâches) part de `main` **après la fusion de J12** (et donc de J6 à J11). Il pose ce que tous
les autres partagent et rien de visible pour l'humain hors d'une fiche de réglages :
- les deux fichiers de contrat (`automations.proto`, `bots.proto`) avec leurs sections et leurs réserves commentées, la
  table des numéros de tout J13 (ci-dessous), la migration `0018_bots.sql` de tout J13 ;
- l'extension du coffre `vault/` de J10e (`SecretOp`, annonce de la capacité `vault.v1` dont J10e pose la constante) ;
- l'extension du lanceur `curl` à configuration sur l'entrée standard (`net/curl.rs`, posé par J10e, étendu par J11d) ;
- le filtre de sortie (`outbound/filter.rs`) ;
- les coutures de test (`Seams` de J8a étendues) et les faux services HTTP en boucle locale.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13A`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** un secret posé dans l'app vit dans le trousseau, n'apparaît dans aucun journal, aucun `argv`, aucun
environnement d'enfant, aucune réponse du démon ; un appel HTTP sortant le porte sans le montrer à `ps` ; un texte qui
le contient, sous n'importe laquelle de ses formes encodées, est retenu.

**Architecture :**
- **Protocole** : `proto/nyris/v1/{automations,bots}.proto` neufs, importés par `daemon.proto` ; `SecretOp` (362),
  `SecretReply` (171) ; constantes `CAP_AUTOMATIONS` … `CAP_CAPABILITIES` dans `nyris-protocol/src/lib.rs` (`CAP_VAULT` existe : J10e) (toutes, pour
  que les plans suivants n'aient qu'à les annoncer) ; module de plafonds `nyris_protocol::bots`.
- **Démon** : `vault/{mod.rs,store.rs}` (Modify, J10e) et `vault/secret_op.rs` (neuf), `net/curl.rs` (Modify, J10e), `outbound/{mod.rs,
  filter.rs,patterns.rs}`, `db/vault.rs` (J10e, lignes de `vault_entries`), bras de `dispatch` et `mutates_op` de `SecretOp`.
- **Runtime** : rien.
- **CLI** : `nyris secret list|rm` (`crates/nyris-cli/src/secret.rs`).
- **App** : fiche Réglages ▸ « Secrets » (liste des libellés, « Retirer », champ masqué de saisie réutilisable par les
  plans suivants : `secret_field.rs`).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`. Aucun crate neuf pour
le coffre : `keyring-core` 1.1 et ses trois magasins sont posés par J10e (réconciliation du 2026-12-28, spec §12). Dépendances directes ajoutées au démon, à
la version du lock : `aho-corasick` 1.1.5, `zeroize` 1.9.2, `base64` 0.22.1, `httparse` 1.10.1 (faux services de test).

**Spec :** `docs/superpowers/specs/2026-12-28-j13-bots-automatisations-design.md`. Sections : §3 (numéros, crates,
réseau) ; §4 (coffre, `curl`) ; §5.2 en entier ; §5.16 en entier ; §5.27 (table, règles de numérotation, codes, plafonds
de taille, `mutates`) ; §5.28 en entier ; §5.34 (filtre) ; §6 (lignes coffre et filtre) ; §7 ; §11 points 1, 5, 6, 9,
10, 13, 19.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/shared/bots/bot-text-scan.ts` (formes de secrets, lignes à secret, paramètres d'URL), `src/main/bots/
bot-tool-redaction.ts`. Crédit en tâche 10.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/*`, `nyris-protocol/{build.rs,src/lib.rs}`, `migrations/0018_bots.sql`, `nyris-daemon/src/{db.rs,db/bots.rs}` |
| 2 | **D** (démon) | 3, 4, 5, 6, 7 | `nyris-daemon/src/{vault/*,net/curl.rs,outbound/*,seams.rs,server.rs,lib.rs}`, `nyris-daemon/tests/{vault.rs,curl.rs,common/fake_http.rs}` |
| 2 | **C** (CLI, app) | 8, 9 | `nyris-cli/src/{secret.rs,main.rs}`, `nyris-app/src/settings_window/{secrets.rs,mod.rs}`, `nyris-app/src/secret_field.rs` |
| 3 | seule | 10 | bout en bout, notices |

## Numéros de tout J13 (table fixe, reprise telle quelle par J13b à J13i)

Bloc fixé par le coordinateur : `Request` 360–389, `Response` 170–179, `Event` 61–64, `AppCommand` 38–39, migration
`0018`. Ces blocs **remplacent** ceux des plans du 2026-12-24 de J10 à J14 (spec §3).

| Ressource | J13a | J13b | J13c | J13d | J13e | J13f | J13g | J13h | J13i |
|---|---|---|---|---|---|---|---|---|---|
| `Request` | 362 `secret_op` | 360 `automation_op`, 361 `run_op`, 363 `needs_you_op`, 364 `limits_op` | 365 `trigger_op` | 366 `bot_op`, 367 `bot_item_op` | 369 `bot_routine_op`, 370 `bot_group_op`, 371 `bot_import_op` | 368 `bot_access_op`, 372 `connector_op`, 373 `conversation_op` | 374 `google_account_op`, 375 `gmail_op`, 376 `calendar_op`, 377 `files_op`, 378 `contacts_op`, 379 `tools_op` | 380 `workflow_op`, 381 `workflow_run_op` | 382 `triage_op`, 383 `capability_list` |
| `Response` | 171 `secret_reply` | 170 `automation_reply`, 172 `needs_you_reply` | (170) | 173 `bot_reply` | (173) | 174 `connector_reply` | 175 `google_reply`, 176 `tools_reply` | 177 `workflow_reply` | 178 `triage_reply`, 179 `capabilities` |
| `Event` | — | 61 `automations_changed`, 62 `needs_you_changed` | (61) | 63 `bots_changed` | (63) | 64 `connectors_changed` | (64) | (61) | — |
| `AppCommand` (`cli.proto`) | — | 38 `show_automation` | — | 39 `show_bot` | — | — | — | — | — |
| `Workspace` (`project.proto`) | 84 `bot_id`, 85 `automation_id`, 86 `workflow_run_id` (déclarés ; remplis par J13b, J13d, J13h) | — | — | — | — | — | — | — | — |
| `Chat` (`chat.proto`) | 90 `role`, 91 `bot_id`, 92 `run_id`, 93 `conversation_id` (déclarés ; remplis par J13b) | — | — | — | — | — | — | — | — |
| `oneof` partagés de `automations.proto` (`AutomationOp.op`, `AutomationReply.result`, `AutomationsChanged.kinds`) | — | 1–29 | 30–49 | — | — | — | — | 50–69 | — |
| `oneof` partagés de `bots.proto` (`BotReply.result`, `ConnectorReply.result`, `BotsChanged.kinds`) | — | — | — | 1–29 | 30–49 | 50–69 | 70–99 | — | — |
| Messages neufs | les siens, depuis 1 | idem | idem | idem | idem | idem | idem | idem | idem |
| Migration | `0018_bots.sql` (tout J13) | — | — | — | — | — | — | — | — |
| Capacité | `vault.v1` | `automations.v1` | `automations.triggers.v1` | `bots.v1` | `bots.routines.v1` | `connectors.v1` | `google.v1`, `bots.tools.v1` | `workflows.v1` | `triage.v1`, `capabilities.v1` |

Réserve 384–389 : donnée par amendement de **cette** table, jamais prise seule.

**Règles de la table :**
- Une case vide n'ajoute rien à ce message. Un plan qui manque de place s'arrête et le signale.
- Un numéro du bloc trouvé pris sur `main` à la tâche 1 : **arrêt** et question au coordinateur (spec §3), jamais de
  renumérotation seule. Exception : les champs `Workspace`/`Chat`, qui glissent au suivant libre **dans la fenêtre
  +30–+39** (84–93 pour `Workspace`, 90–99 pour `Chat`), table mise à jour ici.
- Dans `daemon.proto`, J13a écrit des **réserves commentées** pour tous les autres numéros
  (`// 360 automation_op : J13b`) ; chaque plan remplace son commentaire par sa ligne.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J13a.

**Coffre** (§5.2)
- « Service `dev.nyris.app`, compte `<hôte>/<nom>` *(lire `<espace de noms>/<nom>`, J10e)*. Noms canoniques `<usage>.<uuid interne>` (motif
  `[a-z][a-z0-9-]{0,15}\.[0-9a-f-]{36}`, jamais un identifiant tiers). »
- « une valeur n'entre au coffre que par deux voies : `SecretOp.set` d'une connexion dont le genre **effectif** est
  l'app (`effective_kind` de J8a […]) ; ou une carte `setup` de « Besoin de vous » confirmée dans l'app » (la seconde
  voie est posée par J13b ; J13a fournit `vault::stage(name, value)` et `vault::commit_staged(id)`). « Aucune requête
  ne rend une valeur. »
- « **Trousseau absent** […] : `vault_unavailable` […]. Pas de repli. »
- « aucune valeur du coffre n'entre dans l'environnement d'un agent, d'un terminal, d'une prévérification ni d'une
  étape `command`. »
- Le message qui porte une valeur a un `Debug` écrit à la main sans la valeur.

**Réseau** (§4, §5.2)
- « `curl -q -K - --proto =https --proto-redir =https --max-redirs 0 -sS --max-time <n> --max-filesize <n> -w
  '\n%{http_code}'` ; l'URL, les en-têtes `Authorization` et le corps sensible sont dans la configuration sur l'entrée
  standard ; environnement de l'enfant : `PATH`, `HOME`, `LANG`, mandataire (`HTTPS_PROXY`, `NO_PROXY`), certificats
  (`SSL_CERT_FILE`, `CURL_CA_BUNDLE`), rien d'autre. »
- « Une donnée non fiable qui entre dans une URL est encodée en pourcent et doit passer `[A-Za-z0-9_.~-]` après
  encodage » (hors `%` des octets encodés).

**Filtre** (§5.16)
- Couche 1 : valeurs du coffre et leurs formes base64 (trois alignements), base64url, hexadécimal (deux casses),
  encodage URL ; automate gardé pendant la vie du démon, reconstruit à chaque écriture au coffre.
- Couche 2 : préfixes et formes de la spec, mot pour mot.
- « une correspondance **retient** le message » ; la version masquée remplace chaque occurrence par `[secret
  retiré]`.

**Interface** : textes en français ; Atelier, accent ambre `#e0a458` réservé au focus, au non-lu, à un setup en cours
et à la ligne de dépôt ; tailles par `zoom::scaled`.

**Machine et tests**
- Avant toute construction lourde : `uptime` ; charge au-dessus du nombre de cœurs → attendre.
- **Portes** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-cli` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets
  -- -D warnings` ; `cargo fmt --all --check`.
- Aucun test ne touche le vrai trousseau ni le réseau ; aucun processus laissé derrière soi.
- Aucun code GPL lu ; Orca (MIT) seulement.

## Review Focus

1. **Aucune fuite de valeur** : `Debug` de chaque message, journaux `tracing`, texte d'erreur de `curl`, `argv` et
   environnement du processus `curl`. → tâches 2, 4, 5 (`secret_set_debug_hides_value`, `curl_argv_and_env_clean`,
   `curl_error_text_filtered`).
2. **Genre effectif, pas déclaré** : une CLI qui se déclare `DESKTOP` ne pose pas de secret. → tâche 3
   (`secret_set_refused_from_cli_claiming_desktop`).
3. **Encodages** : une valeur coupée par un décalage base64 est trouvée dans les trois alignements. → tâche 6
   (`filter_base64_all_alignments`).
4. **Coutures de test** : refusées en build de sortie et hors dossier temporaire. → tâche 7
   (`seams_ignored_in_release_like`).
5. **Migration** : toutes les tables de J13 en une fois, avec `extra_json` là où la spec le dit. → tâche 2.

### Task 1 : contrats, capacités, réserves

**Files :** Create `proto/nyris/v1/{automations,bots}.proto` ; Modify `proto/nyris/v1/{daemon,project}.proto`,
`proto/nyris/v1/chat.proto` (champs 90–93), `crates/nyris-protocol/{build.rs,src/lib.rs}` ; Test : `#[cfg(test)]` de
`lib.rs`, `crates/nyris-protocol/tests/numbers.rs` (neuf).

**Interfaces :**
- Produces :
  - `automations.proto` : sections commentées `// J13a`, `// J13b`, `// J13c`, `// J13h`, `// J13i` ; en `// J13a` :
    `message SecretOp { oneof op { SecretList list = 1; SecretSet set = 2; SecretRemove remove = 3; SecretConfirm
    confirm_pending = 4; } }`, `SecretSet { string usage = 1; string label = 2; string value = 3; string owner_ref = 4; }`,
    `SecretEntry { string name = 1; string kind = 2; string label = 3; int64 created_at = 4; int64 used_at = 5; string
    owner_ref = 6; }`, `SecretReply { oneof result { SecretEntries entries = 1; SecretEntry created = 2; } }`.
  - `bots.proto` : sections `// J13d` à `// J13g`, vides.
  - `daemon.proto` : `SecretOp secret_op = 362;`, `SecretReply secret_reply = 171;`, réserves commentées pour les autres
    numéros de la table.
  - `project.proto` `Workspace` : `string bot_id = 84; string automation_id = 85; string workflow_run_id = 86;` ;
    `chat.proto` `Chat` : `string role = 90; string bot_id = 91; string run_id = 92; string conversation_id = 93;`.
  - `lib.rs` : (`CAP_VAULT` déjà posé par J10e) `CAP_AUTOMATIONS`, `CAP_AUTOMATIONS_TRIGGERS`, `CAP_BOTS`,
    `CAP_BOTS_ROUTINES`, `CAP_CONNECTORS`, `CAP_GOOGLE`, `CAP_BOTS_TOOLS`, `CAP_WORKFLOWS`, `CAP_TRIAGE`,
    `CAP_CAPABILITIES` ; `pub mod bots { AUTOMATIONS_MAX = 500; RUNS_PAGE_MAX = 100; ITEMS_PAGE_MAX = 200;
    ITEMS_PAGE_DEFAULT = 50; TITLE_MAX = 200; TEXT_MAX = 4096; }` ; `impl Debug for v1::SecretSet` sans `value`.
- [ ] **Step 1 : tests rouges** : `secret_set_debug_hides_value` (`format!("{:?}", req)` sans la valeur, avec
  `SecretSet`) ; `numbers.rs::j13_numbers_in_block` (parcourt le descripteur de `Request.method`, `Response.result`,
  `Event.kind` : tout champ neuf de J13 est dans 360–389, 170–179, 61–64 ; aucun doublon) ;
  `workspace_chat_fields_numbers` (84–86, 90–93).
- [ ] **Step 2 :** vérifier sur `main` que 360–389, 170–179, 61–64, 38–39, 84–86 (`Workspace`), 90–93 (`Chat`) sont
  libres (`grep -n "= 3[6-8][0-9];" proto/nyris/v1/daemon.proto`…) ; un numéro de bloc pris → arrêt (règles).
- [ ] **Step 3 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- secret_set_debug j13_numbers workspace_chat_fields`
  → FAIL ; implémenter ; → PASS.
- [ ] **Step 4 :** commit « J13a : contrats de J13, coffre au protocole, capacités ».

### Task 2 : migration `0018_bots.sql`

**Files :** Create `crates/nyris-daemon/migrations/0018_bots.sql`, `crates/nyris-daemon/src/db/bots.rs` ; Modify
`crates/nyris-daemon/src/db.rs` (`MIGRATIONS`, `pub mod bots`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Produces : toutes les tables du §5.28 de la spec, colonne par colonne, avec `extra_json TEXT NOT NULL DEFAULT '{}'`
  sur `automations`, `bots`, `connectors`, `google_accounts` ; les `ALTER TABLE workspaces ADD COLUMN …` (trois) et
  `ALTER TABLE chats ADD COLUMN …` (quatre ; nom de la table de J7a vérifié par `grep -n "CREATE TABLE"
  crates/nyris-daemon/migrations/0012*`) ; index `automation_runs(automation_id, number)`, `needs_you(answered_at)`,
  `bot_items(bot_id, status)`, `trigger_events(at)`, `conversation_queue(conversation_id)`.
- `vault_entries` n'est pas créée ici (J10a, `0015`) ; `db/vault.rs` (J10e) fournit déjà `VaultRow { name, kind, label,
  owner, created_at, used_at }`, `vault_insert`, `vault_list`, `vault_remove`, `vault_touch` (`owner_ref` → `owner`).
- [ ] **Step 1 : tests rouges** : `migration_0018_applies_on_j12_db` (base de J12 → `0018` → toutes les tables
  présentes : liste des noms comparée, `vault_entries` déjà là) ; `workspaces_bot_columns_null_by_default`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13a : migration 0018 de tout J13 ».

### Task 3 : coffre `vault/` (J10e) étendu, `SecretOp`

**Files :** Create `crates/nyris-daemon/src/vault/secret_op.rs` ; Modify `crates/nyris-daemon/src/vault/{mod.rs,store.rs}`
(J10e), `crates/nyris-daemon/src/{server.rs,lib.rs}` ; Test : `#[cfg(test)]` de `vault/secret_op.rs`,
`crates/nyris-daemon/tests/vault.rs`.

**Réconciliation (2026-12-28, spec §12).** Pas de `vault.rs` (il entrerait en conflit avec `vault/mod.rs`, E0761) ni de
`keyring` : les anciens noms `Store`, `KeyringStore` et `MemStore` de la spec désignent `StoreFactory`, `Vault::system` et
`Vault::with_factory` avec le magasin `mock` de `keyring-core` ; le compte est `<espace de noms>/<nom>` (J10e) et
non `<host_id>/<name>`. `Fallback::{File, Refuse}` est posé par J12e sur `Vault` : J13a appelle toujours `Refuse` (pas de repli fichier
pour ses secrets), les sources de tickets de J10e gardent `File`.

**Interfaces :**
- Consumes : `effective_kind` (J8a `peer.rs`), `WriteGate`, `db::bots`.
- Produces :
  - *(tour 2 de la réconciliation : aucun second `Vault`, `Store` ni `KeyringStore` ; tout est ajouté au `Vault` de J10e,
    `vault/store.rs`, qui garde ses champs `factory`, `store`, `in_flight`, `cache`, `secrets_dir` et ses règles : compte
    `<espace de noms>/<nom>`, délai 10 s, cache 60 s.)*
  - `pub(crate) struct Secret(Zeroizing<String>)` ; `impl Debug` → `Secret(<masqué>)` ; aucune `Display`.
  - `vault/secret_op.rs` : `pub(crate) struct Staged` et `Vault` gagne le **seul** champ `staged: Mutex<HashMap<Uuid,
    Staged>>` ; fonctions ajoutées : `fn name(usage: &str) -> String` (nouvel uuid) ; `fn valid_name(&str) -> bool` (motif
    de la spec) ; `async fn set(&self, db, usage, label, value, owner_ref) -> Result<VaultRow>` (= `put(name, value,
    Fallback::Refuse)` + `db::vault::vault_insert` de J10e) ; `fn stage(&self, usage, label, value) -> Uuid` (10 min,
    `Zeroizing`) ; `fn commit_staged(&self, db, id) -> Result<VaultRow>` ; `async fn read(&self, db, name) ->
    Result<Secret>` (= `get` de J10e + `vault_touch`, met `used_at`). Le magasin d'essai est `Vault::with_factory` avec le
    magasin `mock` de `keyring-core`.
  - `dispatch` : `SecretOp.list` (toute connexion), `set` (genre effectif app seulement, sinon `human_required`),
    `remove` (app, ou CLI quand le test humain de J8 passe), `confirm_pending` (app seulement) ; `mutates_op` : `set`,
    `remove`, `confirm_pending`.
  - `CAPABILITIES` gagne `CAP_VAULT` (constante de J10e, annoncée ici pour la première fois) ; `ClientCaps` rien (aucun événement).
  - Erreurs : `vault_unavailable` (erreur du trousseau, message sans valeur), `secret_name_invalid`, `not_found`.
- [ ] **Step 1 : tests rouges** : `secret_debug_hides_value` ; `valid_name_rules` (`telegram.<uuid>` oui ;
  `google.client.123-abc.apps` non) ; au démon avec `Vault::with_factory` (magasin `mock`) : `secret_set_from_app_lists_label_not_value` ;
  `secret_set_refused_from_cli_claiming_desktop` (client CLI qui envoie `Hello.client_kind = DESKTOP` → `human_required`) ;
  `no_request_returns_value` (toutes les réponses de `SecretOp` encodées ne contiennent pas les octets de la valeur) ;
  `staged_expires_after_10_min` (horloge suspendue) ; `keyring_error_maps_to_vault_unavailable` (fabrique
  `mock` en erreur).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13a : coffre dans le trousseau du système ».

### Task 4 : `net/curl.rs` étendu (posé par J10e)

**Files :** Modify `crates/nyris-daemon/src/net/curl.rs` (J10e T3, étendu par J11d T2), `crates/nyris-daemon/src/vault/curl_stdin.rs`
(J10e T3, étendu par J11d T2 : `Auth::header`, variante `Body::Form`) ; Create
`crates/nyris-daemon/tests/common/fake_http.rs` ; Test : `#[cfg(test)]` de `curl.rs`, `crates/nyris-daemon/tests/curl.rs`.

**Réconciliation (2026-12-28).** `net/curl.rs` existe : J13a ne le crée pas et ne crée pas de seconde fonction
d'appel. Les types ci-dessous sont ajoutés à ceux de J10e et J11d (`Call`, `Provider`, `Auth`, `Target::Secret`,
`max_time_s`, `curl_stdin::config` étendu par J11d) ou les réutilisent quand ils existent déjà ; la fonction reste
`pub(crate) async fn call(net: &Net, c: Call<'_>)` de J10e. `Provider` gagne `Service(&'static str)` (sémaphore de 4
par service ; 3xx rendu tel quel, jamais suivi ; codes d'erreur de J13 au lieu des `tracker_*`). Le faux `curl` est
celui de `nyris-fake-tracker` (J10e), et non un second binaire.

**Interfaces :**
- Produces (ajouts à `net/curl.rs`) :
  - *(réconciliation du 2026-12-28 : pas de second `Call`.)* `Call<'a>` de J10e et J11d (`provider`, `url: &str`,
    `method`, `body`, `auth: Auth`, `max_bytes`, `cache`, `target`, `max_time_s`, `retries`) gagne seulement
    `headers: &'a [(String, String)]` (en-têtes **non secrets**, écrits dans la configuration) et `form: Option<&'a
    [(String, String)]>` (formulaire écrit dans la configuration par la variante `Body::Form(&[(String, String)])` ajoutée
    au `Body` de `curl_stdin::config` : une ligne `data-urlencode = "nom=valeur"` par champ) ; un corps JSON passe par `body`, un fichier par
    `Target::Secret { body_file }` de J11d ; **le secret passe par `auth: Auth` de J10e** (`Auth::Header("Authorization:
    Bearer …")`, ou `Auth::User`), jamais par un en-tête ni une `HeaderValue::Secret`. `Secret` (tâche 3) se convertit en
    `Auth` par `Auth::header(name, &Secret)`, ajouté à `vault/curl_stdin.rs`.
  - `pub(crate) fn url(base: &'static str, path: &[&str], query: &[(&str, &str)]) -> Result<Url>` : segments et
    valeurs encodés ; refus si un segment encodé sort de `[A-Za-z0-9_.~%-]`.
  - `call(&state.net, Call { provider: Provider::Service(<service>), .. })` (fonction de J10e ; `Seams` lu par `Net`) ;
    erreurs `v1::Error` comme pour les autres fournisseurs (codes de J13 pour `Provider::Service`) ; réponse `Reply` de
    J10e (`status`, `content_type`, `body`) ; configuration écrite sur l'entrée standard (`url = "…"`,
    `header = "…"`, `data-binary = @-` refusé : le corps passe par un fichier temporaire 0600 effacé, ou par la
    configuration pour un formulaire) ; environnement réduit ; arbre tué à `max_time` + 5 s.
  - pour `Provider::Service`, le texte d'erreur de `curl` et du serveur passe `outbound::filter::scrub_exact` avant
    d'entrer dans le `v1::Error`.
  - `http://127.0.0.1:<port>` permis seulement si `seams.allow_loopback_http`.
- `fake_http.rs` : serveur `httparse` sur `127.0.0.1:0`, routes déclarées par test, enregistre requêtes (en-têtes,
  corps) pour assertion.
- [ ] **Step 1 : tests rouges** : `curl_argv_and_env_clean` (faux `curl` posé en tête du `PATH` de test qui écrit son
  `argv`, son environnement et son entrée standard : l'`argv` ne contient ni l'URL ni le jeton, l'environnement n'a
  que la liste blanche) ; `curl_reaches_fake_server_with_bearer` (vrai `curl`, faux serveur : en-tête
  `Authorization` reçu) ; `curl_no_redirect` (302 → rendu tel quel, jamais suivi) ; `curl_max_bytes` ;
  `curl_error_text_filtered` (le serveur renvoie le jeton dans son corps d'erreur → `v1::Error` sans le jeton) ;
  `url_segment_refused` (`"../x"`, `"{{a}}"` encodés et acceptés ; caractère de contrôle refusé) ;
  `loopback_http_refused_without_seam`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13a : appels HTTP par curl, configuration sur l'entrée standard ».

### Task 5 : journaux sans valeur

**Files :** Modify `crates/nyris-daemon/src/logging.rs` ; Test : `#[cfg(test)]` de `logging.rs`.

**Interfaces :**
- Produces : une couche `tracing` qui passe chaque champ texte par `outbound::filter::scrub_exact` avant écriture
  (couche 1 seulement ; coût mesuré dans le test) ; `pub(crate) fn install_scrubber(f: Arc<Filter>)`.
- [ ] **Step 1 : tests rouges** : `log_line_scrubbed` (un `tracing::warn!(%texte)` qui contient la valeur → fichier de
  journal sans la valeur, avec `[secret retiré]`) ; `log_scrub_cost_small` (1 000 lignes de 200 octets ≤ 20 ms).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13a : journaux passés au filtre des valeurs exactes ».

### Task 6 : filtre de sortie

**Files :** Create `crates/nyris-daemon/src/outbound/{mod.rs,filter.rs,patterns.rs}` ; Test : `#[cfg(test)]` des trois.

**Interfaces :**
- Produces :
  - `pub(crate) struct Filter { exact: std::sync::RwLock<Arc<Exact>> }` ; `Exact { automaton: AhoCorasick, names:
    Vec<String> /* libellés */ }` ; `fn rebuild(&self, vault: &Vault)` (lit chaque entrée, construit les formes,
    efface les copies) ; appelée au démarrage et après chaque `set`/`remove`.
  - `pub(crate) enum Verdict { Clean, Held { reasons: Vec<Reason>, masked: String } }` ; `Reason::{Exact { label },
    Shape { kind: &'static str }}` ; `fn check(&self, text: &str) -> Verdict` ; `fn scrub_exact(&self, text: &str) ->
    Cow<str>` ; `fn check_memory_line(&self, line: &str) -> Option<&'static str>` (texte de remplacement d'Orca
    traduit : « [ligne retirée : elle semblait contenir un secret] »).
  - `patterns.rs` : formes de la couche 2 (spec §5.16), en `regex` compilées une fois ; `fn forms(value: &str) ->
    Vec<String>` (valeur, base64 standard ×3 alignements sans remplissage final ambigu, base64url ×3, hex minuscules
    et majuscules, encodage URL).
  - `fn attachment_allowed(path: &Path, roots: &[&Path]) -> Result<(), &'static str>` (liste de refus de la spec).
- [ ] **Step 1 : tests rouges** : `filter_exact_value` ; `filter_base64_all_alignments` (valeur insérée à 0, 1, 2
  octets d'un texte puis encodé → trouvée) ; `filter_hex_and_url_forms` ; `filter_shapes` (un exemple par forme de la
  spec, et un faux positif évident par forme qui ne doit pas sortir : `sk-` dans « task-list ») ; `held_masks_all` ;
  `memory_line_replaced` ; `attachment_refusals` (`.env.local`, `id_ed25519`, `.ssh/config` refusés ; `notes.md` du
  dossier permis) ; `filter_64k_under_2ms` (200 valeurs, texte de 64 Kio, mesure en build de test optimisé :
  `#[ignore]` hors `--release`, lancé en porte avec `--release`).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; `nice -n 10 cargo test -j 3 -p nyris-daemon --release --
  --ignored filter_64k_under_2ms`.
- [ ] **Step 3 :** commit « J13a : filtre de sortie, valeurs exactes et formes probables ».

### Task 7 : coutures de test

**Files :** Modify `crates/nyris-daemon/src/seams.rs` (J8a) ; Test : `#[cfg(test)]` de `seams.rs`.

**Interfaces :**
- Consumes : `Seams` de J8a (lecture de `<NYRIS_HOME>/test-seams` sous `cfg(debug_assertions)` et `NYRIS_HOME` sous le
  dossier temporaire).
- Produces : lignes neuves `vault=mem`, `allow_loopback_http=1`, `endpoint.<service>=http://127.0.0.1:<port>` (services
  `telegram`, `lark`, `google_oauth`, `google_api`, `composio`) ; `Seams::endpoint(&self, service) -> Option<&str>` ;
  `Seams::vault_mem(&self) -> bool`.
- [ ] **Step 1 : tests rouges** : `seams_ignored_in_release_like` (fonction pure qui reçoit `debug: false` → rien) ;
  `seams_ignored_outside_tmp` ; `seams_endpoint_parsed`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13a : coutures de test du coffre et des services ».

### Task 8 : CLI `nyris secret list|rm`

**Files :** Create `crates/nyris-cli/src/secret.rs` ; Modify `crates/nyris-cli/src/main.rs` ; Test :
`crates/nyris-cli/tests/secret.rs`.

**Interfaces :**
- Consumes : `output.rs`, `consent.rs` (J8a), `SecretOp`.
- Produces : `nyris secret list [--json]` (libellé, usage, créé, utilisé ; jamais de valeur) ; `nyris secret rm <nom>`
  (destructif : question humaine ou `--yes`, règles de J8) ; aucune sous-commande `set` (message d'aide : « Les
  secrets se saisissent dans l'app : Réglages ▸ Secrets. ») ; démon sans `vault.v1` → phrase de J8a.
- [ ] **Step 1 : tests rouges** : `secret_list_json_shape` ; `secret_rm_needs_yes_from_agent` (sortie 3) ;
  `secret_set_absent` (`nyris secret set` → erreur d'usage, sortie 2) ; `secret_cap_missing_message`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13a : nyris secret list et rm ».

### Task 9 : Réglages ▸ Secrets, champ masqué

**Files :** Create `crates/nyris-app/src/settings_window/secrets.rs`, `crates/nyris-app/src/secret_field.rs` ;
Modify `crates/nyris-app/src/settings_window/mod.rs`, `crates/nyris-app/src/daemon_link.rs` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `SecretField` (entrée masquée, bouton « Afficher » maintenu, jamais copiée dans un journal ni dans l'état
  persistant de l'app ; valeur effacée à l'envoi) réutilisée par J13f (Telegram, Lark), J13g (Composio) ; fiche
  « Secrets » : liste dense (24 px × `zoom::scaled`), libellé, usage, « utilisé il y a 3 h », bouton « Retirer » ;
  états vide (« Aucun secret. Les connecteurs vous en demanderont. »), erreur `vault_unavailable` (« Le trousseau du
  système ne répond pas. » + « Réessayer »).
- [ ] **Step 1 : tests rouges** (faux démon) : `secret_field_value_not_in_debug` ; `secrets_list_renders_labels` ;
  `vault_unavailable_state` ; `remove_asks_confirmation`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13a : réglages Secrets ».

### Task 10 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (section « J13 » : Orca `bot-text-scan.ts`, `bot-tool-redaction.ts` ;
`keyring-core` déjà crédité par J10e), `LICENSES/` si la liste des licences de crates y vit ; Test : `crates/nyris-daemon/tests/vault.rs`.
- [ ] **Step 1 : test** `e2e_secret_never_leaks` : démon avec `vault=mem` ; l'app (client de test au genre effectif
  app) pose un secret ; un appel `curl` au faux serveur le porte ; le faux serveur répond une erreur qui le cite ;
  assertions : réponse du démon, journal du démon, `argv` et environnement du `curl` (faux `curl` enregistreur),
  `ps` simulé — aucun ne contient la valeur ; le filtre retient un texte qui la contient en base64 décalé.
- [ ] **Step 2 :** portes complètes, plus la porte Windows de J9a (`cargo clippy --target x86_64-pc-windows-msvc -p
  nyris-daemon`).
- [ ] **Step 3 :** commit « J13a : bout en bout du coffre, notices ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Carte `setup` qui confirme un secret venu de la CLI (`stage` → `confirm_pending`) | J13b (« Besoin de vous »), utilisée par J13f, J13g |
| Filtre branché sur chaque sortie (conversations, Gmail, mémoire, triage) | J13d à J13i, chacun sur son chemin |
| Seconde voie de saisie (`SecretField`) dans les fiches de connecteur | J13f, J13g |

## Self-review

- **Couverture de la spec** : §5.2 → 3, 4, 5, 7, 9 ; §5.16 → 6 ; §5.27 table → 1 ; §5.28 → 2 ; §5.34 filtre → 6 ;
  §6 lignes coffre et filtre → 10 ; §11 points 1 (numéros, T1 step 2), 5 (aucun champ d'entrée : T1 n'en pose pas),
  6, 9, 10, 13, 19 → 1 à 7.
- **Types** : `Secret` (T3) converti en `Auth` de J10e par `Auth::header` (T4, `vault/curl_stdin.rs`) et `Filter::rebuild` (T6) ; `Seams` (T7) par T3
  et T4 ; `VaultRow` (T2) par T3 et T8.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs, assertions ; aucun corps de fonction.
