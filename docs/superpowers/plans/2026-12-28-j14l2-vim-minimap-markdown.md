# J14l2 — Mode Vim, minimap, Markdown riche : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de parité (spec §10.1, R33 au §14). Part de J14a, J9b et J9d fusionnés ; tourne en parallèle de
J14l1 et J14l3. **Aucun numéro** de protocole ni de migration : tout est dans l'app (réglages par le registre de J14a).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14L2`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « un mode Vim pour qui en a l'habitude, une minimap désactivée par défaut, et un mode « Riche » qui édite le
Markdown sur place sans changer le Markdown écrit » (spec §5.18).

**Architecture :**
- **App** : module neuf `crates/nyris-app/src/editor/vim/{mod.rs,state.rs,motions.rs,operators.rs,objects.rs,
  registers.rs,ex.rs,keys.rs}` (machine à états pure, branchée sur l'`EditorView` de J9b) ; `crates/nyris-app/src/editor/
  minimap.rs` ; module neuf `crates/nyris-app/src/markdown/rich/{mod.rs,model.rs,serialize.rs,blocks.rs,table.rs,
  slash.rs,wikilink.rs,front_matter.rs}` greffé sur la vue Markdown de J9d (`crates/nyris-app/src/markdown/`).
- **Runtime** : aucun ; **démon** : aucun (la liste des fichiers de l'espace pour `[[` vient de `FileSearch` de J9a).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`EditorState`, `TextView`, menus flottants) ; le lecteur
Markdown déjà utilisé par J9d (même crate, même version) ; aucun crate neuf.

**Spec :** §2 objectif 12 ; §5.18 « Mode Vim », « Minimap », « Markdown riche » ; §3.6 ; §7 (« Mode Vim et Markdown
riche : modes annoncés ») ; §11.2 (J9 §8 l. 506, 508 ; décision 26). Plans relus : `2026-12-24-j9b-editeur.md` (tampon,
contexte de touches `Editor`, formes `ctrl-` hors macOS, règles AZERTY), `2026-12-24-j9d-markdown-csv-plugins.md` (modes
Aperçu, Source, Côte à côte ; encadrés ; notes de revue sur l'aperçu ; ⌘D, ⌃G, expressions régulières).

**Sources :** **aucune** — le comportement de Vim vient de Vim lui-même (documentation `:help` publique) ; ni le code de
`monaco-vim` d'Orca, ni aucun mode Vim d'un autre éditeur (le mode Vim de Zed est GPL : jamais lu). Minimap : forme
d'Orca (inactive par défaut, `editor.minimap.enabled`) sans code repris.

**Écarts du plan avec la spec (faits du code) :**
1. Le « menu `/` » du Markdown riche n'est actif **qu'en mode Riche** ; en Source, `/` reste un caractère.
2. Les liens `[[` résolvent vers un fichier de l'espace par `FileSearch` (J9a) et s'écrivent `[[chemin/relatif.md]]`
   tels quels dans la source (aucune conversion en lien Markdown).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → (6 ∥ 7) → 8 → 9 → 10**. 1–5 (Vim) et 7–9 (Markdown) sont disjoints ; la minimap (6) ne
touche que `minimap.rs` et une ligne de `editor/mod.rs`.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | Vim | 1, 2, 3, 4, 5 | `nyris-app/src/editor/vim/*`, `editor/mod.rs` (une ligne), `keymap/defaults.rs` |
| 2 | éditeur | 6 | `editor/minimap.rs` |
| 2 | Markdown | 7, 8, 9 | `nyris-app/src/markdown/rich/*`, vue de J9d |
| 3 | seule | 10 | réglages, accessibilité, `features.md` |

## Global Constraints

- Vim : « modal (normal, insertion, visuel caractère et ligne ; mouvements ; opérateurs `d c y > <` ; objets de texte
  courants ; registres sans nom et `"+` ; `.` ; recherche `/ ? n N` ; `:w :q :s` limités) ; désactivé par défaut ; ⌘ garde
  les raccourcis de l'app ; hors macOS, `Ctrl-W/V/R/D/U/O` vont à Vim sauf une liste réservée de l'app ».
- Minimap : « désactivée par défaut (Orca) ; blocs de couleur des lignes (pas de texte), zone visible déplaçable ».
- Markdown riche : « mode « Riche » à côté d'Aperçu et Source …, le Markdown écrit reste celui de la source
  (aller-retour testé sur des goldens) ; notes de revue de J9 gardées ».
- Les modifications passent par le tampon unique de J9b (une entrée d'historique par commande Vim ; ⌘Z annule une
  commande `.` entière) ; enregistrement par le chemin de J9b (garde de conflit inchangée).
- Interface : curseur bloc du mode normal et sélection visuelle aux couleurs de sélection de J9b, **jamais ambre** (l'ambre
  reste au focus, au curseur et à la ligne courante de la marge, comme J9b) ; indicateur de mode « NORMAL », « INSERTION »,
  « VISUEL » dans la barre d'état ; tailles par `zoom::scaled` ; textes français.
- Portes de J14a (app seulement) ; tests sans tête ; aucune construction du démon requise hors portes.

## Review Focus

1. **La machine Vim est pure et suit Vim** : `dw`, `ciw`, `3j`, `.` après `ciw`, `"+yy`, `:s/a/b/g` donnent le texte et
   le curseur de Vim. → tâches 1–4 (`vim_golden_*`).
2. **⌘ n'est jamais pris par Vim**, et hors macOS la liste réservée de l'app passe avant Vim. → tâche 5
   (`cmd_shortcuts_reach_app`, `reserved_ctrl_reach_app`).
3. **Le mode Riche ne change jamais un octet du Markdown qu'il n'a pas édité.** → tâche 7
   (`rich_roundtrip_goldens_byte_identical`).
4. **Les notes de revue de J9 restent ancrées** après une édition en mode Riche. → tâche 9
   (`review_notes_survive_rich_edit`).

---

### Task 1 : machine Vim — états, mouvements, comptes

**Files :** Create `crates/nyris-app/src/editor/vim/{mod.rs,state.rs,motions.rs}` ; Test : `#[cfg(test)]` (goldens
texte + curseur, sans gpui).

**Interfaces :**
- Produces : `pub enum Mode { Normal, Insert, Visual, VisualLine, Replace }` ; `pub struct Vim { mode: Mode, pending:
  Pending, count: Option<u32>, last_change: Option<Change>, search: Option<Search> }` ; `pub trait TextLike { fn
  len_chars(&self) -> usize; fn line_of(&self, c: usize) -> usize; fn line_range(&self, l: usize) -> Range<usize>; fn
  char_at(&self, c: usize) -> Option<char>; }` (implémenté par le tampon de J9b et par une chaîne de test) ; `pub fn
  key(&mut self, k: VimKey, text: &impl TextLike, cursor: usize) -> Vec<VimEffect>` (`VimEffect::{Move(usize),
  Edit { range, text }, SetMode(Mode), Yank { register, text }, Paste { register }, Ex(String), Search(String),
  Unhandled}`) ; mouvements `h j k l w b e W B E 0 ^ $ gg G f F t T ; , % { }` avec comptes.
- [ ] **Step 1 : tests rouges** : `vim_golden_motions` (table : texte, curseur, touches → curseur attendu ; `w` sur
  ponctuation, `e` en fin de ligne, `3j` au bord, `%` sur crochets imbriqués, `f` répété par `;`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 vim_golden_motions` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « Vim : états et mouvements ».

### Task 2 : opérateurs, objets de texte, `.`

**Files :** Create `editor/vim/{operators.rs,objects.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :** opérateurs `d c y > < ~` combinés aux mouvements et aux objets `iw aw iW aW i" a" i' a' i( a( i[ a[
i{ a{ i< a< it at ip ap` ; formes doublées (`dd`, `cc`, `yy`, `>>`) ; `x X s S D C r J p P u ⌃r` (annulation par
l'historique du tampon) ; `.` rejoue la dernière modification avec son compte.
- [ ] **Step 1 : tests rouges** : `vim_golden_operators` (`dw`, `d2w`, `ciw`, `ci"` hors guillemets sur la ligne,
  `da(`, `yyP`, `>>`, `J`) ; `vim_dot_repeats_change_with_count` ; `vim_undo_one_entry_per_command`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Vim : opérateurs et objets ».

### Task 3 : visuel, registres, presse-papiers

**Files :** Create `editor/vim/registers.rs` ; Modify `operators.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** `v`, `V`, `o` ; opérateurs sur la sélection ; registre sans nom, `"0`, `"_` et `"+` (presse-papiers du
système par le presse-papiers de gpui ; `"*` = `"+` hors Linux, sélection primaire sous Linux) ; collage linéaire ou par
caractères selon la nature du registre.
- [ ] **Step 1 : tests rouges** : `vim_golden_visual`, `vim_plus_register_uses_clipboard` (faux presse-papiers),
  `vim_linewise_paste`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Vim : visuel et registres ».

### Task 4 : recherche et commandes `:`

**Files :** Create `editor/vim/ex.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** `/motif`, `?motif`, `n`, `N`, `*`, `#` (moteur d'expressions régulières de la recherche du fichier de
J9d, `regex` ; motif invalide → message dans la barre d'état) ; `:w` (enregistrer de J9b), `:q` (fermer l'onglet, mêmes
questions que J9b), `:wq`, `:x`, `:{n}` (aller à la ligne), `:s/a/b/[g]` et `:%s/a/b/[g]` (une entrée d'historique) ;
toute autre commande → « Commande non prise en charge : … ».
- [ ] **Step 1 : tests rouges** : `vim_search_wraps_and_n`, `vim_star_whole_word`, `vim_ex_substitute_range`,
  `vim_ex_unknown_reports`, `vim_ex_write_uses_editor_save`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Vim : recherche et commandes ».

### Task 5 : branchement dans l'éditeur, clavier, indicateur

**Files :** Create `editor/vim/keys.rs` ; Modify `crates/nyris-app/src/editor/mod.rs` (une ligne `vim::attach`),
`keymap/defaults.rs`, `status_bar.rs` ; Test : `#[cfg(test)]` (faux démon, `EditorView` sans tête).

**Interfaces :** réglage `editor.vim.enabled` (faux) ; `keys.rs` : traduction des frappes de gpui en `VimKey` (touches
mortes et AZERTY : règles de J8 décision 23, la touche produite compte, pas la position) ; ⌘ jamais pris ; hors macOS,
`RESERVED_CTRL: &[&str]` (raccourcis de l'app gardés : `ctrl-s`, `ctrl-p`, `ctrl-shift-p`, `ctrl-tab`, `ctrl-w` **gardé
par l'app seulement si `editor.vim.ctrl_w_closes`**, réglage faux par défaut) ; Échap toujours à Vim en mode non normal ;
curseur bloc en normal ; indicateur de mode dans la barre d'état ; en lecture seule, les commandes qui modifient sont
refusées avec le message de J9b.
- [ ] **Step 1 : tests rouges** : `cmd_shortcuts_reach_app` ; `reserved_ctrl_reach_app` (Linux simulé) ;
  `azerty_produced_key_counts` ; `mode_indicator_announced` ; `readonly_refuses_vim_edits` ; `vim_disabled_by_default`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Vim : branchement et clavier ».

### Task 6 : minimap

**Files :** Create `crates/nyris-app/src/editor/minimap.rs` ; Modify `editor/mod.rs` (une ligne) ; Test : `#[cfg(test)]`.

**Interfaces :** réglage `editor.minimap.enabled` (faux) ; colonne de `scaled(80.)` px à droite : une barre par ligne,
couleur = couleur dominante de la coloration de la ligne (captures de J9b), atténuée ; marques de lignes changées de
J9b et diagnostics de J14l1 (si présents) en repères ; zone visible déplaçable à la souris et au clavier (non focalisable
par défaut ; ignorée par le lecteur d'écran) ; au-delà de 20 000 lignes, échantillonnage d'une ligne sur N.
- [ ] **Step 1 : tests rouges** : `minimap_off_by_default`, `minimap_click_scrolls`, `minimap_samples_large_files`,
  `minimap_never_amber`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « éditeur : minimap ».

### Task 7 : Markdown riche — modèle et sérialisation sans perte

**Files :** Create `crates/nyris-app/src/markdown/rich/{mod.rs,model.rs,serialize.rs}`, fixtures
`crates/nyris-app/tests/fixtures/markdown_rich/*.md` (vingt documents : titres ATX et Setext, listes imbriquées et
numérotées, cases, citations, encadrés de J9d, code clos et indenté, tableaux alignés, front matter, HTML brut, liens de
référence, notes de bas de page) ; Test : `#[cfg(test)]`.

**Interfaces :** `pub struct RichDoc { blocks: Vec<Block> }` où chaque `Block` garde **la plage d'octets source** qu'il
couvre ; `pub fn parse(src: &str) -> RichDoc` ; `pub fn apply(doc: &RichDoc, src: &str, edit: RichEdit) -> (String,
Range<usize>)` : une édition ne réécrit que la plage du bloc touché, en reprenant ses marqueurs (`*` ou `-`, `1.` ou
`1)`, indentation) ; un bloc non pris en charge (HTML brut, référence) n'est **jamais** réécrit et s'affiche en source.
- [ ] **Step 1 : tests rouges** : `rich_roundtrip_goldens_byte_identical` (`parse` puis sérialisation sans édition = octets
  d'origine, les vingt fixtures) ; `edit_touches_only_its_block` ; `list_marker_style_kept` ; `raw_html_never_rewritten`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Markdown riche : modèle sans perte ».

### Task 8 : édition sur place, tableaux, menu `/`

**Files :** Create `markdown/rich/{blocks.rs,table.rs,slash.rs}` ; Modify la vue Markdown de J9d (mode « Riche » à côté
d'Aperçu, Source, Côte à côte) ; Test : `#[cfg(test)]`.

**Interfaces :** titres, paragraphes, listes, cases, citations et encadrés éditables sur place (un `EditorState` léger par
bloc actif, les autres rendus comme l'Aperçu) ; Entrée dans une liste crée l'élément suivant ; Tab et ⇧Tab
indentent ; tableaux : cellule éditable, « Ajouter une ligne », « Ajouter une colonne », « Supprimer », alignement
gardé, colonnes ré-alignées dans la source **seulement** pour le tableau touché ; menu `/` en début de ligne vide :
Titre 1–3, Liste, Liste numérotée, Case, Citation, Encadré (note, astuce, important, avertissement, attention), Code,
Tableau, Séparateur.
- [ ] **Step 1 : tests rouges** : `enter_in_list_continues`, `tab_indents_list_item`, `table_add_row_keeps_alignment`,
  `slash_menu_inserts_callout`, `slash_only_at_empty_line`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Markdown riche : édition, tableaux,
  menu / ».

### Task 9 : liens `[[`, front matter, notes de revue

**Files :** Create `markdown/rich/{wikilink.rs,front_matter.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :** `[[` ouvre une liste des fichiers de l'espace (`FileSearch` de J9a, 20 résultats) ; choix → `[[chemin
relatif]]` ; ⌘-clic sur un `[[…]]` ouvre le fichier (absent : « Fichier introuvable ») ; front matter YAML en panneau
repliable (clé, valeur ; texte brut si le YAML ne se lit pas) ; notes de revue de J9d ré-ancrées après édition par
`(bloc, décalage)` puis recherche du texte cité.
- [ ] **Step 1 : tests rouges** : `wikilink_picker_uses_file_search`, `wikilink_cmd_click_opens`,
  `front_matter_unreadable_shown_raw`, `review_notes_survive_rich_edit`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Markdown riche : liens, front matter,
  notes ».

### Task 10 : réglages, accessibilité, `features.md` (seule)

- [ ] **Step 1 :** registre (J14a) : `editor.vim.enabled`, `editor.vim.ctrl_w_closes`, `editor.minimap.enabled`,
  `markdown.default_mode` (ajoute `riche` aux valeurs de J9d) ; lignes générées dans la page Éditeur (J14e).
- [ ] **Step 2 :** accessibilité : changement de mode Vim annoncé (« mode insertion ») ; mode Riche : chaque bloc avec son
  rôle (titre de niveau n, liste, tableau avec ligne et colonne annoncées) ; minimap ignorée.
- [ ] **Step 3 :** `docs/features.md` : l. 506 (Vim, minimap) et l. 508 (WYSIWYG, menu `/`, tableaux, `[[`) passent de
  « → J14 » à « fait (J14l2) » ; `[x]` si plus rien n'y reste.
- [ ] **Step 4 :** portes complètes. **Step 5 :** commit « J14l2 : réglages, accessibilité, features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Correcteur dans l'éditeur Markdown riche | J14i (moteur), branché sur les blocs de la tâche 8 |
| Registres nommés `"a`–`"z`, macros `q`, marques `m` | hors ligne de `features.md` ; non faits, écrits ici comme limite du mode Vim de la v1 |

## Self-review

- **Couverture** : §5.18 Vim → 1–5 ; minimap → 6 ; Markdown riche → 7–9 ; §7 → 10 ; reports J9 l. 506, 508 → 10.
- **Types** : `TextLike` (T1) implémenté par le tampon de J9b ; `VimEffect` seul chemin vers le tampon ; `RichDoc` (T7)
  garde les plages source, base de T8 et T9.
- **Limite tranchée** : macros et registres nommés ne sont pas dans la liste de la spec (« registres sans nom et `"+` ») ;
  ils restent hors v1 sans être une fonction retirée (aucune ligne ne les demande).
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
