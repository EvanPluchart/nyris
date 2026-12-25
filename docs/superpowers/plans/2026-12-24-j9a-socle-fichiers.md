# J9a — Socle de fichiers : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J9 compte quatre plans, **J9a → (J9b ∥ J9c) → J9d**, 52 tâches (12 + 15 + 13 + 12, spec §7). **J9a**
(ce plan, 12 tâches) part de `j3-projets` **après la fusion des cinq plans J8** (et donc de J3d à J7). Il pose le socle
commun :
- le contrat `files.proto` (bloc J9a), les capacités `files.v1` et `files.write_outside`, la table des numéros de tout
  J9 et la migration `0014` de tout J9 ;
- la garde de chemin, la lecture, les encodages, l'écriture sous garde de base, le parcours de fichiers, la liste des
  dossiers, la surveillance, les opérations et la corbeille de Nyris, l'inventaire et Quick Open côté démon, la
  recherche de texte, les éditeurs externes ;
- l'ouverture d'un fichier dans l'app (`open_file`, `AppCommand.open_file`) que J9b et J9c appellent, montrée par le
  remplaçant de J4b tant que J9b n'est pas fusionné ;
- les aides d'app « Ouvrir dans <éditeur> » et « Ouvrir avec le système » que J9b et J9c partagent.

**Goal :** « tout fichier d'un espace se lit, s'écrit sous garde, se liste et se cherche par le démon » (spec §7,
Livré) ; un agent qui écrit le même fichier n'efface jamais le travail de l'humain (`changed_on_disk`) ; aucun fichier
posé par un dépôt (FIFO, périphérique, lien vers `/dev/zero`) ne bloque le démon.

**Architecture :**
- **Protocole** : `proto/nyris/v1/files.proto` (sections `// J9a (files.v1)` puis `// J9b (editor.v1)` vide), importé
  par `daemon.proto` et `cli.proto`. Capacités `files.v1` (`CAP_FILES`) et, côté client, `files.write_outside`
  (`CAP_FILES_WRITE_OUTSIDE`).
- **Démon** : module neuf `crates/nyris-daemon/src/files/` : `guard.rs` (chemins, racines, casse du disque),
  `read.rs`, `encoding.rs`, `write.rs` (fins de ligne, stratégie, base, registre des écritures), `walk.rs` (parcours
  neuf), `dir.rs` (`DirList`), `watch.rs`, `ops.rs`, `trash.rs`, `inventory.rs` (inventaire et recherche floue, sortis de
  `chat/mentions.rs`), `search.rs` (`TextSearch`), `external.rs`, `mod.rs` (bras de `dispatch`). `db/files.rs` (lignes de
  `file_trash`). `projects/scan.rs` (J3d) ne fait que partager ses aides.
- **Runtime** : `nyris-runtime/src/encodings.rs` (liste des encodages proposés, sans crate).
- **App** : `crates/nyris-app/src/open_file.rs` (feuille `editor`, ouverture), `external_open.rs` (« Ouvrir dans »,
  « Ouvrir avec le système »), variante `OpenFile` de l'exécuteur `app_command.rs` (J8a).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `notify` 9 (déjà dans le démon),
`ignore` 0.4.35 (J3d), `regex` 1 (déjà dans le démon), `sha2`, gpui `=0.3.0`, gpui-kit `1.0.0`. Dépendances directes
neuves du démon, **toutes déjà dans `Cargo.lock` à la même version** (spec §3) : `encoding_rs = "0.8.44"`, `globset =
"0.4.22"`, `similar = "2.7.0"` (patch du diff UTF-16, tâche 4). Aucun crate absent de `Cargo.lock`.

**Spec :** `docs/superpowers/specs/2026-12-24-j9-editeur-fichiers-design.md`. Sections utilisées : §2 objectif 1 ;
§3 en entier ; §4 « Où passent les fichiers », « Recherche de texte » ; §5.1 ; §5.2 en entier ; §5.3 en entier ; §5.4
« Fins de ligne » (côté démon) ; §5.9 « Quick Open », « Recherche » (côté démon) ; §5.15 ; §5.17 ; §5.18 ligne J9a et
codes ; §5.21 (lecture, écriture, Quick Open, recherche, dossier) ; §6 lignes J9a ; §7 « J9a » ; §8 l. 512, 513, 518 ;
§9 décisions 2, 3, 6, 7, 9, 10, 11, 12, 21, 24. Contrôle du constructeur : `.superpowers/sdd/j9-spec-builder-check.md`
(Q1, Q2, Q3, Q6, Q7, Q8, Q15, Q17). Plan modèle : `2026-12-24-j8a-socle-cli.md`.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/main/git/source-control/git-show-max-bytes.ts` (10 Mio), `src/renderer/src/components/editor/external-changes/`
(registre des écritures : `editor-self-write-registry.ts`, `editor-external-watch-path-index.ts`),
`src/shared/file-listing/{directory-listing-budget,file-dir-page,file-inventory-budget}.ts` (5 000 par page, 100 000),
`src/main/ripgrep/` (`SEARCH_MAX_RESULTS = 2000`), `src/shared/editor/launch/open-in-applications.ts` (8 entrées, VS
Code par défaut), `src/main/external-editors/default-app-location-open.ts` (`--goto chemin:ligne:colonne`). Chaque
fichier qui reprend une valeur le dit dans son en-tête ; notices en tâche 12.

**Écarts du plan avec la spec (faits du code) :**
1. **`FileOp.copy`** s'ajoute aux six opérations de la spec : « Coller » après « Copier » et « Dupliquer » (J9c)
   copient un fichier de l'espace, et `copy_in` ne prend que des chemins de l'utilisateur.
2. **`TextSearch` ne passe pas par les `Operations` de J3** : `operations::start` refuse une seconde opération sur le
   même espace (`conflict`) et chaque départ republie l'instantané des projets. La recherche a son registre par
   connexion (`files/search.rs`), ses résultats partent à la seule connexion qui l'a lancée (`conn.tx`, comme
   `AppRelay` de J8a), et `TextSearchCancel` l'arrête.
3. **`Error` (`worktree.proto`) gagne `line`, `column`, `size`** : `unmappable_character` porte sa position, `too_large`
   sa taille. `changed_on_disk` ne porte rien : l'app relit le fichier (`FileRead`), dont elle a besoin pour
   « Comparer » et « Garder les miennes ».
4. **`similar` entre aussi dans le démon** (règle du §3 : crate de `Cargo.lock`, même version) : git voit un UTF-16
   comme binaire, le texte du diff (spec §5.3) se construit donc en décodant les deux blobs.
5. **`allow_outside` exige la capacité déclarée et le genre effectif `Desktop`** de J8a (tâche 4, règle 0 du
   coordinateur) : une capacité déclarée seule n'accorde rien. Un client distant (J11) s'y ajoutera.

## Numéros de tout J9 (table fixe, reprise telle quelle par J9b à J9d)

Points de départ, relevés dans la table de J8a (« Libre après J8 ») et vérifiés dans les plans J8b à J8e amendés
(`20edf77`) : `Request` 192 (J8e finit à 191), `Response` 93 (J8e : 88–92), `Event` 32 (J8e : 30–31), `AppCommand` 23
(J8e : 21–22), migration `0014` (J8a pose `0013_extend.sql`, dernière des plans J4 à J8). `Error` n'a que 1–2,
`ProjectSettings` 1–19 et `ProjectSettingsSet` 1–8 (J3c ; aucun plan J4 à J8 n'y ajoute de champ).

| Message ou ressource | J9a | J9b | J9c | J9d | Libre après J9 (J10 part de là) |
|---|---|---|---|---|---|
| `Request` (oneof de `daemon.proto`) | 192–207 | 208–215 | — | — | 216 |
| `Response` (oneof) | 93–103 | 104–108 | — | — | 109 |
| `Event` (oneof) | 32–34 | — | — | — | 35 |
| `AppCommand` (`cli.proto`, variantes du `oneof kind`) | 23 `OpenFile open_file`, 24 réservé | — (sert le 23) | — | — | 25 |
| `Error` (`worktree.proto`) | 3 `line`, 4 `column`, 5 `size` | — | — | — | 6 |
| `ProjectSettings` (`worktree.proto`) | — | 20 `formatter_command`, 21 `formatter_include` | — | — | 22 |
| `ProjectSettingsSet` (`worktree.proto`) | — | 9 `formatter_command`, 10 `formatter_include` | — | — | 11 |
| Messages de `files.proto` | section `// J9a`, les siens | section `// J9b`, les siens | aucun | aucun | — |
| Migration | `0014_files.sql` : `editor_drafts` et `file_trash` | aucune | aucune | aucune | `0015` |
| Capacité | `files.v1`, `files.write_outside` (client) | `editor.v1` | `layout.groups.v1` (niveau de disposition 3) | aucune | — |

**Requêtes, réponses et événements de J9a :** `Request` 192 `file_stat`, 193 `file_read`, 194 `file_write`, 195
`dir_list`, 196 `file_watch`, 197 `file_unwatch`, 198 `file_op`, 199 `file_trash_list`, 200 `file_trash_restore`, 201
`file_search`, 202 `text_search`, 203 `text_search_cancel`, 204 `external_editor_list`, 205 `external_editor_open`
(206–207 libres) ; `Response` 93 `file_info`, 94 `file_content`, 95 `file_written`, 96 `dir_entries`, 97
`file_op_result`, 98 `trash_entries`, 99 `file_search_results`, 100 `text_search_started`, 101 `external_editors`
(102–103 libres) ; `Event` 32 `files_changed`, 33 `text_search_hits` (34 libre).

**Règles de la table :**
- Une case vide n'ajoute rien à ce message. Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne
  déborde jamais sur le bloc d'un autre.
- Dans `files.proto`, chaque plan écrit ses messages dans sa section commentée ; J9b et J9c ne touchent donc pas les
  mêmes lignes. Les `import` s'ajoutent en tête par ordre alphabétique.
- Si un plan amont a pris l'un de ces numéros à sa fusion, la tâche 1 du plan qui le découvre renumérote à la valeur
  libre suivante et met à jour cette table **avant tout le reste**, dans ce fichier.
- La spec J10 part de la colonne « Libre après J9 ».

## Lignes de `docs/features.md` (toutes celles de J9, l. 501 à 530)

Chaque ligne a sa tâche ; une ligne reportée en entier a la tâche qui écrit son report.

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 501 chemins cliquables | J9c T10 | J9c T13 `[x]` |
| 502 Markdown du flottant | J9d T4 | J9d T12 `[x]` |
| 506 éditeur Monaco | J9b T2 (retour à la ligne), T5 (enregistrement auto), T6 (conflits), T8 (fins de ligne, ligne finale), T9 (formater à l'enregistrement) ; Vim, minimap → J14 ; schémas JSON → J12 | J9b T15 `[~]` |
| 507 formateur par projet | J9b T9 | J9b T15 `[x]` |
| 508 Markdown riche | J9d T1–T3 (encadrés, front matter, table des matières, notes de revue) ; WYSIWYG, menu `/`, tableaux à la souris, liens `[[` → J14 | J9d T12 `[~]` |
| 509 onglets d'aperçu | J9b T10 | J9b T15 `[x]` |
| 510 explorateur | J9c T1–T5 | J9c T13 `[x]` |
| 511 glisser vers un agent | J2c1, J7d, J9c T5 | J9c T13 `[x]` |
| 512 surveillance native | J9a T7 | J9a T12 `[x]` |
| 513 recherche de texte | J9a T10, J9c T9 ; routage WSL → J11 | J9a T12 `[~]` (socle), J9c T13 `[~]` (vue) |
| 514 visionneuses | J9b T13 (images) ; HEIC, HTML, Mermaid, PDF, audio, vidéo → J12 | J9b T15 `[~]` |
| 515 CSV et TSV | J9d T5 | J9d T12 `[x]` |
| 516 Jupyter | → J12 | J9d T12 (report écrit) |
| 517 éditeurs et langues de plugin | J9d T6, T7 ; éditeurs personnalisés et grammaires neuves → J12 | J9d T12 `[~]` |
| 518 éditeur externe | J9a T11, J9b T13, J9c T3 ; Remote-SSH → J11 | J9b T15 `[~]` |
| 519 `file open|diff` | J9b T14 (`diff` : J8b) | J9b T15 `[x]` |
| 520 langues, correcteur | → J14 | J9d T12 (report écrit) |
| 521 export HTML → PDF | → J12 | J9d T12 (report écrit) |
| 522 copier le chemin | J9c T3 ; copie entre hôtes → J11 | J9c T13 `[~]` |
| 526, 527, 528, 529, 530 (T3Code) | → J12 et J11 (spec §8) | J9d T12 (reports écrits) |

## Fusion de J9b et J9c (fichiers partagés)

Les deux plans partent de J9a fusionné et tournent ensemble, chacun avec un seul agent lourd. Le second fusionné garde
les lignes des deux (règle de J6) :

| Fichier | J9b ajoute | J9c ajoute |
|---|---|---|
| `crates/nyris-app/src/keymap/defaults.rs` | contexte `Editor`, `Editor > Input`, `ImageViewer`, ⌘⇧T | ⌘P, ⌘⇧F, ⌘⇧E, ⌃⌘→/↓, Ctrl+K →/↓, ⌘⌥⇧C, contexte `FileTree` |
| `crates/nyris-app/src/commands.rs` | commandes de l'éditeur | commandes de l'explorateur, des groupes |
| `crates/nyris-app/src/status_bar.rs` | éléments de l'onglet éditeur | aucun |
| `crates/nyris-app/src/tab_bar.rs`, `tab_area.rs` | onglet d'aperçu, ⌘⇧T, titre modifié | barre par groupe ; le second fusionné rend l'aperçu et ⌘⇧T « par groupe » |
| `crates/nyris-daemon/src/server.rs` | bras 208–214, `ClientCaps.editor`, `EditorBuffersDirty` | `ClientCaps.layout_groups`, `layout_level` 3 |
| `crates/nyris-app/src/view_slot.rs` | sorte `editor` | aucune (J9c ouvre par `open_file`) |
| `crates/nyris-protocol/src/lib.rs` (Amendement (pré-vol J9/J10, C10)) | `CAP_EDITOR` (T1) | `CAP_LAYOUT_GROUPS` (T12) |
| `crates/nyris-runtime/src/client.rs` (C10) | méthodes `editor_*`, `git_blame`, `text_format` (T1) | `layout.groups.v1` annoncée (T12) |
| `crates/nyris-cli/src/main.rs` (C10) | `file open` (T14) | Hello (T12) |
| `crates/nyris-app/src/main.rs` (C10) | modules `editor` (T2, T6) | modules `files_panel`, `quick_open` (T1, T7) |
| décomptes de `commands.rs` (Amendement (pré-vol J9/J10, C12)) | catégories de l'éditeur | catégories de l'explorateur, des groupes ; le second fusionné additionne |

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12**, en série.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{files.proto,daemon.proto,cli.proto,worktree.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, `migrations/0014_files.sql`, `nyris-app/src/{open_file.rs,app_command.rs,main.rs}` |
| 2 | démon | 3–11 | `nyris-daemon/{Cargo.toml,src/files/*,src/db/files.rs,src/projects/scan.rs,src/chat/mentions.rs,src/scm/diff.rs,src/server.rs,src/lib.rs,tests/files.rs}`, `nyris-runtime/src/encodings.rs`, `nyris-app/src/{diff/mod.rs,external_open.rs,settings.rs}` |
| 3 | seule | 12 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Plafond machine** : un seul agent lourd (implémenteur ou relecteur qui compile) dans son worktree et son `target/`.
  Les tâches se suivent ; aucune voie interne parallèle.
- Les tâches 3 à 11 testent le démon réel (`tests/files.rs`, `HOME` et `NYRIS_HOME` temporaires) ; l'app de la tâche 1
  et de la tâche 11 teste sur faux démon (`test_support::fake_daemon_with`).

**Fichiers que J9a crée :**
- protocole : `proto/nyris/v1/files.proto` ;
- démon : `crates/nyris-daemon/src/files/{mod.rs,guard.rs,read.rs,encoding.rs,write.rs,walk.rs,dir.rs,watch.rs,ops.rs,
  trash.rs,inventory.rs,search.rs,external.rs}`, `crates/nyris-daemon/src/db/files.rs`,
  `crates/nyris-daemon/migrations/0014_files.sql`, `crates/nyris-daemon/tests/{files.rs,files_e2e.rs}` ;
- runtime : `crates/nyris-runtime/src/encodings.rs` ;
- app : `crates/nyris-app/src/{open_file.rs,external_open.rs}`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J9a.

**Protocole**
- **Numéros** : la table ci-dessus.
- « **Protocole additif**, un fichier neuf importé par `daemon.proto` : `proto/nyris/v1/files.proto`. » Capacité de
  J9a : « `files.v1` (J9a : fichiers, inventaire, Quick Open, recherche, éditeurs externes) ». « Sans elles, l'app
  masque l'explorateur, Quick Open, la recherche et n'ouvre pas d'onglet éditeur ; la CLI refuse `file open` avec la
  phrase de J8a. »
- « Écritures par la `WriteGate` de J3. » (`FileWrite`, `FileOp`, `FileTrashRestore` entrent dans `mutates()` ; un
  parcours, `DirList`, `FileSearch` et `TextSearch` ne tiennent jamais la barrière.)
- **Codes d'erreur stables** : « `path_invalid`, `outside_workspace`, `file_not_found`, `too_large`, `binary_file`,
  `changed_on_disk`, `already_exists`, `not_regular_file`, `read_only`, `unmappable_character`, `encoding_unknown`,
  `watch_limit`, `trash_failed`, `search_invalid_regex`, `draft_refused_secret`, `format_failed`, `format_timeout`,
  `blame_failed`, `external_editor_missing` » ; plus les codes existants `invalid_argument`, `unsupported`, `db`.
- Messages du démon en anglais (convention), texte français dans l'app.

**Fichiers**
- « Chaque requête porte `FileRef`. » « le chemin relatif n'est accepté que s'il est fait de composants
  `Component::Normal` ; tout le reste est refusé (`path_invalid`) : racine, préfixe de lecteur (`C:foo`, qui n'est pas
  absolu sous Windows mais remplace la racine dans `join`), `..`, `.`, composant vide ; sous Windows aussi un `:` dans un
  composant (flux alternatifs) et les noms réservés (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, avec ou
  sans extension) ».
- « lire à travers un lien est permis ; écrire, créer, renommer ou supprimer à travers un lien dont la cible sort de
  l'espace est refusé (`outside_workspace`) sauf avec `allow_outside` ; le démon n'accepte `allow_outside` que d'un
  client qui a déclaré la capacité `files.write_outside`, que seule l'app locale déclare ».
- Lecture : « ouverture `O_NONBLOCK`, `is_file()` vérifié sur le descripteur, sinon `not_regular_file` » ; « 10 Mio au
  plus […], compté **deux fois** : sur les octets lus et sur le texte UTF-8 décodé » ; « Le BOM est cherché **avant** le
  test du binaire » ; « binaire si un NUL dans les 8 192 premiers octets » ; « `raw: true` rend les octets (`bytes`),
  sans décodage ni test de binaire, 10 Mio au plus, même garde ».
- Lançable : « bit exécutable, ou extension `.app`, `.command`, `.terminal`, `.workflow`, `.exe`, `.bat`, `.cmd`,
  `.lnk`, `.desktop` ».
- Fins de ligne : « `crlf` → tout `\n` seul devient `\r\n` ; `lf` → `\r\n` devient `\n` ; `none` → la règle de l'OS ;
  `mixed` → écrit tel quel, les lignes neuves en LF ». Un fichier neuf ou sans fin de ligne : « LF sous macOS et Linux,
  CRLF sous Windows ».
- Écriture : voisin « `.<nom>.nyris-tmp-<ts>` à côté de la cible, en `O_CREAT | O_EXCL | O_NOFOLLOW`, mode copié, puis
  `rename` ; il écrit sur place (`O_TRUNC`) quand la cible a plus d'un lien physique, un autre propriétaire, ou un
  dossier sans droit d'écriture » ; « compare d'abord taille, `mtime` et inode avec ceux de la base, puis l'empreinte
  SHA-256 ; une différence refuse (`changed_on_disk`) » ; écriture du démon notée « (chemin, base, 3 s) ».
- Encodages : « BOM UTF-8, UTF-16 LE/BE (et UTF-32, lu comme binaire signalé) ; UTF-8 valide ; sinon windows-1252 avec
  la note « Encodage supposé : windows-1252 » » ; « pas de détection statistique » ; « l'UTF-16 est encodé à la main
  […] ; les autres encodages passent par `Encoder::encode_from_utf8_without_replacement` » ; jamais de `&#NNNN;`.
- Liste de dossier : « entrées triées (dossiers d'abord, ordre naturel), 5 000 par page et 100 000 au plus » ;
  « liens suivis pour l'affichage, boucles coupées ».
- Parcours : « `ignore` sans ses filtres standard, règles appliquées dans `filter_entry`, sans plafond de profondeur,
  fichiers cachés compris sauf `.git`, dossiers de la liste `SKIPPED` de J3d sautés, jamais sous la barrière
  d'écriture ; le cache des règles `.gitignore` est sous `RwLock` pour les 3 fils de la recherche ».
- Surveillance : « dossier parent d'un fichier ouvert, sans récursion » ; « un même dossier n'a qu'une surveillance » ;
  « regroupés en un seul ajout de chemins par tranche de 100 ms » ; « Événements regroupés 100 ms » ; « jamais de
  surveillance récursive d'un espace entier ».
- Corbeille : « `<NYRIS_HOME>/trash/<horodatage>/`, par `rename` (copie puis suppression si EXDEV) » ; « purge des
  entrées de plus de 7 jours au démarrage du démon » ; « la purge ne touche que ce que Nyris a mis là ».
- Inventaire : « `git ls-files -co --exclude-standard -z` pour un espace git […], parcours neuf pour un espace
  dossier » ; « l'inventaire vit dans le démon et ne traverse jamais le protocole » ; « borne de J7d, 200 000 chemins,
  `truncated` au-delà » ; « reconstruction paresseuse après `GitChanged` ou `FilesChanged`, jamais un `git ls-files`
  par événement ».
- Recherche : « 3 fils (chaque fichier ouvert `O_NONBLOCK | O_NOFOLLOW`), binaires (NUL dans 8 Kio) et fichiers de plus
  de 10 Mio sautés, résultats au fil de l'eau groupés par fichier, 2 000 au plus ».
- Éditeurs externes : « 8 entrées au plus » ; « par défaut VS Code (`code`) » ; « `--goto chemin:ligne:colonne` pour VS
  Code et Cursor (règle d'Orca), `chemin:ligne:colonne` pour Zed, `--line n chemin` pour JetBrains, le chemin seul
  sinon » ; commandes cherchées « dans le `PATH` de l'environnement de connexion (J2) ». Vérifié au plan : `code
  --help` de la machine du propriétaire dit `-g --goto <file:line[:character]>` ; `cursor`, `zed` et les lanceurs
  JetBrains n'y sont pas installés : leurs formes restent celles de la spec et d'Orca.

**Dépendances, licences**
- « **aucun crate absent de `Cargo.lock`** […] ; J9 peut prendre en dépendance directe un crate déjà dans
  `Cargo.lock`, à la même version ». « **Pas de moteur web, pas de JavaScript avant J12**. »
- « Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` ».

**Interface**
- Textes d'interface en français. Direction « Atelier » : graphite `#0e0f11`, un seul accent ambre `#e0a458`, réservé
  au focus, au non-lu, au setup en cours et à la ligne de dépôt. Aucun autre élément de J9a n'est ambre.

**Machine et tests**
- « La recherche utilise au plus 3 fils (règle des workers) ; aucune surveillance récursive d'un espace entier ; au plus
  deux agents lourds pendant la construction. »
- Avant toute construction lourde : `uptime` ; si la charge dépasse `sysctl -n hw.ncpu`, attendre et prévenir.
- **Portes** (chaque tâche, une fois au vert) :
  - `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (les tests du démon lancent ces binaires) ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates de la tâche> -- --test-threads=3 <filtres>` ;
  - `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (toute tâche qui touche le démon) : faux compilateur C, puis clippy du démon pour Windows depuis
  macOS (cible `x86_64-pc-windows-msvc` installée ; absente → noté dans le rapport, la CI Windows reste le filet) :
  ```sh
  stub="$TMPDIR/nyris-cc-stub.sh"
  printf '%s\n' '#!/bin/sh' 'for a; do case $a in [/-]Fo*) : > "${a#??o}";; [/-][Oo][Uu][Tt]:*) : > "${a#*:}";; esac; done' 'exit 0' > "$stub"
  chmod +x "$stub"
  CC_x86_64_pc_windows_msvc="$stub" AR_x86_64_pc_windows_msvc="$stub" \
    nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings
  ```
  (`-p nyris-daemon` seulement : `--workspace` échoue sur le script de construction de gpui.)
- Aucun implémenteur ne lance `nyris-app` ni `Nyris.app` (tests sans tête) ; aucun processus laissé derrière soi ;
  attente d'un état réel avec échéance (`test_support::until`), jamais de `sleep` fixe.
- Aucun code GPL lu (ni les crates `editor`, `language`, `text`, `rope`, `multi_buffer`, `project`, `worktree`, `fs` de
  Zed, ni Kitty, ni Ghostty) ; gpui et gpui-kit (Apache-2.0) et Orca (MIT) seulement. Aucune commande réseau.

## Review Focus

1. **Un dépôt qui pose une FIFO, un périphérique ou un lien vers `/dev/zero`** à la place d'un fichier ouvert, d'un
   `.gitignore` ou d'un fichier fouillé : rien ne bloque, rien ne lit sans fin ; `not_regular_file` à l'ouverture, fichier
   sauté par la recherche et le parcours. → tâche 3 (`file_read_fifo_not_regular`), tâche 6
   (`walk_fifo_gitignore_no_hang`), tâche 10 (`text_search` : `.gitignore` FIFO, lien vers `/dev/zero`).
2. **Un chemin qui triche** : `C:foo`, `a:flux`, `nul.txt`, `COM1.log`, composant vide, dossier parent lié vers
   l'extérieur, `allow_outside` envoyé par la CLI qui déclare la capacité : `path_invalid` ou `outside_workspace`,
   rien d'écrit. → tâche 3 (`guard_accepts_normal_only`, `guard_windows_rules`, `write_outside_needs_cap_and_desktop`),
   tâche 5 (`outside_link_needs_allow`).
3. **Un agent qui remplace le fichier par `rename` entre la lecture et l'enregistrement** : `changed_on_disk`, rien
   d'écrasé ; la surveillance rapporte encore ce fichier (inode neuf) avec sa nouvelle base. → tâche 5
   (`file_write_conflict`), tâche 7 (`file_watch_atomic_replace`).
4. **Un fichier windows-1252 de 9 Mio à octets hauts** : `too_large` avant toute trame de plus de 16 Mio ; un UTF-16
   enregistré reste UTF-16 avec son BOM ; un caractère non codable refuse avec ligne et colonne. → tâche 4
   (`decoded_size_bounded`, `utf16_written_by_hand`, `unmappable_has_position`).
5. **Corbeille entre deux systèmes de fichiers (EXDEV), nom d'origine repris entre-temps** : la restauration donne
   « nom (2) », la purge à 7 jours n'efface que les dossiers inscrits dans `file_trash`. → tâche 8
   (`file_trash_restore`).

---

### Task 1 : contrat `files.proto` (bloc J9a), capacités, `Error`, client, ouverture d'un fichier dans l'app (seule)

**Files :** Create `proto/nyris/v1/files.proto`, `crates/nyris-app/src/open_file.rs` ; Modify
`proto/nyris/v1/{daemon.proto,cli.proto,worktree.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-app/src/{app_command.rs,
main.rs}` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `open_file.rs`.

**Interfaces :**
- Consumes : `Mention` (`chat.proto`, J7d), `Error` (`worktree.proto`), `require` du client (J5a), `ClientCaps`,
  `CAPABILITIES`, `dispatch`, genre effectif de la connexion (`ConnHandle`, J8a tâche 4), `AppCommand` et `execute`
  (J8a), `Node::View` (J4b), `SpaceDoc::update`, `Doc::insert_tab` (J4a), `open_diff` (J5b, modèle).
- Produces :
  - `files.proto` (`package nyris.v1` ; `import "nyris/v1/chat.proto";` ; en-tête : capacités `files.v1`,
    `files.write_outside`, `editor.v1`, règle des sections ; section `// J9a (files.v1)`, puis `// J9b (editor.v1)` vide) :
    - `enum FileRoot { FILE_ROOT_WORKSPACE = 0; FILE_ROOT_NOTES = 1; FILE_ROOT_ABSOLUTE = 2; }` ;
      `FileRef { string workspace_id = 1; FileRoot root = 2; string path = 3; string absolute = 4; }` (`path` relatif à
      la racine, séparateurs `/` ; `absolute` seulement pour `FILE_ROOT_ABSOLUTE`) ;
    - `FileBase { string sha256 = 1; uint64 size = 2; int64 mtime_ns = 3; uint64 inode = 4; }` ;
    - `FileStat { FileRef ref = 1; }` ; `FileInfo { bool dir = 1; uint64 size = 2; bool read_only = 3; bool
      launchable = 4; bool outside = 5; string link_target = 6; string disk_path = 7; string local_path = 8; }`
      (`disk_path` : relatif, à la casse du disque ; `local_path` : absolu sur la machine du démon ; `outside` : un
      lien dont la cible sort de l'espace) ;
    - `FileRead { FileRef ref = 1; uint64 max_bytes = 2; string encoding = 3; bool raw = 4; }` ; `FileContent { string
      text = 1; bytes bytes = 2; string encoding = 3; bool bom = 4; bool had_errors = 5; bool assumed = 6; string eol =
      7; FileBase base = 8; uint32 mode = 9; bool read_only = 10; bool launchable = 11; bool outside = 12; string
      link_target = 13; string disk_path = 14; }` (`encoding` : nom WHATWG en minuscules, `utf-8` compris ; `assumed` :
      windows-1252 supposé ; `eol` : `lf`, `crlf`, `mixed`, `none`) ;
    - `FileWrite { FileRef ref = 1; string text = 2; string encoding = 3; bool bom = 4; string eol = 5; bool
      final_newline = 6; FileBase expected_base = 7; bool create_only = 8; bool allow_outside = 9; bool
      overwrite_read_only = 10; }` ; `FileWritten { FileBase base = 1; string disk_path = 2; }` ;
    - `DirList { FileRef ref = 1; bool show_ignored = 2; uint32 offset = 3; }` ; `DirEntry { string name = 1; bool dir =
      2; bool symlink = 3; bool ignored = 4; uint64 size = 5; bool launchable = 6; bool loop = 7; }` ; `DirEntries {
      repeated DirEntry entries = 1; uint32 next_offset = 2; bool truncated = 3; }` (`next_offset` 0 = fin) ;
    - `FileWatch { repeated FileRef refs = 1; }` ; `FileUnwatch { repeated FileRef refs = 1; }` (réponse `Empty`) ;
      `FileChange { string path = 1; string kind = 2; FileBase base = 3; }` (`kind` : `created`, `modified`, `deleted`) ;
      `FilesChanged { string workspace_id = 1; FileRoot root = 2; repeated FileChange changes = 3; }` ;
    - `FileOp { FileRef ref = 1; oneof op { string create_file = 2; bool create_dir = 3; string rename = 4; FileRef
      move_to = 5; CopyIn copy_in = 6; bool trash = 7; FileRef copy_to = 8; } bool allow_outside = 9; }`
      (`create_file` : texte initial ; `rename` : nouveau nom, un composant ; `move_to`, `copy_to` : dossier visé) ;
      `CopyIn { repeated string sources = 1; }` (chemins absolus de l'utilisateur, `ref` = dossier visé) ;
      `FileOpResult { repeated string paths = 1; string trash_id = 2; }` ;
    - `FileTrashList { string workspace_id = 1; }` ; `TrashEntry { string id = 1; string workspace_id = 2; string
      original_path = 3; string kind = 4; int64 deleted_at = 5; }` ; `TrashEntries { repeated TrashEntry entries = 1; }` ;
      `FileTrashRestore { string id = 1; }` (réponse `FileOpResult`) ;
    - `FileSearch { string workspace_id = 1; string query = 2; uint32 limit = 3; repeated string recent = 4; }` ;
      `FileSearchResults { repeated Mention items = 1; bool truncated = 2; }` ;
    - `TextSearch { string workspace_id = 1; string query = 2; bool regex = 3; bool case_sensitive = 4; bool whole_word =
      5; repeated string include = 6; repeated string exclude = 7; bool include_ignored = 8; string folder = 9; }` ;
      `TextSearchStarted { string search_id = 1; }` ; `TextSearchCancel { string search_id = 1; }` (réponse `Empty`) ;
      `TextMatch { uint32 line = 1; uint32 column = 2; uint32 length = 3; string preview = 4; uint32 preview_column = 5;
      }` ; `TextSearchFile { string path = 1; repeated TextMatch matches = 2; }` ; `TextSearchHits { string search_id = 1;
      repeated TextSearchFile files = 2; bool done = 3; bool truncated = 4; uint32 total = 5; uint32 files_searched = 6;
      }` ;
    - `ExternalEditorList { repeated string commands = 1; }` ; `ExternalEditor { string command = 1; bool found = 2;
      string path = 3; }` ; `ExternalEditors { repeated ExternalEditor editors = 1; }` ; `ExternalEditorOpen { string
      command = 1; FileRef ref = 2; uint32 line = 3; uint32 column = 4; }` (réponse `Empty`).
  - `worktree.proto` : `Error { … uint32 line = 3; uint32 column = 4; uint64 size = 5; }` (0 = absent).
  - `cli.proto` : `import "nyris/v1/files.proto";` ; variante `OpenFile open_file = 23;` d'`AppCommand.kind` sous un
    commentaire `// J9a` ; `OpenFile { FileRef ref = 1; uint32 line = 2; uint32 column = 3; string mode = 4; bool
    preview = 5; }` (`mode` : `edit` par défaut, `both` = l'éditeur et le diff `HEAD` du fichier ; servi par J9b T14).
  - `daemon.proto` : `import "nyris/v1/files.proto";` ; oneofs aux numéros de la table ; commentaire de
    `HelloAck.capabilities` pour `files.v1`, de `Hello.capabilities` pour `files.write_outside`.
  - `nyris-protocol` : `pub const CAP_FILES: &str = "files.v1"; pub const CAP_FILES_WRITE_OUTSIDE: &str =
    "files.write_outside";` ; `build.rs` compile `files.proto`.
  - `client.rs` (chacune `require(CAP_FILES)`, `unsupported` local sinon, rien d'envoyé) : `file_stat(&self, r:
    v1::FileRef) -> Result<v1::FileInfo, ClientError>` ; `file_read(&self, req: v1::FileRead) ->
    Result<v1::FileContent, _>` ; `file_write(&self, req: v1::FileWrite) -> Result<v1::FileWritten, _>` ;
    `dir_list(&self, req: v1::DirList) -> Result<v1::DirEntries, _>` ; `file_watch(&self, refs: Vec<v1::FileRef>)`,
    `file_unwatch(&self, refs: Vec<v1::FileRef>)` ; `file_op(&self, op: v1::FileOp) -> Result<v1::FileOpResult, _>` ;
    `file_trash_list(&self, workspace_id: &str) -> Result<v1::TrashEntries, _>` ; `file_trash_restore(&self, id: &str)
    -> Result<v1::FileOpResult, _>` ; `file_search(&self, req: v1::FileSearch) -> Result<v1::FileSearchResults, _>` ;
    `text_search(&self, req: v1::TextSearch) -> Result<String /* search_id */, _>` ; `text_search_cancel(&self, id:
    &str)` ; `external_editor_list(&self, commands: Vec<String>) -> Result<v1::ExternalEditors, _>` ;
    `external_editor_open(&self, req: v1::ExternalEditorOpen)`. `handshake` : `ClientKind::Desktop` annonce
    `CAP_FILES` et `CAP_FILES_WRITE_OUTSIDE` ; `ClientKind::Cli` n'annonce ni l'une ni l'autre.
  - `server.rs` : `CAPABILITIES` gagne `CAP_FILES` ; `ClientCaps { …, files: bool, files_write_outside: bool }`
    (`files_write_outside` = capacité déclarée **et** genre effectif `Desktop`) ; `forwards` : `FilesChanged` aux seuls
    clients `files` ; bras 192–205 qui rendent `unsupported` (« not yet ») jusqu'aux tâches 3 à 11.
  - `open_file.rs` (app) :
    - `pub(crate) struct OpenFileReq { pub file: v1::FileRef, pub line: u32, pub column: u32, pub preview: bool }` ;
    - `pub(crate) fn editor_leaf(id: &str, req: &OpenFileReq) -> Node` (pure) : `Node::View { view: "editor", id, extra:
      {"file": {"workspace_id", "root": "workspace"|"notes"|"absolute", "path", "absolute"}, "state": {"cursor":
      {"line", "column"}, "preview"?}} }` (clés vides omises) ; `pub(crate) fn file_of(extra: &Map<String, Value>) ->
      Option<v1::FileRef>` (illisible → `None`) ;
    - `pub(crate) fn open_file(req: OpenFileReq, activate: bool, window: &mut Window, cx: &mut App)` : feuille `editor`
      du même fichier (même `FileRef`) déjà dans le document de l'espace → son onglet activé (si `activate`) et sa
      position posée ; sinon un onglet `v-<12 hexadécimaux>` inséré par `SpaceDoc::update` (`insert_tab(tab,
      activate)`), comme `open_diff` ; `!can_add_tab()` → toast de J4a. Fichier de notes ou libre : l'espace affiché.
      Avant J9b, la feuille est montrée par le remplaçant de J4b (« Éditeur — disponible dans une version plus récente
      de Nyris »).
  - actions partagées par J9b et J9c, déclarées ici sans gestionnaire (`actions!` dans `open_file.rs`) :
    `QuickOpen`, `SearchInWorkspace`, `ToggleFilesPanel` ; J9b lie `SearchInWorkspace` dans `Editor > Input`, J9c les
    sert et pose leurs raccourcis globaux ; aucun des deux ne les redéclare.
  - `app_command.rs` (J8a) : variante `OpenFile` → `open_file`, même table que `DiffOpen` (inséré sans activation ;
    focus demandé et `Allow` → activé) ; `mode: "both"` ouvre en plus `open_diff` (source `HEAD`, même chemin) ; démon
    sans `files.v1` → `unsupported`.
- [ ] **Step 0 : numéros libres.** `grep -nE "= (19[2-9]|20[0-7]);" proto/nyris/v1/daemon.proto`, puis `grep -nE "=
  (9[3-9]|10[0-3]);|= 3[2-4];" proto/nyris/v1/daemon.proto` dans les oneofs ; `AppCommand` 23–24 dans `cli.proto` ;
  `Error` 3–5 dans `worktree.proto` → aucun pris. Sinon : renuméroter, mettre à jour la table de ce fichier, puis
  continuer.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `files_messages_roundtrip` (`FileWrite` avec `expected_base`, `bom`, `eol: "crlf"` ;
    `FileOp { copy_in: { sources: ["/tmp/a"] } }` ; `TextSearchHits` à deux fichiers → décodés à l'identique) ;
    `error_without_j9_fields_reads` (un `Error` de J3 encodé → `line == 0`, `size == 0`) ;
    `open_file_app_command_roundtrip`.
  - `client.rs` : `file_methods_need_cap` (faux démon sans la capacité → les quatorze méthodes rendent `unsupported`,
    aucune trame reçue) ; `hello_files_caps_by_kind` (`Desktop` → `files.v1` et `files.write_outside` ; `Cli` → aucune).
  - `server.rs` : `hello_ack_announces_files` ; `write_outside_needs_desktop` (Hello `Cli` qui déclare
    `files.write_outside` → `ClientCaps.files_write_outside == false` ; `Desktop` effectif → vrai) ;
    `files_changed_only_to_files_clients`.
  - `open_file.rs` : `editor_leaf_roundtrip` (`file_of(extra(editor_leaf(..)))` rend le même `FileRef` ; clé `state`
    gardée par `to_json`) ; au faux démon, `open_file_reuses_leaf` (deux ouvertures du même fichier → un onglet, le
    second porte la ligne demandée) ; `open_file_command_without_focus` (`AppCommand.open_file` sans focus → onglet
    ajouté, onglet actif inchangé, `focused: false`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -p nyris-app -- --test-threads=3 files_ error_without open_file hello_ write_outside` → FAIL (types
  absents).
- [ ] **Step 3 :** écrire les protos, les constantes, les méthodes, les bras, `open_file.rs` et la variante.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : files.proto, capacités files.v1 et files.write_outside, ouverture d'un fichier ».

### Task 2 : migration `0014` (toutes les tables de J9) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0014_files.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(14, include_str!("../migrations/0014_files.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `MIGRATIONS` (J0), dates en millisecondes Unix (`now_ms`).
- Produces :
  - `editor_drafts (workspace_id TEXT NOT NULL, path TEXT NOT NULL, text TEXT NOT NULL, encoding TEXT NOT NULL, bom
    INTEGER NOT NULL DEFAULT 0, eol TEXT NOT NULL, base_sha256 TEXT, base_size INTEGER, updated_at INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, path))` — `workspace_id` vaut l'identifiant d'un espace, `notes` ou `absolute` ; pas de
    clé étrangère (ces deux valeurs n'ont pas de ligne ; J9b T7 efface les brouillons d'un espace supprimé).
  - `file_trash (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, original_path TEXT NOT NULL, trash_path TEXT NOT
    NULL, kind TEXT NOT NULL CHECK (kind IN ('file', 'dir')), deleted_at INTEGER NOT NULL)` + `CREATE INDEX
    file_trash_deleted ON file_trash(deleted_at)`.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_0014_tables` (`PRAGMA table_info` de chaque table → noms
  de colonnes exactement ceux ci-dessus, dans l'ordre) ; `migration_0013_upgrades` (base à la version 13 avec un
  projet et un terminal → ouverte → version 14, lignes intactes) ; `draft_key_unique` (deux lignes `(w, a.rs)` →
  contrainte ; `(notes, a.md)` et `(w, a.md)` → acceptées) ; `trash_kind_checked` (`kind = 'link'` → refusé).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire `0014_files.sql`, l'enregistrer.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « démon : migration 0014, tables de J9 ».

### Task 3 : garde de chemin, racines, casse du disque, `FileStat`, `FileRead` (UTF-8, binaire, brut)

**Files :** Create `crates/nyris-daemon/src/files/{mod.rs,guard.rs,read.rs}`, `crates/nyris-daemon/tests/files.rs` ;
Modify `crates/nyris-daemon/src/{lib.rs,server.rs,projects/scan.rs}` ; Test : `#[cfg(test)]` de `guard.rs`,
`read.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : `Db::workspace` (J3a, `WorkspaceRow.path`), `Paths` (`NYRIS_HOME`), `scan::open_regular` (J3d, rendu
  `pub(crate)` ici : une ligne), `ClientCaps.files_write_outside` (tâche 1).
- Produces :
  - `guard.rs` :
    - `pub(crate) fn check_rel(path: &str, windows: bool) -> Result<PathBuf, v1::Error>` (pure ; `windows` = règles de
      Windows, `cfg!(windows)` en production, les deux en test) : vide, racine, préfixe, `..`, `.`, composant vide,
      `\` sous Windows lu comme séparateur ; Windows : `:` dans un composant, noms réservés comparés sans casse et
      sans extension → `path_invalid` ;
    - `pub(crate) fn root_of(state: &State, r: &v1::FileRef) -> Result<PathBuf, v1::Error>` : `WORKSPACE` → chemin
      de l'espace (inconnu → `file_not_found`) ; `NOTES` → `<NYRIS_HOME>/notes`, créé en 0700 ; `ABSOLUTE` → `absolute`
      doit être absolu et sans `..`, racine = son dossier parent, toujours `outside` pour l'écriture ;
    - `pub(crate) struct Resolved { pub root: PathBuf, pub target: PathBuf, pub disk_rel: String, pub outside: bool,
      pub link_target: Option<PathBuf> }` ; `pub(crate) fn resolve(root: &Path, rel: &Path) -> Result<Resolved,
      v1::Error>` : racine canonique ; chaque dossier parent canonisé et gardé sous la racine (un dossier parent lié
      vers l'extérieur → `outside_workspace`, même en lecture, comme `worktree_file` de J5b) ; le dernier composant suivi
      s'il est un lien (`link_target`) ; `outside` = cible canonique hors de la racine ; fichier absent → `target` =
      parent canonique + nom (création) ;
    - `pub(crate) fn disk_case(parent: &Path, name: &str) -> String` : l'entrée de nom exact, sinon l'unique entrée de
      même nom sans casse, sinon `name` ;
    - `pub(crate) fn write_allowed(r: &Resolved, allow_outside: bool, caps: ClientCaps) -> Result<(), v1::Error>` :
      `outside && !(allow_outside && caps.files_write_outside)` → `outside_workspace` (message : la cible).
  - `read.rs` (en-tête : Orca `git-show-max-bytes.ts`) : `pub(crate) const MAX_BYTES: u64 = 10 * 1024 * 1024; pub(crate)
    const SNIFF: usize = 8192; pub(crate) const LAUNCHABLE_EXT: &[&str] = &["app", "command", "terminal", "workflow",
    "exe", "bat", "cmd", "lnk", "desktop"];` ; `pub(crate) fn launchable(path: &Path, mode: u32) -> bool` ;
    `pub(crate) fn eol_of(text: &str) -> &'static str` ; `pub(crate) fn base_of(file: &File, bytes: &[u8]) ->
    v1::FileBase` ; `pub(crate) async fn stat(state, r: v1::FileRef) -> Result<v1::FileInfo, v1::Error>` (aucune
    empreinte calculée) ; `pub(crate) async fn read(state, req: v1::FileRead) -> Result<v1::FileContent, v1::Error>` (en
    `spawn_blocking`) : `open_regular(cible canonique)` (FIFO, périphérique → `not_regular_file`), taille > `min(max_bytes
    ou 10 Mio, 10 Mio)` → `too_large` avec `size` ; `raw` → `bytes` seuls ; sinon BOM UTF-8 retiré et UTF-8 valide →
    `text`, `encoding: "utf-8"` ; tout autre cas (BOM UTF-16, octets non UTF-8) → `encoding_unknown` jusqu'à la tâche 4 ;
    NUL dans `SNIFF` sans BOM → `binary_file` ; texte décodé > 10 Mio → `too_large`. Toujours : `base`, `mode`,
    `read_only` (aucun droit d'écriture pour l'utilisateur), `launchable`, `outside`, `link_target`, `disk_path`.
  - `files/mod.rs` : `pub(crate) async fn dispatch(state, conn, method) -> Option<…>` (bras 192, 193) ; `server.rs` y
    renvoie les bras de `files.v1`.
- [ ] **Step 1 : tests rouges** :
  - `guard.rs` : `guard_accepts_normal_only` (`/a`, `..`, `a/../b`, `./a`, `a//b`, `""` → `path_invalid` ; `src/a.rs`
    → accepté) ; `guard_windows_rules` (`windows = true` : `C:foo`, `a:flux`, `CON`, `nul.txt`, `COM1.log`, `lpt9` →
    refusés ; `console.log`, `com10` → acceptés) ; `link_inside_reads_outside_flagged` (lien `AGENTS.md` interne →
    `outside == false` ; lien vers `/etc/hosts` → `outside == true`, `link_target` posé ; dossier parent lié vers
    l'extérieur → `outside_workspace`) ; `write_outside_needs_cap_and_desktop` (cible `outside` : sans
    `allow_outside` → refus ; `allow_outside` avec `files_write_outside == false` → refus ; avec → accepté) ;
    `disk_case_found` (`README.md` sur le disque, demande `readme.md` → `README.md`).
  - `read.rs` : `launchable_rules` (`x.command`, `x.EXE`, bit 0o755 → vrai ; `x.sh` en 0o644 → faux) ; `eol_detection`
    (`"a\nb"` → `lf`, `"a\r\nb"` → `crlf`, `"a\r\nb\nc"` → `mixed`, `"a"` → `none`).
  - `tests/files.rs` (démon réel) : `file_read_fifo_not_regular` (`mkfifo` dans l'espace → `not_regular_file`, réponse
    en moins de 2 s) ; `file_read_binary` (NUL en tête → `binary_file`) ; `file_read_too_large` (10 Mio + 1 →
    `too_large`, `size` posé) ; `file_read_raw` (png de 3 octets → `bytes` identiques ; même garde : `../x` →
    `path_invalid` ; 10 Mio + 1 → `too_large`) ; `file_stat_disk_case` (`FileStat { path: "readme.md" }` sur un
    système insensible à la casse → `disk_path == "README.md"` ; sauté sur un système sensible) ;
    `notes_root_created_private` (première lecture sous `NOTES` → dossier `notes` en 0700).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 guard_ link_inside write_outside disk_case launchable
  eol_detection file_read file_stat notes_root` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de `scan.rs` (J3d) restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : garde de chemin, racines, lecture ».

### Task 4 : encodages (détection, choix, UTF-16 à la main, refus des non codables) ; UTF-16 dans le diff de J5b

**Files :** Create `crates/nyris-daemon/src/files/encoding.rs`, `crates/nyris-runtime/src/encodings.rs` ; Modify
`crates/nyris-daemon/Cargo.toml` (`encoding_rs = "0.8.44"`, `similar = "2.7.0"`), `Cargo.lock`,
`crates/nyris-daemon/src/{files/read.rs,scm/diff.rs}`, `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-app/src/diff/mod.rs` ; Test : `#[cfg(test)]` de `encoding.rs`, `scm/diff.rs`, `diff/mod.rs`,
`tests/files.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `read::{read, SNIFF}` (tâche 3) ; `scm/diff.rs` de J5b (`bom`, `decode`, `looks_binary`, `file`) et
  `catfile::read_blob` ; le message « Fichier UTF-16 : affichage du texte en J9 » de `diff/mod.rs` (J5b T5).
- Produces :
  - `encoding.rs` :
    - `pub(crate) struct Decoded { pub text: String, pub encoding: String, pub bom: bool, pub had_errors: bool, pub
      assumed: bool }` ;
    - `pub(crate) fn decode(bytes: &[u8], forced: Option<&str>) -> Result<Decoded, v1::Error>` : `forced` par
      `Encoding::for_label` (inconnu → `encoding_unknown`) ; sinon BOM UTF-32 → `binary_file` (avant UTF-16) ; BOM UTF-8,
      UTF-16 LE/BE → cet encodage, `bom: true` ; UTF-8 valide → `utf-8` ; sinon `windows-1252`, `assumed: true`.
      Décodage `decode_without_bom_handling` ; `had_errors` rendu tel quel ;
    - `pub(crate) fn encode(text: &str, encoding: &str, bom: bool) -> Result<Vec<u8>, v1::Error>` : `utf-8` (BOM `EF BB
      BF` si `bom`) ; `utf-16le` / `utf-16be` à la main (`encode_utf16`, `to_le_bytes` / `to_be_bytes`, BOM en tête si
      `bom`) ; les autres par `new_encoder().encode_from_utf8_without_replacement(.., last: true)` ;
      `EncoderResult::Unmappable(c)` → `unmappable_character` avec `line` et `column` (1-based, colonne en caractères)
      de ce caractère dans `text` ;
    - `pub(crate) fn line_col(text: &str, byte: usize) -> (u32, u32)` (pure).
  - `read.rs` : passe par `decode` (fin des `encoding_unknown` provisoires de la tâche 3) ; le BOM est cherché avant le
    test du NUL ; `FileRead.encoding` force l'encodage ; `had_errors` et `assumed` rendus.
  - `nyris-runtime/src/encodings.rs` : `pub const CHOICES: &[(&str, &str)]` (nom WHATWG, libellé) : `utf-8` « UTF-8 »,
    `utf-16le` « UTF-16 LE », `utf-16be` « UTF-16 BE », `windows-1250` à `windows-1258`, `iso-8859-1` à `iso-8859-16`
    (ceux d'`encoding_rs`), `koi8-r`, `koi8-u`, `macintosh`, `ibm866`, `shift_jis`, `euc-jp`, `iso-2022-jp`, `gbk`,
    `gb18030`, `big5`, `euc-kr` (J9b T8 en fait le menu).
  - `scm/diff.rs` (J5b) : `decode` délègue à `files::encoding::decode` (même résultat : `decode_utf8_bom_cp1252` et
    `bom_utf32_before_utf16` de J5b restent verts) ; `file` : un fichier dont un côté porte un BOM UTF-16 n'est plus
    `binary` : les deux blobs (≤ 10 Mio) sont décodés et le patch est construit par
    `similar::TextDiff::from_lines(ancien, nouveau).unified_diff().context_radius(n).header("a/<p>", "b/<p>")` →
    `DiffPatch.text`, `encoding: "utf-16le"` ou `"utf-16be"`, `hunks` vide (aucun geste par bloc sur ce patch, comme
    `-w`) ; UTF-32 reste `binary` avec son encodage.
  - `diff/mod.rs` (J5b) : le texte « Fichier UTF-16 : affichage du texte en J9 » disparaît ; un patch d'encodage
    `utf-16*` s'affiche avec le bandeau « Encodage : UTF-16 LE » (ou BE) et sans boutons de bloc.
- [ ] **Step 1 : tests rouges** :
  - `encoding.rs` : `bom_before_nul` (UTF-16 LE avec BOM, plein de NUL → `utf-16le`, texte juste, pas binaire) ;
    `utf8_bom_kept` (BOM UTF-8 → `bom: true`, texte sans BOM ; `encode(.., "utf-8", true)` le remet) ;
    `cp1252_assumed` (`b"caf\xe9"` → « café », `windows-1252`, `assumed`) ; `forced_label` (`shift_jis` forcé ; label
    `nope` → `encoding_unknown`) ; `had_errors_reported` (UTF-8 forcé sur `b"\xff"` → `had_errors`) ;
    `utf16_written_by_hand` (`encode("aé\n", "utf-16be", true)` → `FE FF 00 61 00 E9 00 0A`) ;
    `unmappable_has_position` (`encode("a\nb€c", "iso-8859-1", false)` → `unmappable_character`, `line == 2`, `column
    == 2`, jamais d'octets `&#`) ; `utf32_is_binary`.
  - `tests/files.rs` : `decoded_size_bounded` (9 Mio d'octets `0xE9` sans BOM → `too_large` : le texte décodé dépasse
    10 Mio) ; `read_reopen_with_encoding` (`FileRead { encoding: "windows-1252" }` sur un UTF-8 → texte décodé en
    windows-1252).
  - `tests/git.rs` (J5b) : `diff_file_utf16_text` (fichier UTF-16 LE suivi, ligne changée → `DiffPatch.text`
    contient `-ancien` et `+nouveau`, `encoding == "utf-16le"`, `hunks` vide).
  - `diff/mod.rs` : `utf16_patch_shows_text` (faux démon : patch `utf-16le` → texte affiché, bandeau d'encodage, aucun
    bouton de bloc ; l'ancien message absent).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 bom_ utf8_bom cp1252 forced_label had_errors utf16 unmappable utf32 decoded_size read_reopen
  diff_file_utf16 decode_utf8` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : encodages ; le diff montre enfin l'UTF-16 ».

### Task 5 : `FileWrite` — fins de ligne, ligne finale, cible résolue, voisin ou sur place, `read_only`, base, registre

**Files :** Create `crates/nyris-daemon/src/files/write.rs` ; Modify `crates/nyris-daemon/src/{files/mod.rs,server.rs}`
(`mutates()` gagne `FileWrite`) ; Test : `#[cfg(test)]` de `write.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : `check_rel`, `root_of`, `resolve`, `write_allowed` (tâche 3), `encode` (tâche 4), `base_of`, `WriteGate`.
- Produces (en-tête : Orca `editor-self-write-registry.ts`) :
  - `pub(crate) fn apply_eol<'a>(text: &'a str, eol: &str, windows: bool) -> Cow<'a, str>` : `crlf` → tout `\n` non
    précédé de `\r` devient `\r\n` ; `lf` → `\r\n` devient `\n` ; `none` → `crlf` si `windows`, sinon `lf` ; `mixed` →
    inchangé (les lignes neuves de gpui-base sont déjà en `\n`) ;
  - `pub(crate) fn with_final_newline<'a>(text: &'a str, eol: &str, windows: bool) -> Cow<'a, str>` : texte non vide qui
    ne finit pas par `\n` → la fin du fichier ajoutée (`\r\n` pour `crlf`, sinon `\n` ; `none` → celle de l'OS) ;
  - `pub(crate) enum Strategy { Sibling, InPlace }` ; `pub(crate) fn strategy(nlink: u64, owner: u32, own_uid: u32,
    dir_writable: bool) -> Strategy` (pure ; Windows : toujours `Sibling`) ;
  - `pub(crate) fn base_matches(expected: &v1::FileBase, path: &Path) -> Result<(), ()>` : taille, `mtime_ns`, inode
    d'abord, puis l'empreinte ;
  - `pub(crate) struct SelfWrites` (chemin absolu → `(sha256, Instant)`) : `note(&self, path, sha)`, `is_self(&self,
    path, sha) -> bool` (vrai à moins de 3 s ; entrées périmées purgées à la lecture) ; champ `State.self_writes`.
  - `pub(crate) async fn write(state, conn, req: v1::FileWrite) -> Result<v1::FileWritten, v1::Error>` (sous la
    barrière d'écriture, en `spawn_blocking`) dans cet ordre : garde (`check_rel`, `resolve`, `write_allowed`) ; texte
    > 10 Mio → `too_large` ; `apply_eol`, puis `with_final_newline` si `final_newline` ; `encode` ; cible absente :
    `expected_base` posé → `file_not_found`, sinon création ; `create_only` et cible présente → `already_exists` ; cible
    sans droit d'écriture pour l'utilisateur et `!overwrite_read_only` → `read_only` ; `expected_base` posé et
    `base_matches` en échec → `changed_on_disk` ; `Sibling` : voisin `.<nom>.nyris-tmp-<ms>` dans le dossier de la cible
    (`O_CREAT | O_EXCL | O_NOFOLLOW`, mode copié de la cible, `sync_all`), `rename` sur la cible ; `InPlace` : ouverture
    `O_TRUNC` de la cible, écriture, `sync_all` ; `overwrite_read_only` : droit d'écriture ajouté le temps d'écrire,
    mode d'origine remis ; `SelfWrites::note` ; rend la nouvelle base et `disk_path`. Échec en cours → voisin effacé.
- [ ] **Step 1 : tests rouges** :
  - `write.rs` : `crlf_kept_after_enter_and_paste` (texte lu `"a\r\nb\r\n"` ; tampon `"a\r\nX\nb\r\nY\nZ\n"` (Entrée de
    gpui-base, collage LF) avec `eol = crlf` → `"a\r\nX\r\nb\r\nY\r\nZ\r\n"`) ; `lf_kept_after_crlf_paste`
    (`"a\nP\r\nQ\n"`, `lf` → `"a\nP\nQ\n"`) ; `mixed_written_as_is` ; `none_takes_os_rule` (`windows = true` → `\r\n`) ;
    `final_newline_in_file_eol` (`"a\r\nb"`, `crlf` → `"a\r\nb\r\n"` ; `""` reste `""`) ; `strategy_rules` (nlink 2 →
    `InPlace` ; autre propriétaire → `InPlace` ; dossier non inscriptible → `InPlace` ; sinon `Sibling`) ;
    `self_writes_expire` (`tokio::time::pause`, 3,1 s → `is_self` faux).
  - `tests/files.rs` : `file_write_conflict` (lecture, puis un autre processus réécrit le fichier, puis `FileWrite`
    avec l'ancienne base → `changed_on_disk`, contenu de l'autre gardé ; même taille et même `mtime` forcé, contenu
    différent → refus par l'empreinte ; mode 0640 gardé après une écriture acceptée) ; `file_write_links`
    (`CLAUDE.md -> AGENTS.md` : écrire `CLAUDE.md` met à jour `AGENTS.md`, `CLAUDE.md` reste un lien ; fichier à deux
    liens physiques écrit sur place, l'autre lien voit le texte ; fichier 0444 → `read_only` ; puis
    `overwrite_read_only` → écrit, mode 0444 gardé) ; `outside_link_needs_allow` (lien vers un fichier hors de l'espace :
    connexion `Desktop` sans `allow_outside` → `outside_workspace` ; avec → écrit ; connexion `Cli` qui déclare
    `files.write_outside` et pose `allow_outside` → `outside_workspace`) ; `write_text_bound` (10 Mio + 1 →
    `too_large`) ; `create_only_exists` ; `no_tmp_left_behind` (écriture refusée par la base → aucun `.nyris-tmp-` dans
    le dossier).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  crlf_kept lf_kept mixed_written none_takes final_newline strategy_rules self_writes file_write outside_link
  write_text create_only no_tmp` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows (les branches `#[cfg(unix)]` de `strategy` et du mode s'y
  compilent sans avertissement).
- [ ] **Step 5 :** commit « fichiers : écriture gardée (fins de ligne, liens, droits, base) ».

### Task 6 : aides de J3d partagées, parcours de fichiers neuf, `DirList`

**Files :** Create `crates/nyris-daemon/src/files/{walk.rs,dir.rs}` ; Modify `crates/nyris-daemon/src/{projects/
scan.rs,files/mod.rs}` ; Test : `#[cfg(test)]` de `walk.rs`, `dir.rs`, `scan.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : `scan::{open_regular, gitignore, Walked::ignored, SKIPPED, WALK_BUDGET}` (J3d), `resolve` (tâche 3).
- Produces :
  - `scan.rs` (J3d) : `gitignore` et `SKIPPED` passent `pub(crate)` ; le cache de `Walked.rules` devient `pub(crate)
    struct IgnoreCache(RwLock<HashMap<PathBuf, Option<Arc<Gitignore>>>>)` avec `pub(crate) fn ignored(&self, root:
    &Path, path: &Path, is_dir: bool) -> bool` (le `.gitignore` le plus proche qui dit quelque chose, comme
    `Walked::ignored`, appliqué aux fichiers aussi) ; `walk_until` s'en sert, son comportement ne change pas (les tests
    de J3d restent verts sans changement).
  - `walk.rs` : `pub(crate) struct WalkEnd { pub timed_out: bool, pub stopped: bool }` ; `pub(crate) fn walk_files(root:
    &Path, under: Option<&Path>, deadline: Instant, stop: &(dyn Fn() -> bool + Sync), cache: &IgnoreCache,
    with_ignored: bool, visit: &mut dyn FnMut(&str /* relatif, `/` */) -> bool /* continuer */) -> WalkEnd` :
    `WalkBuilder` avec `standard_filters(false)`, `follow_links(false)`, sans profondeur maximale ; dans `filter_entry` :
    `.git` écarté, dossier dont le nom est dans `SKIPPED` écarté, ignoré par `cache` écarté sauf `with_ignored` ;
    fichiers cachés gardés ; seuls les fichiers ordinaires et les liens sont visités (jamais ouverts ici) ; échéance et
    arrêt vérifiés à chaque entrée.
  - `dir.rs` (en-tête : Orca `directory-listing-budget.ts`, `file-dir-page.ts`) : `pub(crate) const PAGE: usize = 5_000;
    pub(crate) const MAX_ENTRIES: usize = 100_000;` ; `pub(crate) fn natural_cmp(a: &str, b: &str) -> Ordering` (suites
    de chiffres comparées en nombre, le reste sans casse, puis octet par octet) ; `pub(crate) fn list_dir(dir: &Path,
    root: &Path, cache: &IgnoreCache, show_ignored: bool, offset: usize, page: usize, max: usize) -> io::Result<
    v1::DirEntries>` (dossiers d'abord ; lien suivi pour savoir s'il mène à un dossier ; lien vers un dossier ancêtre
    canonique → `loop: true`) ; `DirList` (bras 195) hors barrière, en `spawn_blocking`.
- [ ] **Step 1 : tests rouges** :
  - `scan.rs` : les tests de J3d inchangés et verts ; `ignore_cache_files` (`*.log` dans `.gitignore` → `a.log`
    ignoré, `a.rs` non ; règle d'un sous-dossier plus proche gagne).
  - `walk.rs` : `walk_includes_hidden_skips_git_and_skipped` (`.env`, `.github/x.yml` visités ; `.git/HEAD`,
    `node_modules/a.js`, `dist/b.js` non) ; `walk_respects_gitignore` (et `with_ignored = true` les rend) ;
    `walk_fifo_gitignore_no_hang` (`.gitignore` FIFO → parcours fini en moins de 2 s) ;
    `walk_devzero_link_not_read` (`.gitignore` lien vers `/dev/zero` → fini, règles absentes) ; `walk_stops_at_deadline`.
  - `dir.rs` : `natural_order` (`a2 < a10`, `B < c`, dossiers d'abord) ; `pages_and_cap` (`list_dir` avec `page = 3`,
    `max = 5` sur 7 entrées → 3, puis 2 et `truncated`) ; `symlink_loop_cut` (`a/b -> ..` → `loop: true`) ;
    `ignored_flag_or_hidden` (`show_ignored` vrai → entrée `ignored: true` ; faux → absente).
  - `tests/files.rs` : `dir_list_pages` (5 001 fichiers → `next_offset == 5000`, puis la dernière entrée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 scan::
  ignore_cache walk_ natural_order pages_and symlink_loop ignored_flag dir_list` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : parcours neuf sur les aides de J3d, liste des dossiers ».

### Task 7 : `FileWatch`, `FileUnwatch`, `FilesChanged`

**Files :** Create `crates/nyris-daemon/src/files/watch.rs` ; Modify `crates/nyris-daemon/src/{files/mod.rs,server.rs}`
(libération à la fermeture d'une connexion) ; Test : `#[cfg(test)]` de `watch.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : `notify` 9 (`RecommendedWatcher`, `Watcher::update_paths(Vec<PathOp>)`), `resolve`, `SelfWrites::is_self`
  (tâche 5), `base_of`, `ConnHandle.id`, `publish` des événements.
- Produces (en-tête : Orca `editor-external-watch-path-index.ts`) :
  - `pub(crate) const BATCH: Duration = Duration::from_millis(100);`
  - `pub(crate) struct Watches` (champ `State.watches`) : par dossier absolu, `(espace, racine, dossier relatif)`, les
    noms suivis (`None` = tout le dossier) et le compte par connexion ; `watch(&self, conn: u64, refs:
    &[v1::FileRef]) -> Result<(), v1::Error>` (fichier → son dossier parent avec filtre de nom ; dossier → lui-même,
    tous les noms) ; `unwatch(&self, conn, refs)` ; `release_conn(&self, conn)`. Un dossier n'a qu'une surveillance
    `NonRecursive`, ôtée quand plus personne ne le suit.
  - `pub(crate) struct Pending` (pure) : `add(&mut self, dir, now)`, `take_due(&mut self, now) -> Vec<PathBuf>` (tout
    ce qui attend depuis `BATCH`, en un lot) ; les ajouts et retraits partent en **un** `update_paths` par lot.
  - Événements de `notify` regroupés par dossier pendant `BATCH` ; `FilesChanged { workspace_id, root, changes }` avec
    `kind` (`created`, `modified`, `deleted` ; un `rename` donne `deleted` pour l'ancien nom et `created` pour le
    nouveau) et, pour un fichier suivi par son nom, `base` relue (empreinte) ; changement dont `SelfWrites::is_self` est
    vrai → omis. `ENOSPC` d'inotify (limite) → `watch_limit` à la requête.
- [ ] **Step 1 : tests rouges** :
  - `watch.rs` : `batch_adds_once` (`tokio::time::pause` ; trois `add` en 50 ms → un seul lot à 100 ms) ;
    `file_and_dir_share_watch` (un fichier de `src/` et `src/` lui-même → une surveillance, deux filtres) ;
    `watch_limit_coded` (`notify::ErrorKind::MaxFilesWatch` → `watch_limit` ; aucune surveillance partielle gardée).
  - `tests/files.rs` : `file_watch_atomic_replace` (fichier suivi remplacé par écriture d'un voisin puis `rename` →
    `FilesChanged` `modified` (ou `deleted` puis `created`) avec la nouvelle base ; un second remplacement est encore
    rapporté) ; `file_self_write_not_external` (`FileWrite` du démon → aucun `FilesChanged` pour ce chemin dans les
    500 ms) ; `file_watch_dirs_not_recursive` (dossier `a/` suivi : fichier créé dans `a/` → rapporté ; dans `a/b/` →
    rien) ; `watch_released_on_disconnect` (connexion fermée → la surveillance du dossier ôtée, une nouvelle création
    dans le dossier ne produit rien) ; `files_changed_needs_cap` (client sans `files.v1` → rien reçu).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  batch_adds file_and_dir watch_limit file_watch file_self_write watch_released files_changed_needs` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : surveillance des dossiers parents, événements regroupés ».

### Task 8 : `FileOp` et corbeille de Nyris (restauration, purge)

**Files :** Create `crates/nyris-daemon/src/files/{ops.rs,trash.rs}`, `crates/nyris-daemon/src/db/files.rs` ; Modify
`crates/nyris-daemon/src/{files/mod.rs,server.rs,db.rs,main.rs}` (purge au démarrage) ; Test : `#[cfg(test)]` de
`ops.rs`, `trash.rs`, `db/files.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : garde (tâche 3), `WriteGate` et `mutates()` (`FileOp`, `FileTrashRestore`), table `file_trash` (tâche 2),
  `Paths` (`NYRIS_HOME`).
- Produces :
  - `db/files.rs` : `TrashRow { id, workspace_id, original_path, trash_path, kind, deleted_at }` ; `Db::trash_add`,
    `trash_list(workspace_id: &str)` (vide = toutes, les plus récentes d'abord), `trash_get(id)`, `trash_remove(id)`,
    `trash_older_than(ms) -> Vec<TrashRow>`.
  - `ops.rs` : `pub(crate) fn free_name(dir: &Path, name: &str) -> String` (« a.txt » pris → « a (2).txt », puis « a
    (3).txt » ; dossier « src (2) ») ; `pub(crate) async fn run(state, conn, op: v1::FileOp) -> Result<v1::FileOpResult,
    v1::Error>` : `create_file` (`O_EXCL`, texte initial, pris → `already_exists`) ; `create_dir` ; `rename` (un seul
    composant `Normal` ; cible prise par un autre fichier → `already_exists` ; même inode, casse seule changée →
    permis) ; `move_to` (dans un dossier ; un dossier dans lui-même ou un de ses descendants → `path_invalid` ; pris →
    `already_exists`) ; `copy_to` (récursif, liens copiés comme liens, nom pris → `free_name`) ; `copy_in` (sources
    absolues de l'utilisateur, fichiers et dossiers copiés dans `ref`, nom pris → `free_name`) ; `trash`. Source et
    cible passent `write_allowed`. Rend les chemins créés (relatifs).
  - `trash.rs` : `pub(crate) const KEEP: Duration = 7 jours` ; `pub(crate) fn move_or_copy(src: &Path, dst: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()>` (`rename`, puis copie récursive et suppression
    de la source si l'erreur est `CrossesDevices`) ; `pub(crate) async fn trash(state, r: &Resolved, workspace_id: &str)
    -> Result<String /* id */, v1::Error>` (dossier `<NYRIS_HOME>/trash/<ms>-<8 hex>/<nom>`, ligne ajoutée ; échec →
    `trash_failed`) ; `restore(state, id) -> Result<v1::FileOpResult, v1::Error>` (chemin d'origine, ou `free_name` s'il
    est pris ; dossiers parents recréés ; espace disparu → `file_not_found`) ; `pub(crate) fn purge(db: &Db, home: &Path,
    now_ms: i64)` (lignes de plus de 7 jours : leur dossier effacé, la ligne retirée ; rien d'autre n'est lu ni effacé
    sous `trash/`). Bras 199, 200.
- [ ] **Step 1 : tests rouges** :
  - `ops.rs` : `free_name_rules` ; `move_into_itself_refused`.
  - `trash.rs` : `exdev_falls_back_to_copy` (`rename` injecté qui rend `CrossesDevices` → copie faite, source effacée).
  - `tests/files.rs` : `file_trash_restore` (fichier et dossier mis à la corbeille, listés, restaurés ; nom d'origine
    repris entre-temps → « nom (2) » ; ligne de 8 jours → purgée au démarrage du démon, son dossier effacé ; un dossier
    étranger posé sous `trash/` reste) ; `case_only_rename_allowed` (`readme.md` → `README.md` accepté) ;
    `copy_in_name_taken_gets_2` ; `ops_refuse_outside` (renommer à travers un lien vers l'extérieur →
    `outside_workspace`) ; `copy_to_duplicates` (« a.rs » copié dans son dossier → « a (2).rs »).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  free_name move_into exdev file_trash case_only copy_in ops_refuse copy_to` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : opérations et corbeille de Nyris ».

### Task 9 : inventaire, `FileSearch` sur la recherche de J7d généralisée, `ChatMentionSearch` branché dessus

**Files :** Create `crates/nyris-daemon/src/files/inventory.rs` ; Modify `crates/nyris-daemon/src/{chat/mentions.rs,
chat/mod.rs,scm/mod.rs,files/{mod.rs,watch.rs}}` ; Test : `#[cfg(test)]` de `inventory.rs`, `tests/files.rs`,
`tests/chat_composer.rs` (J7d).

**Interfaces :**
- Consumes : `mentions::{parse_ls_files, search, MAX_PATHS, MAX_RESULTS, Mentions}` (J7d), `GitCmd` (file
  `Interactive`, arguments neutres de J5a), `walk_files` (tâche 6), l'endroit où `Scm` publie `GitChanged`, `Watches`
  (tâche 7).
- Produces :
  - `inventory.rs` (le code de `chat/mentions.rs` y déménage ; `mentions.rs` ne garde que `Chats::mention_search`) :
    `pub(crate) const MAX_PATHS: usize = 200_000;` ; `pub(crate) struct Inventory` (par espace `Arc<Vec<String>>` et
    `truncated`, construit à la première demande, une construction à la fois par espace) ; `invalidate(&self,
    workspace_id)` ; `pub(crate) async fn paths(&self, state, workspace_id) -> Result<(Arc<Vec<String>>, bool),
    v1::Error>` : espace git → `git ls-files -co --exclude-standard -z` (`parse_ls_files`, dossiers déduits gardés) ;
    espace dossier → `walk_files` (10 s, `WALK_BUDGET`), dossiers déduits de même ;
  - `pub(crate) fn search(paths: &[String], query: &str, limit: u32, recent: &[String], files_only: bool) ->
    Vec<v1::Mention>` : les chemins de `recent` présents dans l'inventaire et qui correspondent à la requête d'abord,
    dans l'ordre donné ; puis la règle de J7d (score, bonus du nom, le plus court à égalité ; requête vide : modifiés
    d'abord puis alphabétique) ; `files_only` écarte les dossiers ;
  - `FileSearch` (bras 201) : `files_only = true`, `limit` 0 → 50, plafonné à 200 ; `truncated` de l'inventaire ;
    `ChatMentionSearch` (J7d) : même inventaire, `recent` vide, dossiers gardés (comportement de J7d inchangé) ;
  - invalidation : là où J7d appelait `mentions.invalidate` (`GitChanged` `status`), et sur un `FilesChanged` d'un
    espace dossier ; jamais de reconstruction par événement (paresseuse).
- [ ] **Step 1 : tests rouges** :
  - `inventory.rs` : `recent_first` (`recent = ["b/z.rs"]`, requête `z` → `b/z.rs` en tête, puis les autres par score) ;
    `files_only_for_quick_open` ; `truncated_over_cap` (`parse_ls_files` avec un plafond de 3 sur 5 chemins →
    `truncated`) ; les tests de J7d (`search_prefers_file_name`, `empty_query_modified_first`) déménagés, verts.
  - `tests/files.rs` : `file_search_shared_with_mentions` (dépôt réel : un fichier non suivi trouvé par `FileSearch` et
    par `ChatMentionSearch` ; un fichier ignoré par aucun des deux ; un seul `git ls-files` pour les deux, compté par le
    journal de `GitCmd` de test) ; `folder_workspace_inventory_walks` (espace dossier : `.env` trouvé, `node_modules/x`
    non) ; `inventory_lazy_after_change` (fichier ajouté puis `GitChanged` → la recherche suivante le trouve).
  - `tests/chat_composer.rs` (J7d) : inchangés, verts.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  recent_first files_only truncated_over search_prefers empty_query file_search folder_workspace inventory_lazy
  mention_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : inventaire partagé, Quick Open dans le démon ».

### Task 10 : `TextSearch` (inventaire ou parcours, `regex`, 3 fils, flux, annulation)

**Files :** Create `crates/nyris-daemon/src/files/search.rs` ; Modify `crates/nyris-daemon/Cargo.toml` (`globset =
"0.4.22"`), `Cargo.lock`, `crates/nyris-daemon/src/{files/mod.rs,server.rs}` (registre libéré à la fermeture d'une
connexion) ; Test : `#[cfg(test)]` de `search.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : `Inventory::paths` (tâche 9), `walk_files`, `IgnoreCache` (tâche 6), `open_regular`, `ConnHandle.tx`
  (envoi direct, comme `AppRelay` de J8a).
- Produces (en-tête : Orca `src/main/ripgrep/`, `SEARCH_MAX_RESULTS`) :
  - `pub(crate) const MAX_RESULTS: u32 = 2_000; pub(crate) const THREADS: usize = 3; pub(crate) const PREVIEW: usize =
    240; pub(crate) const FLUSH: Duration = Duration::from_millis(50);`
  - `pub(crate) fn matcher(req: &v1::TextSearch) -> Result<regex::bytes::Regex, v1::Error>` (texte → `regex::escape` ;
    mot entier → `\b(?:…)\b` ; casse → `case_insensitive(!case_sensitive)` ; `size_limit` 1 Mio ; invalide →
    `search_invalid_regex` avec le message de `regex`) ; `pub(crate) fn globs(include: &[String], exclude: &[String]) ->
    Result<(Option<GlobSet>, Option<GlobSet>), v1::Error>` (un motif sans `/` vaut dans tout dossier : `**/` préfixé) ;
  - `pub(crate) struct Searches` (champ `State.searches`) : une recherche en cours par connexion ; une nouvelle
    `TextSearch` de la même connexion annule la précédente ; `cancel(&self, conn, id)` ; `release_conn(&self, conn)`.
  - `TextSearch` (bras 202) : erreurs de motif rendues tout de suite ; sinon `TextSearchStarted { search_id }`, puis en
    `spawn_blocking` : candidats = inventaire (espace git, `include_ignored` faux), sinon `walk_files` (`with_ignored =
    include_ignored`) ; `folder` restreint au préfixe ; filtres `include` / `exclude` ; `THREADS` fils tirent les
    candidats par un indice atomique, ouvrent par `open_regular` (lien final non suivi), sautent au-delà de 10 Mio et
    les binaires (NUL dans 8 Kio), cherchent ligne par ligne (`line` et `column` 1-based, colonne en caractères,
    aperçu de `PREVIEW` caractères au plus autour de l'occurrence, `preview_column` dedans) ; lots envoyés par
    `conn.tx` (`TextSearchHits`) toutes les `FLUSH` ; à `MAX_RESULTS` occurrences, `truncated` et arrêt ; fin →
    `done: true`, `total`, `files_searched`. Annulée → plus rien n'est envoyé. Jamais sous la barrière d'écriture.
  - `TextSearchCancel` (bras 203).
- [ ] **Step 1 : tests rouges** :
  - `search.rs` : `matcher_modes` (texte `a.b` ne trouve pas `axb` ; regex `a.b` le trouve ; mot entier `foo` ne trouve
    pas `foobar` ; casse) ; `invalid_regex_coded` (`(` → `search_invalid_regex`) ; `globs_without_slash_anywhere`
    (`*.rs` couvre `src/a.rs`).
  - `tests/files.rs` : `text_search` (espace git : `.git/info/exclude` respecté ; espace dossier : `.env` fouillé,
    `.git` et `node_modules` non ; binaire sauté ; 2 001 occurrences → 2 000, `truncated` ; annulation par
    `TextSearchCancel` → aucun lot après la réponse ; `.gitignore` FIFO et lien vers `/dev/zero` dans l'espace dossier
    → recherche finie en moins de 5 s) ; `new_search_cancels_previous` ; `results_only_to_requester` (une seconde
    connexion ne reçoit aucun `TextSearchHits`) ; `include_exclude_filters`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  matcher_modes invalid_regex globs_without text_search new_search results_only include_exclude` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : recherche de texte dans le démon ».

### Task 11 : éditeurs externes (`ExternalEditorList`, `ExternalEditorOpen`) et aides d'app « Ouvrir dans », « Ouvrir avec le système »

**Files :** Create `crates/nyris-daemon/src/files/external.rs`, `crates/nyris-app/src/external_open.rs` ; Modify
`crates/nyris-daemon/src/files/mod.rs`, `crates/nyris-app/src/{settings.rs,main.rs}` ; Test : `#[cfg(test)]` de
`external.rs`, `external_open.rs`, `tests/files.rs`.

**Interfaces :**
- Consumes : environnement de connexion de J2 (`terminals/login_env.rs`, celui que reçoivent les terminaux ; son
  `PATH`), `resolve` (tâche 3), genre effectif de la connexion (J8a), `Settings` (J2c1), `menu::confirm` (J3c),
  `cx.open_with_system` (gpui), `FileInfo.{launchable, local_path}` (tâche 1).
- Produces :
  - `external.rs` (en-tête : Orca `open-in-applications.ts`, `default-app-location-open.ts`) :
    - `pub(crate) fn valid_command(name: &str) -> bool` (`[A-Za-z0-9._-]{1,64}`, jamais de `/` ni d'espace) ;
    - `pub(crate) fn args_for(command: &str, path: &Path, line: u32, column: u32) -> Vec<OsString>` (pure) : `line == 0`
      → le chemin seul ; `code`, `cursor`, `windsurf` → `--goto <p>:<l>:<c>` ; `zed` → `<p>:<l>:<c>` ; `idea`,
      `webstorm`, `pycharm`, `rustrover`, `goland` → `--line <l> <p>` ; autre → le chemin seul ; `column == 0` → `:1` ;
    - `ExternalEditorList` (bras 204) : chaque commande valide cherchée dans le `PATH` de connexion → `found`, `path` ;
    - `ExternalEditorOpen` (bras 205) : connexion d'un autre genre effectif que `Desktop` → `invalid_argument` ;
      commande invalide → `invalid_argument` ; absente du `PATH` → `external_editor_missing` ; sinon lancée sans shell
      (`Command`, arguments de `args_for`, chemin absolu de la cible, dossier courant = racine, environnement de
      connexion, entrées et sorties nulles, détachée, jamais attendue).
  - `external_open.rs` (app) :
    - `pub(crate) struct OpenIn { pub label: String, pub command: String }` ; `pub(crate) const OPEN_IN_MAX: usize = 8;`
      `pub(crate) fn open_in_entries(settings: &Settings) -> Vec<OpenIn>` (`editor.openIn` de `settings.json` : liste
      d'objets `{label, command}` ; absent → `[{"VS Code", "code"}]` ; libellé ou commande vides écartés, doublons de
      commande écartés, 8 au plus, règle `normalizeOpenInApplications` d'Orca) ;
    - `pub(crate) fn available(entries: &[OpenIn], cx: &App) -> Vec<OpenIn>` (celles que le dernier
      `ExternalEditorList` de la connexion dit `found` ; relu à la connexion et à chaque changement des réglages) ;
    - `pub(crate) fn open_in(entry: &OpenIn, file: &v1::FileRef, line: u32, column: u32, cx: &mut App)` (erreur
      `external_editor_missing` → toast « <commande> introuvable dans le PATH ») ;
    - `pub(crate) fn open_with_system(info: &v1::FileInfo, window: &mut Window, cx: &mut App)` : `launchable` →
      `menu::confirm` « Ce fichier est un programme. L'ouvrir l'exécute. » (« Ouvrir », « Annuler ») avant
      `cx.open_with_system(local_path)` ; sinon directement.
- [ ] **Step 1 : tests rouges** :
  - `external.rs` : `args_for_each_family` (VS Code `--goto /w/a.rs:3:5` ; Zed `/w/a.rs:3:5` ; JetBrains `--line 3
    /w/a.rs` ; `nano` → chemin seul ; ligne 0 → chemin seul) ; `command_name_validation` (`code`, `idea64.exe` → vrai ;
    `/bin/rm`, `a b`, `""` → faux).
  - `tests/files.rs` : `list_marks_missing` (`PATH` de test avec un faux `code` exécutable → `found` ; `zed` → absent) ;
    `open_runs_with_goto` (le faux `code` écrit son `argv` dans un fichier → `--goto <espace>/a.rs:3:5`) ;
    `open_refused_from_cli` (connexion `Cli` → `invalid_argument`, rien lancé).
  - `external_open.rs` : `open_in_entries_normalized` (9 entrées → 8 ; libellé vide écarté ; doublon écarté ; absent →
    VS Code) ; au faux démon, `launchable_asks_first` (`launchable` → dialogue montré, rien ouvert avant « Ouvrir » ;
    non lançable → ouvert sans dialogue) ; `missing_editor_toast`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 args_for command_name list_marks open_runs open_refused open_in_entries launchable_asks
  missing_editor` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « fichiers : éditeurs externes, ouvrir avec le système sous confirmation ».

### Task 12 : bout en bout, mesure de Quick Open, notices, `features.md` (seule)

**Files :** Create `crates/nyris-daemon/tests/files_e2e.rs` ; Modify `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : `tests/files_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un scénario qui suit la promesse « Livré » de la spec, démon réel, dépôt git de test, deux connexions de
  bureau (l'une joue l'app, l'autre un second client).
- [ ] **Step 1 : test** `j9a_files_end_to_end` :
  - `FileRead` de `README.md` → texte, base ; `FileWatch` du fichier ;
  - un écrivain extérieur remplace `README.md` par `rename` → `FilesChanged` avec la nouvelle base ; `FileWrite` avec
    l'ancienne base → `changed_on_disk` ; avec la nouvelle → écrit, aucun `FilesChanged` de plus pour ce chemin ;
  - `DirList` de la racine (dossiers d'abord) ; `FileSearch { query: "read" }` → `README.md` en tête ;
  - `TextSearch` d'un mot présent dans deux fichiers → deux fichiers, `done` ; la seconde connexion ne reçoit rien ;
  - `FileOp { trash }` puis `FileTrashRestore` → fichier revenu ; `ExternalEditorList(["code"])` répond.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon --test files_e2e -- --test-threads=3` → PASS (sinon corriger la tâche en
  cause, pas le test).
- [ ] **Step 3 : mesure demandée par la spec** (§5.21, « à mesurer au plan ») : un test `#[ignore]`
  `quick_open_budget_100k` (inventaire synthétique de 100 000 chemins, 20 requêtes typiques) lancé **une fois** :
  `nice -n 10 cargo test -j 3 -p nyris-daemon --release -- --ignored quick_open_budget_100k --test-threads=1` ; le
  temps médian et le pire temps vont dans le rapport de la tâche et dans le message de commit. Au-delà de 30 ms, le
  rapport le dit ; aucun changement de code dans cette tâche.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : 10 Mio (`git-show-max-bytes.ts`), 3 s
  (`editor-self-write-registry.ts`), index des chemins surveillés (`editor-external-watch-path-index.ts`), 5 000 et
  100 000 (`directory-listing-budget.ts`, `file-dir-page.ts`), borne d'inventaire (`file-inventory-budget.ts`), 2 000
  (`src/main/ripgrep/`), « Ouvrir dans » (`open-in-applications.ts`), `--goto` (`default-app-location-open.ts`).
  `docs/features.md` : l. 512 `[x]` (« `notify` : FSEvents, inotify, ReadDirectoryChangesW, sans processus à part ») ;
  l. 513 `[~]` (« recherche dans le démon, vue en J9c ; routage WSL → J11 »).
- [ ] **Step 5 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows → verts.
- [ ] **Step 6 :** commit « J9a : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `NYRIS_HOME` et `HOME` de test, Nyris
lancé depuis `target/Nyris.app` : `nyris` est relié au démon ; un fichier windows-1252 réécrit par `FileWrite` reste en
windows-1252 (`file -I`) ; une recherche dans un worktree de tâche rend ses premiers résultats sans attente visible.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Onglet éditeur sur `FileRead`, `FileWrite`, `FileWatch` ; tampon par `disk_path` ; `AppCommand.open_file` servi par `nyris file open` | J9b |
| Brouillons, `EditorBuffersDirty`, blame, formateur, `.editorconfig` (bloc `editor.v1` de cette table) | J9b |
| Explorateur sur `DirList`, `FileWatch` des dossiers dépliés, `FileOp`, corbeille ; Quick Open sur `FileSearch` ; vue « Rechercher » sur `TextSearch` | J9c |
| Racine `notes` (`FILE_ROOT_NOTES`) pour les notes du flottant | J9d |
| `allow_outside` refusé sur une connexion distante (`HelloAck.link`) ; fichiers d'un hôte distant | J11 |
| Remplacer dans tous les fichiers (bases et brouillons à concevoir) | J14 |

## Self-review

- **Couverture de la spec** : §5.2 Adresse et garde, Écrire hors de l'espace → 1, 3, 5 ; Lire, `raw`, lançable → 3 ;
  Écrire (fins de ligne, où écrire, `read_only`, contrôle de base, registre) → 5 ; Lister → 6 ; Parcours → 6 ;
  Surveiller → 7 ; Opérations, corbeille → 8 ; Inventaire et Quick Open → 9 ; Fichiers libres → 1, 3 ; §5.3 → 4 (UTF-16
  dans le diff compris) ; §5.4 fins de ligne côté démon → 5 ; §5.9 recherche côté démon → 10 ; §5.15 → 11 ; §5.17 → 2 ;
  §5.18 ligne J9a → 1 ; §6 lignes J9a (garde, borne, encodages, fins de ligne, Quick Open, `file_write_conflict`,
  `file_write_links`, `file_read_raw`, `file_watch_atomic_replace`, `file_self_write_not_external`,
  `file_watch_dirs_not_recursive`, `file_trash_restore`, `file_search_shared_with_mentions`, `text_search`) → 3 à 10 ;
  §5.21 Quick Open mesuré → 12. Hors J9a et nommés : tout l'interface (J9b, J9c, J9d), `.editorconfig` et secrets (J9b).
- **Types** : `FileRef`, `FileBase`, `FileInfo`, `FileContent` (T1) repris en T3 à T11 ; `Resolved`, `write_allowed`
  (T3) repris en T5, T8 ; `encode` (T4) en T5 ; `IgnoreCache`, `walk_files` (T6) en T9, T10 ; `SelfWrites` (T5) en T7 ;
  `Inventory::paths` (T9) en T10 ; `OpenFileReq`, `open_file` (T1) et `external_open::*` (T11) repris par J9b et J9c.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs et assertions ; aucun corps de fonction, hormis l'ordre des contrôles de
  l'écriture que les tests ne fixent pas.
