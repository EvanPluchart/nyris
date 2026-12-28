# J14m — Éditeur : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14m (8 tâches) **exige J14g** (moteur du correcteur) et avance à côté de J14l. Le second
fusionné des deux garde les lignes des deux. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`. Pas de capacité propre : J14m suit `editor.v1` (J9b) et `files.v1` (J9a).

**Goal :** l'éditeur de J9 atteint la parité :
- mode Vim et minimap ;
- Markdown riche : édition sur place, tableaux, menu `/`, liens `[[` ;
- « Remplacer » dans tous les fichiers ;
- sélection multiple dans l'explorateur ;
- `charset` et `trim_trailing_whitespace` d'`.editorconfig` ;
- correcteur dans les fichiers Markdown et les messages de commit.

**Architecture :**
- **App** :
  - `crates/nyris-app/src/editor/vim/` : machine d'état pure, puis branchement sur `EditorView` ;
  - `editor/minimap.rs` ;
  - `markdown/rich/` : modèle par blocs avec plages de source, à côté d'Aperçu et Source (J9d) ;
  - `search/replace.rs` (vue Rechercher de J9c) ;
  - sélection multiple de l'arbre (J9c).
- **Démon** :
  - `files/replace.rs` : opération longue annulable ;
  - `files/editorconfig.rs` (J9b) : gagne `charset` et `trim_trailing_whitespace` ;
  - `files/batch.rs` : actions de groupe.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`TextView`, `TextViewState`, `MarkdownExtensions`),
gpui-base `1.0.0` (`SpellChecker`), `globset` (déjà au lock, utilisé par J9b), `encoding_rs` si déjà au lock (relevé
au Step 0 de T6). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.20 entière, §5.13 (correcteur, J14g) ;
- §7 J14m ;
- §8.2 J9 : l. 506 (Vim, minimap), l. 508, l. 520 (éditeur) ; remplacer partout, sélection multiple, `charset`,
  `trim_trailing_whitespace` ;
- §9.

**Sources :**
- Vim : le comportement vient de l'aide de Vim (`:help motion.txt`, `change.txt`, `visual.txt`, `undo.txt`,
  `pattern.txt`), lue comme documentation. Aucun code d'implémentation n'est repris : ni `monaco-vim`, ni Vim, ni
  Neovim.
- Orca (MIT, commit `aa011193`) : `src/renderer/src/components/editor/` pour les idées du Markdown riche (menu `/`,
  encadrés), aucun code TypeScript repris.
- Spécification EditorConfig (domaine public / CC) pour `charset` et `trim_trailing_whitespace`.
Aucun code GPL n'est lu.

**Écart avec la spec §7 :**
- **Pas de tâche de contrat.** Les numéros (peu nombreux) sont posés par les tâches qui les servent : T5 pour
  « Remplacer », T6 pour les actions de groupe et `.editorconfig`.
- **Markdown riche sur un modèle par blocs.** Le `TextView` de gpui-kit affiche du Markdown, il ne l'édite pas (relevé
  au Step 0 de T3). Le mode Riche rend chaque bloc, et ouvre l'édition du bloc touché dans un champ aux mêmes
  métriques. La source écrite reste celle de l'utilisateur hors du bloc modifié.

## Numéros (bloc de J14m dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 710 `replace_apply` (CONTROL), 711 `replace_cancel` (CONTROL), 712 `files_batch` (CONTROL) | 713 |
| `Response` | 339 `replace_done` | 340 |
| `Event` | 136 `replace_progress` | — |
| `AppCommand` | aucun | — |
| Champs ajoutés (J0–J13) | 520 `EditorConfig.charset` (J9b), 521 `EditorConfig.trim_trailing_whitespace` (J9b) | 522…529 |
| Migration | aucune | — |

Codes (sortie 1) : `replace_stale` (fichier changé depuis l'aperçu), `charset_unsupported`. Ils s'ajoutent à la liste
de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Vim désactivé par défaut.** ⌘ garde toujours les raccourcis de l'app. Sous Windows et Linux, `Ctrl-W/V/R/D/U/O`
  vont à Vim, sauf une liste réservée de l'app, écrite dans `editor/vim/keys.rs` et testée.
- **Le Markdown écrit reste celui de la source.** Un bloc non touché garde ses octets. Un aller-retour sans
  modification est l'identité, testé sur des goldens (`tests/fixtures/markdown/`).
- **« Tout remplacer » ne perd rien** : opération longue annulable (J5a), écriture atomique par fichier. Un fichier
  modifié sur le disque entre l'aperçu et l'écriture est sauté et listé.
- **Correcteur** : moteur de J14g, jamais sur le code ni dans le terminal (règle de J14g, amendée par ce plan pour la
  variante `EditorMarkdown`).
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458` ; les occurrences de recherche et la sélection Vim ne sont
  jamais ambre (règle de J9c).
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Un raccourci de l'app avalé par Vim.** ⌘S, ⌘P et ⌘W restent à l'app en mode normal comme en insertion ; la liste
   réservée sous Windows et Linux est respectée. → T1 (`cmd_keys_stay_with_app`, `reserved_ctrl_list`).
2. **Un aller-retour Markdown qui réécrit le fichier.** Ouvrir puis fermer en mode Riche sans toucher : octets
   identiques (fins de ligne, espaces, listes `*` ou `-`, tableaux mal alignés). → T3 (`rich_roundtrip_identity`).
3. **Un « Tout remplacer » qui écrase un fichier changé.** Fichier modifié après l'aperçu → sauté, listé, inchangé. →
   T5 (`replace_skips_changed_file`).
4. **`trim_trailing_whitespace` qui casse un Markdown.** Deux espaces de fin = saut de ligne en Markdown : la règle
   s'applique quand même si le fichier le demande (spécification EditorConfig), et l'aperçu de l'enregistrement le
   montre. → T6 (`trim_applies_per_section`).
5. **Une action de groupe hors de l'espace.** Supprimer ou déplacer une sélection multiple suit les règles de J9a
   (`files.write_outside`, corbeille). → T6 (`batch_respects_write_outside`).

---

### Task 1 : mode Vim

**Files :** Create `crates/nyris-app/src/editor/vim/{mod.rs,machine.rs,motions.rs,operators.rs,keys.rs,ex.rs}` ;
Modify `crates/nyris-app/src/editor/mod.rs` (`EditorView`), la page Éditeur (J14c) ; Test : `#[cfg(test)]` (machine
pure), `tests/editor_vim.rs`.

**Interfaces :**
- Consumes : `EditorView` et son tampon (J9b) ; recherche dans le fichier (J9b) ; presse-papiers.
- Produces :
  - `pub trait VimBuffer` (lignes, curseur, sélection, insérer, supprimer, annuler) implémenté par le tampon de J9b
    et par un tampon de test ;
  - `machine.rs` : `Mode { Normal, Insert, Visual, VisualLine, OperatorPending, CmdLine }` ;
    `pub fn feed(&mut self, key: Key, buf: &mut dyn VimBuffer) -> Effect` ;
  - mouvements : `h j k l w b e W B E 0 ^ $ gg G f F t T ; , % { }` avec compte ;
  - opérateurs : `d c y` avec mouvement ou objet de texte (`iw aw i" a" i( a( i{ a{ ip ap`) ; `x`, `p`, `P` ;
  - registres sans nom et `"+` ; `.` répète la dernière modification ; `u` et `Ctrl-R` (annulation de J9b) ;
  - recherche `/ ? n N` ;
  - `ex.rs` : `:w`, `:q`, `:wq`, `:s/a/b/[g]`, `:%s/…` ;
  - `keys.rs` : ⌘ jamais à Vim ; liste réservée sous Windows et Linux ;
  - réglage `editor.vim` (faux) ; mode montré dans la barre d'état de l'éditeur.
- [ ] **Step 0 :** API du tampon et de l'annulation de J9b (`grep -n "pub fn\|pub(crate) fn"
  crates/nyris-app/src/editor/`).
- [ ] **Step 1 : tests rouges** (tampon de test, séquences de touches et texte attendu) : `vim_motions` ;
  `vim_operators_text_objects` ; `vim_registers` ; `vim_dot_repeat` ; `vim_search` ; `vim_ex_substitute` ;
  `cmd_keys_stay_with_app` ; `reserved_ctrl_list` ; `vim_off_by_default`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 vim_ cmd_keys reserved_ctrl` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « éditeur : mode Vim ».

### Task 2 : minimap

**Files :** Create `crates/nyris-app/src/editor/minimap.rs` ; Modify `editor/mod.rs`, la page Éditeur ; Test :
`#[cfg(test)]`.

**Interfaces :**
- Consumes : coloration de J9b (jetons par ligne) ; défilement de `EditorView`.
- Produces :
  - `pub fn blocks(lines: &[LineTokens], height_px: f32) -> Vec<Block>` (pur : une ligne = une bande de 2 px, blocs de
    couleur par jeton, aucun texte ; plus de lignes que de pixels → échantillonnage) ;
  - zone visible dessinée et déplaçable (glisser, clic) ; réglage `editor.minimap` (faux).
- [ ] **Step 1 : tests rouges** : `minimap_blocks_no_text` ; `minimap_sampling_long_file` ;
  `minimap_drag_scrolls` ; `minimap_off_by_default`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 minimap_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « éditeur : minimap ».

### Task 3 : Markdown riche (édition)

**Files :** Create `crates/nyris-app/src/markdown/rich/{mod.rs,blocks.rs,edit.rs}`,
`crates/nyris-app/tests/fixtures/markdown/*.md` ; Modify la vue Markdown de J9d (bascule Aperçu, Source, Riche) ;
Test : `#[cfg(test)]`, goldens.

**Interfaces :**
- Consumes : `TextView`, `TextViewState::{selected_source_range, source_offset_for_point}`, extensions de J9d
  (`markdown_ext.rs`, front matter) ; notes de revue de J9d.
- Produces :
  - `blocks.rs` : `pub fn split(src: &str) -> Vec<Block { kind, range: Range<usize> }>` (titres, paragraphes, listes,
    citations, encadrés `> [!NOTE]`, tableaux, code, front matter) ;
  - `edit.rs` : `pub fn replace_block(src: &str, range, new: &str) -> String` (seul le bloc change) ; édition sur place
    d'un bloc dans un champ aux mêmes métriques ; Entrée en fin de titre ou de liste crée le bloc suivant (puce reprise
    à l'identique : `-`, `*`, `1.`) ;
  - front matter en panneau repliable ;
  - notes de revue de J9d gardées (ancrées par plage de source, recalées après un `replace_block`).
- [ ] **Step 0 :** `TextView` sait-il éditer ? (`grep -rn "editable\|fn on_input" ~/.cargo/registry/src/*/gpui-kit-1.0.0/src/text*`) ;
  si oui, l'utiliser à la place du champ par bloc, et le dire au rapport.
- [ ] **Step 1 : tests rouges** : `rich_roundtrip_identity` (goldens : listes mixtes, CRLF, tableaux mal alignés,
  HTML brut, front matter) ; `replace_block_only_touches_block` ; `enter_continues_list_marker` ;
  `review_notes_follow_edit`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 rich_ replace_block enter_continues
  review_notes_follow` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « Markdown : mode Riche, édition sur place ».

### Task 4 : Markdown riche (tableaux, `/`, `[[`)

**Files :** Create `crates/nyris-app/src/markdown/rich/{table.rs,slash.rs,wiki.rs}` ; Test : `#[cfg(test)]`, goldens.

**Interfaces :**
- Consumes : T3 ; index des fichiers de l'espace (J9c, palette de fichiers).
- Produces :
  - `table.rs` : `pub fn add_row(src_table: &str, at: usize) -> String`, `add_col`, `del_row`, `del_col` (pur ; garde
    l'alignement `:---:` ; ne réaligne que si la source était alignée) ; poignées à la souris ;
  - `slash.rs` : menu `/` en début de bloc vide (titre 1 à 3, liste, liste numérotée, tâche, citation, encadré, tableau,
    code, séparateur) ; filtrage au clavier ;
  - `wiki.rs` : `[[` ouvre la liste des fichiers de l'espace ; le choix écrit `[[chemin relatif]]` ; un clic sur un lien
    `[[…]]` ouvre le fichier (J9b).
- [ ] **Step 1 : tests rouges** : `table_add_row_col_goldens` ; `table_keeps_alignment_row` ; `slash_menu_items` ;
  `wiki_link_inserts_relative` ; `wiki_link_opens_file`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 table_ slash_ wiki_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « Markdown : tableaux à la souris, menu /, liens [[ ».

### Task 5 : remplacer dans tous les fichiers

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14m T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14m' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : 710 et 711 ont leurs lignes dans `sensitive_requests_classified` ; Step 4 lance
> aussi `every_request_has_explicit_scope`.

**Files :** Create `crates/nyris-daemon/src/files/replace.rs`, `crates/nyris-app/src/search/replace.rs` ; Modify
`proto/nyris/v1/files.proto` (section `// J14m`), `crates/nyris-daemon/src/server.rs`, la vue Rechercher (J9c),
`crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]`, `tests/files.rs`.

**Interfaces :**
- Consumes : `TextSearch` et `TextSearchHits` (J9a, J9c) ; `OperationStarted`, `OperationProgress`, annulation (J5a) ;
  écriture atomique et règles d'écriture de J9a.
- Produces :
  - proto : `ReplaceApply { string search_id = 1; string replacement = 2; repeated ReplaceFile files = 3; }`
    (`ReplaceFile { string path = 1; string sha256 = 2 /* contenu vu à l'aperçu */; repeated uint32 hit_ids = 3; }`) ;
    `ReplaceCancel { string op_id = 1; }` ; `ReplaceDone { uint32 files_written = 1; repeated string skipped = 2;
    repeated string failed = 3; }` ; `ReplaceProgress { string op_id = 1; uint32 done = 2; uint32 total = 3; }` ;
  - `replace.rs` : par fichier, relit, compare la somme ; différente → `skipped` ; sinon applique les occurrences
    cochées (regex avec groupes `$1` si la recherche était une regex) et écrit atomiquement ; annulation entre deux
    fichiers ; les fichiers déjà écrits restent écrits, et la liste le dit ;
  - app : « Remplacer » dans la vue Rechercher, aperçu par fichier (avant et après), cases par fichier et par
    occurrence, « Tout remplacer » ; un fichier ouvert et modifié dans l'éditeur est sauté.
- [ ] **Step 0 :** numéros libres ; forme de `TextSearchHits` (identifiant d'occurrence ?) ; sinon, occurrences
  désignées par `(ligne, colonne, longueur)`.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `replace_applies_checked_hits` ;
  `replace_skips_changed_file` ; `replace_regex_groups` ; `replace_cancel_between_files` ;
  `replace_respects_write_outside` ; app : `replace_preview_diff`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -p nyris-app --
  --test-threads=3 scope replace_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « recherche : remplacer dans tous les fichiers ».

### Task 6 : sélection multiple et `.editorconfig`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14m T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14m' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : 712 (`files_batch`) a sa ligne dans `sensitive_requests_classified` ; Step 4
> lance aussi `every_request_has_explicit_scope`.

**Files :** Create `crates/nyris-daemon/src/files/batch.rs` ; Modify `crates/nyris-daemon/src/files/editorconfig.rs`
(J9b), l'enregistrement de J9b, l'arbre de J9c, `proto/nyris/v1/files.proto` ; Test : `#[cfg(test)]`,
`tests/files.rs`.

**Interfaces :**
- Consumes : `TreeState` (J9c, sélection simple) ; suppression, déplacement, glisser vers un agent (J9c, J7d) ;
  `glob_of` et `EditorConfigGet` (J9b) ; encodages de J9a.
- Produces :
  - arbre : ⇧-clic (plage) et ⌘-clic (ajout) ; sélection gardée par identifiants après `set_items` ; actions de groupe
    (supprimer vers la corbeille, déplacer, glisser vers un agent) ;
  - `FilesBatch { repeated string paths = 1; oneof op { bool trash = 2; string move_to = 3; } }` → `OperationStarted` ;
    règles de J9a appliquées à chaque chemin ;
  - `editorconfig.rs` : `charset` (`utf-8`, `utf-8-bom`, `latin1`, `utf-16be`, `utf-16le`) → encodage d'écriture de J9a
    (non pris en charge → `charset_unsupported`, fichier gardé dans son encodage) ; `trim_trailing_whitespace = true`
    → espaces de fin retirés à l'enregistrement ; champs 520, 521.
- [ ] **Step 0 :** encodages que J9a sait écrire ; `encoding_rs` au lock ?
- [ ] **Step 1 : tests rouges** : `tree_shift_click_range` ; `tree_cmd_click_toggle` ; `selection_survives_set_items`
  ; `batch_trash_and_move` ; `batch_respects_write_outside` ; `charset_written` ; `trim_applies_per_section` ;
  `unknown_keys_still_ignored`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 tree_
  selection_survives batch_ charset_ trim_ unknown_keys` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « fichiers : sélection multiple, charset et espaces de fin ».

### Task 7 : correcteur dans l'éditeur

**Files :** Modify `crates/nyris-app/src/spell/mod.rs` (J14g : `SpellField::EditorMarkdown`), `editor/mod.rs`,
`markdown/rich/edit.rs`, `docs/superpowers/plans/2026-12-24-j14g-langues-correcteur.md` (amendement déjà posé au
commit de ce plan) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `checker_for(SpellField, lang)` (J14g), `SpellField::CommitMessage` (J14g) ; `SpellChecker` de gpui-base.
- Produces :
  - variante `SpellField::EditorMarkdown` ; branchée sur l'éditeur pour les fichiers Markdown (Source et Riche), hors
    blocs de code, code en ligne, liens et front matter ;
  - fichiers `COMMIT_EDITMSG`, `MERGE_MSG` et `TAG_EDITMSG` ouverts dans l'éditeur → `SpellField::CommitMessage` ;
  - aucun autre type de fichier ; réglage `spell.enabled` de J14g ; soulignement et suggestions comme le composeur.
- [ ] **Step 0 :** comment le champ de J14g dessine le soulignement ; même chose sur `EditorView` (relevé).
- [ ] **Step 1 : tests rouges** : `spell_markdown_only` (fichier `.rs` → aucun correcteur) ; `spell_skips_code_spans`
  ; `spell_commit_editmsg` ; `spell_disabled_setting`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 spell_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « éditeur : correcteur dans le Markdown et les messages de commit ».

### Task 8 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-app/tests/`, `crates/nyris-daemon/tests/files.rs`, `docs/features.md`,
`docs/ux-pass.md` ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `editor_parity_e2e` (fichier Markdown ouvert en Riche, tableau modifié, Vim `dd`, `:w`,
  `.editorconfig` appliqué) ; `replace_all_e2e`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (Vim, minimap, mode Riche, Remplacer, sélection multiple) dans `docs/ux-pass.md`.
- [ ] **Step 4 :** `docs/features.md` ; commit « éditeur : bout en bout, features.md » ; RC par le flux de J14a.

## `docs/features.md` : lignes de J14m

| Ligne | Contenu | Tâche | Après J14m |
|---|---|---|---|
| 506 | Éditeur de code (… mode Vim, minimap …) | T1, T2 | note « Vim et minimap : J14m » ; `[x]` si le reste (J9b) est coché |
| 508 | Markdown riche | T3, T4 | `[x]` |
| 520 | Paquets de langue et correcteur | T7 | **partiel** : éditeur ici, paquets et moteur par J14g |

Reports annotés (spec §8.2 J9) : « remplacer partout, sélection multiple, `charset`, `trim_trailing_whitespace` →
J14 » → « J14m T5, T6 ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Rebase interactif et indexation par ligne (éditeur de la liste de rebase) | J14n |
| LSP | J14x |

## Self-review

- **Couverture** : §5.20, point par point. Vim (T1), minimap (T2), Markdown riche (T3, T4), Remplacer (T5), sélection
  multiple et `.editorconfig` (T6), correcteur (T7).
- **Numéros** : dans le bloc de J14m.
- **Pas de place-holder** : l'édition par `TextView` est tranchée au Step 0 de T3, avec un repli écrit.
- **Cohérence** : `VimBuffer`, `split`, `replace_block`, `ReplaceApply`, `SpellField::EditorMarkdown` gardent le même
  nom partout.
