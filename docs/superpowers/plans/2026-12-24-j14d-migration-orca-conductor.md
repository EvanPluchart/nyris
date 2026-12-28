# J14d — Migration depuis Orca et Conductor : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**. J14d (8 tâches) part de
`j3-projets` **après la fusion de J14c** et avance en parallèle de J14f. Le second fusionné garde les lignes des deux
(liste de la table de J14a). Numéros, codes, portées et **Global Constraints** : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** un assistant « Passer d'Orca à Nyris » réunit tous les imports depuis Orca, ceux de J3 à J13 et ceux de J14 :
- les réglages de `GlobalSettings` ;
- les raccourcis de `~/.orca/keybindings.json` ;
- les thèmes de terminal, les commandes rapides et les hôtes SSH ;
- les comptes d'agents, **listés seulement**.
Chaque domaine a son aperçu et sa case à cocher. L'import est idempotent et sûr s'il s'arrête en route. Les worktrees
de Conductor sont adoptés avec leurs scripts. `nyris import orca|conductor` fait de même en ligne de commande.

**Architecture :**
- **Démon** (`crates/nyris-daemon/src/projects/`) :
  - `orca_import.rs` (J3) : `DOMAINS` gagne `sshTargets`, et l'import devient « par domaine » ;
  - `orca_settings_map.rs` : correspondance de `GlobalSettings` ;
  - `orca_keymap_map.rs` : lecture de `keybindings.json` et table des actions ;
  - `orca_extras.rs` : thèmes de terminal, commandes rapides, hôtes SSH, comptes ;
  - `orca_provenance.rs` : provenance par clé ;
  - `conductor_import.rs`.
- **Seul le démon lit les données d'Orca et de Conductor.** Les domaines qu'il tient (commandes rapides, hôtes SSH,
  projets, réglages du démon) sont écrits par lui, une transaction par domaine. Les fichiers de l'app
  (`settings.json`, `keybindings.json`, `themes/`, `terminal-themes/`) sont écrits **par l'app**, en une fois, sur
  `AppApplyImport` relayé par `AppRelay` (J8a). C'est la règle « réglages écrits par l'app seule » (J10 §5.6).
- **App** : `crates/nyris-app/src/import_wizard/{mod.rs,domains.rs,conflicts.rs,finish.rs}`.
- **CLI** : `crates/nyris-cli/src/import.rs`.

**Tech Stack :** Rust 1.100.1, rusqlite 0.44, `serde_json`, `sha2` (au lock), `toml` (déjà lu par `suggest_setup`),
gpui 0.3. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.11, §5.29 (`nyris import orca|conductor`), §6 (`orca_import_settings`, `conductor_adopt`) ;
- §7 J14d ; §8.1 l. 772 ;
- §8.2 : J3 §5.6 et §8 (réglages et raccourcis d'Orca, Conductor), J6 §8 (sessions de Conductor) ;
- §9 décisions 17, 18.

Contrôle du constructeur : `.superpowers/sdd/j14-spec-builder-check.md` (durcissement de l'import).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/shared/settings/global-settings-types.ts` (clés de `GlobalSettings`) ;
- `src/main/keybindings/keybinding-file-parser.ts` (`version: 1`, `keybindings`, `platforms.{darwin,linux,win32}`,
  valeurs `null`/`false`/chaîne/tableau, BOM retiré) et les identifiants d'actions qu'il connaît ;
- `src/shared/remote-runtime/ssh/ssh-types.ts` (`SshTarget`) ;
- `src/shared/terminal/quick-commands/terminal-quick-command-types.ts` ;
- `src/main/persistence/profile-save-domains.ts` (domaine `sshTargets`) ;
- la forme de `TerminalCustomTheme` ;
- pour Conductor : l'import de `.conductor/settings.toml` déjà repris par J3c.
**Les formats viennent de cette source, jamais des données du propriétaire.** Aucun implémenteur ne lit
`~/Library/Application Support/orca`, `~/.orca`, `~/conductor`, `~/.claude`, `~/.codex` ou `~/.ssh` de sa machine. Les
tests construisent leurs exemples dans un `HOME` temporaire.

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- **Provenance** dans `daemon_settings`, clé `import.orca.provenance` : objet `{ "<clé Nyris>": "<sha256 de la valeur
  importée>" }`. Aucune table neuve, donc la migration `0020` réservée reste un trou.
- **Sans app** (CLI hors `--dry-run`, app fermée) : les domaines du démon sont importés. Les domaines qui écrivent un
  fichier de l'app sont sautés et nommés (`import_needs_app`, « Ouvrez Nyris pour importer les réglages, les raccourcis
  et les thèmes »).
- **`nyris project import-orca`** (J3) reste, caché, comme alias de `nyris import orca`.

## Numéros (bloc de J14d dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 652 `import_conductor`, 653 `orca_profile_probe` (les deux `SCOPE_LOCAL_ONLY`) | 654…655 |
| `Response` | 308 `conductor_import_report`, 309 `orca_profile_probe` | 310 |
| `Event` | 126 `import_progress` | — |
| `AppCommand` | 33 `app_apply_import`, 34 `app_open_import_wizard` | — |
| Champs ajoutés (J0–J13) | `ImportOrca` 430 `domains`, 431 `keybinding_orca_wins` ; `OrcaImportReport` 430 `domain_reports` | 432…439 |
| Migration | aucune (`0020` reste un trou) | — |

Capacité : `import.orca.v2` (`CAP_IMPORT_ORCA_V2`). Codes : `import_partial`, `import_needs_app` (sortie 1). Repris :
`orca_not_found`, `orca_busy`, `orca_unreadable` (J3).

## Global Constraints

Toutes celles de J14a, et en plus, mot pour mot de la spec §5.11 :
- « copie instantanée de `profile-state.db` et de son `-wal` (jamais d'ouverture du fichier d'Orca), trois essais, rien
  écrit chez Orca, idempotent, « Nyris fait foi après le premier import » (un réglage déjà changé dans Nyris n'est
  jamais écrasé) ».
- « Clés inconnues ou sans équivalent : listées dans l'aperçu (« non repris : … »), jamais silencieuses. » ; « clés
  inconnues montrées par **nom** seulement ».
- « noms de thèmes assainis (ni `..` ni `/`) ; alias SSH commençant par `-` refusés et `ssh --` partout ; la copie
  instantanée de `profile-state.db` va dans un dossier 0700 supprimé après l'import (elle contient les secrets
  d'Orca) ».
- « une transaction par domaine, `settings.json` écrit une seule fois ; provenance par clé ».
- Proxy : « adresse et exceptions ; jamais d'identifiant ». Hôtes SSH : « jamais de phrase de passe ». Comptes
  d'agents : « listés, jamais copiés ».
- Fin de cohabitation : « Nyris n'y touche jamais » (hooks d'Orca, CLI `orca`, service `orcad`).
- Conductor : « Aucune base de Conductor n'est lue. »
- **Garde des fichiers lus** : un fichier d'Orca ou de Conductor lu par le démon doit être un fichier ordinaire, jamais
  suivi par un lien symbolique (`symlink_metadata`), appartenir à l'utilisateur (Unix), et faire 1 Mio au plus (256 Kio
  pour `keybindings.json`). Sinon le domaine est refusé avec la raison.
- Aucune valeur d'Orca dans un journal ni dans une erreur : noms de clés et comptes seulement.

## Review Focus

1. **Un fichier d'Orca piégé.** `keybindings.json` lien symbolique vers `~/.ssh/id_ed25519`, fichier de 50 Mio,
   précédé d'un BOM, `version: 2`, action inconnue, binding vide : lien et taille refusés sans lecture du contenu ; BOM
   retiré ; version inconnue refusée ; le reste listé. → T3 (`keybindings_symlink_refused`, `keybindings_bounds`,
   `keybindings_bom_and_unknown`).
2. **Un nom ou un alias qui devient une commande ou un chemin.** Thème de terminal nommé `../../x` ; alias SSH
   `-oProxyCommand=…` ; hôte ou utilisateur qui commencent par `-` ; commande rapide de 1 Mio : assaini ou refusé, et
   `ssh --` dans chaque appel. → T4 (`terminal_theme_name_sanitized`, `ssh_alias_dash_refused`,
   `quick_command_bounds`).
3. **Un secret d'Orca qui traverse.** `httpProxyUrl` avec `user:pass@` (userinfo retiré, jamais journalisé) ;
   `opencodeSessionCookie`, `claudeManagedAccounts`, `agentDefaultEnv` : nommés au plus, jamais lus en valeur ni copiés ;
   la copie instantanée est supprimée même si l'import panique. → T2 (`proxy_userinfo_stripped`,
   `secret_keys_named_only`), T5 (`snapshot_dir_removed_on_failure`).
4. **Un import coupé en route.** Échec au troisième domaine : les deux premiers restent appliqués, l'aperçu le dit
   (`import_partial`), et une relance n'ajoute aucun doublon ; un réglage changé dans Nyris depuis l'import n'est pas
   écrasé. → T5 (`partial_import_safe_and_idempotent`), T2 (`nyris_wins_after_first_import`).
5. **Un worktree adopté hors du dossier de Conductor.** Lien symbolique sous `~/conductor/workspaces` vers un autre
   dépôt ; chemin `..` : jamais adopté (chemins canoniques comparés) ; les scripts lus ne sont pas approuvés d'office
   (confiance de J3). → T6 (`conductor_symlink_escape_refused`, `conductor_scripts_untrusted`).

---

### Task 1 : contrat (`ImportOrca` élargi, `ImportConductor`), capacité `import.orca.v2` (seule)

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14d T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14d' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Modify `proto/nyris/v1/{project.proto,daemon.proto,cli.proto}`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : `ImportOrca`, `OrcaImportReport`, `OrcaImportItem`, `OrcaImportBucket` (J3, `project.proto`) ; la table
  de J14a.
- Produces :
  - `project.proto`, section `// J14d` :
    - `ImportOrca` gagne `repeated string domains = 430;` (vide : tous ; noms : `projects`, `settings`, `keybindings`,
      `terminal_themes`, `quick_commands`, `ssh_targets`, `accounts`) et `repeated string keybinding_orca_wins = 431;`
      (actions pour lesquelles l'utilisateur a choisi Orca en cas de conflit) ;
    - `OrcaImportItem.kind` gagne, par commentaire, `setting`, `keybinding`, `terminal_theme`, `quick_command`,
      `ssh_target`, `account`, `unmapped` ;
    - `OrcaImportDomain { string name = 1; uint32 items = 2; bool applied = 3; string skipped_reason = 4; repeated
      string unmapped_keys = 5; string error = 6; }` (message neuf : 1–19) ;
    - `OrcaImportReport` gagne `repeated OrcaImportDomain domain_reports = 430;` ;
    - `ImportConductor { bool dry_run = 1; string root = 2; repeated string paths = 3; }` ;
    - `ConductorImportItem { string path = 1; string project_id = 2; string branch = 3; string setup_script = 4;
      string archive_script = 5; OrcaImportBucket bucket = 6; repeated string unsupported = 7; string error = 8; }` ;
    - `ConductorImportReport { bool dry_run = 1; string root = 2; repeated ConductorImportItem items = 3; repeated
      string warnings = 4; }` ;
    - `OrcaProfileProbe {}` (requête) et `OrcaProfileProbeResult { bool found = 1; string profile_id = 2; bool
      keybindings = 3; bool orca_running = 4; repeated string leftovers = 5; }` ;
    - `ImportProgress { string source = 1; string domain = 2; uint32 done = 3; uint32 total = 4; }`.
  - `daemon.proto` : 652 `ImportConductor import_conductor`, 653 `OrcaProfileProbe orca_profile_probe` ; 308, 309 ;
    126.
  - `cli.proto` : `AppApplyImport { string settings_patch_json = 1; string keybindings_json = 2; repeated
    ImportedTheme themes = 3; }`, `ImportedTheme { string name = 1; string ui_json = 2; string terminal_json = 3; }`,
    `AppOpenImportWizard { string source = 1; }` en `AppCommand` 33 et 34.
  - `server.rs` : `CAP_IMPORT_ORCA_V2 = "import.orca.v2"` ; 652 et 653 rendent `capability_missing` jusqu'à leur
    tâche.
  - `output.rs` : `import_partial`, `import_needs_app` → 1.
- [ ] **Step 0 :** numéros libres (652…655, 308…310, 126, `AppCommand` 33…34, champs 430…439 de `ImportOrca` et
  `OrcaImportReport`) ; J14c fusionné (`crates/nyris-runtime/src/names.rs` existe).
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` (652, 653 → `SCOPE_LOCAL_ONLY`) ;
  `import_orca_v1_compatible` (un `ImportOrca` sans `domains` décodé comme avant : tous les domaines de J3).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  scope import_orca_v1` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy du workspace ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « import : contrat ImportOrca par domaine, ImportConductor, import.orca.v2 ».

### Task 2 : correspondance de `GlobalSettings` (golden)

**Files :** Create `crates/nyris-daemon/src/projects/{orca_settings_map.rs,orca_provenance.rs}`,
`crates/nyris-daemon/tests/fixtures/orca/global-settings.json` ; Modify `crates/nyris-daemon/src/projects/orca_import.rs` ;
Test : `#[cfg(test)]` des deux fichiers, golden.

**Interfaces :**
- Consumes : `read_domains` (domaine `settings`, document `GlobalSettings`) ; `Paths::settings_path` (lecture seule
  de `settings.json` pour connaître la valeur actuelle) ; les requêtes du démon pour ses réglages (J14b `update_state`,
  autres relevées au Step 0) ; `daemon_settings` (J5a).
- Produces :
  - `orca_settings_map.rs` :
    - `pub(crate) enum Conv { Same, Bool, Num { min: f64, max: f64 }, Enum(&'static [(&'static str, &'static
      str)]), Color, ProxyUrl, ProxyBypass, Ignore }` ;
    - `pub(crate) enum Dest { App(&'static str /* clé pointée de settings.json */), Daemon(&'static str /* id du
      registre de J14c */) }` ;
    - `pub(crate) static MAP: &[(&str /* clé d'Orca */, Dest, Conv)]`. Version de la table en tête (`MAP_VERSION:
      u32 = 1`). Domaines couverts :
      - apparence : `theme`, `leftSidebarAppearanceMode`, `leftSidebarTintColor`, `leftSidebarTintOpacity`, `appIcon`,
        `appFontFamily` ;
      - terminal, police : `terminalFontFamily`, `terminalFontSize`, `terminalFontWeight`, `terminalLineHeight` ;
      - terminal, curseur : `terminalCursorStyle`, `terminalCursorBlink` ;
      - terminal, défilement : `terminalScrollSensitivity`, `terminalScrollbackRows` ;
      - terminal, affichage : `terminalBackgroundOpacity`, `terminalInactivePaneOpacity`,
        `terminalMinimumContrastRatio`, `terminalPaddingX`, `terminalPaddingY`, `terminalThemeLight`,
        `terminalThemeDark` ;
      - terminal, saisie : `terminalClipboardOnSelect`, `terminalRightClickToPaste`, `terminalMacOptionAsAlt`,
        `terminalFocusFollowsMouse`, `terminalAllowOsc52Clipboard` ;
      - terminal, shell : `terminalDefaultShell`, `terminalDefaultShellArgs`, `terminalWindowsShell` ;
      - éditeur : `editorAutoSave`, `editorAutoSaveDelayMs`, `editorMinimapEnabled`, `editorWordWrap`,
        `editorInlineBlame` ;
      - Markdown : `markdownDefaultViewMode` ;
      - git : `branchPrefix`, `branchPrefixCustom`, `autoRenameBranchFromWork` ;
      - notifications : `notifications` ;
      - mises à jour : `automaticUpdateMode`, `updateDelayDays` (noms exacts relevés au Step 0) ;
      - proxy : `httpProxyUrl` (`ProxyUrl`), `httpProxyBypassRules` (`ProxyBypass`) ;
      - liens et navigateur : `openLinksInApp`, `terminalLinkClickBehavior` ;
      - ignorée : `telemetry` (`Ignore`, listée « Nyris n'a pas de télémétrie »).
      Une clé dont la cible n'existe pas encore dans Nyris (Step 0) n'est pas dans `MAP` : elle passe en « non
      repris ».
    - `pub(crate) fn convert(doc: &serde_json::Map<String, Value>) -> SettingsImport`. Il ne lit en valeur **que les
      clés de `MAP`**. Toute autre clé est rangée par **nom** dans `unmapped` (triée). Les clés qui portent un secret
      ou un identifiant (`opencodeSessionCookie`, `*ManagedAccounts*`, `agentDefaultEnv`,
      `nativeChatShellEnvironmentVariables`, `minimax*`, `antigravityGoogleSignIn`, `hostSettingOverrides`, et tout
      nom qui contient `token`, `secret`, `cookie`, `password` ou `key` sans casse) sont rangées dans
      `unmapped_sensitive` : nom seul, jamais montrées autrement que « 1 réglage d'identifiants non repris ».
    - `ProxyUrl` : URL analysée ; userinfo retiré ; schéma `http`, `https` ou `socks5` seulement ; sinon non repris,
      avec la raison.
    - `SettingsImport { app_patch: Map<String, Value>, daemon: Vec<(String, Value)>, items: Vec<OrcaImportItem>,
      unmapped: Vec<String>, unmapped_sensitive: usize }`.
  - `orca_provenance.rs` :
    - `pub(crate) fn load(db) -> BTreeMap<String, String>` et `pub(crate) fn record(db, key, value: &Value)` (sha256
      du JSON canonique, c'est-à-dire aux clés triées) ;
    - `pub(crate) fn decide(key, current: Option<&Value>, imported: &Value, prov) -> Decision { Import, Update, Keep
      }`. Valeur absente dans Nyris → `Import`. Valeur actuelle dont l'empreinte est celle de la provenance (jamais
      changée dans Nyris) → `Update`. Sinon `Keep` (« changé dans Nyris, gardé »).
- [ ] **Step 0 :**
  - relever dans la source MIT d'Orca les noms exacts des clés de mise à jour et le type de `notifications` ;
  - relever les clés de `settings.json` de Nyris visées (registre de J14c, `registry.rs`) et les réglages du démon qui
    existent (proxy : relever si un plan l'a déjà posé ; sinon « non repris »).
- [ ] **Step 1 : tests rouges** :
  - `orca_settings_golden` (`global-settings.json` d'exemple, écrit à la main depuis les types d'Orca → `app_patch`,
    `daemon`, `unmapped` attendus, en fichiers golden) ;
  - `proxy_userinfo_stripped` (`http://u:p@proxy:3128` → `http://proxy:3128` ; aucune trace de `u:p` dans
    `items`, `unmapped` ni le journal capturé) ;
  - `secret_keys_named_only` (la valeur d'`opencodeSessionCookie` n'apparaît dans aucune sortie : recherche des
    octets) ;
  - `nyris_wins_after_first_import` (import, changement dans Nyris, nouvel import → `Keep`) ;
  - `reimport_updates_untouched` (valeur d'Orca changée, Nyris inchangé → `Update`) ;
  - `bounds_enforced` (`terminalFontSize: 500` → non repris, avec la raison).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  orca_settings proxy_userinfo secret_keys nyris_wins reimport_updates bounds_enforced` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « import Orca : correspondance des réglages, provenance ».

### Task 3 : `keybindings.json` d'Orca

**Files :** Create `crates/nyris-daemon/src/projects/orca_keymap_map.rs`,
`crates/nyris-daemon/tests/fixtures/orca/keybindings*.json` ; Test : `#[cfg(test)]`, golden.

**Interfaces :**
- Consumes : la liste des commandes du registre de J1 (identifiants de `crates/nyris-app/src/commands.rs`, recopiés en
  table côté démon, avec un test de l'app qui vérifie la table, T5) ; le format d'Orca (source MIT).
- Produces :
  - `pub(crate) fn read(home: &Path) -> Result<OrcaKeymap, v1::Error>`. Il lit `<home>/.orca/keybindings.json` et
    applique, dans l'ordre :
    1. `symlink_metadata` : un fichier ordinaire, sinon refus ;
    2. propriétaire = utilisateur (Unix) ;
    3. ≤ 256 Kio ;
    4. BOM UTF-8 retiré ;
    5. JSON (commentaires refusés, comme Orca) ;
    6. `version == 1`, sinon refus (« format de raccourcis d'Orca inconnu ») ;
    7. racine : `$schema`, `version`, `keybindings`, `platforms`, `migrations`. Une autre clé est listée et ignorée.
  - Valeurs : `null` ou `false` (retrait du raccourci) ; une chaîne ; un tableau de chaînes (16 au plus, chacune de
    64 caractères au plus).
  - Plateforme courante seulement : `platforms.darwin`, `linux` ou `win32`, appliquée par-dessus la section commune.
  - `pub(crate) static ACTIONS: &[(&str /* action d'Orca */, &str /* commande Nyris */)]` (table versionnée).
  - `pub(crate) fn to_nyris(binding: &str, mac: bool) -> Option<String>` : `Mod` devient `cmd` sous macOS et `ctrl`
    ailleurs ; `Shift`, `Alt` et `Ctrl` sont traduits ; la touche suit la forme des raccourcis de gpui
    (`cmd-shift-p`). Une forme illisible → `None`, listée.
  - `OrcaKeymap { bindings: Vec<(String /* commande */, Vec<String>)>, unbound: Vec<String>, unknown_actions:
    Vec<String>, unreadable: Vec<String> }`.
- [ ] **Step 0 :** recopier, depuis `keybinding-file-parser.ts` et les fichiers de définitions qu'il importe (MIT),
  la liste des identifiants d'actions d'Orca, et leur donner un équivalent Nyris quand il existe (`worktree.quickOpen`
  → ouverture rapide de J1, `app.settings` → Réglages, …). Les actions sans équivalent restent hors table : elles
  seront listées.
- [ ] **Step 1 : tests rouges** :
  - `keymap_golden` ;
  - `keybindings_symlink_refused` (lien vers un fichier de test : rien lu, la cible n'est même pas ouverte, ce que
    vérifie un compteur d'ouvertures sous `cfg(test)`) ;
  - `keybindings_bounds` (256 Kio + 1, 17 bindings, binding de 65 caractères) ;
  - `keybindings_bom_and_unknown` (BOM retiré, action inconnue listée, `version: 2` refusé) ;
  - `platform_overrides_common` ;
  - `mod_maps_per_os`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 keymap_
  keybindings_ platform_overrides mod_maps` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « import Orca : raccourcis de keybindings.json ».

### Task 4 : thèmes de terminal, commandes rapides, hôtes SSH, comptes listés

**Files :** Create `crates/nyris-daemon/src/projects/orca_extras.rs` ; Modify
`crates/nyris-daemon/src/projects/orca_import.rs` (`DOMAINS` gagne `sshTargets`) ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/orca_import.rs`.

**Interfaces :**
- Consumes :
  - `read_domains` (domaines `settings` et `sshTargets`) ;
  - `sanitize_theme_name` (`nyris-runtime/src/names.rs`, J14c) ;
  - la forme des thèmes de terminal de J2c2 ;
  - `quick_command_set` et `quick_command_import` (J11f) ;
  - `ssh_targets` et `ssh_target_add` (J11i), et le garde des alias de J11i.
- Produces :
  - `pub(crate) fn terminal_themes(doc) -> Vec<(String /* nom assaini */, Value /* thème Nyris */)>`.
    `terminalCustomThemes` est lu selon le type `TerminalCustomTheme` d'Orca (Step 0) et converti au format de J2c2.
    Nom refusé par `sanitize_theme_name` → listé, non repris. 64 thèmes au plus.
  - `pub(crate) fn quick_commands(doc) -> Vec<QuickCommandDraft>`. Il lit `terminalQuickCommands` : les genres
    `command` et `agent-prompt` d'Orca, vers les genres de J11f. Bornes de J11f : titre de 1 à 80 caractères, corps de
    1 à 4 000, 200 au plus. Les doublons (titre et corps égaux à une commande existante) sont sautés. Une portée de
    projet inconnue devient globale (règle de J11f).
  - `pub(crate) fn ssh_targets(domain: &Value) -> Vec<SshTargetDraft>`. Pour chaque `SshTarget` :
    - alias = `configHost` s'il existe, sinon `label` assaini ;
    - `host`, `port`, `username` ; `identityFile` gardé comme chemin, jamais lu ; rebond si présent ;
    - **refus** si l'alias, l'hôte ou l'utilisateur commence par `-`, contient un espace ou un caractère de contrôle ;
    - `owner` interne d'Orca (cibles cachées) sauté ;
    - doublons (hôte, utilisateur, port) sautés ;
    - toujours importé par les fonctions de J11i, qui appellent `ssh --`.
  - `pub(crate) fn accounts(doc) -> Vec<(String /* agent */, usize /* nombre */)>`. Il lit **la longueur seule** de
    `claudeManagedAccounts` et `codexManagedAccounts`. Item `account` « 2 comptes Claude dans Orca : leurs
    identifiants restent où la CLI les a mis ».
  - Chaque domaine du démon (commandes rapides, hôtes SSH) est écrit dans **sa** transaction.
- [ ] **Step 0 :**
  - lire dans la source MIT d'Orca le type `TerminalCustomTheme` et les champs de rebond de `SshTarget` ;
  - vérifier si `quick_command_import` de J11f lit déjà `terminalQuickCommands` d'Orca. Si oui, le reprendre au lieu de
    `quick_commands` ci-dessus.
- [ ] **Step 1 : tests rouges** :
  - `terminal_theme_name_sanitized` (`../../x`, `a/b`) ;
  - `terminal_theme_convert` (golden) ;
  - `quick_command_bounds` (corps de 1 Mio refusé ; 201e sautée) ;
  - `quick_command_dedup` ;
  - `ssh_alias_dash_refused` (`-oProxyCommand=x`, utilisateur `-x`) ;
  - `ssh_internal_owner_skipped` ;
  - `accounts_count_only` (le contenu des comptes n'apparaît dans aucune sortie).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  terminal_theme quick_command ssh_ accounts_count` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « import Orca : thèmes de terminal, commandes rapides, hôtes SSH, comptes ».

### Task 5 : assistant « Passer d'Orca à Nyris » (aperçu par domaine, imports de J3 à J13 réunis, fin de cohabitation)

**Files :**
- Create `crates/nyris-app/src/import_wizard/{mod.rs,domains.rs,conflicts.rs,finish.rs}`,
  `crates/nyris-daemon/tests/orca_import_settings.rs` ;
- Modify `crates/nyris-daemon/src/projects/orca_import.rs` (`import_with` par domaine), `crates/nyris-daemon/src/server.rs`,
  `crates/nyris-app/src/settings_window/general.rs`, la barre de gauche (état vide), `crates/nyris-app/src/main.rs`
  (gestion d'`AppApplyImport`) ;
- Test : `#[cfg(test)]` de l'assistant (`TestAppContext`), `tests/orca_import_settings.rs`.

**Interfaces :**
- Consumes :
  - `snapshot_copy`, `read_domains`, `plan`, `apply`, `import_with`, `Scratch` (J3) ;
  - T2, T3, T4 ;
  - les imports existants, relevés au Step 0 : défauts de notifications (J6c), éléments liés (J10e), bots et
    automatisations (J13) ;
  - `AppRelay::send` (J8a) ; `keymap/conflicts.rs` (app) ; `registry.rs` (J14c) ;
  - le lecteur des configurations de hooks des agents (J6a).
- Produces :
  - Démon, `ImportOrca` (`domains`, `keybinding_orca_wins`) :
    1. copie instantanée (J3, 3 essais) dans un `Scratch` 0700, supprimé en sortie **et** en cas de panique : le
       `Drop` de J3 et un `catch_unwind` autour de l'import ;
    2. puis, pour chaque domaine choisi, dans l'ordre `projects`, `quick_commands`, `ssh_targets`, `settings`,
       `keybindings`, `terminal_themes`, `accounts` : aperçu (`dry_run`) ou application ;
    3. un domaine du démon s'applique dans sa transaction ; son échec est rangé dans `domain_reports[i].error` et
       **n'annule pas** les domaines déjà faits. Le rapport porte alors `import_partial` ;
    4. les domaines de l'app (`settings` pour sa partie app, `keybindings`, `terminal_themes`) sont réunis en **un**
       `AppApplyImport`, envoyé une fois par `AppRelay::send(…, 30_000)`. Sans app : domaines sautés,
       `skipped_reason = "import_needs_app"` ;
    5. `ImportProgress` par domaine ;
    6. provenance enregistrée pour chaque clé réellement écrite (après la réponse de l'app).
  - `OrcaProfileProbe` → `found`, `profile_id`, `keybindings` (fichier présent), `orca_running` (verrou de J3), et
    `leftovers` (noms seulement) :
    - hooks d'Orca dans les configurations d'agents (lecteur de J6a, entrées dont la commande contient `orca`) ;
    - `orca` dans le `PATH` ;
    - service `orcad` (plist launchd, unité systemd ou tâche planifiée, par nom de fichier).
  - App, `AppApplyImport` :
    - fusionne `settings_patch_json` dans `settings.json` et l'écrit **une fois** ;
    - fusionne les raccourcis dans `keybindings.json` : Nyris gagne, sauf pour les actions de
      `keybinding_orca_wins` ;
    - écrit les thèmes dans `themes/` et `terminal-themes/` (noms déjà assainis, revérifiés) ;
    - répond `AppCommandDone`.
  - Assistant (fenêtre modale, textes en français) :
    1. « Passer d'Orca à Nyris » : profil trouvé, Orca ouvert ou non ;
    2. un aperçu par domaine, chacun avec sa case : nouveaux, connus, « changé dans Nyris, gardé », « non repris :
       … » (noms), comptes listés. Les imports de J3 (projets, groupes, espaces, confiance, barre), J6c, J10e et J13
       apparaissent comme domaines, appelés en `dry_run` par leurs requêtes ;
    3. conflits de raccourcis (`keymap/conflicts.rs`) : « Garder Nyris » par défaut, ou « Prendre Orca » ;
    4. import, avec la progression ;
    5. **fin de cohabitation** : ce qui reste d'Orca (`leftovers`) et « Ouvrir le désinstallateur d'Orca » (ouvre
       l'app ou le dossier d'Orca ; Nyris n'y touche jamais).
  - Entrées : Réglages > Général « Importer depuis Orca… » ; état vide de la barre de gauche si `found` ;
    `AppOpenImportWizard`.
  - Test de l'app : `orca_actions_table_matches_commands` (chaque commande Nyris visée par `ACTIONS` de T3 existe dans
    `commands.rs`).
- [ ] **Step 0 :** relever les requêtes d'import des défauts de notifications (J6c), des éléments liés (J10e) et des
  bots et automatisations (J13) : `grep -n "Import\|import_" proto/nyris/v1/*.proto`.
- [ ] **Step 1 : tests rouges** :
  - `orca_import_settings` (§6, démon réel, `HOME` temporaire, `profile-state.db` d'exemple fait par le test, faux
    app qui répond à `AppApplyImport`). Copie instantanée, aperçu, import, relance sans changement, et un réglage déjà
    changé dans Nyris gardé ;
  - `partial_import_safe_and_idempotent` (échec forcé au domaine `ssh_targets` : `projects` et `quick_commands`
    restent ; relance → aucun doublon) ;
  - `snapshot_dir_removed_on_failure` (panique forcée sous `cfg(test)` : le dossier n'existe plus) ;
  - `no_app_skips_app_domains` ;
  - `settings_written_once` (le faux app reçoit un seul `AppApplyImport`) ;
  - `wizard_flow` (app : aperçu, conflit, fin de cohabitation) ;
  - `orca_actions_table_matches_commands`.
- [ ] **Step 2 :** construction comme en T1, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p
  nyris-daemon -p nyris-app -- --test-threads=3 orca_import_settings partial_import snapshot_dir no_app_skips
  settings_written_once wizard_flow orca_actions_table` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « import Orca : assistant par domaine, fin de cohabitation ».

### Task 6 : Conductor (worktrees adoptés, scripts)

**Files :** Create `crates/nyris-daemon/src/projects/conductor_import.rs`, `crates/nyris-daemon/tests/conductor.rs` ;
Modify `crates/nyris-daemon/src/server.rs`, `crates/nyris-app/src/import_wizard/mod.rs` (« Importer depuis
Conductor ») ; Test : `tests/conductor.rs`.

**Interfaces :**
- Consumes :
  - `parse_worktree_list` et `WorktreeEntry` (`crates/nyris-daemon/src/projects/git.rs`, J3 : lecture de `git
    worktree list --porcelain -z`) ;
  - `suggest_setup(root)` (`projects/config.rs`, J3c : `.conductor/settings.toml`, `settings.local.toml`,
    `conductor.json`) ;
  - `Checkout.shown_external_paths` et `ProjectUpdate` (J3) ;
  - la confiance des scripts (J3) ; le scan des sessions de J6d.
- Produces :
  - `ImportConductor { dry_run, root, paths }`. Les étapes :
    1. `root` vide → réglage `import.conductor.root` de `daemon_settings`, sinon `~/conductor/workspaces` (Step 0) ;
    2. `root` canonique : refus s'il n'existe pas, s'il n'est pas un dossier, ou s'il est un lien vers hors de `HOME` ;
    3. pour chaque projet connu de Nyris : `git worktree list` de son dépôt, puis garder les worktrees dont le chemin
       **canonique** est sous `root` canonique. Un lien symbolique qui sort de `root` est refusé, et listé ;
    4. pour chacun : branche, `setup_script` et `archive_script` lus par `suggest_setup`, et `unsupported`
       (`run`, `run_mode`, `auto_run_after_setup`, `environment_variables`, `file_include_globs` : noms seulement,
       comme J3c) ;
    5. hors `dry_run` : chemins choisis (`paths`, sinon tous) ajoutés à `shown_external_paths` du checkout. Une
       transaction par projet ; un projet en échec n'annule pas les autres ;
    6. **les scripts lus ne sont pas approuvés d'office** : ils passent par la confiance de J3 au premier lancement.
       L'aperçu le dit : « scripts à approuver » ;
    7. aucune base de Conductor n'est lue ; les sessions d'agent sont retrouvées par le scan de J6d.
- [ ] **Step 0 :** vérifier dans la documentation publique de Conductor le dossier par défaut de ses espaces
  (`~/conductor/workspaces` est *à vérifier*, spec §5.11). Écrire la source en commentaire. Sans source, garder la
  valeur et la rendre visible dans l'assistant (« Dossier de Conductor : … Changer »).
- [ ] **Step 1 : tests rouges** :
  - `conductor_adopt` (§6) : dépôt de test, deux worktrees sous un faux `root`, un ailleurs. Les deux sont proposés
    puis adoptés (`shown_external_paths`), le troisième jamais ;
  - `conductor_symlink_escape_refused` ;
  - `conductor_scripts_untrusted` ;
  - `conductor_unsupported_listed` ;
  - `conductor_idempotent`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test conductor --
  --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « import : adoption des worktrees de Conductor et de leurs scripts ».

### Task 7 : CLI `import orca|conductor`

**Files :** Create `crates/nyris-cli/src/import.rs`, `crates/nyris-cli/tests/import.rs` ; Modify
`crates/nyris-cli/src/main.rs` ; Test : `tests/import.rs`.

**Interfaces :**
- Consumes : `ImportOrca`, `ImportConductor`, `OrcaProfileProbe` (T1) ; `output.rs` (J8a) ; le rendu de rapport de
  `project import-orca` (J3, `bucket_name`).
- Produces (formes du §5.29) :
  - `nyris import orca [--dry-run] [--only <domaine,…>] [--orca-wins <action,…>] [--user-data <dossier>] [--json]`.
    Le rapport donne, par domaine : nombre, appliqué, sauté avec la raison, noms « non repris ». Les comptes sont
    listés.
  - `nyris import conductor [--dry-run] [--root <dossier>] [--path <worktree>…] [--json]`.
  - `nyris project import-orca` reste, caché, et appelle `import orca` avec les domaines de J3.
  - Depuis un agent, hors `--dry-run` → 3 (`confirmation_required`) : l'import écrit des réglages et adopte des
    dossiers.
  - Sorties : 0 ; 1 pour `import_partial` (rapport imprimé quand même), `import_needs_app` et `orca_*`.
- [ ] **Step 1 : tests rouges** :
  - `cli_import_orca_dry_run_json` (golden) ;
  - `cli_import_partial_exit_1` ;
  - `cli_import_agent_refused` (terminal marqué → 3) ;
  - `cli_import_conductor_dry_run` ;
  - `cli_project_import_orca_alias`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test import --
  --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « CLI : nyris import orca et conductor ».

### Task 8 : bout en bout, `features.md`

**Files :** Modify `docs/features.md`, `packaging/notices/manual.md` (valeurs d'Orca reprises par J14d : tables de
correspondance), `THIRD_PARTY_NOTICES.md` (régénéré) ; Test : `crates/nyris-daemon/tests/orca_import_settings.rs`
(scénario complet).

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - Bout en bout (démon réel, `HOME` temporaire, faux app). Un profil Orca d'exemple complet :
    - projets, réglages, `keybindings.json`, thèmes, commandes rapides, hôtes SSH, comptes ;
    - `nyris import orca --dry-run` → aperçu ;
    - import → chaque domaine appliqué ;
    - relance → rien de neuf ;
    - un dossier de Conductor → adoption.
  - Relecture : `git grep -n "Application Support/orca\|\.orca/" crates/*/tests` ne doit trouver que des chemins sous
    un `HOME` temporaire.
- [ ] **Step 1 :** écrire le scénario → FAIL tant qu'un domaine manque à l'aide de test.
- [ ] **Step 2 :** compléter l'aide d'exemples.
- [ ] **Step 3 : suite complète, une fois** :
  - `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` ;
  - clippy du workspace ; clippy Windows du démon ; `cargo fmt --all --check` ; `nyris-release notices --check`.
- [ ] **Step 4 :** `docs/features.md` (table ci-dessous).
- [ ] **Step 5 :** commit « J14d : bout en bout, features.md ».

## `docs/features.md` : lignes de J14d

| Ligne | Après J14d | Tâche |
|---|---|---|
| 772 import des raccourcis et réglages d'Orca, migration depuis Conductor | `[x]` « assistant par domaine : réglages, raccourcis, thèmes de terminal, commandes rapides, hôtes SSH, comptes listés ; worktrees et scripts de Conductor adoptés ; `nyris import orca\|conductor` (J14d) » | 2–7 |

Reports tenus ici, sans case propre :
- J3 §5.6 et §8 (réglages et raccourcis d'Orca, Conductor) → T2, T3, T6 ;
- J6 §8 (sessions de Conductor, par le scan de J6d) → T6.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Clés d'Orca dont la cible Nyris n'existait pas à J14d (proxy si absent, voix, WSL…) : ajout à `MAP` quand la cible arrive | J14j, J14s, plan du proxy |
| Import des profils de navigateur d'Orca | J14q |
| Désinstallation de Nyris sans toucher Orca | J14f |

## Self-review

- **Couverture** :
  - §5.11 : assistant → 5 ; règles de J3 (copie, essais, idempotence, Nyris fait foi) → 2, 5 ; réglages → 2 ; thèmes
    de terminal → 4 ; raccourcis → 3, 5 ; commandes rapides → 4 ; hôtes SSH → 4 ; comptes → 4 ; durcissement → 2 à 6 ;
    fin de cohabitation → 5 ; Conductor → 6 ;
  - §5.29 CLI → 7 ;
  - §6 : `orca_import_settings` → 5, `conductor_adopt` → 6 ;
  - §7 J14d : huit tâches, une pour une.
- **Types** : `MAP`, `Conv`, `Dest`, `convert`, `SettingsImport` (2) ; `decide`, `record` (2) ; `read`, `ACTIONS`,
  `to_nyris`, `OrcaKeymap` (3) ; `terminal_themes`, `quick_commands`, `ssh_targets`, `accounts` (4) ;
  `OrcaImportDomain`, `ConductorImportItem`, `AppApplyImport` (1, 5, 6). Mêmes noms d'une tâche à l'autre.
- **Numéros** : dans le bloc de J14d ; réserve 654…655, 310, champs 432…439 ; migration `0020` laissée en trou.
- **Review Focus** : cinq lignes, chacune avec ses tests.
- **Proportion** : règles, bornes et signatures ; aucun corps de fonction.
