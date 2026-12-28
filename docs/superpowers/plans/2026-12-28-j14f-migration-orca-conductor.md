# J14f — Migration depuis Orca et Conductor : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de la chaîne de sortie (spec §10.1). Part de J14a et J14e fusionnés ; tourne en parallèle de J14c et
J14h. Numéros : table de `2026-12-28-j14a-socle.md` (`Request` 399, `ImportOrca` 44, `OrcaImportReport` 45, capacité
`import.orca.v2` ; réponse de `ImportConductor` : `OrcaImportReport`, `Response` 15 existante).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14F`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « quitter Orca en un geste : réglages, raccourcis, commandes rapides, thèmes, en plus des projets de J3 ; un
aperçu, puis l'import ; Orca reste intact ; adopter les worktrees de Conductor » (spec §1, §5.11).

**Architecture :**
- **Protocole** : `project.proto` : `ImportOrca` 44 `repeated string domains`, `OrcaImportReport` 45 `repeated
  OrcaDomainReport domains` ; section `// J14f (import.orca.v2)` de `settings.proto` : `OrcaDomainReport`,
  `ImportConductor` ; `Request` 399 `import_conductor`.
- **Démon** : `crates/nyris-daemon/src/projects/orca_import.rs` (J3, étendu par domaines) ; module neuf
  `crates/nyris-daemon/src/import/{mod.rs,orca_settings_map.rs,orca_keymap_map.rs,orca_themes.rs,orca_quick.rs,
  provenance.rs,conductor.rs}` ; `db/provenance.rs` (table `settings_provenance` de `0019`).
- **App** : `crates/nyris-app/src/import_wizard/{mod.rs,preview.rs,finish.rs}` (assistant « Passer d'Orca à Nyris ») ;
  page Général (J14e) ; état vide de la barre de gauche (J3b).
- **CLI** : `crates/nyris-cli/src/import.rs` (J3 a `import orca` ? Step 0) : `--only`, `import conductor`.

**Tech Stack :** Rust 1.100.1 ; rusqlite (lecture de la copie instantanée, comme J3) ; `toml` 0.8 (au lock, Conductor) ;
`serde_json`. Aucun crate neuf.

**Spec :** §2 objectif 6 ; §5.11 en entier ; §5.2 (`SettingsPatch`) ; §5.22 ligne J14f ; §5.23
(`settings_provenance`) ; §5.24 lignes J14f ; §7 (assistant) ; §9 (`orca_settings_map_golden`) ; §11.1 l. 772 ; §11.2
(J1 §8, J3 §5.6, §8 Conductor, J6 §8 sessions Conductor).

**Sources (MIT) :** Orca `aa011193` : `src/main/persistence/profile-save-domains.ts`, `profile-state/database/
profile-state-database-schema.ts` (`profile_state_documents`, `profile_state_document_parts`, domaine `settings`),
`src/shared/settings/global-settings-types.ts` (clés), `src/main/keybindings/{keybinding-file,
keybinding-file-parser}.ts` (`version: 1`, `keybindings`, `platforms`), `src/shared/workspace-setup/
setup-script-import-conductor.ts` (`.conductor/settings.toml`, `settings.local.toml`, `conductor.json`). Aucune donnée
d'Orca lue sur une machine : tests sur fichiers d'exemple écrits à la main (fixtures existantes de J3 :
`crates/nyris-daemon/tests/fixtures/orca_schema.sql`).

## Amendements de la relecture (spec §14, font foi sur les tâches)

- **R34** : une clé **déjà présente** dans `settings.json` n'est jamais écrasée, au premier import comme aux suivants (l'aperçu la montre « gardée ») ; la provenance est écrite après le fichier ; un écart se rattrape au démarrage (test `first_import_keeps_existing_keys`, `provenance_catch_up_after_crash`).
- **R11** : `OrcaDomainReport` est défini dans `project.proto` (section `// J14f`), jamais dans `settings.proto` ; `settings.proto` importe `project.proto` pour `ImportConductor`, l'inverse jamais.
- **R8** : le patch des réglages écrit par nom pointé ; les raccourcis par `ReplaceDocument` (`PatchOp { key: "" }`) avec `expected_revision`.

## Carte du parallélisme

Ordre : **1 → 2 → (3 ∥ 4 ∥ 5) → 6 → 7 → 8 → 9**.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{project,settings,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon | 2 | `projects/orca_import.rs`, `import/{mod,provenance}.rs`, `db/provenance.rs` |
| 3 | démon | 3, 4, 5 | `import/{orca_settings_map,orca_keymap_map,orca_themes,orca_quick}.rs` |
| 4 | démon | 6 | `import/conductor.rs` |
| 5 | app | 7 | `nyris-app/src/import_wizard/*`, page Général, barre |
| 6 | CLI | 8 | `nyris-cli/src/import.rs` |
| 7 | seule | 9 | bout en bout, notices, `features.md` |

## Global Constraints

- « copie instantanée de `profile-state.db` et de son `-wal` dans un dossier 0700 supprimé après l'import (elle contient
  des secrets d'Orca), jamais d'ouverture du fichier d'Orca, trois essais, rien écrit chez Orca, idempotent, « Nyris
  fait foi après le premier import » : un réglage déjà changé dans Nyris n'est jamais écrasé ».
- `not_carried` : **noms** des clés seulement, jamais leurs valeurs ; `telemetry` ignoré ; proxy sans identifiant.
- Réglages écrits par **un seul** `SettingsPatch` ; raccourcis par `SettingsPatch { doc: KEYBINDINGS }` ; conflits
  résolus en faveur de Nyris sauf choix contraire.
- Provenance : `settings_provenance (doc, key, source='orca', value_sha256)` ; une clé dont la valeur actuelle n'a plus
  l'empreinte importée « a changé dans Nyris » et n'est jamais réécrite.
- Noms de thèmes assainis (ni `..` ni `/`).
- Comptes d'agents listés, jamais copiés ; hôtes SSH hors de J14f.
- Conductor : aucune base de Conductor lue ; racine `import.conductor_root` (défaut `~/conductor/workspaces`, *à
  vérifier* en Step 0 de la tâche 6).
- Gestes humains : import (hors `--dry-run`) : sortie 3 depuis un agent.
- Portes de J14a ; porte Windows (tâches 2–6).

## Review Focus

1. **Un réglage changé dans Nyris après un premier import n'est jamais réécrit par un second.** → tâche 2
   (`reimport_never_overwrites_changed_key`).
2. **Rien n'est écrit chez Orca et la copie instantanée disparaît**, même en cas d'erreur. → tâche 2
   (`orca_dir_untouched`, `snapshot_dir_removed_on_error`).
3. **Aucune valeur de clé non reprise n'apparaît dans le rapport.** → tâche 3 (`not_carried_lists_names_only`).
4. **Un conflit de raccourci garde celui de Nyris par défaut.** → tâche 4 (`keymap_conflict_keeps_nyris`).

---

### Task 1 : contrat `import.orca.v2` et `ImportConductor`

**Files :** Modify `proto/nyris/v1/{project.proto,settings.proto,daemon.proto}`, `nyris-protocol`, `client.rs`,
`server.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** `ImportOrca` 44 `repeated string domains` (vide → `projects` seul, comportement de J3) ;
`OrcaDomainReport { string domain = 1; uint32 new = 2; uint32 known = 3; uint32 skipped = 4; repeated string
not_carried = 5; repeated string conflicts = 6; }` ; `OrcaImportReport` 45 `repeated OrcaDomainReport domains` ;
`ImportConductor { bool dry_run = 1; string root = 2; }` → `OrcaImportReport` (`profile_id = "conductor"`) ;
`Request` 399 ; `CAP_IMPORT_ORCA_V2 = "import.orca.v2"` ; domaines : `projects`, `settings`, `keybindings`,
`terminal_themes`, `quick_commands`, `notifications`, `agent_accounts`.
- [ ] **Step 0 :** `grep -nE "= 44;|= 45;"` dans `ImportOrca` et `OrcaImportReport` → libres.
- [ ] **Step 1 : tests rouges** : `import_orca_v2_roundtrip`, `old_client_imports_projects_only`,
  `import_conductor_needs_cap`, `import_from_agent_needs_human`. **Step 2–4 :** → FAIL ; écrire ; → PASS ; portes.
  **Step 5 :** commit « protocole : import.orca.v2 ».

### Task 2 : domaines, provenance, copie instantanée commune

**Files :** Modify `crates/nyris-daemon/src/projects/orca_import.rs` ; Create `crates/nyris-daemon/src/import/{mod.rs,
provenance.rs}`, `crates/nyris-daemon/src/db/provenance.rs` ; Test : `crates/nyris-daemon/tests/orca_import_v2.rs`.

**Interfaces :** `pub trait Domain { fn name(&self) -> &'static str; fn preview(&self, snap: &OrcaSnapshot, nyris:
&NyrisView) -> DomainPreview; fn apply(&self, preview: &DomainPreview, w: &mut ImportWriter) -> Result<OrcaDomainReport,
ImportError>; }` ; `OrcaSnapshot` (copie instantanée de J3 réutilisée, lecture du document `GlobalSettings` du domaine
`settings` reconstitué depuis `profile_state_document_parts`) ; `ImportWriter` (cumule les `PatchOp` et écrit **un** patch
par document à la fin ; une transaction de base par domaine) ; `provenance::{record, changed_since_import}`.
- [ ] **Step 1 : tests rouges** : `reimport_never_overwrites_changed_key` ; `import_is_idempotent` ;
  `orca_dir_untouched` (empreintes de tous les fichiers du faux dossier d'Orca identiques avant et après) ;
  `snapshot_dir_removed_on_error` ; `one_settings_patch_per_import`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « import d'Orca : domaines
  et provenance ».

### Task 3 : domaine `settings` (table de correspondance)

**Files :** Create `crates/nyris-daemon/src/import/orca_settings_map.rs`, fixture `tests/fixtures/orca_global_settings.
json` ; Test : `#[cfg(test)]`, `tests/orca_import_v2.rs`.

**Interfaces :** `pub static MAP: &[(&str /* clé d'Orca */, &str /* pointeur Nyris */, Convert)]` (version de la table
en tête : `MAP_VERSION`) couvrant les clés de la spec §5.11 (thème, apparence et teinte de la barre, `appIcon`,
`appFontFamily`, terminal : police, taille, hauteur de ligne, curseur, défilement, contraste minimum, marges, copie à la
sélection, clic droit, shell et arguments, shell Windows, `terminalScrollbackRows`, OSC 52 ; éditeur : enregistrement
automatique et délai, minimap, retour à la ligne ; notifications ; `automaticUpdateMode`, `updateDelayDays` (par les
fonctions d'Orca `normalizeAutomaticUpdateMode`, `normalizeUpdateDelayDays` réécrites) ; `httpProxyUrl` sans
identifiant) ; `enum Convert { Same, Bool, Enum(&[(&str, &str)]), Px, Color, Proxy, Custom(fn(&Value) -> Option<Value>) }`.
- [ ] **Step 1 : tests rouges** : `orca_settings_map_golden` (fixture → patch attendu) ; `telemetry_ignored` ;
  `proxy_credentials_dropped` (`http://u:p@h:3128` → `http://h:3128`) ; `not_carried_lists_names_only` ;
  `update_mode_legacy_boolean` (forme d'Orca : `automaticUpdates: true` sans mode → `auto`).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « import d'Orca : réglages ».

### Task 4 : domaine `keybindings`

**Files :** Create `crates/nyris-daemon/src/import/orca_keymap_map.rs`, fixture `orca_keybindings.json` ; Test :
`#[cfg(test)]`.

**Interfaces :** lecture de `~/.orca/keybindings.json` (`version: 1`, `keybindings`, `platforms.{darwin,linux,win32}` :
plateforme courante + commune) ; `pub static ACTIONS: &[(&str /* action d'Orca */, &str /* commande Nyris */)]` ;
action sans équivalent → `not_carried` ; conflits (même accord déjà lié dans Nyris à une autre commande) →
`conflicts` ; choix par conflit dans l'aperçu (`keep_nyris` par défaut).
- [ ] **Step 1 : tests rouges** : `keymap_reads_current_platform_and_common` ; `keymap_unknown_action_not_carried` ;
  `keymap_conflict_keeps_nyris` ; `keymap_conflict_take_orca_when_chosen` ; `keymap_version_unknown_refused`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « import d'Orca : raccourcis ».

### Task 5 : domaines `terminal_themes`, `quick_commands`, `notifications`, `agent_accounts`

**Files :** Create `crates/nyris-daemon/src/import/{orca_themes.rs,orca_quick.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :** `terminalCustomThemes` → `terminal-themes/<nom assaini>.json` (palette convertie, forme des thèmes de
J2c2) ; `terminalQuickCommands` → `quick_commands`, dédoublonnées par (nom, commande) ; notifications : réutilise
l'élément `agent_settings` de J6a s'il existe (`grep` en Step 0), sinon lit les défauts de notifications d'Orca vers les
clés de J6c ; comptes d'agents : compte seulement (« 2 comptes Claude dans Orca »).
- [ ] **Step 1 : tests rouges** : `theme_name_sanitized_on_import` ; `quick_commands_deduplicated` ;
  `notifications_not_reimported_if_j6a_did` ; `agent_accounts_listed_not_copied`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « import d'Orca : thèmes, commandes,
  notifications, comptes ».

### Task 6 : Conductor

**Files :** Create `crates/nyris-daemon/src/import/conductor.rs` ; Modify `server.rs` (bras 399) ; Test :
`tests/conductor_import.rs` (dépôts git temporaires avec `git worktree add` sous une fausse racine).

**Interfaces :** `conductor::scan(root, projects) -> Vec<ConductorWorktree>` (pour chaque projet connu, `git worktree
list --porcelain` ; garde ceux sous `root`) ; scripts lus dans `.conductor/settings.toml`, `settings.local.toml` ou
`conductor.json` (forme d'Orca reprise par J3c : réutiliser son lecteur) ; `apply` : espaces visibles (`origin:
"conductor"`), sans relancer de setup ; réglage `import.conductor_root` au registre.
- [ ] **Step 0 :** vérifier dans la documentation publique de Conductor le dossier par défaut de ses espaces ; écrire la
  source et la date dans le commentaire de la constante.
- [ ] **Step 1 : tests rouges** : `conductor_adopts_worktrees_under_root` ; `conductor_ignores_others` ;
  `conductor_scripts_read` ; `conductor_dry_run_writes_nothing` ; `conductor_never_reads_a_db` (aucun fichier `.db` ou
  `.sqlite` ouvert : faux système de fichiers qui journalise les ouvertures).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « import de Conductor ».

### Task 7 : app — assistant « Passer d'Orca à Nyris »

**Files :** Create `crates/nyris-app/src/import_wizard/{mod.rs,preview.rs,finish.rs}` ; Modify page Général (J14e,
`register_block`), état vide de la barre (J3b) ; Test : `#[cfg(test)]`.

**Interfaces :** étape 1 : domaines cochés (aperçu `dry_run` : nouveaux, connus, sautés, non repris par nom, conflits) ;
étape 2 : conflits de raccourcis (tableau, choix par ligne) ; étape 3 : import, progression ; étape 4 : « Ce qui reste
d'Orca » (hooks d'Orca dans les configurations d'agents, CLI `orca`, service `orcad`, lus sans rien écrire) et « Ouvrir
le désinstallateur d'Orca » (ouvre son app ou sa page) ; « Importer depuis Conductor… » dans Général ; accessibilité :
tableaux navigables, cases nommées.
- [ ] **Step 1 : tests rouges** : `wizard_preview_lists_domains` ; `wizard_conflicts_table_keyboard` ;
  `wizard_finish_lists_orca_leftovers_readonly` ; `empty_sidebar_offers_wizard_when_orca_profile`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « app : assistant de migration ».

### Task 8 : CLI `nyris import orca --only`, `nyris import conductor`

**Files :** Modify ou Create `crates/nyris-cli/src/import.rs`, guide `import.md` ; Test : `tests/import.rs`.

**Interfaces :** `nyris import orca [--dry-run] [--only settings,keybindings,…]` ; `nyris import conductor [--dry-run]
[--root <dossier>]` ; sortie `--json` : `OrcaImportReport` ; depuis un agent sans `--dry-run` : 3.
- [ ] **Step 1 : tests rouges** : `cli_import_only_domains`, `cli_import_dry_run_from_agent_ok`,
  `cli_import_from_agent_exit_3`, `cli_import_conductor_root`. **Step 2–4 :** → FAIL ; écrire ; → PASS. **Step 5 :**
  commit « CLI : import orca --only, import conductor ».

### Task 9 : bout en bout, notices, `features.md` (seule)

- [ ] **Step 1 :** bout en bout : faux profil d'Orca complet (schéma de J3 + document `settings` + `keybindings.json`) →
  `dry_run` puis import → réglages, raccourcis, thèmes, commandes présents ; second import → rien changé.
- [ ] **Step 2 :** notices (fichiers d'Orca repris) ; `docs/features.md` : l. 772 `[x]`, l. 69 annotée « fait
  (J14f) » ; report J6 « reprise des sessions Conductor » : « reprise ordinaire de J6 (J14f) ».
- [ ] **Step 3 :** portes ; porte Windows. **Step 4 :** commit « J14f : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Hôtes SSH d'Orca (`sshTargets`) | J14k (si J11 ne les a pas pris) |
| Bots et automatisations d'Orca | J13 (leur jalon) ; J14k si reporté |

## Self-review

- **Couverture** : §5.11 assistant → 7 ; protocole → 1 ; réglages → 3 ; thèmes → 5 ; raccourcis → 4 ; commandes → 5 ;
  notifications → 5 ; comptes → 5 ; fin de la cohabitation → 7 ; Conductor → 6 ; durcissement → 2, 3, 5 ; CLI → 8.
- **Types** : `Domain` (T2) implémenté par T3–T5 ; `ImportWriter` seul écrivain ; `OrcaDomainReport` (T1) montré par T7
  et T8.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
