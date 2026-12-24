# J9c — Explorateur, Quick Open, recherche, chemins, groupes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième des quatre plans de J9 (**J9a → (J9b ∥ J9c) → J9d**). J9c (13 tâches) part de J9a fusionné
et tourne en parallèle de J9b, chacun avec un seul agent lourd. Numéros et règles de fusion : tables de
`2026-12-24-j9a-socle-fichiers.md`. J9c ne prend **aucun numéro** de protocole ni de migration ; sa seule capacité est
`layout.groups.v1` (niveau de disposition 3).

**Goal :** « on trouve, range et ouvre ses fichiers au clavier ou à la souris, et on travaille dans deux groupes
d'onglets côte à côte » (spec §7, Livré) : panneau « Fichiers », Quick Open ⌘P, « Fichiers » dans ⌘J, vue
« Rechercher » ⌘⇧F, chemins cliquables du terminal, corbeille de Nyris, groupes d'onglets.

**Architecture :**
- **App** : module neuf `crates/nyris-app/src/files_panel/` (`mod.rs` panneau et arbre, `model.rs` modèle pur des
  dossiers chargés, `git_marks.rs`, `actions.rs`, `filter.rs`, `drag.rs`, `icons.rs`) ; `quick_open.rs` ;
  `search_view.rs` ; `terminal/paths.rs` ; `trash_ui.rs` ; `groups.rs`. `right_bar.rs` (J5a) gagne les panneaux
  `Files` et `Search` ; `jump/model.rs` (J4d) la section `Files`.
- **Runtime** : `crates/nyris-runtime/src/term_paths.rs` (détection pure des chemins), `tabs.rs` et `layout.rs` (J4a)
  gagnent les groupes.
- **Démon** : `server.rs` (capacité `layout.groups.v1`, niveau 3) — une seule tâche (12).
- **CLI** : annonce `layout.groups.v1` ; `term new` et `add_tab` écrivent dans le groupe qui a le focus (par
  `nyris-runtime`).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`TreeState`, `TreeItem`, `Tree` de gpui-base ;
`IconName`, jeu Lucide de gpui-component), prost, tokio 1.54. Aucune dépendance neuve.

**Spec :** `docs/superpowers/specs/2026-12-24-j9-editeur-fichiers-design.md`. Sections utilisées : §2 objectifs 5,
7 ; §5.7 en entier ; §5.9 en entier ; §5.10 ; §5.16 (panneaux) ; §5.19 (Quick Open, recherche, explorateur, groupes,
chemin relatif) ; §5.20 (explorateur) ; §5.21 (dossier de 5 000 entrées, recherche) ; §5.22 (explorateur, recherche) ;
§6 lignes J9c ; §7 « J9c » ; §8 l. 501, 510, 511, 513, 522 et J4 §8. Contrôle du constructeur :
`.superpowers/sdd/j9-spec-builder-check.md`. Plan modèle : `2026-12-24-j8a-socle-cli.md`.

**Sources (MIT) :** Orca, commit `aa011193` : explorateur (`src/renderer/src/components/file-explorer/` : ignorés
atténués, ⌘⌥⇧C, glisser depuis le Finder), Quick Open (`quick-open`), recherche (`search` : 200 ms de calme). Valeurs
créditées en tâche 13.

**Écarts du plan avec la spec (faits du code) :**
1. **L'arbre est `TreeState` de gpui-base** (réexporté par gpui-kit) ; il a `set_items`, `selected_item`,
   `set_selected_item`, `index_of`, `reveal_item`, `scroll_to_item`. `set_items` remet la sélection à zéro : elle est
   reprise par `index_of(id)` après chaque rafraîchissement (spec §5.9, confirmé dans `tree.rs`).
2. **Quick Open ne montre que des fichiers** : `FileSearch` de J9a passe `files_only = true` ; les dossiers déduits de
   J7d restent pour `ChatMentionSearch`.
3. **Les actions `QuickOpen`, `SearchInWorkspace`, `ToggleFilesPanel` sont déclarées par J9a** (tâche 1) ; J9c les sert
   et pose leurs raccourcis globaux ; J9b lie `SearchInWorkspace` dans `Editor > Input`.
4. **Ctrl+Shift+E sous GNOME** (« à vérifier au plan ») : l'agent ne peut pas le vérifier sur la machine du
   propriétaire (macOS) ; la liaison est posée et la palette l'offre toujours ; le propriétaire le vérifie à la main
   (ligne de la vérification manuelle).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12 → 13**, en série (un seul agent lourd ; J9b à côté).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | app | 1–6 | `nyris-app/src/{files_panel/*,right_bar.rs,keymap/defaults.rs,commands.rs,terminal/view.rs,chat/composer/attach.rs}` |
| 2 | app | 7–9, 11 | `nyris-app/src/{quick_open.rs,search_view.rs,trash_ui.rs,jump/{model.rs,mod.rs}}` |
| 3 | runtime puis app | 10 | `nyris-runtime/src/term_paths.rs`, `nyris-app/src/terminal/{paths.rs,hyperlink.rs,view.rs}` |
| 4 | runtime, démon, CLI, app | 12 | `nyris-runtime/src/{tabs.rs,layout.rs}`, `nyris-daemon/src/server.rs`, `nyris-runtime/src/client.rs`, `nyris-app/src/{groups.rs,tab_area.rs,tab_bar.rs,tab_drag.rs,space_doc.rs}` |
| 5 | seule | 13 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Fichiers partagés avec J9b** : table « Fusion de J9b et J9c » de J9a. J9c écrit ses liaisons dans un bloc
  `// J9c` de `defaults.rs` et ses commandes dans un bloc `// J9c` de `commands.rs`. Le second fusionné rend l'onglet
  d'aperçu et ⌘⇧T « par groupe » (`tab_bar::preview_title` et `reopen_closed` de J9b, appelés par groupe). Table complétée par le pré-vol
  (Amendement (pré-vol J9/J10, C10) : `nyris-protocol/src/lib.rs`, `client.rs`, CLI et app `main.rs`).
- **Décomptes** (Amendement (pré-vol J9/J10, C12)) : Chaque tâche qui ajoute une commande de palette met à jour, dans la même tâche, le décompte de sa catégorie dans
  les tests de `commands.rs` (convention de J3b à J5e ; `every_command_is_wired` de `shell.rs` reste vert) ; à la fusion avec J9b, le
  second fusionné additionne les deux plans.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J9c.

**Explorateur**
- « panneau « Fichiers » de la barre de droite de J5 (⌘⇧E), arbre `Tree` […], chargé par dossier (`DirList`) et tenu à
  jour par `FileWatch` des dossiers dépliés » ; « **sélection simple en J9 (celle de `TreeState`), reprise par l'id de
  l'élément après chaque `set_items` ; sélection multiple → J14** ».
- « Couleurs git de J5 (`GitStatusGet`) : non suivi, modifié, indexé, ignoré, en conflit, toujours avec une lettre (U,
  M, A, !, C), jamais la couleur seule. »
- « **les ignorés sont montrés atténués par défaut, avec l'interrupteur « Masquer les ignorés » ; un gros dossier
  ignoré (`node_modules`, `target`) reste replié, donc non chargé** ».
- « Suivre le fichier de l'onglet actif (réglage `explorer.autoReveal`, actif). »
- Glisser-déposer : « depuis le Finder dans l'arbre → `copy_in` dans le dossier visé ; dans l'arbre → `move` ; un
  fichier glissé vers un terminal colle son chemin cité (règle de J2c1), vers un chat devient une mention (J7d), vers
  la barre d'onglets l'ouvre ».
- Icônes : « jeu par défaut tiré de Lucide (dossier, code, texte, image, données, configuration, verrou) ».
- Apparence : « Explorateur : lignes de 24 px, icônes Lucide 16 px, lettre de statut git à droite. »

**Quick Open, recherche**
- Quick Open : « palette de fichiers sur `FileSearch` […], récents de l'espace en tête, `:42` va à la ligne 42 ;
  Entrée ouvre en aperçu, ⌘Entrée dans un split à droite. La palette ⌘J gagne la catégorie « Fichiers » par le même
  fournisseur. »
- Recherche : « Texte ou expression régulière, casse, mot entier, motifs à inclure et à exclure, ignorés exclus par
  défaut » ; « annulée à chaque nouvelle frappe (200 ms de calme). Un résultat ouvre l'onglet d'aperçu à la ligne,
  occurrence surlignée » ; « « Remplacer dans tous les fichiers » pas en J9 ».

**Chemins du terminal**
- « `chemin`, `chemin:ligne`, `chemin:ligne:colonne`, `chemin(ligne,colonne)` (forme de `tsc`) ; chemins relatifs
  résolus contre le dossier courant du terminal […], puis contre la racine de l'espace » ; « **un chemin n'est souligné
  au survol que s'il existe (`FileStat`, résultat gardé 2 s)** » ; « ⌘/Ctrl-clic ouvre dans l'éditeur à la ligne ; clic
  simple ouvre le menu d'actions de J2c1 » ; « un dossier se révèle dans l'explorateur. Les liens `file:` de J2c1
  suivent la même règle. »

**Groupes**
- « un groupe est un nœud `{"tabs": […], "active": …, "mru": […]}` (la racine v2 sans `"v"`) placé dans un split ; la
  racine d'un document à plusieurs groupes est `{"v": 3, "tabs": [], "groups": <arbre de splits dont les feuilles sont
  des groupes>, "focused": <id de groupe>}` ; un document à un seul groupe reste écrit en v2 ».
- « capacité `layout.groups.v1`, niveau 3 ; le démon J9 apprend le niveau 3 (`server.rs` : `layout_level`,
  `ClientCaps::forwards`) et n'envoie un document v3 qu'à un client qui l'a déclarée ; la CLI (`term new`, `add_tab`)
  écrit dans le groupe qui a le focus ».
- « Fermer le dernier onglet d'un groupe ferme le groupe ; il reste toujours au moins un groupe. » « `reconcile` v3
  accorde tous les groupes à la fois ; un terminal vivant absent de tous les groupes va dans le groupe qui a le
  focus. » Bornes de J4 par groupe (200 onglets par document, 64 panneaux par onglet).

**Clavier** (§5.19) : ⌘P (Ctrl+P hors `Terminal`) ; ⌘⇧F (Ctrl+Shift+F hors `Terminal`) ; ⌘⇧E (Ctrl+Shift+E) ; ⌃⌘→,
⌃⌘↓ (Ctrl+K →, Ctrl+K ↓ hors `Terminal`) ; ⌘⌥⇧C (Ctrl+Alt+Shift+C sous Linux, aucun sous Windows) ; règles AZERTY de J8
(décision 23) et contrôle de conflits de J1 sur les trois OS.

**Interface** : textes en français ; Atelier, un seul accent ambre `#e0a458`, réservé au focus, au non-lu, au setup en
cours et à la ligne de dépôt. Dans J9c : focus de l'arbre et de la liste, **ligne de dépôt** du glisser. Les couleurs
git, la sélection hors focus, les occurrences de recherche ne sont jamais ambre.

**Budgets (§5.21)** : dossier de 5 000 entrées dans l'explorateur ≤ 100 ms ; recherche dans un worktree de 20 000
fichiers : premiers résultats ≤ 200 ms, fin ≤ 1 s.

**Machine et tests**
- Avant toute construction lourde : `uptime` ; charge au-dessus de `sysctl -n hw.ncpu` → attendre et prévenir.
- **Portes** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n
  10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace
  --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (tâche 12, seule à toucher le démon) : commande de J9a (faux compilateur C, `cargo clippy -j 3
  --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings`).
- Tests de l'app sans tête, faux démon ; aucun implémenteur ne lance `nyris-app` ; aucun processus laissé derrière soi ;
  échéances réelles, horloge suspendue pour les délais.
- Aucun code GPL lu ; gpui, gpui-kit (Apache-2.0) et Orca (MIT) seulement.

## Review Focus

1. **Rafraîchissement de l'arbre** (un agent crée dix fichiers pendant qu'on navigue au clavier) : la sélection reste
   sur le même élément, le défilement ne saute pas, aucun dossier replié n'est chargé. → tâche 1
   (`selection_kept_after_refresh`, `collapsed_dir_not_loaded`).
2. **Un client J4 à J8 face à un document v3** : lecture seule, aucun `LayoutChanged` poussé, écriture →
   `layout_too_new` ; retour à un groupe → v2 de nouveau écrivable par lui. → tâche 12 (`layout_v3_groups`).
3. **Détection des chemins du terminal** : une URL n'est jamais prise pour un chemin, un chemin inexistant n'est
   jamais souligné, `src/a b.rs:3` cité est trouvé, un mot `a/b` sans fichier reste du texte. → tâche 10
   (`term_paths_forms`, `missing_path_not_underlined`).
4. **Glisser** : un dossier sur lui-même ou un descendant → refusé ; un nom pris → « (2) » ; la ligne de dépôt est la
   seule chose ambre. → tâche 5 (`drag_into_descendant_refused`, `finder_drop_name_taken`, `drop_line_is_accent`).
5. **Recherche** : une nouvelle frappe annule la précédente ; un lot arrivé d'une recherche annulée n'est jamais
   affiché ; le nombre est annoncé une fois. → tâche 9 (`stale_hits_ignored`, `count_announced_once`).

---

### Task 1 : panneau « Fichiers » — arbre, chargement par dossier, surveillance, sélection reprise par id

**Files :** Create `crates/nyris-app/src/files_panel/{mod.rs,model.rs}` ; Modify `crates/nyris-app/src/{right_bar.rs,
keymap/defaults.rs,commands.rs,main.rs}` ; Test : `#[cfg(test)]` de `model.rs`, `mod.rs`.

**Interfaces :**
- Consumes : `RightBar`, `Panel` (J5a ; Revue J5d, Ports J5e), `TreeState::{set_items, index_of, set_selected_index,
  selected_item, scroll_to_item}`, `TreeItem::{new, children, expanded, folder}`, `client.{dir_list, file_watch,
  file_unwatch}`, `FilesChanged` (J9a), `ToggleFilesPanel` (J9a).
- Produces :
  - `right_bar::Panel` gagne `Files` (« Fichiers ») et `Search` (« Rechercher », tâche 9), après Modifications, Revue,
    Ports ; démon sans `files.v1` → ni l'un ni l'autre.
  - `model.rs` (pur) : `pub(crate) struct DirState { pub entries: Vec<v1::DirEntry>, pub next_offset: u32, pub truncated:
    bool, pub expanded: bool }` ; `pub(crate) struct FileTree { pub root: String /* workspace_id */, pub dirs:
    HashMap<String /* relatif, "" = racine */, DirState> }` ; `pub(crate) fn items(t: &FileTree, hide_ignored: bool) ->
    Vec<TreeItem>` (id d'élément = chemin relatif ; dossier non chargé → `folder(true)` sans enfants ; dossier tronqué
    → élément « Afficher plus (n) ») ; `pub(crate) fn apply_change(t: &mut FileTree, c: &v1::FileChange) -> Option<String
    /* dossier à relire */>`.
  - `mod.rs` : `pub(crate) struct FilesPanel { tree: Entity<TreeState>, model: FileTree, … }` ; déplier un dossier →
    `DirList` (page de 5 000), `FileWatch` du dossier ; replier → `FileUnwatch` ; `FilesChanged` → relecture du dossier
    touché, regroupée 100 ms ; après chaque `set_items`, sélection reprise par `index_of(id)` ; un dossier qui disparaît
    → sélection sur son parent. Lignes de 24 px.
  - Action `ToggleFilesPanel` (⌘⇧E / Ctrl+Shift+E, global) ; commande de palette « Explorateur ».
- [ ] **Step 1 : tests rouges** : `items_lazy_and_paged` (dossier non chargé sans enfants ; 5 001 entrées → « Afficher
  plus (1) ») ; `apply_change_targets_parent` ; au faux démon : `expand_loads_and_watches` ; `collapse_unwatches` ;
  `selection_kept_after_refresh` (sélection sur `src/b.rs`, `FilesChanged` qui ajoute `src/a.rs` → sélection toujours
  sur `src/b.rs`) ; `collapsed_dir_not_loaded` (`FilesChanged` à la racine → aucun `DirList` d'un dossier replié) ;
  `no_files_cap_no_panel`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 items_lazy apply_change_targets
  expand_loads collapse_unwatches selection_kept collapsed_dir no_files_cap_no_panel` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : panneau Fichiers, chargement par dossier ».

### Task 2 : couleurs et lettres git, ignorés atténués, « Masquer les ignorés », suivre l'onglet actif

**Files :** Create `crates/nyris-app/src/files_panel/git_marks.rs` ; Modify `crates/nyris-app/src/files_panel/{mod.rs,
model.rs}` ; Test : `#[cfg(test)]` de `git_marks.rs`, `mod.rs`.

**Interfaces :**
- Consumes : `GitStatusGet` et `GitChanged` (J5a), `DirEntry.ignored`, `TreeState::reveal_item`, onglet actif (J4a),
  `Settings`.
- Produces :
  - `pub(crate) enum Mark { Untracked, Modified, Staged, Ignored, Conflicted }` ; `pub(crate) fn letter(m: Mark) ->
    &'static str` (U, M, A, !, C) ; `pub(crate) fn word(m: Mark) -> &'static str` (« non suivi », « modifié », « indexé »,
    « ignoré », « en conflit ») ; `pub(crate) fn marks(status: &v1::GitStatus) -> HashMap<String, Mark>` (un dossier
    prend la marque la plus forte de ses descendants : conflit > modifié > indexé > non suivi) ; couleurs de statut de
    J5a (jamais ambre), lettre à droite.
  - Ignorés : `explorer.hideIgnored` (défaut faux) → `DirList { show_ignored: !hide }` ; ignorés atténués ; un dossier
    ignoré n'est jamais déplié par `autoReveal` sauf si le fichier actif est dedans ; interrupteur « Masquer les
    ignorés » dans l'en-tête du panneau.
  - Suivre : `explorer.autoReveal` (défaut vrai) → à chaque changement d'onglet éditeur, dossiers parents dépliés
    (chargés au besoin), élément sélectionné et montré (`reveal_item`).
- [ ] **Step 1 : tests rouges** : `letters_and_words` ; `dir_takes_strongest` ; au faux démon : `ignored_dimmed_by_default`
  ; `hide_ignored_toggle` ; `auto_reveal_follows_tab` ; `auto_reveal_off`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 letters_and dir_takes ignored_dimmed
  hide_ignored auto_reveal` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : statut git, ignorés, suivi de l'onglet actif ».

### Task 3 : actions de fichier

**Files :** Create `crates/nyris-app/src/files_panel/actions.rs` ; Modify `crates/nyris-app/src/{files_panel/mod.rs,
keymap/defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` de `actions.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `client.file_op` (J9a), `external_open::{open_in, open_with_system}` (J9a), `cx.reveal_path` (gpui),
  presse-papiers, `GitStage`/`GitDiscard` (J5a, avec leur confirmation), `SearchInWorkspace` (tâche 9), `open_file`.
- Produces :
  - menu contextuel et contexte de touches `FileTree` : « Nouveau fichier », « Nouveau dossier » (champ de nom en ligne,
    `create_file` / `create_dir`, `already_exists` → message sous le champ) ; « Renommer » (F2 ; Entrée sous macOS ;
    renommage de la seule casse permis) ; « Supprimer » (Suppr, ⌘⌫ → corbeille de Nyris, tâche 11) ; « Couper » (⌘X),
    « Copier » (⌘C), « Coller » (⌘V : coupé → `move_to`, copié → `copy_to`, nom pris → « (2) » par le démon),
    « Dupliquer » (`copy_to` du même dossier) ; « Montrer dans le Finder » (« dans l'Explorateur » sous Windows, « dans
    le gestionnaire de fichiers » sous Linux) ; « Copier le chemin », « Copier le chemin relatif » (⌘⌥⇧C ;
    Ctrl+Alt+Shift+C sous Linux ; aucun sous Windows) ; « Ouvrir dans <éditeur> » ; « Ouvrir avec le système »
    (confirmé si `launchable`) ; « Chercher dans le dossier » (dossier → vue Rechercher avec `folder`) ; « Indexer »,
    « Abandonner » (J5a).
  - `pub(crate) struct Clip { pub cut: bool, pub refs: Vec<v1::FileRef> }` (presse-papiers interne ; le texte des
    chemins va aussi au presse-papiers du système) ; `pub(crate) fn paste_op(clip: &Clip, target_dir: &v1::FileRef) ->
    Vec<v1::FileOp>` (pure).
  - Renommer ou déplacer un fichier ouvert → le tampon de J9b suit (`Buffers::rekey`, si J9b est fusionné ; sinon la
    feuille `editor` est mise à jour par son `file`).
- [ ] **Step 1 : tests rouges** : `paste_op_cut_and_copy` ; au faux démon : `new_file_inline_name` ; `rename_case_only` ;
  `delete_goes_to_trash` ; `copy_relative_path` ; `launchable_open_confirms` ; `search_in_folder_sets_folder` ;
  `defaults.rs` : `copy_relative_path_bindings` (Windows : aucun) et tests de J1 verts.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 paste_op new_file_inline
  rename_case_only delete_goes copy_relative launchable_open search_in_folder defaults_ no_default no_dead` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : actions de fichier ».

### Task 4 : filtre par nom au clavier

**Files :** Create `crates/nyris-app/src/files_panel/filter.rs` ; Modify `crates/nyris-app/src/files_panel/mod.rs` ;
Test : `#[cfg(test)]` de `filter.rs`, `mod.rs`.

**Interfaces :**
- Consumes : `FileTree` (tâche 1), `fuzzy::score` (J7d, `nyris-runtime`).
- Produces :
  - `pub(crate) fn filter_items(t: &FileTree, query: &str, hide_ignored: bool) -> Vec<TreeItem>` (pure) : éléments
    **chargés** dont le nom correspond (score de J7d), leurs dossiers parents gardés et dépliés ; requête vide → `items`.
  - Taper un caractère imprimable dans l'arbre (contexte `FileTree`) ouvre un champ « Filtrer » au-dessus de l'arbre ;
    Échap le vide et le ferme ; ↓ passe dans l'arbre ; la sélection reste reprise par id.
- [ ] **Step 1 : tests rouges** : `filter_keeps_ancestors` ; `filter_only_loaded` ; au faux démon : `typing_opens_filter`
  ; `escape_clears_filter`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 filter_ typing_opens escape_clears`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : filtre au clavier ».

### Task 5 : glisser-déposer

**Files :** Create `crates/nyris-app/src/files_panel/drag.rs` ; Modify `crates/nyris-app/src/{files_panel/mod.rs,
terminal/view.rs,chat/composer/attach.rs,tab_bar.rs}` ; Test : `#[cfg(test)]` de `drag.rs`, `terminal/view.rs`,
`attach.rs`, `tab_bar.rs`.

**Interfaces :**
- Consumes : `ExternalPaths` (gpui), `TerminalView::drop_paths` et `clipboard::quote_paths` (J2c1), `on_drop` du
  composeur (J7d, mention), barre d'onglets (J4b `tab_drag.rs`), `client.file_op`.
- Produces :
  - `pub(crate) struct DraggedFile { pub file: v1::FileRef, pub local_path: PathBuf, pub dir: bool }` (valeur de glisser
    de gpui) ;
  - `pub(crate) fn can_move(src: &str, src_dir: bool, target_dir: &str) -> bool` (pure : refus dans lui-même, un
    descendant, ou son propre dossier) ;
  - arbre : `on_drop::<ExternalPaths>` sur un dossier (ou la racine) → `FileOp { copy_in }` ; `on_drop::<DraggedFile>`
    → `FileOp { move_to }` si `can_move` ; ligne de dépôt **ambre** 2 px sur le dossier visé ;
  - terminal : `on_drop::<DraggedFile>` → même chemin que `drop_paths` (chemin cité selon J2c1) ;
  - composeur de chat : `on_drop::<DraggedFile>` → mention `@chemin` (règle de J7d pour un fichier de l'espace) ;
  - barre d'onglets : `on_drop::<DraggedFile>` (fichier) → `open_file` (épinglé, pas d'aperçu).
- [ ] **Step 1 : tests rouges** : `drag_into_descendant_refused` (`can_move("a", true, "a/b") == false`) ; au faux
  démon : `finder_drop_copies_in` ; `finder_drop_name_taken` (le démon rend « a (2).txt », l'arbre le montre) ;
  `tree_drop_moves` ; `drop_on_terminal_pastes_quoted_path` ; `drop_on_chat_inserts_mention` ;
  `drop_on_tab_bar_opens` ; `drop_line_is_accent` (couleur de la ligne de dépôt = jeton d'accent ; ligne git ≠ accent).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 drag_into finder_drop tree_drop
  drop_on_ drop_line` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : glisser-déposer ».

### Task 6 : icônes par défaut

**Files :** Create `crates/nyris-app/src/files_panel/icons.rs` ; Modify `crates/nyris-app/src/files_panel/mod.rs` ;
Test : `#[cfg(test)]` de `icons.rs`.

**Interfaces :**
- Consumes : `IconName` de gpui-component (jeu Lucide, déjà livré par J1).
- Produces :
  - `pub(crate) enum FileIcon { Folder, FolderOpen, Code, Text, Image, Data, Config, Lock, File }` ;
    `pub(crate) fn icon_for(name: &str, dir: bool, expanded: bool) -> FileIcon` (pure) : code (`rs`, `ts`, `tsx`, `js`,
    `py`, `go`, `c`, `cpp`, `java`, `kt`, `swift`, `rb`, `php`, `sh`, …) ; texte (`md`, `txt`, `rst`) ; image (les
    extensions de la visionneuse de J9b) ; données (`json`, `csv`, `tsv`, `sql`, `db`) ; configuration (`toml`, `yaml`,
    `yml`, `ini`, `.editorconfig`, `.gitignore`, `Dockerfile`) ; verrou (`*.lock`, `package-lock.json`,
    `pnpm-lock.yaml`, et les noms de fichiers de secrets de `nyris_runtime::secrets` si J9b est fusionné) ;
    `pub(crate) fn icon_name(i: FileIcon) -> IconName` ; 16 px. J9d T6 y branche les thèmes de plugin.
- [ ] **Step 1 : tests rouges** : `icon_table` (un cas par famille) ; `unknown_is_file`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 icon_table unknown_is_file` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « explorateur : icônes Lucide par défaut ».

### Task 7 : Quick Open ⌘P sur `FileSearch`, récents, `:ligne`

**Files :** Create `crates/nyris-app/src/quick_open.rs` ; Modify `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,
main.rs}` ; Test : `#[cfg(test)]` de `quick_open.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `client.file_search` (J9a), `QuickOpen` (J9a), `open_file` (J9a), split de J4b, `mru` de l'onglet et pile
  ⌘⇧T de J9b (si fusionné) pour les récents.
- Produces :
  - `pub(crate) fn parse_query(q: &str) -> (&str, Option<u32>, Option<u32>)` (pure : `a.rs:42` → `("a.rs", 42, None)` ;
    `a.rs:42:7` ; `:42` seul → requête vide, ligne 42 sur le fichier de l'onglet actif) ;
  - `pub(crate) fn recent_files(doc: &Doc) -> Vec<String>` (feuilles `editor` de l'espace par `mru`, les plus récentes
    d'abord, 20 au plus) ;
  - palette ⌘P (Ctrl+P hors `Terminal`) : chaque frappe envoie `FileSearch { query, limit: 50, recent }` (dernière
    réponse seulement) ; Entrée → `open_file` en aperçu à la ligne ; ⌘Entrée → dans un split à droite de l'onglet actif
    (J4b) ; `truncated` → « Liste partielle : 200 000 fichiers au plus ». Commande « Ouvrir un fichier… ».
- [ ] **Step 1 : tests rouges** : `parse_query_forms` ; `recent_files_order` ; au faux démon : `quick_open_recent_first`
  (requête vide → `recent` envoyé) ; `enter_opens_preview_at_line` ; `cmd_enter_splits_right` ; `stale_reply_ignored` ;
  `defaults.rs` : `quick_open_binding` (Linux : `ctrl-p` avec contexte `!Terminal`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 parse_query recent_files quick_open
  enter_opens cmd_enter stale_reply defaults_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « Quick Open sur l'inventaire du démon ».

### Task 8 : catégorie « Fichiers » de la palette ⌘J

**Files :** Modify `crates/nyris-app/src/jump/{model.rs,mod.rs}` ; Test : `#[cfg(test)]` de `jump/model.rs`,
`jump/mod.rs`.

**Interfaces :**
- Consumes : `jump::model::{Kind, Candidates, sections}` (J4d), `client.file_search`.
- Produces : `Kind::Files` (libellé « Fichiers », après `Tabs`, avant `Actions`) ; `Candidates.files: Vec<v1::Mention>`
  rempli par un `FileSearch { limit: 8 }` lancé 100 ms après la dernière frappe (requête d'un caractère au moins, espace
  affiché seulement) ; Entrée → `open_file` en aperçu ; démon sans `files.v1` → section absente.
- [ ] **Step 1 : tests rouges** : `files_section_after_tabs` ; `empty_query_no_files` ; au faux démon :
  `jump_files_open_preview`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 files_section empty_query_no_files
  jump_files` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « ⌘J : catégorie Fichiers ».

### Task 9 : vue « Rechercher » (⌘⇧F) sur `TextSearch`

**Files :** Create `crates/nyris-app/src/search_view.rs` ; Modify `crates/nyris-app/src/{right_bar.rs,keymap/
defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` de `search_view.rs`.

**Interfaces :**
- Consumes : `client.{text_search, text_search_cancel}`, `TextSearchHits` (J9a), `SearchInWorkspace` (J9a),
  `open_file`, `LiveRegion`.
- Produces :
  - panneau `Search` : champ (Texte), interrupteurs « .* », « Aa », « Mot entier », champs « Inclure » et « Exclure »
    (motifs séparés par des virgules), « Inclure les ignorés » (défaut faux), dossier visé effaçable ; 200 ms de calme
    → `TextSearch` (la précédente annulée) ; `search_invalid_regex` → message sous le champ ;
  - `pub(crate) struct Results { pub search_id: String, pub files: Vec<v1::TextSearchFile>, pub total: u32, pub done:
    bool, pub truncated: bool }` ; `pub(crate) fn absorb(r: &mut Results, hits: v1::TextSearchHits) -> bool` (pure :
    `search_id` différent → ignoré, faux) ;
  - liste groupée par fichier (repliable), aperçu avec l'occurrence surlignée (couleur de recherche, jamais ambre) ;
    Entrée ou clic → `open_file` en aperçu à la ligne, occurrence sélectionnée ; `truncated` → « 2 000 résultats au
    plus : affinez la recherche » ; fin → région vivante « 37 résultats dans 5 fichiers », une fois.
  - ⌘⇧F (Ctrl+Shift+F hors `Terminal`) global ; sur un dossier de l'explorateur, avec `folder`.
- [ ] **Step 1 : tests rouges** : `absorb_groups_by_file` ; `stale_hits_ignored` ; au faux démon (horloge suspendue) :
  `debounce_200ms_cancels_previous` (trois frappes en 150 ms → une seule `TextSearch` après 200 ms ; une frappe de
  plus → `TextSearchCancel` puis une nouvelle) ; `invalid_regex_message` ; `result_opens_preview_at_line` ;
  `count_announced_once`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 absorb_ stale_hits debounce_200
  invalid_regex_message result_opens count_announced` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « recherche dans l'espace ».

### Task 10 : chemins cliquables du terminal

**Files :** Create `crates/nyris-runtime/src/term_paths.rs`, `crates/nyris-app/src/terminal/paths.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/terminal/{hyperlink.rs,view.rs,context_menu.rs}` ; Test :
`#[cfg(test)]` de `term_paths.rs`, `paths.rs`, `hyperlink.rs`.

**Interfaces :**
- Consumes : `hyperlink::{link_at, find_urls, LinkMenu, open}` (J2c1), `TerminalInfo.cwd` (dossier courant, J2 et J6),
  `client.file_stat` (J9a), `open_file`, `external_open::open_in`, `FilesPanel` (révéler).
- Produces :
  - `term_paths.rs` (pur) : `pub struct PathHit { pub range: Range<usize>, pub path: String, pub line: Option<u32>, pub
    column: Option<u32> }` ; `pub fn find_paths(line: &str, urls: &[Range<usize>]) -> Vec<PathHit>` : formes `chemin`,
    `chemin:l`, `chemin:l:c`, `chemin(l,c)` ; un chemin contient un `/` ou une extension connue (`nom.ext`) ; chemins
    cités (`'…'`, `"…"`) avec espaces ; plages d'URL exclues ; ponctuation finale (`.`, `,`, `)` non appariée, `:`)
    retirée.
  - `paths.rs` (app) : `pub(crate) struct StatCache` (résultat de `FileStat` gardé 2 s, par chemin résolu) ;
    résolution : absolu tel quel (dans un espace → `WORKSPACE`, sinon `ABSOLUTE`) ; relatif contre le dossier courant du
    terminal, puis contre la racine de l'espace ; souligné au survol **seulement si `FileStat` dit qu'il existe** ;
    ⌘-clic (Ctrl-clic) → `open_file` à la ligne (dossier → révélé dans l'explorateur) ; clic simple → `LinkMenu` avec
    « Ouvrir dans l'éditeur », « Ouvrir dans <éditeur> », « Montrer dans le Finder », « Copier le chemin ».
  - `hyperlink.rs` : un lien `file:` (OSC 8 ou détecté) suit la même règle (au lieu de révéler seulement).
- [ ] **Step 1 : tests rouges** : `term_paths_forms` (`src/main.rs:42:7`, `src/a.ts(3,5)`, `./b.rs`, `"src/a b.rs":3`,
  `https://x.dev/a.rs` non pris, `a/b` pris comme candidat, `fin.` sans point final) ; au faux démon :
  `missing_path_not_underlined` (`FileStat` → `file_not_found` → aucun soulignement ; second survol dans les 2 s → aucune
  requête de plus) ; `relative_uses_terminal_cwd` ; `cmd_click_opens_line` ; `click_opens_menu` ; `file_link_opens_editor`
  ; `dir_reveals_in_explorer`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 term_paths
  missing_path relative_uses cmd_click click_opens file_link_opens dir_reveals` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de `hyperlink.rs` (J2c1) restent verts ; portes.
- [ ] **Step 5 :** commit « terminal : chemins cliquables ».

### Task 11 : corbeille de Nyris — toast « Annuler », liste et restauration

**Files :** Create `crates/nyris-app/src/trash_ui.rs` ; Modify `crates/nyris-app/src/{files_panel/actions.rs,
commands.rs}` ; Test : `#[cfg(test)]` de `trash_ui.rs`.

**Interfaces :**
- Consumes : `client.{file_op, file_trash_list, file_trash_restore}` (J9a), `menus::show_toast`, palette.
- Produces : « Supprimer » → `FileOp { trash }` puis toast « <nom> mis à la corbeille de Nyris » avec « Annuler »
  (`FileTrashRestore` de l'id rendu) ; commande « Corbeille de Nyris… » : liste (nom d'origine, espace, date relative),
  « Restaurer » par entrée ; restauré sous un autre nom → toast « Restauré sous <nom (2)> » ; `trash_failed` → toast
  avec le message ; « Les éléments de plus de 7 jours sont effacés » en pied de liste.
- [ ] **Step 1 : tests rouges** (faux démon) : `delete_toast_undo_restores` ; `trash_list_restore` ;
  `restored_under_new_name_toast`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 delete_toast trash_list restored_under`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « corbeille de Nyris : annuler, restaurer ».

### Task 12 : groupes d'onglets côte à côte (runtime, démon, CLI, app)

**Files :** Create `crates/nyris-app/src/groups.rs` ; Modify `crates/nyris-runtime/src/{tabs.rs,layout.rs,client.rs}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/main.rs` (Hello),
`crates/nyris-app/src/{tab_area.rs,tab_bar.rs,tab_drag.rs,space_doc.rs,keymap/defaults.rs,commands.rs}` ; Test :
`#[cfg(test)]` de `tabs.rs`, `layout.rs`, `server.rs`, `groups.rs`, `tab_drag.rs`, `crates/nyris-daemon/tests/layout.rs`,
`crates/nyris-cli/tests/e2e.rs`.

**Interfaces :**
- Consumes : `Doc`, `Tab`, `parse_doc`, `to_json_doc`, `reconcile_doc`, `add_tab`, `insert_tab`, `MAX_TABS`, `MAX_PANES`
  (J4a), `layout::doc_version`, `ClientCaps.layout_tabs`, `layout_level()`, `layout_too_new` (J4a), `DraggedTab`,
  `drop_zone`, `Side` (J4b), `FocusNextPane`/`FocusPrevPane` (J2).
- Produces :
  - `nyris-protocol` : `pub const CAP_LAYOUT_GROUPS: &str = "layout.groups.v1";`.
  - `tabs.rs` : `pub enum GroupNode { Group { id: String, doc: Doc }, Split { axis: Axis, children: Vec<GroupNode>,
    sizes: Vec<f32> } }` ; `pub struct Groups { pub root: GroupNode, pub focused: String, pub extra: Map<String, Value>
    }` ; `parse_doc` rend `Parsed::Groups(Groups)` pour `{"v":3,"tabs":[],"groups":…,"focused":…}` ; `to_json_groups(&Groups)
    -> String` : **un seul groupe → v2** (le document du groupe), plusieurs → v3 avec `tabs: []` à la racine ;
    `split_group(&mut Groups, group_id, axis, tab_id) -> Result<String /* nouveau groupe */, TooMany>` (l'onglet passe
    dans le nouveau groupe) ; `move_tab(&mut Groups, tab_id, to_group, index)` ; `close_tab` : dernier onglet d'un groupe
    → groupe fermé, jamais le dernier ; `focused_doc_mut(&mut Groups) -> &mut Doc` ; `add_tab` et `insert_tab` sur un
    document v3 écrivent dans le groupe `focused` ; bornes : 200 onglets au total, 64 panneaux par onglet ;
    `reconcile_groups(Groups, terminals)` : tous les groupes à la fois, terminal vivant absent de tous → groupe `focused`.
    Le test de J4a `newer_and_nested_are_too_new` est réécrit : `"v":3` avec `groups` → lu ; `"v":4` → `TooNew(4)` ;
    onglet dont l'arbre contient `{"tabs":[…]}` → `TooNew(3)` (inchangé).
  - `layout.rs` : `doc_version` inchangé (v3 a `tabs` à la racine, donc `v` est lu).
  - `server.rs` : `CAPABILITIES` gagne `CAP_LAYOUT_GROUPS` ; `ClientCaps.layout_groups` ; `layout_level()` → 3 si
    `layout_groups`, 2 si `layout_tabs`, sinon 1 ; `forwards` : `LayoutChanged` d'un document de version 3 seulement aux
    clients de niveau 3 ; `LayoutGet` rend toujours le document ; écriture d'un client de niveau < `doc_version(stocké)`
    → `layout_too_new` (règle de J4a, rien de neuf).
  - `client.rs` : `Desktop` **et** `Cli` annoncent `layout.groups.v1`.
  - `groups.rs` (app) : rendu de l'arbre des groupes (splits redimensionnables de J4b, une barre d'onglets par groupe) ;
    focus de groupe (clic, ⌘⌥↑/↓ qui passent d'un groupe au suivant après le dernier panneau) ; actions
    `SplitGroupRight` (⌃⌘→ ; Ctrl+K → hors `Terminal`), `SplitGroupDown` (⌃⌘↓ ; Ctrl+K ↓ hors `Terminal`),
    `MoveTabToNextGroup`, `MoveTabToPrevGroup` (palette) ; menu de l'onglet « Scinder dans un nouveau groupe ».
  - `tab_drag.rs` (J4b) : `DraggedTab` lâché sur la barre d'un autre groupe → `move_tab` ; sur le bord d'un groupe (zones
    de J4b) → `split_group`.
- [ ] **Step 1 : tests rouges** :
  - `tabs.rs` : `groups_roundtrip_v3_has_tabs_root` ; `single_group_writes_v2` ; `close_last_tab_closes_group_not_last`
    ; `add_tab_goes_to_focused_group` ; `reconcile_groups_adopts_into_focused` ; `bounds_across_groups` ;
    `newer_and_nested_are_too_new` (réécrit).
  - `server.rs` : `level_3_needs_cap`.
  - `tests/layout.rs` (démon réel) : `layout_v3_groups` (document v2 relu ; deux groupes écrits en v3 par un client de
    niveau 3 ; un client de niveau 2 : `LayoutGet` rend la v3, aucun `LayoutChanged` poussé, écriture →
    `layout_too_new` ; retour à un groupe → v2, le client de niveau 2 écrit de nouveau).
  - `crates/nyris-cli/tests/e2e.rs` : `term_new_into_focused_group`.
  - `groups.rs`, `tab_drag.rs` (faux démon) : `split_then_drag_between_groups` ; `close_last_tab_of_group` ;
    `focus_next_pane_crosses_groups` ; `defaults.rs` : `group_bindings` (Linux : accords `ctrl-k right` avec
    `!Terminal`) et tests de J1 verts.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli -p nyris-app -- --test-threads=3 groups_
  single_group close_last add_tab_goes reconcile_groups bounds_across newer_and_nested level_3 layout_v3
  term_new_into split_then focus_next_pane_crosses group_bindings` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J4a et J4b verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « groupes d'onglets côte à côte (disposition v3) ».

### Task 13 : accessibilité, bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-app/tests/files_ui_e2e.rs` ; Modify `crates/nyris-app/src/{files_panel/mod.rs,
search_view.rs}` (accessibilité), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/files_ui_e2e.rs`, suite
complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - accessibilité : arbre au clavier (flèches, Entrée, F2, Suppr), statut git lu en mots (« modifié »), nombre de
    résultats de recherche annoncé une fois la recherche finie ;
  - `j9c_files_end_to_end` (démon réel, app sans tête, dépôt de test) : ⌘⇧E, déplier `src`, renommer un fichier,
    le supprimer puis « Annuler » ; ⌘P `main:3` → onglet en aperçu ligne 3 ; ⌘⇧F d'un mot → résultats, un clic ouvre
    la ligne ; un `src/a.rs:2` dans la sortie d'un terminal → ⌘-clic ouvre la ligne 2 ; scinder en deux groupes, glisser
    un onglet de l'un à l'autre.
- [ ] **Step 1 : tests rouges** : `a11y_tree_keyboard` ; `a11y_git_words` ; `j9c_files_end_to_end`.
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  -p nyris-app -- --test-threads=3 a11y_ j9c_files` → FAIL, puis implémenter → PASS.
- [ ] **Step 3 : mesure** (§5.21, une fois, `--release`, test `#[ignore]` `explorer_budget`) : dossier de 5 000 entrées
  (`DirList` → `set_items` → premier rendu) ; résultat dans le rapport ; un dépassement est signalé, aucun code changé ici.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md` : section Orca (ignorés atténués, ⌘⌥⇧C, 200 ms de calme de la recherche).
  `docs/features.md` : l. 501 `[x]` ; l. 510 `[x]` (« sélection multiple → J14 ») ; l. 511 `[x]` ; l. 513 `[~]`
  (« vue Rechercher ; routage WSL → J11 ; remplacer dans tous les fichiers → J14 ») ; l. 522 `[~]` (« copie entre hôtes →
  J11 »).
- [ ] **Step 5 :** suite complète une fois : build, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  --workspace -- --test-threads=3`, clippy, fmt, porte Windows → verts.
- [ ] **Step 6 :** commit « J9c : accessibilité, bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire) :** ⌘P dans un gros dépôt ; ⌘⇧F d'un mot ; glisser un fichier du Finder,
supprimer puis restaurer ; `cargo build` dans un terminal puis clic sur `src/main.rs:42:7` ; Ctrl+Shift+E sous GNOME
(IBus) ; VoiceOver sur l'explorateur.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Aperçu et ⌘⇧T « par groupe » | le second fusionné de J9b et J9c |
| Thèmes d'icônes de plugin (`icon_for` remplacé par le thème actif) | J9d T6 |
| Sélection multiple dans l'explorateur ; remplacer dans tous les fichiers | J14 |
| Routage WSL de la recherche ; copie de chemin entre hôtes | J11 |

## Self-review

- **Couverture de la spec** : §5.9 explorateur → 1 à 6 ; Quick Open → 7 ; ⌘J → 8 ; recherche → 9 ; §5.10 → 10 ; §5.2
  corbeille côté app → 11 ; §5.7 → 12 ; §5.19 (⌘P, ⌘⇧F, ⌘⇧E, ⌃⌘→/↓, ⌘⌥⇧C) → 1, 3, 7, 9, 12 ; §5.20 explorateur → 1,
  2, 6 ; §5.22 → 9, 13 ; §6 (`layout_v3_groups`, détection des chemins, sélection gardée, filtre, glisser vers un
  terminal, Quick Open, chemin cliqué, groupes) → 1 à 13. Hors J9c et nommés : J9b (éditeur), J9d.
- **Types** : `FileTree` (T1) repris en T2 à T5 ; `DraggedFile` (T5) par le terminal, le chat et la barre d'onglets ;
  `PathHit` (T10) ; `Groups`, `GroupNode` (T12) dans le runtime, le démon (par `doc_version`) et l'app.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs, assertions ; aucun corps de fonction.
