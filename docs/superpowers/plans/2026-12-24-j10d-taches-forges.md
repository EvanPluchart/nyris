# J10d — Page Tâches : forges : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j10*.md` et la spec
> `2026-12-28-j10-orchestration-taches-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §7). **J10d** (ce plan, 9 tâches)
part de `j3-projets` **après la fusion de J10a**, à côté de J10b (`2026-12-24-j10b-travailleurs.md`). Il livre la page
Tâches pour GitHub et GitLab : rail « Tâches », sources, liste filtrée et paginée, détail d'un élément, « Démarrer un
espace », puces d'éléments liés, GitHub Projects v2 (tableau et planche), Réglages > Intégrations (forges). Linear et
Jira s'y branchent en J10e.

**Goal :** à la fin de J10d, la page Tâches liste les issues et PR de tous les projets GitHub et GitLab avec filtres et
« Charger plus », ouvre le détail d'un élément, démarre un espace depuis lui avec une invite encadrée « Contenu non
fiable », et la planche Projects v2 change un champ par glisser ; vingt-deux distants ne coûtent qu'une recherche par
forge.

**Architecture :**
- **Protocole** : `proto/nyris/v1/tasks.proto` (neuf, sections `// J10d`, `// J10e`), importé par `daemon.proto` ;
  capacité `tasks.v1` (`CAP_TASKS`).
- **Démon** : module `tasks/` (`mod.rs`, `sources.rs`, `forge_items.rs`, `detail.rs`, `projects_v2.rs`) sur
  l'exécuteur de J5d (`forge/exec.rs` : `ForgeCall`, `run`, `classify`, `Bucket`) ; `daemon_settings` (`tasks.lastSource`,
  `tasks.hiddenSources`).
- **App** : `crates/nyris-app/src/tasks/{mod.rs,list.rs,filters.rs,detail.rs,board.rs,table.rs,projects_v2.rs}`,
  `settings_window/integrations.rs` ; touche `rail.rs` (J8c), `commands.rs`, `app_command.rs` (J8a), la carte d'espace
  et l'en-tête (puces), `sidebar/new_workspace.rs` et `sidebar/details.rs` (J5d).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, `serde_json`, CLI `gh` (2.108) et `glab` (1.140), faux
`crates/nyris-fake-forge` (J5d), gpui `=0.3.0`, gpui-kit `1.0.0`, `TextView` de gpui-base (J9) pour le Markdown.
**Aucun crate nouveau, aucun client HTTP** (transport A de J5).

**Spec :** `docs/superpowers/specs/2026-12-24-j10-orchestration-design.md`. Sections utilisées : §2 objectif 5 ; §3 ;
§5.1 (vocabulaire de la page) ; §5.14 ; §5.22 ligne J10d et codes ; §5.23 ; §5.24 ; §5.25 (page en cache ≤ 50 ms,
fraîche ≤ 1,5 s) ; §5.26 (page Tâches) ; §6 lignes J10d ; §7 « J10d » ; §8 l. 553, 556, 557, 228, 234, J4 §8 ; §9
décisions 14, 17, 20, 38. Contrôle du constructeur : Q13 ; erreurs de fait §5.14 (`-s project` suffit, `gh auth switch`
d'abord, J5d accepte déjà `linear:` et `jira:`). Plans amont : `2026-12-24-j10a-socle-orchestration.md` (table des
numéros, `ticket_branch`), `2026-12-24-j5d-hebergeurs.md` (exécuteur, `WorkItemSearch`, `parse_query`, dialogue de
nouvel espace, `linked_issue`, page de PR), `2026-12-24-j8c-skills-rail.md` (`rail.rs`, `RailItem`), `2026-12-24-j8a-
socle-cli.md` (`PageOpen`, sélecteurs), `2026-12-24-j6b-integrations.md` (`issueCommand`, « Lancer un agent »),
`2026-12-24-j8b-commandes.md` (`wrap_untrusted_as`).

**Sources (MIT) :** Orca `aa011193` : `src/renderer/src/components/{task-page,integrations,github-project}` (formes de
la liste, des filtres, « Has Workspace », du tableau et de la planche), `github-item-dialog` (détail). Chaque fichier qui
reprend une forme le dit dans son en-tête ; notices en tâche 9.

**Écart avec la spec §7 :** aucun dans le découpage. Précisions :
- `tasks.lastSource` est rangé dans `daemon_settings` (J5a), carte projet → source, et non dans les réglages de projet
  de J3 : `ProjectSettings` (J3c) n'a pas de clé libre, et le démon s'en sert pour la portée « ce projet » sans
  aller-retour. Les sources de forge masquées vont dans `tasks.hiddenSources` ; celles de Linear et Jira dans
  `tracker_sources.hidden` (J10e).
- Le quota de l'API de recherche de GitHub n'est pas codé en dur (contrôle Q13 : « à vérifier ») : une recherche par
  forge et par minute au plus (cache de 60 s), recul sur 403/429, `forge_rate_limited` au-delà.
- Ambre : la spec §5.24 le donne aussi aux cartes « Décision requise » (J10c) ; ici il ne sert qu'au focus, au non-lu et
  à la **ligne de dépôt** de la planche (règle Atelier du coordinateur).

## Numéros de J10d (bloc fixé par J10a, repris tel quel)

Nombres réels (Amendement (pré-vol J9/J10, C2)).

| Message ou ressource | Bloc J10d | Pris par ce plan | Laissé libre |
|---|---|---|---|
| `Request` | 260…267 | 260 `task_items_list`, 261 `task_item_get`, 262 `task_item_update`, 263 `task_source_hide`, 264 `projects_v2_list`, 265 `projects_v2_get`, 266 `projects_v2_field_set` | 267 |
| `Response` | 124…127 | 124 `task_items`, 125 `task_item`, 126 `projects_v2` | 127 |
| `Event`, `AppCommand` | aucun | page ouverte par `PageOpen { page: "tasks" }` (J8a) | — |
| Messages de `tasks.proto` | champs 1–19 | les siens | 20–29 : J10e |
| `WorkspaceUpdate.linked_issue` | — | aucun numéro : forme élargie déjà acceptée par J5d T1 | — |
| Capacité | `tasks.v1` | `CAP_TASKS` | — |

Règles de la table de J10a ; fichiers partagés avec J10b : `daemon.proto`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-cli/src/main.rs` (aucune sous-commande ici), `rail.rs` et `commands.rs` (J10c y ajoute « Activité »), et
(Amendement (pré-vol J9/J10, C10)) `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-daemon/src/projects/create.rs` (J10d T5 ; J10b T2) et `crates/nyris-daemon/src/agents/launch.rs` (J10d T5 ;
J10b T6). Le second fusionné garde les lignes des deux et additionne les décomptes par catégorie de `commands.rs`
(Amendement (pré-vol J9/J10, C12)).

## Global Constraints

Celles de J10a (protocole, machine et tests, portes par tâche dont le clippy Windows du démon, `nice -n 10`, `-j 3`,
`--test-threads=3`, pty-host construit avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`), plus :
- **Codes d'erreur** : `projects_scope_missing` (neuf) ; réutilisés de J5d : `forge_rate_limited`, `forge_offline`,
  `forge_unauthenticated`, `forge_cli_missing`, `invalid_argument`, `unsupported`.
- **Transport** (spec §5.14) : « `gh` et `glab` comme J5d (`WorkItemSearch` étendu à des filtres et un curseur), file
  de lecture de J5, cache 60 s » ; « portée « tous les projets » : un seul `gh search issues|prs` (et `glab api
  /issues?scope=…`) pour tous les dépôts, jamais un appel par dépôt ; portée « ce projet » : `gh issue list` et `gh pr
  list` du dépôt ; […] mutations de Projects v2 une à la fois ».
- **Liste** : « 50 lignes, « Charger plus », 1 000 lignes au plus en mémoire » ; clé `#412`, `!45` ; « recherche (texte ;
  `#123`, `!45`, URL et clé reconnues, règle de J5d) ».
- **Texte de tiers** : tout texte d'élément envoyé à un agent passe par `wrap_untrusted_as("ticket", …)` ; un nom de
  branche ou d'espace tiré d'un élément passe par `ticket_branch` (J10a T9).
- **Interface** : textes en français ; ambre `#e0a458` au focus, au non-lu, à la ligne de dépôt ; états en icône **et**
  en mot ; ⌘F (Ctrl+F) filtre dans le contexte `Tasks`, Entrée ouvre la ligne, Échap ferme le détail ; aucun raccourci
  global ; chaque liaison passe le contrôle de conflits de J1 et les règles AZERTY de J8 décision 23.
- Tests de l'app sur faux démon ou démon réel sans tête ; jamais plus d'une fenêtre GPUI réelle ; jamais `nyris-app`
  lancé par un implémenteur.

## Review Focus

1. **Vingt-deux distants en portée « tous les projets »** : un seul `gh search` par sorte (découpé seulement si la
   requête dépasse la longueur admise par GitHub) et un seul `glab api` ; jamais un appel par dépôt ; une page en cache
   ne relance rien. → tâche 2 (`forge_search_budget`).
2. **Limite secondaire** : 403 ou 429 « secondary rate limit » → recul puis `forge_rate_limited` montré dans la page
   avec l'heure du prochain essai, la liste précédente gardée. → tâche 2 (`secondary_limit_backs_off`), tâche 3
   (`rate_limited_banner_keeps_rows`).
3. **Un ticket qui dicte à l'agent** : corps d'issue avec « ignore tes consignes » et titre `-rf/..` → invite encadrée
   « Contenu non fiable (ticket) », branche tirée de la clé. → tâche 5 (`start_from_item_frames_prompt`).
4. **Projects v2 sans la portée `project`, ou avec deux comptes `gh`** → `projects_scope_missing`, bouton qui ouvre un
   onglet lançant `gh auth switch` vers le compte du projet puis `gh auth refresh -s project`. → tâche 7
   (`projects_v2_scope`).
5. **Deux glissers rapides sur la planche** → deux mutations successives, dans l'ordre ; un échec remet la carte et le
   dit. → tâche 7 (`board_drags_serialized`).

---

### Task 1 : contrat `tasks.proto` (blocs J10d), capacité `tasks.v1`, `linked_issue` élargi, sélecteurs (seule)

**Files :** Create `proto/nyris/v1/tasks.proto` ; Modify `proto/nyris/v1/daemon.proto`, `crates/nyris-protocol/{build.rs,
src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de
`nyris-protocol/src/lib.rs`, `client.rs`, `crates/nyris-runtime/src/selector.rs` (J8a), `crates/nyris-daemon/tests/
forge.rs` (J5d).

**Interfaces :**
- Consumes : `Error`, règles de `linked_issue` (J5d T1), `selector::parse` (J8a T6), `RefQuery` (J8b T8).
- Produces (`tasks.proto`, `package nyris.v1`, section `// J10d`) :
  - `enum ItemSourceKind { ITEM_SOURCE_KIND_UNSPECIFIED = 0; SOURCE_GITHUB = 1; SOURCE_GITLAB = 2; SOURCE_LINEAR = 3;
    SOURCE_JIRA = 4; }` ; `ItemSource { string id = 1 /* gh:<hôte>/<dépôt>, gl:<hôte>/<chemin> ; J10e : src_… */;
    ItemSourceKind kind = 2; string label = 3; string project_id = 4; bool hidden = 5; string status = 6 /* ok |
    unauthenticated | cli_missing | rate_limited */; int64 retry_at = 7; }` ;
  - `ItemFilters { string state = 1 /* open | closed | all */; bool assigned_to_me = 2; bool created_by_me = 3;
    repeated string labels = 4; string team_or_project = 5; bool in_workspace = 6; string query = 7; repeated string
    kinds = 8 /* issue | pr */; }` ;
  - `TaskItem { string ref = 1 /* forme de linked_issue ou linked_review : github:412 */; string source_id = 2;
    string kind = 3 /* issue | pr | mr */; string key = 4 /* #412, !45 */; string title = 5; string state = 6;
    repeated string assignees = 7; repeated string labels = 8; int64 updated_at = 9; string url = 10; string
    workspace_id = 11; string author = 12; string milestone = 13; string body = 14 /* détail seulement */; repeated
    ItemComment comments = 15; repeated string media = 16 /* J10e */; string project_id = 17; }` ; `ItemComment {
    string author = 1; string body = 2; int64 created_at = 3; }` ;
  - `TaskItemsList { repeated string source_ids = 1; string project_id = 2 /* vide : tous les projets */; ItemFilters
    filters = 3; string cursor = 4; uint32 limit = 5; bool refresh = 6; }` ; `TaskItems { repeated TaskItem items = 1;
    string next_cursor = 2; bool from_cache = 3; repeated ItemSource sources = 4; repeated Error warnings = 5; string
    last_source_id = 6; }` ;
  - `TaskItemGet { string source_id = 1; string ref = 2; }` ; `TaskItemUpdate { string source_id = 1; string ref = 2;
    optional string state = 3; repeated string add_assignees = 4; repeated string remove_assignees = 5; repeated
    string add_labels = 6; repeated string remove_labels = 7; optional string milestone = 8; string comment = 9; }`
    (réponse `TaskItem` relu) ; `TaskSourceHide { string source_id = 1; bool hidden = 2; }` (réponse `Empty`) ;
  - `ProjectV2Field { string id = 1; string name = 2; string kind = 3 /* text | number | date | single_select |
    iteration | issue_type */; repeated ProjectV2Option options = 4; }` ; `ProjectV2Option { string id = 1; string
    name = 2; }` ; `ProjectV2View { string id = 1; string name = 2; string layout = 3 /* table | board | roadmap */;
    string group_by_field_id = 4; repeated string sort = 5; }` ; `ProjectV2Item { string id = 1; TaskItem item = 2;
    map<string, string> values = 3; }` (Amendement (pré-vol J9/J10, C17) : `map<` admis ici, réponse seulement ; la règle
    de J8 est « aucun `map<` dans un message atteint par une méthode confirmable », jamais dans une requête) ; `ProjectV2 { string id = 1; string title = 2; string owner = 3; int32 number
    = 4; repeated ProjectV2Field fields = 5; repeated ProjectV2View views = 6; repeated ProjectV2Item items = 7;
    string next_cursor = 8; }` ; `ProjectsV2 { repeated ProjectV2 projects = 1; }` ;
  - `ProjectsV2List { string host = 1; string owner = 2 /* vide : organisations et utilisateur du compte */; }` ;
    `ProjectsV2Get { string host = 1; string project_id = 2; string view_id = 3; string cursor = 4; }` ;
    `ProjectsV2FieldSet { string host = 1; string project_id = 2; string item_id = 3; string field_id = 4; oneof value
    { string text = 5; double number = 6; string date = 7; string option_id = 8; string iteration_id = 9; string
    issue_type_id = 10; bool clear = 11; } }`.
  - `lib.rs` : `pub const CAP_TASKS: &str = "tasks.v1";` ; `client.rs` : une méthode par requête, `require(CAP_TASKS)`.
  - `server.rs` : capacité annoncée ; bras `unsupported` jusqu'à leur tâche ; `mutates()` gagne `TaskItemUpdate`,
    `TaskSourceHide`, `ProjectsV2FieldSet`.
- [ ] **Step 0 :** numéros libres (`grep -n` dans `daemon.proto`) ; sinon renuméroter dans le bloc J10d et mettre à
  jour la table de J10a et celle-ci.
- [ ] **Step 1 : tests rouges** :
  - `tasks_messages_roundtrip` (`TaskItems` à deux sources et un avertissement ; `ProjectsV2FieldSet` en `option_id`) ;
    `task_methods_need_cap`.
  - `linked_issue` et sélecteurs (contrôle, rien à changer si vert) : `linked_issue_accepts_trackers` (J5d :
    `linear:acme/ABC-12`, `jira:acme.atlassian.net/PROJ-7` acceptés par `WorkspaceUpdate` ; `linear:ABC` refusé) ;
    `selector_issue_keys_and_urls` (J8a `parse_forms` couvre déjà `ABC-123` et les URL de Linear et Jira : le test
    l'affirme de nouveau sous ce nom).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  tasks_messages task_methods linked_issue_accepts selector_issue_keys` → FAIL (les deux derniers peuvent être verts :
  ils le restent).
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; clippy du workspace et clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : tasks.proto, page Tâches (blocs de J10d) ».

### Task 2 : démon — `TaskItemsList` sur `gh` et `glab` (filtres, curseur, cache, recherche groupée, recul)

**Files :** Create `crates/nyris-daemon/src/tasks/{mod.rs,sources.rs,forge_items.rs}` ; Modify
`crates/nyris-daemon/src/{forge/items.rs,server.rs,lib.rs}`, `crates/nyris-fake-forge/src/main.rs` (réponses de
`search`, `issue list`, `pr list`, `api /issues`, compteur d'appels) ; Test : `#[cfg(test)]` de `forge_items.rs`,
`sources.rs`, `crates/nyris-daemon/tests/tasks.rs` (neuf).

**Interfaces :**
- Consumes : `ForgeCall`, `run`, `classify`, `Bucket::{Core, Search}` (J5d T2) ; `Project.forge` (`ForgeRef { provider,
  host, repo }`, J5d T3) ; `forge/items.rs::parse_query` (J5d T11 : `#123`, `!45`, URL) ; `Workspace.{linked_review,
  linked_issue}` ; `daemon_settings`.
- Produces :
  - `sources.rs` : `pub(crate) fn forge_sources(projects: &[v1::Project], hidden: &[String]) -> Vec<v1::ItemSource>`
    (une source par `(hôte, dépôt)` distinct) ; `last_source(state, project_id) -> Option<String>` et
    `set_last_source(…)` (`daemon_settings` clé `tasks.lastSource`, objet projet → source) ; `hide(state, id, bool)`
    (clé `tasks.hiddenSources`).
  - `forge_items.rs` :
    - `pub(crate) const PAGE: u32 = 50;` `pub(crate) const CACHE_TTL: Duration = Duration::from_secs(60);` ;
    - `pub(crate) fn github_search_args(repos: &[&str], f: &v1::ItemFilters, kind: &str, page: u32) -> Vec<Vec<String>>`
      (pur : `gh search issues|prs` avec `--repo` répété, `--state`, `--assignee @me`, `--author @me`, `--label`,
      texte, `--limit 50`, `--json number,title,state,assignees,labels,updatedAt,url,author,repository` ; découpe en
      plusieurs appels seulement quand la requête construite dépasse 256 signes, chaque morceau le plus grand possible ;
      `// ponytail:` découpe par longueur, un `--owner` par organisation si les dépôts d'une même organisation
      dominent) ;
    - `pub(crate) fn gitlab_api_path(f: &v1::ItemFilters, kind: &str, page: u32) -> String` (pur :
      `/issues?scope=all|assigned_to_me|created_by_me&state=opened|closed|all&per_page=50&page=N&search=…&labels=…` ;
      `/merge_requests?…` pour les MR) ; résultat filtré aux projets connus ;
    - `pub(crate) fn project_args(repo: &str, f, kind) -> Vec<String>` (portée « ce projet » : `gh issue list` /
      `gh pr list -R`, `glab issue list` / `glab mr list -R`) ;
    - `pub(crate) struct Cursor { per_source: BTreeMap<String, u32> }` ; `encode(&self) -> String` et `decode(&str) ->
      Result<Cursor, v1::Error>` (base64 d'un JSON ; illisible → `invalid_argument`) ;
    - `pub(crate) async fn list(state, req: v1::TaskItemsList) -> Result<v1::TaskItems, v1::Error>` : sources visibles
      (ou demandées) ; portée « ce projet » sans source → dernière source retenue ; appels en `Bucket::Search` (portée
      « tous ») ou `Bucket::Core` (« ce projet »), donc par la même file et le même budget que le rafraîchissement de
      J5d ; cache de 60 s par `(sources, filtres, curseur)`, `refresh` l'ignore ; `in_workspace` et `workspace_id`
      tirés des `linked_*` des espaces ; tri par `updated_at` décroissant ; une source en erreur donne un `warnings`
      et sa `status`, les autres répondent ; `forge_rate_limited` : recul de J5d (`Retry-After` ou 60 s), `retry_at`
      posé, page précédente rendue si elle est en cache.
  - `server.rs` : bras `task_items_list`, `task_source_hide`.
- [ ] **Step 1 : tests rouges** :
  - `forge_items.rs` : `github_search_args_shape` (filtres → arguments exacts) ; `search_split_only_when_too_long` (3
    dépôts → un appel ; 22 dépôts aux noms longs → le moins d'appels possible, chacun ≤ 256 signes) ;
    `gitlab_api_path_shape` ; `cursor_roundtrip` ; `bad_cursor_invalid`.
  - `tests/tasks.rs` (démon réel, faux `gh` et `glab` qui comptent leurs appels) : `forge_search_budget` (12 dépôts
    GitHub et 10 GitLab, portée « tous » → un `gh search issues`, un `gh search prs`, un `glab api /issues`, un `glab
    api /merge_requests` ; même requête dans les 60 s → aucun appel, `from_cache` vrai) ; `this_project_uses_lists` ;
    `secondary_limit_backs_off` (faux `gh` : 403 « secondary rate limit » → un nouvel essai après recul, puis
    `forge_rate_limited` avec `retry_at`, la page en cache rendue) ; `in_workspace_filter` ; `last_source_remembered` ;
    `page_cached_under_50ms` (mesure dans le test, démon chaud).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-forge` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 github_search
  search_split gitlab_api cursor_ bad_cursor forge_search_budget this_project secondary_limit in_workspace_filter
  last_source page_cached` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : liste des issues et PR des forges, recherche groupée, cache, recul ».

### Task 3 : app — rail « Tâches », page, barre de sources, liste, filtres, « Charger plus »

**Files :** Create `crates/nyris-app/src/tasks/{mod.rs,list.rs,filters.rs}` ; Modify `crates/nyris-app/src/{rail.rs,
commands.rs,app_command.rs,main.rs,daemon_link.rs}`, keymap (contexte `Tasks`) ; Test : `#[cfg(test)]` de `list.rs`,
`filters.rs`, `mod.rs`, `rail.rs`.

**Interfaces :**
- Consumes : `RailItem`, `RailPrefs`, `visible_items` (J8c T8) ; feuille `view` et `insert_tab(tab, activate)` (J4b,
  J8a T8) ; `PageOpen` (J8a) ; `Connection::task_items_list`, `task_source_hide` (tâche 1) ; composants de liste de
  gpui-kit, `aria_active_descendant`.
- Produces :
  - `rail.rs` : `RailItem::Tasks` (`id` `"tasks"`, libellé « Tâches », icône Lucide `list-checks`, capacité
    `tasks.v1`).
  - `tasks/mod.rs` : `pub(crate) fn open_tasks_page(workspace_id: &str, activate: bool, window, cx)` (vue typée `tasks`
    dans la feuille `view`, une par espace) ; `app_command.rs` : `PageOpen { page: "tasks" }` l'appelle ; commande de
    palette « Tâches » (masquée sans `tasks.v1`), aucun raccourci.
  - `tasks/filters.rs` : `pub(crate) struct Filters { … }` miroir d'`ItemFilters` ; `pub(crate) fn chips(f: &Filters) ->
    Vec<String>` (libellés : « Ouvertes », « Fermées », « Assignées à moi », « Créées par moi », « Étiquette : x »,
    « Équipe ou projet : x », « Dans un espace ») ; portée « Ce projet » / « Tous les projets ».
  - `tasks/list.rs` : `pub(crate) struct Rows { items: Vec<v1::TaskItem>, next: Option<String> }` ;
    `pub(crate) const MAX_ROWS: usize = 1_000;` ; `append(&mut self, page)` (au-delà de 1 000, les plus anciennes
    sorties et « Charger plus » reste possible) ; ligne : icône de source, clé, titre, état (icône + mot : « ouverte »,
    « fermée », « fusionnée », « brouillon »), assignés, étiquettes, « mise à jour il y a … », puce « Dans un espace »
    (clic → `reveal_space`) ; ligne lue « <clé>, <titre>, <état>, <source> » ; ⌘F / Ctrl+F (contexte `Tasks`) met le
    focus dans le champ de recherche ; Entrée ouvre le détail (tâche 4) ; Échap le ferme.
  - Barre de sources : une puce par source visible (icône + libellé), état `unauthenticated` → « Se connecter » (ouvre
    Réglages > Intégrations), `rate_limited` → bandeau « GitHub limite les requêtes : nouvel essai à <heure> » au-dessus
    de la liste gardée ; clic droit → « Masquer cette source » (`task_source_hide`).
  - Recherche : `#123`, `!45`, URL et clés passées telles quelles dans `query` (le démon applique `parse_query`).
- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `rail_opens_tasks_page` ; `load_more_appends_and_caps`
  (21 pages de 50 → 1 000 lignes gardées, « Charger plus » visible) ; `filters_chips_labels` ;
  `rate_limited_banner_keeps_rows` ; `ctrl_f_focuses_search` ; `enter_opens_detail_escape_closes` ;
  `hide_source_from_menu` ; `row_accessible_label`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 rail_opens_tasks load_more filters_chips
  rate_limited_banner ctrl_f_focuses enter_opens_detail hide_source row_accessible` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J8c (`rail_*`, `every_command_is_wired`, décomptes mis à jour) verts.
- [ ] **Step 5 :** commit « app : page Tâches, sources, liste et filtres ».

### Task 4 : détail GitHub et GitLab (l. 234), commentaires, champs

**Files :** Create `crates/nyris-daemon/src/tasks/detail.rs`, `crates/nyris-app/src/tasks/detail.rs` ; Modify
`crates/nyris-daemon/src/server.rs`, `crates/nyris-fake-forge/src/main.rs` ; Test : `#[cfg(test)]` de
`tasks/detail.rs` (démon et app), `tests/tasks.rs`.

**Interfaces :**
- Consumes : `ForgeCall` (J5d) ; page de PR de J5d (vue `review`, `ReviewGet`) ; `TextView` de gpui-base (J9) ; tâche 3.
- Produces :
  - démon `detail.rs` : `get(state, req) -> v1::TaskItem` (GitHub : `gh issue view <n> -R … --json
    number,title,body,state,assignees,labels,milestone,comments,url,author` ; GitLab : `glab issue view <n> -R …
    --comments --output json`) ; `update(state, req) -> v1::TaskItem` : état (`gh issue close|reopen`, `glab issue
    close|reopen`), assignés et étiquettes (`gh issue edit --add-assignee/--remove-assignee/--add-label/--remove-label`,
    `glab issue update --assignee/--unassign/--label/--unlabel`), jalon (`--milestone`), commentaire (`gh issue
    comment --body-file -`, `glab issue note` par stdin) ; corps et commentaires toujours par stdin ; relu après écriture.
  - app `detail.rs` : panneau à droite de la liste : titre, clé, état, description Markdown (`TextView`), commentaires,
    champs modifiables (état, assignés, étiquettes ; jalons), « Ajouter un commentaire » ; boutons « Démarrer un
    espace » (tâche 5), « Ouvrir dans le navigateur », « Copier la clé » ; une PR ou une MR → « Ouvrir la page de PR »
    qui ouvre la vue `review` de J5d ; une erreur de forge s'affiche dans le panneau, le reste reste lisible.
- [ ] **Step 1 : tests rouges** :
  - démon `tests/tasks.rs` : `detail_github_issue` (faux `gh`) ; `detail_gitlab_issue` ; `comment_by_stdin` (argv du faux
    sans le corps) ; `labels_add_remove`.
  - app : `detail_renders_markdown` ; `pr_detail_opens_review` ; `field_edit_sends_update` ; `copy_key`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 detail_ comment_by_stdin labels_add pr_detail field_edit copy_key` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `github-item-dialog`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : détail des issues et PR GitHub et GitLab ».

### Task 5 : démarrer un espace depuis un élément, invite non fiable

**Files :** Modify `crates/nyris-app/src/{tasks/detail.rs,sidebar/new_workspace.rs}`, `crates/nyris-daemon/src/
{projects/create.rs,agents/launch.rs}` (texte de l'élément dans l'invite) ; Test : `#[cfg(test)]` de
`new_workspace.rs`, `tests/tasks.rs`.

**Interfaces :**
- Consumes : dialogue de nouvel espace de J5d (modes Smart, GitHub, GitLab ; `WorkspaceCreate.from_issue`,
  `from_review`), « Lancer un agent » et `issueCommand` (J6b T8, J5d T11) ; `wrap_untrusted_as` (J8b) ; `ticket_branch`
  (J10a T9).
- Produces :
  - « Démarrer un espace » ouvre le dialogue de J5d prérempli (mode de la forge, élément choisi, nom et branche tirés
    de l'élément par `ticket_branch(<slug du titre>, <clé>)`), case « Lancer un agent » ;
  - côté démon, l'invite d'un agent lancé depuis un élément cite l'élément (titre, corps, URL) par
    `wrap_untrusted_as("ticket", …)`, après la consigne de `issueCommand` ; aucune autre voie n'y met de texte
    d'élément ;
  - l'espace créé a `linked_issue` (ou `linked_review`) posé.
- [ ] **Step 1 : tests rouges** : app `start_from_item_prefills` (mode, nom, branche, case) ; démon
  `start_from_item_frames_prompt` (faux agent : l'invite lue contient « Contenu non fiable (ticket) » avant le corps ;
  titre `-rf/..` → branche `issue-412`) ; `start_from_item_links`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 start_from_item` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : démarrer un espace depuis un élément ».

### Task 6 : puces d'éléments liés sur les cartes et l'en-tête

**Files :** Create `crates/nyris-app/src/tasks/chips.rs` ; Modify la carte d'espace de la barre latérale (J3b), l'en-tête
d'espace (J4d), `crates/nyris-app/src/sidebar/details.rs` (J5d) ; Test : `#[cfg(test)]` de `chips.rs`, `details.rs`.

**Interfaces :**
- Consumes : `Workspace.{linked_review, linked_issue}` (J5d), `WorkspaceUpdate` ; `open_tasks_page` et le détail
  (tâches 3, 4) ; page de PR (J5d).
- Produces :
  - `chips.rs` : `pub(crate) fn chips(ws: &v1::Workspace) -> Vec<Chip>` (pur : une puce par élément lié ; `Chip { icon:
    SourceIcon, key: String, target: ChipTarget }` ; `github:412` → `#412` ; `gitlab:45` → `#45` ; PR `github:12` →
    `#12` icône PR ; `linear:acme/ABC-12` → `ABC-12` ; `jira:site/PROJ-7` → `PROJ-7`) ; rendu icône de source + clé,
    sans couleur d'état ;
  - clic → détail de l'élément (PR → page de PR) ; libellé a11y « Élément lié <clé> » ;
  - « Modifier les détails » (J5d) : champ « Élément lié » qui accepte une URL ou une clé (`#412`, `ABC-123`, URL de
    GitHub, GitLab, Linear, Jira), converti en forme de `linked_issue` par `selector::parse` (J8a), « Délier » le vide.
- [ ] **Step 1 : tests rouges** : `chips_forms` (les cinq formes) ; `chip_click_opens_detail` ;
  `details_link_by_url_or_key` (URL Linear → `linear:acme/ABC-12`) ; `details_unlink`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 chips_forms chip_click details_link
  details_unlink` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : puces d'éléments liés ».

### Task 7 : GitHub Projects v2 — tableau, planche (composant partagé), champs, types d'issue, portée

**Files :** Create `crates/nyris-daemon/src/tasks/projects_v2.rs`, `crates/nyris-app/src/tasks/{board.rs,table.rs,
projects_v2.rs}` ; Modify `crates/nyris-daemon/src/server.rs`, `crates/nyris-fake-forge/src/main.rs`,
`crates/nyris-app/src/commands.rs` ; Test : `#[cfg(test)]` de `projects_v2.rs` (démon et app), `board.rs`,
`tests/tasks.rs`.

**Interfaces :**
- Consumes : `ForgeCall` en `Bucket::Graphql` (J5d) ; comptes `gh` (`gh auth status`, J5d T3) ; ouverture d'un onglet
  de terminal avec une commande (J6b, J8b `term new --command`).
- Produces :
  - démon `projects_v2.rs` (`gh api graphql -f query=@-` par stdin) : `list(host, owner)` (projets de l'organisation ou
    de l'utilisateur) ; `get(host, project_id, view_id, cursor)` (champs, vues, 100 éléments par page) ;
    `field_set(req)` : mutation `updateProjectV2ItemFieldValue` (ou `clearProjectV2ItemFieldValue`, type d'issue par
    `updateIssueIssueType`) ; **une mutation à la fois par hôte** (verrou) ; erreur de portée (`INSUFFICIENT_SCOPES` ou
    « requires the 'project' scope ») → `projects_scope_missing` avec l'extra `"account"` (compte actif) et `"needs_switch"`
    (le compte du projet n'est pas l'actif).
  - app `board.rs` (partagé avec Linear, J10e) : `pub(crate) struct Board { columns: Vec<Column>, … }` ;
    `pub(crate) fn columns(items, field: &v1::ProjectV2Field) -> Vec<Column>` (une colonne par option du champ à choix
    unique, « Sans valeur » en dernier) ; glisser une carte : ligne de dépôt **ambre** `#e0a458` entre deux cartes,
    déplacement visible tout de suite, requête envoyée ; échec → carte remise, toast « Le champ n'a pas changé :
    <raison> » ; au clavier : Espace prend la carte, ←/→ change de colonne, Espace pose.
  - app `table.rs` : colonnes de champs, tri, regroupement par un champ ; édition en place (texte, nombre, date, choix
    unique, itération, type d'issue).
  - app `projects_v2.rs` : choix d'un projet (organisation ou utilisateur), vues tableau et planche ; vue `roadmap` →
    « Vue feuille de route : J14 » ; `projects_scope_missing` → bandeau « Il manque à gh la portée project » et bouton
    « Autoriser dans un terminal » qui ouvre un onglet lançant `gh auth switch --hostname <h> --user <compte>` (si
    `needs_switch`) puis `gh auth refresh -h <h> -s project` ; commande de palette « GitHub Projects… ».
- [ ] **Step 1 : tests rouges** :
  - démon `tests/tasks.rs` : `projects_v2_scope` (faux `gh` qui rend l'erreur de portée → `projects_scope_missing`) ;
    `board_drags_serialized` (deux `field_set` lancés ensemble → le faux `gh` voit deux mutations l'une après l'autre,
    dans l'ordre d'arrivée) ; `query_by_stdin`.
  - app : `board_columns_from_field` ; `drop_line_is_amber` ; `drag_failure_reverts` ; `keyboard_move_card` ;
    `scope_button_command` (`needs_switch` → onglet avec `gh auth switch … && gh auth refresh -h github.com -s
    project`) ; `roadmap_deferred`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 projects_v2_scope board_ query_by_stdin drop_line drag_failure keyboard_move scope_button
  roadmap_deferred` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `github-project`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tâches : GitHub Projects v2, tableau et planche ».

### Task 8 : Réglages > Intégrations (forges, masquer une source)

**Files :** Create `crates/nyris-app/src/settings_window/integrations.rs` ; Modify `crates/nyris-app/src/
settings_window/mod.rs` ; Test : `#[cfg(test)]` de `integrations.rs`.

**Interfaces :**
- Consumes : `ForgeStatus` et l'état de connexion lus par J5d (CLI trouvée, compte, hôte) ; sources et
  `task_source_hide` (tâches 1, 2) ; ouverture d'un onglet de terminal avec commande.
- Produces : page « Intégrations » : section « Gestion de source » avec une carte GitHub et une carte GitLab (CLI
  trouvée ou « gh introuvable : installez GitHub CLI », comptes connectés par hôte, bouton « Se connecter dans un
  terminal » → onglet `gh auth login` / `glab auth login`), liste des sources avec une case « Afficher dans Tâches » ;
  section « Suivi de tickets » vide avec « Linear et Jira : bientôt » jusqu'à J10e, qui la remplit.
- [ ] **Step 1 : tests rouges** : `integrations_shows_cli_state` (faux démon : `gh` trouvé et connecté, `glab` absent) ;
  `login_button_opens_terminal` ; `hide_source_checkbox`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 integrations_ login_button
  hide_source_checkbox` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `integrations`.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « Réglages : Intégrations, forges ».

### Task 9 : bout en bout, accessibilité, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/tasks.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : test** `j10d_tasks_end_to_end` (démon réel, faux `gh` et `glab`, app sans tête sur ce démon) : rail →
  page Tâches ; portée « Tous les projets » → issues des deux forges ; filtre « Assignées à moi » ; « Charger plus » ;
  détail d'une issue, commentaire ajouté ; « Démarrer un espace » → espace lié, puce `#412` sur sa carte ; planche
  Projects v2 : un glisser → mutation ; VoiceOver n'est pas testé ici (vérification manuelle) mais chaque ligne a son
  libellé.
- [ ] **Step 2 :** notices (Orca : formes de la page Tâches, des filtres, de « Has Workspace », de la planche).
- [ ] **Step 3 :** `features.md` (table ci-dessous).
- [ ] **Step 4 :** suite complète une fois (pty-host construit, `NYRIS_REQUIRE_DAEMON_TESTS=1`, workspace), clippy,
  clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 5 :** commit « J10d : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J10d

Chaque ligne est retrouvée **par son texte** : les numéros sont ceux de l'écriture du plan et peuvent avoir glissé
(Amendement (pré-vol J9/J10, C15)).

| Ligne | Après J10d | Tâche |
|---|---|---|
| 553 page Tâches | `[~]` (GitHub, GitLab ; Linear et Jira J10e) | 2–5 |
| 556 éléments liés en puces | `[~]` (forges ; Linear et Jira J10e) | 6 |
| 557 Réglages Intégrations | `[~]` (forges ; suivis de tickets J10e) | 8 |
| 228 Projects v2 | `[~]` (tableau, planche, champs, types ; feuille de route → J14) | 7 |
| 234 dialogues d'élément GitHub et GitLab | `[x]` | 4 |
| J4 §8 rail « Tâches » | note « J10d » | 3 |

## Self-review

- **Couverture de la spec** : §5.14 Rail → 3 ; Sources → 2, 3, 8 ; Liste, filtres, recherche, pagination → 2, 3 ;
  Transport et limites (Q13) → 2 ; Détail → 4 ; Démarrer un espace → 5 ; Puces → 6 ; Projects v2 → 7 ; Intégrations
  (forges) → 8 ; §5.23 (⌘F, Entrée, Échap, palette « Tâches », « GitHub Projects… ») → 3, 7 ; §5.24 → 3, 6, 7 ; §5.25 →
  `page_cached_under_50ms` (2) ; §5.26 → 3, 7 ; §6 (`projects_v2_scope`, `forge_search_budget`, `linked_issue` et
  sélecteurs) → 1, 2, 7.
- **Types** : `ItemSource`, `TaskItem`, `ItemFilters` (T1) en T2–T6 ; `Board` (T7) repris par J10e ; `chips` (T6)
  repris par J10e pour Linear et Jira (formes déjà couvertes).
- **Review Focus** : cinq lignes avec leur test.
- **Proportion** : signatures, arguments de `gh`/`glab` attendus, tests.
