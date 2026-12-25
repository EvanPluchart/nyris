# J7d — Composer : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J7 compte six plans, **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f** (spec §7). **J7d** (ce plan, 9 tâches)
part de `j3-projets` **après la fusion de J7b et de J7c**, et tourne **en parallèle de J7e** (ACP). Il complète le
composer :
- menus flottants (`@`, `/`, `#`) ;
- mentions de fichiers tenues par le démon ;
- commandes et skills des agents ;
- images collées ou glissées ;
- brouillons gardés par le démon et réserve ⌘S ;
- citation ;
- puces de contexte `#PR` et `@chat` ;
- ⌘↩ « Envoyer et suivant » ;
- clavier AZERTY et accessibilité.

**Goal :**
- `@` propose les fichiers et dossiers de l'espace, `/` les commandes et skills de l'agent, `#` les PR et issues,
  `@chat` les chats ;
- une image collée ou glissée part avec le message, dans les bornes de l'agent ;
- fermer l'app ne perd aucun brouillon ; ⌘S met un brouillon de côté et le rend ;
- « Citer » ajoute un passage d'une réponse au champ ;
- ⌘↩ envoie puis ouvre un chat neuf du même agent.

**Architecture :**
- **Démon**, dans `crates/nyris-daemon/src/chat/` :
  - `mentions.rs` : liste des fichiers par espace, recherche ;
  - `drafts.rs` : brouillons, réserve, fichiers joints ;
  - `chips.rs` : puces de contexte changées en blocs à l'envoi ;
  - `commands.rs` : liste neutre des commandes d'un chat.

  Chaque fichier est un bloc `impl Chats` à part : `chat/mod.rs` ne gagne que des lignes `mod`, le champ
  `Outgoing.attachments` et l'appel des puces dans `send`.
- **App**, dans `crates/nyris-app/src/chat/` :
  - `menu.rs` : liste flottante, déclencheurs, Échap, Tab ;
  - `attach.rs`, `stash.rs`, `quote.rs`, `chips.rs`.

  `composer.rs` (J7a, J7b) gagne les branchements.
- **`nyris-runtime/src/fuzzy.rs`** : `score` déplacé depuis `nyris-app/src/palette/fuzzy.rs`, pour le démon et l'app.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, `tempfile`, `uuid`, gpui
`=0.3.0`, gpui-kit `1.0.0`. Composants utilisés :
- `popover`, `list` ;
- `attachment` (gpui-component) ;
- `TextViewState::{selectable, selected_text}` (gpui-base) ;
- `LiveRegion` ;
- `CompletionProvider` d'`EditorState`, si J7a l'a choisi.

**Aucun crate nouveau.**

**Spec :** `docs/superpowers/specs/2026-12-24-j7-chat-design.md` (avec son « Errata (plan J7a) »). Sections utilisées :
- §5.10 (composer en entier), §5.18 (`chat_drafts`, `chat_stash`, `chat_queue.attachments`), §5.19 (ligne J7d) ;
- §5.20 (⌘↩, ⌘S, priorité d'Échap), §5.22, §5.23 ;
- §6 (lignes « brouillon et réserve bornés », « Tab avec la liste de mentions ouverte », « priorité d'Échap ») ;
- §7 « J7d » ; §8 (l. 368, 383 « nettoyage des fichiers du chat », 404, 406–408) ;
- §9 décision 15.

Plans précédents : `2026-12-24-j7a-socle-chat.md` (table des numéros, composer, `chat_drafts`) et
`2026-12-24-j7b-claude-cartes.md` (file, pilotage, Tab, suggestion, Échap des cartes).

**Sources (MIT) :**
- Orca, commit `aa011193` : `src/renderer/src/components/native-chat/` (composer, mentions, pièces jointes) ;
- T3Code :
  - `apps/web/src/promptStashStore.ts` (réserve, 100 entrées) ;
  - `apps/web/src/settleAndAdvance.ts` (⌘↩) ;
  - `apps/web/src/components/ThreadContextChip.tsx` (puces) ;
  - `docs/user/composer.md` (citer).

## Numéros (bloc J7d de la table de J7a, repris tel quel)

| Message | J7d |
|---|---|
| `Request` (oneof) | 138 `chat_mention_search`, 139 `chat_draft_set`, 140 `chat_stash` |
| `Response` (oneof) | 71 `chat_mentions`, 72 `chat_stash_list` |
| `Event` | aucun |
| Messages et enums créés par J7a (`Chat`, `ChatSend`, `UserItem`, `ChatCapabilities`) | champs **35–39** seulement |
| Messages et enums créés par J7d | les siens, numérotés depuis 1, valeurs préfixées |
| Migration | aucune (`chat_drafts`, `chat_stash`, `chat_queue.attachments` sont dans `0012`) |
| Capacité | aucune nouvelle : `chat.v1` |

J7e utilise le bloc 40–44 des mêmes messages et n'ajoute aucune requête.

## Partage des fichiers avec J7e (ACP, en parallèle)

J7e est un plan démon seul. Ses fichiers à lui : `chat/acp/*`, le catalogue des agents ACP, ses fixtures et son test
d'intégration. J7d n'y touche pas. Les fichiers que les deux plans modifient :

| Fichier | J7d possède | J7e possède |
|---|---|---|
| `proto/nyris/v1/chat.proto` | la section « J7d » en fin de fichier ; les champs 35–39 de `Chat`, `ChatSend`, `UserItem`, `ChatCapabilities` | la section « J7e » ; les champs 40–44 |
| `proto/nyris/v1/daemon.proto` | bras 138–140 de `Request`, 71–72 de `Response` | rien |
| `crates/nyris-daemon/src/chat/mod.rs` | les lignes `mod mentions; mod drafts; mod chips; mod commands;`, le champ `Outgoing.attachments`, l'appel `chips::expand` dans `send` | la ligne `mod acp;` et le bras qui choisit l'adaptateur ACP |
| `crates/nyris-daemon/src/server.rs` | bras 138–140 | rien (aucune requête) |
| `crates/nyris-daemon/src/db/chats.rs` | `draft_*`, `stash_*`, `QueueRow.attachments` | rien ; si J7e doit y écrire, il ajoute ses fonctions en fin de fichier sans toucher à celles-ci |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | ses entrées et ses lignes (368, 383, 404, 406–408) | les siennes (271, 276, 296, 366) |
| Tests d'intégration | `tests/chat_composer.rs` (nouveau) ; `tests/chat.rs` n'est pas touché | le sien |

Règles :
- **J7e lit `Outgoing` champ par champ** (`o.text`, `o.message_id`), jamais par une déstructuration exhaustive : J7d y
  ajoute `attachments`.
- **J7e ne crée aucun champ de liste de commandes** : la liste neutre est `Chat.commands` (J7d, tâche 3).
- **J7e met `ChatCapabilities.images` à faux** (sauf si J7d est déjà fusionné) : l'envoi d'images est en J7d, tâche 4.
- **Le second fusionné de J7d et J7e branche ACP sur le composer** :
  - `available_commands_update` → `commands::set` ;
  - `promptCapabilities.image` → `capabilities.images`, avec les bornes ACP ;
  - les images partent en blocs `image` de `session/prompt`.

  Si J7d fusionne en second, c'est l'étape 2 de la **tâche 9**. Si J7e fusionne en second, J7e le fait avec
  `commands::set` (tâche 3) et `drafts::read_image` (tâche 4).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9**, un seul agent lourd (J7e tourne à côté).

Chaque tâche porte son côté démon puis son côté app : les menus (1) servent aux tâches 2, 3 et 6, et le contrat de la
tâche 1 sert à toutes.

| Tâches | Fichiers touchés |
|---|---|
| 1 | `chat.proto` (section J7d), `daemon.proto`, `nyris-runtime/src/{client.rs,fuzzy.rs,lib.rs}`, `nyris-daemon/src/{server.rs,chat/mod.rs}`, `nyris-app/src/{palette/fuzzy.rs,chat/{menu.rs,composer.rs},keymap/defaults.rs}` |
| 2 | `chat/mentions.rs`, `scm/mod.rs` (une ligne), `nyris-app/src/chat/menu.rs` |
| 3 | `chat/commands.rs`, `chat/claude/convert.rs`, `chat/codex/*` (J7c), `nyris-app/src/chat/menu.rs` |
| 4 | `chat/drafts.rs`, `chat/{mod.rs,queue.rs}`, `chat/claude/convert.rs`, `chat/codex/*`, `db/chats.rs`, `nyris-runtime/src/paths.rs`, `nyris-app/src/chat/{attach.rs,composer.rs,rows.rs}` |
| 5 | `chat/drafts.rs`, `db/chats.rs`, `nyris-app/src/chat/{composer.rs,stash.rs}` |
| 6 | `chat/chips.rs`, `nyris-app/src/chat/{quote.rs,chips.rs,menu.rs,fork.rs}` |
| 7–8 | `nyris-app/src/chat/{composer.rs,view.rs}`, `keymap/defaults.rs` |
| 9 | `tests/chat_composer.rs`, branchement d'ACP si J7e est déjà fusionné, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J7d.

**Composer**
- **Tab** : liste de mentions ouverte → compléter ; sinon file (pendant un tour) ou suggestion (champ vide).
- **Priorité d'Échap** : liste flottante, puis carte ouverte (Non), puis interruption. Un Échap qui ferme la liste ne
  compte pas comme premier Échap du double Échap (J7b).
- **@ mentions** : fichiers et dossiers de l'espace (`ChatMentionSearch` : liste `git ls-files -co
  --exclude-standard`, gardée par espace et rafraîchie sur `GitChanged` de J5, recherche floue), insérés en `@chemin`.
- **/ commandes et skills** : listes de l'agent, et rien d'autre n'est inventé. Claude : `slash_commands` et skills ;
  Codex : skills insérées en `$nom`, et `/compact` → compactage ; ACP : `available_commands_update`.
- **Pièces jointes** : coller une image (dossier privé `mkdtemp`, effacé avec le chat), glisser une image ou un fichier
  (un fichier devient une mention). Claude : base64 ; Codex : `localImage` ; ACP : seulement si
  `promptCapabilities.image`. Aperçu par `attachment`.
- **Brouillons** : un par chat, gardé par le démon (`chat_drafts`, écrit 1 s après la dernière frappe).
- **Réserve** : ⌘S met le brouillon (texte et pièces jointes) de côté ; ⌘S sur un champ vide ouvre la liste ;
  100 entrées par espace, les plus anciennes partent.
- **Citer** : sélectionner un passage d'une réponse puis « Citer » l'ajoute au champ en bloc `>`.
- **Puces de contexte** : `#412` propose les PR et issues de l'espace (J5d), `@chat` les chats. À l'envoi, la puce
  devient un bloc ajouté au message :
  - PR = titre, état, vérifications et URL (jamais le corps : texte d'hébergeur) ;
  - chat = titre et dernière réponse (4 000 caractères au plus).
- **Envoyer et suivant** : ⌘↩ (`ctrl-enter` hors macOS, `PressEnter { secondary }`) envoie puis ouvre un chat neuf du
  même agent dans le même espace, champ prêt.
- **Données** : seul le texte tapé par l'utilisateur ou posé en brouillon pour qu'il le relise est gardé en base, et il
  est effacé avec le chat ou l'espace.

**Clavier**
- ⌘S / `ctrl-s` dans le contexte `ChatComposer` ; **aucun chord**.
- Les déclencheurs `@`, `/`, `#` se lisent sur le **texte inséré**, jamais sur une touche : AZERTY, IME et collage
  donnent le même résultat.

**Hérité de J7a et J7b**
- Les Global Constraints de J7a valent toutes : interdits de lecture, aucun réseau, faux agents, fixtures
  reconstituées, portes, machine, commits, C6.
- Les règles du composer de J7b restent vraies : ↩ pilote et Tab met en file pendant un tour, suggestion acceptée par
  Tab, double Échap.

## Review Focus

1. **Le démon ajoute au brouillon pendant que l'utilisateur tape** : reçu d'interruption, message non confirmé rendu au
   démarrage, ou un second client. Le champ ne doit jamais perdre ce qui est tapé, ni le texte ajouté par le démon :
   - `Chat.draft_rev` est comparé ;
   - si le champ vaut le brouillon connu, le texte ajouté est mis à la suite ;
   - sinon, la barre « Brouillon modifié ailleurs · Charger » apparaît.

   → `daemon_append_merges_into_typed_field` (Task 5).
2. **Un chemin de pièce jointe envoyé par le client** est un lien symbolique, un fichier qui n'est pas une image, un
   fichier trop gros ou un dossier. Le démon vérifie le type par les octets magiques, la taille et que c'est un fichier
   ordinaire sans suivre de lien, puis copie dans son dossier privé. Une pièce déjà importée est retrouvée par son `id`
   seul, jamais par un chemin du client (aucun `..`, aucun fichier d'un autre espace) → `import_rejects_symlink_dir_and_non_image` (Task 4).
3. **⌘S puis fermeture de l'app** avant l'effacement du brouillon. `stash_push` vide le brouillon dans la même
   transaction : jamais le même texte à la fois en réserve et en brouillon → `stash_push_clears_draft_atomically`
   (Task 5).
4. **Des réponses de recherche arrivent dans le désordre** pendant la frappe (liste reconstruite après un
   `GitChanged`). L'app numérote ses requêtes et ignore une réponse plus ancienne que la dernière montrée →
   `stale_mention_results_ignored` (Task 2).
5. **Liste ouverte pendant un tour** : Tab complète (pas de mise en file), Échap ferme la liste (pas d'interruption ni
   de premier Échap) → `tab_completes_not_queue`, `escape_closes_menu_first` (Task 1).

---

### Task 1 : contrat J7d ; `fuzzy` partagé ; menus flottants (déclencheurs, Échap, Tab)

**Files :**
- Modify :
  - `proto/nyris/v1/{chat.proto,daemon.proto}`, `crates/nyris-runtime/src/{client.rs,lib.rs}` ;
  - `crates/nyris-daemon/src/{server.rs,chat/mod.rs}` ;
  - `crates/nyris-app/src/{palette/fuzzy.rs,settings_window/keybindings.rs,chat/composer.rs,keymap/defaults.rs}`.
- Create : `crates/nyris-runtime/src/fuzzy.rs`, `crates/nyris-app/src/chat/menu.rs`.
- Test : `#[cfg(test)]` de `fuzzy.rs`, `menu.rs`, `composer.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes :
  - J7a : `Composer`, le choix du champ (en-tête de `composer.rs`), `ChatSend` ;
  - J7b : Échap des cartes, Tab (file, suggestion), `DOUBLE_ESCAPE` ;
  - `palette::fuzzy::{score, rank}` (J1b).
- Produces :
  - **`chat.proto`, section « J7d »** (messages de J7d, numérotés depuis 1) :
    - `Attachment { string id = 1; string path = 2; string mime = 3; uint64 bytes = 4; string name = 5; }` (`path` :
      dans le dossier privé du démon une fois importé, chemin d'origine à l'aller) ;
    - `ContextChip { oneof kind { uint64 pr = 1; uint64 issue = 2; string chat_id = 3; } }` ;
    - `ChatCommand { string name = 1; string description = 2; string insert = 3; }` (`insert` : `/nom`, `$nom`) ;
    - `Mention { string path = 1; bool dir = 2; }` ;
    - `ChatMentionSearch { string workspace_id = 1; string query = 2; uint32 limit = 3; }` ; `ChatMentions { repeated
      Mention items = 1; bool truncated = 2; }` ;
    - `ChatDraftSet { string chat_id = 1; string text = 2; repeated Attachment attachments = 3; uint64 base_rev = 4; }`
      (`base_rev` : la `draft_rev` sur laquelle l'app a écrit) ;
    - `enum StashOp { STASH_OP_UNSPECIFIED = 0; STASH_OP_PUSH = 1; STASH_OP_LIST = 2; STASH_OP_POP = 3; STASH_OP_DROP =
      4; }` ; `StashEntry { string id = 1; string text = 2; repeated Attachment attachments = 3; int64 created_at = 4; }` ;
    - `ChatStash { string workspace_id = 1; StashOp op = 2; string id = 3; string chat_id = 4; string text = 5;
      repeated Attachment attachments = 6; uint64 base_rev = 7; }` (`PUSH` porte lui-même le texte, les pièces et la
      `draft_rev` connue ; `POP` pose l'entrée en brouillon de `chat_id`) ; `ChatStashList { repeated StashEntry entries =
      1; }`.
  - **Champs J7d dans les messages de J7a** (bloc 35–39) :
    - `ChatSend` : `repeated Attachment attachments = 35; repeated ContextChip chips = 36;` ;
    - `Chat` : `repeated Attachment draft_attachments = 35; repeated ChatCommand commands = 36; uint64 draft_rev = 37;` ;
    - `UserItem` : `repeated Attachment attachments = 35;` ;
    - `ChatCapabilities` : `uint32 image_max_bytes = 35; uint32 image_max_count = 36;` (0 = pas d'image).
  - **`daemon.proto`** : `Request` 138 `chat_mention_search`, 139 `chat_draft_set`, 140 `chat_stash` ; `Response` 71
    `chat_mentions`, 72 `chat_stash_list`.
  - **`client.rs`** :
    - `chat_mention_search(&self, r) -> Result<v1::ChatMentions, ClientError>` ;
    - `chat_draft_set(&self, d) -> Result<(), _>` ;
    - `chat_stash(&self, s) -> Result<v1::ChatStashList, _>` (liste vide pour `PUSH` et `DROP`).

    Toutes exigent `CAP_CHAT`.
  - **`server.rs`** : bras 138–140 → `unsupported` jusqu'aux tâches 2 et 5 ; 139 et 140 dans `mutates()`.
  - **`chat/mod.rs`** : `Outgoing` gagne `attachments: Vec<v1::Attachment>` (vide jusqu'à la tâche 4) ; chaque
    constructeur de J7a et J7b est mis à jour (`grep -rn 'Outgoing {' crates`).
  - **`nyris-runtime/src/fuzzy.rs`** : `pub fn score(query: &str, candidate: &str) -> Option<u32>` et `fold`, déplacés
    sans changement. `palette/fuzzy.rs` garde `rank` et appelle `nyris_runtime::fuzzy::score` ; ses tests suivent la
    fonction.
  - **`chat/menu.rs`** (app) :
    - `pub(crate) enum Trigger { File, Command, WorkItem, Chat }` ;
    - `pub(crate) fn trigger_at(text: &str, caret: usize) -> Option<(Trigger, Range<usize>, String)>` (pur) :
      - `@` en début de mot → `File`, `@chat` exact → `Chat` ;
      - `/` en tout début du champ → `Command` ;
      - `$` en début de mot → `Command` (Codex) ;
      - `#` en début de mot → `WorkItem` ;
      - la requête court du déclencheur au caret, sans espace (`File` accepte les `/` du chemin).
    - `pub(crate) struct MenuState { trigger, range, items: Vec<MenuItem>, selected: usize, seq: u64 }` ;
      `pub(crate) struct MenuItem { label, detail, insert: String, chip: Option<v1::ContextChip> }`.
    - Rendu : `popover` ancré au caret (la position vient du champ : `CompletionProvider` si J7a a choisi
      `EditorState`, sinon les bornes du caret du `TextareaState`) ; 8 lignes visibles ; ↑ / ↓ ; ↩ ou Tab insère ;
      Échap ferme.
    - Insertion : remplace `range` par `insert` suivi d'une espace ; une puce est gardée à part dans `Composer.chips`.
  - **`composer.rs`** :
    - ordre de Tab : liste ouverte → compléter ; sinon les règles de J7b ;
    - ordre d'Échap : liste ouverte → fermer (le délai du double Échap repart de zéro) ; sinon les règles de J7b ;
    - ↩ avec une liste ouverte insère l'élément, sans envoyer.
- [ ] **Step 1 : tests rouges** :
  - `fuzzy.rs` : les tests de `palette/fuzzy.rs`, déplacés.
  - `menu.rs` :
    - `trigger_rules` (`@src/ma` → `File` « src/ma » ; `mail@x` → rien ; `/co` au début → `Command` ; `a /co` → rien ;
      `#41` → `WorkItem` ; `$sk` → `Command`) ;
    - `insert_replaces_range` ;
    - `arrow_keys_wrap`.
  - `composer.rs` :
    - `tab_completes_not_queue` (Review Focus 5, pendant un tour) ;
    - `escape_closes_menu_first` (Review Focus 5 : ni interruption ni sélecteur de retour) ;
    - `enter_inserts_with_menu_open`.
  - `client.rs` : `j7d_requests_need_chat_cap`.
  - `server.rs` : `j7d_arms_unsupported_until_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : contrat du composer et menus flottants ».

### Task 2 : @ mentions (`ChatMentionSearch`)

> **Amendement (J9)** : J9a (tâche 9) déplace l'inventaire et la recherche floue de `chat/mentions.rs` vers
> `files/inventory.rs` et généralise `search` (`limit`, `recent`, `files_only` passés par l'appelant) pour `FileSearch`
> (Quick Open) ; `ChatMentionSearch` garde exactement le comportement ci-dessous (dossiers compris, `recent` vide), et
> ses tests déménagent sans changer. Rien à changer dans cette tâche si elle est construite avant J9a.

**Files :**
- Create : `crates/nyris-daemon/src/chat/mentions.rs`.
- Modify : `crates/nyris-daemon/src/{server.rs,chat/mod.rs,scm/mod.rs}`, `crates/nyris-app/src/chat/{menu.rs,composer.rs}`.
- Test : `#[cfg(test)]` de `mentions.rs`, `menu.rs` ; `tests/chat_composer.rs` (créé).

**Interfaces :**
- Consumes : J5a `GitCmd`, `Admission` (file `Interactive`), le point où `Scm` publie `GitChanged` ; `fuzzy::score` ;
  `projects` (racine de l'espace).
- Produces :
  - **`mentions.rs`** :
    - `pub(crate) const MAX_PATHS: usize = 200_000;` ; `pub(crate) const MAX_RESULTS: u32 = 50;` ;
    - `pub(crate) fn parse_ls_files(z: &[u8], max: usize) -> (Vec<String>, bool /* tronqué */)` : chemins de
      `git ls-files -co --exclude-standard -z`, puis les dossiers déduits (suffixe `/`), triés, dédoublonnés ;
    - `pub(crate) fn search(paths: &[String], query: &str, limit: u32) -> Vec<v1::Mention>` : `score` sur le chemin
      entier, bonus si la requête touche le nom de fichier ; à égalité, le chemin le plus court ; requête vide → les
      fichiers modifiés d'abord (statut J5a), puis l'ordre alphabétique ;
    - `pub(crate) struct Mentions` : liste par espace (`Arc<Vec<String>>`), construite à la première recherche, une
      seule construction à la fois par espace ; `invalidate(&self, workspace_id)` ;
    - `Chats::mention_search(&self, r: v1::ChatMentionSearch) -> Result<v1::ChatMentions, v1::Error>` (bras 138) ;
      espace inconnu → `not_found`.
  - **`scm/mod.rs`** : là où `GitChanged { kinds: ["status"] }` est publié, `mentions.invalidate(workspace_id)` (une
    ligne).
  - **App** :
    - `Trigger::File` → `chat_mention_search` 120 ms après la dernière frappe ; `seq` croissant, une réponse d'un `seq`
      plus ancien que celui montré est ignorée ;
    - ligne de la liste : icône de fichier ou de dossier, nom, dossier parent atténué ;
    - insertion de `@chemin` (dossier : `@chemin/`).
- [ ] **Step 1 : tests rouges** :
  - `mentions.rs` :
    - `parse_ls_files_dirs_and_cap` ;
    - `search_prefers_file_name` (`mod` → `src/chat/mod.rs` avant `src/models/x.rs`) ;
    - `empty_query_modified_first`.
  - `tests/chat_composer.rs` :
    - `mention_search_lists_untracked_not_ignored` (dépôt réel : fichier non suivi présent, fichier de `.gitignore`
      absent) ;
    - `git_change_refreshes_list` (nouveau fichier, statut relu → présent).
  - `menu.rs` : `stale_mention_results_ignored` (Review Focus 4).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : mentions de fichiers ».

### Task 3 : / commandes et skills (`Chat.commands`)

**Files :**
- Create : `crates/nyris-daemon/src/chat/commands.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/chat/{mod.rs,claude/convert.rs,claude/mod.rs}`, l'adaptateur Codex de J7c
    (`crates/nyris-daemon/src/chat/codex/*`, relu avant d'y toucher) ;
  - app : `crates/nyris-app/src/chat/menu.rs`.
- Test : `#[cfg(test)]` de `commands.rs`, `convert.rs`, `menu.rs` ; `tests/chat_composer.rs`.

**Interfaces :**
- Consumes :
  - J7a `Out::Init` (`slash_commands`) et `capabilities.slash_commands` ;
  - J7c : sa lecture des skills de Codex et son geste de compactage (noms lus dans son plan et son code ; voir
    l'hypothèse des Merge notes) ;
  - fixture `init.json` de J7a.
- Produces :
  - **`commands.rs`** (neutre) : `pub(crate) fn set(model: &mut ChatModel, commands: Vec<v1::ChatCommand>)`. Trie par
    nom, dédoublonne, met `Chat.commands` et `capabilities.slash_commands` = liste non vide, puis publie
    `ChatsChanged`. **C'est la seule entrée pour tout adaptateur** (Claude, Codex, ACP).
  - **Claude** : `Init` → `set` des `slash_commands` (`insert` = `/nom`) et des skills de `init` s'il y en a (forme
    figée sur fixture ; `README` : « vérifier la clé des skills dans `system/init` »).
  - **Codex** : les skills lues par J7c → `insert` = `$nom` ; `/compact` (`insert` = `/compact`) ; un envoi dont le
    texte vaut exactement `/compact` passe par le compactage de J7c, pas par `turn/start`.
    **Amendement (pré-vol J7, C13)** : J7c (tâche 7) route déjà `/compact` vers `thread/compact/start` et garde les
    skills dans l'adaptateur. J7d n'ajoute **aucune** route ni test de routage : seulement les entrées `ChatCommand`
    (`$nom` pour chaque skill de J7c, `/compact`) par `commands::set`.
  - **App** : `Trigger::Command` filtre `Chat.commands` avec `fuzzy::score` (aucune requête au démon) ; ligne : nom et
    description. Sans commande, la liste ne s'ouvre pas.
- [ ] **Step 1 : tests rouges** :
  - `commands.rs` : `set_sorts_dedups_and_flags`.
  - `convert.rs` : `init_fills_commands`.
  - `tests/chat_composer.rs` : `codex_commands_listed` (faux serveur d'app de J7c : skills en `$nom` et `/compact`
    dans `Chat.commands`). **Amendement (pré-vol J7, C13)** : `codex_compact_routed` est retiré ; le routage est testé
    par `compact_command` de J7c.
  - `menu.rs` : `commands_filtered_locally` ; `no_menu_without_commands`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : commandes et skills des agents ».

### Task 4 : images et fichiers (coller, glisser, bornes par agent, dossier privé)

**Files :**
- Create : `crates/nyris-daemon/src/chat/drafts.rs`, `crates/nyris-app/src/chat/attach.rs`.
- Modify :
  - runtime : `crates/nyris-runtime/src/paths.rs` ;
  - démon : `crates/nyris-daemon/src/{chat/mod.rs,chat/queue.rs,chat/claude/convert.rs,db/chats.rs}`, l'adaptateur
    Codex de J7c ;
  - app : `crates/nyris-app/src/chat/{composer.rs,rows.rs}`.
- Test : `#[cfg(test)]` de `drafts.rs`, `attach.rs`, `convert.rs`, `db/chats.rs` ; `tests/chat_composer.rs`.

**Interfaces :**
- Consumes :
  - `terminal/clipboard.rs::save_pasted_image` (J2c : dossier `mkdtemp`, 0700) ;
  - `on_drop::<ExternalPaths>` (J2c) ;
  - J7a `user_line`, `QueueRow`, `queue_put`, `draft_append` ; J7b `queue_merge` ;
  - `paths::ensure_private_dir`.
- Produces :
  - **`paths.rs`** : `Paths::chat_files_dir(&self, workspace_id: &str) -> PathBuf` (`data_dir/chat-files/<espace>`),
    créé en 0700 par `ensure_private_dir`.
  - **`drafts.rs`** :
    - `pub(crate) fn sniff_image(head: &[u8]) -> Option<&'static str>` (PNG, JPEG, GIF, WebP par octets magiques) ;
    - `pub(crate) fn import(dir: &Path, src: &Path, max_bytes: u64) -> Result<v1::Attachment, v1::Error>` :
      - `symlink_metadata` : un fichier ordinaire seulement ;
      - taille ≤ `max_bytes`, et type reconnu par `sniff_image` ;
      - copie en `<dir>/<uuid v7>.<ext>`, `Attachment.id` = cet uuid ;
    - `pub(crate) fn resolve(dir: &Path, a: &v1::Attachment) -> Result<v1::Attachment, v1::Error>` : une pièce **déjà
      importée** (`id` non vide) est retrouvée par son `id` seul. Le démon vérifie que c'est un uuid v7, cherche
      `<dir>/<id>.<ext>` (fichier ordinaire présent) et **ignore le `path` du client** : aucun `..`, aucun fichier d'un
      autre espace. Une pièce sans `id` passe par `import` ;
      - erreurs `chat_attachment_invalid` (« Seules les images PNG, JPEG, GIF et WebP peuvent être jointes ») et
        `chat_attachment_too_large` (« Image trop grande pour Claude (7,1 Mio) », forme de la spec §5.5, unités
        binaires) ; **Amendement (pré-vol J7, C11)** : codes préfixés `chat_` comme la liste stable de la spec, et
        `attachment_too_many` devient `chat_attachment_too_many` partout dans ce plan ;
    - `pub(crate) fn read_image(a: &v1::Attachment) -> std::io::Result<(String /*mime*/, Vec<u8>)>` (pour tout
      adaptateur, ACP compris).
  - **Bornes par agent** (`ChatCapabilities.image_max_bytes`, `image_max_count`) :
    - Claude : 5 Mio, 20 images ;
    - Codex : 20 Mio, 20 images ;
    - ACP : posées au branchement (Task 9 ou J7e), 0 jusque-là.

    Valeurs choisies par le planificateur, vérifications manuelles du `README`.

    **Amendement (pré-vol J7, C12)** : J7d met aussi `capabilities.images` = vrai pour Claude et Codex avec ces
    bornes. Règle pour tout adaptateur : `images == (image_max_count > 0)`, vérifiée par le test `bounds_per_agent`.
  - **Envoi** :
    - `Chats::send` passe chaque `ChatSend.attachments` par `resolve` ou `import` (plus que `image_max_count` → `chat_attachment_too_many`) ;
    - `Outgoing.attachments` est rempli ;
    - `QueueRow` gagne `attachments: Vec<v1::Attachment>` (colonne JSON de `0012`), et chaque constructeur est mis à
      jour (`grep -rn 'QueueRow {' crates`) ;
    - `queue_merge` (J7b) joint aussi les pièces jointes ;
    - `draft_append` gagne `attachments: &[v1::Attachment]`, et ses appelants de J7a (non confirmés, reçu
      d'interruption) passent celles de la ligne ;
    - `UserItem.attachments` est posé.
  - **Claude** : `user_line` gagne `images: &[(String, Vec<u8>)]` → `message.content` = blocs `{"type":"image","source":
    {"type":"base64","media_type","data"}}` puis le bloc texte. La forme est figée sur fixture `user-image.jsonl`.
  - **Codex** : élément `{"type":"localImage","path"}` dans l'entrée de `turn/start` et de `turn/steer` (schéma
    généré de J7c).
  - **Nettoyage** : `Chats::workspace_deleted` (J7a) efface `chat_files_dir(espace)` après l'arrêt des processus.
    Les fichiers d'un chat vivent jusqu'à son espace (spec : « effacé avec le chat » ; un chat n'est effacé qu'avec
    son espace en J7).
  - **App `attach.rs`** :
    - coller une image (`ClipboardEntry::Image`) → `save_pasted_image` → pièce jointe ;
    - glisser une image → pièce jointe ; glisser un autre fichier sous la racine de l'espace → `@chemin` inséré ; hors
      de l'espace → le chemin cité en texte ;
    - aperçu en vignettes (`attachment`) au-dessus du champ, chacune focalisable, Suppr pour retirer, libellé
      « Image collée, 1,2 Mo » ;
    - sans `capabilities.images`, coller ou glisser une image affiche « <agent> ne reçoit pas d'images ici » ;
    - au-delà des bornes : message clair, la pièce n'est pas ajoutée ;
    - `rows.rs` : une `UserItem` montre ses vignettes.
- [ ] **Step 1 : tests rouges** :
  - `drafts.rs` :
    - `sniff_known_formats` ;
    - `import_rejects_symlink_dir_and_non_image` (Review Focus 2 ; plus `resolve` avec `id` inconnu, `id` qui n'est
      pas un uuid, et `path` `chat-files/<espace>/../../nyris.db` ignoré) ;
    - `import_too_large_message_exact` ;
    - `import_copies_into_private_dir` (0700, nom v7).
  - `convert.rs` : `user_line_with_image_exact`.
  - `chat/mod.rs` : `bounds_per_agent` (**Amendement (pré-vol J7, C12)** : Claude 5 Mio / 20 et Codex 20 Mio / 20,
    `images` vrai ; `images == (image_max_count > 0)`).
  - `db/chats.rs` : `queue_merge_joins_attachments` ; `draft_append_keeps_attachments`.
  - `tests/chat_composer.rs` :
    - `claude_receives_base64_image` (`in.jsonl` du faux) ;
    - `codex_receives_local_image` ;
    - `workspace_delete_removes_chat_files`.
  - `attach.rs` :
    - `paste_image_adds_thumbnail` ;
    - `drop_file_in_workspace_inserts_mention` ;
    - `no_images_capability_message` ;
    - `remove_with_delete_key`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : images jointes ».

### Task 5 : brouillons tenus par le démon (`ChatDraftSet`), réserve ⌘S (`ChatStash`)

**Files :**
- Create : `crates/nyris-app/src/chat/stash.rs`.
- Modify :
  - démon : `crates/nyris-daemon/src/{server.rs,chat/drafts.rs,db/chats.rs}` ;
  - app : `crates/nyris-app/src/{chat/composer.rs,keymap/defaults.rs,commands.rs,shell.rs}`.
- Test : `#[cfg(test)]` de `drafts.rs`, `db/chats.rs`, `composer.rs`, `stash.rs`, `shell.rs` ; `tests/chat_composer.rs`.

**Interfaces :**
- Consumes : J7a `chat_drafts`, `chat_stash`, `Chat.draft`, la règle « un `Chat.draft` non vide remplit le champ
  vide » ; tâche 4 (`import`).
- Produces :
  - **`db/chats.rs`** :
    - `Db::draft_set(&self, chat_id, text, attachments_json, at) -> rusqlite::Result<u64 /* rev */>` (texte vide et
      aucune pièce → ligne effacée) ;
    - **`draft_rev` = `chat_drafts.updated_at` en millisecondes**, rendu strictement croissant (`max(now, ancien + 1)`)
      à chaque écriture, `draft_append` compris : il survit au redémarrage du démon, sans migration. Brouillon absent
      → 0 ;
    - `Db::stash_push(&self, workspace_id, chat_id, text, attachments_json, base_rev, at) -> rusqlite::Result<Result<String
      /* id */, u64 /* rev courante */>>` : dans une transaction, `base_rev` est comparé à `draft_rev` (différent →
      rien n'est écrit), puis le texte envoyé va en `chat_stash` et le brouillon est effacé ; au-delà de 100 entrées
      pour l'espace, les plus anciennes sont effacées ;
    - `Db::stash_list(&self, workspace_id)` (récentes d'abord) ;
    - `Db::stash_pop(&self, id, chat_id, at)` (même transaction : l'entrée devient le brouillon, ajoutée par
      `"\n\n"` s'il en existe un) ;
    - `Db::stash_drop(&self, id)`.
  - **Bornes** : brouillon ≤ 256 Kio de texte → `draft_too_large` ; pièces jointes bornées comme à l'envoi.
  - **Bras 139** `Chats::draft_set` :
    - `base_rev` ≠ `draft_rev` → `draft_conflict`, et `Chat` (brouillon courant) renvoyé par `ChatsChanged` ;
    - sinon écriture, pièces importées (tâche 4), `ChatsChanged`.
  - **Bras 140** `Chats::stash` (`PUSH` : `base_rev` périmée → `draft_conflict`). Les fichiers joints restent dans `chat_files_dir(espace)` : la réserve est par espace.
  - **App `composer.rs`** :
    - `pub(crate) const DRAFT_DEBOUNCE: Duration = 1 s;` ; `chat_draft_set` 1 s après la dernière frappe, et tout de
      suite à la perte du focus ou à la fermeture de l'onglet ;
    - `pub(crate) fn merge_remote(field: &str, known: &str, remote: &str) -> Merge`, avec `pub(crate) enum Merge {
      Replace(String), Append(String), Conflict }` :
      - champ = brouillon connu → `Replace(remote)` ;
      - `remote` commence par `known` → `Append(reste)` ;
      - sinon `Conflict` → barre « Brouillon modifié ailleurs · Charger » (« Charger » remplace le champ) ;
    - `draft_conflict` → `merge_remote` avec le brouillon renvoyé.
  - **App `stash.rs`** :
    - ⌘S (`cmd-s` / `ctrl-s`, contexte `ChatComposer`) : champ non vide → `PUSH` avec le texte, les pièces et
      `base_rev`, en une requête ; champ vidé, annonce « Mis de côté » ; `draft_conflict` → `merge_remote`, rien n'est
      mis de côté ; champ vide → liste ;
    - liste : extrait de 80 caractères, nombre de pièces, âge ; Entrée → `POP` ; Suppr → `DROP` ; Échap ferme ;
    - commande `ChatStashList` « Brouillons mis de côté… » (palette).
- [ ] **Step 1 : tests rouges** :
  - `db/chats.rs` :
    - `stash_push_clears_draft_atomically` (Review Focus 3) ;
    - `stash_capped_at_100` ;
    - `stash_pop_appends_to_draft` ;
    - `draft_set_empty_deletes`.
  - `drafts.rs` : `draft_conflict_on_stale_rev` ; `draft_rev_survives_restart` (rev après réouverture de la base >
    rev d'avant) ; `stash_push_stale_rev_refused` ; `draft_too_large_refused`.
  - `tests/chat_composer.rs` : `draft_survives_app_close` (client fermé, rattaché → `Chat.draft` exact).
  - `composer.rs` :
    - `draft_written_after_one_second` (`advance_clock` 999 ms → rien ; 1 s → une requête) ;
    - `daemon_append_merges_into_typed_field` (Review Focus 1, les trois cas de `merge_remote`).
  - `stash.rs` : `cmd_s_pushes_or_lists` ; `pop_restores_attachments`.
  - `keymap/defaults.rs` : `cmd_s_bound_in_composer_no_chord`.
  - `shell.rs` : `every_command_is_wired` (décompte mis à jour pour `ChatStashList`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : brouillons gardés par le démon et réserve ».

### Task 6 : citer ; puces `#PR` et `@chat`

**Files :**
- Create : `crates/nyris-daemon/src/chat/chips.rs`, `crates/nyris-app/src/chat/{quote.rs,chips.rs}`.
- Modify : `crates/nyris-daemon/src/chat/mod.rs`, `crates/nyris-app/src/chat/{menu.rs,composer.rs,fork.rs,rows.rs}`.
- Test : `#[cfg(test)]` de ces fichiers ; `tests/chat_composer.rs`.

**Interfaces :**
- Consumes :
  - J5d : `Workspace.review`, `review_cache` (`db/forge.rs`), `work_item_search` (client) ;
  - J7a : `AgentStates` (chats de l'espace), la mémoire ou la transcription d'un chat ;
  - J7b `fork.rs` : menu contextuel d'un message ;
  - `TextViewState::{selectable, selected_text}`.
- Produces :
  - **`chips.rs`** (démon) :
    - `pub(crate) fn pr_block(r: &v1::ReviewSummary) -> String` : `[PR #412 · ouverte · vérifications : 3 réussies, 1
      en échec]`, puis le titre sur la ligne suivante, puis l'URL ; jamais le corps ;
    - `pub(crate) fn chat_block(title: &str, last_answer: &str) -> String` : `[Chat « titre »]`, puis la dernière
      réponse coupée à 4 000 caractères avec « … » ;
    - `pub(crate) async fn expand(chats: &Chats, ws: &str, text: &str, chips: &[v1::ContextChip]) -> Result<String,
      v1::Error>` : les blocs sont ajoutés après le texte, séparés par `"\n\n"`.
      - PR : `Workspace.review` si c'est la PR de l'espace, sinon `review_cache` de J5d (`db/forge.rs`). **Aucun appel
        réseau à l'envoi** : une PR absente des deux devient `[PR #412 introuvable]` ;
      - issue : titre, état, URL ;
      - chat : titre et dernier `AgentText` ;
      - une puce introuvable devient `[PR #412 introuvable]`, sans refuser l'envoi.
    - `pub(crate) fn neutralize(untrusted: &str) -> String` : `@` → `@` suivi de U+2060 (gluon de mots), et un `/` en
      début de ligne précédé de U+2060. Titres d'hébergeur et réponses d'un autre chat passent par là : le message de
      l'utilisateur ne peut pas porter `client_composed` (ses propres `@chemin` doivent être développés), donc un
      `@~/.ssh/…` dans un titre de PR ne doit pas devenir une mention.
    - Appelée par `Chats::send` avant `queue_put` : la file et le brouillon gardent le texte déjà développé.
  - **App** :
    - `Trigger::WorkItem` → `work_item_search(project_id, query, ["pr", "issue"])` (J5d), 150 ms après la frappe ;
    - `Trigger::Chat` → chats de l'espace dans `AgentStates` (titres) ;
    - la puce s'affiche au-dessus du champ (« PR #412 », « Chat : refonte »), focalisable, Suppr la retire ;
    - à l'envoi, `ChatSend.chips`.
  - **`quote.rs`** : `pub(crate) fn quote(text: &str) -> String`. Chaque ligne est préfixée par `> `, puis une ligne
    vide est ajoutée.
    - « Citer » (menu contextuel d'un message, ajouté à côté de « Copier » de J7b) prend le passage sélectionné, sinon
      tout le message.
    - Le texte est ajouté au champ et le focus va au champ.
    - Les rangées d'agent deviennent `selectable(true)`.
- [ ] **Step 1 : tests rouges** :
  - `chips.rs` (démon) :
    - `pr_block_exact` (corps absent même s'il est fourni) ;
    - `chat_block_cut_at_4000` ;
    - `missing_chip_kept_as_text` (PR absente du cache : aucun appel réseau) ;
    - `chip_text_neutralized` (titre « voir @~/.ssh/id » et ligne « /exit » neutralisés).
  - `tests/chat_composer.rs` : `chips_expanded_before_send` (`in.jsonl` du faux porte le bloc).
  - `quote.rs` : `quote_prefixes_lines`.
  - App : `quote_uses_selection_else_message` ; `work_item_menu_inserts_chip` ; `chip_removed_with_delete`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : citer et puces de contexte ».

### Task 7 : ⌘↩ « Envoyer et suivant »

**Files :**
- Modify : `crates/nyris-app/src/{chat/composer.rs,keymap/defaults.rs,commands.rs,shell.rs}`.
- Test : `#[cfg(test)]` de `composer.rs`, `shell.rs`.

**Interfaces :**
- Consumes : J7a `chat_create`, `open_chat`, `AgentLaunch { surface: CHAT }` ; `PressEnter { secondary: true }`.
- Produces :
  - `cmd-enter` (macOS) et `ctrl-enter` → `ChatSendAndNext` (contexte `ChatComposer`).
  - Comportement :
    - envoi comme ↩ (pilotage pendant un tour) ;
    - **si l'envoi réussit**, `chat_create` : même espace, agent, modèle et effort, niveau Défaut, prompt vide ; puis
      `open_chat` dans un nouvel onglet, focus dans son composer ;
    - un envoi refusé ne crée aucun chat, et le texte reste dans le champ.
- [ ] **Step 1 : tests rouges** :
  - `send_and_next_opens_new_chat` (requêtes `ChatSend` puis `ChatCreate`, nouvel onglet focalisé) ;
  - `failed_send_opens_nothing` ;
  - `send_and_next_bindings` (macOS et autres plates-formes, aucun chord) ;
  - `shell.rs` : `every_command_is_wired` (décompte mis à jour pour `ChatSendAndNext`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : envoyer et chat suivant ».

### Task 8 : clavier AZERTY, accessibilité du composer

**Files :**
- Modify : `crates/nyris-app/src/chat/{composer.rs,menu.rs,attach.rs,chips.rs,stash.rs,view.rs}`.
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Produces :
  - **AZERTY** : les déclencheurs se lisent sur le texte inséré (tâche 1). ⌘S, ⌘↩, Tab et Échap sont vérifiés avec
    la disposition AZERTY simulée (`@` direct, `#` par ⇧, `/` par ⇧ sous macOS) ; aucun raccourci de J7d ne dépend d'un
    caractère qui change de touche.
  - **Accessibilité** :
    - champ libellé « Message à <agent> » ;
    - la liste flottante annonce « 12 fichiers » à l'ouverture, puis l'élément choisi (« src/chat/mod.rs, 3 sur 12 ») ;
    - vignettes, puces et entrées de réserve ont un libellé et se retirent au clavier ;
    - ordre de focus : file (J7b), pièces jointes, puces, champ ; F6 entre zones (J1) ;
    - focus visible en ambre.
- [ ] **Step 1 : tests rouges** :
  - `azerty_triggers_from_text` ;
  - `azerty_shortcuts` ;
  - `menu_announces_count_and_selection` ;
  - `focus_order_composer` ;
  - `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « chat : clavier et accessibilité du composer ».

### Task 9 : bout en bout ; branchement d'ACP si J7e est fusionné ; notices ; `features.md`

**Files :**
- Modify : `crates/nyris-daemon/tests/chat_composer.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`,
  `crates/nyris-daemon/tests/fixtures/chat/README`.
- Si J7e est fusionné : son adaptateur ACP (`crates/nyris-daemon/src/chat/acp/*`), relu avant d'y toucher.
- Test : ceux de la tâche.

**Interfaces :**
- Consumes : tout J7d ; si J7e est fusionné, son adaptateur et sa lecture de `available_commands_update` et de
  `promptCapabilities`.
- Produces : le branchement d'ACP (Step 2) ; aucun autre code nouveau.
- [ ] **Step 1 : `chat_composer_app`** (démon réel, app sans tête, faux Claude) :
  - `@` → fichier inséré ;
  - `/` → commande ;
  - image collée envoyée ;
  - brouillon gardé après fermeture et réouverture ;
  - ⌘S puis ⌘S → entrée rendue ;
  - « Citer » ;
  - puce `@chat` développée ;
  - ⌘↩ → second chat ouvert.
- [ ] **Step 2 : branchement d'ACP** (seulement si J7e est fusionné avant J7d ; sinon J7e le fait, et cette étape est
  notée sans objet dans le rapport). **Amendement (pré-vol J7, C7)** : détection, comme J7b et J7c : juste avant de
  fusionner J7d, fusionner `j3-projets` dans la branche, puis `grep -q "model_choices = 40" proto/nyris/v1/chat.proto`
  (champ de J7e) : présent → faire ce branchement ; absent → sans objet, la tâche 8 Step 2 de J7e le fera :
  - `available_commands_update` → `commands::set` (`insert` = `/nom`) ;
  - `promptCapabilities.image` → `capabilities.images` vrai, bornes 5 Mio et 10 images ;
  - images envoyées en blocs `{"type":"image","mimeType","data"}` de `session/prompt` par `drafts::read_image`.

  Tests : `acp_commands_listed`, `acp_image_sent_only_with_capability` (faux agent ACP de J7e).
- [ ] **Step 3 : `README` des fixtures** : vérifications manuelles :
  - bornes d'images (Claude 5 Mio et 20, Codex 20 Mio et 20, ACP 5 Mio et 10) ;
  - clé des skills dans `system/init` ;
  - forme du bloc `image` de Claude en `stream-json`.
- [ ] **Step 4 : `THIRD_PARTY_NOTICES.md`** : Orca (composer, mentions, pièces jointes) ; T3Code (réserve, ⌘↩, puces,
  citer).
- [ ] **Step 5 : `docs/features.md`** :
  - cochées « J7d » : l. 404, 406, 407, 408 ;
  - annotées :
    - l. 368 « mentions, commandes, images, brouillons J7d ; correcteur → J14 » ;
    - l. 383 « nettoyage des fichiers du chat J7d ».
- [ ] **Step 6 :** portes complètes, CI verte ; commit « J7d : bout en bout, notices, features.md ».

## Merge notes

J7d part de `j3-projets` après J7b et J7c. Chaque implémenteur relit le fichier avant d'y toucher.

- Le partage avec J7e est détaillé plus haut (« Partage des fichiers avec J7e »).
- **`chat/mod.rs`** : `Outgoing.attachments` et `QueueRow.attachments` changent des constructeurs de J7a et J7b. La
  tâche qui change un type met à jour chaque constructeur (`grep`), et rien d'autre.
- **`composer.rs`** : J7a puis J7b l'ont écrit. J7d ajoute la liste, le brouillon, la réserve et ⌘↩, sans changer
  les règles de J7b. J7f y branchera « le brouillon suit la bascule ».
- **`palette/fuzzy.rs`** : `score` part vers `nyris-runtime` ; ses appelants (`palette/mod.rs` par `rank`,
  `settings_window/keybindings.rs`, et ceux de J4d s'ils existent : `grep -rn 'fuzzy::' crates`) passent par la
  nouvelle fonction.
- **Adaptateur Codex (J7c)** : J7d y ajoute `localImage`, les skills dans `Chat.commands` et le routage de `/compact`,
  sans changer le reste. **Hypothèse** : le plan J7c n'était pas publié quand ce plan a été écrit. On suppose que J7c
  lit les skills de Codex sans les exposer dans `Chat`, et qu'il ne route pas `/compact` depuis `ChatSend`. Si J7c
  le fait déjà (un champ de son bloc 30–34, ou une route), la tâche 3 reprend son champ ou sa route et n'ajoute que
  ce qui manque : jamais deux listes ni deux routes.

## Reports : où ils vont

| Report | Où |
|---|---|
| Commandes et images pour ACP | J7e, ou la tâche 9 Step 2 si J7d fusionne en second |
| Brouillon qui suit la bascule chat ↔ terminal | J7f |
| Effacement des fichiers d'un chat archivé seul | J7f (archivage) ; en J7d, avec l'espace |
| Vignettes des entrées de file (`QueueEntry` appartient à J7b) | plus tard, par un champ de J7b ; en J7d, les pièces partent avec l'entrée sans aperçu dans la file |
| Correcteur orthographique | J14 |
| « Demander dans un chat latéral » depuis une sélection | J10 |

## Décisions du planificateur

1. **Tâches complètes (démon puis app) dans l'ordre 1 → 9, un seul agent lourd** — pourquoi : la spec propose deux
   voies, mais les tâches d'app dépendent du contrat et des menus de la tâche 1 ; J7e tourne à côté.
2. **`Chat.commands` et `commands::set` neutres, ACP branché par le second fusionné ; pour J7d, la tâche 9 Step 2** —
   pourquoi : même règle que les cartes de J7b et J7c, et aucun champ en double entre J7d et J7e.
3. **Pièces jointes importées par le démon** dans `data_dir/chat-files/<espace>` (0700), effacées avec l'espace —
   pourquoi : le démon est le seul propriétaire de l'état ; il ne relit jamais un chemin du client au moment de
   l'envoi ; en J7, un chat n'est effacé qu'avec son espace. *Coût* : les images d'un chat archivé restent jusqu'à
   J7f.
4. **Bornes d'images** : Claude 5 Mio et 20, Codex 20 Mio et 20, ACP 5 Mio et 10 — pourquoi : limites publiques
   choisies par le planificateur, non vérifiées (prudence). Elles sont dans `ChatCapabilities` (l'app les montre) et
   listées pour vérification.
5. **Puces développées par le démon avant la file** — pourquoi : il a la revue (J5d) et la mémoire des chats ; la file
   et le brouillon gardent le texte final, rien n'est relu au moment du départ groupé.
6. **`draft_rev` et `merge_remote`** — pourquoi : le démon ajoute au brouillon (reçu, non confirmés) ; sans révision,
   l'écriture suivante de l'app effacerait l'ajout.
7. **`fuzzy::score` déplacé dans `nyris-runtime`** — pourquoi : un seul tri approximatif pour la palette et les
   mentions.
8. **Mentions limitées aux espaces git** — pourquoi : un espace de Nyris est un dépôt ou un worktree (J3) ;
   `ls-files` suit `.gitignore` sans code de plus.
9. **`/` ne déclenche qu'en tout début du champ, `$` et `@` en début de mot** — pourquoi : comme les deux CLI ; un `/`
   dans une phrase ou un chemin ne doit pas ouvrir de liste.

## Relecture du plan

- **Couverture de la spec** : les 9 lignes de §7 J7d ont chacune une tâche ; les règles du §5.10 (composer), du
  §5.20 (⌘↩, ⌘S, Échap) et du §5.23 sont dans les Global Constraints et les tests ; « brouillon et réserve bornés »
  (§6) → tâches 4 et 5.
- **Numéros** :
  - `Request` 138–140, `Response` 71–72 ;
  - champs 35–36 de `ChatSend`, 35–37 de `Chat`, 35 de `UserItem`, 35–36 de `ChatCapabilities` ;
  - messages de J7d numérotés depuis 1 ;
  - aucun champ dans les messages de J7b (`QueueEntry` reste à J7b).
- **Types** : `Attachment` (tâche 1) est repris par les tâches 4, 5 et 9 ; `commands::set` (3) par la tâche 9 et J7e ;
  `drafts::read_image` (4) par la tâche 9 et J7e ; `MenuState` (1) par les tâches 2, 3 et 6.
- **Review Focus** : chacun des cinq cas a son test dans la tâche qui le possède.
- **Proportion** : 9 tâches, comme la spec.
10. **Puces sans réseau à l'envoi et texte non fiable neutralisé** (`neutralize`) — pourquoi : un envoi ne doit pas
    attendre l'hébergeur, ni tomber hors ligne ; le message de l'utilisateur ne porte pas `client_composed`, donc un
    titre de PR ou la réponse d'un autre chat ne doit pas devenir une mention ni une commande.
11. **`draft_rev` = `chat_drafts.updated_at` (ms, strictement croissant)** et `PUSH` porteur de son texte — pourquoi :
    une révision en mémoire repartirait de zéro au redémarrage et laisserait passer une écriture périmée.

