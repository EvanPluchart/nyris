# J10d — Page Tâches : forges : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §10). **J10d** (ce plan,
**9 tâches**) part de `main` **après la fusion de J10a** (`2026-12-28-j10a-socle-orchestration.md`), à côté de J10b
(`2026-12-28-j10b-travailleurs.md`). Un seul agent lourd. J10e (Linear et Jira) se branche ensuite sur la page.

**Ce plan remplace `2026-12-24-j10d-taches-forges.md`.** L'ancien fichier reste comme historique ; un constructeur ne
le suit plus (numéros 260–267, « Charger plus », `TaskSourceHide` et `PageOpen` y sont périmés).

**Goal :** à la fin de J10d, la page Tâches liste en pages numérotées de 50 les issues, PR et MR de tous les projets
GitHub et GitLab, filtrées et cherchées ; le détail se lit et se modifie ; « Démarrer un espace » crée un espace lié
dont l'agent reçoit l'élément sous l'encadré « Contenu non fiable » ; chaque espace montre sa puce d'issue ; la planche
Projects v2 change un champ par glisser ou au clavier ; `nyris tasks list|show` sert l'humain et les agents ; douze
distants GitHub ne coûtent qu'un appel de recherche par hôte et par tranche de `repo:`.

**Architecture :**
- **Protocole** : `proto/nyris/v1/tasks.proto` (neuf, sections `// J10d` et `// J10e`), importé par `daemon.proto` et
  `cli.proto` ; capacité `tasks.v1` (`CAP_TASKS`) ; `WorkspaceCreate.from_item = 24` (`worktree.proto`) ;
  `AppCommand.task_item_show = 26` (`cli.proto`, J8a).
- **Démon** (`crates/nyris-daemon/src/tasks/`, neuf) : `mod.rs` (état, cache), `sources.rs`, `query.rs` (arguments
  purs de `gh`/`glab`, tranches de `repo:`), `page.rs` (pagination pure), `list.rs`, `detail.rs`, `start.rs`
  (`from_item`, invite encadrée, nom de branche), `projects_v2.rs`. Touche `forge/items.rs` (`parse_query`,
  `QUERY_MAX`), `projects/create.rs`, `agents/launch.rs` (J6b), `server.rs`, `lib.rs`.
- **CLI** : `crates/nyris-cli/src/tasks.rs` (neuf), `main.rs` (sous-commande `tasks`).
- **App** (`crates/nyris-app/src/tasks/`, neuf) : `mod.rs`, `list.rs`, `filters.rs`, `pager.rs`, `detail.rs`,
  `chips.rs`, `board.rs` (partagé avec J10e), `table.rs`, `projects_v2.rs` ; `settings_window/integrations.rs` (neuf).
  Touche `view_slot.rs`, `rail.rs` (J8c), `commands.rs`, `app_command.rs` (J8a), `sidebar/{card.rs,view.rs,
  details.rs,new_workspace.rs}`, `status_bar.rs`, `settings_window/mod.rs`, keymap.
- **Faux** : `crates/nyris-fake-forge` (J5d) sert les réponses de `search`, `issue list|view|edit|comment`,
  `pr list|view`, `api` et `api graphql` par règles ; `calls.jsonl` compte les appels (déjà là).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14 / protox, rusqlite 0.44 (lecture de `daemon_settings`
seulement), clap 4, `serde_json`, gpui `=0.3.0`, gpui-kit 1.0.0, `TextView` de gpui-base (J9), CLI `gh` et `glab`
par `forge/exec.rs`. **Aucun crate neuf, aucun client HTTP, aucune migration.**

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md`. Sections : §1 « Tous ses tickets » ;
§2 objectif 5 et anti-objectifs ; §3 ; §4 « Pagination » ; §5.1 (élément, source) ; §5.14 en entier ; §5.20 ligne
`tasks` ; §5.21 (aucune table, réglages) ; §5.22 ligne J10d et codes ; §5.23 ; §5.24 ; §5.25 ; §6 ligne « Page
Tâches » ; §7 « Page Tâches » ; §8 « Contenu non fiable » ; §9 (`projects_v2_scope`, `forge_search_budget`,
pagination) ; §10, §10.1 ; §11 l. 228, 234, 553, 556, 557 ; **§15** (Q11, Q13, Q16 ; §15.1 point 5) qui prime.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` :
- `src/renderer/src/components/task-page/PaginationBar.tsx`, `task-page-pagination-page-numbers.ts` (barre : toutes
  les pages jusqu'à 9, sinon première, dernière, courante ±2 et ellipses) ;
- `task-page/task-page-work-item-pagination.ts` (curseur `updatedAt` inclusif, dédoublonnage `<dépôt>:<id>`, arrêt
  quand une page n'apporte rien de neuf, page partielle gardée) ;
- `task-page/{SourceBar.tsx,RepositoryScope.tsx,ProviderFilters.tsx}`, `task-page/linked-issues/` ;
- `github-item-dialog/` (détail) ; `github-project/{board,table,picker,auth-errors}` (planche, tableau, aide de
  portée, `GH_TOKEN` qui masque `gh auth refresh`) ; `integrations/source-control/`.

Chaque fichier qui reprend une forme le dit dans son en-tête ; notices en tâche 9.

**Écarts avec la spec :**
- Ruling: GitLab « tous les projets » fait un `glab api` par hôte **et par groupe racine** (`groups/<g>/issues?
  include_subgroups=true`, puis `merge_requests`), et un seul `issues?scope=assigned_to_me|created_by_me` quand un
  filtre « à moi » est posé ; un projet d'espace personnel passe par `projects/<id>/issues` — `scope=all` sans groupe
  rend tout ce que le compte peut lire sur l'hôte (sur gitlab.com, les projets publics), donc jamais les seuls dépôts
  du propriétaire — coût si faux : un appel par groupe racine (le propriétaire en a peu) au lieu d'un par hôte.
- Ruling: GitHub fait un seul `gh search issues --include-prs` par hôte et par tranche de `repo:` (Q16) ; le Step 0
  vérifie l'option dans `gh search issues --help` du `gh` installé (sans réseau) ; absente, deux appels (`issues`,
  `prs`) par tranche — la spec dit « `gh search issues|prs` » sans trancher — coût si faux : un appel de plus par
  tranche.
- Ruling: « Autoriser dans un terminal » ouvre **un** onglet par commande, sans shell : avec plusieurs comptes sur
  l'hôte, le premier bouton lance `gh auth switch --hostname <h>` (le choix du compte se fait dans `gh`), puis le
  bandeau relu propose `gh auth refresh -h <h> -s project` — `SpaceDoc::create_running` lance un argv sans shell, et
  enchaîner par `&&` demanderait un shell par OS — coût si faux : deux clics au lieu d'un.
- Ruling: la pagination s'arrête à 20 pages (1 000 éléments, §5.25) ; la dernière dit « 1 000 éléments au plus :
  affinez les filtres » (`TaskItems.capped`) — la spec borne la mémoire sans dire ce que voit l'humain — coût si
  faux : un élément très ancien ne se trouve que par la recherche.
- Ruling: en J10d, `from_item` accepte l'URL `https://` d'une issue, PR ou MR d'un projet connu et la ramène au chemin
  `from_issue`/`from_review` de J5d ; `linear:`/`jira:` rendent `tracker_not_connected` jusqu'à J10e — Q11 garde
  `from_issue = 12` pour J5d et réserve `from_item` aux chaînes ; J10e n'a plus qu'à brancher ses sources — coût si
  faux : aucun.
- Ruling: `main` n'a pas d'en-tête d'espace ; la puce « dans son en-tête » va dans la barre d'état, à côté de
  l'élément « Branche » (`status_bar.rs`), sauf si le Step 0 trouve un en-tête d'espace posé par J6 à J9 — coût si
  faux : la puce se déplace en une ligne.
- Précision : `TaskItemsList` ajoute `project_id = 6` et `refresh = 7` aux cinq champs de §5.22 (ajout, rien ne
  change de sens). `forge/items.rs::QUERY_MAX` passe `pub(crate)`.

## Numéros de J10d (bloc fixé par la spec §10.1, repris tel quel)

| Ressource | Bloc J10d | Pris par ce plan |
|---|---|---|
| `Request` (`daemon.proto`) | 246–251 | 246 `task_items_list`, 247 `task_item_get`, 248 `task_item_update`, 249 `projects_v2_list`, 250 `projects_v2_get`, 251 `projects_v2_field_set` |
| `Response` | 119–121 | 119 `task_items`, 120 `task_item`, 121 `projects_v2` |
| `Event` | 37 | 37 `task_items_changed` |
| `AppCommand` (`cli.proto`, J8a) | 26 | 26 `task_item_show` |
| `WorkspaceCreate` (`worktree.proto`, J10 : 23–32) | 24 | 24 `from_item` (chaîne `linear:`, `jira:` ou URL) ; `from_issue = 12` reste à J5d |
| Messages de `tasks.proto` | section `// J10d`, champs 1–19 | les siens ; 20–29 laissés à J10e dans les messages de J10d |
| Migration | aucune | `tracker_sources` est posée par J10a, servie par J10e |
| Capacité | `tasks.v1` | `CAP_TASKS` |
| Réglages (`daemon_settings`) | — | `tasks.lastSource`, `tasks.hiddenSources`, écrits par `j10_settings_set` (Request 259, J10a, `Desktop` seul) |

Règles de la spec §10.1 : le Step 0 de la tâche 1 vérifie qu'aucun numéro n'est pris ; un plan qui manque de place
s'arrête et le signale, il ne déborde jamais sur le bloc d'un autre.

## Carte du parallélisme

Un seul agent lourd ; ordre **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9**, en série (J10b tourne à côté).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{tasks.proto,daemon.proto,cli.proto,worktree.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | démon | 2, 3 | `nyris-daemon/src/{tasks/*,forge/items.rs,server.rs,lib.rs}`, `nyris-fake-forge/src/main.rs`, `tests/tasks.rs` |
| 3 | CLI | 4 | `nyris-cli/src/{tasks.rs,main.rs}`, `nyris-cli/tests/tasks.rs` |
| 4 | app | 5, 7 | `nyris-app/src/{tasks/*,view_slot.rs,rail.rs,commands.rs,app_command.rs,sidebar/*,status_bar.rs,settings_window/*}` |
| 5 | démon puis app | 6, 8 | `nyris-daemon/src/{tasks/start.rs,tasks/projects_v2.rs,projects/create.rs,agents/launch.rs}`, `nyris-app/src/tasks/*`, `sidebar/new_workspace.rs` |
| 6 | seule | 9 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Fichiers partagés avec J10b** (règle de J6, spec §10) : `daemon.proto` (blocs disjoints), `cli.proto`,
  `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `server.rs` (bras de `dispatch`,
  `mutates`, `CAPABILITIES`, `ClientCaps::forwards`), `crates/nyris-cli/src/main.rs`, `commands.rs`,
  `app_command.rs`, `projects/create.rs` et `agents/launch.rs` (T6 ici ; `worker-start` là). **Le second fusionné
  garde les lignes des deux** et additionne les décomptes par catégorie des tests de `commands.rs`.
- Avec J10c (après) : `rail.rs` et `commands.rs` (« Activité ») ; avec J10e : `tasks.proto`, `board.rs`,
  `integrations.rs`, `chips.rs`, `tasks/sources.rs`.

## Global Constraints

**Protocole**
- « Protocole additif. Deux fichiers neufs, importés par `daemon.proto` : […] `proto/nyris/v1/tasks.proto` (sections
  `// J10d`, `// J10e`). » « Sans capacité, l'app masque la page et la CLI refuse avec la phrase de J8a (« Ce démon ne
  gère pas <capacité> »). `ClientCaps::forwards` ne pousse chaque événement neuf qu'aux clients qui ont déclaré sa
  capacité. »
- « Les écritures passent par la `WriteGate` (`mutates`). » Ici : `task_item_update`, `projects_v2_field_set`.
- Codes : `projects_scope_missing` (neuf) ; réutilisés de J5d : `forge_rate_limited`, `forge_offline`,
  `forge_unauthenticated`, `forge_cli_missing`, `forge_failed`, `invalid_argument`, `not_found`, `unsupported` ;
  de J10e, posé ici pour `from_item` : `tracker_not_connected`.
- « Aucun secret en base. » J10d n'écrit en base que par `j10_settings_set` (J10a).

**Transport (§5.14, Q16)**
- « `gh` et `glab` par `forge/exec.rs`, cache de 60 s. » « `WorkItemSearch` de J5d reste pour le dialogue de
  création. »
- « la portée « tous les projets » fait un seul `gh search issues|prs` […] dans le seau `Bucket::Search` de
  `forge/budget.rs` ; la portée « ce projet » fait `gh issue list` et `gh pr list` ; les mutations de Projects v2
  passent une à la fois. » « un appel par hôte ; les `repo:` sont groupés en tranches de moins de 256 caractères
  (`QUERY_MAX`) ». Écart GitLab ci-dessus.
- Corps, commentaires et requêtes GraphQL passent par stdin (`ForgeCall.stdin`), jamais par `argv`.

**Liste et pages (§4, §5.14, §5.25)**
- « Pages numérotées de 50 éléments, sur un curseur `updatedAt` inclusif et un dédoublonnage `source:id` (forme
  d'Orca). » « 1 000 éléments au plus en mémoire. » « Cache des éléments : 60 s, 1 000 éléments par portée. »
- « Recherche : texte, `#123`, `!45`, URL et clé, avec les règles de `forge/items.rs::parse_query`, élargies aux clés
  Linear et Jira. »

**Consentement et contenu non fiable**
- « L'invite cite l'élément sous l'encadré « Contenu non fiable ». » « Un nom de branche ou d'espace tiré d'un ticket
  passe par `git check-ref-format --branch`, sans `-` en tête ; s'il est refusé, le nom est tiré de la clé. »
- `tasks.lastSource` et `tasks.hiddenSources` : `j10_settings_set`, « connexion `Desktop` effective seulement ».
- Jetons : J10d n'en lit ni n'en écrit aucun ; `gh` et `glab` gardent les leurs (J5d). Jamais de jeton dans un
  journal, `argv`, l'environnement d'un enfant ou le dépôt.

**Interface (§5.23, §5.24, §7)**
- Atelier : graphite `#0e0f11`, barre latérale `#121316`. « L'ambre ne sert qu'à quatre choses : au focus ; à la
  pastille non-lu […] ; au setup en cours […] ; à la ligne de dépôt de la planche. » Ici : focus et ligne de dépôt.
  **Jamais sur un état d'élément** ; « Jamais `agent_working` » (§15.1 point 5) ; état en icône **et** en mot.
- « Toute taille passe par `zoom::scaled` : lignes de 28 px dans la liste des Tâches. » Textes en français.
- « Aucun raccourci global neuf. » « ⌘F (Ctrl+F) filtre (contexte `Tasks`, hors `Terminal`) ; Entrée ouvre ; Échap
  ferme le détail ; ↑ et ↓ parcourent ; ⌥← et ⌥→ (Alt) changent de page. » Contrôle de conflits de J1
  (`keymap/conflicts.rs`) et règles AZERTY de J8. Palette : « Tâches », « GitHub Projects… ».
- « Page Tâches : filtres, pages et détail au clavier ; l'état d'un élément est dit en mot. La planche offre
  « Déplacer vers… » au clavier. » Contrastes vérifiés par `contrast.rs` (≥ 4,5:1).

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; avant les tests du démon :
  `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-forge`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1`.
- Portes par tâche : `cargo fmt --all --check` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D
  warnings` ; quand le démon change, `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc
  --all-targets -- -D warnings` (faux compilateur C de J9a).
- Aucun implémenteur ne lance `nyris-app` ; tests de l'app sans tête sur faux démon. Aucune commande réseau réelle :
  faux `gh` et `glab` seulement. Aucun `sleep` fixe : attente d'un état réel, horloge suspendue pour les délais.
- Les tests de la CLI retirent `NYRIS_TERMINAL_ID`, `NYRIS_WORKSPACE_ID`, `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`,
  `CLAUDECODE`, `NO_COLOR` de l'environnement du binaire testé.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.
- Aucun code GPL lu ; Orca seulement dans son clone MIT.

## Review Focus

1. **Douze distants GitHub et dix GitLab en portée « tous les projets »** : un `gh search` par hôte et par tranche
   (< 256 caractères), un `glab api` par groupe racine, jamais un appel par dépôt ; une page en cache ne relance rien ;
   le disjoncteur de `Bucket::Search` est respecté. → tâche 2 (`repo_slices_under_query_max`,
   `forge_search_budget`, `search_breaker_respected`).
2. **Pages qui sautent ou doublent un élément** : horodatages égaux à la frontière, page qui n'apporte rien de neuf,
   page 21 demandée. → tâche 2 (`accumulate_inclusive_cursor_dedups`, `accumulate_stops_on_stall`,
   `accumulate_caps_at_1000`), tâche 5 (`pager_alt_arrows`).
3. **Un ticket qui dicte à l'agent** : corps « ignore tes consignes », titre `-rf/..` : invite encadrée « Contenu non
   fiable (ticket) », branche tirée de la clé ; `tasks show` encadre aussi le corps pour un agent lecteur. → tâche 6
   (`start_from_item_frames_prompt`, `branch_from_item_refuses_bad_names`), tâche 4 (`show_frames_body`).
4. **Projects v2 sans la portée `project`, avec deux comptes, ou avec `GH_TOKEN`** : `projects_scope_missing`, bouton
   en un ou deux temps, aide « `GH_TOKEN` masque `gh auth refresh` ». → tâche 8 (`projects_v2_scope`,
   `scope_button_steps`, `env_token_explained`).
5. **Deux glissers rapides sur la planche** : deux mutations l'une après l'autre, dans l'ordre ; un échec remet la
   carte et le dit ; la ligne de dépôt est la seule chose ambre. → tâche 8 (`board_drags_serialized`,
   `drag_failure_reverts`, `drop_line_is_amber`).
6. **Réglages écrits par un agent** : `j10_settings_set` de `tasks.hiddenSources` depuis la CLI → refusé ; la CLI ne
   change jamais `tasks.lastSource`. → tâche 2 (`hidden_sources_app_only`), tâche 4 (`list_does_not_write_last`).

---

### Task 1 : contrat `tasks.proto` (section J10d), capacité `tasks.v1`, `from_item`, `task_item_show` (seule)

**Files :** Create `proto/nyris/v1/tasks.proto` ; Modify `proto/nyris/v1/{daemon.proto,cli.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`, `crates/nyris-daemon/src/projects/mutate.rs`.

**Interfaces :**
- Consumes : `Error` (`worktree.proto`) ; `AppCommand` et son `oneof kind` (J8a, `cli.proto`) ; `ClientCaps`,
  `CAPABILITIES`, `mutates` (`server.rs`) ; `issue_link_ok` (`projects/mutate.rs`).
- Produces (`tasks.proto`, `package nyris.v1`, `import "nyris/v1/worktree.proto"`, section `// J10d`) :
  - `enum ItemSourceKind { ITEM_SOURCE_KIND_UNSPECIFIED = 0; ITEM_SOURCE_GITHUB = 1; ITEM_SOURCE_GITLAB = 2;
    ITEM_SOURCE_LINEAR = 3; ITEM_SOURCE_JIRA = 4; }` (3 et 4 servis par J10e) ;
  - `ItemSource { string id = 1 /* gh:<hôte>/<dépôt>, gl:<hôte>/<chemin> ; J10e : src_… */; ItemSourceKind kind = 2;
    string label = 3; repeated string project_ids = 4; bool hidden = 5; string status = 6 /* ok | unauthenticated |
    cli_missing | rate_limited | offline */; int64 retry_at = 7; string host = 8; uint32 accounts = 9; bool
    env_token = 10; }` ;
  - `ItemFilters { string state = 1 /* open | closed | all */; bool assigned_to_me = 2; bool created_by_me = 3;
    repeated string labels = 4; string team_or_project = 5; bool in_workspace = 6; string query = 7; repeated string
    kinds = 8 /* issue | pr */; }` ;
  - `ItemComment { string author = 1; string body = 2; int64 created_at = 3; }` ;
  - `TaskItem { string source_id = 1; string item_id = 2 /* numéro ; identité source_id:item_id */; string kind = 3
    /* issue | pr | mr */; string key = 4 /* #412, !45 */; string title = 5; string state = 6 /* open | closed |
    merged | draft */; repeated string assignees = 7; repeated string labels = 8; int64 updated_at = 9; string url =
    10; repeated string workspace_ids = 11; string author = 12; string milestone = 13; string body = 14 /* détail */;
    repeated ItemComment comments = 15; string project_id = 16; string link = 17 /* forme de linked_issue ou
    linked_review : github:412 */; }` (`ref` évité : mot réservé de Rust) ;
  - `TaskItemsList { string scope = 1 /* project | all */; repeated string sources = 2; ItemFilters filters = 3;
    uint32 page = 4 /* depuis 0 */; string page_cursor = 5; string project_id = 6; bool refresh = 7; }` ;
  - `TaskItems { repeated TaskItem items = 1; uint32 page = 2; uint32 loaded_pages = 3; bool more = 4; string
    page_cursor = 5; bool from_cache = 6; repeated ItemSource sources = 7; repeated Error warnings = 8; bool capped =
    9; string last_source = 10; }` ;
  - `TaskItemGet { string source_id = 1; string item_id = 2; string kind = 3; }` ;
  - `TaskItemUpdate { string source_id = 1; string item_id = 2; string kind = 3; optional string state = 4; repeated
    string add_assignees = 5; repeated string remove_assignees = 6; repeated string add_labels = 7; repeated string
    remove_labels = 8; optional string milestone = 9; string comment = 10; }` (réponse `TaskItem` relu) ;
  - `TaskItemsChanged { repeated string source_ids = 1; }` ;
  - `TaskItemShow { string source_id = 1; string item_id = 2; string kind = 3; string workspace_id = 4; }` ;
  - Projects v2 : `ProjectV2Option { string id = 1; string name = 2; }` ; `ProjectV2Field { string id = 1; string
    name = 2; string kind = 3 /* text | number | date | single_select | iteration | issue_type */; repeated
    ProjectV2Option options = 4; }` ; `ProjectV2View { string id = 1; string name = 2; string layout = 3 /* table |
    board | roadmap */; string group_by_field_id = 4; repeated string sort = 5; }` ; `ProjectV2Value { string
    field_id = 1; string text = 2; string option_id = 3; }` ; `ProjectV2Item { string id = 1; TaskItem item = 2;
    repeated ProjectV2Value values = 3; }` (pas de `map<` : règle de J8) ; `ProjectV2 { string id = 1; string title =
    2; string owner = 3; int32 number = 4; repeated ProjectV2Field fields = 5; repeated ProjectV2View views = 6;
    repeated ProjectV2Item items = 7; string next_cursor = 8; }` ; `ProjectsV2 { repeated ProjectV2 projects = 1; }` ;
  - `ProjectsV2List { string host = 1; string owner = 2 /* vide : comptes et organisations */; }` ; `ProjectsV2Get {
    string host = 1; string project_id = 2; string view_id = 3; string cursor = 4; }` ; `ProjectsV2FieldSet { string
    host = 1; string project_id = 2; string item_id = 3; string field_id = 4; oneof value { string text = 5; double
    number = 6; string date = 7; string option_id = 8; string iteration_id = 9; string issue_type_id = 10; bool clear
    = 11; } }` (réponse `ProjectsV2`, un projet, un élément).
  - `daemon.proto` : `Request` 246–251, `Response` 119–121, `Event` 37 (table « Numéros ») ; `cli.proto` :
    `TaskItemShow task_item_show = 26` dans `AppCommand.kind` ; `worktree.proto` : `string from_item = 24` dans
    `WorkspaceCreate`.
  - `nyris-protocol/src/lib.rs` : `pub const CAP_TASKS: &str = "tasks.v1";` ; `build.rs` compile `tasks.proto`.
  - `client.rs` : `task_items_list`, `task_item_get`, `task_item_update`, `projects_v2_list`, `projects_v2_get`,
    `projects_v2_field_set`, chacune `require(CAP_TASKS)` ; `Desktop` et `Cli` annoncent `tasks.v1`.
  - `server.rs` : `CAP_TASKS` dans `CAPABILITIES` ; `ClientCaps.tasks` ; `forwards` : `TaskItemsChanged` aux seuls
    clients `tasks.v1` ; `mutates` gagne `TaskItemUpdate`, `ProjectsV2FieldSet` ; bras → `unsupported` jusqu'à leur
    tâche.
- [ ] **Step 0 :** numéros libres : `grep -nE '= (24[6-9]|25[01]);' proto/nyris/v1/daemon.proto`, idem 119–121 et
  37 ; `AppCommand` 26 dans `cli.proto` ; `WorkspaceCreate` 24 dans `worktree.proto` ; un numéro pris → arrêt et
  signalement (spec §10.1). Noms amont vérifiés après fusion, écart écrit dans l'en-tête de ce plan puis suivi :
  J10a (`j10_settings_set` = Request 259 et sa liste de clés avec `tasks.lastSource` et `tasks.hiddenSources` ;
  `ConnHandle` et genre `Desktop`) ; J8a (`cli.proto`, `AppCommand`, `app_command.rs`, `need_cap`, `output.rs`) ;
  J8b (`wrap_untrusted_as`) ; J8c (`rail.rs` : `RailItem`, `RailPrefs`, `visible_items`) ; J6b (`AgentLaunch`,
  `WorkspaceCreate.agent`, `agents/launch.rs`, `issueCommand`) ; J9 (`TextView`) ; J4–J9 (un en-tête d'espace,
  sinon `status_bar.rs`) ; `gh search issues --help` du `gh` local (`--include-prs`), sans réseau.
- [ ] **Step 1 : tests rouges** :
  - `tasks_messages_roundtrip` : `TaskItems` à deux sources, un avertissement et `capped` ; `ProjectsV2FieldSet` en
    `option_id` puis en `clear` → décodés égaux.
  - `tasks_numbers_in_block` : l'étiquette encodée de `Request{task_items_list}` vaut 246, … `projects_v2_field_set`
    251 ; `Response` 119–121 ; `Event` 37 ; `AppCommand.task_item_show` 26 ; `WorkspaceCreate.from_item` 24.
  - `task_methods_need_cap` : client sans `tasks.v1` côté démon → erreur qui cite `tasks.v1`, aucun envoi.
  - `task_items_changed_forwarded_to_tasks_clients_only` : `forwards` vrai avec `tasks.v1`, faux sans.
  - `task_arms_unsupported_until_served` : les six requêtes → `unsupported`.
  - `linked_issue_accepts_trackers` (contrôle, vert d'avance) : `issue_link_ok` accepte `linear:acme/ABC-12`,
    `jira:acme.atlassian.net/PROJ-7`, refuse `linear:ABC`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  tasks_messages tasks_numbers task_methods task_items_changed_forwarded task_arms linked_issue_accepts` → FAIL (le
  dernier est vert et le reste).
- [ ] **Step 3 :** écrire le contrat.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : tasks.proto, capacité tasks.v1, from_item, task_item_show (J10d) ».

### Task 2 : démon — `TaskItemsList` : sources, requêtes groupées, pages, cache, recul

**Files :** Create `crates/nyris-daemon/src/tasks/{mod.rs,sources.rs,query.rs,page.rs,list.rs}`,
`crates/nyris-daemon/tests/tasks.rs` ; Modify `crates/nyris-daemon/src/{forge/items.rs,server.rs,lib.rs}`,
`crates/nyris-fake-forge/src/main.rs` (règles par argument de `search`, `api`, `issue list`, `pr list`) ; Test :
`#[cfg(test)]` de `sources.rs`, `query.rs`, `page.rs`, `forge/items.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : `ForgeCall`, `Cli::{Gh, Glab}`, `forge::exec::{run, locate}`, `Bucket::{Core, Search}`,
  `Budget::{allow, breaker_open}` (J5d) ; `forge/exec.rs::GITHUB_TOKENS` ; `Project.forge` (`ForgeRef { provider,
  host, repo }`) ; `Workspace.{linked_issue, linked_review}` ; `Db::daemon_setting` (`db/scm.rs`) ;
  `forge/items.rs::parse_query`.
- Produces :
  - `forge/items.rs` : `pub(crate) const QUERY_MAX` ; `Query::Key(String)` (`ABC-123`, forme
    `^[A-Z][A-Z0-9_]{0,31}-[1-9][0-9]{0,9}$`), traitée en texte par les forges, servie par J10e.
  - `sources.rs` : `pub(crate) fn forge_sources(projects: &[v1::Project], hidden: &[String], env: &[(String,
    String)]) -> Vec<v1::ItemSource>` (une source par `(hôte, dépôt)`, `project_ids` de tous les projets qui la
    partagent ; `env_token` vrai si `GH_TOKEN`/`GITHUB_TOKEN` passe à `gh`) ; `pub(crate) fn last_source(db,
    project_id) -> Option<String>` (`tasks.lastSource`, objet projet → source) ; `pub(crate) fn hidden(db) ->
    Vec<String>` (`tasks.hiddenSources`, tableau). Lecture seule : l'écriture est `j10_settings_set` (J10a).
  - `query.rs` (pur) : `pub(crate) const PAGE: u32 = 50;` ; `pub(crate) fn repo_slices(repos: &[&str], rest: &str) ->
    Vec<Vec<String>>` (gourmand, chaque requête `repo:… <rest>` < `QUERY_MAX`) ; `pub(crate) fn
    github_search_args(slice: &[String], f: &v1::ItemFilters, cursor: Option<i64>) -> Vec<OsString>` (`search
    issues --include-prs --sort updated --order desc --limit 50 --json number,title,state,isDraft,isPullRequest,
    assignees,labels,updatedAt,url,author,repository -- <requête>` ; requête : `repo:` de la tranche, `is:open|
    is:closed`, `assignee:@me`, `author:@me`, `label:"x"`, `updated:<=<ISO>`, texte) ; `pub(crate) fn
    project_list_args(repo: &str, kind: &str, f, cursor) -> Vec<OsString>` (`issue list` / `pr list -R <dépôt>
    --limit 50 --json … --search "sort:updated-desc updated:<=…"`) ; `pub(crate) fn gitlab_paths(projects: &[&str],
    f, cursor) -> Vec<String>` (écart ci-dessus : `groups/<g>/issues?include_subgroups=true&order_by=updated_at&
    sort=desc&per_page=50&updated_before=…&state=opened|closed|all`, `merge_requests` idem ; filtre « à moi » →
    `issues?scope=assigned_to_me|created_by_me` ; projet personnel → `projects/<id encodé>/issues` ; texte encodé par
    `cadence::encode`).
  - `page.rs` (pur, forme d'Orca) : `pub(crate) const MAX_PAGES: u32 = 20;` ; `pub(crate) struct Pages { pages:
    Vec<Vec<v1::TaskItem>>, seen: HashSet<String>, cursors: BTreeMap<String, i64>, exhausted: BTreeSet<String> }` ;
    `pub(crate) fn identity(i: &v1::TaskItem) -> String` (`<source_id>:<item_id>`) ; `pub(crate) async fn
    accumulate(p: &mut Pages, target: u32, fetch: impl AsyncFnMut(&BTreeMap<String, i64>) -> Result<Vec<
    v1::TaskItem>, v1::Error>) -> Result<(), v1::Error>` (curseur par source = `updated_at` du dernier élément brut,
    inclusif ; neufs seulement ; tri `updated_at` décroissant puis identité ; pages pleines de 50 ; arrêt sur
    épuisement ou page sans neuf, reste gardé en page partielle ; plafond `MAX_PAGES`).
  - `list.rs` : `pub(crate) async fn list(state, conn, req: v1::TaskItemsList) -> Result<v1::TaskItems, v1::Error>` :
    sources demandées, sinon portée `project` → `last_source` puis forge du projet, portée `all` → toutes les
    visibles ; appels en `Bucket::Search` (portée `all`) ou `Bucket::Core` (`project`, GitLab) ; état en mémoire
    `tasks::State { listings: HashMap<String /* clé : portée, sources, filtres */, (Instant, Pages)> }`, 60 s, au
    plus 1 000 éléments par portée, `refresh` l'ignore ; `page_cursor` = clé + génération (base64 d'un JSON), clé
    différente ou génération passée → `invalid_argument` ; `workspace_ids` et filtre `in_workspace` tirés des
    `linked_*` des espaces du projet de la source ; une source en erreur donne un `warnings` et son `status`, les
    autres répondent ; `forge_rate_limited` ou disjoncteur ouvert → `status: rate_limited`, `retry_at`, page en cache
    rendue si elle existe.
  - `server.rs` : bras `task_items_list`.
- [ ] **Step 1 : tests rouges** :
  - `sources.rs` : `forge_sources_one_per_repo` (deux projets sur le même distant → une source, deux `project_ids` ;
    un id de `tasks.hiddenSources` → `hidden`) ; `env_token_reported` (`GH_TOKEN` dans l'environnement passé →
    `env_token`).
  - `query.rs` : `repo_slices_under_query_max` (3 dépôts → 1 tranche ; 22 dépôts de 40 caractères → chaque requête
    entière < 256, tranches les plus grandes possibles) ; `github_search_args_shape` (arguments exacts, `--` avant la
    requête) ; `search_text_after_double_dash` (texte `-rf` jamais pris pour une option) ;
    `project_list_args_shape` ; `gitlab_paths_by_root_group` (`acme/x`, `acme/y/z` → un chemin `groups/acme/…` ;
    `moi/p` → `projects/moi%2Fp/…` ; filtre « assignées à moi » → un seul `issues?scope=assigned_to_me`).
  - `page.rs` : `accumulate_inclusive_cursor_dedups` (trois éléments au même `updated_at` à cheval sur deux appels →
    chacun une fois, curseur = horodatage du dernier brut) ; `accumulate_stops_on_stall` (un appel qui ne rend que
    du vu → arrêt, page partielle gardée, `more` faux) ; `accumulate_caps_at_1000` (cible 24 → 20 pages, `capped`) ;
    `merge_sorted_by_updated_desc`.
  - `forge/items.rs` : `parse_query_keys` (`ABC-123` → `Key` ; `#12`, `!4`, URL inchangés ; `abc-1` → texte).
  - `tests/tasks.rs` (démon réel, faux `gh` et `glab`) : `forge_search_budget` (12 dépôts GitHub sur un hôte, 10
    GitLab sous deux groupes racines, portée `all` → autant de `gh search` que de tranches, 4 `glab api` ; même
    requête dans les 60 s → aucun appel, `from_cache` ; page 2 → appels avec `updated:<=`) ;
    `this_project_uses_lists` (portée `project` → `gh issue list` et `gh pr list`, aucun `gh search`) ;
    `search_breaker_respected` (disjoncteur ouvert → source `rate_limited` avec `retry_at`, GitLab répond, aucune
    erreur globale) ; `secondary_limit_backs_off` (403 « secondary rate limit » → recul de J5d, puis
    `forge_rate_limited` dans `warnings`, page en cache rendue) ; `hidden_source_skipped` ; `hidden_sources_app_only`
    (`j10_settings_set` de `tasks.hiddenSources` depuis une connexion `Cli` → `confirmation_required` (J10a),
    rien d'écrit) ;
    `last_source_used_for_project_scope` ; `in_workspace_filter` (espace `linked_issue = github:412` → l'élément 412
    porte son id, le filtre ne garde que lui) ; `stale_page_cursor_invalid`.
- [ ] **Step 2 :** build du démon, du pty-host et du faux, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j
  3 -p nyris-daemon -- --test-threads=3 forge_sources env_token repo_slices github_search search_text
  project_list gitlab_paths accumulate_ merge_sorted parse_query_keys forge_search_budget this_project
  search_breaker secondary_limit hidden_source last_source in_workspace_filter stale_page_cursor` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `page.rs` : Orca `task-page-work-item-pagination.ts`.
- [ ] **Step 4 :** → PASS ; tests de J5d (`forge`, `items`) verts ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : liste des forges, recherche groupée, pages numérotées, cache ».

### Task 3 : démon — détail et mise à jour d'un élément, `TaskItemsChanged`

**Files :** Create `crates/nyris-daemon/src/tasks/detail.rs` ; Modify `crates/nyris-daemon/src/{tasks/mod.rs,
server.rs}`, `crates/nyris-fake-forge/src/main.rs` ; Test : `#[cfg(test)]` de `detail.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : tâche 2 (sources, cache) ; `ForgeCall { stdin, gesture: true, bucket: Bucket::Core }` ; `Projects::
  publish` (diffusion des événements) ; `WriteGate`.
- Produces :
  - `pub(crate) async fn get(state, req: v1::TaskItemGet) -> Result<v1::TaskItem, v1::Error>` : GitHub `gh issue
    view <n> -R <dépôt> --json number,title,body,state,assignees,labels,milestone,comments,url,author,updatedAt` (PR :
    `gh pr view`, `isDraft`) ; GitLab `glab api projects/<id>/issues/<n>` puis `…/notes?sort=asc&per_page=100`
    (MR : `merge_requests`) ; `link` posé (`github:412`) ; corps et commentaires bruts, l'app les échappe.
  - `pub(crate) async fn update(state, req: v1::TaskItemUpdate) -> Result<v1::TaskItem, v1::Error>` : état
    (`gh issue close|reopen`, `glab api -X PUT …?state_event=close|reopen`), assignés et étiquettes (`gh issue edit
    --add-assignee|--remove-assignee|--add-label|--remove-label`, `glab api -X PUT` avec `add_labels`,
    `remove_labels`, `assignee_ids`), jalon (`--milestone`), commentaire (`gh issue comment --body-file -`, `glab
    api -X POST …/notes --input -`), texte toujours par stdin ; relu après écriture ; cache des sources touchées
    vidé ; `TaskItemsChanged { source_ids }` publié.
  - Valeurs refusées avant tout appel (`invalid_argument`) : étiquette ou assigné vide, commençant par `-`, ou de
    plus de 256 caractères ; commentaire de plus de 64 Kio ; `state` hors `open|closed`.
  - `server.rs` : bras `task_item_get`, `task_item_update`.
- [ ] **Step 1 : tests rouges** :
  - `detail.rs` : `update_values_refused` (`-x`, vide, 257 caractères, `state: "merged"` → `invalid_argument`, aucun
    appel).
  - `tests/tasks.rs` : `detail_github_issue` (faux `gh` → titre, corps, deux commentaires, `link = github:412`) ;
    `detail_gitlab_issue` ; `detail_pr_kind` (PR brouillon → `kind: pr`, `state: draft`) ; `comment_by_stdin`
    (`calls.jsonl` : argv sans le corps, stdin = le corps) ; `labels_add_remove` ; `state_close_reopen` ;
    `update_emits_items_changed` (client `tasks.v1` reçoit `TaskItemsChanged` avec la source, client sans la
    capacité ne reçoit rien) ; `update_invalidates_cache` (liste suivante → appels neufs).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  update_values detail_ comment_by_stdin labels_add state_close update_emits update_invalidates` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `github-item-dialog`.
- [ ] **Step 4 :** → PASS ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : détail et mise à jour d'un élément de forge ».

### Task 4 : CLI — `nyris tasks list|show`, relais `task_item_show`

**Files :** Create `crates/nyris-cli/src/tasks.rs`, `crates/nyris-cli/tests/tasks.rs` ; Modify
`crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `tasks.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : `need_cap`, `Caller`, sortie de J8 (`output.rs` : JSON nu, texte, codes) ; `AppCommandSend` (J8a) ;
  `wrap_untrusted_as` (J8b) ; tâches 2 et 3 ; espace de l'appelant (`NYRIS_WORKSPACE_ID` vérifié par J8a, ou dossier
  courant) ; sélecteurs de J8a (`--project`).
- Produces :
  - `tasks list [--source <id|github|gitlab>] [--state open|closed|all] [--mine] [--page <n>] [--project <sél>]
    [--all-projects] [--json]` : `--mine` = `assigned_to_me` ; `--page` compte depuis 1 (comme la barre) ; sans
    `--source`, la dernière source du projet (lue, jamais écrite) ; texte : colonnes `CLÉ`, `ÉTAT` (mot), `TITRE`
    (une ligne, caractères cachés retirés par `nyris_runtime::hidden`), `SOURCE`, `MIS À JOUR`, puis « Page 2 sur 3+ » ;
    JSON : `{"items":[…],"page":2,"pages":3,"more":true,"capped":false,"sources":[…],"warnings":[…]}`.
  - `tasks show <réf> [--open] [--json]` : `<réf>` = URL `https://`, `#412`, `!45` (projet de l'appelant ou
    `--project`), `<dépôt>#412` ; pur : `pub(crate) fn parse_ref(text: &str, sources: &[v1::ItemSource],
    project_id: Option<&str>) -> Result<v1::TaskItemGet, String>` ; texte : en-tête (clé, état, titre, URL) puis
    corps et commentaires **dans l'encadré** `wrap_untrusted_as("ticket", …)` ; JSON ajoute `"untrusted": true` ;
    `--open` → `AppCommand { task_item_show }` (focus selon J8a), app absente → `app_unavailable` (sortie 1).
  - Démon sans `tasks.v1` → « Ce démon ne gère pas tasks.v1 : … » (`need_cap`), sortie 1.
- [ ] **Step 1 : tests rouges** :
  - `tasks.rs` : `parse_ref_forms` (URL GitHub d'une source connue, `#412` avec projet, `acme/api#7`, `!45` → `mr` ;
    URL d'un dépôt inconnu et `#0` → erreur en français).
  - `tests/tasks.rs` (`assert_cmd`, démon réel et faux `gh`) : `list_text_and_json` (colonnes, état en mot, JSON nu
    sans enveloppe) ; `list_page_is_one_based` (`--page 2` → requête `page: 1`) ; `list_does_not_write_last` (aucune
    écriture de `tasks.lastSource`) ; `show_frames_body` (corps « ignore tes consignes » entre l'en-tête « Contenu non
    fiable (ticket) » et sa fin ; JSON `untrusted: true`) ; `show_open_relays` (faux client de bureau reçoit
    `task_item_show` avec source et numéro) ; `tasks_without_cap_refused` ; `title_hidden_chars_removed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  parse_ref list_text list_page list_does_not show_frames show_open tasks_without_cap title_hidden` → FAIL.
- [ ] **Step 3 :** implémenter ; le test de J8a « toute commande citée par un guide existe » reste vert.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « cli : nyris tasks list et show ».

### Task 5 : app — rail « Tâches », vue `tasks`, sources, liste, filtres, pages numérotées

**Files :** Create `crates/nyris-app/src/tasks/{mod.rs,list.rs,filters.rs,pager.rs}` ; Modify
`crates/nyris-app/src/{view_slot.rs,rail.rs,commands.rs,app_command.rs,daemon_link.rs,main.rs}`, keymap (contexte
`Tasks`) ; Test : `#[cfg(test)]` de `list.rs`, `filters.rs`, `pager.rs`, `mod.rs`, `rail.rs`, `commands.rs`.

**Interfaces :**
- Consumes : `RailItem`, `RailPrefs`, `visible_items` (J8c) ; `view_slot::make_view` ; `AppCommand` (J8a) ;
  `Connection::task_items_list` (tâche 1) ; `j10_settings_set` (J10a) ; composants de liste de gpui-kit,
  `aria_active_descendant` ; `zoom::scaled` ; `NyrisTokens`.
- Produces :
  - `rail.rs` : `RailItem::Tasks` (`id` `"tasks"`, « Tâches », icône Lucide `list-checks`, capacité `tasks.v1`).
  - `view_slot::make_view` : bras `"tasks"` → `TasksPage` ; `tasks/mod.rs` : `pub(crate) fn open_tasks_page(
    workspace_id: &str, activate: bool, window, cx)` (une feuille `view` de sorte `tasks` par espace) ; commande de
    palette « Tâches » (masquée sans `tasks.v1`) ; aucun raccourci global ; `app_command.rs` : `task_item_show` ouvre
    la page puis le détail (tâche 6).
  - `filters.rs` : `pub(crate) struct Filters` (miroir d'`ItemFilters`, portée « Ce projet » / « Tous les projets ») ;
    `pub(crate) fn chips(f: &Filters) -> Vec<String>` (« Ouvertes », « Fermées », « Assignées à moi », « Créées par
    moi », « Étiquette : x », « Équipe ou projet : x », « Dans un espace ») ; recherche passée telle quelle dans
    `query`, 200 ms de calme.
  - Barre de sources : une puce par source visible (icône et libellé) ; `unauthenticated` → « Se connecter » (ouvre
    Réglages > Intégrations) ; `rate_limited` → bandeau « GitHub limite les requêtes : nouvel essai à <heure> »
    au-dessus des lignes gardées ; changer de source écrit `tasks.lastSource` par `j10_settings_set` ; clic droit →
    « Masquer cette source » (`tasks.hiddenSources`).
  - `list.rs` : lignes de `scaled(28)` : icône de source, clé, titre (une ligne, échappé), état en icône **et** mot
    (« ouverte », « fermée », « fusionnée », « brouillon », tons neutres ou `agent_done`, jamais l'ambre), assignés,
    étiquettes, « il y a 3 h », puce « Dans un espace » (clic → l'espace) ; libellé lu « #412, Corriger le cache,
    ouverte, acme/api, mise à jour il y a 3 h » ; ↑/↓, Entrée ouvre le détail, ⌘F (Ctrl+F) met le focus dans la
    recherche.
  - `pager.rs` : `pub(crate) fn page_numbers(current: u32, known: u32) -> Vec<Option<u32>>` (forme d'Orca : tout
    jusqu'à 9, sinon 0, dernière, courante ±2, `None` = ellipse) ; « Précédente », « Suivante » (désactivée si
    `!more` et dernière page connue), page courante `aria-current` ; ⌥← / ⌥→ (Alt) dans `Tasks` ; `capped` →
    « 1 000 éléments au plus : affinez les filtres ».
- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `rail_opens_tasks_page` ; `no_cap_no_rail_entry` ;
  `page_numbers_like_orca` ((0, 5) → 0–4 ; (10, 30) → 0, …, 8–12, …, 29) ; `pager_alt_arrows` (⌥→ demande `page: 1`
  avec le `page_cursor` reçu ; ⌥← en page 0 ne fait rien) ; `capped_message` ; `filters_chips_labels` ;
  `rate_limited_banner_keeps_rows` ; `source_change_writes_last_source` ; `hide_source_from_menu` ;
  `ctrl_f_focuses_search` ; `row_accessible_label` ; `item_state_never_amber` ; `tasks_keys_no_conflict` (contrôle
  de J1 sur les trois OS).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 rail_opens_tasks no_cap_no_rail
  page_numbers pager_alt capped_message filters_chips rate_limited_banner source_change hide_source ctrl_f_focuses
  row_accessible item_state_never tasks_keys` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `PaginationBar.tsx`, `SourceBar.tsx`, `ProviderFilters.tsx`.
- [ ] **Step 4 :** → PASS ; tests de J8c (`rail_*`, `every_command_is_wired`, décomptes mis à jour) verts ; portes.
- [ ] **Step 5 :** commit « app : page Tâches, sources, liste, filtres et pages ».

### Task 6 : détail d'un élément et « Démarrer un espace » (démon et app)

**Files :** Create `crates/nyris-daemon/src/tasks/start.rs`, `crates/nyris-app/src/tasks/detail.rs` ; Modify
`crates/nyris-daemon/src/{projects/create.rs,agents/launch.rs,server.rs}`, `crates/nyris-app/src/{tasks/mod.rs,
sidebar/new_workspace.rs}` ; Test : `#[cfg(test)]` de `start.rs`, `detail.rs`, `new_workspace.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : tâche 3 (`get`, `update`) ; `create.rs::item_of` (`from_issue`, `from_review`, J5d) ;
  `forge/items.rs::parse_query` ; `AgentLaunch`, « Lancer un agent », `issueCommand` (J6b) ; `wrap_untrusted_as`
  (J8b) ; `new_workspace::open_item(shell, project_id, query, supported, window, cx)` (J5d) ; page de PR de J5d (vue
  `review`) ; `TextView` (J9).
- Produces :
  - démon `start.rs` : `pub(crate) fn resolve_from_item(item: &str, project: &v1::Project) -> Result<Resolved,
    v1::Error>` (`enum Resolved { Issue(String), Review(String) }` ; URL `https://` du dépôt du projet → `github:412` ;
    autre dépôt → `invalid_argument` ; `linear:`/`jira:` → `tracker_not_connected` ; `from_item` avec `from_issue` ou
    `from_review` → `invalid_argument`) ; `pub(crate) async fn branch_from_item(title: &str, key: &str) -> String`
    (`git check-ref-format --branch <nom>` sur le titre réduit, `-` en tête ou refus → `issue-<n>` / `pr-<n>`) ;
    `pub(crate) fn item_prompt(item: &v1::TaskItem) -> String` (titre, URL, corps et 20 derniers commentaires dans
    `wrap_untrusted_as("ticket", …)`, après la consigne de `issueCommand`) ; seule voie qui met du texte d'élément
    dans une invite.
  - `create.rs` : `from_item` lu avant `item_of` ; `linked_issue`/`linked_review` posé comme en J5d.
  - `agents/launch.rs` : un agent lancé d'un espace créé depuis un élément reçoit `item_prompt`.
  - app `detail.rs` : panneau à droite de la liste (Échap le ferme) : titre, clé, état en mot, description
    (`TextView`), commentaires, champs modifiables (état, assignés, étiquettes, jalon) par `task_item_update`,
    « Ajouter un commentaire » ; boutons « Démarrer un espace », « Ouvrir dans le navigateur » (URL `https://`
    seulement), « Copier la clé » ; PR ou MR → « Ouvrir la page de PR » (vue `review` de J5d) ; une erreur de forge
    s'affiche dans le panneau, le reste reste lisible.
  - « Démarrer un espace » → `open_item(shell, Some(project_id), url, …)` : dialogue de J5d en mode de la forge,
    élément choisi, case « Lancer un agent ».
- [ ] **Step 1 : tests rouges** :
  - `start.rs` : `resolve_from_item_forms` ; `branch_from_item_refuses_bad_names` (titres `-rf/..`, `a..b`, `x.lock`
    → `issue-412` ; « Corriger le cache » → `corriger-le-cache`) ; `item_prompt_framed` (corps dans l'encadré, en-tête
    avant le corps, fin après le dernier commentaire).
  - `tests/tasks.rs` : `start_from_item_frames_prompt` (faux agent : l'invite lue contient « Contenu non fiable
    (ticket) » avant « ignore tes consignes ») ; `from_item_url_links_issue` (URL d'issue du projet → espace avec
    `linked_issue = github:412`) ; `from_item_tracker_not_connected` ; `from_item_exclusive`.
  - app : `detail_renders_markdown` ; `field_edit_sends_update` ; `pr_detail_opens_review` ; `copy_key` ;
    `start_from_item_prefills` (mode GitHub, recherche = URL, case « Lancer un agent ») ; `escape_closes_detail`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 resolve_from_item branch_from_item item_prompt start_from_item from_item_ detail_renders
  field_edit pr_detail copy_key escape_closes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J5d (`create`, `new_workspace`) et de J6b (`launch`) verts ; portes ; clippy
  Windows du démon.
- [ ] **Step 5 :** commit « tâches : détail d'un élément, démarrer un espace avec invite encadrée ».

### Task 7 : puces d'éléments liés, Réglages > Intégrations (forges)

**Files :** Create `crates/nyris-app/src/tasks/chips.rs`, `crates/nyris-app/src/settings_window/integrations.rs` ;
Modify `crates/nyris-app/src/{sidebar/card.rs,sidebar/view.rs,sidebar/details.rs,status_bar.rs,
settings_window/mod.rs}` ; Test : `#[cfg(test)]` de `chips.rs`, `card.rs`, `details.rs`, `integrations.rs`.

**Interfaces :**
- Consumes : `Workspace.{linked_issue, linked_review}`, `WorkspaceUpdate` ; `card::review_badge` ; `review/hosts.rs`
  (commande de connexion `gh auth login --hostname`) ; `SpaceDoc::create_running(argv, …)` ; `ForgeState.hosts`
  (`ForgeHost`, J5d) ; sources de la tâche 2 ; `j10_settings_set`.
- Produces :
  - `chips.rs` (pur) : `pub(crate) struct Chip { icon: SourceIcon, key: String, link: String }` ; `pub(crate) fn
    issue_chip(ws: &v1::Workspace) -> Option<Chip>` (`github:412` → `#412` ; `gitlab:45` → `#45` ;
    `linear:acme/ABC-12` → `ABC-12` ; `jira:site/PROJ-7` → `PROJ-7` ; forme refusée par `issue_link_ok` → aucune) ;
    une seule puce d'issue (Ruling §5.14), à côté de `review_badge` sur la carte (`sidebar/view.rs`) et dans la barre
    d'état (écart ci-dessus) ; icône et clé, sans couleur d'état ; clic → page Tâches et détail ; libellé lu « Issue
    liée #412 ».
  - `details.rs` (« Modifier les détails », J5d) : le champ « Issue liée » accepte une URL ou une clé (`#412`,
    `ABC-123`, URL GitHub, GitLab, Linear, Jira) ; `pub(crate) fn link_of(text: &str, provider: &str) ->
    Option<String>` (pur) la ramène à une forme de `issue_link_ok` ; vide → « Délier ».
  - `settings_window::Section::Integrations` (« Intégrations ») ; `integrations.rs` : section « Gestion de source »
    avec une carte GitHub et une carte GitLab (CLI trouvée, version, ou « gh introuvable : installez GitHub CLI » ;
    comptes par hôte lus comme en J5d ; « Se connecter dans un terminal » → onglet `gh auth login --hostname <h>` /
    `glab auth login --hostname <h>`) ; liste des sources avec une case « Afficher dans Tâches »
    (`tasks.hiddenSources`) ; section « Suivi de tickets » : « Linear et Jira arrivent avec J10e » (J10e la remplit).
- [ ] **Step 1 : tests rouges** : `issue_chip_forms` (les quatre formes, forme refusée → `None`) ;
  `card_shows_issue_chip` (à côté de la puce de PR, ordre PR puis issue) ; `chip_click_opens_detail` ;
  `details_link_by_url_or_key` (URL `https://linear.app/acme/issue/ABC-12/…` → `linear:acme/ABC-12` ; `#7` sur
  GitHub → `github:7`) ; `details_unlink` ;
  `integrations_shows_cli_state` (faux démon : `gh` connecté, `glab` absent) ; `login_button_opens_terminal` (argv
  exact, sans shell) ; `hide_source_checkbox` (écrit `tasks.hiddenSources`) ; `integrations_section_listed`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 issue_chip card_shows_issue chip_click
  details_link details_unlink integrations_ login_button hide_source_checkbox` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `task-page/linked-issues`, `integrations/source-control`.
- [ ] **Step 4 :** → PASS ; goldens de la carte (`sidebar/goldens`) relus et mis à jour ; portes.
- [ ] **Step 5 :** commit « app : puces d'issue liée, Réglages > Intégrations (forges) ».

### Task 8 : GitHub Projects v2 — démon, tableau, planche partagée, portée `project`

**Files :** Create `crates/nyris-daemon/src/tasks/projects_v2.rs`, `crates/nyris-app/src/tasks/{board.rs,table.rs,
projects_v2.rs}` ; Modify `crates/nyris-daemon/src/server.rs`, `crates/nyris-fake-forge/src/main.rs`,
`crates/nyris-app/src/commands.rs` ; Test : `#[cfg(test)]` de `projects_v2.rs` (démon et app), `board.rs`,
`table.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : `ForgeCall` en `Bucket::Graphql` (J5d) ; `ItemSource.{accounts, env_token}` (tâche 2) ;
  `SpaceDoc::create_running` ; tâche 6 (détail d'un élément de carte).
- Produces :
  - démon `projects_v2.rs` (`gh api graphql --input -`, requête et variables en JSON sur stdin) : `list(host, owner)`
    (projets des organisations et de l'utilisateur) ; `get(host, project_id, view_id, cursor)` (champs, vues, 100
    éléments par page) ; `field_set(req)` : `updateProjectV2ItemFieldValue` (texte, nombre, date, choix,
    itération), `clearProjectV2ItemFieldValue`, `updateIssueIssueType` ; **une mutation à la fois par hôte**
    (`tokio::sync::Mutex` par hôte, ordre d'arrivée) ; `INSUFFICIENT_SCOPES` ou « required scopes » →
    `projects_scope_missing` ; `TaskItemsChanged` après une mutation ; bras `projects_v2_list`, `projects_v2_get`,
    `projects_v2_field_set`.
  - app `board.rs` (partagé avec Linear, J10e) : `pub(crate) struct Column { option_id: Option<String>, name: String,
    cards: Vec<usize> }` ; `pub(crate) fn columns(items: &[v1::ProjectV2Item], field: &v1::ProjectV2Field) ->
    Vec<Column>` (une colonne par option, « Sans <champ> » en dernier) ; glisser : ligne de dépôt **ambre** entre deux
    cartes, carte déplacée tout de suite, requête envoyée ; échec → carte remise, toast « Le champ n'a pas changé :
    <raison> » ; clavier : menu « Déplacer vers… » (liste des colonnes) ; carte lue « #12, <titre>, colonne <nom> ».
  - app `table.rs` : colonnes de champs, tri, regroupement par un champ ; édition en place (texte, nombre, date,
    choix, itération, type d'issue).
  - app `projects_v2.rs` : choix d'un projet ; vues tableau et planche ; vue `roadmap` → « Vue feuille de route :
    J14 » ; `projects_scope_missing` → bandeau « gh n'a pas la portée project » et bouton « Autoriser dans un
    terminal » : `accounts > 1` → onglet `gh auth switch --hostname <h>`, puis, bandeau relu, `gh auth refresh -h <h>
    -s project` ; `env_token` → « gh utilise GH_TOKEN de l'environnement : gh auth refresh ne le change pas »
    (Orca) ; commande de palette « GitHub Projects… ».
- [ ] **Step 1 : tests rouges** :
  - démon : `graphql_by_stdin` (argv sans requête ni variable) ; `fields_views_items_parsed` (fixture : cinq sortes
    de champs, trois vues, curseur) ; `field_set_shapes` (chaque variante du `oneof` → mutation et entrée attendues ;
    `clear` → `clearProjectV2ItemFieldValue`) ; `tests/tasks.rs` : `projects_v2_scope` (faux `gh` rend l'erreur de
    portée → `projects_scope_missing`) ; `board_drags_serialized` (deux `field_set` lancés ensemble, le premier
    retenu par `wait_for` → le faux voit la seconde mutation après la fin de la première, dans l'ordre d'arrivée) ;
    `field_set_emits_items_changed`.
  - app : `board_columns_from_field` ; `drop_line_is_amber` (seule couleur ambre de la planche) ;
    `drag_failure_reverts` ; `keyboard_move_to` ; `scope_button_steps` (`accounts: 2` → d'abord `gh auth switch
    --hostname github.com`, puis `gh auth refresh -h github.com -s project` ; `accounts: 1` → directement le second) ;
    `env_token_explained` ; `roadmap_deferred` ; `table_edit_in_place`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 graphql_by_stdin fields_views field_set_ projects_v2_scope board_ drop_line drag_failure
  keyboard_move_to scope_button env_token_explained roadmap_deferred table_edit` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `github-project/{board,table,auth-errors}`.
- [ ] **Step 4 :** → PASS ; décomptes de `commands.rs` mis à jour ; portes ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : GitHub Projects v2, tableau et planche ».

### Task 9 : bout en bout, accessibilité, budgets, notices, `features.md` (seule)

**Files :** Create `crates/nyris-app/tests/tasks_ui_e2e.rs` ; Modify `crates/nyris-daemon/tests/tasks.rs`,
`THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : `j10d_tasks_end_to_end` ; tests `perf_` ; notices ; cases cochées.
- [ ] **Step 1 : tests** :
  - `j10d_tasks_end_to_end` (démon réel, faux `gh` et `glab`, app sans tête) : rail → page Tâches ; « Tous les
    projets » → éléments des deux forges ; « Assignées à moi » ; ⌥→ page 2, ⌥← page 1 ; détail d'une issue,
    commentaire ajouté ; « Démarrer un espace » → espace lié, puce `#412` sur sa carte ; planche Projects v2 : un
    « Déplacer vers… » → une mutation ; `nyris tasks show '#412' --open` → le détail s'ouvre.
  - Accessibilité : `a11y_tasks_keyboard` (filtres, pages, détail et planche sans souris) ; `a11y_pager_labels`
    (« Page précédente », « Page 3 », page courante marquée) ; `a11y_state_in_words`.
  - Budgets (§6, `#[ignore]`, `-- --ignored perf_`, `--release`, une fois à la main) : `perf_tasks_page_cached`
    (page en cache ≤ 50 ms) ; `perf_tasks_page_fresh` (page fraîche ≤ 1,5 s, faux `gh` instantané : mesure la part de
    Nyris). Résultat dans le rapport ; un dépassement est signalé, aucun code changé ici.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 j10d_tasks a11y_tasks a11y_pager a11y_state` → FAIL, puis implémenter → PASS.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : pagination (curseur inclusif, dédoublonnage, barre de
  pages), barre de sources, puces d'éléments liés, détail d'élément, planche et tableau de Projects v2, aide de portée
  et `GH_TOKEN`, cartes d'intégrations.
- [ ] **Step 4 :** `docs/features.md` (table ci-dessous). Règle : `[x]` seulement si toute la ligne est servie ;
  sinon `[~]` et le report écrit sur la ligne (« J10d : … ; Linear et Jira → J10e »). Lignes retrouvées **par leur
  texte**, les numéros ont pu glisser.
- [ ] **Step 5 :** suite complète une fois : build du démon, du pty-host et du faux, `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, clippy Windows du démon,
  `cargo fmt --all --check` → verts.
- [ ] **Step 6 :** commit « J10d : bout en bout, accessibilité, notices, features.md ».

**Vérification manuelle (propriétaire, Mac AZERTY, `NYRIS_HOME` et `HOME` de test) :** page Tâches avec un projet
GitHub et un projet GitLab ; ⌥←/⌥→ ; Projects v2 après `gh auth refresh` ; VoiceOver sur la liste, le détail et la
planche.

## `docs/features.md` : lignes de J10d

| Ligne (texte) | Après J10d | Tâche |
|---|---|---|
| « Tasks page: GitHub, GitLab, Linear, Jira items… » (l. 553) | `[~]` J10d : GitHub et GitLab, filtres, pages, démarrer un espace ; Linear et Jira → J10e | 2–6 |
| « Linked issues per workspace (reference chips) » (l. 556) | `[~]` J10d : forges ; Linear et Jira → J10e | 7 |
| « Integrations settings (task trackers, source control) » (l. 557) | `[~]` J10d : gestion de source ; suivis de tickets → J10e | 7 |
| « GitHub Projects (v2) views: table, board, roadmap… » (l. 227, spec l. 228) | `[~]` J10d : tableau, planche, champs, types d'issue ; feuille de route → J14 | 8 |
| « GitHub/GitLab item dialogs… » (l. 234) | `[x]` J10d | 6 |
| Destination « Tâches » du rail (J4 §8) | note « J10d » sur la ligne du rail | 5 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Sources Linear et Jira dans `forge_sources`/`ItemSource` (`src_…`), `Query::Key` servie, `from_item` `linear:`/`jira:` | J10e |
| Planche partagée (`board.rs`) pour Linear ; `chips.rs` déjà prêt pour `linear:`/`jira:` | J10e |
| Section « Suivi de tickets » de `integrations.rs` ; `tracker_sources.hidden` à côté de `tasks.hiddenSources` | J10e |
| `item_prompt` repris par `worker-start --item` (une seule voie d'encadré) | second fusionné de J10b et J10d |
| Champs 20–29 des messages de `tasks.proto` | J10e |
| Feuille de route de Projects v2 ; projets multi-dépôts | J14 |
| Écran Tâches mobile | J11 |

## Self-review

- **(a) Couverture** :

| Spec | Tâche |
|---|---|
| §5.14 Accès (rail, vue `tasks`, palette) | 5 |
| §5.14 Sources, portée, `tasks.lastSource`, masquer | 2, 5, 7 |
| §5.14 Liste, puce « Dans un espace », filtres, recherche | 2, 5 |
| §4 et §5.14 Pages numérotées, 1 000 en mémoire | 2, 5 |
| §5.14 Transport, Ruling recherche groupée, Q16 | 2 |
| §5.14 Détail (l. 234), PR → page de PR | 3, 6 |
| §5.14 Démarrer un espace, encadré, `from_item` (Q11) | 6 |
| §5.14 Puces, Ruling une seule puce, « Modifier les détails » | 7 |
| §5.14 Projects v2, `projects_scope_missing`, mutations en file | 8 |
| §5.14 Réglages > Intégrations (forges) | 7 |
| §5.20 `tasks list|show [--open]`, `AppCommand` 26 | 4 |
| §5.22 et §10.1 numéros, `tasks.v1`, codes | 1 |
| §5.23 clavier, palette, aucun raccourci global | 5, 8 |
| §5.24 ambre, 28 px, états en mot | 5, 7, 8 |
| §5.25 cache 60 s, 1 000 par portée | 2 |
| §6 page en cache et fraîche | 9 |
| §7 Page Tâches, planche au clavier | 5, 8, 9 |
| §8 contenu non fiable, branche validée | 4, 6 |
| §9 `forge_search_budget`, `projects_v2_scope`, pagination | 2, 8 |
| Q13 réglages par `j10_settings_set`, `Desktop` seul | 2, 5, 7 |

- **(b) Types et numéros** : `ItemSource`, `ItemFilters`, `TaskItem` (T1) en T2 à T8 ; identité `source_id:item_id`
  partout (T2 `page.rs`, T4 `parse_ref`, T5 liste) ; `TaskItemShow` (T1) en T4 et T5 ; `Board`/`Column` (T8) repris
  par J10e ; numéros seulement ceux du bloc (246–251, 119–121, 37, 26, 24).
- **(c) Proportion** : neuf tâches ; trois démon (liste, détail, Projects v2 avec son app), une CLI, quatre app ou
  mixtes, une finale ; T2 et T8 les plus lourdes, chacune centrée sur une seule surface.
- **(d) À vérifier au plan par l'implémenteur** : `--include-prs` de `gh search issues` ; inclusivité de
  `updated_before` de GitLab et de `updated:<=` de GitHub (tests sur le faux, doc des CLI) ; `gh issue list
  --search` accepte `sort:updated-desc` ; forme exacte des erreurs de portée de `gh api graphql` ; noms amont de J6 à
  J10a listés au Step 0 de la tâche 1 ; place de l'en-tête d'espace.
