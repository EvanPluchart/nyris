# J14l3 — Remplacer partout, rebase interactif, indexation par ligne : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de parité (spec §10.1, R33 au §14). Part de J14a, J9a, J9c et J5 fusionnés ; tourne en parallèle de
J14l1 et J14l2. Numéros : table de `2026-12-28-j14a-socle.md` lue avec la spec §14.1 : `Request` 406 `text_replace`,
407 `rebase_op`, `GitStage` 46 `lines`, `ExtrasResult` 4–9, capacité `git.rebase.v1`.

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14L3`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « remplacer dans tous les fichiers avec aperçu, réordonner et réécrire ses commits sans quitter Nyris, indexer
une ligne plutôt qu'un bloc » (spec §5.18, J9 §8, J5).

**Architecture :**
- **Protocole** : sous-section `// J14l3` d'`extras.proto` (`TextReplace`, `RebaseOp`, résultats) ; `git.proto`, section
  `// J14l3` : `LineSelection` (R11) et `GitStage` 46 ; `Request` 406, 407 ; variantes 4–9 d'`ExtrasResult` ;
  `CAP_GIT_REBASE = "git.rebase.v1"`.
- **Démon** : `crates/nyris-daemon/src/files/replace.rs` (neuf, à côté de `search.rs` de J9a) ;
  `crates/nyris-daemon/src/scm/{rebase.rs,lines.rs}` (neufs) ; `scm/stage.rs` (branche `lines`) ; bras de `server.rs`.
- **CLI** : sous-commandes cachées `nyris git-sequence-editor <fichier>` et `nyris git-editor <fichier>` dans
  `crates/nyris-cli/src/git_editor.rs` (neuf) : jamais un script shell.
- **App** : vue « Rechercher » de J9c (`Remplacer`) ; module neuf `crates/nyris-app/src/source_control/rebase/{mod.rs,
  list.rs}` ; diff de J5b (sélection de lignes).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, tokio 1.54, `regex` 1.13 (au lock, déjà utilisé par la
recherche de J9a) ; git du système par `GitCmd` de J5a. Aucun crate neuf.

**Spec :** §2 objectif 12 ; §5.18 « Remplacer dans tous les fichiers », « Rebase interactif », « Indexation par ligne » ;
§14 R11, R18 (`GIT_EDITOR`) ; §5.24 lignes 406, 407 ; §11.2 (J9 §8 ; J5) ; §14.1. Plans relus :
`2026-12-24-j9a-socle-fichiers.md` (`TextSearch`, `search_id`, garde des chemins, `WriteGate`, `FileBase`),
`2026-12-24-j9c-explorateur-recherche-groupes.md` (vue « Rechercher », tâche 9), `2026-12-24-j5a-socle-git.md` et
`2026-12-24-j5b-diff-revue.md` (`GitStage`, `HunkRef`, `hunk.rs`, file de lecture, conflits).

**Sources :** Orca `aa011193` : aucune valeur reprise (Orca n'a ni rebase interactif ni indexation par ligne ; « remplacer
partout » n'est pas dans Orca). Comportement de git d'après sa documentation (`git-rebase(1)`, `git-apply(1)`).

**Écarts du plan avec la spec (faits du code) :**
1. `hunk.rs` (J5b) refait déjà le patch d'un bloc à partir du diff relu par le démon et refuse `stale_diff` : la sélection
   de lignes **réutilise** ce chemin (le démon relit le diff, retrouve le bloc par `HunkRef`, ne garde que les lignes
   choisies) ; l'app n'envoie jamais de patch.
2. `GitStage` gagne `LineSelection lines = 46` ; `hunk` (3) doit alors être présent (les lignes sont relatives à un bloc).

## Carte du parallélisme

Ordre : **1 → (2 ∥ 3 ∥ 4) → (5 ∥ 6 ∥ 7) → 8**.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{extras,git,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon | 2 | `nyris-daemon/src/files/replace.rs` |
| 2 | démon, CLI | 3 | `nyris-daemon/src/scm/rebase.rs`, `nyris-cli/src/git_editor.rs` |
| 2 | démon | 4 | `nyris-daemon/src/scm/{lines.rs,stage.rs,hunk.rs}` |
| 3 | app | 5, 6, 7 | vue « Rechercher » (J9c), `source_control/rebase/*`, diff de J5b |
| 4 | seule | 8 | bout en bout, accessibilité, `features.md` |

## Global Constraints

- Remplacer : « aperçu par fichier et cases, puis « Tout remplacer » en opération longue annulable ; un fichier changé
  sur le disque entre l'aperçu et l'écriture (base différente) est sauté et listé ; écritures par la `WriteGate` de J3 et
  la garde de J9a ».
- Rebase : « éditeur de liste (choisir, reformuler, fusionner, écraser, supprimer, réordonner au glisser) qui écrit
  `git-rebase-todo` puis lance `git rebase -i` avec un `GIT_SEQUENCE_EDITOR` qui copie ce fichier (le binaire `nyris`,
  sous-commande cachée, jamais un script shell) ; arrêts sur conflit repris par la vue de conflits de J5 » ; R18 :
  « `GIT_EDITOR` est aussi `nyris` (sous-commande cachée) pour « reformuler » et « fusionner les messages » ».
- Lignes : « patch partiel construit par le démon et appliqué par `git apply --cached --unidiff-zero` ; refusé sur un
  fichier binaire ou en conflit ».
- Dépôt non approuvé (J5) : rebase et remplacement refusés (`git_trust_required`) ; un espace avec un agent qui écrit
  (J6) : le rebase demande confirmation (« un agent travaille dans cet espace »).
- Gestes humains : `TextReplace` et `RebaseOp.Run` depuis un agent → `human_required` (les agents ont `git` et leurs
  outils pour cela).
- Interface : Atelier ; lignes sélectionnées aux couleurs de sélection du diff de J5b, **jamais ambre** ; tailles par
  `zoom::scaled` ; textes français.
- Portes de J14a ; porte Windows (tâches 1–4) ; dépôts git temporaires dans les tests (aide `test_git` de J3).

## Review Focus

1. **Un fichier modifié entre l'aperçu et l'écriture n'est jamais écrasé.** → tâche 2 (`replace_skips_changed_base`).
2. **Le rebase ne lance aucun shell** : `GIT_SEQUENCE_EDITOR` et `GIT_EDITOR` désignent le binaire `nyris` par chemin
   absolu cité pour git, et le fichier copié est exactement la liste validée. → tâche 3
   (`sequence_editor_copies_plan_exactly`, `editor_env_is_absolute_nyris`).
3. **Un plan de rebase devenu faux (HEAD a bougé) est refusé.** → tâche 3 (`rebase_refuses_moved_head`).
4. **Indexer deux lignes d'un bloc n'indexe que ces deux lignes**, et un diff qui a changé est refusé `stale_diff`. →
   tâche 4 (`stage_lines_only_selected`, `stage_lines_stale_diff`).

---

### Task 1 : contrat (remplacer, rebase, lignes)

**Files :** Modify `proto/nyris/v1/{extras.proto,git.proto,daemon.proto}`, `nyris-protocol`, `client.rs`, `server.rs` ;
Test : `#[cfg(test)]`.

**Interfaces :**
- `extras.proto` (`// J14l3`) : `TextReplace { string search_id = 1; string replacement = 2; repeated ReplaceFile files =
  3; bool preview = 4; bool regex_groups = 5; }` ; `ReplaceFile { FileRef ref = 1; FileBase base = 2; repeated uint32
  match_indexes = 3; }` (vide = toutes) ; `ReplacePreview { repeated ReplaceFilePreview files = 1; }` ;
  `ReplaceFilePreview { FileRef ref = 1; uint32 count = 2; string diff = 3; }` ; `ReplaceDone { repeated FileRef
  written = 1; repeated FileRef skipped = 2; repeated string skipped_reasons = 3; }` ;
  `RebaseOp { oneof op { RebasePlanReq plan = 1; RebaseRun run = 2; RebaseAbort abort = 3; RebaseContinue cont = 4; } }`
  ; `RebasePlanReq { string workspace_id = 1; string onto = 2; }` ; `RebaseStep { string action = 1; /* pick | reword |
  squash | fixup | drop */ string commit = 2; string subject = 3; string new_message = 4; }` ; `RebasePlan { string
  head = 1; string onto = 2; repeated RebaseStep steps = 3; }` ; `RebaseRun { string workspace_id = 1; string onto = 2;
  string expected_head = 3; repeated RebaseStep steps = 4; }` ; `RebaseAbort { string workspace_id = 1; }` ;
  `RebaseContinue { string workspace_id = 1; }` ;
  `ExtrasResult` 4 `ReplacePreview replace_preview`, 5 `ReplaceDone replace_done`, 6 `RebasePlan rebase_plan` (7–9
  réservées à J14l3) ;
- `git.proto` (`// J14l3`) : `LineSelection { repeated uint32 old_lines = 1; repeated uint32 new_lines = 2; }` (numéros de
  ligne absolus de l'ancien et du nouveau côté, dans le bloc) ; `GitStage` 46 `LineSelection lines` ;
- `daemon.proto` : `Request` 406 `text_replace`, 407 `rebase_op` ; `CAP_GIT_REBASE` ; `TextReplace` sans `preview` et
  `RebaseRun` → `OperationStarted` puis `OperationDone` (J3) ; `mutates()` les gagne ;
- `client.rs` : `text_replace(&self, req) -> Result<ReplaceReply, _>`, `rebase_op(&self, op) -> Result<RebaseReply, _>`
  (`require(CAP_GIT_REBASE)` pour le rebase, `files.v1` pour le remplacement).
- [ ] **Step 0 :** `grep -nE "= (406|407);"` ; `GitStage` 46 libre ; variantes 4–9 libres.
- [ ] **Step 1 : tests rouges** : `replace_rebase_roundtrip`, `git_stage_lines_roundtrip`, `old_git_stage_without_lines`,
  `rebase_needs_cap`, `replace_from_agent_needs_human`.
- [ ] **Step 2–4 :** → FAIL ; écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : remplacer,
  rebase, lignes ».

### Task 2 : remplacer dans tous les fichiers (démon)

**Files :** Create `crates/nyris-daemon/src/files/replace.rs` ; Modify `files/mod.rs`, `server.rs` ; Test :
`crates/nyris-daemon/tests/files_replace.rs`.

**Interfaces :** `replace::preview(search, req) -> ReplacePreview` (relit chaque fichier par la garde de J9a, refait les
correspondances de la recherche `search_id` encore en mémoire — expirée → `search_expired`, l'app relance la
recherche ; diff unifié par `similar` de 3 lignes de contexte, 200 Kio au plus par fichier) ; `replace::run` : opération
longue (annulable entre deux fichiers) ; pour chaque fichier : base actuelle ≠ `ReplaceFile.base` → sauté (« modifié
depuis l'aperçu ») ; sinon écriture par le chemin d'écriture de J9a (encodage, fins de ligne et BOM gardés) ; groupes
`$1` seulement si `regex_groups` ; fichiers de secrets de J9b exclus d'office.
- [ ] **Step 1 : tests rouges** : `replace_preview_counts` ; `replace_skips_changed_base` ; `replace_keeps_encoding_and_eol`
  (UTF-16 avec BOM, CRLF) ; `replace_cancel_between_files` ; `replace_regex_groups_only_when_asked` ;
  `replace_never_touches_secret_files` ; `replace_untrusted_refused`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : remplacer
  partout ».

### Task 3 : rebase interactif (démon et éditeurs cachés)

**Files :** Create `crates/nyris-daemon/src/scm/rebase.rs`, `crates/nyris-cli/src/git_editor.rs` ; Modify
`crates/nyris-cli/src/main.rs` (sous-commandes cachées), `scm/mod.rs`, `server.rs` ; Test :
`crates/nyris-daemon/tests/rebase.rs`, `crates/nyris-cli/tests/git_editor.rs`.

**Interfaces :**
- `rebase::plan(ws, onto) -> RebasePlan` (`git log --reverse --format=%H%x00%s <onto>..HEAD`, 500 commits au plus ;
  commits de fusion présents → `rebase_merges_unsupported`) ;
- `rebase::run(ws, req)` : HEAD ≠ `expected_head` → `rebase_stale_plan` ; arbre sale → `dirty_worktree` (J5) ; écrit la
  liste validée dans `<dossier privé du démon>/rebase/<id>/todo` et les messages de `reword`/`squash` dans
  `…/messages/<n>` ; lance `git rebase -i <onto>` par `GitCmd` avec `GIT_SEQUENCE_EDITOR="<chemin absolu de nyris>"
  git-sequence-editor <todo>` et `GIT_EDITOR="<nyris>" git-editor <dossier messages>` (chemin cité pour git, sans shell
  côté Nyris) ; arrêt sur conflit → état `conflict` et la vue de conflits de J5 ; `RebaseContinue` →
  `git rebase --continue` (mêmes éditeurs) ; `RebaseAbort` → `git rebase --abort` ;
- `git-sequence-editor <todo> <fichier de git>` : copie `todo` sur le fichier de git, rien d'autre ; `git-editor <dossier>
  <fichier de git>` : écrit le message suivant du dossier (compteur dans le dossier) ; si aucun message n'est prévu,
  garde le fichier tel quel ; code 1 sur toute erreur (git arrête alors le rebase).
- [ ] **Step 1 : tests rouges** : `rebase_plan_lists_commits` ; `rebase_refuses_moved_head` ;
  `sequence_editor_copies_plan_exactly` ; `editor_env_is_absolute_nyris` ; `reword_applies_message` ;
  `squash_combines_messages` ; `drop_removes_commit` ; `conflict_stops_and_continue_resumes` ; `abort_restores_head` ;
  `rebase_merges_refused`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows (chemin de `nyris.exe` cité). **Step 5 :**
  commit « démon : rebase interactif ».

### Task 4 : indexation par ligne (démon)

**Files :** Create `crates/nyris-daemon/src/scm/lines.rs` ; Modify `scm/{stage.rs,hunk.rs}` ; Test : `#[cfg(test)]` de
`lines.rs`, `tests/git.rs`.

**Interfaces :** `lines::partial_patch(raw_hunk: &[u8], sel: &v1::LineSelection, mode: HunkMode) -> Result<Vec<u8>,
v1::Error>` : garde les `+` et `-` choisis, transforme les `-` non choisis en contexte (indexation) ou les `+` non
choisis en contexte (retrait), retire les autres, recalcule l'en-tête `@@` ; appliqué par `git apply --cached
--unidiff-zero` (indexer, retirer) ; `stage.rs` : `GitStage { hunk, lines }` → relit le diff (`hunk_patch` de J5b, qui
refuse `stale_diff`), puis `partial_patch` ; binaire ou conflit → `lines_unsupported` ; `GitDiscard` ne prend pas de
lignes (hors spec).
- [ ] **Step 1 : tests rouges** : `stage_lines_only_selected` ; `unstage_lines_only_selected` ; `stage_lines_stale_diff` ;
  `partial_patch_header_recounted` ; `stage_lines_binary_refused` ; `stage_lines_no_newline_at_eof`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : indexation
  par ligne ».

### Task 5 : app — « Remplacer » dans la vue Rechercher

**Files :** Modify la vue « Rechercher » de J9c (`crates/nyris-app/src/search/` ou son emplacement sur `main`) ; Test :
`#[cfg(test)]`.

**Interfaces :** champ « Remplacer » sous « Rechercher » (⌘⇧H) ; aperçu par fichier (cases par fichier et par
occurrence, diff dépliable) ; « Tout remplacer » → progression ; résultat : fichiers écrits, sautés avec leur raison ;
onglet d'éditeur ouvert et modifié dans Nyris : son fichier est **exclu** d'office (« modifications non enregistrées »).
- [ ] **Step 1 : tests rouges** : `replace_field_toggles_with_cmd_shift_h`, `replace_preview_checkboxes`,
  `dirty_open_file_excluded`, `replace_result_lists_skipped`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Rechercher : remplacer ».

### Task 6 : app — éditeur de rebase

**Files :** Create `crates/nyris-app/src/source_control/rebase/{mod.rs,list.rs}` ; Modify le menu de l'historique et du
graphe (J5c : « Rebase interactif depuis ici… »), `commands.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** liste des commits (action par ligne : choisir, reformuler, fusionner, écraser, supprimer ; touches `p r s
f d` ; Alt-↑/↓ et glisser pour réordonner) ; « reformuler » ouvre un champ de message ; « Lancer » envoie `RebaseRun`
avec `expected_head` ; conflit → ouvre la vue de conflits de J5 et la barre « Continuer » / « Abandonner » ; agent actif
dans l'espace → confirmation.
- [ ] **Step 1 : tests rouges** : `rebase_list_keys_set_actions`, `reorder_alt_arrows`, `run_sends_expected_head`,
  `conflict_opens_conflict_view`, `agent_active_asks_confirmation`, `rebase_command_registered`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Git : éditeur de rebase ».

### Task 7 : app — sélection de lignes dans le diff

**Files :** Modify le diff de J5b (`crates/nyris-app/src/diff/`) ; Test : `#[cfg(test)]`.

**Interfaces :** clic dans la gouttière d'une ligne `+`/`-` la sélectionne, ⇧-clic étend, au clavier Espace ; boutons
« Indexer les lignes » / « Retirer les lignes » quand des lignes sont choisies ; envoi `GitStage { hunk, lines }` ;
`stale_diff` → le diff se relit et la sélection est vidée avec un toast.
- [ ] **Step 1 : tests rouges** : `gutter_click_selects_line`, `shift_click_extends`, `stage_lines_button_sends_selection`,
  `stale_diff_clears_selection`, `selection_color_not_amber`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Diff : indexer des lignes ».

### Task 8 : bout en bout, accessibilité, `features.md` (seule)

- [ ] **Step 1 :** bout en bout (vrai démon, dépôt temporaire) : rebase de trois commits (réordonner, reformuler, écraser)
  → historique attendu ; remplacement sur dix fichiers dont un modifié entre-temps → neuf écrits, un sauté.
- [ ] **Step 2 :** accessibilité : liste de rebase (action annoncée par ligne), sélection de lignes annoncée (« 2 lignes
  choisies »).
- [ ] **Step 3 :** `docs/features.md` : reports J9 §8 « remplacer partout », « rebase interactif », « indexation par
  ligne » annotés « fait (J14l3) ».
- [ ] **Step 4 :** portes ; porte Windows. **Step 5 :** commit « J14l3 : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Rebase en préservant les fusions (`--rebase-merges`) | hors spec ; refusé avec la raison |
| Abandonner des lignes (`GitDiscard` par ligne) | hors spec ; le bloc reste l'unité d'abandon |

## Self-review

- **Couverture** : §5.18 remplacer → 1, 2, 5 ; rebase → 1, 3, 6 (R18 `GIT_EDITOR` → 3) ; lignes → 1, 4, 7 (R11 →
  1) ; numéros 406, 407, `GitStage` 46, `ExtrasResult` 4–9 → 1.
- **Types** : `LineSelection` dans `git.proto` (R11) ; `RebaseStep` partagé par plan et lancement ; `ReplaceFile.base` =
  `FileBase` de J9a.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
