# J14m1 — Autres agents : socle, usages, comptes et mises à jour des CLI : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** premier des quatre plans de J14m (spec §14 R33 : J14m1 socle, J14m2 agents lots 1–3, J14m3 agents
lots 4–6, J14m4 voix). Plan de parité : part de J14a et J14d fusionnés (jetons au coffre), en parallèle de la chaîne de
sortie, au plus deux agents lourds sur la machine. J14m2 et J14m3 l'attendent. Numéros : table de
`2026-12-28-j14a-socle.md` relue avec la spec §14.1 : `Request` 408 `agents_extra_op`, `ExtrasResult` 10–14,
`ExtrasChanged` 10–14, variantes 1–19 d'`AgentsExtraOp` (J14m2 : 20–39, J14m3 : 40–59), capacité `agents.extra.v1`.

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14M1`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « chaque usage d'Orca des autres fournisseurs est fait, avec « Usage indisponible » quand le point d'accès
casse ; les sources de quotas déclarées par l'humain sont lues ; les CLI d'agents se mettent à jour dans un terminal
visible par geste humain ; les sessions d'autres outils s'importent en lecture seule » (spec §5.19).

**Architecture :**
- **Protocole** : section `// J14m (agents.extra.v1, speech.v1)` d'`extras.proto` (sous-section `// J14m1`) ; `Request`
  408 ; `Response` 189 `extras_result`, variantes 10–14 ; `Event` 69 `extras_changed`, variantes 10–14.
- **Démon** : module de J6d `crates/nyris-daemon/src/usage/` étendu : `providers/{mod.rs,cursor.rs,grok.rs,
  antigravity.rs,copilot.rs,zcode.rs,opencode_go.rs,claude_oauth.rs,gemini.rs,kimi.rs,deepseek.rs,minimax.rs,muse.rs}`,
  `sources.rs` (sources HTTP déclarées, table `usage_sources` de `0019`), `pooled.rs` (quotas mis en commun),
  `scan/{opencode.rs,muse.rs}` (statistiques) ; module neuf `crates/nyris-daemon/src/agent_cli/{mod.rs,versions.rs,
  registry.rs,update.rs}` (versions installées et dernières, lancement de la mise à jour) ; module neuf
  `crates/nyris-daemon/src/foreign/{mod.rs,snapshot.rs,opencode.rs,cursor.rs,codex_state.rs}` (magasins étrangers).
- **App** : page Réglages > Comptes (J6d) : usages des autres, comptes Antigravity, sources de quotas ; page Agents
  (J6) : versions des CLI ; vue `stats` (J6d) : OpenCode, Muse, sessions par jour, PR ; `usage_card.rs` (carte PNG).
- **CLI** : `crates/nyris-cli/src/agent_extra.rs` : `nyris agent cli-updates [--apply <agent>]`, `nyris usage sources
  list|add|rm|probe`, `nyris sessions import <source> [--dry-run]`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44 (lecture des copies instantanées), `serde_json`,
gpui `=0.3.0`, gpui-kit `1.0.0` (rendu hors écran de la carte), `net::fetch` (J14a, usages `UsageSource` et
`AgentRegistry`), coffre (J14d, `vault::resolve::auth`). Aucun crate neuf ; le PNG de la carte passe par l'encodeur déjà au lock
de gpui (`image`, Step 0 de la tâche 6).

**Spec :** `docs/superpowers/specs/2026-12-28-j14-reglages-maj-sortie-design.md`. Sections utilisées : §2 objectif 13 ;
§3.3 (secrets par stdin) ; §5.2 (`net`) ; §5.19 (« Usages et comptes », « Statistiques », « Sources de quotas »,
« Mises à jour des CLI d'agents », « Magasins étrangers », `AgentsExtraOp`) ; §5.23 (`usage_sources`) ; §5.24 lignes
408, 189, 69 ; §11.2 (J6 §8 l. 261, 310, 311, 313–318, 321, 322, 326, 327, 329, 330, 352, 353, 355 ; J7 §8 l. 394) ;
§12 Ruling 42 ; §14 R23 (exception « réseau privé »), R33, R40. Plans relus : `2026-12-24-j6d-limites.md` (module
`usage/`, comptes, `stats`), `2026-12-24-j6a-socle-agents.md` (catalogue `nyris_runtime::agents::CATALOG`),
`2026-12-24-j6b-integrations.md` (bandeaux, page Agents).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/main/rate-limits/providers/{antigravity,copilot,cursor,deepseek,gemini,grok,kimi,minimax,muse,opencode-go,zcode,
claude}/` (points d'accès, formes des réponses, repli), `src/main/{cursor-accounts,grok-accounts,managed-data-accounts,
opencode-usage,muse-usage,stats}/`, `src/main/agent-cli-update/` (`agent-cli-installed-version.ts`,
`agent-cli-latest-release.ts`, `agent-cli-package-manager.ts`, `agent-cli-npm-age-gate.ts`, `grok-update-check.ts` :
lecture des versions, gestionnaire de paquets, âge minimal d'une publication npm), `src/main/foreign-sqlite-readers/`
(`readers/{opencode-binder-sessions,cursor-profile,codex-state-thread-info}.ts` : tables lues). Chaque fichier qui
reprend une valeur le dit dans son en-tête. Aucune donnée d'agent lue sur une machine : fixtures écrites à la main.

## Carte du parallélisme

Ordre : **1 → 2 → (3 ∥ 4 ∥ 5) → 6 → 7 → 8 → 9**. 3 (usages par fournisseur), 4 (sources de quotas), 5 (CLI d'agents)
touchent des fichiers disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{extras,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon | 2 | `usage/providers/mod.rs`, `usage/readings.rs` (J6d) |
| 3 | démon | 3 | `usage/providers/*.rs`, `usage/accounts.rs` |
| 3 | démon | 4 | `usage/{sources,pooled}.rs`, `db/usage_sources.rs` |
| 3 | démon | 5 | `agent_cli/*` |
| 4 | démon | 6, 7 | `usage/scan/{opencode,muse}.rs`, `foreign/*` |
| 5 | app | 8 | pages Comptes, Agents, vue `stats`, `usage_card.rs` |
| 6 | CLI, seule | 9 | `nyris-cli/src/agent_extra.rs`, guide, bout en bout, `features.md` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J14m1.

**Protocole**
- « `AgentsExtraOp` (Request 408 → `ExtrasResult.agents`) : `CliVersions`, `CliUpdate { agent }` (geste humain),
  `UsageSourceSet`, `UsageSourceRemove`, `UsageProbe`, `ForeignImport { source, dry_run }` ; `ExtrasChanged` (Event 69)
  quand une version neuve d'une CLI d'agent est vue ».
- Variantes : `AgentsExtraOp` 1–19 (J14m1), `ExtrasResult` 10–14, `ExtrasChanged` 10–14 ; « un plan qui manque de place
  dans son bloc s'arrête et le signale ».
- « Un type porté par un champ ajouté à un message existant est défini dans le fichier de ce message » (R11) : J14m1
  n'ajoute aucun champ à un message existant.
- Gestes humains : `CliUpdate`, `UsageSourceSet` avec secret, `ForeignImport` hors `dry_run` → sortie 3 depuis un agent.

**Usages**
- « chaque usage `[undocumented]` d'Orca (Cursor, Grok, Antigravity, Copilot, ZCode, OpenCode Go) est fait
  (architecture §18), avec « Usage indisponible » quand le point d'accès casse ; jetons lus là où la CLI de l'agent les
  range, avec l'accord affiché une fois ; appels par `net` (usage `usage`) ».
- « **Usage OAuth de Claude** : le démon lit l'élément de trousseau de Claude Code (accord du système ; gardé au chemin
  A, redemandé après chaque mise à jour au chemin B) et appelle le point d'usage OAuth ; repli sur le `statusLine` de
  J6d ».
- Ruling 42 : « une source sur la boucle locale (CLIProxyAPI) est admise seulement si l'humain la déclare telle, par
  exception nommée de `net` » ; R23 : exception « réseau privé » déclarée par hôte.
- Un jeton lu chez un agent **n'est jamais copié** au coffre ni en base ; il ne vit qu'en mémoire le temps de l'appel,
  dans un `Zeroizing`, passé à `curl` par stdin (`Auth` de J10e).

**Mises à jour des CLI**
- « « Mettre à jour » lance la commande de mise à jour de l'agent **dans un terminal visible** (geste humain) ; réglage
  « Me prévenir » (défaut) ou « Ne pas vérifier » (Orca `checkAgentCliUpdates`) ». Nyris n'exécute jamais une mise à jour
  sans terminal visible, ni avec `sudo`.

**Magasins étrangers** : « copie instantanée de leur base SQLite (jamais d'ouverture directe) » ; sources fermées.

**Interface** : Atelier ; « Usage indisponible » en texte atténué avec icône, jamais ambre ; tailles par
`zoom::scaled` ; textes français (catalogue de J14i si fusionné).

**Machine et tests** : portes et porte Windows de J14a ; faux `curl` de J14a pour tout appel ; aucun appel réel ; aucune
lecture d'un vrai dossier d'agent (`HOME` temporaire dans chaque test) ; aucun code GPL lu.

## Review Focus

1. **Un jeton lu chez un agent ne sort jamais de la mémoire du démon** : ni base, ni journal, ni `argv`, ni environnement
   de `curl`. → tâche 3 (`provider_token_never_persisted`, `provider_token_via_stdin`).
2. **Un point d'accès cassé donne « Usage indisponible », jamais une erreur qui casse l'élément Limites.** → tâche 3
   (`broken_endpoint_shows_unavailable`).
3. **Une source de quotas sur `127.0.0.1` n'est lue que déclarée « boucle locale » par l'humain.** → tâche 4
   (`loopback_source_needs_declaration`).
4. **Une mise à jour de CLI ne tourne jamais hors d'un terminal visible ni depuis un agent.** → tâche 5
   (`cli_update_opens_visible_terminal`, `cli_update_from_agent_refused`).
5. **Un magasin étranger n'est jamais ouvert en place.** → tâche 7 (`foreign_store_never_opened_in_place`).

---

### Task 1 : contrat `agents.extra.v1` (part J14m1)

**Files :** Modify `proto/nyris/v1/{extras.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : section `// J14m` d'`extras.proto`, `ExtrasResult`, `ExtrasChanged` (J14a).
- Produces (`extras.proto`, sous-section `// J14m1`) :
  - `AgentsExtraOp { oneof op { CliVersions cli_versions = 1; CliUpdate cli_update = 2; UsageSourceSet source_set = 3;
    UsageSourceRemove source_remove = 4; UsageProbe probe = 5; ForeignImport foreign_import = 6; ProviderUsageGet
    provider_usage = 7; ProviderConsent consent = 8; UsageCardData card_data = 9; } }` (10–19 libres pour J14m1 ; 20–39
    J14m2 ; 40–59 J14m3) ;
  - `CliVersions {}` ; `CliVersion { string agent = 1; string installed = 2; string latest = 3; string manager = 4; /*
    npm | brew | self | unknown */ string update_command = 5; bool update_available = 6; string error = 7; }` ;
    `CliUpdate { string agent = 1; string workspace_id = 2; }` (réponse : `terminal_id` du terminal ouvert, dans
    `AgentsExtra.terminal_id`) ;
  - `UsageSource { string id = 1; string provider = 2; string url = 3; string fields_json = 4; string vault_ref = 5;
    bool loopback = 6; bool private_ok = 7; }` ; `UsageSourceSet { UsageSource source = 1; }` ; `UsageSourceRemove {
    string id = 1; }` ; `UsageProbe { string id = 1; }` ;
  - `ProviderUsageGet { string provider = 1; }` ; `ProviderUsage { string provider = 1; string account = 2; repeated
    UsageWindow windows = 3 /* message de J6d, réutilisé */; string state = 4; /* ok | unavailable | needs_consent | no_credentials */ string detail =
    5; int64 read_at = 6; }` ; `UsageWindow` **n'est pas redéfini** (réconciliation du 2026-12-28) : c'est celui de J6d (`name = 1`,
    `used_percent = 2`, `resets_at_ms = 3`, `window_minutes = 4`), auquel J14m1 ajoute `string unit = 5` ; un ratio lu
    d'une source se range en `used_percent` (× 100) ; `ProviderConsent { string provider = 1; bool granted = 2; }` ;
  - `ForeignImport { string source = 1; bool dry_run = 2; }` ; `ForeignReport { string source = 1; uint32 sessions = 2;
    uint32 imported = 3; uint32 skipped = 4; repeated string warnings = 5; }` ;
  - `UsageCardData { int64 from = 1; int64 to = 2; }` ; `UsageCard { int64 from = 1; int64 to = 2; double cost = 3;
    uint64 tokens = 4; repeated string agents = 5; uint32 sessions = 6; uint32 prs_opened = 7; uint32 prs_merged = 8; }` ;
  - `AgentsExtra { repeated CliVersion versions = 1; repeated UsageSource sources = 2; repeated ProviderUsage usage = 3;
    ForeignReport foreign = 4; UsageCard card = 5; string terminal_id = 6; }` ;
  - `ExtrasResult` 10 `AgentsExtra agents` ; `ExtrasChanged` 10 `CliVersion agent_cli_update`, 11 `ProviderUsage
    provider_usage` ;
  - `daemon.proto` : `Request` 408 `agents_extra_op` (si J14l1 n'a pas encore posé `Response` 189 `extras_result`, la
    tâche le pose : `ExtrasResult` existe vide depuis J14a) ; `CAP_AGENTS_EXTRA = "agents.extra.v1"` ;
  - `client.rs` : `agents_extra(&self, op: v1::agents_extra_op::Op) -> Result<v1::AgentsExtra, ClientError>`
    (`require(CAP_AGENTS_EXTRA)`) ; `server.rs` : `CliUpdate`, `ForeignImport { dry_run: false }`, `UsageSourceSet`
    avec `vault_ref` neuf refusés depuis un agent (`human_required`) ; bras → `unsupported` jusqu'aux tâches.
- [ ] **Step 0 :** `grep -nE "= 408;|= 189;|= 69;" proto/nyris/v1/daemon.proto` → 408 libre, 189 et 69 posés par J14a ;
  dans `extras.proto`, `ExtrasResult` et `ExtrasChanged` n'ont rien en 10–14 (sinon table de J14a).
- [ ] **Step 1 : tests rouges** : `agents_extra_roundtrip` (un `AgentsExtra` à deux versions et une source relu à
  l'identique) ; `agents_extra_needs_cap` ; `cli_update_needs_human` ; `extras_changed_agent_cli_update_only_with_cap`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 agents_extra cli_update_needs_human extras_changed_agent` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole :
  agents.extra.v1 (socle) ».

### Task 2 : cadre des fournisseurs d'usage

**Files :** Create `crates/nyris-daemon/src/usage/providers/mod.rs` ; Modify `crates/nyris-daemon/src/usage/{mod.rs,
readings.rs}` (J6d) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `usage::readings` et l'élément Limites de J6d, `net::{fetch, Usage::UsageSource}` (J12i, J14a), `FetchReq.auth` (`Auth` de J10e),
  `nyris_runtime::agents::CATALOG` (J6a).
- Produces :
  - `pub trait Provider: Send + Sync { fn id(&self) -> &'static str; fn credentials(&self, home: &Path) ->
    Result<Option<Credential>, ProviderError>; async fn read(&self, cred: &Credential, net: &Net) ->
    Result<ProviderUsage, ProviderError>; fn needs_consent(&self) -> bool; }` ; `pub struct Credential { token:
    Zeroizing<String>, account: String, source: CredentialSource /* AgentFile(PathBuf) | AgentKeychain(String) */ }` ;
  - `pub static PROVIDERS: &[&dyn Provider]` rempli par la tâche 3 ;
  - cadence : la cadence de J6d (et les profils d'activité de J14h s'ils sont fusionnés) ; un échec : état
    `unavailable` avec `detail` (code et statut, jamais le corps), recul de J6d ;
  - accord : `ProviderConsent` gardé dans `daemon_settings` (`usage.consent.<provider>`) ; sans accord → état
    `needs_consent` et aucune lecture du jeton ;
  - `ExtrasChanged.provider_usage` poussé à chaque changement.
- [ ] **Step 1 : tests rouges** : `provider_needs_consent_before_reading_token` (le faux fournisseur n'a jamais appelé
  `credentials`) ; `provider_failure_is_unavailable_not_error` ; `provider_backoff_reuses_j6d` ;
  `provider_usage_pushed_on_change`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  provider_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « usages : cadre des fournisseurs ».

### Task 3 : usages des autres fournisseurs, OAuth de Claude, comptes Antigravity

**Files :** Create `crates/nyris-daemon/src/usage/providers/{cursor.rs,grok.rs,antigravity.rs,copilot.rs,zcode.rs,
opencode_go.rs,gemini.rs,kimi.rs,deepseek.rs,minimax.rs,muse.rs,claude_oauth.rs}`, fixtures
`crates/nyris-daemon/tests/fixtures/usage/<fournisseur>/{credentials.*,response.json}` ; Modify `usage/accounts.rs`
(J6d) ; Test : `crates/nyris-daemon/tests/usage_providers.rs` (neuf).

**Interfaces :**
- Produces : un `Provider` par fichier, chacun avec en tête l'emplacement du jeton et le point d'accès repris d'Orca
  (`rate-limits/providers/<nom>/`), la forme de la réponse et sa conversion en `UsageWindow` ; `claude_oauth.rs` : lit
  l'élément de trousseau de Claude Code par `keyring-core` (J10e) en lecture d'un service tiers (macOS ; nom de service
  relevé dans Orca `claude-usage/` ; jamais par `security` en ligne de commande), ou le fichier d'identifiants de Claude
  (Linux, Windows), appelle le point d'usage OAuth ; échec → repli silencieux sur le `statusLine` de J6d (état
  `ok`, `detail: "statusLine"`) ; `accounts.rs` : comptes Antigravity comme ceux de J6d (dossier par compte, bascule à la
  main) ; « Usage indisponible » quand le point d'accès répond hors forme.
- [ ] **Step 0 :** pour chaque fournisseur, relever dans Orca l'emplacement des identifiants, l'hôte, le chemin et les
  champs lus ; ajouter l'hôte à la liste de l'usage `UsageSource` **par fournisseur** (variante `Usage::Provider { id }`
  si la liste de J14a ne l'a pas : écart à écrire) ; un fournisseur dont Orca n'a pas d'usage hors `[cloud]` est noté et
  sauté.
- [ ] **Step 1 : tests rouges** (un par fournisseur, `HOME` temporaire, faux `curl`) : `usage_<fournisseur>_parses`
  (douze tests) ; `broken_endpoint_shows_unavailable` ; `provider_token_never_persisted` (après lecture, `SELECT *` de
  toutes les tables et les journaux ne contiennent pas le jeton) ; `provider_token_via_stdin` ;
  `claude_oauth_falls_back_to_statusline` ; `antigravity_accounts_listed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test usage_providers --
  --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « usages : autres
  fournisseurs et OAuth de Claude ».

### Task 4 : sources de quotas déclarées, quotas mis en commun

**Files :** Create `crates/nyris-daemon/src/usage/{sources.rs,pooled.rs}`, `crates/nyris-daemon/src/db/usage_sources.rs`
; Test : `#[cfg(test)]`, `tests/usage_providers.rs`.

**Interfaces :**
- Consumes : table `usage_sources` (`0019`), `vault::resolve::auth` (J14d), `net::Usage::UsageSource { host, loopback }`
  (`private_ok` de R23).
- Produces : `sources::upsert(db, src) -> Result<(), UsageError>` (URL `https://` obligatoire **sauf** `loopback: true`
  où `http://127.0.0.1:<port>` est admis ; `fields_json` : chemins JSON de `used`, `limit`, `resets_at`, validés) ;
  `sources::probe(id)` ; `pooled::sum(provider, &[ProviderUsage]) -> ProviderUsage` (somme des comptes d'un même
  fournisseur, montrée dans l'élément Limites).
- [ ] **Step 1 : tests rouges** : `loopback_source_needs_declaration` (`http://127.0.0.1` sans `loopback` → refus
  `net_private_address`) ; `private_source_needs_private_ok` ; `source_fields_path_validated` ; `source_token_from_vault`
  ; `pooled_sums_accounts`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « usages : sources de quotas et quotas
  en commun ».

### Task 5 : versions et mises à jour des CLI d'agents

**Files :** Create `crates/nyris-daemon/src/agent_cli/{mod.rs,versions.rs,registry.rs,update.rs}` ; Test :
`#[cfg(test)]`, `crates/nyris-daemon/tests/agent_cli.rs` (neuf, faux binaires d'agent qui répondent à `--version`).

**Interfaces :**
- Consumes : `CATALOG` (J6a : commande et détection), `net::fetch(Usage::AgentRegistry)` (`registry.npmjs.org`,
  `formulae.brew.sh`), création de terminal de J2 (`TerminalCreate` dans l'espace donné), réglage `agents.cli_updates`
  (`notify` défaut | `off`, au registre de J14a).
- Produces : `versions::installed(agent) -> Option<String>` (commande `--version` de l'agent, 5 s, sortie analysée par
  motif semver) ; `registry::latest(agent) -> Option<(String, Manager)>` (gestionnaire déduit du chemin du binaire :
  `node_modules` → npm, `Cellar`/`Caskroom` → brew, sinon la commande de mise à jour propre de l'agent si Orca la
  connaît, sinon `unknown`) ; âge minimal d'une publication npm d'Orca (`agent-cli-npm-age-gate.ts`) repris ;
  `update::command(agent, manager) -> Vec<String>` ; `update::open_terminal(ws, argv) -> terminal_id` : terminal
  **visible** dans l'espace actif, la commande tapée et lancée comme une commande rapide, jamais `sudo` (manager qui
  l'exigerait → `unknown`, la page montre la commande à faire à la main) ; vérification une fois par jour, `off` → aucune
  ; `ExtrasChanged.agent_cli_update` une fois par version.
- [ ] **Step 1 : tests rouges** : `installed_version_parsed` ; `latest_from_npm_fixture` ; `npm_age_gate_hides_fresh` ;
  `brew_manager_detected` ; `cli_update_opens_visible_terminal` ; `cli_update_never_sudo` ; `cli_update_from_agent_refused`
  ; `cli_updates_off_never_checks` ; `new_version_pushed_once`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « CLI d'agents :
  versions et mises à jour ».

### Task 6 : statistiques OpenCode et Muse, flux, données de la carte

**Files :** Create `crates/nyris-daemon/src/usage/scan/{opencode.rs,muse.rs}` ; Modify `usage/scan/mod.rs`, la vue
`stats` du démon (J6d) ; Test : `#[cfg(test)]`, fixtures.

**Interfaces :** scan incrémental de J6d étendu à OpenCode (sessions d'OpenCode lues par copie instantanée, forme d'Orca
`opencode-usage/`) et à Muse (`muse-usage/`) ; flux : sessions par jour (tous agents) et PR ouvertes ou fusionnées
depuis un espace (cache des hébergeurs de J5d) ; `UsageCardData` → `UsageCard` (période, coût, jetons, agents, sessions,
PR ; aucun chemin, aucun nom de dépôt).
- [ ] **Step 0 :** vérifier qu'un encodeur PNG est au lock (`image` tiré par gpui) ; sinon la carte est rendue en PNG par
  le chemin de capture de gpui s'il existe, et l'écart est écrit.
- [ ] **Step 1 : tests rouges** : `opencode_stats_scanned` ; `muse_stats_scanned` ; `sessions_per_day` ;
  `prs_from_workspaces` ; `usage_card_has_no_paths`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « statistiques : OpenCode, Muse, flux ».

### Task 7 : magasins étrangers (lecture seule)

**Files :** Create `crates/nyris-daemon/src/foreign/{mod.rs,snapshot.rs,opencode.rs,cursor.rs,codex_state.rs}` ; Test :
`crates/nyris-daemon/tests/foreign.rs` (bases SQLite d'exemple créées par le test au schéma relevé dans Orca).

**Interfaces :** `snapshot::copy(src_db) -> TempDb` (copie de la base et de son `-wal` dans un dossier 0700 supprimé à
la fin, trois essais, forme de l'import d'Orca de J3) ; sources fermées : `opencode` (sessions du binder), `cursor`
(profil, compositions), `codex_state` (fils de la base d'état de Codex) ; chaque source rend des sessions au format du
panneau Sessions de J6e (lecture seule, origine affichée) ; `ForeignImport { dry_run }` → `ForeignReport`.
- [ ] **Step 1 : tests rouges** : `foreign_store_never_opened_in_place` (faux système de fichiers qui journalise les
  ouvertures : seule la copie est ouverte) ; `foreign_snapshot_removed` ; `opencode_sessions_read` ;
  `cursor_profile_read` ; `codex_state_threads_read` ; `foreign_dry_run_writes_nothing`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « magasins étrangers en
  lecture seule ».

### Task 8 : app — Comptes, Agents, `stats`, carte d'usage

**Files :** Modify les pages Comptes et Agents (J6b, J6d ; par `register_block` de J14a), la vue `stats` (J6d) ;
Create `crates/nyris-app/src/usage_card.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** page Comptes : un bloc par fournisseur (état, fenêtres, « Autoriser la lecture du jeton de <agent> »
pour `needs_consent`, « Usage indisponible » en texte atténué), comptes Antigravity, sources de quotas (ajout : URL,
chemins, jeton « Au coffre… », case « Source sur cette machine (boucle locale) », case « Réseau privé ») ; page Agents :
version installée, dernière, « Mettre à jour » (ouvre le terminal) ou commande à copier, réglage « Me prévenir » /
« Ne pas vérifier » ; vue `stats` : OpenCode, Muse, sessions par jour, PR ; « Carte d'usage… » : rendu hors écran
(gpui-kit) en PNG, « Copier » et « Enregistrer… ».
- [ ] **Step 1 : tests rouges** : `accounts_page_unavailable_not_amber` ; `consent_button_sends_consent` ;
  `source_form_loopback_checkbox` ; `agents_page_update_opens_terminal` ; `usage_card_png_rendered` (taille et en-tête
  PNG) ; `stats_lists_other_agents`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « app : usages, CLI d'agents, carte ».

### Task 9 : CLI, bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-cli/src/agent_extra.rs`, `crates/nyris-cli/guides/nyris-cli/agent-extra.md` ; Modify
`main.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `crates/nyris-cli/tests/agent_extra.rs`,
`crates/nyris-daemon/tests/agents_extra_e2e.rs`.

**Interfaces :** `nyris agent cli-updates [--apply <agent>]` (`--apply` : humain) ; `nyris usage sources
list|add|rm|probe` (`add` : le jeton passe par `nyris secret set`, jamais par la ligne de commande) ; `nyris sessions import
<source> [--dry-run]`.
- [ ] **Step 1 : tests rouges** : `cli_cli_updates_json`, `cli_apply_from_agent_exit_3`, `cli_usage_sources_add_no_token_arg`,
  `cli_sessions_import_dry_run`.
- [ ] **Step 2 :** bout en bout : faux agent npm périmé → `ExtrasChanged` → `CliUpdate` → terminal ouvert avec la
  commande ; faux fournisseur → élément Limites.
- [ ] **Step 3 :** notices (fichiers d'Orca repris) ; `docs/features.md` : l. 261, 310, 311, 313–318, 321 (bascule à la
  main gardée ; automatique → J14k3), 322, 326, 327, 329, 330, 352, 353, 355, 394 `[x]` ou `[~]` avec « fait (J14m1) »
  et, pour chaque usage sans compte réel, « non vérifié en réel ».
- [ ] **Step 4 :** portes ; porte Windows. **Step 5 :** commit « J14m1 : CLI, bout en bout, features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Intégrations par agent (hooks, transcriptions, ACP, racines) | J14m2, J14m3 (variantes 20–59 d'`AgentsExtraOp` si besoin) |
| Bascule automatique de compte (l. 321) et historique partagé de Codex | J14k3 |
| Mises à jour des CLI depuis le téléphone | relève de J11 ; J14k3 si reporté |

## Self-review

- **Couverture** : §5.19 « Usages et comptes » → 2, 3 ; OAuth de Claude → 3 ; « Statistiques » → 6, 8 ; « Sources de
  quotas » → 4, 8 ; « Mises à jour des CLI » → 5, 8, 9 ; « Magasins étrangers » → 7 ; `AgentsExtraOp` → 1 ; §5.23 → 4 ;
  CLI → 9. Hors J14m1 et nommés : agents par lots (m2, m3), voix (m4).
- **Types** : `Provider` (T2) implémenté par T3 ; `ProviderUsage` (T1) montré par T8 et poussé par T2 ; `CliVersion` (T1)
  produit par T5 ; `ForeignReport` (T1) par T7 ; numéros d'`AgentsExtraOp` 1–9 pris, 10–19 libres pour J14m1.
- **Écart tranché** : la lecture du trousseau de Claude passe par `keyring-core` (J10e) en lecture d'un service tiers (pas de
  `security` en ligne de commande, qui mettrait le secret dans une sortie de processus).
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
