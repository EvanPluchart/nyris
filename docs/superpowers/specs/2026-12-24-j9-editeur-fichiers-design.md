# J9 — Éditeur et fichiers : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§1 non-objectif « un éditeur de code
complet type VS Code : l'éditeur sert à lire, relire et retoucher (J9), pas à remplacer un IDE » ; §4 démon
propriétaire de l'état, app client mince ; §6 trames de 16 Mio). Specs voisines, pour leurs reports vers J9 :
Relu par la vérification du constructeur (`.superpowers/sdd/j9-spec-builder-check.md`) : ses 17 réponses sont
adoptées par le coordinateur et écrites ici en décisions, ses erreurs de fait corrigées.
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
- le texte d'un fichier de secrets (liste du §5.6) copié dans la base du démon par un brouillon ;
- un lien ou une image d'un aperçu Markdown qui lance un schéma d'application ou charge une ressource distante ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Ils **suivent ceux de J8 (J8e)** et sont arrêtés par J9a à son contrat.
- **Protocole additif**, un fichier neuf importé par `daemon.proto` : `proto/nyris/v1/files.proto`. Trois capacités de démon, plus la capacité de client `files.write_outside` (§5.2) :
  `files.v1` (J9a : fichiers, inventaire, Quick Open, recherche, éditeurs externes), `editor.v1` (J9b : brouillons,
  blame, formateur) et `layout.groups.v1` (J9c : disposition de niveau 3, §5.7). Sans elles, l'app masque l'explorateur, Quick Open, la recherche et n'ouvre pas d'onglet éditeur ; la CLI
  refuse `file open` avec la phrase de J8a.
- **Dépendances.** Décision : **aucun crate absent de `Cargo.lock`, sauf l'exception nommée des grammaires ; J9 peut prendre en dépendance directe un crate
  déjà dans `Cargo.lock`, à la même version** (précédent : `notify` de `nyris-app`, « déjà dans l'arbre via gpui-kit,
  même version ») — pourquoi : rien de nouveau n'est téléchargé ni audité, et la licence est déjà dans l'arbre. Ceux
  qu'utilise J9, tous MIT ou MIT/Apache :
  - `encoding_rs` 0.8.44 (aujourd'hui tiré par `rust-i18n-support`) et `globset` 0.4.22, dans le démon ; `regex` y est
    déjà, et `ignore` 0.4.35 y entre avec J3d (`projects/scan.rs`, branche `j3d-organisation`) ;
  - `similar` 2.7.0 (tiré par `gpui-component`) et `regex` (tiré par gpui), dans l'app ;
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
| **`Editor` / `EditorState` de gpui-base** (décision) | natif, Apache-2.0 : rope (`ropey`), repli, retour à la ligne, recherche et remplacement (casse et mot entier), sélections multiples (`AddCursorAbove`/`Below`, `add_selection`), saisie IME, AccessKit, espaces visibles, lecture seule, guides d'indentation, décorations de marge et de règle, diagnostics, coloration tree-sitter, crochets de fournisseurs LSP | pas d'« occurrence suivante » (⌘D), pas d'aller à la ligne, pas d'expressions régulières dans la recherche : J9d les écrit (§5.6) ; pas de mode Vim, de minimap ni de schémas JSON |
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
| **`ignore` et `regex` dans le démon** (décision) | déjà dans le démon (J3d, `regex`) ; `ignore` est la marche de ripgrep ; les aides sûres de J3d existent | moins rapide que `rg` sur un énorme dépôt |

Décision : **recherche dans le démon par `regex`, sur l'inventaire git dans un espace git et sur un parcours neuf
(`ignore`) dans un espace dossier** (§5.2) — pourquoi : aucun binaire à livrer, aucun crate nouveau ; Quick Open et
⌘⇧F voient le même ensemble ; un worktree de tâche se fouille en moins d'une seconde (§5.21).

## 5. Conception

### 5.1 Vocabulaire

- **Fichier d'espace** : un chemin relatif à la racine d'un espace (`FileRef { workspace_id, path }`). **Note** : un
  fichier Markdown de `<NYRIS_HOME>/notes` (§5.12). **Fichier libre** : un chemin absolu hors de tout espace.
- **Tampon** : le texte d'un fichier ouvert dans l'app, un seul par fichier réel (§5.6). **Base** : l'empreinte SHA-256 et la taille du fichier à sa
  dernière lecture ou écriture par l'onglet. **Brouillon** : le texte d'un tampon modifié, gardé par le démon.
- **Onglet d'aperçu** : onglet ouvert d'un simple clic, remplacé par le prochain simple clic tant qu'on n'y a pas
  touché.

### 5.2 Socle de fichiers dans le démon (l. 512, J11)

- **Adresse et garde.** Chaque requête porte `FileRef`. Décision : **le chemin relatif n'est accepté que s'il est fait
  de composants `Component::Normal` ; tout le reste est refusé (`path_invalid`) : racine, préfixe de lecteur
  (`C:foo`, qui n'est pas absolu sous Windows mais remplace la racine dans `join`), `..`, `.`, composant vide ; sous
  Windows aussi un `:` dans un composant (flux alternatifs) et les noms réservés (`CON`, `PRN`, `AUX`, `NUL`,
  `COM1`–`COM9`, `LPT1`–`LPT9`, avec ou sans extension)** — pourquoi : une garde par liste de refus laisse passer ce
  qu'on n'a pas prévu ; une garde par liste d'acceptation ne le fait pas. Le démon résout ensuite la racine de
  l'espace, puis le chemin.
- **Écrire hors de l'espace.** Décision : **lire à travers un lien est permis ; écrire, créer, renommer ou supprimer à
  travers un lien dont la cible sort de l'espace est refusé (`outside_workspace`) sauf avec `allow_outside` ; le démon
  n'accepte `allow_outside` que d'un client qui a déclaré la capacité `files.write_outside`, que seule l'app locale
  déclare, après la confirmation « Ce fichier est un lien vers <cible>, hors de l'espace. Modifier la cible ? » ; un
  client distant (J11), mobile ou la CLI ne la déclare jamais et le démon la refuse sur une connexion distante** —
  pourquoi : un dépôt peut poser un lien vers un fichier de l'utilisateur ; le lire est un geste de l'humain, l'écrire
  doit l'être aussi. C'est une garde d'interface, pas une frontière de sécurité : un processus local du même
  utilisateur peut se déclarer l'app, mais il peut aussi écrire le fichier lui-même.
- **Lire** (`FileRead { ref, max_bytes, encoding?, raw }`) : ouverture `O_NONBLOCK`, `is_file()` vérifié sur le descripteur,
  sinon `not_regular_file` (une FIFO ou un périphérique posé par un dépôt ne bloque jamais le démon, leçon de J3d) ;
  10 Mio au plus (Orca `git-show-max-bytes`, comme J5b), compté **deux fois** : sur les octets lus et sur le texte
  UTF-8 décodé envoyé à l'app (10 Mio de windows-1252 à octets hauts deviennent jusqu'à 30 Mio d'UTF-8, et la trame
  du protocole s'arrête à 16 Mio, architecture §6) ; au-delà `too_large` avec la taille. Le BOM est cherché **avant** le test du binaire (sinon tout UTF-16 est binaire,
  ordre de J5b) ; binaire si un NUL dans les 8 192 premiers octets (règle de J5b). Rend le texte décodé (§5.3),
  l'encodage, `bom`, `had_errors`, les fins de ligne (`lf`, `crlf`, `mixed`, `none`), la base, le mode, `read_only`, le
  chemin à la casse du disque et le fait qu'un lien sort de l'espace. Décision : **`raw: true` rend les octets
  (`bytes`), sans décodage ni test de binaire, 10 Mio au plus, même garde** — pourquoi : la visionneuse d'images et les
  images de l'aperçu Markdown n'ont pas d'autre moyen d'obtenir leurs octets ; `GitBlobGet` de J5b ne sert qu'à un
  dépôt git et ne suit pas le dernier lien.
- **Fichier lançable.** `FileStat` et `FileRead` rendent `launchable` : bit exécutable, ou extension `.app`,
  `.command`, `.terminal`, `.workflow`, `.exe`, `.bat`, `.cmd`, `.lnk`, `.desktop`. Décision : **« Ouvrir avec le
  système » sur un fichier lançable demande « Ce fichier est un programme. L'ouvrir l'exécute. »** — pourquoi :
  `open_with_system` lancerait du code venu du dépôt d'un seul clic.
- **Écrire** (`FileWrite { ref, text, encoding, bom, eol, final_newline, expected_base?, create_only, allow_outside,
  overwrite_read_only }`, texte de 10 Mio au plus, comme la lecture) :
  - **Fins de ligne.** Décision : **l'app envoie son tampon tel quel ; le démon applique `eol` à l'écriture : `crlf`
    → tout `\n` seul devient `\r\n` ; `lf` → `\r\n` devient `\n` ; `none` → la règle de l'OS ; `mixed` → écrit tel
    quel, les lignes neuves en LF** — pourquoi : gpui-base insère toujours `"\n"` (`InputBaseState::enter`) et un
    collage garde les fins du presse-papiers ; sans cette étape, un fichier CRLF qu'on touche devient `mixed` sans
    qu'on l'ait demandé. C'est la règle de VS Code (une fin de ligne par fichier), sans convertir un fichier mixte.
  - **Où écrire.** Décision : **le démon résout la cible (lien suivi, garde de l'espace appliquée à la cible) et crée
    le voisin `.<nom>.nyris-tmp-<ts>` à côté de la cible, en `O_CREAT | O_EXCL | O_NOFOLLOW`, mode copié, puis
    `rename` ; il écrit sur place (`O_TRUNC`) quand la cible a plus d'un lien physique, un autre propriétaire, ou un
    dossier sans droit d'écriture** — pourquoi : un `rename` sur un lien interne (`CLAUDE.md -> AGENTS.md`) remplacerait
    le lien par un fichier et `AGENTS.md` ne bougerait plus ; un `rename` casse les liens physiques ; `chown` est
    impossible sans être root. Sur place, une coupure en pleine écriture peut laisser un fichier tronqué : c'est le prix
    de ces cas rares.
  - **Fichier sans droit d'écriture.** Décision : **nouveau code `read_only` ; l'app propose « Écraser », confirmé, qui
    renvoie `overwrite_read_only` ; le démon garde alors le mode d'origine** — pourquoi : un 0444 dans un dossier
    inscriptible serait sinon remplacé sans question ; VS Code demande aussi.
  - **Contrôle de base.** Décision : **juste avant le `rename` (ou l'écriture sur place), le démon compare d'abord
    taille, `mtime` et inode avec ceux de la base, puis l'empreinte SHA-256 ; une différence refuse (`changed_on_disk`,
    avec la nouvelle base) ; la garde n'est pas atomique : une écriture d'un autre processus entre ce contrôle et le
    `rename` passe inaperçue, et la surveillance la rapporte ensuite comme un changement externe** — pourquoi : c'est
    la seule garde qui tient quand un agent écrit le même fichier, et POSIX n'a pas de `rename` conditionnel ; la
    fenêtre restante est de l'ordre de la microseconde. Une écriture du démon est notée (chemin,
  base, 3 s) pour que la surveillance ne la rapporte pas comme externe (Orca : `editor-self-write-registry.ts`,
  750 ms en local, 3 s à distance ; Nyris prend 3 s partout).
- **Lister un dossier** (`DirList { ref, show_ignored }`) : entrées triées (dossiers d'abord, ordre naturel), 5 000 par
  page et 100 000 au plus (Orca : `FILE_READ_DIR_MAX_PAGE_ENTRIES`, `DIRECTORY_LISTING_MAX_ENTRIES`) ; ignorés selon
  `.gitignore`, rendus avec `ignored` (l'explorateur les montre atténués, §5.9) ; liens suivis pour l'affichage,
  boucles coupées.
- **Parcours.** `scan::walk_until` de J3d cherche des dépôts, pas des fichiers : racine seule si c'est un dépôt,
  dossiers seulement, profondeur 4, dossiers cachés et `node_modules`, `dist`, `build`, `vendor` écartés, 100 dépôts
  et 10 s au plus, séquentiel. Décision : **J9 ne partage que ses aides : `open_regular`, la lecture des `.gitignore`
  (`symlink_metadata().is_file()`, `O_NONBLOCK | O_NOFOLLOW`, 256 Kio au plus), `Walked::ignored` (appliqué aussi aux
  fichiers) et le motif échéance et arrêt ; J9 écrit un parcours de fichiers neuf, `ignore` sans ses filtres
  standard, règles appliquées dans `filter_entry`, sans plafond de profondeur, fichiers cachés compris sauf `.git`,
  dossiers de la liste `SKIPPED` de J3d sautés, jamais sous la barrière d'écriture ; le cache des règles `.gitignore` est sous
  `RwLock` pour les 3 fils de la recherche** — pourquoi : laissé seul, `ignore` ouvre chaque `.gitignore` sans
  précaution, et une FIFO ou un lien vers `/dev/zero` posés par un dépôt bloquent ou font lire sans fin (revue de
  sécurité de J3d T2) ; la marche de J3d ne peut pas lister des fichiers sans changer ce qu'elle fait pour J3d. Dans un
  espace git, aucune marche : l'inventaire `git ls-files` sert (ci-dessous).
- **Surveiller** (`FileWatch { refs }`, `FileUnwatch`). Décision : **`notify` (déjà dans le démon) surveille le
  dossier parent d'un fichier ouvert, sans récursion, et filtre ses événements par nom ; un dossier déplié est
  surveillé lui-même ; un même dossier n'a qu'une surveillance ; les `FileWatch` sont regroupés en un seul ajout de
  chemins par tranche de 100 ms** — pourquoi : un agent écrit par remplacement atomique, l'inode change et une
  surveillance inotify posée sur le fichier meurt avec l'ancien ; sous macOS, `notify` relance son flux FSEvents à
  chaque ajout de chemin. Événements regroupés 100 ms ; `FilesChanged { workspace_id, changes: [{ path,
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
- **Inventaire et Quick Open.** L'inventaire d'un espace : `git ls-files -co --exclude-standard -z` pour un espace
  git (ignorés de git respectés, `.git/info/exclude` et `core.excludesFile` compris), parcours neuf pour un espace
  dossier. Décision : **l'inventaire vit dans le démon et ne traverse jamais le protocole ; Quick Open envoie
  `FileSearch { workspace_id, query, limit, recent }`, servi par `mentions::search` de J7d généralisé (les récents
  envoyés par l'app passent en tête) ; borne de J7d, 200 000 chemins, `truncated` au-delà avec « Dépôt trop gros :
  ⌘⇧F cherche partout » ; reconstruction paresseuse après `GitChanged` ou `FilesChanged`, jamais un `git ls-files` par
  événement** — pourquoi : une seule copie (celle de `ChatMentionSearch`), et 64 Mio de chemins (borne d'Orca) ne
  tiennent pas dans une trame de 16 Mio ; Orca lève aussi une erreur de capacité.
- **Fichiers libres** : lus par le même chemin avec `FileRef { absolute }` ; ouverts en lecture seule, « Modifier »
  pose `allow_outside` après confirmation (capacité `files.write_outside`). La CLI peut les ouvrir (§5.14), jamais les écrire.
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
- **BOM et UTF-16.** `encoding_rs` n'écrit jamais de BOM, et son `encode()` passe par `output_encoding()`, qui rend
  UTF-8 pour UTF-16LE, UTF-16BE et `replacement` : « Enregistrer en UTF-16 » écrirait de l'UTF-8 en silence. Décision :
  **un champ `bom` dans `FileContent`, `FileWrite` et `editor_drafts`, gardé tel que lu ; l'UTF-16 est encodé à la
  main (`str::encode_utf16`, `to_le_bytes` ou `to_be_bytes`, BOM en tête) ; les autres encodages passent par
  `Encoder::encode_from_utf8_without_replacement`, qui s'arrête au premier caractère non codable** — pourquoi : un
  CSV d'Excel en UTF-8 avec BOM ne doit pas le perdre (J9d en lit), et un caractère non codable ne doit jamais devenir
  la référence HTML `&#NNNN;` que `encode()` écrit à sa place.
- **Enregistrer** dans l'encodage du fichier ; un caractère qu'il ne peut pas coder refuse l'écriture
  (`unmappable_character`, ligne et colonne tirées de la position rendue par l'encodeur) avec « Enregistrer en UTF-8 »
  à côté.
- **Octets invalides.** Décision : **un décodage avec erreurs (`had_errors`, octets remplacés par U+FFFD) ouvre l'onglet
  en lecture seule (`set_readonly`) avec le bandeau « Octets invalides pour <encodage> : lecture seule » et « Rouvrir
  avec l'encodage… »** — pourquoi : enregistrer écrirait les U+FFFD et perdrait les octets d'origine. Décision : **l'enregistrement
  automatique est suspendu pour un fichier non UTF-8, avec une seule notice ; ⌘S l'enregistre dans son encodage**
  (Orca : `editor-non-utf8-autosave-pause.ts`, mais Orca réécrit en UTF-8) — pourquoi : un fichier ne change jamais
  d'encodage sans qu'on l'ait demandé.
- **UTF-16 dans le diff** : le diff de J5b décode désormais l'UTF-16 par la même fonction au lieu de « Fichier UTF-16 :
  affichage du texte en J9 ».

### 5.4 Fins de ligne, ligne finale, formateur (l. 506, 507)

- **Fins de ligne** : gardées telles que lues, par la conversion du démon à l'écriture (§5.2) ; un fichier `mixed`
  garde ses fins, ligne par ligne, ses lignes neuves en LF, et la barre d'état l'affiche « Mixtes ». Un fichier neuf ou sans fin de ligne prend LF sous macOS et Linux, CRLF sous Windows (règle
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
  Décision : **dans un dépôt au bandeau « Dépôt non approuvé » (J5), aucun formatage, ni à l'enregistrement ni à la
  main ; l'élément le dit, comme pour le blame (§5.8)** — pourquoi : la commande est de l'utilisateur, mais elle
  exécute le code du dépôt (`npx prettier` résout le `node_modules/.bin` du dépôt ; prettier et eslint chargent sa
  configuration et ses plugins).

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
  du fichier, avec le dossier parent quand deux onglets ont le même nom. Décision : **`cursor` et `scroll` ne sont
  écrits dans la disposition qu'au changement d'onglet, à la fermeture et au départ de l'app** — pourquoi : chaque
  écriture réécrit le document et le diffuse à tous les clients.
- **Un tampon par fichier réel.** Décision : **une seule entité `EditorState` par fichier, partagée par toutes les
  feuilles de l'app (groupes, notes du flottant, Côte à côte), chaque feuille gardant son curseur et son défilement ;
  la clé est le chemin à la casse du disque rendu par le démon (`FileStat`, `FileRead`) ; un fichier libre a la clé
  `absolute` ; renommer en ne changeant que la casse est permis (pas `already_exists`)** — pourquoi : le modèle de
  VS Code ; deux tampons indépendants du même fichier s'écraseraient dans le même brouillon, et sur APFS
  `readme.md` cliqué dans le terminal et `README.md` de l'explorateur ouvriraient deux onglets du même fichier.
- **Moteur** : `EditorState` de gpui-base en mode code : numéros de ligne, repli, guides d'indentation, crochets
  fermés seuls, indentation intelligente, retour à la ligne (`editor.wordWrap`, actif par défaut ; palette et menu ⋯
  de l'onglet, Alt+Z sous Linux et Windows), espaces visibles sur demande, saisie IME, sélections multiples
  (`AddCursorAbove`/`Below`), recherche et remplacement dans le fichier (⌘F, ⌘⌥F ; casse et mot entier). Police : celle
  du terminal tant que `editor.fontFamily` est vide (Orca).
- **Ce que gpui-base n'a pas, écrit par J9** (décision, une tâche chacun en J9d) — pourquoi : ce sont des gestes de
  tous les jours pour retoucher, et Orca (Monaco) les a :
  - « Occurrence suivante en sélection » (⌘D) : sur `add_selection` et la recherche de gpui-base ;
  - « Aller à la ligne » (⌃G) : un champ `ligne[:colonne]` dans une petite surcouche, puis curseur et défilement ;
  - expressions régulières dans la recherche du fichier : `regex` (déjà dans `Cargo.lock`) côté app, bouton `.*` dans
    la barre de recherche, remplacement avec `$1`.
  Avant J9d, ces gestes n'existent pas : l'app ne les annonce ni dans la palette ni dans les menus.
- **`.editorconfig`** (lu par le démon) : `indent_style`, `indent_size`, `tab_width` appliqués. Décision :
  **`end_of_line` ne vaut que pour un fichier neuf ou sans fin de ligne ; `insert_final_newline` est appliqué à
  l'enregistrement ; `charset` et `trim_trailing_whitespace` sont ignorés en J9 (→ J14) ; les motifs d'editorconfig
  (`{1..3}`, `*` sans `/` valable dans tout dossier) sont traduits vers `globset` par une fonction testée** — pourquoi :
  appliquer `end_of_line` à un fichier existant le convertirait sans demande ; `insert_final_newline`, le dépôt le
  demande (extension EditorConfig de VS Code) ; les deux syntaxes de motifs diffèrent.
- **Enregistrer** : ⌘S, « Tout enregistrer » (⌘⌥S). Décision : **enregistrement automatique inactif par défaut, comme
  Orca (`editorAutoSave: false`) ; activé, il enregistre 1 s après la dernière frappe (250 ms à 10 s) et à la perte
  du focus** — pourquoi : les agents écrivent les mêmes fichiers ; un enregistrement voulu est plus sûr qu'un
  enregistrement qui part pendant qu'on hésite, et les brouillons (plus bas) gardent le texte sans enregistrer.
- **Conflit avec le disque.** Un onglet **propre** se recharge seul quand `FilesChanged` annonce une autre base.
  Décision : **recharger applique un diff `similar` entre l'ancien et le nouveau texte par `EditorState::apply_lsp_edits`
  (Erratum (pré-vol J9/J10) : `replace_text_in_ranges` est `pub(crate)` dans gpui-base 1.0.0), jamais `set_value`** — pourquoi : `set_value` remet la sélection à 0..0, ramène le défilement en haut et vide
  l'annulation ; par le diff, curseur, défilement et ⌘Z restent. Un onglet **modifié** affiche le bandeau « Modifié
  sur le disque » avec « Comparer », « Recharger » (perd les modifications, confirmé), « Garder les miennes »
  (prend la nouvelle base sans recharger) et « Écraser » (confirmé). Un enregistrement refusé par `changed_on_disk`
  ouvre le même bandeau. Fichier supprimé : « Supprimé sur le disque » avec « Recréer » et « Fermer ». Décision :
  **l'écrasement est toujours un geste distinct, jamais un effet de ⌘S** — pourquoi : anti-objectif ; c'est la règle
  d'Orca (« explicitly overwrite the disk version »). Décision : **« Comparer » ouvre une vue locale : un patch
  `similar::TextDiff::unified_diff` entre le disque et le tampon, lu par `DiffFile::parse_with` de J5b et montré par
  la vue `diff` de gpui-component, sans `DiffSource` git** — pourquoi : `DiffFile` ne se construit que depuis un patch,
  et l'onglet `DiffTab` de J5b est piloté par une source git qui ne connaît pas le tampon.
- **Brouillons.** Décision : **un tampon modifié est confié au démon (`EditorDraftSet`, 1 s après la dernière
  frappe), restauré à la réouverture de l'onglet avec le bandeau de conflit si la base a changé entre-temps, et effacé
  à l'enregistrement ou à l'abandon ; un brouillon compte comme « tampon d'éditeur non enregistré », bloquant du
  nettoyage de J5e** — pourquoi : fermer l'app ou la voir planter ne perd rien (anti-objectif) ; le nettoyage tourne
  dans le démon, qui sait quels espaces ont un tampon non enregistré par les brouillons, plus le compteur sans texte
  que l'app lui envoie pour les fichiers de secrets (ci-dessous). Brouillon de
  10 Mio de texte UTF-8 au plus, comme la lecture et l'écriture (même borne pour `EditorDraftSet`) ; un brouillon
  n'est renvoyé que si le tampon a changé depuis le dernier envoi.
- **Fichiers de secrets.** Décision : **un fichier dont le nom correspond à l'un de ces motifs (insensibles à la
  casse) : `.env`, `.env.*`, `.dev.vars`, `*.pem`, `*.key`, `*.p12`, `*.ppk`, `*.jks`, `*.keystore`, `*.kdbx`,
  `id_rsa*`, `id_dsa*`, `id_ecdsa*`, `id_ed25519*`, `credentials` (sans extension, ou `.json`, `.yml`, `.yaml`),
  `.git-credentials`, `.netrc`, `.npmrc`, `.pgpass`, `*.tfvars`, `*.tfstate`, `secrets.*`, `*.secret*` ; n'a jamais de brouillon dans le démon : son tampon modifié reste dans la mémoire de l'app ; l'app signale au démon, sans le texte, qu'un tampon non
  enregistré existe dans l'espace (`EditorBuffersDirty { workspace_id, count }`, tenu en mémoire par le démon et
  effacé à la déconnexion de l'app), ce qui bloque le nettoyage de J5e tant que l'app tourne ; quitter avec un tel
  tampon demande « Modifications non enregistrées : <fichier> sera perdu » (« Enregistrer », « Quitter sans
  enregistrer », « Annuler »)** — pourquoi : aucun secret ne doit être copié dans la base de Nyris ; le démon refuse
  aussi `EditorDraftSet` sur ces noms (`draft_refused_secret`), au cas où une app plus ancienne l'enverrait. Le motif
  porte sur le nom du fichier. Décision : **`id_*` et `credentials*` sont resserrés aux noms ci-dessus** — pourquoi :
  `id_utils.py` ou `credentials.ts` perdraient leur brouillon pour rien.
- **Fermer un onglet modifié** : « Enregistrer », « Ne pas enregistrer », « Annuler » ; ⌘Q avec des onglets modifiés :
  rien à demander pour ceux qui ont un brouillon (« 3 fichiers non enregistrés seront rouverts ») ; la question
  ci-dessus pour un fichier de secrets. Décision : **à ⌘Q, l'app envoie tout de suite les `EditorDraftSet` en attente
  et attend leur accusé, comme le `flush` de J4a ; démon injoignable ou accusé absent après 2 s → la question
  « Modifications non enregistrées »** — pourquoi : un brouillon part 1 s après la dernière frappe ; sans cela, un ⌘Q
  dans cette seconde perd la fin de la saisie alors que le dialogue promet de la rouvrir.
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
  « 23 Mio : trop gros pour l'éditeur » avec « Ouvrir dans <éditeur externe> » et « Ouvrir avec le système » (confirmé
  si `launchable`, §5.2) ; image (png, jpeg, gif, webp, svg, bmp, tiff, ico, pnm, les formats de gpui) → visionneuse,
  octets par `FileRead { raw }` : ajusté à la largeur, zoom, dimensions et taille, fond en damier pour la
  transparence. Décision : **le zoom (⌘=, ⌘-, ⌘0, pincement) vit dans un contexte `ImageViewer`** — pourquoi : ⌘= et
  ⌘- sont `FontSizeIncrease`/`Decrease`, globaux (`defaults.rs`) ; le contexte le plus précis gagne.
- **Hors J9, avec leur jalon** (décision, §9) : mode Vim → **J14** (gpui-base n'en a pas ; Orca l'a par
  `monaco-vim`) ; minimap → **J14** (Orca inactive par défaut ; en attendant, la règle de vue de gpui-base,
  `OverviewRulerDecoration`, montre les résultats de recherche et les lignes changées) ; schémas JSON → **J12** (un
  validateur et, pour SchemaStore, la pile réseau de J12). JSON reçoit
  seulement les erreurs de syntaxe, tirées des nœuds `ERROR` de tree-sitter, en diagnostics.

### 5.7 Groupes d'onglets côte à côte (J4 §4, §5.2, §8 ; J4 décision 2)

- **Forme.** Décision : **comme J4 l'a prévu, un groupe est un nœud `{"tabs": […], "active": …, "mru": […]}` (la
  racine v2 sans `"v"`) placé dans un split ; la racine d'un document à plusieurs groupes est `{"v": 3, "tabs": [],
  "groups": <arbre de splits dont les feuilles sont des groupes>, "focused": <id de groupe>}` ; un document à un seul
  groupe reste écrit en v2** — pourquoi : J4a `layout::doc_version` ne lit `v` que sur un objet qui a `tabs`, tout le
  reste compte pour le niveau 1 ; sans `tabs` à la racine, la garde du démon (`doc_version(stored) > layout_level()`)
  laisserait un client J3 à J8 écraser le document. Avec `tabs`, une app J4 à J8 voit « version plus récente », en
  lecture seule, et non « illisible » ; garder la v2 tant qu'il n'y a qu'un groupe laisse ces apps écrire les espaces
  de tous les jours.
- **Capacité.** Décision : **capacité `layout.groups.v1`, niveau 3 ; le démon J9 apprend le niveau 3
  (`server.rs` : `layout_level`, `ClientCaps::forwards`) et n'envoie un document v3 qu'à un client qui l'a déclarée ;
  la CLI (`term new`, `add_tab`) écrit dans le groupe qui a le focus** — pourquoi : le démon ne connaît que les niveaux
  1 et 2 et refuserait l'écriture v3 de l'app (`layout_too_new`) ; la CLI écrit aussi la disposition. Ce que voit un
  client J4 à J8 (règles de J4a) : il lit le document v3 à la connexion (`LayoutGet`) et le montre en lecture seule
  avec « Ces onglets viennent d'une version plus récente de Nyris » ; les `LayoutChanged` suivants ne lui sont pas
  poussés (`forwards`) ; ses écritures sont refusées (`layout_too_new`).
- **Gestes.** « Scinder dans un nouveau groupe » (menu de l'onglet, palette, raccourcis au §5.19) ; glisser un onglet
  sur la barre d'un autre groupe l'y déplace, sur le bord d'un groupe crée un groupe à côté (zones de dépôt de J4b) ;
  « Déplacer vers le groupe suivant / précédent » (palette) ; ⌘⌥↑ et ⌘⌥↓ (`FocusNext`/`PrevPane`) passent aussi
  d'un groupe à l'autre ; ⌘⌥← et ⌘⌥→ restent « région » (J1). Fermer le dernier onglet d'un groupe ferme le groupe ; il reste toujours au moins un groupe.
- **Règles reprises de J4** par groupe : onglets épinglés, couleurs, `mru`, bornes (200 onglets par document, 64
  panneaux par onglet), arrachement vers une fenêtre (J4c). `reconcile` v3 accorde tous les groupes à la fois ; un
  terminal vivant absent de tous les groupes va dans le groupe qui a le focus. L'onglet d'aperçu (§5.6) est par groupe ;
  ⌘⇧T rouvre dans le groupe qui a le focus.
- Décision : **les groupes sont livrés par J9c, en une tâche qui touche l'app, `layout.rs` de `nyris-runtime`, le
  démon et la CLI** — pourquoi : J9c est le plan qui touche la disposition et le glisser (explorateur, barre
  d'onglets) ; J9b reste centré sur l'onglet éditeur.

### 5.8 Blame (J4 §8, J5 l. 216)

- **Calcul** : `GitBlame { ref, contents? }` → `git blame --porcelain` dans la file de lecture de J5, avec sa
  neutralisation ; pour un tampon modifié, `--contents -` reçoit le tampon sur stdin. Résultat gardé par (chemin,
  `HEAD`, empreinte du contenu) ; recalculé 500 ms après un enregistrement ou un changement de `HEAD`. La réponse
  `Blame` est groupée par bloc de lignes consécutives du même commit (une entrée par ligne dépasserait 16 Mio pour un
  très gros fichier).
- **Barre d'état** : élément « Blame » de la ligne du curseur : « Prénom Nom · il y a 3 jours · a1b2c3d » ; ligne non
  validée : « Pas encore validée » ; clic → le commit dans le graphe de J5c. Masquable comme tout élément (J4).
- **En ligne** : réglage `editor.inlineBlame`, inactif par défaut (Orca) ; texte atténué en fin de ligne courante.
- Dépôt non approuvé (J5 : bandeau « Dépôt non approuvé ») : pas de blame, l'élément le dit.

### 5.9 Explorateur, Quick Open, recherche (l. 510, 511, 513 ; J4 §8)

- **Explorateur** : panneau « Fichiers » de la barre de droite de J5 (⌘⇧E), arbre `Tree` de gpui-component, chargé par
  dossier (`DirList`) et tenu à jour par `FileWatch` des dossiers dépliés. Décision : **sélection simple en J9 (celle de
  `TreeState`), reprise par l'id de l'élément après chaque `set_items` ; sélection multiple → J14** — pourquoi :
  `set_items` remet la sélection à zéro à chaque rafraîchissement ; `TreeState` n'a qu'une sélection, et la ligne 510
  ne demande pas la sélection multiple. Les actions portent donc sur un élément.
  - Couleurs git de J5 (`GitStatusGet`) : non suivi, modifié, indexé, ignoré, en conflit, toujours avec une lettre (U,
    M, A, !, C), jamais la couleur seule.
  - Actions : Nouveau fichier, Nouveau dossier, Renommer (F2, Entrée sous macOS), Supprimer (corbeille, §5.2),
    Couper, Copier, Coller, Dupliquer, Montrer dans le Finder / l'Explorateur (`reveal_path`), Copier le chemin,
    Copier le chemin relatif (⌘⌥⇧C, Orca), Ouvrir dans l'éditeur externe, Ouvrir avec le système (confirmé si
    `launchable`), Chercher dans le
    dossier (⌘⇧F sur un dossier), Indexer et Abandonner (gestes de J5a).
  - Décision : **les ignorés sont montrés atténués par défaut, avec l'interrupteur « Masquer les ignorés » ; un gros
    dossier ignoré (`node_modules`, `target`) reste replié, donc non chargé** — pourquoi : Orca et VS Code font ainsi,
    et c'est l'habitude du propriétaire.
  - Filtre par nom au clavier : taper dans l'arbre ouvre un champ qui filtre les éléments chargés ; `Tree` ne l'a pas,
    J9c l'écrit (une tâche).
  - Suivre le fichier de l'onglet actif (réglage `explorer.autoReveal`, actif).
  - Glisser-déposer : depuis le Finder dans l'arbre → `copy_in` dans le dossier visé ; dans l'arbre → `move` ; un
    fichier glissé vers un terminal colle son chemin cité (règle de J2c1), vers un chat devient une mention (J7d), vers
    la barre d'onglets l'ouvre.
  - Icônes : jeu par défaut tiré de Lucide (dossier, code, texte, image, données, configuration, verrou) ; thèmes
    d'icônes de plugin (§5.13).
- **Quick Open** (⌘P, J4 §8) : palette de fichiers sur `FileSearch` (§5.2), recherche floue de J7d dans le démon,
  récents de l'espace en tête, `:42` va à la ligne 42 ; Entrée ouvre en aperçu, ⌘Entrée dans un
  split à droite. La palette ⌘J gagne la catégorie « Fichiers » par le même fournisseur.
- **Recherche dans l'espace** (⌘⇧F) : vue « Rechercher » dans la barre de droite. Texte ou expression régulière, casse,
  mot entier, motifs à inclure et à exclure, ignorés exclus par défaut. `TextSearch` est une opération longue du démon :
  sur l'inventaire `git ls-files` dans un espace git (même ensemble que Quick Open), sur le parcours neuf du §5.2 dans
  un espace dossier, 3 fils (chaque fichier ouvert `O_NONBLOCK | O_NOFOLLOW`), binaires (NUL dans 8 Kio) et fichiers de plus de 10 Mio sautés, résultats au fil de l'eau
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
  code colorés, liens, images de l'espace, front matter par `MarkdownExtensions::default().frontmatter()` — Erratum (pré-vol J9/J10) : gpui-base 1.0.0 n'a pas
  de `FrontmatterPlugin`), « Source » (l'éditeur) et « Côte à
  côte » (défilement lié par `SourceHit`, lu par l'API publique `source_offset_for_point` et `bounds_for_source_offset`
  d'un `TextViewState` `hit_testable` — Erratum (pré-vol J9/J10)). Décision : **un `.md` s'ouvre en Aperçu, ⌘E bascule vers Source** (réglage
  `markdown.defaultView`) — pourquoi : le propriétaire lit chaque jour des specs et des comptes rendus d'agents, il les
  retouche moins souvent ; Orca ouvre aussi le rendu par défaut. Décision : **un `.md` de plus de 1 Mio s'ouvre en
  Source, l'Aperçu reste à un clic** — pourquoi : rien ne borne le rendu de `TextView` ; Orca garde la source au-delà
  de 600 Ko.
- **Liens et images de l'aperçu.** Décision : **l'app pose toujours `on_link_click` et `image_source` sur le
  `TextView`** — pourquoi : sans eux, `handle_link_click` passe tout schéma à `cx.open_url` (`file:`, `smb:`,
  `vscode://`, `x-apple.systempreferences:`…) et une image devient une `Resource::Uri` chargée par le client HTTP de
  gpui, nul aujourd'hui seulement par accident. Règles :
  - liens : relatif ou `file:` → onglet, par la garde `FileRef` ; `#ancre` → suivie ; `http(s)` et `mailto` →
    navigateur du système (VS Code) ; tout autre schéma → refusé, avec un toast ;
  - images : de l'espace → `FileRead { raw }` ; `data:` → permises ; `http(s)` → jamais chargées, remplacées par
    « Image distante non chargée » (anti-objectif « aucun client HTTP »).
- Dans l'aperçu : encadrés GitHub (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) par un
  `MarkdownPlugin`, avec icône et titre ; table des matières repliable à gauche (titres) ; cases à cocher qui modifient
  la source ; liens selon les règles ci-dessus. Un bloc ` ```mermaid ` est montré en
  source, avec « Aperçu Mermaid : J12 ».
- **Notes de revue sur l'aperçu** : sélectionner un passage rendu puis ⌘⇧A (raccourci de J5b) crée une note de J5b sur
  les lignes source du passage (`TextViewState::selected_source_range()` → lignes ; Erratum (pré-vol J9/J10) : `SourceHit` n'est lu que par l'API
  publique). Décision : **les notes Markdown sont celles de J5b, envoyées à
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
  (`ExternalEditorList`) et les lance (`ExternalEditorOpen { app, ref, line, column }`), deux requêtes de `files.v1`
  posées par J9a pour que l'explorateur (J9c) et l'éditeur (J9b) les aient en parallèle : `--goto chemin:ligne:colonne`
  pour VS Code et Cursor (règle d'Orca), `chemin:ligne:colonne` pour Zed, `--line n chemin` pour JetBrains, le chemin
  seul sinon. **À vérifier au plan** par le `--help` de chaque commande installée.
- « Ouvrir avec le système » : `open_with_system` de gpui. Remote-SSH → J11.

### 5.16 Pages, panneaux, barre d'état

- Barre de droite (J5) : panneaux « Fichiers » et « Rechercher » ajoutés après Modifications, Revue, Ports.
- Barre d'état, éléments d'un onglet éditeur, masquables (J4) : position (« Ln 42, Col 7 », clic → aller à la ligne une fois J9d livré),
  sélection (« 3 sélections »), langue, encodage, fins de ligne, indentation (« Espaces : 2 »), blame.
- Réglages > Éditeur : enregistrement automatique et délai, formater à l'enregistrement, ligne finale, fins de ligne,
  retour à la ligne, police, blame en ligne, onglets d'aperçu, vue Markdown par défaut, « Ouvrir dans ».
  Réglages du projet : formateur (commande, motifs).

### 5.17 Données (migration de J9, posée par J9a)

Décision : **une seule migration pour tout J9**, numéro suivant celle de J8 — pourquoi : plans parallèles (J5
décision 22, J8 décision 19).

| Table | Colonnes |
|---|---|
| `editor_drafts` | `workspace_id` (ou `notes`, ou `absolute`), `path` (à la casse du disque), `text`, `encoding`, `bom`, `eol`, `base_sha256?`, `base_size?`, `updated_at` ; clé (`workspace_id`, `path`) |
| `file_trash` | `id`, `workspace_id`, `original_path`, `trash_path`, `kind` (fichier, dossier), `deleted_at` |

Formateur : dans les réglages de projet de J3 (`ProjectSettingsSet`), clés `formatter.command`, `formatter.include`.
Réglages de l'éditeur, de l'explorateur et de Markdown : `settings.json` de l'app (J2c1). Aucune autre table : la pile
⌘⇧T vit en mémoire, l'encodage choisi dans la feuille.

### 5.18 Protocole

Noms indicatifs ; numéros à la suite de J8e, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, champs |
|---|---|---|---|
| J9a (`files.v1`) | `FileStat`, `FileRead { raw }`, `FileWrite { bom, overwrite_read_only }`, `DirList`, `FileWatch`, `FileUnwatch`, `FileOp`, `FileTrashList`, `FileTrashRestore`, `FileSearch`, `TextSearch` (opération longue), `ExternalEditorList`, `ExternalEditorOpen` | `FileInfo { launchable, read_only, disk_path }`, `FileContent { bom, had_errors, bytes? }`, `FileWritten`, `DirEntries`, `FileOpResult`, `TrashEntries`, `FileSearchResults`, `TextSearchResults` (flux), `ExternalEditors` | `FilesChanged` ; `FileRef { workspace_id, root, path, absolute }` ; `ChatMentionSearch` et `FileSearch` partagent l'inventaire ; capacité de client `files.write_outside` |
| J9b (`editor.v1`) | `EditorDraftSet`, `EditorDraftGet`, `EditorDraftDrop`, `EditorBuffersDirty { workspace_id, count }` (en mémoire), `GitBlame`, `TextFormat` | `EditorDraft`, `Blame` (par bloc de lignes), `FormattedText` | `CleanupBlocker` gagne `unsaved_editor_buffer` (J5e ; Erratum (pré-vol J9/J10) : le bloquant existe déjà, id
`dirty-editor-buffer`, `Blocker::DirtyEditorBuffer` de J5e) ; `AppCommand.open_file { ref, line, column, mode, preview }` (J8a) |
| J9c (`layout.groups.v1`) | aucune | aucune | niveau de disposition 3 (`layout_level`, `forwards`) |

- Écritures par la `WriteGate` de J3.
- **Codes d'erreur stables** : `path_invalid`, `outside_workspace`, `file_not_found`, `too_large`, `binary_file`,
  `changed_on_disk`, `already_exists`, `not_regular_file`, `read_only`, `unmappable_character`, `encoding_unknown`, `watch_limit`, `trash_failed`,
  `search_invalid_regex`, `draft_refused_secret`, `format_failed`, `format_timeout`, `blame_failed`, `external_editor_missing`.

### 5.19 Clavier, commandes, menus

Contexte `Editor` (J1). Décision : **sous Linux et Windows, les raccourcis du contexte `Editor` prennent les formes
`ctrl-` de VS Code, pas les `ctrl-shift-` de `pick()`** — pourquoi : `pick()` évite les `ctrl-` pour laisser les touches
au terminal ; dans un éditeur, ce besoin n'existe pas et `ctrl-s`, `ctrl-f`, `ctrl-d` sont attendus.

| Action | macOS | Linux, Windows | Contexte |
|---|---|---|---|
| Enregistrer | ⌘S | Ctrl+S | `Editor` |
| Tout enregistrer | ⌘⌥S | Ctrl+K S (accord de VS Code) | `Editor` |
| Chercher, Remplacer dans le fichier | ⌘F, ⌘⌥F (au lieu du ⌘⇧F de gpui-base) | Ctrl+F, Ctrl+H (ceux de gpui-base) | `Editor` |
| Occurrence suivante en sélection (J9d) | ⌘D | Ctrl+D | `Editor` (⌘D reste « scinder » dans `Terminal`) |
| Aller à la ligne (J9d) | ⌃G | Ctrl+G | `Editor` |
| Ajouter un curseur au-dessus / en dessous | ⌘⌥⇧↑, ⌘⌥⇧↓ (au lieu du ⌘⌥↑/↓ de gpui-base) | Alt+Shift+↑/↓ (celui de gpui-base sous Linux ; sous Windows au lieu de son Ctrl+Alt+↑/↓) | `Editor` |
| Panneau précédent / suivant, aussi entre groupes | ⌘⌥↑, ⌘⌥↓ (J2, désormais aussi dans `Editor > Input`) | Ctrl+Alt+↑/↓ (J2, désormais aussi dans `Editor > Input` ; exempté de la règle AltGr sous Windows : une flèche ne produit aucun caractère) | `Terminal`, `Editor` |
| Retour à la ligne | aucun : ⌥Z (Orca, VS Code) tape « Â » en AZERTY français (« Ω » est le QWERTY US), refusé par la règle de J8 ; palette et menu ⋯ | Alt+Z | `Editor` |
| Zoom de la visionneuse | ⌘=, ⌘-, ⌘0 | Ctrl+=, Ctrl+-, Ctrl+0 | `ImageViewer` (hors de lui, taille de police, J1) |
| Source ↔ Aperçu (Markdown) | ⌘E | Ctrl+E | `Editor` |
| Quick Open | ⌘P (libre depuis J4) | Ctrl+P hors `Terminal` (Ctrl+Shift+P est la palette ; dans un terminal, Ctrl+P est au shell et la palette offre « Fichiers ») | global |
| Rechercher dans l'espace | ⌘⇧F | Ctrl+Shift+F hors `Terminal` (où il cherche dans le terminal, J2) | global |
| Explorateur | ⌘⇧E | Ctrl+Shift+E (à vérifier au plan sous GNOME, où IBus le prend pour les emoji ; sinon palette) | global |
| Rouvrir l'onglet fermé | ⌘⇧T | aucun par défaut : Ctrl+Shift+T est `NewTerminal`, et Ctrl+Alt+… vaut AltGr sous Windows ; palette | global |
| Scinder dans un nouveau groupe, à droite / en bas | ⌃⌘→, ⌃⌘↓ | Ctrl+K →, Ctrl+K ↓ (accords) hors `Terminal`, où Ctrl+K reste au shell ; palette partout | global |
| Copier le chemin relatif | ⌘⌥⇧C (Orca) | Ctrl+Alt+Shift+C sous Linux, aucun sous Windows (AltGr) | explorateur, éditeur |

Les liaisons de Nyris passent le contrôle de conflits de J1 sur les trois OS et les règles AZERTY de J8 (décision 23 :
pas d'`alt-…` sans Cmd sous macOS, pas de `ctrl-alt-…` sous Windows, pas de chiffre ni de ponctuation). Celles que
gpui-base pose dans son contexte `Input` n'y passent pas. Décision : **l'éditeur de Nyris (`Editor > Input`) relie
sous macOS `cmd-shift-f` à « Rechercher dans l'espace » (gpui-base y met `Replace`, qui passe sur ⌘⌥F) ; il relie
`FocusPrev`/`NextPane` sur les trois OS, aux touches de J2 (`cmd-alt-up`/`down`, `ctrl-alt-up`/`down`), là où gpui-base
met `AddCursorAbove`/`Below` sous macOS et Windows (qui passent sur ⌘⌥⇧↑/↓ et Alt+Shift+↑/↓) ;
`cmd-shift-up`/`down` gardent `SelectToStart`/`End` de gpui-base, qui masquent `Prev`/`NextWorkspace` tant que
l'éditeur a le focus** — pourquoi : sans cela, ⌘⇧F ouvrirait le remplacement au lieu de la recherche dans l'espace,
et aucun raccourci ne quitterait une feuille éditeur pour le panneau voisin ; sélectionner jusqu'au début du fichier
est le geste standard de macOS dans un texte, et la barre latérale et ⌘J changent d'espace. Les autres liaisons de
gpui-base relues (`ctrl-k`, `ctrl-e`, `ctrl-shift-e` : macOS seulement, gestes Emacs ; `ctrl-h` : `Replace` sous Linux
et Windows) ne heurtent aucune liaison de Nyris. Un test liste les liaisons effectives de `Editor > Input` sur les
trois OS et vérifie ces points. Commandes de palette : « Ouvrir un fichier… », « Nouvelle note », « Rechercher dans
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
| Ouvrir un fichier de 1 Mio (requête, décodage, premier rendu du texte) | ≤ 150 ms ; au-delà de 256 Kio (`SYNC_PARSE_MAX_BYTES` de gpui-component), l'utilisateur voit d'abord le texte sans couleur, puis les couleurs quand l'analyse en arrière-plan finit |
| Frappe dans un fichier de 10 Mio | une image par frappe, ≤ 16 ms (plausible : analyse en arrière-plan, cache des longues lignes ; à mesurer au plan) |
| Enregistrer (écriture, contrôle de base, `rename`) | ≤ 50 ms pour 1 Mio |
| Quick Open, 100 000 fichiers, frappe → liste (dans le démon) | ≤ 30 ms, non démontré pour le score de J7d sur un fil : à mesurer au plan |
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
  - garde de chemin : absolu, `..`, `.`, composant vide, `C:foo`, `a:flux`, `CON`, `nul.txt`, lien qui sort, lien qui
    reste dedans, `allow_outside` refusé sans la capacité `files.write_outside` et sur une connexion distante ;
  - borne de taille : 9 Mio de windows-1252 à octets hauts → `too_large` (texte décodé au-delà de 10 Mio), jamais une
    trame de plus de 16 Mio ; même borne pour `FileWrite` et `EditorDraftSet` ;
  - détection d'encodage : BOM cherché avant le NUL (un UTF-16 n'est pas binaire), UTF-8 valide, windows-1252, cas de
    J5b ; `had_errors` ; encodage, refus `unmappable_character` avec ligne et colonne, jamais de `&#NNNN;` ; UTF-16
    LE/BE écrit en UTF-16 avec son BOM ; UTF-8 avec BOM relu et réécrit avec son BOM ;
  - fins de ligne : un fichier `crlf` où l'on tape Entrée et colle un texte LF reste `crlf` ; un fichier `lf` où l'on
    colle un texte CRLF reste `lf` ; `mixed` écrit tel quel ; ligne finale dans les fins du fichier ;
  - `.editorconfig` : sections, motifs traduits (`{1..3}`, `*` sans `/`), priorité du plus proche, `end_of_line`
    ignoré pour un fichier existant ;
  - fichiers de secrets : chaque motif, casse ignorée ; `id_utils.py`, `credentials.ts` ne sont pas des secrets ;
  - formateur : découpage, `${file}` et `${relativeFile}` après découpage, `--write` refusé ;
  - détection des chemins du terminal : formes `:l`, `:l:c`, `(l,c)`, chemins avec espaces cités, URL non confondues ;
  - CSV : guillemets, guillemets doublés, retour à la ligne dans une cellule, séparateur détecté, réécriture qui garde
    les cellules intactes octet pour octet ;
  - Quick Open (`FileSearch`) : score flou, `:42`, récents en tête, `truncated` au-delà de 200 000 chemins ;
  - associations de langue : extension, nom, `#!`, `files.associations`, plugin `languages`.
- **Intégration démon** (`HOME` et `NYRIS_HOME` temporaires, dépôts git de test) :
  - `file_write_conflict` : écriture avec une base ancienne → `changed_on_disk` ; écriture concurrente simulée
    avant le contrôle de base (la fenêtre entre contrôle et `rename` n'est pas testable, §5.2) ; mode gardé ;
  - `file_write_links` : écrire `CLAUDE.md -> AGENTS.md` met à jour `AGENTS.md` et garde le lien ; un fichier à deux
    liens physiques est écrit sur place ; un 0444 → `read_only`, puis `overwrite_read_only` écrit et garde 0444 ;
  - `file_read_raw` : octets d'une image, même garde, 10 Mio au plus ;
  - `file_watch_atomic_replace` : un fichier ouvert remplacé par `rename` (inode neuf) est encore rapporté ;
  - `file_self_write_not_external` : l'écriture du démon ne produit pas de `FilesChanged` externe ;
  - `file_watch_dirs_not_recursive` : un dossier déplié surveillé, ses sous-dossiers non ;
  - `file_trash_restore` : corbeille, restauration, EXDEV, purge après 7 jours ;
  - `file_search_shared_with_mentions` : `ChatMentionSearch` et `FileSearch` lisent le même inventaire ;
  - `text_search` : espace git sur l'inventaire `git ls-files` (`.git/info/exclude` respecté), espace dossier par le
    parcours neuf (fichiers cachés compris sauf `.git`, dossiers de `SKIPPED` sautés), binaire sauté, 2 000 au plus, annulation,
    expression invalide ; un `.gitignore` FIFO et un lien vers `/dev/zero` ne bloquent rien ;
  - `text_format_untrusted` : dépôt non approuvé → aucun formatage ;
  - `editor_draft_blocks_cleanup` : un brouillon empêche le nettoyage de J5e de supprimer l'espace ;
  - `editor_secret_never_drafted` : `EditorDraftSet` sur `.env.local`, `cle.PEM`, `id_ed25519` → `draft_refused_secret`,
    aucune ligne dans `editor_drafts` ; `EditorBuffersDirty` bloque le nettoyage puis s'efface à la déconnexion ;
  - `layout_v3_groups` : document v2 relu, deux groupes écrits en v3 avec `tabs` à la racine, retour à un groupe
    réécrit en v2, `reconcile` v3 ; un client sans `layout.groups.v1` ne reçoit pas les changements v3 et ne peut pas l'écraser
    (`doc_version` = 3 : `LayoutGet` le lui rend, aucun `LayoutChanged` poussé, écriture → `layout_too_new`) ; `nyris
    term new` écrit dans le groupe qui a le focus ;
  - `git_blame_contents` : blame d'un tampon modifié par stdin, neutralisation de J5 ;
  - `text_format_timeout` : formateur trop lent → texte d'origine, `format_timeout`.
- **CLI** (`assert_cmd`) : `file open` relatif, absolu dans un espace, hors espace (lecture seule), `--line` ;
  `open-changed --mode edit`.
- **App** (fenêtres headless de gpui-kit) : ouvrir, modifier, enregistrer ; un onglet propre rechargé garde son
  curseur et ⌘Z ; bandeau de conflit et ses quatre gestes, « Comparer » en vue locale ; le même fichier dans deux
  feuilles (split en J9b, groupes après la fusion de J9c) partage un tampon ; ⌘Q pendant la seconde d'attente d'un brouillon ne perd rien ;
  brouillon restauré après fermeture ; liaisons effectives de `Editor > Input` (⌘⇧F, ⌘⌥↑/↓) ; aperçu Markdown : lien
  `vscode://` refusé, image `https://` non chargée, image relative affichée ; ⌘D, ⌃G et recherche par expression
  (J9d) ; sélection de l'explorateur gardée après un rafraîchissement, filtre au clavier ; `.env` modifié puis ⌘Q → « Modifications non enregistrées » ; groupes : scinder,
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

Ordre : **J9a → (J9b ∥ J9c) → J9d**, 52 tâches (12 + 15 + 13 + 12). Les numéros de protocole et de migration suivent
J8e. Chaque plan se livre seul, coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par tâche puis
en entier. Au plus deux agents lourds sur la machine ; J9b et J9c ont chacun un seul agent lourd. **À la fusion de J9b
et J9c** : les deux ajoutent des entrées à `keymap/defaults.rs`, à `commands.rs`, à la barre d'état, à la barre
d'onglets (onglet d'aperçu et ⌘⇧T de J9b, groupes de J9c : le second fusionné rend l'aperçu et ⌘⇧T « par groupe ») et
au `server.rs` du démon (brouillons et `EditorBuffersDirty` de J9b, niveau de disposition 3 de J9c) ; J9c ouvre des
fichiers par l'action `OpenFile` posée par J9a (feuille `editor` montrée par le remplaçant de J4b tant que J9b n'est
pas fusionné) et appelle les éditeurs externes de `files.v1` (J9a) ; le second fusionné garde les lignes des deux
(règle de J6). Décision : **`nyris file open` passe dans J9b, les éditeurs externes dans J9a** — pourquoi : avant J9b,
`file open --mode edit` n'ouvrirait que le remplaçant de J4b ; J9b et J9c ont tous deux besoin de « Ouvrir dans
<éditeur externe> », et un plan parallèle ne peut pas attendre l'autre.

- **J9a — Socle de fichiers** (12 tâches) :
  1. contrat `files.proto`, capacités `files.v1` et `files.write_outside`, codes d'erreur, `FileRef`, action
     `OpenFile` et `AppCommand.open_file` — seule ;
  2. migration de J9 (toutes les tables) ;
  3. garde de chemin (composants `Normal` seuls, règles Windows), `FileStat` (`launchable`, `read_only`, casse du
     disque), `FileRead` (BOM avant NUL, binaire, trop gros, fins de ligne, base, `raw`) ;
  4. encodages : détection, `encoding_rs` sans remplacement, UTF-16 encodé à la main, `bom`, `had_errors`, UTF-16 dans
     le diff de J5b ;
  5. `FileWrite` : conversion des fins de ligne, cible résolue, voisin à côté de la cible ou écriture sur place,
     `read_only` et `overwrite_read_only`, contrôle de base (stat puis empreinte), registre des écritures du démon ;
  6. aides de J3d partagées (`open_regular`, `.gitignore`, `Walked::ignored`, échéance), parcours de fichiers neuf
     (cache sous `RwLock`), `DirList` (`ignored`) ;
  7. `FileWatch` (dossier parent, ajouts regroupés), `FilesChanged` ;
  8. `FileOp` et corbeille de Nyris (restauration, purge) ;
  9. inventaire (`git ls-files` ou parcours neuf), `FileSearch` sur `mentions::search` de J7d généralisé (200 000
     chemins, récents), `ChatMentionSearch` branché dessus ;
  10. `TextSearch` (inventaire git ou parcours neuf, `regex`, 3 fils, flux, annulation) ;
  11. `ExternalEditorList`, `ExternalEditorOpen` ;
  12. bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis 3–11 (démon) ; 12. **Livré** : tout fichier d'un espace se lit, s'écrit sous garde, se
  liste et se cherche par le démon.
- **J9b — Éditeur** (15 tâches) :
  1. contrat `editor.v1` (brouillons, `EditorBuffersDirty`, blame, formateur) ;
  2. feuille `editor` dans `view_slot.rs`, `EditorState`, titre, état de la feuille (écrit au changement d'onglet) ;
  3. un tampon par fichier réel, partagé par les feuilles, clé à la casse du disque ;
  4. features `tree-sitter-<langue>` de gpui-kit, contrôle de licence de J5b sur chaque crate de grammaire (une
     grammaire non MIT ni Apache-2.0 est retirée), associations, `.editorconfig` (motifs traduits) ;
  5. enregistrer, tout enregistrer, enregistrement automatique, pause non UTF-8, `unmappable_character`, `read_only`
     et « Écraser » ;
  6. conflits : rechargement par diff (`apply_lsp_edits` ; Erratum (pré-vol J9/J10)), bandeau et ses gestes, « Comparer » en vue locale,
     fichier supprimé, octets invalides en lecture seule ;
  7. brouillons (démon et app), fichiers de secrets, bloquant du nettoyage de J5e, fermeture et ⌘Q (envoi immédiat) ;
  8. fins de ligne, ligne finale, encodage et BOM dans la barre d'état ;
  9. formateur par projet (`TextFormat`, réglages du projet, rien dans un dépôt non approuvé) ;
  10. onglets d'aperçu, ⌘⇧T (par groupe une fois J9c fusionné) ;
  11. mode Modifications, marques de lignes (`similar`) ;
  12. blame (`GitBlame` par bloc, élément de barre d'état, en ligne) ;
  13. visionneuse d'images (`FileRead { raw }`, contexte `ImageViewer`), binaire, trop gros, « Ouvrir dans » et « Ouvrir
      avec le système » (confirmé si `launchable`), liaisons de `Editor > Input` (§5.19) ;
  14. `nyris file open`, `open-changed --mode edit|both`, fichier `--reference file` du guide ;
  15. accessibilité, bout en bout, `features.md`.

  **Voies** : démon (1, 7, 9, 12 côté démon) puis app ; 14 (CLI) à côté ; un seul agent lourd, J9c à côté.
- **J9c — Explorateur, Quick Open, recherche, chemins, groupes** (13 tâches) :
  1. panneau « Fichiers » : arbre, chargement par dossier, surveillance des dossiers dépliés, sélection reprise par id
     après chaque rafraîchissement ;
  2. couleurs et lettres git, ignorés atténués et « Masquer les ignorés », suivre l'onglet actif ;
  3. actions de fichier (nouveau, renommer, supprimer, couper, copier, coller, dupliquer, copier les chemins, révéler,
     « Ouvrir avec le système » confirmé si `launchable`) ;
  4. filtre par nom au clavier dans l'arbre ;
  5. glisser-déposer : Finder → arbre, arbre → arbre, arbre → terminal, chat, barre d'onglets ;
  6. icônes par défaut ;
  7. Quick Open ⌘P sur `FileSearch`, récents, `:ligne` ;
  8. catégorie « Fichiers » de la palette ⌘J ;
  9. vue « Rechercher » (⌘⇧F) sur `TextSearch` ;
  10. chemins cliquables du terminal (détection, `FileStat`, menu d'actions) ;
  11. corbeille de Nyris : toast « Annuler », liste et restauration ;
  12. groupes d'onglets côte à côte : document `"v": 3` avec `tabs` à la racine, capacité `layout.groups.v1` et niveau
      3 dans le démon (`layout_level`, `forwards`), CLI (`term new`, `add_tab` dans le groupe qui a le focus),
      `reconcile` v3, barre par groupe, scinder, glisser et déplacer un onglet entre groupes, retour en v2 à un seul
      groupe (§5.7) ;
  13. accessibilité, bout en bout, `features.md`.

  **Voies** : app sur le démon de J9a ; la tâche 12 touche aussi `layout.rs` de `nyris-runtime`, `server.rs` du démon
  et la CLI ; un seul agent lourd, J9b à côté.
- **J9d — Markdown, notes, CSV, plugins, compléments de l'éditeur** (12 tâches) — **après la fusion de J9b et J9c** :
  1. Markdown : Aperçu, Source, Côte à côte, défilement lié, Source au-delà de 1 Mio ;
  2. encadrés, table des matières, cases à cocher ; `on_link_click` et `image_source` toujours posés (§5.11) ;
  3. notes de revue sur l'aperçu (notes de J5b) ;
  4. notes du terminal flottant (racine `notes`, feuille `editor` dans le flottant) ;
  5. CSV et TSV : analyse, tableau, modification, BOM gardé, grands fichiers en lecture seule ;
  6. contributions de plugin `iconThemes` ;
  7. contributions `languages` et `newFiles`, « Nouveau fichier… » ;
  8. « Occurrence suivante en sélection » (⌘D) ;
  9. « Aller à la ligne » (⌃G) ;
  10. expressions régulières dans la recherche du fichier ;
  11. réglages Éditeur et Markdown, palette ;
  12. accessibilité, bout en bout, `features.md`.

  **Voies** : 1–3 puis 4 ; 5 ; 6–7 (plugins) ; 8–10 (éditeur) ; un seul agent lourd.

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
- l. 513 recherche de texte → J9a et J9c, dans le démon (inventaire git ou parcours `ignore`, `regex`) au lieu de
  ripgrep livré ; routage WSL →
  **J11** (hôtes).
- l. 514 visionneuses : images → J9b ; HEIC → **J12** (aucun décodeur dans gpui ; la vue web de J12 l'affiche sous macOS) ; HTML, Mermaid, PDF, audio,
  vidéo → **J12** (vue web).
- l. 515 CSV et TSV modifiables → J9d.
- l. 516 carnets Jupyter et noyaux Python → **J12** (sorties riches dans la vue web de J12, noyaux à gérer).
- l. 517 éditeurs personnalisés et grammaires de plugin → **J12** (code natif ou panneau qui s'exécute) ;
  associations de langue, thèmes d'icônes et modèles de fichiers → J9d.
- l. 518 éditeur externe → J9a (démon) et J9b, J9c (app) ; Remote-SSH → **J11**.
- l. 519 `orca file open|diff` → J9b (`file open`) ; `file diff` est en J8b.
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
- **J7** : inventaire de `ChatMentionSearch` → J9a le partage avec `FileSearch`.
- **J8 §5.5, §5.12** : `nyris file open`, `--mode edit|both` → J9b ; `iconThemes`, `newFiles` → J9d ;
  `syntaxes` en associations → J9d, en grammaires neuves → **J12** ; `customEditors` → **J12**.

### Écarts relevés dans les specs précédentes (à corriger dans leurs plans, non touchés ici)

- **J5 §3 et §5.7** refusent `encoding_rs` comme « crate nouveau » ; il est déjà dans `Cargo.lock` (via
  `rust-i18n-support`) et J9 le prend (§3, §5.3). La table de 32 entrées de J5b peut rester.
- **J5 §5.7** promet « affichage du texte en J9 » pour l'UTF-16 dans le diff : tenu par J9a, qui touche donc le code de
  J5b (`diff.rs`).
- **Faits du lancement de J9** : les crates `tree-sitter*` ne sont pas encore dans `Cargo.lock` de `j3-projets` ; ils
  arrivent avec la tâche 6 de J5b.
- **J3d** pose `ignore` dans le démon avec un parcours sûr dans `projects/scan.rs` ; `walk_until` cherche des dépôts et
  ne peut pas lister des fichiers : J9a partage seulement ses aides et écrit un parcours de fichiers neuf (§5.2) ; la
  marche de J3d ne change pas.
- **J7d** nomme l'inventaire et la recherche floue à l'intérieur de `ChatMentionSearch` (`mentions::search`,
  `MAX_PATHS = 200_000`, `MAX_RESULTS = 50`) ; J9a généralise `mentions::search` pour `FileSearch` (limite et récents
  passés par l'appelant). Si le plan J7d est déjà construit, J9a garde son résultat pour `ChatMentionSearch`.
- **J4a** : `layout::doc_version` ne lit `v` que sur un objet qui a `tabs`, et le démon ne connaît que les niveaux 1
  et 2 ; J9c ajoute le niveau 3 (`layout_level`, `ClientCaps::forwards`, capacité `layout.groups.v1`) et garde `tabs` à
  la racine de la v3 (§5.7).
- **J5b** : `DiffFile` ne se construit que depuis un patch ; « Comparer » (§5.6) lui donne un patch `similar`, sans
  toucher `DiffTab`.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **l'éditeur est l'`Editor` de gpui-base (Apache-2.0), ni Monaco ni éditeur maison** — pourquoi : natif,
   déjà dans l'arbre, couvre « lire, relire, retoucher ». *Coût* : Vim et minimap à bâtir en J14, schémas JSON en J12.
2. Décision : **tout accès aux fichiers passe par le démon (`files.v1`), octets d'image compris (`FileRead { raw }`) ;
   garde de chemin par composants `Normal` seuls** — pourquoi : architecture §4, J11 et mobile sans changement, une
   seule garde ; une liste d'acceptation ne laisse pas passer `C:foo`. *Coût* : fichiers bornés à 10 Mio ; une
   requête par lecture.
3. Décision : **écriture : cible résolue, voisin à côté de la cible puis `rename`, ou sur place pour un fichier à
   plusieurs liens, d'un autre propriétaire ou dans un dossier sans droit d'écriture ; fins de ligne converties vers
   celles du fichier par le démon ; `read_only` avec « Écraser » confirmé ; contrôle de base (stat puis empreinte)
   juste avant, `changed_on_disk` sinon ; écraser est un geste à part** — pourquoi : les agents écrivent les mêmes
   fichiers ; un lien `CLAUDE.md -> AGENTS.md` doit rester un lien. *Coût* : un bandeau de plus quand un agent touche
   un fichier modifié ; une fenêtre non gardée de l'ordre de la microseconde avant le `rename` ; une écriture sur place
   coupée peut tronquer le fichier.
4. Décision : **enregistrement automatique inactif par défaut (Orca), brouillons gardés par le démon, brouillon =
   bloquant du nettoyage, envoyés tout de suite à ⌘Q ; un tampon par fichier réel ; un fichier de secrets (liste
   resserrée du §5.6, avec `.npmrc`, `.netrc`, `*.tfvars`) n'a jamais de brouillon : tampon en mémoire de l'app,
   bloquant signalé au démon sans le texte, perdu à la fermeture après « Modifications non enregistrées »** — pourquoi : rien ne se perd sans avertissement, aucun
   secret n'est copié dans la base de Nyris. *Coût* : du texte de fichier ordinaire dans la base (même protection que
   les instantanés de terminal) ; une modification de `.env` perdue si l'app plante.
5. Décision : **pas de LSP en J9, en J14** — pourquoi : J9 reste « lire, relire, retoucher » ; crochets de gpui-base
   prêts. *Coût* : pas d'aller-à-la-définition ni de complétion avant J14.
6. Décision : **aucun crate absent de `Cargo.lock`, sauf les grammaires tree-sitter (décision 8) ; crates déjà dans
   `Cargo.lock` autorisés en dépendance directe (`encoding_rs`, `globset`, `similar`, `regex` dans l'app ;
   `ignore` et `regex` sont déjà dans le démon)** — pourquoi : rien de nouveau n'entre dans l'arbre. *Coût* : contredit la lecture de J5, qui
   comptait `encoding_rs` comme nouveau.
7. Décision : **encodages : BOM (cherché avant le test du binaire), UTF-8, sinon windows-1252 supposé ; choix manuel
   parmi ceux d'`encoding_rs` ; enregistrement dans l'encodage du fichier, BOM gardé, UTF-16 encodé à la main, refus
   d'un caractère non codable ; octets invalides → lecture seule ; pas d'enregistrement automatique hors UTF-8** —
   pourquoi : jamais de conversion non demandée ; `encoding_rs` écrirait de l'UTF-8 pour l'UTF-16 et `&#NNNN;` pour un
   caractère non codable. *Coût* : un fichier en Shift_JIS s'ouvre mal jusqu'au choix manuel.
8. Décision : **les 35 grammaires de gpui-kit, une feature par langue, exception nommée à la règle des crates, chacune
   admise après le contrôle de licence de J5b** — pourquoi : un worktree par tâche touche bien plus de 13 langues.
   *Coût* : compilation C plus longue à la première construction, binaire plus gros, ~22 crates neufs dans
   `Cargo.lock`.
9. Décision : **recherche, inventaire et Quick Open dans le démon : `git ls-files` dans un espace git, parcours de
   fichiers neuf sur les aides de J3d dans un espace dossier, `regex`, `FileSearch` sur `mentions::search` de J7d
   (200 000 chemins), pas de ripgrep livré** — pourquoi : rien à livrer, même ensemble pour Quick Open, ⌘⇧F et les
   mentions, l'inventaire ne traverse pas le protocole, et aucun `.gitignore` piégé ne bloque le démon. *Coût* : plus
   lent que `rg` sur un dépôt géant ; au-delà de 200 000 chemins, Quick Open renvoie vers ⌘⇧F.
10. Décision : **surveillance du dossier parent des fichiers ouverts et des dossiers dépliés, jamais récursive, ajouts
    regroupés** — pourquoi : limite d'inotify, `node_modules` ; un remplacement atomique change l'inode ; FSEvents
    redémarre à chaque ajout. *Coût* : un fichier créé dans un dossier replié n'apparaît qu'au dépliage.
11. Décision : **corbeille de Nyris dans `<NYRIS_HOME>/trash`, purge à 7 jours** — pourquoi : même règle sur les trois
    OS, toujours un retour. *Coût* : les fichiers supprimés ne sont pas dans la corbeille du système.
12. Décision : **lire à travers un lien est permis ; écrire à travers un lien qui sort de l'espace demande une
    confirmation de l'app ; `allow_outside` n'est accepté que d'un client local qui a déclaré `files.write_outside`,
    jamais de la CLI, d'un client distant ni du mobile** — pourquoi : un dépôt peut poser un lien vers un fichier de
    l'utilisateur. *Coût* : une question pour un lien voulu vers l'extérieur ; garde d'interface, pas frontière contre
    un processus local du même utilisateur.
13. Décision : **formateur : commande stdin → stdout dans les réglages du projet, jamais dans `nyris.yaml`, inactif par
    défaut, jamais lancé dans un dépôt non approuvé** — pourquoi : forme d'Orca ; la commande charge le code du dépôt
    (`node_modules/.bin`, configuration et plugins). *Coût* : à configurer par projet ; pas de formatage avant
    d'approuver le dépôt.
14. Décision : **onglets d'aperçu actifs, ⌘⇧T en mémoire (20 par espace) ; groupes d'onglets côte à côte en J9c,
    document `"v": 3` seulement à partir de deux groupes, `tabs` gardé à la racine, capacité `layout.groups.v1`** —
    pourquoi : habitudes d'Orca ; J4 décision 2 promet les groupes en J9 ; sans `tabs`, la garde de J4a compterait la v3
    comme niveau 1. *Coût* : un espace à plusieurs groupes est en lecture seule pour une app J4 à J8 ; pile perdue au
    redémarrage.
15. Décision : **mode Modifications vers le diff de J5b, marques de lignes par `similar` contre l'index** — pourquoi :
    réutilise J5b ; relire est le premier usage. *Coût* : un calcul de diff dans l'app à chaque pause de frappe.
16. Décision : **blame par `git blame --porcelain --contents -`, élément de barre d'état, en ligne inactif par défaut**
    — pourquoi : Orca ; un tampon modifié a un blame juste. *Coût* : un `git` par fichier et par changement de `HEAD`.
17. Décision : **Markdown en Aperçu par défaut (Source au-delà de 1 Mio), Source sur ⌘E, Côte à côte ; notes de revue
    de J5b sur l'aperçu ; liens et images toujours filtrés par Nyris, images distantes jamais chargées ; WYSIWYG en
    J14** — pourquoi : le propriétaire relit des specs d'agent ; par défaut, `TextView` ouvre tout schéma. *Coût* : pas de tableaux à la souris ni de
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
22. Décision : **raccourcis du contexte `Editor` en `ctrl-` sous Linux et Windows ; liaisons de gpui-base reprises dans
    `Editor > Input` : ⌘⇧F → recherche dans l'espace, touches de panneau de J2 → panneau voisin sur les trois OS,
    curseurs sur ⌘⌥⇧↑/↓ et Alt+Shift+↑/↓ ; zoom d'image dans
    un contexte `ImageViewer`** — pourquoi : pas de terminal à ménager dans un éditeur ; les liaisons de gpui-base ne
    passent pas le contrôle de conflits de J1. *Coût* : deux familles de raccourcis selon le contexte ; ⌘⇧↑/↓ ne
    change pas d'espace depuis l'éditeur.
23. Décision : **plugins : `iconThemes`, `languages` (vers une grammaire livrée), `newFiles` en J9 ; grammaires neuves
    et éditeurs personnalisés en J12** — pourquoi : une grammaire est du code natif. *Coût* : un langage sans grammaire
    livrée reste sans couleur jusqu'à J12.
24. Décision : **une seule migration pour J9, posée par J9a ; numéros à la suite de J8e** — pourquoi : plans
    parallèles ; plans J8 pas écrits. *Coût* : tables créées avant leur plan.
25. Décision : **découpage J9a → (J9b ∥ J9c) → J9d, 52 tâches (12 + 15 + 13 + 12)** — pourquoi : le socle de fichiers,
    éditeurs externes compris, sert tout le reste ; éditeur et explorateur (avec les groupes) ne se touchent qu'au
    clavier, à la barre d'état, à la barre d'onglets et au `server.rs` du démon ; Markdown, CSV, plugins et les gestes
    que gpui-base n'a pas (⌘D, ⌃G, expressions régulières) s'appuient sur l'éditeur fini. *Coût* : J9d attend les deux
    plans parallèles ; ⌘D, ⌃G et les expressions régulières n'arrivent qu'avec J9d.
26. Décision : **reports, rien d'abandonné** : HTML, Mermaid, PDF, audio, vidéo, EPUB, Jupyter, HEIC, schémas JSON,
    export PDF, grammaires et éditeurs de plugin, navigateur par défaut, SnapShot et ses aides KDE et Hyprland en J12 ;
    Remote-SSH, routage WSL, copie entre hôtes en J11 ; LSP, WYSIWYG, Vim, minimap, remplacer dans tous les fichiers,
    rebase interactif, indexation par ligne, correcteur et langues en J14 — pourquoi : chacun dépend de son jalon ou
    dépasse « lire, relire, retoucher » (§8) ; la v1 sort complète. Hors de `docs/features.md`, aussi en J14 : sélection
    multiple dans l'explorateur, `charset` et `trim_trailing_whitespace` d'`.editorconfig`. *Coût* : ces lignes
    attendent.
27. Décision : **les 17 réponses de la vérification du constructeur sont adoptées** (fins de ligne, BOM et UTF-16,
    liens et droits, tampon partagé, v3 gardée, Quick Open dans le démon, parcours, `raw`, liens et images Markdown,
    formateur, secrets, ⌘Q, `.editorconfig`, ignorés atténués, fichiers lançables, octets invalides, découpage) —
    pourquoi : chacune est tirée du code réel et des habitudes du propriétaire (Orca, VS Code), et le coordinateur les a
    validées. *Coût* : J9 passe de 45 à 52 tâches.

## Errata (pré-vol J9/J10)

Corrections de fait relevées par le pré-vol de J9 et J10 (`.superpowers/sdd/j9-j10-preflight.md`, §8) dans gpui-base
1.0.0 (Apache-2.0) et le plan J5e ; aucune décision ne change.

- §5 conflits et §7 tâche 6 : le rechargement par diff passe par `EditorState::apply_lsp_edits` (public,
  `input/editor/lsp/mod.rs`), blocs appliqués du dernier au premier, curseur et défilement remis par
  `set_selected_range` et `set_scroll_offset` ; `replace_text_in_ranges` est `pub(crate)`.
- Markdown : le front matter est `MarkdownExtensions::default().frontmatter()` (constructeur ; nœud YAML rendu en bloc
  de code) ; il n'y a pas de `FrontmatterPlugin`.
- Markdown : `SourceHit` se lit par `TextViewState::{source_offset_for_point, bounds_for_source_offset (avec
  CaretAffinity), selected_source_range}` ; ces lectures exigent `hit_testable(true)` et `selectable(true)` sur l'état.
- §6 J9b : le bloquant de nettoyage est `dirty-editor-buffer` (`Blocker::DirtyEditorBuffer`, J5e), déjà présent ; les
  bloquants sont les chaînes `blockers` de J5e, sans message `CleanupBlocker`.
