# J14k1 — Dette et reports : organisation, projets, éditeur : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** premier des trois plans « dette et reports » (spec §5.17 B, découpage R33 du §14). Plan de parité : part
de J14a fusionné (registre, `SettingsPatch`, squelette de la fenêtre et `register_block`, R14) ; tourne en parallèle de la
chaîne de sortie et des autres plans de parité, au plus deux agents lourds. Numéros : table de
`2026-12-28-j14a-socle.md` lue avec la spec §14.1 : `ProjectSettings` 64, `ProjectSettingsSet` 53 (`optional
SparsePresets`), `WorkspaceCreate` 63, `Request` 404 (réserve, non prise par ce plan sauf écart écrit) ; aucune
capacité neuve (les champs ajoutés sont lus par un démon qui les ignore sans dommage ; l'app ne les envoie qu'à un démon
qui annonce `settings.v1`, J14a).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14K1`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « les petits reports de J3, J5 et J9 qu'aucun autre plan ne porte » : sources de worktrees et visibilité par
défaut des externes, détecteurs de setup, emoji (`:shortcode:` et emoji en mots dans la branche), préréglages sparse,
`.editorconfig` (`charset`, `trim_trailing_whitespace`), sélection multiple de l'explorateur (spec §5.17 B).

**Architecture :**
- **Protocole** : `worktree.proto`, section `// J14k1` : `SparsePreset { string name = 1; repeated string dirs = 2; }`,
  `SparsePresets { repeated SparsePreset presets = 1; }` (R11 : définis dans le fichier du message qui les porte) ;
  `ProjectSettings` 64 `repeated SparsePreset sparse_presets` ; `ProjectSettingsSet` 53 `optional SparsePresets
  sparse_presets` (R12) ; `WorkspaceCreate` 63 `string sparse_preset`.
- **Démon** : `crates/nyris-daemon/src/projects/{discovery.rs,naming.rs,config.rs,create.rs}` (existants) ; module neuf
  `crates/nyris-daemon/src/projects/detectors/{mod.rs,superset.rs,codex.rs,cmux.rs,cursor.rs,capy.rs,copilot.rs,
  devcontainer.rs}` ; `crates/nyris-daemon/src/files/editorconfig.rs` (J9b).
- **Runtime** : `crates/nyris-runtime/src/emoji.rs` (neuf : table `:shortcode:`, emoji → mots).
- **App** : `crates/nyris-app/src/sidebar/{new_workspace.rs,form.rs,external.rs,project_settings.rs}` (existants), page
  `Projects` (bloc par `register_block`, J14a), explorateur de J9c (`crates/nyris-app/src/explorer/` ou son nom sur
  `main` : Step 0 de la tâche 7).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, rusqlite 0.44, `regex` 1.13, `ignore` 0.4 (au lock),
`toml` 0.8, `serde_json`. **Table emojibase** (MIT) : données embarquées dans `crates/nyris-runtime/data/emoji.json`
réduites aux champs `shortcode`, `emoji`, `annotation` ; si un crate MIT au lock la porte déjà (Step 0 de la tâche 3),
il est préféré ; sinon le fichier est généré une fois par `scripts/gen-emoji.sh` depuis la publication emojibase
épinglée par SHA-256 et commité avec sa notice.

**Spec :** `docs/superpowers/specs/2026-12-28-j14-reglages-maj-sortie-design.md`. Sections utilisées : §5.17 B (sept
premiers points et `.editorconfig`, sélection multiple) ; §5.12 (page `Projects`) ; §10.2 et §14.1 (numéros) ; §14 R8
(nom pointé), R11, R12, R14, R33 ; §11.2 (lignes J3 §8, l. 148 ; J5 §8, l. 136, 141 ; J9 §8 et décision 26).

**Sources (MIT) :** Orca `aa011193` : `src/shared/workspace-setup/` (forme des imports de setup, `setup-script-imports`,
déjà suivie par J3c pour Conductor dans `projects/config.rs`), `src/renderer/src/components/sparse/` (préréglages),
`src/renderer/src/components/sidebar/` (sources de worktrees). En-tête de chaque fichier repris.

## Carte du parallélisme

Ordre : **1 → (2 ∥ 3 ∥ 4) → 5 → 6 → 7 → 8**. 2 (organisation), 3 (emoji) et 4 (détecteurs) touchent des fichiers
disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/worktree.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon + app | 2 | `projects/discovery.rs`, `sidebar/external.rs`, registre (`nyris-runtime/src/settings_registry.rs`) |
| 2 | runtime + app | 3 | `nyris-runtime/src/emoji.rs`, `projects/naming.rs`, `sidebar/form.rs` |
| 2 | démon | 4 | `projects/detectors/*`, `projects/config.rs` |
| 3 | démon + app | 5 | `projects/create.rs`, `sidebar/{new_workspace.rs,project_settings.rs}` |
| 4 | démon | 6 | `files/editorconfig.rs`, `files/` (écriture de J9a) |
| 5 | app | 7 | explorateur de J9c |
| 6 | seule | 8 | bout en bout, notices, `features.md` |

## Global Constraints

- « Champ ajouté à un message partagé existant : premier libre après J6 à J9, plus 40 » (§3.1) ; ici `ProjectSettings`
  64, `ProjectSettingsSet` 53, `WorkspaceCreate` 63 (§14.1) ; « un type porté par un champ ajouté à un message existant
  est défini dans le fichier de ce message » (R11) ; « `optional SparsePresets sparse_presets = 53` (absent =
  inchangé, vide = effacer) » (R12).
- Réglages par **nom pointé** (R8) : `projects.worktree_sources` (liste de dossiers), `projects.external_default`
  (`visible` | `masqué`), `projects.setup_detectors` (liste des détecteurs actifs, tous par défaut),
  `editor.multi_select` n'existe pas (comportement toujours actif) ; toute clé au registre partagé (R9).
- Sparse : « `git sparse-checkout set --cone -- <dirs>` après `worktree add --no-checkout` puis `checkout` » ; choix
  « par l'arbre du dépôt (`git ls-tree -d`, profondeur 3) » ; dans la file d'écriture de git de J5 (neutralisation des
  hooks et de la configuration de J5a).
- Détecteurs : invites d'import, **jamais** d'exécution sans l'approbation de J3c (hash approuvé, `HookTrust`) ; aucun
  fichier de configuration d'un autre outil n'est écrit.
- Emoji : « un emoji dans un nom d'espace devient des mots dans la branche (`🐛 fix` → `bug-fix`) ».
- `.editorconfig` : `charset` choisit l'encodage d'écriture de J9a (`utf-8`, `utf-8-bom`, `latin1`, `utf-16le`,
  `utf-16be`) ; `trim_trailing_whitespace = true` retire les blancs de fin à l'enregistrement, jamais dans un fichier
  Markdown ligne qui finit par deux espaces (saut de ligne dur) ni dans un fichier en conflit.
- Interface : Atelier, ambre réservé (focus, non-lu, setup en cours, ligne de dépôt) ; tailles par `zoom::scaled` ;
  textes français (catalogue après J14i).
- Portes de J14a ; porte Windows (tâches 1, 2, 4, 5, 6) ; tests de l'app sans tête ; dépôts git temporaires pour le
  démon ; aucun réseau.

## Review Focus

1. **Un préréglage sparse ne fait jamais sortir un chemin du dépôt** (`..`, absolu, lien) ni ne lance `git` hors de la
   neutralisation de J5. → tâche 5 (`sparse_dirs_rejected_outside_repo`, `sparse_uses_neutralized_git`).
2. **Un détecteur ne lance rien** : il propose, l'approbation de J3c reste la seule porte. → tâche 4
   (`detector_never_runs_script`).
3. **L'emoji en mots ne produit jamais une branche invalide**, sous Windows compris. → tâche 3
   (`emoji_to_words_branch_valid`).
4. **`trim_trailing_whitespace` ne casse pas un saut de ligne dur Markdown** ni un fichier en conflit. → tâche 6
   (`trim_keeps_markdown_hard_break`, `trim_skips_conflicted_file`).
5. **Une source de worktrees retirée ne supprime aucun espace** : ses espaces passent `gone_at`, rien n'est effacé sur
   le disque. → tâche 2 (`removed_source_marks_gone_never_deletes`).

---

### Task 1 : champs sparse (`worktree.proto`)

**Files :** Modify `proto/nyris/v1/worktree.proto`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/
client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `ProjectSettings`, `ProjectSettingsSet`, `WorkspaceCreate` (J3c, J6b, J9b).
- Produces : section `// J14k1` de `worktree.proto` (`SparsePreset`, `SparsePresets`) ; `ProjectSettings` 64,
  `ProjectSettingsSet` 53, `WorkspaceCreate` 63 ; aucune capacité neuve ; l'app n'envoie `sparse_preset` qu'à un démon
  qui annonce `settings.v1`.
- [ ] **Step 0 :** `grep -nE "= (64|53|63);"` dans `ProjectSettings`, `ProjectSettingsSet`, `WorkspaceCreate` → libres
  (sinon renuméroter dans le bloc +40–49 et mettre à jour la table de J14a).
- [ ] **Step 1 : tests rouges** : `sparse_settings_roundtrip` (`ProjectSettingsSet { sparse_presets: Some(vide) }` relu
  distinct de l'absent) ; `workspace_create_sparse_roundtrip` ; `old_project_settings_reads_no_presets`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 sparse_ old_project_settings` →
  FAIL.
- [ ] **Step 3–4 :** écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : préréglages sparse ».

### Task 2 : sources de worktrees et visibilité par défaut des externes

**Files :** Modify `crates/nyris-daemon/src/projects/discovery.rs`, `crates/nyris-app/src/sidebar/external.rs`,
`crates/nyris-runtime/src/settings_registry.rs` ; Create `crates/nyris-app/src/settings_window/projects_page.rs` ;
Test : `#[cfg(test)]` de `discovery.rs`, `external.rs`.

**Interfaces :**
- Consumes : la découverte des worktrees externes de J3d (`discovery.rs` : `origin: "external"`, `gone_at`),
  `Checkout.shown_external_paths`, `Project.external_visibility` (J3d), `register_block(Page::Projects, …)` (J14a).
- Produces :
  - `fn scan_sources(sources: &[PathBuf], projects: &[ProjectRow]) -> Vec<ExternalWorktree>` : pour chaque dossier de
    `projects.worktree_sources`, parcours (`ignore`, profondeur 3, `.gitignore` respecté) des dossiers qui contiennent un
    fichier `.git` de worktree ; rattaché au projet dont le dépôt commun (`git rev-parse --git-common-dir`) correspond ;
    inconnu → ignoré ;
  - `projects.external_default` : défaut de `Project.external_visibility` pour un projet qui n'en a pas (J3d garde son
    choix par projet) ;
  - bloc de la page `Projects` : liste des sources (ajouter, retirer), défaut de visibilité ;
  - retrait d'une source : espaces correspondants `gone_at`, jamais supprimés du disque.
- [ ] **Step 1 : tests rouges** : `worktree_source_adds_external` (dépôt temporaire, `git worktree add` sous une source)
  ; `worktree_source_unknown_repo_ignored` ; `external_default_hidden_applies_to_new_projects_only` ;
  `removed_source_marks_gone_never_deletes` ; `projects_page_lists_sources`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 worktree_source external_default removed_source projects_page` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « projets : sources de
  worktrees et visibilité par défaut ».

### Task 3 : emoji (`:shortcode:` et emoji en mots)

**Files :** Create `crates/nyris-runtime/src/emoji.rs`, `crates/nyris-runtime/data/emoji.json` (ou dépendance, Step 0),
`scripts/gen-emoji.sh` ; Modify `crates/nyris-daemon/src/projects/naming.rs`, `crates/nyris-app/src/sidebar/form.rs` ;
Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `naming::{sanitize, branch_segment}` (`naming.rs:118`, `:156`).
- Produces : `pub fn search(prefix: &str, limit: usize) -> Vec<(&'static str /* shortcode */, &'static str /* emoji */)>`
  (préfixe puis sous-chaîne, 8 résultats) ; `pub fn to_words(s: &str) -> String` (`🐛` → `bug`, annotation emojibase en
  minuscules ASCII, mots séparés par `-`) ; `branch_segment` appelle `to_words` avant `sanitize` ; dans les champs de nom
  (`form.rs`), `:` suivi de deux lettres ouvre le menu (↑ ↓, Entrée insère l'emoji, Échap ferme), pas dans le terminal
  ni l'éditeur.
- [ ] **Step 0 :** `grep -E 'name = "(emojis|emojibase|unic-emoji)' Cargo.lock` ; présent sous MIT → l'utiliser ; sinon
  écrire `gen-emoji.sh` (somme épinglée) et commiter `emoji.json` (≤ 300 Kio) ; licence notée.
- [ ] **Step 1 : tests rouges** : `shortcode_prefix_search` (`:bu` → `:bug:` en tête) ; `emoji_to_words_branch_valid`
  (`🐛 fix` → `bug-fix` ; `✨🚀` → `sparkles-rocket` ; résultat accepté par `git check-ref-format --branch`, et sous
  Windows par `sanitize(_, true)`) ; `emoji_unknown_dropped` ; `shortcode_menu_inserts` (app sans tête).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « projets : emoji ».

### Task 4 : détecteurs de setup (Superset, Codex, cmux, Cursor, Capy, Copilot, devcontainer)

**Files :** Create `crates/nyris-daemon/src/projects/detectors/{mod.rs,superset.rs,codex.rs,cmux.rs,cursor.rs,capy.rs,
copilot.rs,devcontainer.rs}` ; Modify `crates/nyris-daemon/src/projects/config.rs` (la suggestion de `config.rs:485`
consulte les détecteurs après Conductor) ; Test : `#[cfg(test)]` par détecteur, fixtures sous `tests/fixtures/setup/`.

**Interfaces :**
- Consumes : la suggestion de setup de J3c (`(script, source)`, sources `conductor`, `lockfile`), `ProjectSettings.
  detected_setup` et `detected_setup_source`.
- Produces : `pub trait Detector { fn name(&self) -> &'static str; fn detect(&self, root: &Path) -> Option<Suggestion>; }`
  ; `Suggestion { script: String, source: &'static str, file: PathBuf }` ; fichiers lus (relevés dans le code d'Orca en
  Step 0, un par outil : par exemple `.devcontainer/devcontainer.json` → `postCreateCommand` ; les autres d'après
  `src/shared/workspace-setup/`) ; ordre : Conductor (J3c), puis la liste ; réglage `projects.setup_detectors`.
- [ ] **Step 0 :** relever dans `src/shared/workspace-setup/` d'Orca le fichier et la clé lus pour chaque outil ; écrire
  la table en tête de `detectors/mod.rs` avec la ligne d'Orca citée ; un outil sans forme lisible dans Orca est lu
  d'après sa documentation publique et marqué « non vérifié en réel ».
- [ ] **Step 1 : tests rouges** : un test par détecteur (`detect_devcontainer_post_create`, …) ;
  `detector_never_runs_script` (aucun processus lancé : `cmd_runner` de test qui échoue s'il est appelé) ;
  `detectors_disabled_by_setting` ; `conductor_still_first`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « projets : détecteurs
  de setup ».

### Task 5 : préréglages sparse (création et réglages)

**Files :** Modify `crates/nyris-daemon/src/projects/create.rs`, `crates/nyris-daemon/src/projects/config.rs`,
`crates/nyris-app/src/sidebar/{new_workspace.rs,project_settings.rs}` ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/sparse.rs` (neuf).

**Interfaces :**
- Consumes : création d'un worktree de J3c (`create.rs`), file d'écriture git de J5 (`scm/exec.rs`).
- Produces : `fn validate_dirs(repo: &Path, dirs: &[String]) -> Result<Vec<String>, SparseError>` (relatifs, sans `..`,
  existants dans `HEAD` de la base, 64 au plus) ; création avec `sparse_preset` : `git worktree add --no-checkout`, `git
  sparse-checkout set --cone -- <dirs>`, `git checkout` ; préréglages par projet dans les réglages locaux du projet (comme
  `local_setup` de J3c) ; « Nouvel espace » : liste des préréglages et « Choisir les dossiers… » (arbre `git ls-tree -d
  --name-only`, profondeur 3) ; page Projet : éditeur de préréglages.
- [ ] **Step 1 : tests rouges** : `sparse_preset_checks_out_only_dirs` ; `sparse_dirs_rejected_outside_repo` ;
  `sparse_uses_neutralized_git` (hook `post-checkout` du dépôt jamais lancé) ; `sparse_presets_set_absent_unchanged` ;
  `new_workspace_offers_presets` (app).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test sparse --
  --test-threads=3` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « projets : préréglages sparse ».

### Task 6 : `.editorconfig` — `charset` et `trim_trailing_whitespace`

**Files :** Modify `crates/nyris-daemon/src/files/editorconfig.rs` (J9b), le chemin d'écriture de J9a
(`files/write.rs` ou son nom sur `main`, Step 0) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `EditorConfig` (J9b : `end_of_line`, `insert_final_newline`), écriture de J9a (encodage, BOM).
- Produces : `EditorConfig` gagne `charset` et `trim_trailing_whitespace` (champs du message de `files.proto` de J9b :
  numéros de la section J9b, Step 0 ; s'ils ne sont pas libres, l'app reçoit la valeur par un champ neuf de la section
  `// J14k1` d'`extras.proto`, écart écrit) ; à l'enregistrement : `charset` s'applique à un fichier neuf ou sans BOM ni
  encodage détecté ; `trim` retire les blancs de fin sauf exceptions de la spec.
- [ ] **Step 0 :** relever le message `EditorConfig` sur `main` et le premier champ libre.
- [ ] **Step 1 : tests rouges** : `charset_latin1_for_new_file` ; `charset_ignored_for_existing_utf16` ;
  `trim_trailing_whitespace_on_save` ; `trim_keeps_markdown_hard_break` ; `trim_skips_conflicted_file`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « éditeur :
  editorconfig charset et trim ».

### Task 7 : sélection multiple de l'explorateur

**Files :** Modify l'explorateur de J9c (`crates/nyris-app/src/explorer/{tree.rs,actions.rs}` ou ses noms sur `main`,
Step 0) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `TreeState` de gpui-kit (J9c), `FileOp` de J9a (corbeille, déplacement), glisser vers un agent (J9c T5).
- Produces : `Selection { anchor: ItemId, items: BTreeSet<ItemId> }` ; ⇧-clic (plage), ⌘-clic (Ctrl-clic hors macOS)
  (bascule), ⇧-↑/↓ au clavier ; actions de groupe : « Supprimer » (une confirmation qui dit le nombre, une `FileOp` par
  élément, dans la corbeille de J9a), « Déplacer… », glisser vers un agent (tous les chemins) ; reprise de la sélection par
  id après `set_items` ; lecteur d'écran : « 3 éléments sélectionnés ».
- [ ] **Step 0 :** relever le module de l'explorateur et son état sur `main`.
- [ ] **Step 1 : tests rouges** : `shift_click_selects_range` ; `cmd_click_toggles` ; `group_delete_confirms_count` ;
  `selection_survives_set_items` ; `drag_group_to_agent_sends_all_paths` ; `selection_announced`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « explorateur : sélection multiple ».

### Task 8 : bout en bout, notices, `features.md` (seule)

- [ ] **Step 1 :** bout en bout (vrai démon) : projet avec préréglage sparse → `WorkspaceCreate` → seuls les dossiers
  choisis sont extraits ; source de worktrees → espace externe visible selon le défaut.
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md` : emojibase (MIT) si commité ; fichiers d'Orca repris.
- [ ] **Step 3 :** `docs/features.md` : l. 136 (sparse dans « Nouvel espace ») et l. 141 `[x]` ; l. 148 note « sources
  de worktrees et défauts → J14k1, fait » ; reports J3 §8 (détecteurs, emoji) et J9 (editorconfig, sélection multiple)
  annotés « fait (J14k1) » dans `docs/superpowers/j14-reports.md` (tenu par J14k3 ; si J14k3 n'est pas fusionné, la
  ligne est ajoutée à sa section « à reprendre »).
- [ ] **Step 4 :** portes ; porte Windows. **Step 5 :** commit « J14k1 : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Registre des reports : lignes de J14k1 marquées faites | J14k3 |
| Libellés au catalogue | J14i (ou directement au catalogue si J14i est fusionné) |
| `Request` 404 | réserve de J14k1, non prise ; rendue à J14k3 pour les reports de J10–J13 si J14k1 fusionne sans elle |

## Self-review

- **Couverture** : §5.17 B organisation → 2 ; détecteurs → 4 ; emoji → 3 ; sparse → 1, 5 ; `.editorconfig` → 6 ;
  sélection multiple → 7 ; numéros §14.1 → 1 ; R11, R12 → 1 ; R14 → 2 (bloc de page).
- **Types** : `SparsePreset(s)` (T1) lus par T5 ; `Detector` (T4) appelé par `config.rs` ; `emoji::to_words` (T3) appelé
  par `branch_segment`.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
