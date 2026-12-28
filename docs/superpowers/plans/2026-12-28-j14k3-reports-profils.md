# J14k3 — Dette et reports : registre des reports, état de profil, catalogues : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième plan « dette et reports » (spec §5.17 A et la fin de B, découpage R33). Plan de parité : part de
J14a fusionné ; sa tâche 1 (registre) part tout de suite ; sa tâche 8 (absorption des reports de J10 à J13) part quand les
specs de J10 à J13 (2026-12-28) sont dans `main`. Numéros (spec §10.2, §14.1) : `Request` 403 `profile_state_op`,
`Response` 188 variantes 20–29 de `MachineState`, réserve `Request` 411–419 (et 404 si J14k1 la rend), capacité
`profile.state.v1`.

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14K3`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « chaque report « → J14 » est placé et suivi jusqu'à sa case ; l'état d'un profil s'exporte, se relit et se
restaure ; les catalogues d'entreprise s'appliquent ; Codex garde son historique d'un compte à l'autre » (spec §5.17).

**Architecture :**
- **Docs** : `docs/superpowers/j14-reports.md` (registre) ; script `scripts/j14-reports.sh` (recherche) et test
  `crates/nyris-cli/tests/j14_reports.rs` (comparaison au §11 de la spec).
- **Protocole** : section `// J14k (profile.state.v1)` de `settings.proto` ; `Request` 403 ; variantes 20–29 de
  `MachineState`.
- **Démon** : module neuf `crates/nyris-daemon/src/profile_state/{mod.rs,export.rs,import.rs,snapshots.rs}` ;
  `crates/nyris-daemon/src/settings/policy.rs` (J14a : `CatalogsPolicy`) consommé par les vues de J8c et J8d ;
  `crates/nyris-daemon/src/agents/codex_accounts.rs` (J6d, étendu).
- **App** : page `Projects`/`General` (export, import, instantanés) ; vues Skills et MCP de J8 (« Imposé par votre
  organisation ») ; menu de session de J6d (« Continuer avec <compte> »).
- **CLI** : `nyris profile state export|import|snapshots|rollback` est un **sous-verbe** de la commande `nyris profile`
  de J11i (`crates/nyris-cli/src/profile.rs`, Modify ; réconciliation du 2026-12-28) : `nyris profile rollback` (J11i)
  revient à la version d'un profil, `nyris profile state rollback` à un instantané d'état ; la copie avant migration
  reste celle de J14c (`VACUUM INTO`), que J11i et J14k3 appellent sans en faire une troisième.

**Tech Stack :** Rust 1.100.1 ; `zip` (ajouté par J14e ou J14g : le premier fusionné l'ajoute, R du §3.4) ; rusqlite
(`VACUUM INTO`) ; aucun crate neuf de plus.

**Spec :** §5.17 A (registre, réserve 411–419) ; §5.17 B (état d'un profil, catalogues d'entreprise, copie de
conversation et historique de Codex, index de recherche) ; §5.2 (politique : `catalogs`) ; §11 (placement : référence
du registre) ; §14 R3, R15, R33, R39, R40 ; §5.22 (CLI `profile state`).

**Sources (MIT) :** Orca `aa011193` : `src/main/codex-accounts/` (copie de l'historique entre `CODEX_HOME`),
`src/main/persistence/profile-save-domains.ts` (domaines d'un profil). En-tête de chaque fichier repris.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → (4 ∥ 5 ∥ 6) → 7 → 8 → 9**.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | docs | 1 | `docs/superpowers/j14-reports.md`, `scripts/j14-reports.sh`, test |
| 2 | seule | 2 | `proto/nyris/v1/{settings,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 3 | démon | 3 | `profile_state/*` |
| 4 | démon + app | 4, 5, 6 | politique (catalogues), `agents/codex_accounts.rs`, banc de recherche |
| 5 | app + CLI | 7 | pages, `nyris-cli/src/profile.rs` |
| 6 | amendements | 8 | registre, autres plans de J14 (amendements), `extras.proto` / `settings.proto` |
| 7 | seule | 9 | `features.md`, notices |

## Global Constraints

- Registre : « origine (fichier, ligne), texte, plan de J14 qui le porte, tâche, état » ; « construit en tâche 1 par
  recherche (`grep -n "J14"` dans `docs/features.md`, `docs/superpowers/specs/*.md`, `docs/superpowers/plans/*.md`, hors
  fichiers de J14) et comparé au §11 ; un report trouvé et non placé fait échouer la tâche jusqu'à ce qu'il le soit ».
- Reports de J10 à J13 : « dans un plan existant de J14 s'ils en relèvent (une tâche de plus à ce plan, par amendement),
  sinon dans J14k lui-même, avec la réserve de numéros 411–419 et les sous-opérations des domaines existants » ; « une
  réserve trop courte, signalée par l'amendement qui la dépasse (il s'arrête) ». Les anciens plans J10 à J13 du
  2026-12-24 ne comptent pas (R3) : seules les specs du 2026-12-28.
- État de profil : « archive (`zip` : réglages, raccourcis, thèmes, commandes rapides, statuts, liste des projets ; ni
  secrets ni journaux) » ; import en aperçu puis geste humain ; `Rollback` geste humain ; instantanés `VACUUM INTO`
  quotidiens gardés 7 jours, plus ceux des mises à jour (J14c).
- Archives importées : chemins assainis, plafonds de taille, d'entrées et de taux (spec §8, mêmes règles que les `.vsix`
  de J14e).
- Catalogues d'entreprise : « Imposé par votre organisation » ; un catalogue imposé ne se retire pas ; un catalogue hors
  liste est désactivé quand `lock: true`.
- Index de recherche : « pas d'index tant que la recherche reste sous 3 s sur 1 Gio de transcriptions ».
- Gestes humains : import, rollback, « Continuer avec <compte> » : sortie 3 depuis un agent.
- Portes de J14a ; porte Windows (tâches 2, 3, 5) ; Atelier ; textes français.

## Review Focus

1. **Aucun report « → J14 » n'est perdu** : la recherche retrouve chaque ligne et chacune a un plan, ou une raison écrite.
   → tâche 1 (`every_j14_report_is_placed`).
2. **Un profil exporté ne contient aucun secret** ni référence résolue, et un profil importé malveillant ne sort pas de
   `NYRIS_HOME`. → tâche 3 (`profile_export_has_no_secrets`, `profile_import_rejects_traversal`).
3. **`Rollback` vers un instantané fait d'abord une copie de l'état courant** (on peut revenir du retour). → tâche 3
   (`rollback_snapshots_current_first`).
4. **Un catalogue imposé par la politique ne peut pas être retiré par l'humain ni par un agent.** → tâche 4
   (`enterprise_catalog_cannot_be_removed`).
5. **« Continuer avec <compte> » ne modifie jamais la transcription d'origine.** → tâche 5
   (`codex_copy_leaves_source_untouched`).

---

### Task 1 : registre des reports

**Files :** Create `docs/superpowers/j14-reports.md`, `scripts/j14-reports.sh`, `crates/nyris-cli/tests/j14_reports.rs`.

**Interfaces :**
- Produces : `j14-reports.sh` : `grep -rn "J14" docs/features.md docs/superpowers/specs docs/superpowers/plans`, hors
  fichiers `*j14*`, filtré sur les flèches et mots de report (`→ J14`, `→ **J14**`, `en J14`, `reporté`, `J14)`), sortie
  `fichier:ligne:texte` triée ; `j14-reports.md` : tableau `| Origine | Report | Plan | Tâche | État |` (états
  `à faire`, `fait`, `remplacé`, `sans objet`, `reste après v1`), une ligne par sortie du script, plus une section « À
  reprendre » pour les lignes qu'un plan a ajoutées hors registre ; le test relance le script et vérifie que chaque ligne
  trouvée a une ligne du registre (clé `fichier:ligne` tolérante au décalage par recherche du texte) et un plan qui
  existe dans `docs/superpowers/plans/` ou un état terminal avec raison.
- [ ] **Step 1 : test rouge** : `every_j14_report_is_placed` (registre vide → échec listant les reports).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli --test j14_reports` → FAIL.
- [ ] **Step 3 :** remplir le registre depuis le §11 de la spec (tables 11.1 et 11.2, §14 R33 pour les plans découpés) ;
  un report trouvé que le §11 ne place pas : le placer dans le plan de J14 qui en relève (amendement noté dans ce plan)
  ou ici.
- [ ] **Step 4 :** → PASS. **Step 5 :** commit « reports de J14 : registre et contrôle ».

### Task 2 : contrat `profile.state.v1`

**Files :** Modify `proto/nyris/v1/{settings.proto,daemon.proto}`, `nyris-protocol`, `client.rs`, `server.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :** `ProfileStateOp { oneof op { ProfileExport export = 1; ProfileImport import = 2; ProfileSnapshots
snapshots = 3; ProfileRollback rollback = 4; } }` ; `ProfileExport { string path = 1; }` ; `ProfileImport { string path
= 1; bool dry_run = 2; }` ; `ProfileSnapshots {}` ; `ProfileRollback { string snapshot = 1; }` ; `ProfileStateInfo {
repeated ProfileDomain domains = 1; repeated Snapshot snapshots = 2; string written = 3; }` ; `ProfileDomain { string
name = 1; uint32 items = 2; repeated string conflicts = 3; }` ; `Snapshot { string id = 1; int64 at = 2; string reason =
3; uint64 bytes = 4; }` ; `MachineState` variante 20 `ProfileStateInfo profile` ; `Request` 403 ; `CAP_PROFILE_STATE` ;
`Import` (hors `dry_run`) et `Rollback` réservés au geste humain.
- [ ] **Step 0 :** `grep -nE "= 403;"` dans `daemon.proto` et variante 20 de `MachineState` libres.
- [ ] **Step 1 : tests rouges** : `profile_state_roundtrip`, `profile_rollback_needs_human`, `profile_state_needs_cap`.
- [ ] **Step 2–4 :** → FAIL ; écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole :
  profile.state.v1 ».

### Task 3 : export, import, instantanés, retour

**Files :** Create `crates/nyris-daemon/src/profile_state/{mod.rs,export.rs,import.rs,snapshots.rs}` ; Test :
`crates/nyris-daemon/tests/profile_state.rs`.

**Interfaces :** `export(home, path) -> Result<ProfileStateInfo, _>` : archive `nyris-profile.zip` (`manifest.json` {
`version: 1`, domaines }, `settings.json`, `keybindings.json`, `themes/`, `terminal-themes/`, projets en JSON sans
chemin absolu de l'utilisateur hors `~`) ; références `vault:` gardées comme noms, aucune valeur ; `import(home, path,
dry_run)` : lecture bornée (chemins assainis, 50 Mio, 2 000 entrées, taux ≤ 100), aperçu par domaine, application par
`SettingsPatch` (J14a) et ajout de projets de J3 (dossier absent → listé, pas créé) ; `snapshots` : `VACUUM INTO
<NYRIS_HOME>/snapshots/<date>.db` une fois par jour au démarrage ou à minuit, 7 gardés, plus `update/previous/nyris.db`
(J14c) listé ; `rollback(id)` : instantané courant d'abord (`reason: before_rollback`), arrêt propre des écritures
(barrière de J3), remplacement de la base au prochain démarrage du démon (fichier `snapshots/restore-pending`).
- [ ] **Step 1 : tests rouges** : `profile_export_has_no_secrets` ; `profile_export_import_roundtrip` ;
  `profile_import_rejects_traversal` ; `profile_import_zip_bomb_refused` ; `profile_import_dry_run_writes_nothing` ;
  `snapshots_daily_keep_seven` ; `rollback_snapshots_current_first` ; `rollback_applied_at_restart`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test profile_state --
  --test-threads=3` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « profils : export, import,
  instantanés ».

### Task 4 : catalogues d'entreprise

**Files :** Modify les vues et le démon de J8c (skills) et J8d (MCP) (`crates/nyris-daemon/src/extend/` ou leur nom,
Step 0), `settings/policy.rs` (J14a) ; Test : `#[cfg(test)]`.

**Interfaces :** `CatalogsPolicy { skills: Vec<String>, mcp: Vec<String>, lock: bool }` (J14a) appliquée : catalogues
listés ajoutés d'office et marqués « Imposé par votre organisation » ; retrait refusé (`setting_locked`) ; `lock: true`
→ tout catalogue hors liste désactivé (pas supprimé).
- [ ] **Step 1 : tests rouges** : `enterprise_catalog_added_and_marked` ; `enterprise_catalog_cannot_be_removed` ;
  `lock_disables_unlisted_catalogs`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « politique : catalogues
  d'entreprise ».

### Task 5 : copie de conversation et historique de Codex entre comptes

**Files :** Modify `crates/nyris-daemon/src/agents/codex_accounts.rs` (J6d ; nom relevé en Step 0), menu de session de
l'app (J6d) ; Test : `#[cfg(test)]`, `tests/codex_accounts.rs`.

**Interfaces :** « Continuer avec <compte> » : copie de la transcription de la session (fichier de session de Codex,
format inchangé) dans le `CODEX_HOME` du compte cible, sous le verrou de `CODEX_HOME` de J6d, puis reprise (`codex
resume <id>` dans le nouveau compte) ; transcription d'origine jamais modifiée ; bascule automatique (`agents.codex.
auto_switch`, faux) : à 100 % d'une fenêtre d'usage (J6d), même geste sur le compte suivant (ordre de J6d), une fois
par session ; Claude : copie de conversation entre comptes par la même forme si J6d l'expose (sinon report écrit).
- [ ] **Step 1 : tests rouges** : `codex_copy_then_resume` ; `codex_copy_leaves_source_untouched` ;
  `codex_copy_under_lock` ; `auto_switch_off_by_default` ; `auto_switch_once_per_session`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « Codex : historique
  entre comptes ».

### Task 6 : décision de l'index de recherche des sessions

**Files :** banc de J7f (`crates/nyris-daemon/benches/` ou test `#[ignore]` de J7f, Step 0) ; `docs/superpowers/
j14-reports.md`.

- [ ] **Step 1 :** rejouer le banc de J7f sur 1 Gio de transcriptions synthétiques (générées par le test, aucune donnée
  réelle) ; noter la mesure.
- [ ] **Step 2 :** < 3 s → décision « pas d'index » écrite dans le registre ; ≥ 3 s → ligne ouverte dans
  `docs/features.md` et tâche ajoutée à ce plan par amendement (index sans contenu, J7 §5).
- [ ] **Step 3 :** commit « recherche des sessions : décision sur mesure ».

### Task 7 : app et CLI (`nyris profile state`)

**Files :** Modify `crates/nyris-cli/src/profile.rs` et son guide `profile.md` (J11i : sous-commande `state`) ; Modify page `General` (bloc « Profil » par
`register_block`) ; Test : `crates/nyris-cli/tests/profile.rs`, `#[cfg(test)]` de l'app.

**Interfaces :** `nyris profile state export <fichier>`, `import <fichier> [--dry-run]`, `snapshots`, `rollback <id>`
(humain) ; page : « Exporter… », « Importer… » (aperçu par domaine), liste des instantanés, « Revenir à… » (dialogue qui
dit ce qui sera perdu et qu'un instantané de l'état actuel est fait d'abord).
- [ ] **Step 1 : tests rouges** : `cli_profile_export`, `cli_profile_rollback_from_agent_exit_3`,
  `profile_page_lists_snapshots`. **Step 2–4 :** → FAIL ; écrire ; → PASS ; portes. **Step 5 :** commit « profils :
  page et CLI ».

### Task 8 : absorption des reports de J10 à J13 et pages d'Orca (R39)

*(Réconciliation du 2026-12-28, M12.)* Le registre recense aussi les clés de réglages du démon écrites par
`j10_settings_set` (J10 : `orchestration.*`, `activity.*`, `tasks.*`), par J13 (`automations.*`) et par J11g/J14j
(`terminal.linux.*`) : chacune est rangée dans le schéma de `SettingsPatch` (J14a), `j10_settings_set` restant un écrivain
de ces clés seulement ; une clé écrite par les deux voies est signalée et tranchée ici.

**Files :** Modify `docs/superpowers/j14-reports.md`, les plans de J14 concernés (section « Amendements »), au besoin
`proto/nyris/v1/{settings,extras}.proto` (réserve 411–419) et un plan neuf `2026-12-28-j14k4-reports-j10-j13.md` si
les reports dépassent ce qu'un amendement porte.

- [ ] **Step 0 :** les specs de J10 à J13 du 2026-12-28 sont sur `main` (sinon, la tâche attend et le plan se termine
  sans elle : sa ligne reste « à faire » dans le registre).
- [ ] **Step 1 :** relancer `j14-reports.sh` ; chaque report neuf : plan de J14 qui en relève (amendement daté, une
  tâche) ou plan `j14k4` ; numéros pris dans 411–419 (et 404 si J14k1 l'a rendue) dans l'ordre, sous-opérations dans les
  `oneof` de domaine d'abord ; dépassement → s'arrêter et le signaler.
- [ ] **Step 2 :** pages d'Orca (spec R39) : vérifier que chaque page de la l. 793 a sa variante de `Page` ou sa page de
  jalon ; une page de J11 à J13 absente de `main` est ajoutée à `Page` par l'amendement du plan qui la porte.
- [ ] **Step 3 :** `every_j14_report_is_placed` → PASS. **Step 4 :** commit « reports de J10 à J13 : placés ».

### Task 9 : `features.md` et notices (seule)

- [ ] **Step 1 :** `docs/features.md` : reports de J8 (`profile state`, catalogues d'entreprise), J6 (historique de Codex,
  bascule automatique), J7 (copie de conversation, index) annotés « fait (J14k3) » ou « décidé (J14k3) » ; registre à
  jour.
- [ ] **Step 2 :** notices (fichiers d'Orca repris). **Step 3 :** portes. **Step 4 :** commit « J14k3 : features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Registre tenu à jour à chaque fusion d'un plan de J14 | chaque plan (sa dernière tâche) |
| État final du registre avant la `1.0.0` | J14o |

## Self-review

- **Couverture** : §5.17 A registre → 1, 8 ; réserve 411–419 → 8 ; état de profil → 2, 3, 7 ; catalogues → 4 ; Codex →
  5 ; index → 6 ; R39 → 8 ; R3 (anciens plans exclus) → Global Constraints.
- **Types** : `ProfileStateInfo` (T2) variante 20 de `MachineState` ; `CatalogsPolicy` de J14a consommée sans changement.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
