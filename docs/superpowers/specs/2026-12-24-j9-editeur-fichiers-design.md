# J9 — Éditeur et fichiers : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§1 non-objectif « un éditeur de code
complet type VS Code : l'éditeur sert à lire, relire et retoucher (J9), pas à remplacer un IDE » ; §4 démon
propriétaire de l'état, app client mince ; §6 trames de 16 Mio). Specs voisines, pour leurs reports vers J9 :
- `2026-12-18-j2-terminal-design.md` §8 : chemins de fichiers cliquables ; onglets Markdown du terminal flottant ;
- `2026-12-24-j4-onglets-splits-fenetres-design.md` §4, §5.2, §8 : sorte d'onglet éditeur, groupes d'onglets côte à
  côte, rouvrir un onglet fermé (⌘⇧T), Quick Open ⌘P, fichiers dans la palette ⌘J, explorateur dans la barre de
  droite, git blame dans la barre d'état ;
- `2026-12-24-j5-git-design.md` §2, §5.7, §5.13, §8 : blame, explorateur, détection fine et choix d'encodage,
  « Fichier UTF-16 : affichage du texte en J9 », autres langues de coloration, tampon non enregistré comme bloquant du
  nettoyage, ouverture dans l'éditeur interne (Alt-Entrée de Modifications) ;
- `2026-12-24-j7-chat-design.md` §5 (composer) : inventaire de fichiers de `ChatMentionSearch` (J7d), réutilisé ;
- `2026-12-24-j8-skills-mcp-cli-design.md` §2, §5.5, §5.12, §8 : `nyris file open`, `open-changed --mode
  edit|both`, contributions de plugin `iconThemes`, `syntaxes`, `customEditors`, `newFiles`.

Plans lus : `2026-12-24-j5b-diff-revue.md` (vue `diff` de gpui-component, `GitBlobGet`, `DiffPatch.encoding`,
table windows-1252, features tree-sitter de la tâche 6, `view_slot.rs` en fabrique par sorte). Les plans J8 ne sont
pas écrits : **les numéros de J9 suivent ceux de J8 (J8e)** et sont arrêtés par J9a à son contrat ; cette spec ne
donne que des noms.

Code lu :
- Nyris, branche `j3-projets` : `Cargo.toml` et `Cargo.lock` du workspace, `crates/nyris-app/Cargo.toml`,
  `crates/nyris-app/src/keymap/defaults.rs` (contextes `Terminal`, `pick()` qui traduit `cmd-X` en `ctrl-shift-X`).
- gpui-kit 1.0.0 (Apache-2.0, `~/.cargo/registry`) :
  - `gpui-base` `src/input/` : `README.md`, `mod.rs` (réexportations), `editor/` (`Editor`, `EditorState`,
    `display_map` avec repli et retour à la ligne, `search.rs`, `diagnostics.rs`, `decorations.rs`,
    `indent_guides.rs`, `lsp/`), `base/state.rs` (API publique), `base/spelling.rs` (trait `SpellChecker`, aucune
    implémentation fournie), `base/long_lines.rs` ;
  - `gpui-base` `src/text/` (`TextView` Markdown GFM par le crate `markdown`, `SourceHit` : position dans la source) ;
  - `gpui-component` : `Cargo.toml` (features `tree-sitter`, 35 grammaires, méta-feature `tree-sitter-languages`,
    `syntect`), `src/highlighter/{mod,registry,syntect_backend}.rs` (tree-sitter l'emporte sur syntect ;
    `LanguageRegistry::register`, `register_parser_factory`), `src/text/mod.rs`, `src/tree.rs`, `src/table/`.
- gpui 0.3.0 : `Cargo.toml` (formats d'`image`), `src/platform.rs` (`ImageFormat` : png, jpeg, webp, gif, svg, bmp,
  tiff, ico, pnm ; `reveal_path`, `open_with_system`, `prompt_for_paths`, `prompt_for_new_path`,
  `ClipboardEntry::ExternalPaths`), `src/app.rs`.
- Orca, commit `aa011193` (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
  - `docs/site/content/docs/editing/{monaco,file-explorer,markdown,viewers}.mdx` ;
  - `src/shared/settings/default-global-settings.ts` (réglages de l'éditeur et leurs défauts) ;
  - `src/shared/editor/saving/editor-auto-save-delay.ts` (1 000 ms, 250 à 10 000) ;
  - `src/shared/editor/formatting/editor-formatter.ts`, `src/main/editor/format-editor-text.ts` ;
  - `src/renderer/src/components/editor/autosave/editor-non-utf8-autosave-pause.ts` ;
  - `src/renderer/src/components/editor/external-changes/` (liste, constantes) ;
  - `src/shared/editor/launch/open-in-applications.ts`,
    `src/main/external-editors/default-app-location-open.ts` ;
  - `src/shared/file-listing/{directory-listing-budget,file-dir-page,file-inventory-budget}.ts` ;
  - `src/main/ripgrep/` (liste ; `SEARCH_MAX_RESULTS = 2000`).
- `/usr/bin/trash` présent sous macOS 27 (`trash -h`) ; `code` présent, `cursor` et `zed` absents sur la machine du
  propriétaire (`command -v`).

Aucun code GPL lu : ni les crates `editor`, `language`, `project`, `worktree`, `fs`, `text`, `rope`,
`multi_buffer` de Zed, ni ses crates terminal, ni Kitty, ni Ghostty.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J9. Elles sont tranchées depuis
ses habitudes, en choisissant entre Orca, T3Code, VS Code et ce que gpui-kit sait déjà faire. Habitudes : Orca tous
les jours, un worktree par tâche, des agents qui écrivent le code, lui qui relit (diffs, specs Markdown, fichiers) et
retouche, Mac AZERTY. Chaque choix est écrit « Décision : … — pourquoi » et relevé au §9 avec son coût en cas
d'erreur. Le dépôt est public : aucun chemin, compte ni réglage du propriétaire n'apparaît ici.

## 1. Intention

- **Ouvrir n'importe quel fichier de l'espace et le retoucher.** Un clic dans l'explorateur, ⌘P, un chemin cliqué
  dans un terminal, une ligne de diff ou `nyris file open` ouvrent le fichier en onglet, coloré, à la bonne ligne. On
  corrige, on enregistre ; un agent qui écrit le même fichier en même temps n'efface jamais le travail de l'humain.
- **Relire ce que les agents écrivent.** Markdown rendu (specs, plans, comptes rendus), avec des notes de revue
  posées sur le rendu ; blame d'une ligne ; marques des lignes changées ; bascule vers le diff du fichier.
- **Trouver.** Explorateur de fichiers dans la barre de droite, Quick Open, recherche de texte dans l'espace.
- **Rien d'étranger dans l'app.** L'éditeur est celui de gpui-kit, natif ; ce qui demande un moteur web (HTML, PDF,
  Mermaid, carnets Jupyter) attend le navigateur intégré de J12.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J9 :
1. un **socle de fichiers** dans le démon : lire, écrire sous garde, lister, surveiller, créer, renommer, déplacer,
   mettre à la corbeille, inventaire pour Quick Open, recherche de texte, encodages (l. 512, 513) ;
2. un **onglet éditeur** : coloration, enregistrement, enregistrement automatique, conflits avec le disque, brouillons
   gardés, fins de ligne, ligne finale, encodages, formateur par projet, recherche et remplacement dans le fichier,
   onglets d'aperçu, ⌘⇧T, mode « Modifications », blame, marques de lignes changées, images, éditeurs externes
   (l. 506, 507, 509, 518) ;
3. l'**explorateur**, **Quick Open**, la **recherche dans l'espace**, les **chemins cliquables** du terminal, le
   glisser vers un terminal ou un chat, les **groupes d'onglets côte à côte** (l. 501, 510, 511, 513 ; J4 §8) ;
4. **Markdown** rendu et source, notes de revue sur le rendu, notes Markdown du terminal flottant, **CSV et TSV** en
   tableau modifiable (l. 502, 508, 515) ;
5. `nyris file open` et `open-changed --mode edit|both` (l. 519) ;
6. les contributions de plugin `iconThemes`, `languages` et `newFiles` (l. 517, J8 §5.12) ;
7. tout le reste des lignes 497 à 531 de `docs/features.md` et des reports vers J9, ou déplacé avec sa raison (§8).

**Non-objectifs** :
Rien n'est abandonné : chaque ligne de `docs/features.md` a un jalon (règle du propriétaire : « on ne va pas sortir
l'app en v1 avec des features en moins »). Hors de J9, avec leur jalon :
- serveurs de langage (LSP) : complétion, aller à la définition, survol, diagnostics → backlog après J9, **J14** (§4) ;
- éditeur Markdown WYSIWYG façon Notion (menu `/`, tableaux à la souris, liens `[[`) → backlog après J9, **J14**
  (§5.11) ;
- HTML, Mermaid, PDF, audio, vidéo, EPUB, carnets Jupyter, HEIC, export HTML → PDF → **J12** (vue web) ;
- mode Vim, minimap, remplacer dans tous les fichiers → backlog après J9, **J14** ; schémas JSON → **J12** (pile
  réseau pour SchemaStore) (§5.6, §5.9) ;
- correcteur orthographique et paquets de langue → **J14** ;
- fichiers d'un hôte distant, Remote-SSH, copie entre hôtes → J11.

**Anti-objectifs** :
- un enregistrement qui écrase un fichier changé sur le disque depuis sa lecture, sans geste explicite de l'humain ;
- un fichier converti d'encodage ou de fins de ligne sans qu'on l'ait demandé ;
- une modification perdue parce que l'app s'est fermée, hors fichier de secrets, perdu seulement après l'avertissement
  « Modifications non enregistrées » ou par un plantage (§5.6) ;
- une écriture hors de l'espace par un chemin relatif, un `..` ou un lien, sans confirmation ;
- une suppression sans retour possible ;
- un formateur ou une commande venus du dépôt et lancés sans que l'utilisateur les ait écrits ;
- un `git` lancé pour le blame sans la neutralisation de J5 ;
- un client HTTP, un crate absent de `Cargo.lock` (hors grammaires tree-sitter, §3), un moteur web ;
- le texte d'un fichier de secrets (`.env*`, `*.pem`, `*.key`, `id_*`, `*.p12`, `credentials*`, `*.secret*`) copié dans la base du démon par un brouillon (§5.6) ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Ils **suivent ceux de J8 (J8e)** et sont arrêtés par J9a à son contrat.
- **Protocole additif**, un fichier neuf importé par `daemon.proto` : `proto/nyris/v1/files.proto`. Deux capacités :
  `files.v1` (J9a : fichiers, inventaire, recherche) et `editor.v1` (J9b : brouillons, blame, formateur, éditeurs
  externes). Sans elles, l'app masque l'explorateur, Quick Open, la recherche et n'ouvre pas d'onglet éditeur ; la CLI
  refuse `file open` avec la phrase de J8a.
- **Dépendances.** Décision : **aucun crate absent de `Cargo.lock`, sauf l'exception nommée des grammaires ; J9 peut prendre en dépendance directe un crate
  déjà dans `Cargo.lock`, à la même version** (précédent : `notify` de `nyris-app`, « déjà dans l'arbre via gpui-kit,
  même version ») — pourquoi : rien de nouveau n'est téléchargé ni audité, et la licence est déjà dans l'arbre. Ceux
  qu'utilise J9, tous MIT ou MIT/Apache :
  - `encoding_rs` 0.8.44 (aujourd'hui tiré par `rust-i18n-support`) et `globset` 0.4.22, dans le démon ; `regex` y est
    déjà, et `ignore` 0.4.35 y entre avec J3d (`projects/scan.rs`, branche `j3d-organisation`) ;
  - `similar` 2.7.0 (tiré par `gpui-component`), dans l'app ;
  - **exception nommée, comme J5 §3 pour ses 13 langues** : les crates de grammaire `tree-sitter-*` que tirent les
    features de gpui-kit (§5.5). Sur `j3-projets`, aucun n'est encore dans `Cargo.lock` ; la tâche 6 de J5b en ajoute
    13, J9 ajoute les autres. Elles ne sont admises qu'après le contrôle de licence de J5b (`cargo tree -p nyris-app -e
    normal | grep tree-sitter`, chaque crate MIT ou Apache-2.0) ; certaines viennent de reprises (`tree-sitter-kotlin-sg`,
    `tree-sitter-astro-next`), dont la licence n'est pas supposée : une grammaire qui échoue au contrôle est retirée de
    la liste, sa langue reste sans couleur.
- **Pas de moteur web, pas de JavaScript avant J12** (J7 §5.7, J8 §3).
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` (délais d'enregistrement, forme du
  formateur, pause des non-UTF-8, budgets de liste et de recherche, applications « Ouvrir dans »). gpui-kit est
  Apache-2.0, déjà crédité.
- **Machine du propriétaire.** macOS 27, AZERTY. La recherche utilise au plus 3 fils (règle des workers) ; aucune
  surveillance récursive d'un espace entier ; au plus deux agents lourds pendant la construction.

## 4. Approches considérées

**Quel éditeur** :

| | Pour | Contre |
|---|---|---|
| Monaco dans une vue web (Orca) | parité exacte, langages de Monaco | aucune vue web avant J12 ; un runtime JS |
| Éditeur maison sur un rope | maîtrise | des mois ; gpui-kit l'a déjà |
| **`Editor` / `EditorState` de gpui-base** (décision) | natif, Apache-2.0 : rope (`ropey`), repli, retour à la ligne, recherche et remplacement, sélections multiples, guides d'indentation, décorations de marge et de règle, diagnostics, coloration tree-sitter, crochets de fournisseurs LSP | pas de mode Vim, pas de minimap, pas de schémas JSON |
| Reprendre l'éditeur de Zed | complet | GPL (architecture §3, option C écartée) |

Décision : **l'éditeur de gpui-base** — pourquoi : il est déjà dans l'arbre (J5b s'en sert pour les conflits), sous une
licence compatible, et il couvre « lire, relire et retoucher » ; ce qui manque est hors de ce besoin.

**Où passent les fichiers** :

| | Pour | Contre |
|---|---|---|
| L'app lit et écrit le disque elle-même | simple | rien pour un démon distant (J11) ni pour le mobile ; deux écrivains (app et démon) sans garde commune |
| **Le démon lit et écrit, l'app est cliente** (décision) | une seule garde de chemin et de conflit ; J11 ouvre un fichier distant sans rien changer ; la CLI et le mobile passent par là ; Orca fait de même (`runtime-file-client`) | une requête par lecture ; fichiers bornés par la taille de trame |

Décision : **tout accès aux fichiers d'un espace passe par le démon (`files.v1`)** — pourquoi : architecture §4 (le
démon est propriétaire, l'app est mince) ; J5b lit déjà les blobs par le démon (`GitBlobGet`).

**Serveurs de langage** :

| | Pour | Contre |
|---|---|---|
| Client LSP en J9 | complétion, définitions | un client JSON-RPC à en-têtes `Content-Length` (le pair de J7a est à lignes), un gestionnaire de serveurs par langue, leur installation ; c'est le travail d'un IDE |
| **Rien en J9** (décision) | J9 reste « lire, relire, retoucher » | pas d'aller-à-la-définition |

Décision : **pas de LSP en J9, backlog après J9, en J14** — pourquoi : architecture §1 ; Orca n'en a pas non plus (Monaco
fournit ses propres services pour TS et JSON) ; les crochets de gpui-base (`CompletionProvider`, `HoverProvider`,
`DefinitionProvider`) le rendront possible sans changer l'onglet.

**Recherche de texte** :

| | Pour | Contre |
|---|---|---|
| ripgrep livré avec Nyris (Orca) | rapide, éprouvé | un binaire de plus à livrer et signer par OS ; licence à créditer |
| `rg` de l'utilisateur s'il existe | rien à livrer | absent sur certaines machines ; deux chemins |
| **`ignore` et `regex` dans le démon** (décision) | déjà dans le démon (J3d, `regex`) ; `ignore` est la marche de ripgrep ; le parcours sûr de J3d existe | moins rapide que `rg` sur un énorme dépôt |

Décision : **recherche dans le démon par `ignore` et `regex`** — pourquoi : aucun binaire à livrer, aucun crate
nouveau ; un worktree de tâche se fouille en moins d'une seconde (§5.20).

## 5. Conception

### 5.1 Vocabulaire

- **Fichier d'espace** : un chemin relatif à la racine d'un espace (`FileRef { workspace_id, path }`). **Note** : un
  fichier Markdown de `<NYRIS_HOME>/notes` (§5.12). **Fichier libre** : un chemin absolu hors de tout espace.
- **Tampon** : le texte d'un fichier ouvert dans l'app. **Base** : l'empreinte SHA-256 et la taille du fichier à sa
  dernière lecture ou écriture par l'onglet. **Brouillon** : le texte d'un tampon modifié, gardé par le démon.
- **Onglet d'aperçu** : onglet ouvert d'un simple clic, remplacé par le prochain simple clic tant qu'on n'y a pas
  touché.

### 5.2 Socle de fichiers dans le démon (l. 512, J11)

- **Adresse et garde.** Chaque requête porte `FileRef`. Le démon refuse un chemin absolu, un `..` ou un composant
  vide (`path_invalid`), résout la racine de l'espace, puis le chemin. Décision : **lire à travers un lien est permis ;
  écrire, créer, renommer ou supprimer à travers un lien dont la cible sort de l'espace est refusé
  (`outside_workspace`) sauf avec `allow_outside`, que seule l'app pose après la confirmation « Ce fichier est un lien
  vers <cible>, hors de l'espace. Modifier la cible ? »** — pourquoi : un dépôt peut poser un lien vers un fichier de
  l'utilisateur ; le lire est un geste de l'humain, l'écrire doit l'être aussi ; la CLI ne pose jamais `allow_outside`.
- **Lire** (`FileRead { ref, max_bytes, encoding? }`) : ouverture `O_NONBLOCK`, `is_file()` vérifié sur le descripteur,
  sinon `not_regular_file` (une FIFO ou un périphérique posé par un dépôt ne bloque jamais le démon, leçon de J3d) ;
  10 Mio au plus (Orca `git-show-max-bytes`, comme J5b), compté **deux fois** : sur les octets lus et sur le texte
  UTF-8 décodé envoyé à l'app (10 Mio de windows-1252 à octets hauts deviennent jusqu'à 30 Mio d'UTF-8, et la trame
  du protocole s'arrête à 16 Mio, architecture §6) ; au-delà `too_large` avec la taille. Binaire si un NUL dans les 8 192 premiers octets (règle de J5b). Rend le texte décodé
  (§5.3), l'encodage, les fins de ligne (`lf`, `crlf`, `mixed`, `none`), la base, le mode et le fait qu'un lien sort de
  l'espace.
- **Écrire** (`FileWrite { ref, text, encoding, eol, final_newline, expected_base?, create_only, allow_outside }`,
  texte de 10 Mio au plus, comme la lecture) :
  encode, écrit un fichier voisin `.<nom>.nyris-tmp-<ts>` puis `rename` sur la cible, en gardant le mode et, sous
  Unix, le propriétaire. Décision : **le démon relit la base sur le disque juste avant le `rename` et refuse
  (`changed_on_disk`, avec la nouvelle base) si elle diffère de `expected_base`** — pourquoi : c'est la seule garde qui
  tient quand un agent écrit le même fichier ; l'app ne peut pas la faire seule. Une écriture du démon est notée (chemin,
  base, 3 s) pour que la surveillance ne la rapporte pas comme externe (Orca : `editor-self-write-registry.ts`,
  750 ms en local, 3 s à distance ; Nyris prend 3 s partout).
- **Lister un dossier** (`DirList { ref, show_ignored }`) : entrées triées (dossiers d'abord, ordre naturel), 5 000 par
  page et 100 000 au plus (Orca : `FILE_READ_DIR_MAX_PAGE_ENTRIES`, `DIRECTORY_LISTING_MAX_ENTRIES`) ; ignorés selon
  `.gitignore`, masqués par défaut ; liens suivis pour l'affichage, boucles coupées.
- **Parcours sûr.** Décision : **toute marche de J9 (liste, inventaire d'un espace dossier, recherche, `.editorconfig`)
  reprend le parcours de J3d (`projects/scan.rs`) : `ignore` sans ses filtres standard, chaque `.gitignore` lu par
  Nyris (`symlink_metadata().is_file()`, `O_NONBLOCK | O_NOFOLLOW`, 256 Kio au plus) et appliqué dans `filter_entry`,
  échéance dans le filtre, jamais sous la barrière d'écriture** — pourquoi : laissé seul, `ignore` ouvre chaque
  `.gitignore` sans précaution, et une FIFO ou un lien vers `/dev/zero` posés par un dépôt bloquent ou font lire sans fin
  (revue de sécurité de J3d T2). La fonction est sortie de `scan.rs` dans un module partagé du démon.
- **Surveiller** (`FileWatch { refs }`, `FileUnwatch`) : `notify` (déjà dans le démon) sur les seuls fichiers ouverts et
  les dossiers dépliés, sans récursion ; événements regroupés 100 ms ; `FilesChanged { workspace_id, changes: [{ path,
  kind, base? }] }`. Décision : **jamais de surveillance récursive d'un espace entier** — pourquoi : inotify compte une
  surveillance par dossier (limite par utilisateur) et `node_modules` en a des milliers ; Orca suit aussi un index de
  chemins surveillés (`editor-external-watch-path-index.ts`). La surveillance native (FSEvents, inotify,
  ReadDirectoryChangesW) est celle de `notify` : la ligne 512 (« sidecar » d'Orca) est couverte sans processus à part.
- **Opérations** (`FileOp { create_file | create_dir | rename | move | copy_in | trash }`), par la `WriteGate` de J3 :
  - `copy_in` copie des chemins de l'utilisateur (dépôt depuis le Finder) dans un dossier de l'espace ; un nom pris
    reçoit « (2) » ;
  - `trash` : décision : **la corbeille de Nyris, `<NYRIS_HOME>/trash/<horodatage>/`, par `rename` (copie puis
    suppression si EXDEV), avec « Annuler » dans le toast et « Restaurer » dans la liste de la corbeille ; purge des
    entrées de plus de 7 jours au démarrage du démon** — pourquoi : gpui n'a pas de corbeille système ; `/usr/bin/trash`
    n'existe que sous macOS récents, `gio trash` seulement sous Linux avec GLib ; une seule règle sur les trois OS, et un
    retour toujours possible (anti-objectif) ; la purge ne touche que ce que Nyris a mis là.
- **Inventaire** (`FileList { workspace_id }`, rafraîchi sur `GitChanged` et `FilesChanged`) : `git ls-files -co
  --exclude-standard -z` pour un espace git, marche `ignore` pour un espace dossier ; 64 Mio de chemins au plus (Orca
  `FILE_INVENTORY_MAX_BYTES`), `truncated` au-delà. Décision : **un seul inventaire par espace, celui de
  `ChatMentionSearch` (J7d), qui devient un appel de `FileList`** — pourquoi : même liste, même rafraîchissement, une
  seule copie en mémoire.
- **Fichiers libres** : lus par le même chemin avec `FileRef { absolute }` ; ouverts en lecture seule, « Modifier »
  pose `allow_outside` après confirmation. La CLI peut les ouvrir (§5.14), jamais les écrire.
- **J11** : un démon distant sert les mêmes requêtes ; l'app n'a rien à changer pour ouvrir un fichier distant.

### 5.3 Encodages (l. 506, J5 §5.7)

- **Détection**, dans l'ordre : BOM UTF-8, UTF-16 LE/BE (et UTF-32, lu comme binaire signalé) ; UTF-8 valide ; sinon
  windows-1252 avec la note « Encodage supposé : windows-1252 » (règle de J5b). Décision : **pas de détection
  statistique** (Orca : chardet, une vingtaine de pages de code) — pourquoi : aucun crate de détection n'est dans
  `Cargo.lock`, et le choix manuel corrige un mauvais devin en un clic.
- **Choix** : élément « Encodage » de la barre d'état → « Rouvrir avec l'encodage… » et « Enregistrer avec
  l'encodage… », liste des encodages WHATWG d'`encoding_rs` (UTF-8, UTF-16 LE/BE, windows-125x, ISO-8859-x, Shift_JIS,
  EUC-JP, GBK, Big5, EUC-KR, KOI8…). Le choix vit dans l'état de la feuille (`state.encoding`), pas dans une table.
  Décision : **`encoding_rs` dans le démon, en dépendance directe** — pourquoi : il est déjà dans `Cargo.lock` (§3) ;
  la table de 32 entrées de J5b ne couvre qu'un encodage, le choix en demande une quarantaine. La table de J5b reste
  pour le diff, ou y est remplacée par `encoding_rs` au gré du plan J9a (même résultat, testé par les cas de J5b).
- **Enregistrer** dans l'encodage du fichier ; un caractère qu'il ne peut pas coder refuse l'écriture
  (`unmappable_character`, ligne et colonne) avec « Enregistrer en UTF-8 » à côté. Décision : **l'enregistrement
  automatique est suspendu pour un fichier non UTF-8, avec une seule notice ; ⌘S l'enregistre dans son encodage**
  (Orca : `editor-non-utf8-autosave-pause.ts`, mais Orca réécrit en UTF-8) — pourquoi : un fichier ne change jamais
  d'encodage sans qu'on l'ait demandé.
- **UTF-16 dans le diff** : le diff de J5b décode désormais l'UTF-16 par la même fonction au lieu de « Fichier UTF-16 :
  affichage du texte en J9 ».

### 5.4 Fins de ligne, ligne finale, formateur (l. 506, 507)

- **Fins de ligne** : gardées telles que lues ; un fichier `mixed` garde ses fins, ligne par ligne, et la barre d'état
  l'affiche « Mixtes ». Un fichier neuf ou sans fin de ligne prend LF sous macOS et Linux, CRLF sous Windows (règle
  d'Orca, réglage `editor.eol` : `auto`, `lf`, `crlf`). « LF / CRLF » dans la barre d'état convertit à l'enregistrement
  suivant, sur demande seulement.
- **Ligne finale** : réglage `editor.insertFinalNewline`, inactif par défaut (Orca) ; ajoute une fin de ligne dans la
  fin du fichier non vide, dans ses fins à lui.
- **Formateur par projet** (Orca : `editor-formatter.ts`) : dans Réglages du projet, une commande et des motifs
  (`**/*.{ts,tsx,js,jsx,json,css,scss,html,md,yaml,yml}` par défaut, 32 au plus). La commande lit le texte sur stdin et
  écrit le texte formaté sur stdout ; `${file}` et `${relativeFile}` sont remplacés après découpage en arguments, jamais
  par un shell ; `--write` et `-w` sont refusés. Le démon la lance (`TextFormat`) avec l'environnement de connexion de
  J2, dans la racine de l'espace, délai 10 s ; un échec donne un toast et le texte d'origine est enregistré.
  Réglage `editor.formatOnSave`, inactif par défaut. Décision : **la commande vit dans les réglages du projet tenus par
  le démon (`ProjectSettingsSet`), jamais dans `nyris.yaml`** — pourquoi : l'utilisateur l'a écrite lui-même, donc
  aucune question de confiance (J3 §5.8 ne s'applique qu'aux commandes venues du dépôt) ; c'est aussi le choix d'Orca.

### 5.5 Coloration (l. 506, 517, J5 §5.7)

- Décision : **toutes les grammaires de gpui-kit (35 langues, dont Kotlin, Swift, SQL, C, C++, C#, Java, Ruby, PHP,
  Lua, Zig, Elixir, Scala, Proto, GraphQL, Make, CMake, Svelte, Astro) au lieu des 13 de J5b, chacune par sa feature
  `tree-sitter-<langue>` et seulement après le contrôle de licence du §3** — pourquoi : les dépôts d'un worktree par
  tâche touchent bien plus de 13 langues ; une feature par langue (plutôt que la méta-feature
  `tree-sitter-languages`) permet de retirer une grammaire sans retirer les autres. Le backend syntect de gpui-kit n'est pas pris : la feature `tree-sitter` l'exclut
  (`highlighter/mod.rs`).
- **Associations** : extension, nom de fichier (`.bashrc`, `.zshrc` → bash ; `Makefile` → make ; `.jsonc` → json),
  première ligne `#!` ; réglage `files.associations` (motif → langue) dans `settings.json` ; « Langue » dans la barre
  d'état pour forcer.
- Thème de coloration : celui de J5b, issu des jetons de `NyrisTokens`.

### 5.6 Onglet éditeur (l. 506, 509, 518 ; J4 §8 ; J5 §5.6)

- **Feuille** `{"view": "editor", "id": "v-…", "file": {…FileRef}, "state": { cursor, scroll, encoding?, preview?,
  mode? }}` dans la disposition de J4 ; `view_slot.rs` (fabrique par sorte, J5b) gagne la sorte `editor`. Titre : nom
  du fichier, avec le dossier parent quand deux onglets ont le même nom.
- **Moteur** : `EditorState` de gpui-base en mode code : numéros de ligne, repli, guides d'indentation, crochets
  fermés seuls, indentation intelligente, retour à la ligne (`editor.wordWrap`, actif par défaut ; palette et menu ⋯ de l'onglet, Alt+Z sous Linux et Windows), espaces
  visibles sur demande, taille de tabulation lue du fichier (`.editorconfig` : `indent_style`, `indent_size`,
  `end_of_line`, `insert_final_newline`, lu par le démon avec `globset`), sélections multiples, recherche et
  remplacement dans le fichier (⌘F, ⌘⌥F), aller à la ligne (⌃G). Police : celle du terminal tant que
  `editor.fontFamily` est vide (Orca).
- **Enregistrer** : ⌘S, « Tout enregistrer » (⌘⌥S). Décision : **enregistrement automatique inactif par défaut, comme
  Orca (`editorAutoSave: false`) ; activé, il enregistre 1 s après la dernière frappe (250 ms à 10 s) et à la perte
  du focus** — pourquoi : les agents écrivent les mêmes fichiers ; un enregistrement voulu est plus sûr qu'un
  enregistrement qui part pendant qu'on hésite, et les brouillons (plus bas) gardent le texte sans enregistrer.
- **Conflit avec le disque.** Un onglet **propre** se recharge seul quand `FilesChanged` annonce une autre base (le
  curseur reste sur sa ligne). Un onglet **modifié** affiche le bandeau « Modifié sur le disque » avec « Comparer »
  (diff de J5b entre le disque et le tampon), « Recharger » (perd les modifications, confirmé), « Garder les miennes »
  (prend la nouvelle base sans recharger) et « Écraser » (confirmé). Un enregistrement refusé par `changed_on_disk`
  ouvre le même bandeau. Fichier supprimé : « Supprimé sur le disque » avec « Recréer » et « Fermer ». Décision :
  **l'écrasement est toujours un geste distinct, jamais un effet de ⌘S** — pourquoi : anti-objectif ; c'est la règle
  d'Orca (« explicitly overwrite the disk version »).
- **Brouillons.** Décision : **un tampon modifié est confié au démon (`EditorDraftSet`, 1 s après la dernière
  frappe), restauré à la réouverture de l'onglet avec le bandeau de conflit si la base a changé entre-temps, et effacé
  à l'enregistrement ou à l'abandon ; un brouillon compte comme « tampon d'éditeur non enregistré », bloquant du
  nettoyage de J5e** — pourquoi : fermer l'app ou la voir planter ne perd rien (anti-objectif) ; le nettoyage tourne
  dans le démon, qui sait quels espaces ont un tampon non enregistré par les brouillons, plus le compteur sans texte
  que l'app lui envoie pour les fichiers de secrets (ci-dessous). Brouillon de
  10 Mio de texte UTF-8 au plus, comme la lecture et l'écriture (même borne pour `EditorDraftSet`).
- **Fichiers de secrets.** Décision : **un fichier dont le nom correspond à `.env*`, `*.pem`, `*.key`, `id_*`, `*.p12`, `credentials*`, `*.secret*` n'a jamais de brouillon dans le
  démon : son tampon modifié reste dans la mémoire de l'app ; l'app signale au démon, sans le texte, qu'un tampon non
  enregistré existe dans l'espace (`EditorBuffersDirty { workspace_id, count }`, tenu en mémoire par le démon et
  effacé à la déconnexion de l'app), ce qui bloque le nettoyage de J5e tant que l'app tourne ; quitter avec un tel
  tampon demande « Modifications non enregistrées : <fichier> sera perdu » (« Enregistrer », « Quitter sans
  enregistrer », « Annuler »)** — pourquoi : aucun secret ne doit être copié dans la base de Nyris ; le démon refuse
  aussi `EditorDraftSet` sur ces noms (`draft_refused_secret`), au cas où une app plus ancienne l'enverrait. Le motif
  porte sur le nom du fichier, insensible à la casse.
- **Fermer un onglet modifié** : « Enregistrer », « Ne pas enregistrer », « Annuler » ; ⌘Q avec des onglets modifiés :
  rien à demander pour ceux qui ont un brouillon (« 3 fichiers non enregistrés seront rouverts ») ; la question
  ci-dessus pour un fichier de secrets.
- **Onglets d'aperçu** (l. 509, Orca : actif par défaut) : un simple clic (explorateur, Quick Open, résultat de
  recherche) ouvre un onglet au titre en italique, remplacé par le prochain ; une frappe, un double-clic ou un
  glisser l'épingle. Réglage `editor.previewTabs`.
- **Rouvrir un onglet fermé** (⌘⇧T, J4 §8) : pile de 20 onglets fermés par espace (éditeur, diff, vues), en mémoire de
  l'app ; un terminal fermé n'y entre pas (il est tué, J4).
- **Mode « Modifications »** (Orca : « Changes view mode ») : bascule l'onglet vers le diff HEAD ↔ copie de travail de
  J5b à la même ligne, et retour. **Marques de lignes changées** dans la marge (ajoutée, modifiée, supprimée) par
  rapport à l'index, calculées dans l'app par `similar` entre le blob de l'index (`GitBlobGet :0:`) et le tampon,
  recalculées 300 ms après la dernière frappe ; un clic sur une marque ouvre le bloc dans le diff.
- **Fichiers particuliers** : binaire → « Fichier binaire (12 Kio) » avec « Ouvrir avec le système » ; trop gros →
  « 23 Mio : trop gros pour l'éditeur » avec « Ouvrir dans <éditeur externe> » et « Ouvrir avec le système » ; image
  (png, jpeg, gif, webp, svg, bmp, tiff, ico, les formats de gpui) → visionneuse : ajusté à la largeur, zoom (⌘=, ⌘-,
  pincement), dimensions et taille, fond en damier pour la transparence.
- **Hors J9, avec leur jalon** (décision, §9) : mode Vim → **J14** (gpui-base n'en a pas ; Orca l'a par
  `monaco-vim`) ; minimap → **J14** (Orca inactive par défaut ; en attendant, la règle de vue de gpui-base,
  `OverviewRulerDecoration`, montre les résultats de recherche et les lignes changées) ; schémas JSON → **J12** (un
  validateur et, pour SchemaStore, la pile réseau de J12). JSON reçoit
  seulement les erreurs de syntaxe, tirées des nœuds `ERROR` de tree-sitter, en diagnostics.

### 5.7 Groupes d'onglets côte à côte (J4 §4, §5.2, §8 ; J4 décision 2)

- **Forme.** Décision : **comme J4 l'a prévu, un groupe est un nœud `{"tabs": […], "active": …, "mru": […]}` placé
  dans un split ; la racine d'un document à plusieurs groupes est `{"v": 3, "groups": <arbre de splits dont les
  feuilles sont des groupes>, "focused": <id de groupe>}` ; un document à un seul groupe reste écrit en v2** —
  pourquoi : J4 a réservé cette forme et sa garde (« un tel document portera `"v": 3` et sera en lecture seule pour
  J4 ») ; garder la v2 tant qu'il n'y a qu'un groupe laisse les apps J4 à J8 écrire les espaces de tous les jours. Une
  app J4 à J8 voit un document v3 en lecture seule, avec le toast de J4.
- **Gestes.** « Scinder dans un nouveau groupe » (menu de l'onglet, palette, raccourcis au §5.19) ; glisser un onglet
  sur la barre d'un autre groupe l'y déplace, sur le bord d'un groupe crée un groupe à côté (zones de dépôt de J4b) ;
  « Déplacer vers le groupe suivant / précédent » (palette) ; ⌘⌥← et ⌘⌥→ restent ceux de J4 (onglet voisin, dans le
  groupe qui a le focus). Fermer le dernier onglet d'un groupe ferme le groupe ; il reste toujours au moins un groupe.
- **Règles reprises de J4** par groupe : onglets épinglés, couleurs, `mru`, bornes (200 onglets par document, 64
  panneaux par onglet), arrachement vers une fenêtre (J4c). `reconcile` v3 accorde tous les groupes à la fois ; un
  terminal vivant absent de tous les groupes va dans le groupe qui a le focus. L'onglet d'aperçu (§5.6) est par groupe ;
  ⌘⇧T rouvre dans le groupe qui a le focus.
- Décision : **les groupes sont livrés par J9c, en une tâche de plus** — pourquoi : J9c est le plan de l'app qui touche
  la disposition et le glisser (explorateur, barre d'onglets) ; J9b reste centré sur l'onglet éditeur.

### 5.8 Blame (J4 §8, J5 l. 216)

- **Calcul** : `GitBlame { ref, contents? }` → `git blame --porcelain` dans la file de lecture de J5, avec sa
  neutralisation ; pour un tampon modifié, `--contents -` reçoit le tampon sur stdin. Résultat gardé par (chemin,
  `HEAD`, empreinte du contenu) ; recalculé 500 ms après un enregistrement ou un changement de `HEAD`.
- **Barre d'état** : élément « Blame » de la ligne du curseur : « Prénom Nom · il y a 3 jours · a1b2c3d » ; ligne non
  validée : « Pas encore validée » ; clic → le commit dans le graphe de J5c. Masquable comme tout élément (J4).
- **En ligne** : réglage `editor.inlineBlame`, inactif par défaut (Orca) ; texte atténué en fin de ligne courante.
- Dépôt non approuvé (J5 : bandeau « Dépôt non approuvé ») : pas de blame, l'élément le dit.

### 5.9 Explorateur, Quick Open, recherche (l. 510, 511, 513 ; J4 §8)

- **Explorateur** : panneau « Fichiers » de la barre de droite de J5 (⌘⇧E), arbre `Tree` de gpui-component, chargé par
  dossier (`DirList`) et tenu à jour par `FileWatch` des dossiers dépliés.
  - Couleurs git de J5 (`GitStatusGet`) : non suivi, modifié, indexé, ignoré, en conflit, toujours avec une lettre (U,
    M, A, !, C), jamais la couleur seule.
  - Actions : Nouveau fichier, Nouveau dossier, Renommer (F2, Entrée sous macOS), Supprimer (corbeille, §5.2),
    Couper, Copier, Coller, Dupliquer, Montrer dans le Finder / l'Explorateur (`reveal_path`), Copier le chemin,
    Copier le chemin relatif (⌘⌥⇧C, Orca), Ouvrir dans l'éditeur externe, Ouvrir avec le système, Chercher dans le
    dossier (⌘⇧F sur un dossier), Indexer et Abandonner (gestes de J5a).
  - « Afficher les ignorés » (inactif par défaut), filtre par nom au clavier (taper dans l'arbre), suivre le fichier
    de l'onglet actif (réglage `explorer.autoReveal`, actif).
  - Glisser-déposer : depuis le Finder dans l'arbre → `copy_in` dans le dossier visé ; dans l'arbre → `move` ; un
    fichier glissé vers un terminal colle son chemin cité (règle de J2c1), vers un chat devient une mention (J7d), vers
    la barre d'onglets l'ouvre.
  - Icônes : jeu par défaut tiré de Lucide (dossier, code, texte, image, données, configuration, verrou) ; thèmes
    d'icônes de plugin (§5.13).
- **Quick Open** (⌘P, J4 §8) : palette de fichiers sur `FileList`, recherche floue (la fonction de J7d, dans
  `nyris-runtime`), récents de l'espace en tête, `:42` va à la ligne 42 ; Entrée ouvre en aperçu, ⌘Entrée dans un
  split à droite. La palette ⌘J gagne la catégorie « Fichiers » par le même fournisseur.
- **Recherche dans l'espace** (⌘⇧F) : vue « Rechercher » dans la barre de droite. Texte ou expression régulière, casse,
  mot entier, motifs à inclure et à exclure, ignorés exclus par défaut. `TextSearch` est une opération longue du démon :
  parcours sûr du §5.2 sur 3 fils (chaque fichier ouvert `O_NONBLOCK | O_NOFOLLOW`), binaires (NUL dans 8 Kio) et fichiers de plus de 10 Mio sautés, résultats au fil de l'eau
  groupés par fichier, 2 000 au plus (Orca `SEARCH_MAX_RESULTS`), annulée à chaque nouvelle frappe (200 ms de calme).
  Un résultat ouvre l'onglet d'aperçu à la ligne, occurrence surlignée. Décision : **« Remplacer dans tous les
  fichiers » pas en J9, backlog après J9, en J14** — pourquoi : les modifications de masse sont le travail des agents
  aujourd'hui ; un remplacement dans des fichiers non ouverts doit passer par la garde des bases et les brouillons, à
  concevoir à part.

### 5.10 Chemins cliquables dans le terminal (l. 501, J2 §8)

- Détection, en plus des URL de J2c1 : `chemin`, `chemin:ligne`, `chemin:ligne:colonne`, `chemin(ligne,colonne)` (forme
  de `tsc`) ; chemins relatifs résolus contre le dossier courant du terminal (J6 le connaît par l'intégration du shell),
  puis contre la racine de l'espace. Décision : **un chemin n'est souligné au survol que s'il existe (`FileStat`,
  résultat gardé 2 s)** — pourquoi : sans contrôle, un mot comme `a/b` deviendrait un lien mort ; Orca vérifie de même.
- ⌘/Ctrl-clic ouvre dans l'éditeur à la ligne ; clic simple ouvre le menu d'actions de J2c1 avec « Ouvrir dans
  l'éditeur », « Ouvrir dans <éditeur externe> », « Montrer dans le Finder », « Copier le chemin » ; un dossier se
  révèle dans l'explorateur. Les liens `file:` de J2c1 suivent la même règle.

### 5.11 Markdown (l. 508)

- **Trois modes** par onglet : « Aperçu » (`TextView` Markdown GFM de gpui-base : tableaux, listes de tâches, blocs de
  code colorés, liens, images de l'espace, front matter par `FrontmatterPlugin`), « Source » (l'éditeur) et « Côte à
  côte » (défilement lié par `SourceHit`). Décision : **un `.md` s'ouvre en Aperçu, ⌘E bascule vers Source** (réglage
  `markdown.defaultView`) — pourquoi : le propriétaire lit chaque jour des specs et des comptes rendus d'agents, il les
  retouche moins souvent ; Orca ouvre aussi le rendu par défaut.
- Dans l'aperçu : encadrés GitHub (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) par un
  `MarkdownPlugin`, avec icône et titre ; table des matières repliable à gauche (titres) ; cases à cocher qui modifient
  la source ; liens relatifs ouverts dans un onglet ; ancres `#titre` suivies. Un bloc ` ```mermaid ` est montré en
  source, avec « Aperçu Mermaid : J12 ».
- **Notes de revue sur l'aperçu** : sélectionner un passage rendu puis ⌘⇧A (raccourci de J5b) crée une note de J5b sur
  les lignes source du passage (`SourceHit` → lignes). Décision : **les notes Markdown sont celles de J5b, envoyées à
  l'agent de la même façon** — pourquoi : un seul circuit de revue ; le propriétaire relit des specs d'agent.
- Décision : **l'éditeur WYSIWYG (menu `/`, tableaux à la souris, liens `[[`) n'est pas en J9 : backlog après J9, en
  J14** — pourquoi : c'est un éditeur de documents entier, à bâtir sur le `TextView` de gpui-base (qui a déjà un
  `editor_seam` et la sélection) ; l'aperçu plus la source couvrent la relecture d'ici là ; Orca garde lui-même la
  source pour les fichiers de plus de 600 Ko.

### 5.12 Notes du terminal flottant (l. 502, J2 §8)

- Le terminal flottant (J2c2) reste un arbre nu (J4 §5.2) : une note y est une **feuille** `editor` de plus, dans un
  split, sans barre d'onglets. « Nouvelle note » (bouton du flottant et palette) crée
  `<NYRIS_HOME>/notes/<AAAA-MM-JJ-HHmm>.md` et l'ouvre en Source ; « Notes… » liste les notes existantes.
- Les notes passent par `files.v1` avec la racine spéciale `notes` (`FileRef { root: NOTES, path }`), garde de chemin
  comprise. Enregistrement automatique toujours actif pour une note (1 s) : elle n'appartient à aucun dépôt, aucun
  agent ne l'écrit.

### 5.13 CSV et TSV, plugins (l. 515, 517 ; J8 §5.12)

- **CSV et TSV** : `.csv` et `.tsv` s'ouvrent en tableau (`Table` de gpui-component, virtualisé), « Source » à côté.
  Analyse RFC 4180 (guillemets, guillemets doublés, retours à la ligne dans une cellule) par une fonction pure de
  `nyris-runtime` (aucun crate CSV dans `Cargo.lock`) ; séparateur détecté (virgule, point-virgule, tabulation), forcé
  par un menu (Orca). Cellule modifiée au double-clic, lignes et colonnes ajoutées ou retirées au menu ; l'écriture
  réécrit le fichier avec ses guillemets d'origine là où rien n'a changé. Au-delà de 1 Mio : lecture seule paginée
  (Orca).
- **Contributions de plugin** (profil `data`, format de J8e ; `engines.nyris` relevé, les clés deviennent connues) :
  - `iconThemes` : un dossier d'icônes SVG et une table (extension, nom, dossier → icône) ; un seul thème actif ;
  - `languages` : associations extension ou nom de fichier → une grammaire **livrée** (`{"*.mdx": "markdown"}`) ;
  - `newFiles` : modèles de « Nouveau fichier… » (nom, texte) ;
  - Décision : **`customEditors` et les grammaires neuves (`syntaxes`) partent en J12** — pourquoi : une grammaire
    tree-sitter est du code natif (`register_parser_factory` charge une bibliothèque) et un éditeur personnalisé est
    un panneau qui s'exécute : profil `process` de J8, attendu en J12.

### 5.14 CLI (l. 519, J8 §5.5)

- `nyris file open <chemin> [--line n] [--column n] [--workspace <sélecteur>] [--focus] [--preview]` : chemin relatif
  au dossier courant, rendu relatif à l'espace qui le contient (sélecteurs de J8a), sinon fichier libre en lecture
  seule ; passe par le relais `AppCommand` de J8a (garde du focus de J8 comprise).
- `nyris file open-changed --mode diff|edit|both` : `edit` et `both` arrivent (J8 : `--mode diff` seul).
- Guide `nyris-cli` : fichier `--reference file` (règle de J8 : un fichier par plan) ; `agent-context` les reprend.
- Pas de `nyris file read|write|search` : les agents ont `cat`, leurs outils et `rg` ; ce serait une seconde voie
  d'écriture sans les gardes de l'éditeur.

### 5.15 Éditeurs externes (l. 518)

- Liste « Ouvrir dans » (Orca : `open-in-applications.ts`, 8 entrées au plus) : par défaut VS Code (`code`) ; entrées
  connues : `cursor`, `zed`, `windsurf`, JetBrains (`idea`, `webstorm`, `pycharm`, `rustrover`, `goland`) ; entrée
  libre (nom, commande). Le démon cherche les commandes dans le `PATH` de l'environnement de connexion (J2)
  (`ExternalEditorList`) et les lance (`ExternalEditorOpen { app, ref, line, column }`) : `--goto chemin:ligne:colonne`
  pour VS Code et Cursor (règle d'Orca), `chemin:ligne:colonne` pour Zed, `--line n chemin` pour JetBrains, le chemin
  seul sinon. **À vérifier au plan** par le `--help` de chaque commande installée.
- « Ouvrir avec le système » : `open_with_system` de gpui. Remote-SSH → J11.

### 5.16 Pages, panneaux, barre d'état

- Barre de droite (J5) : panneaux « Fichiers » et « Rechercher » ajoutés après Modifications, Revue, Ports.
- Barre d'état, éléments d'un onglet éditeur, masquables (J4) : position (« Ln 42, Col 7 », clic → aller à la ligne),
  sélection (« 3 sélections »), langue, encodage, fins de ligne, indentation (« Espaces : 2 »), blame.
- Réglages > Éditeur : enregistrement automatique et délai, formater à l'enregistrement, ligne finale, fins de ligne,
  retour à la ligne, police, blame en ligne, onglets d'aperçu, vue Markdown par défaut, « Ouvrir dans ».
  Réglages du projet : formateur (commande, motifs).

### 5.17 Données (migration de J9, posée par J9a)

Décision : **une seule migration pour tout J9**, numéro suivant celle de J8 — pourquoi : plans parallèles (J5
décision 22, J8 décision 19).

| Table | Colonnes |
|---|---|
| `editor_drafts` | `workspace_id` (ou `notes`), `path`, `text`, `encoding`, `eol`, `base_sha256?`, `base_size?`, `updated_at` ; clé (`workspace_id`, `path`) |
| `file_trash` | `id`, `workspace_id`, `original_path`, `trash_path`, `kind` (fichier, dossier), `deleted_at` |

Formateur : dans les réglages de projet de J3 (`ProjectSettingsSet`), clés `formatter.command`, `formatter.include`.
Réglages de l'éditeur, de l'explorateur et de Markdown : `settings.json` de l'app (J2c1). Aucune autre table : la pile
⌘⇧T vit en mémoire, l'encodage choisi dans la feuille.

### 5.18 Protocole

Noms indicatifs ; numéros à la suite de J8e, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, champs |
|---|---|---|---|
| J9a (`files.v1`) | `FileStat`, `FileRead`, `FileWrite`, `DirList`, `FileWatch`, `FileUnwatch`, `FileOp`, `FileTrashList`, `FileTrashRestore`, `FileList`, `TextSearch` (opération longue) | `FileInfo`, `FileContent`, `FileWritten`, `DirEntries`, `FileOpResult`, `TrashEntries`, `FileInventory`, `TextSearchResults` (flux) | `FilesChanged` ; `FileRef { workspace_id, root, path, absolute }` ; `ChatMentionSearch` passe par `FileList` |
| J9b (`editor.v1`) | `EditorDraftSet`, `EditorDraftGet`, `EditorDraftDrop`, `EditorBuffersDirty { workspace_id, count }` (en mémoire), `GitBlame`, `TextFormat`, `ExternalEditorList`, `ExternalEditorOpen` | `EditorDraft`, `Blame`, `FormattedText`, `ExternalEditors` | `CleanupBlocker` gagne `unsaved_editor_buffer` (J5e) ; `AppCommand.open_file { ref, line, column, mode, preview }` (J8a) |

- Écritures par la `WriteGate` de J3.
- **Codes d'erreur stables** : `path_invalid`, `outside_workspace`, `file_not_found`, `too_large`, `binary_file`,
  `changed_on_disk`, `already_exists`, `not_regular_file`, `unmappable_character`, `encoding_unknown`, `watch_limit`, `trash_failed`,
  `search_invalid_regex`, `draft_refused_secret`, `format_failed`, `format_timeout`, `blame_failed`, `external_editor_missing`.

### 5.19 Clavier, commandes, menus

Contexte `Editor` (J1). Décision : **sous Linux et Windows, les raccourcis du contexte `Editor` prennent les formes
`ctrl-` de VS Code, pas les `ctrl-shift-` de `pick()`** — pourquoi : `pick()` évite les `ctrl-` pour laisser les touches
au terminal ; dans un éditeur, ce besoin n'existe pas et `ctrl-s`, `ctrl-f`, `ctrl-d` sont attendus.

| Action | macOS | Linux, Windows | Contexte |
|---|---|---|---|
| Enregistrer | ⌘S | Ctrl+S | `Editor` |
| Tout enregistrer | ⌘⌥S | Ctrl+K S (accord de VS Code) | `Editor` |
| Chercher, Remplacer dans le fichier | ⌘F, ⌘⌥F | Ctrl+F, Ctrl+H | `Editor` |
| Occurrence suivante en sélection | ⌘D | Ctrl+D | `Editor` (⌘D reste « scinder » dans `Terminal`) |
| Aller à la ligne | ⌃G | Ctrl+G | `Editor` |
| Retour à la ligne | aucun : ⌥Z (Orca, VS Code) tape « Ω » en AZERTY, refusé par la règle de J8 ; palette et menu ⋯ | Alt+Z | `Editor` |
| Source ↔ Aperçu (Markdown) | ⌘E | Ctrl+E | `Editor` |
| Quick Open | ⌘P (libre depuis J4) | Ctrl+P hors `Terminal` (Ctrl+Shift+P est la palette ; dans un terminal, Ctrl+P est au shell et la palette offre « Fichiers ») | global |
| Rechercher dans l'espace | ⌘⇧F | Ctrl+Shift+F hors `Terminal` (où il cherche dans le terminal, J2) | global |
| Explorateur | ⌘⇧E | Ctrl+Shift+E | global |
| Rouvrir l'onglet fermé | ⌘⇧T | aucun par défaut : Ctrl+Shift+T est `NewTerminal`, et Ctrl+Alt+… vaut AltGr sous Windows ; palette | global |
| Scinder dans un nouveau groupe, à droite / en bas | ⌃⌘→, ⌃⌘↓ | Ctrl+K →, Ctrl+K ↓ (accords) hors `Terminal`, où Ctrl+K reste au shell ; palette partout | global |
| Copier le chemin relatif | ⌘⌥⇧C (Orca) | Ctrl+Alt+Shift+C sous Linux, aucun sous Windows (AltGr) | explorateur, éditeur |

Chacun passe le contrôle de conflits de J1 sur les trois OS et les règles AZERTY de J8 (décision 23 : pas d'`alt-…`
sans Cmd sous macOS, pas de `ctrl-alt-…` sous Windows, pas de chiffre ni de ponctuation). Commandes de palette : « Ouvrir un fichier… », « Nouvelle note », « Rechercher dans
l'espace », « Rouvrir l'onglet fermé », « Rouvrir avec l'encodage… », « Changer les fins de ligne », « Formater le
document », « Basculer le blame en ligne », « Corbeille de Nyris… ».

### 5.20 Apparence

Atelier : graphite `#0e0f11`, un seul accent ambre `#e0a458`, dense. L'ambre ne sert qu'au focus, au curseur et à la
ligne courante de la marge ; le titre d'un onglet modifié porte un point plein (et le lecteur d'écran « modifié ») ;
un onglet d'aperçu est en italique ; le bandeau de conflit utilise la couleur d'avertissement avec une icône et un
texte. Marques de lignes changées : couleurs d'ajout, de modification et de suppression du diff de J5b, 3 px. Blame en
ligne en texte atténué. Explorateur : lignes de 24 px, icônes Lucide 16 px, lettre de statut git à droite. Thèmes clair
et sombre recalculés par `NyrisTokens` (J1).

### 5.21 Budgets

| Mesure | Budget |
|---|---|
| Ouvrir un fichier de 1 Mio (requête, décodage, premier rendu coloré) | ≤ 150 ms |
| Frappe dans un fichier de 10 Mio | une image par frappe, ≤ 16 ms |
| Enregistrer (écriture, contrôle de base, `rename`) | ≤ 50 ms pour 1 Mio |
| Quick Open, 100 000 fichiers, frappe → liste | ≤ 30 ms |
| Recherche dans l'espace, worktree de 20 000 fichiers | premiers résultats ≤ 200 ms, fin ≤ 1 s |
| Dossier de 5 000 entrées dans l'explorateur | ≤ 100 ms |
| Blame d'un fichier de 5 000 lignes | ≤ 500 ms (git), affichage immédiat ensuite |
| Mémoire de l'app par onglet éditeur | ≤ 3 × la taille du fichier, hors coloration |

### 5.22 Accessibilité

- Éditeur : rôle de zone de texte multiligne (AccessKit de gpui-base), ligne et colonne annoncées à l'aller à la ligne,
  état « modifié » annoncé dans le titre de l'onglet.
- Bandeau de conflit dans une région vivante, une fois ; boutons au clavier, « Comparer » par défaut.
- Explorateur : arbre au clavier (flèches, Entrée, F2, Suppr), statut git lu en mots (« modifié »).
- Recherche : nombre de résultats annoncé une fois la recherche finie.
- Aperçu Markdown : titres exposés comme titres ; cases à cocher comme cases.

## 6. Tests

- **Fonctions pures** (`nyris-runtime`, démon) :
  - garde de chemin : absolu, `..`, composant vide, lien qui sort, lien qui reste dedans, `allow_outside` ;
  - borne de taille : 9 Mio de windows-1252 à octets hauts → `too_large` (texte décodé au-delà de 10 Mio), jamais une
    trame de plus de 16 Mio ; même borne pour `FileWrite` et `EditorDraftSet` ;
  - détection d'encodage : BOM UTF-8, UTF-16 LE/BE, UTF-8 valide, windows-1252, cas de J5b ; encodage et refus
    `unmappable_character` ;
  - fins de ligne : `lf`, `crlf`, `mixed`, `none` gardées à l'écriture ; ligne finale dans les fins du fichier ;
  - `.editorconfig` : sections, motifs, priorité du plus proche ;
  - formateur : découpage, `${file}` et `${relativeFile}` après découpage, `--write` refusé ;
  - détection des chemins du terminal : formes `:l`, `:l:c`, `(l,c)`, chemins avec espaces cités, URL non confondues ;
  - CSV : guillemets, guillemets doublés, retour à la ligne dans une cellule, séparateur détecté, réécriture qui garde
    les cellules intactes octet pour octet ;
  - Quick Open : score flou, `:42`, récents en tête ;
  - associations de langue : extension, nom, `#!`, `files.associations`, plugin `languages`.
- **Intégration démon** (`HOME` et `NYRIS_HOME` temporaires, dépôts git de test) :
  - `file_write_conflict` : écriture avec une base ancienne → `changed_on_disk` ; écriture concurrente simulée entre la
    lecture de base et le `rename` ; mode gardé ;
  - `file_self_write_not_external` : l'écriture du démon ne produit pas de `FilesChanged` externe ;
  - `file_watch_dirs_not_recursive` : un dossier déplié surveillé, ses sous-dossiers non ;
  - `file_trash_restore` : corbeille, restauration, EXDEV, purge après 7 jours ;
  - `file_list_shared_with_mentions` : `ChatMentionSearch` et `FileList` rendent la même liste ;
  - `text_search` : `.gitignore` respecté, binaire sauté, 2 000 au plus, annulation, expression invalide ; un
    `.gitignore` FIFO et un lien vers `/dev/zero` ne bloquent rien ;
  - `editor_draft_blocks_cleanup` : un brouillon empêche le nettoyage de J5e de supprimer l'espace ;
  - `editor_secret_never_drafted` : `EditorDraftSet` sur `.env.local`, `cle.PEM`, `id_ed25519` → `draft_refused_secret`,
    aucune ligne dans `editor_drafts` ; `EditorBuffersDirty` bloque le nettoyage puis s'efface à la déconnexion ;
  - `layout_v3_groups` : document v2 relu, deux groupes écrits en v3, retour à un groupe réécrit en v2, `reconcile` v3,
    document v3 en lecture seule pour la garde de J4 ;
  - `git_blame_contents` : blame d'un tampon modifié par stdin, neutralisation de J5 ;
  - `text_format_timeout` : formateur trop lent → texte d'origine, `format_timeout`.
- **CLI** (`assert_cmd`) : `file open` relatif, absolu dans un espace, hors espace (lecture seule), `--line` ;
  `open-changed --mode edit`.
- **App** (fenêtres headless de gpui-kit) : ouvrir, modifier, enregistrer ; bandeau de conflit et ses quatre gestes ;
  brouillon restauré après fermeture ; `.env` modifié puis ⌘Q → « Modifications non enregistrées » ; groupes : scinder,
  glisser un onglet entre deux groupes, fermer le dernier onglet d'un groupe ; onglet d'aperçu remplacé puis épinglé ; ⌘⇧T ; mode Modifications ; marques de
  lignes ; blame dans la barre d'état ; Markdown Aperçu, Source, Côte à côte, note de revue sur l'aperçu ; CSV
  modifié ; explorateur au clavier, glisser vers un terminal ; Quick Open ; chemin cliqué dans un terminal ; image ;
  fichier trop gros ; non-UTF-8 sans enregistrement automatique.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME` et `HOME` de test, Nyris lancé depuis `target/Nyris.app` (J6c).
- Un agent modifie un fichier ouvert et modifié dans Nyris : le bandeau apparaît, « Comparer » montre les deux textes,
  rien n'est perdu.
- Fermer l'app avec trois fichiers modifiés, la rouvrir : les trois sont là.
- Lire une spec Markdown en Aperçu, y poser une note, l'envoyer à l'agent du terminal.
- `cargo build` dans un terminal : cliquer un `src/main.rs:42:7` de l'erreur ouvre la ligne.
- ⌘P dans un gros dépôt ; ⌘⇧F d'un mot ; explorateur : glisser un fichier du Finder, supprimer puis restaurer.
- Un fichier windows-1252 modifié et enregistré reste en windows-1252 (`file -I`).
- VoiceOver sur l'éditeur, l'explorateur et le bandeau.

## 7. Découpage en plans (décision)

Ordre : **J9a → (J9b ∥ J9c) → J9d**, 45 tâches. Les numéros de protocole et de migration suivent J8e. Chaque plan se
livre seul, coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par tâche puis en entier. Au plus
deux agents lourds sur la machine ; J9b et J9c ont chacun un seul agent lourd. **À la fusion de J9b et J9c** : les
deux ajoutent des entrées à `keymap/defaults.rs`, à `commands.rs`, à la barre d'état et à la barre d'onglets (onglet
d'aperçu et ⌘⇧T de J9b, groupes de J9c : le second fusionné rend l'aperçu et ⌘⇧T « par groupe ») ; J9c ouvre des fichiers par
l'action `OpenFile` posée par J9a (feuille `editor` montrée par le remplaçant de J4b tant que J9b n'est pas fusionné) ;
le second fusionné garde les lignes des deux (règle de J6).

- **J9a — Socle de fichiers** (11 tâches) :
  1. contrat `files.proto`, capacité `files.v1`, codes d'erreur, `FileRef`, action `OpenFile` et
     `AppCommand.open_file` — seule ;
  2. migration de J9 (toutes les tables) ;
  3. garde de chemin, `FileStat`, `FileRead` (binaire, trop gros, fins de ligne, base) ;
  4. encodages : détection, `encoding_rs`, UTF-16 dans le diff de J5b ;
  5. `FileWrite` : voisin, `rename`, contrôle de base, mode, registre des écritures du démon ;
  6. parcours sûr de J3d sorti en module partagé ; `DirList`, `FileWatch` (`notify` par dossier), `FilesChanged` ;
  7. `FileOp` et corbeille de Nyris (restauration, purge) ;
  8. `FileList` (git et dossier), `ChatMentionSearch` branché dessus ;
  9. `TextSearch` (`ignore`, `regex`, 3 fils, flux, annulation) ;
  10. `nyris file open`, `open-changed --mode edit|both`, fichier `--reference file` du guide ;
  11. bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis 3–9 (démon) ∥ 10 (CLI) ; 11. **Livré** : tout fichier d'un espace se lit, s'écrit
  sous garde, se liste et se cherche par le démon.
- **J9b — Éditeur** (13 tâches) :
  1. contrat `editor.v1` (brouillons, blame, formateur, éditeurs externes) ;
  2. feuille `editor` dans `view_slot.rs`, `EditorState`, titre, état de la feuille ;
  3. features `tree-sitter-<langue>` de gpui-kit, contrôle de licence de J5b sur chaque crate de grammaire (une
     grammaire non MIT ni Apache-2.0 est retirée), associations, `.editorconfig` ;
  4. enregistrer, tout enregistrer, enregistrement automatique, pause non UTF-8 ;
  5. conflits : rechargement d'un onglet propre, bandeau et ses gestes, fichier supprimé ;
  6. brouillons (démon et app), bloquant du nettoyage de J5e, fermeture et ⌘Q ;
  7. fins de ligne, ligne finale, encodage dans la barre d'état ;
  8. formateur par projet (`TextFormat`, réglages du projet) ;
  9. onglets d'aperçu, ⌘⇧T (par groupe une fois J9c fusionné) ;
  10. mode Modifications, marques de lignes (`similar`) ;
  11. blame (`GitBlame`, élément de barre d'état, en ligne) ;
  12. visionneuse d'images, binaire, trop gros, éditeurs externes, raccourcis du contexte `Editor` ;
  13. accessibilité, bout en bout, `features.md`.

  **Voies** : démon (1, 6, 8, 11 côté démon) puis app ; un seul agent lourd, J9c à côté.
- **J9c — Explorateur, Quick Open, recherche, chemins, groupes** (12 tâches) :
  1. panneau « Fichiers » : arbre, chargement par dossier, surveillance des dossiers dépliés ;
  2. couleurs et lettres git, afficher les ignorés, suivre l'onglet actif ;
  3. actions de fichier (nouveau, renommer, supprimer, couper, copier, coller, dupliquer, copier les chemins, révéler) ;
  4. glisser-déposer : Finder → arbre, arbre → arbre, arbre → terminal, chat, barre d'onglets ;
  5. icônes par défaut ;
  6. Quick Open ⌘P, récents, `:ligne` ;
  7. catégorie « Fichiers » de la palette ⌘J ;
  8. vue « Rechercher » (⌘⇧F) sur `TextSearch` ;
  9. chemins cliquables du terminal (détection, `FileStat`, menu d'actions) ;
  10. corbeille de Nyris : toast « Annuler », liste et restauration ;
  11. groupes d'onglets côte à côte : document `"v": 3`, `reconcile` v3, barre par groupe, scinder, glisser et
      déplacer un onglet entre groupes, retour en v2 à un seul groupe (§5.7) ;
  12. accessibilité, bout en bout, `features.md`.

  **Voies** : app sur le démon de J9a, plus `layout.rs` de `nyris-runtime` (v3, `reconcile`) pour la tâche 11, que la
  CLI lit aussi ; un seul agent lourd, J9b à côté.
- **J9d — Markdown, notes, CSV, plugins** (9 tâches) — **après la fusion de J9b et J9c** :
  1. Markdown : Aperçu, Source, Côte à côte, défilement lié ;
  2. encadrés, table des matières, cases à cocher, liens relatifs ;
  3. notes de revue sur l'aperçu (notes de J5b) ;
  4. notes du terminal flottant (racine `notes`, feuille `editor` dans le flottant) ;
  5. CSV et TSV : analyse, tableau, modification, grands fichiers en lecture seule ;
  6. contributions de plugin `iconThemes` ;
  7. contributions `languages` et `newFiles`, « Nouveau fichier… » ;
  8. réglages Éditeur et Markdown, palette ;
  9. accessibilité, bout en bout, `features.md`.

  **Voies** : 1–3 puis 4 ; 5 ; 6–7 (plugins) ; un seul agent lourd.

J9 n'est fini qu'après les quatre plans.

## 8. Backlog : ce que J9 déplace

Numéros de `docs/features.md` sur `j3-projets`.

**Reportés de J2** :
- l. 501 chemins de fichiers cliquables dans le terminal → J9c.
- l. 502 onglets Markdown du terminal flottant → J9d, en feuilles d'un split (le flottant n'a pas de barre d'onglets).

**Orca : éditeur, fichiers, visionneuses** :
- l. 506 éditeur → J9b : enregistrement automatique, conflits, formateur, ligne finale, fins de ligne, retour à la
  ligne ; mode Vim et minimap → **backlog après J9, J14** ; schémas JSON → **J12** (§5.6).
- l. 507 formateur par projet → J9b.
- l. 508 Markdown → J9d en Aperçu et Source, avec encadrés, front matter, table des matières, notes de revue ;
  WYSIWYG, menu `/`, liens `[[` → **backlog après J9, J14** (§5.11).
- l. 509 onglets d'aperçu → J9b.
- l. 510 explorateur → J9c (couleurs git, dépôt depuis le Finder, révéler, chercher dans un dossier, ignorés, liens).
- l. 511 glisser des fichiers ou des images vers un agent → J2c1 (terminal) et J7d (chat) l'ont ; J9c ajoute le
  glisser depuis l'explorateur.
- l. 512 surveillance native → J9a par `notify` (FSEvents, inotify, ReadDirectoryChangesW), sans processus à part.
- l. 513 recherche de texte → J9a et J9c, dans le démon (`ignore`, `regex`) au lieu de ripgrep livré ; routage WSL →
  **J11** (hôtes).
- l. 514 visionneuses : images → J9b ; HEIC → **J12** (aucun décodeur dans gpui ; la vue web de J12 l'affiche sous macOS) ; HTML, Mermaid, PDF, audio,
  vidéo → **J12** (vue web).
- l. 515 CSV et TSV modifiables → J9d.
- l. 516 carnets Jupyter et noyaux Python → **J12** (sorties riches dans la vue web de J12, noyaux à gérer).
- l. 517 éditeurs personnalisés et grammaires de plugin → **J12** (code natif ou panneau qui s'exécute) ;
  associations de langue, thèmes d'icônes et modèles de fichiers → J9d.
- l. 518 éditeur externe → J9b ; Remote-SSH → **J11**.
- l. 519 `orca file open|diff` → J9a (`file open`) ; `file diff` est en J8b.
- l. 520 paquets de langue et correcteur orthographique → **J14** (gpui-base a le trait `SpellChecker` sans
  dictionnaire ; l'interface reste en français avant la sortie, architecture §18).
- l. 521 export HTML → PDF → **J12** (moteur web).
- l. 522 copier le chemin → J9c ; copie entre hôtes → **J11**.

**T3Code : outils de workspace** :
- l. 526 hôtes d'appareils par SSH, pools Simlock, simulateurs diffusés → **J12** (émulateur) et **J11** (hôtes).
- l. 527 Nyris navigateur par défaut → **J12**.
- l. 528 enregistrements du navigateur d'aperçu, gabarits de fenêtre → **J12**.
- l. 529 SnapShot (capture de fenêtre et texte d'accessibilité, KDE et Hyprland) → **J12** (computer use) ; les aides
  KDE et Hyprland → **J12** avec SnapShot (le propriétaire est sous macOS : elles passent après les aides macOS).
- l. 530 visionneuses EPUB, audio, vidéo, HTML → **J12** (vue web), EPUB compris.

**Reports entrants** (hors des lignes de J9) :
- **J4 §8** : sorte d'onglet éditeur → J9b ; ⌘⇧T → J9b ; Quick Open ⌘P → J9c ; fichiers dans ⌘J → J9c ;
  explorateur dans la barre de droite → J9c ; blame dans la barre d'état → J9b ; groupes d'onglets côte à côte →
  J9c (§5.7, J4 décision 2).
- **J5 §2, §5.7, §8** : blame → J9b ; explorateur → J9c ; détection et choix d'encodage → J9a, J9b ; UTF-16 dans le diff
  → J9a ; autres langues → J9b ; tampon non enregistré, bloquant du nettoyage → J9b ; ouvrir dans l'éditeur interne
  (Alt-Entrée de Modifications, aujourd'hui l'éditeur du système) → J9b. Rebase interactif et indexation par ligne
  (« backlog après J9 ») → **J14** : ils demandent un éditeur de listes que J9 ne fait pas.
- **J7** : inventaire de `ChatMentionSearch` → J9a le partage.
- **J8 §5.5, §5.12** : `nyris file open`, `--mode edit|both` → J9a ; `iconThemes`, `newFiles` → J9d ;
  `syntaxes` en associations → J9d, en grammaires neuves → **J12** ; `customEditors` → **J12**.

### Écarts relevés dans les specs précédentes (à corriger dans leurs plans, non touchés ici)

- **J5 §3 et §5.7** refusent `encoding_rs` comme « crate nouveau » ; il est déjà dans `Cargo.lock` (via
  `rust-i18n-support`) et J9 le prend (§3, §5.3). La table de 32 entrées de J5b peut rester.
- **J5 §5.7** promet « affichage du texte en J9 » pour l'UTF-16 dans le diff : tenu par J9a, qui touche donc le code de
  J5b (`diff.rs`).
- **Faits du lancement de J9** : les crates `tree-sitter*` ne sont pas encore dans `Cargo.lock` de `j3-projets` ; ils
  arrivent avec la tâche 6 de J5b.
- **J3d** pose `ignore` dans le démon avec un parcours sûr dans `projects/scan.rs` ; J9a le sort dans un module
  partagé (liste, recherche, inventaire), sans changer son comportement.
- **J7d** nomme l'inventaire de fichiers à l'intérieur de `ChatMentionSearch` ; J9a le sort dans `FileList`. Si le plan
  J7d est déjà construit, J9a déplace la fonction sans changer son résultat.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **l'éditeur est l'`Editor` de gpui-base (Apache-2.0), ni Monaco ni éditeur maison** — pourquoi : natif,
   déjà dans l'arbre, couvre « lire, relire, retoucher ». *Coût* : Vim et minimap à bâtir en J14, schémas JSON en J12.
2. Décision : **tout accès aux fichiers passe par le démon (`files.v1`)** — pourquoi : architecture §4, J11 et mobile
   sans changement, une seule garde. *Coût* : fichiers bornés à 10 Mio ; une requête par lecture.
3. Décision : **écriture : voisin puis `rename`, base relue juste avant, `changed_on_disk` sinon ; écraser est un geste
   à part** — pourquoi : les agents écrivent les mêmes fichiers. *Coût* : un bandeau de plus quand un agent touche un
   fichier modifié.
4. Décision : **enregistrement automatique inactif par défaut (Orca), brouillons gardés par le démon, brouillon =
   bloquant du nettoyage ; un fichier de secrets (`.env*`, `*.pem`, `*.key`, `id_*`, `*.p12`, `credentials*`,
   `*.secret*`) n'a jamais de brouillon : tampon en mémoire de l'app, bloquant signalé au démon sans le texte, perdu
   à la fermeture après « Modifications non enregistrées »** — pourquoi : rien ne se perd sans avertissement, aucun
   secret n'est copié dans la base de Nyris. *Coût* : du texte de fichier ordinaire dans la base (même protection que
   les instantanés de terminal) ; une modification de `.env` perdue si l'app plante.
5. Décision : **pas de LSP en J9, en J14** — pourquoi : J9 reste « lire, relire, retoucher » ; crochets de gpui-base
   prêts. *Coût* : pas d'aller-à-la-définition ni de complétion avant J14.
6. Décision : **aucun crate absent de `Cargo.lock`, sauf les grammaires tree-sitter (décision 8) ; crates déjà dans
   `Cargo.lock` autorisés en dépendance directe (`encoding_rs`, `globset`, `similar` ;
   `ignore` et `regex` sont déjà dans le démon)** — pourquoi : rien de nouveau n'entre dans l'arbre. *Coût* : contredit la lecture de J5, qui
   comptait `encoding_rs` comme nouveau.
7. Décision : **encodages : BOM, UTF-8, sinon windows-1252 supposé ; choix manuel parmi ceux d'`encoding_rs` ;
   enregistrement dans l'encodage du fichier ; pas d'enregistrement automatique hors UTF-8** — pourquoi : jamais de
   conversion non demandée. *Coût* : un fichier en Shift_JIS s'ouvre mal jusqu'au choix manuel.
8. Décision : **les 35 grammaires de gpui-kit, une feature par langue, exception nommée à la règle des crates, chacune
   admise après le contrôle de licence de J5b** — pourquoi : un worktree par tâche touche bien plus de 13 langues.
   *Coût* : compilation C plus longue à la première construction, binaire plus gros, ~22 crates neufs dans
   `Cargo.lock`.
9. Décision : **recherche et inventaire dans le démon (`ignore` par le parcours sûr de J3d, `regex`, `git ls-files`),
   un inventaire partagé avec J7d, pas de ripgrep livré** — pourquoi : rien à livrer, même liste partout, et aucun
   `.gitignore` piégé ne bloque le démon. *Coût* : plus lent que `rg` sur un
   dépôt géant.
10. Décision : **surveillance des seuls fichiers ouverts et dossiers dépliés, jamais récursive** — pourquoi : limite
    d'inotify, `node_modules`. *Coût* : un fichier créé dans un dossier replié n'apparaît qu'au dépliage.
11. Décision : **corbeille de Nyris dans `<NYRIS_HOME>/trash`, purge à 7 jours** — pourquoi : même règle sur les trois
    OS, toujours un retour. *Coût* : les fichiers supprimés ne sont pas dans la corbeille du système.
12. Décision : **lire à travers un lien est permis ; écrire à travers un lien qui sort de l'espace demande une
    confirmation de l'app, jamais de la CLI** — pourquoi : un dépôt peut poser un lien vers un fichier de
    l'utilisateur. *Coût* : une question pour un lien voulu vers l'extérieur.
13. Décision : **formateur : commande stdin → stdout dans les réglages du projet, jamais dans `nyris.yaml`, inactif par
    défaut** — pourquoi : forme d'Orca, aucune commande du dépôt lancée sans confiance. *Coût* : à configurer par
    projet.
14. Décision : **onglets d'aperçu actifs, ⌘⇧T en mémoire (20 par espace) ; groupes d'onglets côte à côte en J9c,
    document `"v": 3` seulement à partir de deux groupes** — pourquoi : habitudes d'Orca ; J4 décision 2 promet les
    groupes en J9. *Coût* : un espace à plusieurs groupes est en lecture seule pour une app J4 à J8 ; pile perdue au
    redémarrage.
15. Décision : **mode Modifications vers le diff de J5b, marques de lignes par `similar` contre l'index** — pourquoi :
    réutilise J5b ; relire est le premier usage. *Coût* : un calcul de diff dans l'app à chaque pause de frappe.
16. Décision : **blame par `git blame --porcelain --contents -`, élément de barre d'état, en ligne inactif par défaut**
    — pourquoi : Orca ; un tampon modifié a un blame juste. *Coût* : un `git` par fichier et par changement de `HEAD`.
17. Décision : **Markdown en Aperçu par défaut, Source sur ⌘E, Côte à côte ; notes de revue de J5b sur l'aperçu ;
    WYSIWYG en J14** — pourquoi : le propriétaire relit des specs d'agent. *Coût* : pas de tableaux à la souris ni de
    menu `/` avant J14.
18. Décision : **notes du terminal flottant en feuilles `editor` dans `<NYRIS_HOME>/notes`, enregistrées
    automatiquement** — pourquoi : le flottant n'a pas de barre (J4). *Coût* : pas d'onglets de notes dans le flottant.
19. Décision : **CSV et TSV en tableau modifiable par une analyse maison, lecture seule au-delà de 1 Mio** — pourquoi :
    aucun crate CSV dans `Cargo.lock`. *Coût* : une fonction à tenir (RFC 4180).
20. Décision : **chemins du terminal soulignés seulement s'ils existent** — pourquoi : pas de lien mort. *Coût* : un
    `FileStat` au survol.
21. Décision : **éditeurs externes cherchés dans le `PATH` de connexion par le démon, VS Code par défaut** — pourquoi :
    liste d'Orca ; le démon a l'environnement de J2. *Coût* : une application sans commande dans le `PATH` n'apparaît
    pas.
22. Décision : **raccourcis du contexte `Editor` en `ctrl-` sous Linux et Windows** — pourquoi : pas de terminal à
    ménager dans un éditeur. *Coût* : deux familles de raccourcis selon le contexte.
23. Décision : **plugins : `iconThemes`, `languages` (vers une grammaire livrée), `newFiles` en J9 ; grammaires neuves
    et éditeurs personnalisés en J12** — pourquoi : une grammaire est du code natif. *Coût* : un langage sans grammaire
    livrée reste sans couleur jusqu'à J12.
24. Décision : **une seule migration pour J9, posée par J9a ; numéros à la suite de J8e** — pourquoi : plans
    parallèles ; plans J8 pas écrits. *Coût* : tables créées avant leur plan.
25. Décision : **découpage J9a → (J9b ∥ J9c) → J9d, 45 tâches** — pourquoi : le socle de fichiers sert tout le reste ;
    éditeur et explorateur (avec les groupes) ne se touchent qu'au clavier, à la barre d'état et à la barre d'onglets ; Markdown, CSV et plugins s'appuient sur
    l'éditeur fini. *Coût* : J9d attend les deux plans parallèles.
26. Décision : **reports, rien d'abandonné** : HTML, Mermaid, PDF, audio, vidéo, EPUB, Jupyter, HEIC, schémas JSON,
    export PDF, grammaires et éditeurs de plugin, navigateur par défaut, SnapShot et ses aides KDE et Hyprland en J12 ;
    Remote-SSH, routage WSL, copie entre hôtes en J11 ; LSP, WYSIWYG, Vim, minimap, remplacer dans tous les fichiers,
    rebase interactif, indexation par ligne, correcteur et langues en J14 — pourquoi : chacun dépend de son jalon ou
    dépasse « lire, relire, retoucher » (§8) ; la v1 sort complète. *Coût* : ces lignes attendent.
