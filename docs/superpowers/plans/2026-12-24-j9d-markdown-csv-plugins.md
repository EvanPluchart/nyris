# J9d — Markdown, notes, CSV, plugins, compléments de l'éditeur : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier des quatre plans de J9 (**J9a → (J9b ∥ J9c) → J9d**). J9d (12 tâches) part de J9b **et** J9c
fusionnés. Il ne prend **aucun numéro** de protocole ni de migration (table de `2026-12-24-j9a-socle-fichiers.md`) :
tout passe par `files.v1` et `editor.v1`. J9 n'est fini qu'après ce plan.

**Goal :** « on lit les specs des agents en Markdown rendu, on y pose des notes de revue, on prend des notes dans le
terminal flottant, on retouche un CSV en tableau, et l'éditeur a les gestes de tous les jours qui manquaient » (spec
§7, Livré) : trois modes Markdown, encadrés, table des matières, cases à cocher, liens et images sûrs, notes de revue
sur l'aperçu, notes du flottant, CSV et TSV, contributions de plugin `iconThemes`, `languages`, `newFiles`, ⌘D, ⌃G,
expressions régulières, page Réglages > Éditeur.

**Architecture :**
- **App** : `crates/nyris-app/src/markdown/` (`mod.rs` les trois modes et le défilement lié, `plugins.rs` encadrés,
  `toc.rs`, `links.rs` liens et images, `review.rs` notes sur l'aperçu) ; `floating_notes.rs` ; `csv_view.rs` ;
  `editor/{next_match.rs,goto_line.rs,regex_search.rs}` ; `settings_window/editor.rs` (page Éditeur et Markdown) ;
  `plugins/contrib.rs` (J8e) gagne les icônes, les langues et les modèles de fichier.
- **Runtime** : `crates/nyris-runtime/src/csv.rs` (analyse et réécriture RFC 4180, pures) ;
  `plugin_manifest.rs` (J8e) apprend `iconThemes`, `languages`, `newFiles`.
- **Démon** : aucune ligne, sauf la validation de manifeste partagée par le runtime (`plugins/` de J8e l'appelle déjà).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`TextView::markdown`, `MarkdownPlugin`,
`MarkdownExtensions::frontmatter()`, `TextViewState::{selected_source_range, source_offset_for_point,
bounds_for_source_offset}`, `SourceHit::offset`, `Table`, `EditorState::{add_selection, set_selections,
set_decorations}`), `regex` 1 (dépendance directe de l'app posée par J9b, déjà dans `Cargo.lock`). Aucune dépendance
neuve.

**Spec :** `docs/superpowers/specs/2026-12-24-j9-editeur-fichiers-design.md`. Sections utilisées : §2 objectifs ; §5.6
« Ce que gpui-base n'a pas » ; §5.11 ; §5.12 ; §5.13 ; §5.16 (Réglages > Éditeur) ; §5.19 (⌘D, ⌃G, ⌘E, palette) ; §5.20 ;
§5.22 (aperçu Markdown) ; §6 lignes J9d ; §7 « J9d » ; §8 l. 502, 508, 515, 516, 517, 520, 521, 526–530. Contrôle du
constructeur : `.superpowers/sdd/j9-spec-builder-check.md`. Plan modèle : `2026-12-24-j8a-socle-cli.md`.

**Sources (MIT) :** Orca, commit `aa011193` : Markdown (rendu par défaut, source au-delà de 600 Ko), CSV (séparateur
forcé par menu, lecture seule au-delà de 1 Mio). Valeurs créditées en tâche 12.

**Écarts du plan avec la spec (faits du code) :**
1. **Front matter par `MarkdownExtensions::frontmatter()`** : gpui-base 1.0.0 n'a pas de `FrontmatterPlugin`
   (`markdown_ext.rs`) ; l'extension est posée par `TextView::markdown_extensions`. Amendement (pré-vol J9/J10, C16) :
   `frontmatter` est un constructeur (`fn frontmatter(mut self) -> Self`) : l'appel est
   `MarkdownExtensions::default().frontmatter()` ; le nœud YAML se rend en bloc de code (`format/markdown.rs`).
2. **`SourceHit` n'est lu que par l'API publique** : `TextViewState::selected_source_range() -> Option<Range<usize>>`
   (notes de revue) et `source_offset_for_point(point) -> Option<SourceHit>` puis `SourceHit::offset()` (défilement
   lié) ; `source_hit` est `pub(super)`. Amendement (pré-vol J9/J10, C16) : `source_offset_for_point` et
   `bounds_for_source_offset(offset, affinity: CaretAffinity)` rendent `None` sans `hit_testable` (faux par défaut), et
   `selected_source_range` exige `selectable` (faux par défaut dans l'état) ; `TextView::markdown(id, md)` garde son
   propre état, donc l'aperçu tient un `Entity<TextViewState>` et se rend par `TextView::new(&state)`.
3. **Les occurrences d'une expression régulière sont surlignées par `set_decorations`** (`TextDecoration { range, style
   }` de gpui-base) : la recherche de gpui-base ne connaît que le texte et le mot entier.
4. **`languages` n'était pas une clé de contribution de J8e** : la tâche 7 l'ajoute, avec `iconThemes` et `newFiles`
   (tâche 6, 7) ; `syntaxes` et `customEditors` restent refusées, nommant J12 (Amendement (J9) du plan J8e).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12**, en série (un seul agent lourd).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | Markdown | 1–3 | `nyris-app/src/{markdown/*,editor/mod.rs,view_slot.rs,keymap/defaults.rs}` |
| 2 | flottant | 4 | `nyris-app/src/{floating.rs,floating_notes.rs,commands.rs}` |
| 3 | CSV | 5 | `nyris-runtime/src/csv.rs`, `nyris-app/src/csv_view.rs` |
| 4 | plugins | 6, 7 | `nyris-runtime/src/plugin_manifest.rs`, `nyris-app/src/{plugins/contrib.rs,files_panel/{icons.rs,actions.rs}}`, `nyris-runtime/src/languages.rs` |
| 5 | éditeur | 8–10 | `nyris-app/src/editor/{next_match.rs,goto_line.rs,regex_search.rs,status.rs}`, `keymap/defaults.rs` |
| 6 | réglages | 11 | `nyris-app/src/{settings_window/editor.rs,commands.rs}` |
| 7 | seule | 12 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Décomptes** (Amendement (pré-vol J9/J10, C12)) : Chaque tâche qui ajoute une commande de palette met à jour, dans la même tâche, le décompte de sa catégorie dans
  les tests de `commands.rs` (convention de J3b à J5e ; `every_command_is_wired` de `shell.rs` reste vert).

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J9d.

**Markdown**
- « **Trois modes** par onglet : « Aperçu » (`TextView` Markdown GFM de gpui-base : tableaux, listes de tâches, blocs de
  code colorés, liens, images de l'espace, front matter […]), « Source » (l'éditeur) et « Côte à côte » (défilement lié
  par `SourceHit`) » ; « **un `.md` s'ouvre en Aperçu, ⌘E bascule vers Source** (réglage `markdown.defaultView`) » ;
  « **un `.md` de plus de 1 Mio s'ouvre en Source, l'Aperçu reste à un clic** ».
- « **l'app pose toujours `on_link_click` et `image_source` sur le `TextView`** » : « liens : relatif ou `file:` →
  onglet, par la garde `FileRef` ; `#ancre` → suivie ; `http(s)` et `mailto` → navigateur du système (VS Code) ; tout
  autre schéma → refusé, avec un toast » ; « images : de l'espace → `FileRead { raw }` ; `data:` → permises ;
  `http(s)` → jamais chargées, remplacées par « Image distante non chargée » (anti-objectif « aucun client HTTP ») ».
- Encadrés « `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` » par un `MarkdownPlugin`, « avec icône
  et titre » ; « table des matières repliable à gauche (titres) ; cases à cocher qui modifient la source » ;
  « ` ```mermaid ` est montré en source, avec « Aperçu Mermaid : J12 » ».
- Notes de revue : « sélectionner un passage rendu puis ⌘⇧A (raccourci de J5b) crée une note de J5b sur les lignes
  source du passage » ; « **les notes Markdown sont celles de J5b, envoyées à l'agent de la même façon** ».
- WYSIWYG, menu `/`, tableaux à la souris, liens `[[` → J14.

**Notes du flottant**
- « une note y est une **feuille** `editor` de plus, dans un split, sans barre d'onglets. « Nouvelle note » […] crée
  `<NYRIS_HOME>/notes/<AAAA-MM-JJ-HHmm>.md` et l'ouvre en Source ; « Notes… » liste les notes existantes » ; « racine
  spéciale `notes` (`FileRef { root: NOTES, path }`), garde de chemin comprise. Enregistrement automatique toujours actif
  pour une note (1 s) ».

**CSV et TSV**
- « `.csv` et `.tsv` s'ouvrent en tableau (`Table` de gpui-component, virtualisé), « Source » à côté. Analyse RFC 4180
  (guillemets, guillemets doublés, retours à la ligne dans une cellule) par une fonction pure de `nyris-runtime` » ;
  « séparateur détecté (virgule, point-virgule, tabulation), forcé par un menu » ; « l'écriture réécrit le fichier avec
  ses guillemets d'origine là où rien n'a changé » ; « Au-delà de 1 Mio : lecture seule paginée ».

**Plugins** (profil `data`, format de J8e)
- « `iconThemes` : un dossier d'icônes SVG et une table (extension, nom, dossier → icône) ; un seul thème actif ;
  `languages` : associations extension ou nom de fichier → une grammaire **livrée** (`{"*.mdx": "markdown"}`) ;
  `newFiles` : modèles de « Nouveau fichier… » (nom, texte) » ; « **`customEditors` et les grammaires neuves
  (`syntaxes`) partent en J12** ». Chemins de manifeste : règles de `check_tree` (J8e).

**Éditeur**
- ⌘D : « sur `add_selection` et la recherche de gpui-base » ; ⌃G : « un champ `ligne[:colonne]` dans une petite
  surcouche, puis curseur et défilement » ; expressions régulières : « `regex` […] côté app, bouton `.*` dans la barre
  de recherche, remplacement avec `$1` » ; « Avant J9d, ces gestes n'existent pas : l'app ne les annonce ni dans la
  palette ni dans les menus. »
- Clavier : ⌘D / Ctrl+D (`Editor` ; ⌘D reste « scinder » dans `Terminal`) ; ⌃G / Ctrl+G (`Editor`) ; ⌘E / Ctrl+E
  (`Editor`, Markdown) ; règles AZERTY de J8 et contrôle de conflits de J1.
- Réglages > Éditeur : « enregistrement automatique et délai, formater à l'enregistrement, ligne finale, fins de ligne,
  retour à la ligne, police, blame en ligne, onglets d'aperçu, vue Markdown par défaut, « Ouvrir dans » ».

**Interface** : textes en français ; Atelier, un seul accent ambre `#e0a458` (focus, curseur, ligne courante de la
marge, non-lu, setup en cours, ligne de dépôt). Encadrés, occurrences de ⌘D et de l'expression, cases cochées : jamais
ambre (couleurs d'information, d'avertissement, de recherche du thème). Accessibilité : « titres exposés comme
titres ; cases à cocher comme cases », ligne et colonne annoncées à l'aller à la ligne.

**Machine et tests**
- Avant toute construction lourde : `uptime` ; charge au-dessus de `sysctl -n hw.ncpu` → attendre et prévenir.
- **Portes** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n
  10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace
  --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** : J9d ne touche pas le code du démon ; si une tâche le touche quand même (validation de manifeste
  appelée par le démon), la commande de J9a (faux compilateur C, `cargo clippy -j 3 --target x86_64-pc-windows-msvc -p
  nyris-daemon --all-targets -- -D warnings`) passe avant le commit.
- Tests de l'app sans tête, faux démon ; aucun implémenteur ne lance `nyris-app` ; aucun processus laissé derrière soi ;
  échéances réelles, horloge suspendue pour les délais.
- Aucun code GPL lu ; gpui, gpui-kit (Apache-2.0) et Orca (MIT) seulement. **Aucun client HTTP, aucune requête réseau**
  (images distantes jamais chargées).

## Review Focus

1. **Un lien ou une image piégés dans un `.md` d'agent** : `vscode://`, `x-apple.systempreferences:`, `smb://`,
   `file:///etc/passwd` hors de l'espace → refusés ou passés par la garde ; image `https://` jamais chargée ; image
   `../../x.png` hors de l'espace → refusée. → tâche 2 (`link_schemes_filtered`, `remote_image_never_loaded`,
   `relative_image_through_guard`).
2. **Note de revue sur un passage rendu** qui couvre un tableau et un bloc de code : les lignes source sont justes (début
   et fin), la note part par le circuit de J5b. → tâche 3 (`preview_note_maps_source_lines`).
3. **Réécriture d'un CSV** où une seule cellule change : tous les autres octets (guillemets d'origine, CRLF, BOM)
   restent identiques. → tâche 5 (`rewrite_keeps_untouched_bytes`).
4. **Thème d'icônes de plugin** qui pointe hors de son dossier ou vers un fichier non SVG : refusé à l'installation ; un
   seul thème actif. → tâche 6 (`icon_theme_paths_checked`).
5. **Expression régulière catastrophique ou invalide** dans la recherche du fichier : aucun gel (taille bornée), message
   sous le champ ; `$1` remplacé. → tâche 10 (`regex_bounded`, `replace_with_groups`).

---

### Task 1 : Markdown — Aperçu, Source, Côte à côte, défilement lié, Source au-delà de 1 Mio

**Files :** Create `crates/nyris-app/src/markdown/mod.rs` ; Modify `crates/nyris-app/src/{editor/mod.rs,view_slot.rs,
keymap/defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` de `markdown/mod.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `EditorView`, `Buffer`, `LeafState.mode` (J9b), `TextView::new(&state)`, `markdown_extensions(
  MarkdownExtensions::default().frontmatter())`, `TextViewState::{markdown, hit_testable, selectable, set_text,
  source_offset_for_point, bounds_for_source_offset}`, `CaretAffinity`, `Settings` (Amendement (pré-vol J9/J10, C16) :
  état `cx.new(|cx| TextViewState::markdown(&texte, cx).hit_testable(true).selectable(true))`, relu par `set_text`).
- Produces :
  - `pub(crate) enum MdMode { Preview, Source, Split }` ; `pub(crate) fn initial_mode(size: u64, setting: &str) ->
    MdMode` (pure : > 1 Mio → `Source` ; sinon `markdown.defaultView` : `preview` (défaut), `source`, `split`) ;
    gardé dans `state.mode` de la feuille ;
  - `EditorView` d'un `.md` / `.markdown` : barre « Aperçu · Source · Côte à côte » ; l'aperçu se rend depuis le
    **même tampon** (J9b), relu 150 ms après la dernière frappe ; ⌘E (Ctrl+E) bascule Aperçu ↔ Source ;
  - défilement lié en Côte à côte : ligne source en haut de l'éditeur → `bounds_for_source_offset(offset,
    CaretAffinity::Downstream)` dans l'aperçu (C16) ;
    défilement de l'aperçu → `source_offset_for_point(point)` puis `SourceHit::offset()` → ligne de l'éditeur ; une
    garde empêche la boucle (le côté qui défile mène, 100 ms) ;
  - bloc ` ```mermaid ` montré en source avec la légende « Aperçu Mermaid : J12 ».
- [ ] **Step 1 : tests rouges** : `initial_mode_rules` ; au faux démon : `md_opens_in_preview` ; `big_md_opens_source` ;
  `cmd_e_toggles` ; `split_scroll_linked` (défiler l'éditeur à la ligne 120 → l'aperçu montre le titre de la ligne
  120 ; et inversement) ; `frontmatter_rendered` ; `mermaid_caption` ; `defaults.rs` : `markdown_toggle_binding`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 initial_mode md_opens big_md cmd_e_
  split_scroll frontmatter_rendered mermaid_caption markdown_toggle` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « Markdown : Aperçu, Source, Côte à côte ».

### Task 2 : encadrés, table des matières, cases à cocher ; liens et images toujours filtrés

**Files :** Create `crates/nyris-app/src/markdown/{plugins.rs,toc.rs,links.rs}` ; Modify
`crates/nyris-app/src/markdown/mod.rs` ; Test : `#[cfg(test)]` de chaque fichier.

**Interfaces :**
- Consumes : `MarkdownPlugin` (gpui-base `markdown_ext.rs`), `TextView::{plugin, on_link_click, image_source}`,
  `open_file` (J9a), `client.file_read { raw }`, `cx.open_url`, `apply_lsp_edits` (J9b, case cochée).
- Produces :
  - `plugins.rs` : `pub(crate) struct Callouts` (`MarkdownPlugin`) : `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`,
    `[!WARNING]`, `[!CAUTION]` → bloc avec icône Lucide et titre « Note », « Astuce », « Important », « Attention »,
    « Prudence » (couleurs d'information, de réussite, d'accent secondaire du thème, d'avertissement, de danger ; jamais
    ambre) ;
  - `toc.rs` : `pub(crate) fn headings(md: &str) -> Vec<(u8 /* niveau */, String, usize /* offset source */)>` (pure,
    titres ATX et Setext, hors blocs de code) ; panneau « Sommaire » repliable à gauche de l'aperçu ; clic → défilement ;
  - cases à cocher : clic sur `- [ ]` / `- [x]` de l'aperçu → édition de la source au même offset (`[ ]` ↔ `[x]`) par
    `apply_lsp_edits`, tampon modifié ;
  - `links.rs` : `pub(crate) enum LinkAction { OpenFile(v1::FileRef, Option<u32>), Anchor(String), System(String),
    Refused(String) }` ; `pub(crate) fn classify_link(href: &str, doc: &v1::FileRef) -> LinkAction` (pure : relatif ou
    `file:` → `OpenFile` résolu contre le dossier du document, la garde de J9a jugeant au démon ; `#…` → `Anchor` ;
    `http`, `https`, `mailto` → `System` ; tout le reste → `Refused`) ; `pub(crate) enum ImageAction { Workspace(
    v1::FileRef), Data, Remote }` ; `pub(crate) fn classify_image(src: &str, doc: &v1::FileRef) -> ImageAction` ;
    `on_link_click` et `image_source` **toujours** posés : `Refused` → toast « Lien refusé : <schéma> » ; `Remote` →
    « Image distante non chargée » ; `Workspace` → `FileRead { raw }` (refus de la garde → « Image hors de l'espace »).
- [ ] **Step 1 : tests rouges** : `callout_kinds` ; `headings_skip_code` ; `link_schemes_filtered` (`vscode://x`,
  `x-apple.systempreferences:`, `smb://h/s`, `javascript:` → `Refused` ; `https://a` → `System` ; `./b.md#t` →
  `OpenFile`) ; `image_kinds` ; au faux démon : `remote_image_never_loaded` (aucune requête, texte de remplacement) ;
  `relative_image_through_guard` (`../../x.png` → `FileRead` refusé `outside_workspace` → texte « Image hors de
  l'espace ») ; `checkbox_edits_source` ; `toc_click_scrolls`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 callout_kinds headings_skip
  link_schemes image_kinds remote_image relative_image checkbox_edits toc_click` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « Markdown : encadrés, sommaire, cases, liens et images sûrs ».

### Task 3 : notes de revue sur l'aperçu (notes de J5b)

**Files :** Create `crates/nyris-app/src/markdown/review.rs` ; Modify `crates/nyris-app/src/{markdown/mod.rs,
diff/notes.rs}` ; Test : `#[cfg(test)]` de `review.rs`.

**Interfaces :**
- Consumes : `TextViewState::selected_source_range()` (écart 2 ; l'état de la tâche 1, `selectable(true)` : C16), `DiffAddNote` (⌘⇧A, J5b `diff/notes.rs`),
  `ReviewNoteSet`, `nyris-runtime/src/review.rs` (J5b).
- Produces :
  - `pub(crate) fn source_lines(md: &str, range: Range<usize>) -> (u32, u32)` (pure : offsets → lignes 1-based de début
    et de fin, fin exclue si elle tombe en début de ligne) ;
  - ⌘⇧A dans l'aperçu (contexte `MarkdownPreview`, le même `DiffAddNote`) : sélection rendue → champ de note de J5b
    sur `(chemin, début, fin)` de la source ; pas de sélection → ligne du point cliqué ; la note est une note de J5b
    (même stockage, même envoi à l'agent), visible aussi en Source dans la marge.
- [ ] **Step 1 : tests rouges** : `source_lines_bounds` ; au faux démon : `preview_note_maps_source_lines` (sélection qui
  couvre un tableau et un bloc de code → `ReviewNoteSet` avec les lignes 12 à 19) ; `preview_note_same_circuit` (la note
  apparaît dans la liste de revue de J5b et part avec « Envoyer à l'agent »).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 source_lines preview_note` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « Markdown : notes de revue sur l'aperçu ».

### Task 4 : notes du terminal flottant (racine `notes`, feuille `editor` dans le flottant)

**Files :** Create `crates/nyris-app/src/floating_notes.rs` ; Modify `crates/nyris-app/src/{floating.rs,commands.rs,
editor/save.rs}` ; Test : `#[cfg(test)]` de `floating_notes.rs`.

**Interfaces :**
- Consumes : flottant de J2c2 (`floating.rs`, arbre nu), `open_file::editor_leaf` (J9a), `FileRef { root: NOTES }`,
  `client.{file_write, dir_list}`, `AutoSave` (J9b).
- Produces :
  - `pub(crate) fn note_name(now: OffsetDateTime) -> String` (pure : `AAAA-MM-JJ-HHmm.md` ; pris → `…-HHmm-2.md`) ;
  - bouton « Nouvelle note » du flottant et commande de palette : `FileWrite { create_only }` d'un texte vide dans
    `notes/`, puis feuille `editor` ajoutée **dans un split** du flottant, en Source ;
  - « Notes… » (bouton et palette) : `DirList` de la racine `notes`, plus récentes d'abord ; choisir → feuille dans le
    flottant ;
  - enregistrement automatique toujours actif (1 s) pour un `FileRef` de racine `NOTES`, quel que soit
    `editor.autoSave`.
- [ ] **Step 1 : tests rouges** : `note_name_format` ; au faux démon : `new_note_in_floating_split` ;
  `notes_list_newest_first` ; `notes_always_autosave` (réglage désactivé → `FileWrite` 1 s après la frappe).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 note_name new_note notes_list
  notes_always` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « flottant : notes Markdown ».

### Task 5 : CSV et TSV — analyse, tableau, modification, BOM gardé, grands fichiers en lecture seule

**Files :** Create `crates/nyris-runtime/src/csv.rs`, `crates/nyris-app/src/csv_view.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/{editor/mod.rs,view_slot.rs}` ; Test : `#[cfg(test)]` de
`csv.rs`, `csv_view.rs`.

**Interfaces :**
- Consumes : `Buffer` (J9b ; texte, `bom`, `eol`), `Table` de gpui-kit (virtualisé), enregistrement de J9b.
- Produces (en-tête : Orca, séparateur forcé et lecture seule au-delà de 1 Mio) :
  - `csv.rs` (pur) : `pub struct Cell { pub span: Range<usize> /* octets source, guillemets compris */, pub value: String,
    pub quoted: bool }` ; `pub struct Grid { pub rows: Vec<Vec<Cell>>, pub sep: u8 }` ; `pub fn detect_sep(text: &str) ->
    u8` (`,`, `;`, `\t` : le plus constant sur les 20 premières lignes ; `.tsv` → `\t`) ; `pub fn parse(text: &str, sep:
    u8) -> Grid` (RFC 4180 : guillemets, `""`, retours à la ligne dans une cellule, CRLF ou LF) ; `pub fn rewrite(text:
    &str, grid: &Grid, edits: &[Edit]) -> String` : seuls les octets des cellules modifiées, des lignes ou colonnes
    ajoutées ou retirées changent ; une valeur qui contient le séparateur, un guillemet ou une fin de ligne est citée ;
    les fins de ligne neuves suivent celles du fichier ; `pub enum Edit { Set { row, col, value }, InsertRow(usize),
    RemoveRow(usize), InsertCol(usize), RemoveCol(usize) }`.
  - `csv_view.rs` : `.csv`, `.tsv` → mode « Tableau » (défaut) et « Source » ; double-clic → cellule modifiée ; menu de
    ligne et de colonne (ajouter avant, après, retirer) ; menu « Séparateur » (Automatique, Virgule, Point-virgule,
    Tabulation) ; l'édition change le tampon de J9b (même enregistrement, mêmes brouillons, même bandeau de conflit) ;
    fichier de plus de 1 Mio → tableau en lecture seule, paginé par 1 000 lignes, « Source » modifiable.
- [ ] **Step 1 : tests rouges** : `parse_rfc4180` (guillemets, `""`, retour à la ligne dans une cellule) ;
  `detect_sep_cases` ; `rewrite_keeps_untouched_bytes` (fichier avec BOM, CRLF, cellules citées et non citées ; une
  cellule changée → diff octet à octet limité à cette cellule) ; `rewrite_quotes_when_needed` ; `insert_remove_rows_cols`
  ; au faux démon : `csv_edit_marks_dirty_and_saves` ; `big_csv_read_only_paged`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 parse_rfc4180
  detect_sep rewrite_ insert_remove csv_edit big_csv` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « CSV et TSV en tableau modifiable ».

### Task 6 : contributions de plugin `iconThemes`

**Files :** Modify `crates/nyris-runtime/src/plugin_manifest.rs`, `crates/nyris-app/src/{plugins/contrib.rs,
files_panel/icons.rs,settings_window/*}`, fixtures `crates/nyris-runtime/tests/fixtures/plugins/ok-icons/` ; Test :
`#[cfg(test)]` de `plugin_manifest.rs`, `contrib.rs`, `icons.rs`.

**Interfaces :**
- Consumes : `plugin_manifest::{parse, check_tree}` (J8e), `contrib::{Active, active, apply}` (J8e), `icon_for`,
  `FileIcon` (J9c T6).
- Produces :
  - manifeste (profil `data`) : `contributes.iconThemes: [{ "id", "title", "path": "icons/theme.json" }]` ;
    `theme.json` : `{ "folder": "<svg>", "folderOpen": "<svg>", "file": "<svg>", "extensions": {"rs": "<svg>"},
    "names": {"Cargo.toml": "<svg>"}, "folders": {"src": "<svg>"} }` ; `check_tree` vérifie que chaque SVG est dans le
    dossier du plugin, sans `..` ni lien qui sort, et commence par `<svg` ou `<?xml` (64 Kio au plus) ; sinon
    `plugin_invalid` ;
  - `iconThemes` n'est plus refusée (le test `later_contribution_names_milestone` de J8e est mis à jour : `iconThemes`
    accepté, `syntaxes` → « J12 ») ;
  - `contrib.rs` : `Active.icon_themes` ; réglage `explorer.iconTheme` (id, défaut `lucide`) dans Réglages > Apparence ;
    un seul thème actif ; `icons.rs` : `icon_for` consulte le thème actif (nom, puis dossier, puis extension, puis
    défaut) avant la table Lucide.
- [ ] **Step 1 : tests rouges** : `icon_theme_parses` (fixture `ok-icons`) ; `icon_theme_paths_checked` (SVG hors du
  dossier, lien qui sort, fichier PNG renommé `.svg` → `plugin_invalid`) ; `later_contribution_names_milestone`
  (mis à jour) ; `active_icon_theme_wins` ; `one_theme_active`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 icon_theme
  later_contribution active_icon one_theme` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes (porte Windows si le démon est recompilé avec un changement de comportement).
- [ ] **Step 5 :** commit « plugins : thèmes d'icônes ».

### Task 7 : contributions `languages` et `newFiles`, « Nouveau fichier… »

**Files :** Modify `crates/nyris-runtime/src/{plugin_manifest.rs,languages.rs}`, `crates/nyris-app/src/{plugins/
contrib.rs,files_panel/actions.rs,editor/mod.rs}`, fixtures `ok-languages/` ; Test : `#[cfg(test)]` de
`plugin_manifest.rs`, `languages.rs`, `contrib.rs`, `actions.rs`.

**Interfaces :**
- Consumes : `language_for(.., plugin: &[(String, String)])` (J9b T4), `WITHOUT_GRAMMAR`, actions de l'explorateur (J9c
  T3).
- Produces :
  - manifeste : `contributes.languages: { "<motif>": "<langue livrée>" }` (motif `globset` sur le nom ; langue ∈ celles
    que `language_for` connaît et qui ont une grammaire, sinon `plugin_invalid` « Langue inconnue : <x> (grammaires
    neuves : J12) ») ; `contributes.newFiles: [{ "id", "title", "name": "<nom par défaut>", "path": "templates/x.tsx"
    }]` (64 Kio au plus par modèle) ; `customEditors`, `syntaxes` restent refusées et nomment J12 ;
  - `contrib.rs` : `Active.languages` (passées à `language_for`, après `files.associations` de l'utilisateur) ;
    `Active.new_files` ;
  - explorateur : « Nouveau fichier… » (sous « Nouveau fichier ») liste les modèles des plugins actifs ; choisir → nom
    proposé dans le champ en ligne, `FileOp { create_file: <texte du modèle> }`.
- [ ] **Step 1 : tests rouges** : `languages_contribution_rules` (`{"*.mdx": "markdown"}` accepté ; `"cobol"` refusé) ;
  `plugin_association_after_user` ; `new_file_template_creates` (faux démon : `create_file` avec le texte) ;
  `custom_editors_name_j12`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 languages_contribution
  plugin_association new_file_template custom_editors` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « plugins : associations de langue, modèles de fichier ».

### Task 8 : « Occurrence suivante en sélection » (⌘D)

**Files :** Create `crates/nyris-app/src/editor/next_match.rs` ; Modify `crates/nyris-app/src/{editor/mod.rs,
keymap/defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` de `next_match.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `EditorState::{selected_range, add_selection, set_selections}` (gpui-base).
- Produces : `pub(crate) fn next_occurrence(text: &str, selections: &[Range<usize>]) -> Option<Range<usize>>` (pure :
  sélection vide → le mot sous le curseur ; sinon la prochaine occurrence exacte du texte de la dernière sélection,
  après elle, en bouclant, en sautant celles déjà sélectionnées ; aucune → `None`) ; action `SelectNextOccurrence` (⌘D
  / Ctrl+D dans `Editor` ; ⌘D reste « scinder » dans `Terminal`) → `add_selection` et défilement vers elle ; commande
  de palette et menu Sélection.
- [ ] **Step 1 : tests rouges** : `next_occurrence_word_then_matches` ; `wraps_and_skips_selected` ;
  `defaults.rs` : `cmd_d_editor_vs_terminal` ; tests de J1 verts.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 next_occurrence wraps_and cmd_d_editor
  defaults_ no_default no_dead` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « éditeur : occurrence suivante en sélection ».

### Task 9 : « Aller à la ligne » (⌃G)

**Files :** Create `crates/nyris-app/src/editor/goto_line.rs` ; Modify `crates/nyris-app/src/{editor/{mod.rs,status.rs},
keymap/defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` de `goto_line.rs`.

**Interfaces :**
- Consumes : `EditorState::{set_selected_range, scroll_to …}` (gpui-base), élément « Ln, Col » (J9b T8), `LiveRegion`.
- Produces : `pub(crate) fn parse_target(s: &str, lines: u32) -> Option<(u32, u32)>` (pure : `42`, `42:7`, `42,7` ;
  bornée au nombre de lignes ; colonne bornée à la ligne) ; surcouche « Aller à la ligne » (⌃G / Ctrl+G dans `Editor` ;
  clic sur l'élément « Ln, Col ») avec le champ `ligne[:colonne]` ; Entrée → curseur posé, ligne centrée, annonce
  « Ligne 42, colonne 7 ».
- [ ] **Step 1 : tests rouges** : `parse_target_forms` ; au faux démon : `goto_moves_and_announces` ;
  `status_click_opens_goto`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 parse_target goto_moves
  status_click_opens` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « éditeur : aller à la ligne ».

### Task 10 : expressions régulières dans la recherche du fichier

**Files :** Create `crates/nyris-app/src/editor/regex_search.rs` ; Modify `crates/nyris-app/src/editor/mod.rs` ;
Test : `#[cfg(test)]` de `regex_search.rs`.

**Interfaces :**
- Consumes : barre de recherche de gpui-base (`set_search_query`, `set_search_whole_word`, `set_search_replace_mode`),
  `EditorState::set_decorations` (écart 3), `apply_lsp_edits` (J9b), `regex` 1.
- Produces : bouton `.*` dans la barre de recherche de l'éditeur ; actif → `pub(crate) fn find_all(text: &str, pat: &str,
  case: bool, whole_word: bool) -> Result<Vec<Range<usize>>, String>` (pure : `RegexBuilder` avec `size_limit` 1 Mio et
  `dfa_size_limit` 1 Mio, 10 000 occurrences au plus ; invalide → message de `regex`) ; occurrences surlignées par
  `set_decorations` (couleur de recherche du thème), Entrée / ⇧Entrée → suivante / précédente ; remplacement :
  `pub(crate) fn replace_all(text: &str, pat, rep: &str, ..) -> Vec<(Range<usize>, String)>` (`$1`, `${nom}` par
  `Captures::expand`) appliqué par `apply_lsp_edits` en une passe, ⌘Z l'annule.
- [ ] **Step 1 : tests rouges** : `find_all_modes` ; `regex_bounded` (motif `(a*)*b` sur 100 000 `a` → réponse en moins de
  1 s ou erreur de taille ; aucun gel) ; `invalid_pattern_message` ; `replace_with_groups` (`(\w+)@(\w+)` → `$2 at $1`) ;
  au faux démon : `regex_toggle_highlights`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 find_all regex_bounded
  invalid_pattern replace_with_groups regex_toggle` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « éditeur : recherche par expression régulière ».

### Task 11 : réglages Éditeur et Markdown, palette

**Files :** Create `crates/nyris-app/src/settings_window/editor.rs` ; Modify `crates/nyris-app/src/{settings_window/
mod.rs,commands.rs,menus.rs}` ; Test : `#[cfg(test)]` de `settings_window/editor.rs`, `commands.rs`.

**Interfaces :**
- Consumes : clés de J9b (`editor.autoSave`, `editor.autoSaveDelay`, `editor.formatOnSave`, `editor.insertFinalNewline`,
  `editor.eol`, `editor.wordWrap`, `editor.fontFamily`, `editor.inlineBlame`, `editor.previewTabs`, `editor.openIn`),
  `markdown.defaultView` (tâche 1), `explorer.autoReveal`, `explorer.hideIgnored` (J9c), `Settings`, fenêtre de réglages
  (J2c1).
- Produces :
  - page « Éditeur » : enregistrement automatique (interrupteur, délai 250 à 10 000 ms), formater à l'enregistrement,
    ligne finale, fins de ligne (Automatique, LF, CRLF), retour à la ligne, police (vide = celle du terminal), blame en
    ligne, onglets d'aperçu, vue Markdown par défaut (Aperçu, Source, Côte à côte), « Ouvrir dans » (liste éditable de
    8 entrées au plus : nom, commande ; entrées connues proposées : `code`, `cursor`, `zed`, `windsurf`, `idea`,
    `webstorm`, `pycharm`, `rustrover`, `goland`) ; section « Explorateur » (suivre l'onglet actif, masquer les
    ignorés) ; une valeur hors bornes est ramenée et signalée ;
  - palette : « Ouvrir un fichier… », « Nouvelle note », « Rechercher dans l'espace », « Rouvrir l'onglet fermé »,
    « Rouvrir avec l'encodage… », « Changer les fins de ligne », « Formater le document », « Basculer le blame en
    ligne », « Corbeille de Nyris… », « Aller à la ligne », « Occurrence suivante en sélection » — un test vérifie que
    chacune existe et qu'aucune n'est annoncée sans son action.
- [ ] **Step 1 : tests rouges** : `editor_page_writes_keys` (chaque contrôle écrit sa clé ; autres clés gardées) ;
  `delay_clamped` ; `open_in_max_8` ; `palette_has_j9_commands`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 editor_page delay_clamped open_in_max
  palette_has_j9` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « réglages : Éditeur et Markdown ».

### Task 12 : accessibilité, bout en bout, notices, `features.md`, reports (seule)

**Files :** Create `crates/nyris-app/tests/markdown_e2e.rs` ; Modify `crates/nyris-app/src/markdown/*` (accessibilité),
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/markdown_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède, J9a à J9c fusionnés.
- Produces :
  - accessibilité de l'aperçu : titres exposés comme titres (niveau), cases à cocher comme cases (cochée ou non), liens
    comme liens ;
  - `j9d_markdown_end_to_end` (démon réel, app sans tête) : ouvrir une spec `.md` → Aperçu ; lien `vscode://` refusé ;
    image relative affichée ; sélection d'un passage → ⌘⇧A → note de J5b ; ⌘E → Source ; ⌘D deux fois → trois
    sélections ; ⌃G `10` ; recherche `.*` ; nouvelle note dans le flottant ; CSV : une cellule modifiée puis ⌘S.
- [ ] **Step 1 : tests rouges** : `a11y_preview_roles` ; `j9d_markdown_end_to_end`.
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  -p nyris-app -- --test-threads=3 a11y_preview j9d_markdown` → FAIL, puis implémenter → PASS.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md` : section Orca (Markdown rendu par défaut et seuil de la source, CSV :
  séparateur forcé, lecture seule au-delà de 1 Mio). `docs/features.md` :
  - l. 502 `[x]` (« notes en feuilles du flottant ») ; l. 508 `[~]` (« Aperçu, Source, Côte à côte, encadrés, front
    matter, sommaire, notes de revue ; WYSIWYG, menu `/`, tableaux à la souris, liens `[[` → J14 ») ; l. 515 `[x]` ;
    l. 517 `[~]` (« thèmes d'icônes, associations, modèles ; éditeurs personnalisés et grammaires neuves → J12 ») ;
  - reports écrits sur leur ligne, sans coche : l. 516 (« → J12 : vue web, noyaux ») ; l. 520 (« → J14 ») ; l. 521
    (« → J12 ») ; l. 526 (« → J12 et J11 ») ; l. 527, 528, 529, 530 (« → J12 »).
  - Contrôle : chaque ligne de la table de J9a est retrouvée **par son texte** (les numéros 501–530 sont ceux de
    `j3-projets` au lancement de J9 et peuvent avoir glissé si un plan J4 à J8 a inséré des lignes) ; chaque ligne
    encore non cochée porte son jalon ; aucune ligne sans tâche.
- [ ] **Step 4 :** suite complète une fois : build, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  --workspace -- --test-threads=3`, clippy, fmt (porte Windows si le démon a changé) → verts.
- [ ] **Step 5 :** commit « J9d : accessibilité, bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire) :** lire une spec Markdown en Aperçu, y poser une note, l'envoyer à l'agent du
terminal ; VoiceOver sur l'aperçu.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Aperçu Mermaid, HTML, PDF, audio, vidéo, EPUB, HEIC ; export HTML → PDF ; Jupyter ; éditeurs personnalisés et grammaires de plugin ; schémas JSON | J12 |
| WYSIWYG Markdown, menu `/`, tableaux à la souris, liens `[[` ; mode Vim, minimap ; paquets de langue, correcteur ; sélection multiple de l'explorateur ; remplacer dans tous les fichiers | J14 |
| Hôtes d'appareils, routage WSL, Remote-SSH, copie entre hôtes | J11 |

## Self-review

- **Couverture de la spec** : §5.11 → 1, 2, 3 ; §5.12 → 4 ; §5.13 → 5, 6, 7 ; §5.6 (⌘D, ⌃G, regex) → 8, 9, 10 ; §5.16
  (Réglages > Éditeur, clic sur « Ln, Col ») → 9, 11 ; §5.19 (⌘D, ⌃G, ⌘E, palette) → 1, 8, 9, 11 ; §5.22 (aperçu) →
  12 ; §6 (CSV, associations de plugin, lien `vscode://`, image `https://`, image relative, ⌘D, ⌃G, regex, Markdown
  trois modes, note sur l'aperçu, CSV modifié) → 1 à 10 ; §8 lignes reportées → 12.
- **Types** : `MdMode` (T1) ; `LinkAction`, `ImageAction` (T2) ; `Grid`, `Edit` (T5) ; `Active.{icon_themes,
  languages, new_files}` (T6, T7) ; `next_occurrence`, `parse_target`, `find_all` (T8 à T10).
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs, assertions ; aucun corps de fonction.
