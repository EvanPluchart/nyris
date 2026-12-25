# J3b — Barre de gauche : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J3 compte quatre plans, J3a → J3b → (J3c ∥ J3d) (spec §7). **J3b** (ce plan, 10 tâches) donne à l'app
sa barre de projets : modèle client de l'instantané `project.v1`, document `ui.sidebar`, planificateur pur et ses
goldens, vue (en-têtes, cartes v2 et compactes), clavier, changement d'espace, commandes « Projets », ajout et import,
menus, largeur et options, accessibilité. Il consomme le protocole et les méthodes du runtime de J3a, jamais les
internes du démon. Création et suppression de worktrees : J3c ; organisation (groupes, glisser-déposer, statuts,
lignée, filtres complets) : J3d.

**Goal :** voir et piloter au clavier, dans la barre de gauche, les projets, groupes et espaces du démon ; activer un
espace ouvre sa propre disposition de terminaux ; l'app rouverte retrouve le dernier espace actif.

**Architecture :** un `ProjectsModel` (entité GPUI) tient l'instantané (`ProjectList`, relu à chaque
`ProjectsChanged`) et le document `ui.sidebar` (`LayoutGet` / `LayoutSet`, fusion sur `conflict`). Une fonction
pure `plan(…)` en tire les lignes ; la vue `SidebarView` ne fait que les peindre et tenir la sélection. Changer
d'espace remplace l'entité `Workspace` de la coquille par une neuve, liée à la disposition `ws:<id>` (le format de
l'arbre ne change pas). Toute la barre exige `CAP_PROJECT` et `CAP_LAYOUT_WORKSPACE`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, tokio 1.54, prost, `serde_json`. Aucune dépendance
nouvelle (ni `insta`, ni `unicode-normalization`).

**Spec :** `docs/superpowers/specs/2026-12-21-j3-projets-sidebar-design.md` (§5.4 compatibilité, §5.5, §5.6 ajout,
création, retrait, import, §5.9, §5.10, §5.11 masquage, §6 « Barre », §7 « J3b », §9 décisions 4, 5, 10, 11, 12, 14,
15). Plan du socle : `2026-12-21-j3a-socle-projets.md` (messages, codes d'erreur). Plan modèle de l'app :
`2026-12-20-j2b-vue-terminal.md`. Relevés : `.superpowers/research/orca-sidebar-ui.md`,
`.superpowers/research/nyris-state-and-orca-data.md` (partie A).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local d'Orca (chemin donné au dispatch)
(commit `aa011193`). Utiles : `src/shared/sidebar-list/sorting/text-order.ts`,
`src/shared/sidebar-list/sections/root-project-order.ts`, `src/shared/workspace-view/workspace-row-sort.ts`,
`src/renderer/src/components/sidebar/__goldens__/sidebar-list-stamp-order/`, `…/worktree-list/navigation/use-keyboard.ts`,
`src/shared/repository/appearance/repo-badge-color.ts`, `src/shared/workspace/status/workspace-status-defaults.ts`.
Chaque fichier qui reprend une valeur ou une règle le dit dans son en-tête ; les notices sont écrites en une fois en
tâche 10.

## Carte du parallélisme

L'ordre d'exécution diffère de la numérotation de la spec (gardée pour les renvois) : **1 → (2 ∥ 5) → 3 → 4 → 7 → 8
→ 6 → 9 → 10.** Les commandes (6) passent après l'ajout (7) et les menus (8) : l'assertion du compte « Projets »
n'arrive qu'une fois chaque commande câblée ; 7 et 8 ajoutent les leurs au registre sans compte.

| Phase | Voie | Tâches | Fichiers touchés (aucun en commun entre les voies d'une phase) |
|---|---|---|---|
| 1 | seule | 1 | `sidebar/{mod.rs,state.rs,model.rs}`, `main.rs`, `shell.rs`, `test_support.rs`, `workspace.rs` (aide de test déplacée) |
| 2 | **A** (pur) | 2 | `sidebar/{text_order.rs,plan.rs}`, `sidebar/goldens/*.txt` |
| 2 | **B** (espaces) | 5 | `workspace.rs`, `shell.rs`, `sidebar/model.rs` (`set_active`) |
| 3 | seule | 3 → 4 → 7 → 8 → 6 → 9 → 10 | `sidebar/{view.rs,card.rs,empty.rs,nav.rs,add.rs,import.rs,menu.rs,options.rs}`, `shell.rs`, `commands.rs`, `keymap/defaults.rs`, docs |

- Phase 2 : deux implémenteurs au plus, chacun dans son worktree git et son propre `target/`, fusionnés A puis B.
  La tâche 1 a figé les types partagés (`SidebarState` et ses énumérations, `ProjectsModel`, déclarations du module
  `sidebar/`) : la voie A ne touche ni `shell.rs` ni le modèle, la voie B ni `plan.rs`.
- Phase 3 en série : toutes ses tâches touchent `sidebar/view.rs`, `shell.rs`, `commands.rs` ou
  `keymap/defaults.rs`.
- J3a est figé côté protocole ; une vague de correctifs de son démon peut tourner en parallèle : ne rien lire ni
  supposer de `crates/nyris-daemon/src/projects/*` au-delà de `project.proto` et de `nyris_runtime::client`.

## Global Constraints

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni aucune autre
  crate GPL de Zed (`project_panel`, `workspace`, `outline_panel`…), ni Kitty, ni Ghostty ; le dire à chaque
  sous-agent. Code et valeurs d'Orca permis (MIT), cités dans l'en-tête du fichier qui les reprend.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`. Aucune
  dépendance nouvelle.
- **Démon vérité** : l'app n'écrit l'état des projets que par les méthodes `Connection::{project_*, group_*,
  workspace_*, import_orca, layout_*}` de J3a ; la barre se relit sur `ProjectsChanged`, jamais d'état optimiste.
- **Capacités** : barre de projets seulement si le démon annonce `CAP_PROJECT` **et** `CAP_LAYOUT_WORKSPACE` ; sinon
  `main` seule, comme en J2, avec l'explication de la tâche 3 et un toast unique.
- **Pas de bouton mort** (spec J1) : aucune entrée, touche ou bouton sans gestionnaire. `⌘N` / « + » (nouvel
  espace), `⌘⇧⌫` / Suppr (supprimer) viennent en J3c, Alt-↑/↓ en J3d : J3b ne les lie pas.
- **Interface en français**, libellés exacts donnés par chaque tâche. Couleurs par le thème (`cx.theme()`) :
  fond `sidebar` (Atelier sombre `#121316`, un cran au-dessus du `#0e0f11` de la zone principale), ambre
  `primary` / `ring` (`#e0a458`) réservé au focus, au non-lu et au setup en cours ; seules exceptions : les 8 couleurs
  de projet et les 4 de statut (tâches 1 et 3), constantes du code.
- Raccourcis : `use_key_equivalents = false` ; macOS ⌘, Linux et Windows Ctrl+Maj (via `pick`) sauf `ctrl-1`…`9`
  (spec §5.10) ; chaque liaison par défaut a sa ligne dans `SPEC` (`keymap/defaults.rs`). Navigation de la barre :
  actions de l'espace de noms `sidebar::` (hors palette), contexte `"Sidebar"`.
- `ui.sidebar` : document JSON de l'app, `"version": 1`, clés seulement ajoutées ; toute clé inconnue (dont `orca`,
  fusionnée par l'import de J3a) est gardée à l'écriture.
- Tests : `nyris-app` est un binaire, tests dans le crate (`#[cfg(test)]`), jamais sous `tests/`. GPUI :
  `cx.executor().allow_parking()` avant `nyris_ui::init` ; fenêtre de test inactive : `window.activate_window()`
  avant tout test de focus. Tests au démon réel : `test_support::Daemon`, binaires construits avant
  (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1` ; attente d'un
  état réel avec échéance (`wait`), jamais de `sleep` fixe seul ; git du démon isolé (tâche 1). Aucune donnée réelle
  du propriétaire (Orca, chemins, dépôts) dans un test : dépôt public.
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; jamais
  plus d'une app GPUI ni d'un navigateur automatisé à la fois — les implémenteurs ne lancent jamais `nyris-app`
  (tests sans tête seulement) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Import d'Orca qui fusionne sa clé `orca` pendant que l'app écrit `ui.sidebar`** (largeur, tri) : ni la clé
   `orca` ni la valeur de l'app ne se perdent → `doc_conflict_keeps_orca_and_own_keys` (Task 1).
2. **Deux espaces activés coup sur coup** (clic sur A puis B avant que A ait chargé) : la zone montre B, et l'arbre
   de A n'est jamais écrit sous `ws:B` → `rapid_switch_settles_on_last` (Task 5).
3. **Espace actif retiré ailleurs** (`nyris project rm` pendant que l'app l'affiche) : retour sur « Hors projet »,
   aucun terminal créé dans un espace inconnu → `removed_active_workspace_falls_back_to_main` (Task 5).
4. **Liste réordonnée sous la sélection clavier** (`ProjectsChanged`, ligne sélectionnée disparue) : la sélection suit
   sa clé, sinon la ligne qui la suivait, jamais un saut en tête → `selection_survives_replan` (Task 4).
5. **Import avec toutes les cases décochées** : `orca_ids` vide voudrait dire « tout importer » ; « Importer » est
   désactivé → `nothing_checked_disables_import` (Task 7).

---

### Task 1 : modèle des projets et document `ui.sidebar`

**Files :** Create `crates/nyris-app/src/sidebar/{mod.rs,state.rs,model.rs}` ; Modify `crates/nyris-app/src/main.rs`
(`mod sidebar;`), `crates/nyris-app/src/shell.rs`, `crates/nyris-app/src/test_support.rs`,
`crates/nyris-app/src/workspace.rs` (aide de test seulement) ; Test : `#[cfg(test)]` de `state.rs` et `model.rs`.

**Interfaces :**
- Consumes : `Connection::{supports, project_list, layout_get_in, layout_set_in, terminal_list, import_orca}`,
  `layout::{SIDEBAR, MAIN, terminals_for}`, `v1::{ProjectSnapshot, Event}`, `menus::show_toast`, `Tokio::spawn`.
- Produces :
  - `sidebar/mod.rs` déclare `pub mod state; pub mod model;` et, vides (une ligne `//!`), `text_order`, `plan`
    (voie A les remplit).
  - `state.rs` (pur) : `pub const MIN_WIDTH: f32 = 220.; MAX_WIDTH: f32 = 480.; DEFAULT_WIDTH: f32 = 280.;`
    énumérations `#[serde(rename_all = "kebab-case")]` : `GroupBy { Project, None, Status }`, `SortBy { Manual,
    Recent, Name, Project }`, `ProjectOrder { Manual, Recent }`, `CardStyle { V2, Compact }` ;
    `Filters { projects: Vec<String>, hide_sleeping: bool, except_default_branch: bool /* défaut vrai */,
    hide_default_branch: bool, hide_detached: bool }` ; `CardDisplay { branch, note, status, children: bool }` (tous
    vrais) ; `Status { id, label, color: String }` ; `pub fn default_statuses() -> Vec<Status>` = `todo` « À faire »
    `#8a9099`, `in-progress` « En cours » `#c8b26a`, `in-review` « En revue » `#7fae8a`, `completed` « Terminé »
    `#a8968c` (identifiants d'Orca, `workspace-status-defaults.ts`).
  - `pub struct SidebarDoc { pub raw: serde_json::Map<String, Value> }` (document entier, clés inconnues comprises) ;
    `SidebarDoc::parse(json: &str) -> SidebarDoc` (vide ou illisible → `{"version": 1}`, avertissement loggé) ;
    `to_json(&self) -> String` ; `set<T: Serialize>(&mut self, key: &str, value: Option<T>)` (`None` retire la
    clé) ; `merge_into(&self, theirs: &SidebarDoc) -> SidebarDoc` (les clés connues posées chez nous gagnent, tout le
    reste vient de `theirs`, `orca` compris) ; `resolve(&self) -> SidebarState`.
  - Clés connues (camelCase) : `groupBy`, `sortBy`, `projectOrder`, `collapsed` (liste), `filters`, `cardStyle`,
    `card`, `width`, `statuses`. `resolve` : pour chaque clé, la valeur Nyris lisible, sinon la valeur tirée
    d'`orca`, sinon le défaut (`project`, `manual`, `manual`, `[]`, filtres par défaut, `v2`, tout vrai, 280,
    `default_statuses()`) ; une valeur Nyris illisible compte comme absente. Correspondances d'`orca` (clés écrites
    par J3a : `groupBy`, `sortBy`, `projectOrderBy`, `collapsed`, `workspaceStatuses`, `worktreeCardProperties`) :
    `groupBy` `repo`→`project`, `none`→`none`, `workspace-status`→`status`, `pr-status`→`project` ; `sortBy`
    `manual`, `recent`, `name` → idem, `repo`→`project`, `smart`→`recent` ; `projectOrderBy` `manual` | `recent` ;
    `collapsed` gardé tel quel (`group:<id>`, `project:<id>`) ; `workspaceStatuses` `[{id, label, color}]` → statuts
    dans le même ordre : pour `todo`, `in-progress`, `in-review`, `completed` dont le libellé est celui d'Orca
    (« Todo », « In progress », « In review », « Done »), libellé et couleur français par défaut ; sinon libellé
    gardé, couleur gardée si c'est un hex, sinon `#8a9099` ; `worktreeCardProperties` (liste) → `branch` = contient
    `branch`, `note` = contient `comment`, `status` = contient `status`, `children` vrai. Valeur `orca` inconnue →
    défaut.
  - `SidebarState { group_by, sort_by, project_order, collapsed: BTreeSet<String>, filters, card_style, card,
    width: f32 /* borné à MIN..=MAX */, statuses: Vec<Status> }` (`Clone, Debug, PartialEq`).
  - `model.rs` : `pub enum ProjectsStatus { Connecting, Offline, Unsupported, Ready }` ; `pub struct ProjectsModel`
    (champs privés : `conn`, `status`, `snapshot: Option<v1::ProjectSnapshot>` gardé hors ligne, `doc`,
    `doc_version`, `written` (nos JSON en attente d'écho), `main_terminals: usize`, `orca_profile: Option<bool>`,
    `active: String`) ; méthodes :
    `connected(&mut self, conn: Arc<Connection>, cx) -> Task<Option<String>>` (sans les deux capacités :
    `Unsupported`, toast `Notification::warning("Barre de projets indisponible : redémarrez le démon")` marqué
    `.id::<ProjectsUnavailable>()`, rend `None` ; sinon relit instantané, document et terminaux, `Ready`, rend
    `snapshot.active_workspace_id` non vide et présent dans l'instantané) ; `disconnected(&mut self, cx)` (`Offline`,
    instantané et document gardés) ; `on_event(&mut self, event: &v1::Event, cx) -> Option<Task<()>>`
    (`ProjectsChanged` de révision supérieure → relecture, une seule en vol, une de plus si une autre arrive entre-temps ;
    `LayoutChanged` `ui.sidebar` hors écho → document relu ; `LayoutChanged` `main` ou `""`, `TerminalExited` →
    `main_terminals` recompté) ; `resync(&mut self, cx) -> Task<()>` ; `snapshot(&self) -> Option<&v1::ProjectSnapshot>` ;
    `status(&self) -> ProjectsStatus` ; `state(&self) -> SidebarState` ; `main_terminals(&self) -> usize` (terminaux
    non sortis de `terminals_for(MAIN, …)`) ; `orca_profile(&self) -> Option<bool>` (instantané sans projet → un
    `import_orca { dry_run: true }` par connexion : `Ok` → `Some(true)`, erreur `orca_not_found` ou autre →
    `Some(false)`) ; `active(&self) -> &str` ; `update_doc(&mut self, cx, f: impl FnOnce(&mut SidebarDoc))`
    (appliqué tout de suite, `cx.notify()`, puis écrit avec `expected = doc_version` ; `conflict` → document relu,
    `ours.merge_into(&theirs)` réécrit, au plus 3 essais puis avertissement) ;
    `#[cfg(test)] pub(crate) fn set_snapshot(&mut self, s: v1::ProjectSnapshot, cx)` (tests de vue sans démon).
  - `shell.rs` : `pub(crate) projects: Entity<ProjectsModel>` ; `connected` relie le modèle (sa tâche rejoint les
    chargements rendus) ; `pumped` passe chaque événement et chaque `Resync` au modèle ; la fin de connexion appelle
    `disconnected`.
  - `test_support.rs` : `#[path = "../../nyris-daemon/src/projects/test_git.rs"] mod test_git;` ; `spawn` du démon
    avec `.envs(test_git::isolated_env(dir))` et `env_remove` de `IDENTITY_VARS` ; `pub fn git_repo(dir: &Path) ->
    PathBuf` (= `test_git::repo`). L'aide de test de `workspace.rs` (`Harness`, `init`, `open_shell`, `wait`,
    `frame`, `block`) passe dans `test_support.rs`, `pub(crate)`, sans changement de comportement.

- [ ] **Step 1 : tests rouges**
  - `state.rs` : `empty_doc_resolves_to_owner_defaults` (`parse("")` → `Project`, `Manual`, `Manual`, largeur 280,
    `CardStyle::V2`, 4 statuts « À faire »…« Terminé ») ; `orca_key_fills_absent_fields` (`{"version":1,"orca":
    {"groupBy":"workspace-status","sortBy":"repo","projectOrderBy":"recent","collapsed":["group:g1","project:p1"],
    "workspaceStatuses":[{"id":"todo","label":"Todo","color":"neutral"},{"id":"x","label":"Bloqué","color":"#ff0000"}]}}`
    → `Status`, `Project`, `Recent`, `collapsed == {"group:g1","project:p1"}`, statuts `[("todo","À faire",
    "#8a9099"), ("x","Bloqué","#ff0000")]`) ; `own_key_beats_orca` (`"sortBy":"name"` plus `orca.sortBy = "recent"`
    → `Name`) ; `smart_and_pr_status_fall_back` (`smart` → `Recent`, `pr-status` → `Project`) ;
    `unknown_keys_survive_set` (`{"version":1,"orca":{…},"futur":3}` puis `set("width", Some(300.))` → JSON relu
    contient `orca`, `futur` et `width`) ; `merge_keeps_ours_and_their_rest` (nous `width` 300, eux `orca` et
    `width` 250 → `width` 300 et `orca`) ; `width_is_clamped` (`"width": 100` → 220, `900` → 480) ;
    `bad_own_value_counts_as_absent` (`"groupBy": 3` + `orca.groupBy = "none"` → `None`).
  - `model.rs` (démon réel, `git_repo`) : `snapshot_reloads_on_projects_changed` (coquille ouverte, une autre
    connexion fait `project_add(repo)` → l'instantané du modèle contient le projet) ;
    `doc_conflict_keeps_orca_and_own_keys` (modèle relié ; une autre connexion écrit `ui.sidebar` =
    `{"version":1,"orca":{"sortBy":"recent"}}` ; sans relayer l'événement, `update_doc` pose `width` 300 → le
    document du démon contient `orca.sortBy` et `width` 300) ; `main_terminals_counts_main_only` (un terminal dans
    `main`, un dans l'espace du projet → `main_terminals() == 1`) ; `orca_profile_absent_on_fresh_home`
    (`NYRIS_HOME` neuf → `Some(false)`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app sidebar -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter ; vérifier que les tests J2 existants passent encore avec l'aide déplacée.
- [ ] **Step 4 :** mêmes tests verts ; portes de la tâche.
- [ ] **Step 5 :** commit « app : modèle des projets et document ui.sidebar ».

### Task 2 : planificateur pur et goldens (phase 2, voie A)

**Files :** Modify `crates/nyris-app/src/sidebar/{text_order.rs,plan.rs}` ; Create
`crates/nyris-app/src/sidebar/goldens/*.txt` ; Test : `#[cfg(test)]` des deux fichiers.

**Interfaces :**
- Consumes : `SidebarState`, `GroupBy`, `SortBy`, `ProjectOrder`, `Filters`, `Status` (Task 1), `v1::{ProjectSnapshot,
  Project, ProjectGroup, Workspace, WorkspaceVisibility}`.
- Produces :
  - `text_order.rs` (Orca `text-order.ts`, règles seulement) : `pub fn compare_text(a: &str, b: &str) -> Ordering` :
    clé primaire pliée (minuscules ; accents retirés : marques combinantes U+0300–U+036F supprimées et lettres
    latines précomposées U+00C0–U+017F ramenées à leur base par une table ; `ponytail:` table latine seulement,
    `unicode-normalization` si un autre alphabet l'exige), comparée en ordre naturel (suites de chiffres ASCII
    comparées comme nombres, zéros de tête ignorés) ; égalité → points de code bruts ; `Equal` seulement pour deux
    chaînes identiques.
  - `plan.rs` :
    - `pub struct PlanInput<'a> { pub snapshot: &'a v1::ProjectSnapshot, pub state: &'a SidebarState, pub active:
      &'a str /* "" = hors projet */, pub main_terminals: usize }` ; `pub fn plan(input: &PlanInput) -> Plan`.
    - `pub enum Row { OutOfProject, Header { key: String, label: String, count: usize, depth: usize, collapsed: bool,
      kind: HeaderKind }, Workspace { id: String, depth: usize }, HiddenProjects { count: usize, collapsed: bool },
      HiddenProject { id: String } }` ; `pub enum HeaderKind { Pinned, All, Group, Project, Status }` ;
      `pub enum Empty { NoProjects, AllHidden, Filtered }` ; `pub struct Plan { pub rows: Vec<Row>, pub empty:
      Option<Empty> }` ; `Row::key(&self) -> String` (`out`, clé d'en-tête, `ws:<id>`, `hidden`, `hidden:<id>`) ;
      `Plan::workspaces(&self) -> Vec<&str>` (ordre de sélection : `""` pour `OutOfProject`, puis les espaces dans
      l'ordre des lignes) ; `Plan::jump(&self, n: usize) -> Option<&str>` (1 à 9) ; `Plan::parent(&self, index) ->
      Option<usize>` (en-tête englobant) ; `Plan::dump(&self) -> String` (format ci-dessous).
    - `pub fn label(ws: &v1::Workspace) -> String` (`display_name` rogné, sinon nom de base du chemin, sinon `id`).
  - Règles (spec §5.9, Orca `root-project-order.ts`, `workspace-row-sort.ts`) :
    1. Espaces montrés : `visibility` ni `HIDDEN_EXTERNAL` ni `HIDDEN_SCRATCH` ; ceux d'un projet masqué
       (`hidden_at`) jamais ; filtres (`state.filters`) : `projects` non vide → seulement ces projets (groupes sans
       projet retenu et espaces de groupe cachés) ; `hide_sleeping` → retire `live_terminals == 0`, sauf `kind ==
       "main"` si `except_default_branch` ; `hide_default_branch` → retire `kind == "main"` ; `hide_detached` →
       retire `detached`. L'espace `active` n'est jamais retiré par un filtre. Un espace disparu (`gone_at`) reste.
    2. Ligne `OutOfProject` en tête si `main_terminals > 0` ou `active == ""`.
    3. En-tête `pinned` « Épinglés » (s'il y a un épinglé montré) avec tous les épinglés, chacun une seule fois, puis
       selon `group_by` : `project` → arbre ; `none` → en-tête `all` « Espaces » ; `status` → un en-tête
       `status:<id>` par statut de `state.statuses`, dans l'ordre, tous montrés (compte 0 compris), statut vide ou
       inconnu → le premier.
    4. Arbre : racine = groupes sans parent connu et projets sans groupe connu. Rang : groupe = `rank`, absent =
       −∞ ; projet = `group_rank`, absent = index dans `snapshot.projects` × 1000 ; égalité : groupes par `tab_order`,
       puis `compare_text` du nom, puis `id` ; projets par `compare_text` du nom puis `id`. Même règle dans chaque
       groupe. `project_order == Recent` : dans chaque conteneur, sous-groupes d'abord (par rang), puis projets par
       activité la plus récente de leurs espaces montrés, décroissante (sans espace : 0), puis nom. Dans un groupe :
       ses espaces de groupe d'abord (triés comme les autres), puis sous-groupes et projets. Profondeur : 0 à la
       racine, +1 par groupe ; un espace est à la profondeur de son en-tête + 1.
    5. Comptes : groupe = enfants directs montrés (espaces de groupe, sous-groupes, projets) ; projet, épinglés,
       statut, `all` = espaces montrés dessous. Un projet sans espace montré garde son en-tête (compte 0).
    6. Tri des espaces (`sort_by`) : `manual` = rang `manual_order`, sinon `sort_order` s'il est non nul, décroissant,
       les sans-rang après ; `recent` = `last_activity_at` décroissant ; `name` = rien de plus ; `project` = nom du
       projet (`""` pour un espace de groupe) ; à égalité, toujours `compare_text(label)` puis `id`.
    7. Replis : un en-tête dont la clé est dans `state.collapsed` est marqué `collapsed` et ses descendants sont
       omis (donc hors sélection et hors ⌘1–9).
    8. Fin : si un projet est masqué, `HiddenProjects { count }` (clé de repli `hidden`) puis, déplié, un
       `HiddenProject` par projet masqué, par nom.
    9. `empty` : `NoProjects` sans projet ni espace de groupe ; `AllHidden` si tous les projets sont masqués et
       aucun espace de groupe ; `Filtered` si un filtre est actif, qu'il existe des projets et qu'aucune ligne
       `Workspace` ne sort ; sinon `None`.
  - `dump` : une ligne par rangée, retrait de deux espaces par profondeur : `OUT` ; `HEADER <clé> "<libellé>"
    <compte>[ collapsed]` ; `WS <id>[ gone]` ; `HIDDEN <n>[ collapsed]` ; `PROJECT <id>` ; puis `EMPTY
    <no-projects|all-hidden|filtered>` s'il y a lieu ; enfin `jump: 1=<id> 2=…` (jusqu'à 9, `-` pour hors projet).
  - `#[cfg(test)] pub(crate) fn fixture() -> v1::ProjectSnapshot` (réutilisée par les tests de vue).

**Fixture** (calquée sur celle des goldens d'Orca, `group-by-repo.txt` ; Orca ne livre pas leur générateur au commit
`aa011193` : on porte les scénarios, le format et les règles, pas les valeurs). Chaque espace a pour `id` son nom de
base, `path` = `/r/<id>`, `display_name` vide ; `active = "w2"`, `main_terminals = 1`.

| Groupe | nom | parent | `rank` |
|---|---|---|---|
| `g-folders` | Folders | — | — |
| `g-work` | Work | — | 1000 |
| `g-nested` | Nested | `g-work` | — |

| Projet (ordre de `snapshot.projects`) | nom | groupe | `group_rank` | autre |
|---|---|---|---|---|
| `p-orca` | orca | `g-work` | 100 | |
| `p-lab` | lab | `g-nested` | — | |
| `p-api` | api | — | 500 | |
| `p-ext` | ext | — | 2000 | |
| `p-shared` | shared | — | 3000 | |
| `p-empty` | empty | — | — | aucun espace |
| `p-old` | old | — | — | `hidden_at` = 1 |

| Espace | à | `kind` | épinglé | `manual_order` | `last_activity_at` | `live_terminals` | autre |
|---|---|---|---|---|---|---|---|
| orca | p-orca | main | | | 10 | 1 | |
| feat-a | p-orca | worktree | oui | 3000 | 50 | 1 | |
| feat-b | p-orca | worktree | oui | 2000 | 70 | 0 | |
| Zeta | p-orca | worktree | | | 90 | 0 | |
| w2 | p-orca | worktree | | 1000 | 20 | 2 | `status` in-review, `unread` |
| w10 | p-orca | worktree | | 1000 | 30 | 0 | `detached` |
| gone | p-orca | worktree | | | 5 | 0 | `gone_at` = 1 |
| scratch | p-orca | worktree | | | 1 | 0 | `HIDDEN_SCRATCH` |
| ext-hidden | p-orca | worktree | | | 1 | 0 | `HIDDEN_EXTERNAL` |
| lab | p-lab | main | | | 40 | 0 | |
| gitlab-mr | p-lab | worktree | oui | | 60 | 0 | |
| api | p-api | main | | | 3 | 0 | |
| api-y | p-api | worktree | | | 80 | 0 | `status` in-progress |
| ext | p-ext | main | | | 15 | 0 | |
| same | p-shared | main | | | 25 | 0 | |
| old | p-old | main | | | 2 | 0 | |
| notes | g-folders | folder | | | 12 | 0 | |
| review | g-folders | folder | | | 14 | 0 | |

- [ ] **Step 1 : tests rouges**
  - `text_order.rs` : `name_order_matches_orca` (liste `zebra, w10, w2, W2, éclair, eclair, Eclair, ångström,
    angstrom` triée → `angstrom, ångström, Eclair, eclair, éclair, W2, w2, w10, zebra`, ordre de
    `scenario-name-order.txt`) ; `fold_ignores_case_and_accents` (`"e\u{301}clair"` et `"Éclair"` à égalité
    primaire avec `"eclair"`) ; `natural_digits` (`w02` == `w2` en primaire, `w2` < `w10`, `a9` < `a10`) ;
    `equal_only_when_identical`.
  - `plan.rs` `goldens_match` : chaque scénario ci-dessous rend `dump()` égal à `goldens/<nom>.txt`
    (`NYRIS_UPDATE_GOLDENS=1` réécrit les fichiers, via `env!("CARGO_MANIFEST_DIR")` ; un fichier régénéré n'est
    commité qu'après comparaison ligne à ligne avec ce plan). Golden de référence `group-by-project.txt` (projet,
    manuel, manuel), texte exact :

```
OUT
HEADER pinned "Épinglés" 3
  WS feat-a
  WS feat-b
  WS gitlab-mr
HEADER group:g-folders "Folders" 2
  WS notes
  WS review
HEADER project:p-api "api" 2
  WS api
  WS api-y
HEADER group:g-work "Work" 2
  HEADER group:g-nested "Nested" 1
    HEADER project:p-lab "lab" 1
      WS lab
  HEADER project:p-orca "orca" 5
    WS w2
    WS w10
    WS gone gone
    WS orca
    WS Zeta
HEADER project:p-ext "ext" 1
  WS ext
HEADER project:p-shared "shared" 1
  WS same
HEADER project:p-empty "empty" 0
HIDDEN 1
  PROJECT p-old
jump: 1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab
```

  - Autres scénarios (fixture modifiée comme indiqué ; ligne `jump` exacte et faits à vérifier) :

| Fichier | Changement | `jump` attendu | À vérifier aussi |
|---|---|---|---|
| `sort-recent.txt` | `sortBy` recent | `1=- 2=feat-b 3=gitlab-mr 4=feat-a 5=review 6=notes 7=api-y 8=api 9=lab` | orca : Zeta, w10, w2, orca, gone |
| `sort-name.txt` | `sortBy` name | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab` | orca : gone, orca, w2, w10, Zeta |
| `sort-project.txt` | `sortBy` project | `1=- 2=gitlab-mr 3=feat-a 4=feat-b 5=notes 6=review 7=api 8=api-y 9=lab` | |
| `project-order-recent.txt` | `projectOrder` recent | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=lab 8=w2 9=w10` | racine : Folders, Work, api, shared, ext, empty |
| `collapsed.txt` | `collapsed` = pinned, group:g-work, project:p-api | `1=- 2=notes 3=review 4=ext 5=same` | trois en-têtes `collapsed`, aucun enfant dessous |
| `group-by-none.txt` | `groupBy` none | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w2 6=w10 7=api 8=api-y 9=ext` | `HEADER all "Espaces" 12` |
| `group-by-status.txt` | `groupBy` status | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w10 6=api 7=ext 8=gone 9=lab` | « À faire » 10, « En cours » 1 (api-y), « En revue » 1 (w2), « Terminé » 0 |
| `hide-sleeping.txt` | `hideSleeping` | `1=- 2=feat-a 3=api 4=lab 5=w2 6=orca 7=ext 8=same` | Folders compte 0 |
| `hide-sleeping-all.txt` | `hideSleeping`, `exceptDefaultBranch` faux | `1=- 2=feat-a 3=w2 4=orca` | |
| `hide-default-branch.txt` | `hideDefaultBranch` | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api-y 8=w2 9=w10` | |
| `hide-detached.txt` | `hideDetached` | `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab` | orca : w2, gone, orca, Zeta |
| `project-filter.txt` | `filters.projects` = `[p-orca]` | `1=- 2=feat-a 3=feat-b 4=w2 5=w10 6=gone 7=orca 8=Zeta` | Work compte 1 ; ni Nested, ni Folders |
| `filtered-empty.txt` | `filters.projects` = `[p-empty]`, `active` `""` (sinon `w2`, actif, resterait) | `1=-` | `EMPTY filtered` |
| `no-projects.txt` | instantané vide, `active` `""`, `main_terminals` 0 | `1=-` | `OUT`, `EMPTY no-projects` |
| `all-hidden.txt` | seul `p-old`, `active` `""` | `1=-` | `HIDDEN 1`, `EMPTY all-hidden` |
| `name-order.txt` | `groupBy` none, `sortBy` name, un projet aux noms affichés de `name_order_matches_orca` | ordre de ce test | |

  - `out_of_project_only_when_needed` (`main_terminals` 0 et `active` = `w2` → pas d'`OUT`) ;
    `active_survives_filters` (`hideSleeping`, `hideDefaultBranch`, `active` = `Zeta` → `WS Zeta` présent) ;
    `jump_skips_headers` (`jump(1) == Some("")`, `jump(2) == Some("feat-a")`, `jump(10) == None`) ;
    `parent_of_nested_row` (parent de `WS lab` = `project:p-lab`, de celui-ci `group:g-nested`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app sidebar:: -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter, générer les goldens, les comparer à ce plan.
- [ ] **Step 4 :** verts ; portes de la tâche.
- [ ] **Step 5 :** commit « app : planificateur de la barre de gauche et goldens portés d'Orca ».

### Task 5 : changement d'espace (phase 2, voie B)

**Files :** Modify `crates/nyris-app/src/workspace.rs`, `crates/nyris-app/src/shell.rs`,
`crates/nyris-app/src/sidebar/model.rs` ; Test : `#[cfg(test)]` de `workspace.rs` et `shell.rs`.

**Interfaces :**
- Consumes : `ProjectsModel::{connected, snapshot, active}` (Task 1), `layout::{workspace_layout,
  layout_workspace_id}`, `Connection::{workspace_activate, terminal_create}`.
- Produces :
  - `Workspace.layout: SharedString` (au lieu de `&'static str`), `Workspace.dir: String` (dossier de l'espace, vide
    pour `main` et le flottant) ; `pub fn for_space(layout: SharedString, dir: String) -> Self` ;
    `pub fn layout(&self) -> &SharedString`. `new_terminal` : `cwd` = dossier du panneau actif, sinon `dir` (vide →
    le démon prend le dossier de l'espace, ou le dossier personnel pour `main`) ; `workspace_id` =
    `layout_workspace_id(&layout)` ; `background` = flottant ou espace. Erreur `unknown_workspace` → émet
    `SpaceGone` (`pub struct SpaceGone;`, `EventEmitter`).
  - `ProjectsModel::set_active(&mut self, id: &str, cx)`.
  - `Shell::activate_workspace(&mut self, id: &str, focus: bool, window, cx)` : `id == ""` → `main` ; sinon espace de
    l'instantané (inconnu → rien) → `Workspace::for_space(workspace_layout(id).into(), ws.path)` ; même espace que
    l'actuel → seulement le focus. Nouvelle entité substituée à `self.workspace`, l'observateur « vide » et
    l'abonnement `SpaceGone` refaits sur elle, l'ancienne lâchée (ses vues, son écrivain et ses chargements
    meurent avec elle ; `ponytail:` chaque changement rattache les flux, un cache d'entités si ce coût se voit) ;
    connexion présente → `connected(conn, focus)` et `workspace_activate(id)` (échec : toast `Notification::error`
    titré « Espace non activé ») ; `projects.set_active(id)`. `pub(crate) fn current_space(&self, cx) -> String`.
  - Ouverture : `Shell::connected` attend d'abord `projects.connected` (5 s au plus, `REQUEST_TIMEOUT`), puis : au
    premier branchement de la fenêtre, l'espace rendu (sinon `main`) ; aux suivants, l'espace courant s'il existe
    encore, sinon `main` ; puis `workspace.connected` et `workspace_activate`. Règle pure testée :
    `fn space_on_connect(first: bool, current: &str, offered: Option<&str>, exists: impl Fn(&str) -> bool) -> String`.
  - Instantané relu où l'espace courant n'existe plus → `activate_workspace("", false, …)` ; `SpaceGone` aussi.
  - Événements relayés à l'espace affiché et au flottant seulement ; un `LayoutChanged` d'une autre disposition est
    ignoré (`name != layout`).

- [ ] **Step 1 : tests rouges**
  - `shell.rs` : `space_on_connect_rules` (premier branchement, offert `"w"` existant → `"w"` ; offert absent ou
    inexistant → `""` ; reconnexion, courant `"w"` existant → `"w"` même si l'offert est `"v"` ; courant disparu →
    `""`).
  - `workspace.rs` (démon réel, `git_repo`, projet ajouté par la connexion du test, `W` = son espace `main`) :
    `switching_spaces_keeps_each_layout` (activer `W` → un panneau dont le terminal a `workspace_id == W` et `cwd ==`
    chemin du dépôt dans `terminal_list`, disposition `ws:W` le contient ; activer `""` → le panneau de `main` ;
    réactiver `W` → même terminal, aucun créé) ; `relaunch_opens_last_active_workspace` (activer `W`, fermer la
    fenêtre, rouvrir une coquille → `current_space == W`, mêmes panneaux) ; `rapid_switch_settles_on_last` (activer
    `W` puis `""` sans attendre → coquille sur `main`, panneaux de `main`, `ws:W` ne contient que des terminaux de
    `W`) ; `removed_active_workspace_falls_back_to_main` (actif `W`, la connexion du test fait `project_remove` →
    `current_space == ""`, aucun terminal avec `workspace_id == W` créé ensuite) ;
    `main_ignores_workspace_terminals` (un terminal créé dans `W` n'apparaît jamais dans `main`).
- [ ] **Step 2 :** binaires du démon construits, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app
  workspace -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter ; les tests J2 du flottant et de la principale restent verts.
- [ ] **Step 4 :** verts ; portes de la tâche.
- [ ] **Step 5 :** commit « app : une disposition par espace, dernier espace rouvert ».

### Task 3 : vue de la barre (en-têtes, cartes, jetons, infobulles, états vides)

**Files :** Create `crates/nyris-app/src/sidebar/{view.rs,card.rs,empty.rs}` ; Modify
`crates/nyris-app/src/sidebar/mod.rs`, `crates/nyris-app/src/shell.rs` (la barre fixe de 240 px et son `EmptyHint`
« Projets » remplacés ; « Agents » gardé replié) ; Test : `#[cfg(test)]` de `view.rs` et `card.rs`.

**Interfaces :**
- Consumes : `plan`, `PlanInput`, `Row`, `label`, `fixture` (Task 2) ; `ProjectsModel` (Task 1) ;
  `Shell::activate_workspace` (Task 5).
- Produces :
  - `card.rs` (Orca `repo-badge-color.ts`, `default-workspace-card.json`, valeurs seulement) :
    `pub const HEADER_HEIGHT: f32 = 26.; CARD_HEIGHT: f32 = 44.; COMPACT_HEIGHT: f32 = 28.;` retrait `10 + 10 ×
    profondeur` px ; `pub fn badge_color(hex: &str) -> &'static str` : `#737373`→`#9a9ea6`, `#ef4444`→`#d9827c`,
    `#f97316`→`#d99a6c`, `#eab308`→`#cdb86e`, `#22c55e`→`#8dbf95`, `#14b8a6`→`#7fbcb4`, `#8b5cf6`→`#a898d8`,
    `#ec4899`→`#d48fb3` (casse ignorée ; autre valeur : `#9a9ea6`) ; `pub enum Mark { Emoji(String),
    Letters(String) }`, `pub fn mark(p: &v1::Project) -> Mark` (`icon_json` `{"type":"emoji"}` → l'emoji,
    `{"type":"letters","text"}` → 1 ou 2 caractères, sinon les deux premiers caractères alphanumériques du nom, le
    premier en capitale ; image et `https:` → lettres, spec décision 9) ; `pub enum Dot { Live, Asleep,
    SetupRunning, SetupFailed }`, `pub fn dot(ws: &v1::Workspace, checkout: Option<&v1::Checkout>) -> Dot`
    (`setup_state` `running` → `SetupRunning`, `failed` → `SetupFailed`, sinon `live_terminals > 0`) ; glyphes `●`
    `○` `◐` `✕`.
  - `view.rs` : `pub struct SidebarView` (`model`, `focus_handle`, `selected: Option<String>` (clé de ligne)) ;
    `pub enum SidebarEvent { Activate(String) }` ; `SidebarView::new(model: Entity<ProjectsModel>, window, cx)` ;
    `pub fn plan(&self, cx: &App) -> Plan` (de l'instantané, de `state()`, de `active()` et de
    `main_terminals()`) ; `pub fn focus_handle(&self) -> &FocusHandle`. Rendu : en-tête de section « PROJETS » ; puis
    les lignes du plan dans un conteneur défilant (`ponytail:` pas de liste virtuelle, une centaine de lignes au
    plus ; `gpui::list` au-delà) ; largeur `state.width`. Sélecteurs de test : `sidebar-row-<clé>`.
    - En-tête : chevron ▾/▸, puis selon le genre : groupe ▣ ; projet, sa marque (emoji, ou lettres `#0e0f11` sur
      `badge_color`) ; statut, pastille de sa couleur ; puis libellé et compte à droite. Clic → repli basculé
      (`update_doc` sur `collapsed`).
    - Carte v2 (`CardStyle::V2`, 44 px) : ligne 1 : pastille (`dot`), titre (`label`), ★ si `kind == "main"`,
      point ambre `primary` à droite si `unread` ; ligne 2 (`card` : chaque partie masquable) : branche, ou « HEAD
      détachée », ou le chemin (dossier personnel abrégé en `~`) pour un espace `folder` ; ` · ✎` si `comment` ;
      ` · <libellé du statut>` ; ` · N ↳` si des espaces ont `parent_id` = cet espace. Infobulle du titre : nom
      complet, chemin et note. Disparu : carte à 0,5 d'opacité, ligne 2 « Dossier introuvable ». En veille (`Asleep`) :
      titre en `muted_foreground`.
    - Carte compacte (28 px) : ligne 1 seule ; infobulle : branche, note, statut.
    - « Hors projet » : pastille `●` si `main_terminals > 0`, libellé « Hors projet ».
    - Espace actif : fond `sidebar_accent` ; ligne sélectionnée (tâche 4) : bordure `ring`, seulement liste
      focalisée.
    - Clic sur une carte ou « Hors projet » → `SidebarEvent::Activate(id)` ; la coquille s'y abonne et appelle
      `activate_workspace(id, true, …)`.
    - Lignes `HiddenProjects` / `HiddenProject` : non peintes avant la tâche 9.
  - `empty.rs` : `pub fn empty_state(status: ProjectsStatus, empty: Option<Empty>, has_snapshot: bool, …) ->
    Option<AnyElement>` ; textes : `Connecting` sans instantané « Chargement des projets… » ; `Offline` sans
    instantané « Démon injoignable. » (instantané présent : lignes peintes à 0,5 d'opacité) ; `Unsupported` « Démon
    trop ancien pour les projets. Arrêtez-le (`nyris daemon stop`), puis Réessayer. », sans bouton ;
    `NoProjects` « Aucun projet. » ; `AllHidden` « Tous les projets sont masqués. Affichez-en un dans « Projets
    masqués ». » ; `Filtered` « Aucun espace ne correspond aux filtres. » et un bouton « Effacer les filtres »
    (`update_doc` : `filters` retiré).
  - `shell.rs` : `pub(crate) sidebar: Entity<SidebarView>` dans la région « Barre de gauche ».

- [ ] **Step 1 : tests rouges**
  - `card.rs` : `badge_colors_readable` (pour chacune des 8 couleurs : `contrast::ratio` des lettres `#0e0f11` sur
    elle ≥ 4,5, et elle sur `#121316` ≥ 3) ; `mark_kinds` (emoji `"🦊"` → `Emoji`, letters `"NY"` → `Letters("NY")`,
    sans icône « nyris » → `Letters("Ny")`, image `https:` → lettres) ; `dot_states` (setup `running` prime sur des
    terminaux vivants ; 0 terminal → `Asleep`).
  - `view.rs` (GPUI, sans démon, `set_snapshot(fixture())`) : `rows_follow_plan` (les sélecteurs `sidebar-row-*`
    existent pour chaque ligne du golden de référence, ordonnées de haut en bas) ; `row_heights`
    (`debug_bounds` : en-tête 26, carte v2 44 ; après `cardStyle` compact, 28) ;
    `gone_card_says_folder_missing` (sélecteur `card-line2-ws:gone` contient « Dossier introuvable ») ;
    `click_card_emits_activate` (clic sur `sidebar-row-ws:api` → `Activate("api")`) ; `click_header_collapses`
    (clic sur `sidebar-row-project:p-orca` → `collapsed` contient `project:p-orca`, `WS w2` absent) ;
    `empty_states` (`Unsupported` : texte « Démon trop ancien », aucun bouton ; `Filtered` : bouton « Effacer les
    filtres », clic → filtres retirés du document).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app sidebar -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** verts ; les tests F6 existants restent verts ; portes de la tâche.
- [ ] **Step 5 :** commit « app : barre de gauche, cartes v2 et compactes, états vides ».

### Task 4 : clavier de la barre (contexte `Sidebar`)

**Files :** Create `crates/nyris-app/src/sidebar/nav.rs` ; Modify `crates/nyris-app/src/sidebar/view.rs`,
`crates/nyris-app/src/shell.rs`, `crates/nyris-app/src/keymap/defaults.rs` ; Test : `#[cfg(test)]` de `nav.rs`,
`view.rs`, `shell.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `Plan`, `Row`, `Plan::parent` (Task 2), `SidebarView` (Task 3), `Shell::activate_workspace` (Task 5).
- Produces :
  - `nav.rs` (Orca `use-keyboard.ts`, règles seulement) : `actions!(sidebar, [SelectPrev, SelectNext, SelectFirst,
    SelectLast, SelectPageUp, SelectPageDown, Confirm, CollapseOrParent, ExpandOrChild, ToggleCollapse])` ;
    `pub const PAGE: usize = 10;` ; `pub enum Move { Prev, Next, First, Last, PageUp, PageDown }` ;
    `pub fn step(plan: &Plan, current: Option<&str>, m: Move) -> Option<String>` (sans sélection : première ligne ;
    bornée aux extrémités) ; `pub fn reselect(old: &Plan, new: &Plan, key: &str) -> Option<String>` (clé encore
    présente → elle ; sinon la première ligne qui la suivait dans `old` et existe dans `new` ; sinon la dernière) ;
    `pub enum Side { Collapse(String), Expand(String), Select(String), Nothing }` ; `pub fn left(plan, key) -> Side`
    (en-tête déplié → `Collapse` ; autre ligne → `Select(parent)`) ; `pub fn right(plan, key) -> Side` (en-tête replié
    → `Expand` ; déplié → `Select(premier enfant)`).
  - Liaisons (contexte `"Sidebar"`, mêmes touches sur les trois OS) : `up` SelectPrev, `down` SelectNext, `home`
    SelectFirst, `end` SelectLast, `pageup` SelectPageUp, `pagedown` SelectPageDown, `enter` Confirm, `left`
    CollapseOrParent, `right` ExpandOrChild, `space` ToggleCollapse ; une ligne `SPEC` chacune.
  - `SidebarView` : `key_context("Sidebar")` et `track_focus` sur la liste ; Confirm sur un espace → `Activate`
    (focus ensuite au panneau actif, par `activate_workspace(id, true, …)`), sur un en-tête → repli basculé ;
    ToggleCollapse sur un en-tête seulement ; la sélection suit `reselect` à chaque nouveau plan et reste visible
    (défilement).
  - `shell.rs` : F6 vers la barre focalise la liste (`sidebar.focus_handle()`) quand elle montre des projets, sinon la
    région ; dernier panneau fermé alors que le focus y était → focus à la liste de la barre si elle est ouverte et
    montre des projets (spec §6), sinon la racine comme avant.

- [ ] **Step 1 : tests rouges**
  - `nav.rs` (plan de la fixture) : `step_moves_and_clamps` (sans sélection, Next → `out` ; Prev sur `out` → `out` ;
    Last → `hidden:p-old` ; PageDown depuis `out` → la 11ᵉ ligne) ; `left_right_tree` (left sur `ws:lab` →
    `Select(project:p-lab)` ; left sur `project:p-lab` déplié → `Collapse` ; right sur un en-tête replié → `Expand` ;
    right sur `group:g-work` déplié → `Select(group:g-nested)`) ; `selection_survives_replan` (sélection `ws:w10`,
    nouveau plan où `w10` a disparu → `ws:gone` ; réordonné → toujours `ws:w10`).
  - `view.rs` / `shell.rs` (GPUI, fixture) : `f6_lands_in_sidebar_list` (F6 depuis la racine → la liste a le focus,
    `focused_region == Sidebar`) ; `arrows_and_enter_activate` (F6, `down` ×2, `enter` → `current_space` = l'espace
    de la 2ᵉ ligne sélectionnable) ; `space_toggles_header` ; `f6_moves_focus_between_regions` inchangé et vert.
  - `workspace.rs` (démon réel) : `closing_last_pane_focuses_sidebar` (dernier panneau fermé → la liste de la barre a
    le focus ; barre masquée par ⌘B → la racine, comme avant).
  - `keymap/defaults.rs` : `defaults_cover_spec_table` avec les dix lignes `sidebar::`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes de la tâche.
- [ ] **Step 5 :** commit « app : barre de gauche au clavier ».

### Task 7 : ajouter un projet, créer un dépôt, importer depuis Orca

**Files :** Create `crates/nyris-app/src/sidebar/{add.rs,import.rs}` ; Modify `crates/nyris-app/src/sidebar/{mod.rs,
empty.rs,view.rs}`, `crates/nyris-app/src/commands.rs`, `crates/nyris-app/src/keymap/defaults.rs`,
`crates/nyris-app/src/shell.rs` ; Test : `#[cfg(test)]` de `add.rs`, `import.rs`, `mod.rs`.

**Interfaces :**
- Consumes : `Connection::{project_add, project_create, project_list, import_orca}`, `ProjectsModel::orca_profile`,
  `Shell::activate_workspace`.
- Produces :
  - `sidebar/mod.rs` : `pub fn error_text(e: &ClientError) -> String` (français, message anglais du démon en suffixe
    seulement pour `dubious_ownership` et le cas par défaut) : `not_found` « Dossier introuvable »,
    `not_a_git_repository` « Ce dossier n'est pas un dépôt git », `dubious_ownership` « Git refuse ce dépôt
    (propriétaire différent) : <message> », `git_missing` « git est introuvable », `git_timeout` « git ne répond
    pas », `git_failed` « git a échoué : <message> », `invalid_name` « Nom invalide », `target_not_empty` « Le
    dossier existe et n'est pas vide », `git_identity_missing` « Identité git absente : renseignez user.name et
    user.email », `unknown_project` / `unknown_workspace` / `unknown_group` « Introuvable : la liste a changé »,
    `invalid_argument` « Action refusée par le démon », `orca_not_found` « Aucun profil Orca sur cette machine »,
    `orca_busy` « Orca écrit en ce moment : réessayez », `orca_unreadable` « Profil Orca illisible »,
    `unknown_method` « Démon trop ancien », autre → le message.
  - Commandes, catégorie « Projets », gestionnaires sur la racine du `Shell` : `AddProject` « Ajouter un projet… »
    (mots-clés `dossier`, `dépôt`, `ouvrir`) ; `CreateRepository` « Créer un dépôt… » ; `ImportFromOrca`
    « Importer depuis Orca… ». Liaison : `AddProject` `cmd-o` / `ctrl-shift-o`, globale.
  - `add.rs` : `pub fn add_project(window, cx)` : `cx.prompt_for_paths` (dossiers seulement, un seul, invite
    « Ajouter ») → `project_add(path, false)` ; `Created` → `project_list`, espace racine du projet (chemin égal à
    celui de l'emplacement) activé, toast « Projet déjà déclaré » si `already_known` ; `not_a_git_repository` →
    `open_alert_dialog` « <nom> n'est pas un dépôt git. » avec « Ajouter comme dossier » (`project_add(path, true)`)
    et « Annuler » ; autre erreur → toast `error_text`. `pub fn validate_repo_name(name: &str) -> Result<(),
    &'static str>` (vide, `.`, `..`, `/` ou `\` → `Err("Nom invalide : ni / ni \\, ni . ou ..")`) ;
    `pub fn create_repository(window, cx)` : dialogue « Créer un dépôt » (champs « Dossier parent » prérempli du
    dossier personnel, bouton « Choisir… », « Nom » ; erreur de nom sous le champ ; Entrée et ⌘Entrée créent, Échap
    ferme) → `project_create(parent, name, "")` → activation de sa racine ; erreur → sous le champ, dialogue ouvert.
  - `import.rs` : `pub struct ImportSelection` ; `ImportSelection::from_report(r: &v1::OrcaImportReport) -> Self`
    (cases sur les éléments `project`, et `workspace` dont l'`orca_id` ne contient pas `::` (espaces dossier des
    groupes ; les worktrees suivent leur projet) ; `NEW` cochés, `MISSING` décochés, `KNOWN` et `ERROR` sans case) ;
    `toggle(&mut self, orca_id)` ; `pub fn orca_ids(&self) -> Option<Vec<String>>` (rien de coché → `None` : bouton
    désactivé ; exactement la sélection par défaut → `Some(vec![])` : tout le `NEW`, groupes vides compris ; sinon
    les cochés). `pub fn import_from_orca(window, cx)` : dialogue « Importer depuis Orca » : « Vérification… » pendant
    l'aperçu (`dry_run`, `user_data` vide) ; erreur `orca_not_found` → « Aucun profil Orca sur cette machine. » ;
    sinon sections « À importer », « Absents du disque », « Déjà connus », « Erreurs » (nom, chemin, message), le
    compte de groupes et d'espaces qui suivent, bouton « Importer (N) » → import réel → toast « N projets
    importés », avertissements dans un toast titré « Import d'Orca », dialogue fermé.
  - `empty.rs` : sous « Aucun projet. », boutons « Ajouter un projet » (avec le raccourci lu par
    `keymap::shortcut_text`) et, si `orca_profile() == Some(true)`, « Importer depuis Orca ». En-tête « PROJETS » :
    bouton ⊕ « Ajouter un projet » (infobulle avec raccourci).

- [ ] **Step 1 : tests rouges**
  - `mod.rs` : `error_texts_are_french` (`not_a_git_repository`, `git_identity_missing`, `orca_not_found`, code
    inconnu → message rendu tel quel).
  - `add.rs` : `repo_name_rules` (`""`, `"."`, `".."`, `"a/b"`, `"a\\b"` refusés ; `"neuf"`, `"é-1"` acceptés) ;
    démon réel : `add_project_by_path_activates_root` (`simulate_path_prompt_response` → dépôt de `git_repo` ;
    projet dans l'instantané, `current_space` = sa racine) ; `add_non_git_offers_folder` (dossier simple → dialogue
    ouvert ; « Ajouter comme dossier » → projet `kind == "folder"`) ; `create_repository_creates_and_activates`
    (parent temporaire, nom `neuf` → dossier `neuf/.git` présent, espace actif = sa racine).
  - `import.rs` (rapports écrits à la main) : `default_selection_checks_new_only` (`NEW` coché, `MISSING` décoché,
    `KNOWN` sans case ; `orca_ids() == Some(vec![])`) ; `changed_selection_is_explicit` (un `MISSING` coché →
    `Some([ses ids cochés])`) ; `nothing_checked_disables_import` (tout décoché → `None` ; GPUI : bouton « Importer »
    désactivé) ; `worktree_items_follow_project` (élément `workspace` d'id `r1::/p` sans case).
  - `commands.rs` : `every_command_has_label_and_category` et `every_command_is_wired` verts avec les trois
    commandes ; `defaults_cover_spec_table` avec la ligne `AddProject`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes de la tâche.
- [ ] **Step 5 :** commit « app : ajouter un projet, créer un dépôt, importer depuis Orca ».

### Task 8 : menus contextuels

**Files :** Create `crates/nyris-app/src/sidebar/menu.rs` ; Modify `crates/nyris-app/src/sidebar/{mod.rs,view.rs,
card.rs}`, `crates/nyris-app/src/sidebar/nav.rs` (`OpenMenu`), `crates/nyris-app/src/commands.rs`,
`crates/nyris-app/src/keymap/defaults.rs`, `crates/nyris-app/src/shell.rs` ; Test : `#[cfg(test)]` de `menu.rs`,
`view.rs`.

**Interfaces :**
- Consumes : `Connection::{workspace_update, project_update, project_remove, workspace_forget}`, `error_text`
  (Task 7), `SidebarView`, `Plan`.
- Produces :
  - `menu.rs` : `pub fn is_project_root(ws: &v1::Workspace, snapshot: &v1::ProjectSnapshot) -> bool` (l'espace a
    un emplacement et son chemin égale celui de l'emplacement : `std::fs::canonicalize` des deux, sinon le texte brut ;
    séparateur final retiré ; casse ignorée sous macOS et Windows ; un worktree lié ajouté par chemin est la racine de
    son projet avec `kind == "worktree"`, le `main` de ce projet n'en est pas une) ;
    `pub enum MenuItem { Rename, Pin, Unpin, MarkRead, MarkUnread, CopyPath, CopyBranch, Reveal, HideProject,
    RemoveProject, Forget }` ; `pub fn workspace_items(ws, snapshot) -> Vec<MenuItem>` dans cet ordre : `Rename` ;
    `Pin` ou `Unpin` ; `MarkRead` si non lu, sinon `MarkUnread` ; `CopyPath` ; `CopyBranch` si `branch` non vide ;
    `Reveal` sauf disparu ; `HideProject` (espace d'un projet) ; `RemoveProject` si racine ; `Forget` si pas racine et
    (`gone_at` ou `kind == "folder"`) ; **jamais `Forget` sur une racine** (le démon le refuserait en
    `invalid_argument`). `pub fn project_items() -> Vec<MenuItem>` = `CopyPath`, `Reveal`, `HideProject`,
    `RemoveProject`. Libellés : « Renommer… », « Épingler », « Désépingler », « Marquer comme lu », « Marquer comme
    non lu », « Copier le chemin », « Copier la branche », `Reveal` « Afficher dans le Finder » (macOS) / « Afficher
    dans l'Explorateur » (Windows) / « Ouvrir le dossier » (Linux), « Masquer le projet », « Retirer le projet… »,
    « Oublier… ».
  - Effets : renommer en place (la ligne 1 devient un `Input` prérempli ; Entrée → `workspace_update {
    display_name, display_name_pinned: true }`, vide → `display_name: ""` (automatique) ; Échap annule) ; épingler, lu
    → `workspace_update` ; copier → presse-papiers ; `Reveal` → `cx.reveal_path` ; masquer → `project_update { hidden:
    true }` puis toast « Projet masqué » avec action « Annuler » (`hidden: false`) ; `RemoveProject` →
    `open_alert_dialog` « Retirer <projet> de Nyris ? » « Le dossier reste sur le disque. N terminaux seront
    fermés. » (phrase des terminaux omise si N = 0) → `project_remove` ; `Forget` → « Oublier <nom> ? » « N terminaux
    seront fermés. » → `workspace_forget`. Erreur → toast `error_text`.
  - Menu : même forme que celui du terminal (`terminal/hyperlink.rs` `LinkMenu` : colonne de boutons gpui-kit dans
    `anchored` + `deferred`, focus sur le menu, Échap ferme et rend le focus à la liste, Tab entre entrées) ; ouvert
    par clic droit sur une carte ou un en-tête de projet, ou par `sidebar::OpenMenu` (`shift-f10`, contexte
    `"Sidebar"`) sur la ligne sélectionnée, ancré sous elle.
  - Commandes « Projets » (palette, sans raccourci sauf F2), gestionnaires sur la racine du `Shell`, cible = ligne
    sélectionnée si le focus est dans la barre, sinon l'espace courant (hors projet → rien) : `RenameWorkspace`
    « Renommer l'espace » (`f2`, contexte `"Sidebar"` ; hors de la barre : barre ouverte, liste focalisée, ligne
    sélectionnée, édition ouverte ; ligne absente du plan → toast « Espace absent de la barre (replié, filtré ou
    masqué) »), `TogglePinWorkspace` « Épingler ou désépingler l'espace », `ToggleWorkspaceUnread` « Marquer l'espace
    comme lu ou non lu », `CopyWorkspacePath` « Copier le chemin de l'espace », `CopyWorkspaceBranch` « Copier la
    branche de l'espace », `RevealWorkspace` (libellé de `Reveal` selon l'OS), `HideProject` « Masquer le projet »,
    `RemoveProject` « Retirer le projet… » (cible : le projet de l'espace visé, même confirmation), `ForgetWorkspace` « Oublier
    l'espace… » (refus local sur une racine : toast « La racine d'un projet ne s'oublie pas : retirez le projet »).

- [ ] **Step 1 : tests rouges**
  - `menu.rs` : `root_menu_offers_remove_not_forget` (fixture : `orca` → `RemoveProject`, pas `Forget`) ;
    `gone_offers_forget` (`gone` → `Forget`, pas `Reveal`, pas `RemoveProject`) ; `folder_group_workspace_forgettable`
    (`notes` → `Forget`, pas `HideProject`) ; `linked_worktree_root_is_root` (démon réel, `git_repo` + `git worktree
    add` : projet ajouté par le chemin du worktree → sa racine `kind == "worktree"` est racine, son `main` non ;
    `canonicalize` couvre `/var` → `/private/var` sous macOS) ; `labels_follow_state` (non lu → « Marquer comme lu »).
  - `view.rs` (démon réel) : `rename_in_place` (F2 sur une carte, « tâche », Entrée → `display_name == "tâche"`,
    `display_name_pinned`) ; `escape_cancels_rename` ; `shift_f10_opens_menu_on_selection` (menu présent, ancré à la
    ligne ; Échap → focus à la liste) ; `hide_then_undo` (« Masquer le projet » → `hidden_at` posé ; action
    « Annuler » du toast → effacé) ; `remove_project_closes_its_terminals` (confirmation → projet absent, terminal de
    sa racine absent de `terminal_list`, dossier intact).
  - `commands.rs` : registre et câblage verts avec les neuf commandes ; `defaults_cover_spec_table` avec `f2` et
    `shift-f10` (contexte `"Sidebar"`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes de la tâche.
- [ ] **Step 5 :** commit « app : menus de la barre (renommer, épingler, lu, copier, masquer, retirer) ».

### Task 6 : commandes de navigation, catégorie « Projets », raccourcis

**Files :** Modify `crates/nyris-app/src/commands.rs`, `crates/nyris-app/src/keymap/defaults.rs`,
`crates/nyris-app/src/shell.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `SidebarView::plan`, `Plan::{workspaces, jump}` (Task 2), `Shell::{activate_workspace, current_space}`
  (Task 5), `update_doc` (Task 1), commandes des tâches 7 et 8.
- Produces :
  - Actions `NextWorkspace` « Espace suivant », `PrevWorkspace` « Espace précédent », `GoToWorkspace1`…`9`
    « Aller à l'espace 1 »…« 9 », `ToggleAllProjects` « Replier ou déplier tous les projets », catégorie « Projets »,
    gestionnaires sur la racine du `Shell` (barre masquée comprise) : suivant / précédent dans `plan.workspaces()`
    à partir de l'espace courant, en boucle ; `GoToWorkspaceN` → `jump(N)`, rien si absent ; `ToggleAllProjects` :
    si un en-tête `project:` ou `group:` du plan est déplié, tous ceux du plan sont ajoutés à `collapsed`, sinon tous
    retirés. Activation avec focus au panneau actif.
  - Liaisons globales : `NextWorkspace` `cmd-shift-down` / `ctrl-shift-down` ; `PrevWorkspace` `cmd-shift-up` /
    `ctrl-shift-up` ; `GoToWorkspaceN` `cmd-N` / `ctrl-N` ; `ToggleAllProjects` `cmd-alt-p` / `ctrl-shift-h`.
  - `every_command_has_label_and_category` : `assert_eq!(projets, 24)` (3 de la tâche 7, 9 de la tâche 8, 12 ici),
    composition en commentaire ; `Terminal == 24` inchangé.

- [ ] **Step 1 : tests rouges** (GPUI, `set_snapshot(fixture())`, coquille sans démon) :
  `go_to_workspace_follows_visible_order` (`cmd-2`/`ctrl-2` → `current_space == "feat-a"` ; `cmd-1` → `""` ; après
  repli de `pinned`, `cmd-2` → `notes`) ; `next_prev_workspace_wrap` (depuis `lab`, suivant → `w2` ; depuis le
  dernier, suivant → `""`) ; `toggle_all_projects` (premier appel : `collapsed` ⊇ `project:p-orca`, `group:g-work` ;
  second : vide) ; `defaults_cover_spec_table` (12 lignes) ; `no_default_chord_shadows_a_single_key` et
  `no_dead_keys_in_defaults` verts ; compte « Projets » = 24 ; `every_command_is_wired` vert.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes de la tâche.
- [ ] **Step 5 :** commit « app : commandes Projets, espace suivant, ⌘1–9 ».

### Task 9 : largeur, options de vue, projets masqués

**Files :** Create `crates/nyris-app/src/sidebar/options.rs` ; Modify `crates/nyris-app/src/sidebar/{view.rs,
card.rs}`, `crates/nyris-app/src/shell.rs` ; Test : `#[cfg(test)]` de `options.rs`, `view.rs`.

**Interfaces :**
- Consumes : `update_doc`, `SidebarState` (Task 1), `Row::{HiddenProjects, HiddenProject}` (Task 2),
  `Connection::project_update`.
- Produces :
  - Largeur : la ligne de la coquille met la barre dans un `h_resizable` gpui-kit (panneau de `state.width`, bornes
    `MIN_WIDTH..=MAX_WIDTH`) ; fin de glissement → `update_doc` `width` ; ⌘B masque toujours.
    `pub fn clamp_width(w: f32) -> f32`.
  - `options.rs` : bouton ⋯ « Options de la barre » dans l'en-tête « PROJETS », popover (même forme que le menu de
    la tâche 8) : « Regrouper par » (Projet, Statut, Aucun) ; « Trier par » (Manuel, Récent, Nom, Projet) ; « Ordre
    des projets » (Manuel, Récent ; seulement si regroupé par projet) ; « Cartes » (Détaillées, Compactes) ;
    « Affichage des cartes » (cases Branche, Note, Statut, Enfants). Chaque choix → `update_doc` de la clé.
  - Projets masqués : `HiddenProjects` peint « Projets masqués (N) » (en-tête repliable, clé `hidden`) ;
    `HiddenProject` : marque, nom, bouton « Afficher » → `project_update { hidden: false }` ; Entrée sur la ligne
    fait de même.

- [ ] **Step 1 : tests rouges** : `clamp_width_bounds` (`100` → 220, `900` → 480, `300` → 300) ; GPUI
  `options_regroup_by_status` (choisir « Statut » → document `groupBy == "status"`, en-tête « À faire » présent) ;
  `project_order_hidden_unless_grouped_by_project` ; `compact_cards_from_options` (hauteur 28) ;
  `card_display_hides_branch` (case Branche décochée → ligne 2 sans branche) ; démon réel
  `hidden_project_section_and_show` (connexion du test : `project_update { hidden: true }` → « Projets masqués (1) »
  et le nom ; « Afficher » → `hidden_at` effacé, section absente) ; `width_saved_in_doc` (redimensionnement simulé à
  320 → `width` 320 dans le document du démon).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes de la tâche.
- [ ] **Step 5 :** commit « app : largeur, options de vue et projets masqués ».

### Task 10 : accessibilité, vérification, documentation

**Files :** Modify `crates/nyris-app/src/sidebar/{view.rs,card.rs,empty.rs,options.rs,menu.rs}`, `docs/features.md`,
`THIRD_PARTY_NOTICES.md` ; Test : `#[cfg(test)]` de `view.rs`.

**Interfaces :**
- Produces :
  - Liste : `role(Role::Tree)`, `aria_label("Projets")`, `aria_active_descendant` sur la ligne sélectionnée ; chaque
    ligne `Role::TreeItem`, `aria_level(profondeur + 1)`, `aria_selected` ; en-tête `aria_expanded(!collapsed)`,
    étiquette « <libellé>, N espaces » ; carte « <nom>, <projet>, branche <b> (ou « HEAD détachée », ou « dossier
    <chemin> »), <N terminaux actifs | en veille>[, non lu][, dossier introuvable] » ; « Hors projet » « Hors projet,
    N terminaux ». Boutons d'état vide, ⊕ et ⋯ : `accessibility_label` explicite.
  - `features.md` : `[x]` « Importer les projets et worktrees déjà déclarés dans Orca » ; `[~]` « Add a repo/project by
    path… » (ajout fait ; la ligne reste partielle si le clonage J3c n'est pas fait) ; `[~]` « Clone a repository /
    create a new git repo » (création faite, clonage J3c) ; `[~]` « Sidebar worktree cards… » (v2, compactes,
    vivacité, non-lu, épinglés ; pastilles d'agent J6, badges J5) ; `[~]` « Sidebar organization… » (tri, masquage ;
    groupes et glisser-déposer J3d, visibilité externe J3d).
  - `THIRD_PARTY_NOTICES.md`, section Orca, une puce « valeurs et règles seulement, code écrit pour Nyris » par
    reprise : ordre du texte (`text-order.ts`), ordre de la racine (`root-project-order.ts:15-40`), tri des espaces et
    rang manuel (`workspace-row-sort.ts`, `smart-sort.ts:105-106`), scénarios et format des goldens
    (`components/sidebar/__goldens__/sidebar-list-stamp-order/`), clavier de la liste (`use-keyboard.ts`), couleurs de
    projet remappées (`repo-badge-color.ts:1-10`), statuts par défaut (`workspace-status-defaults.ts`), états vides
    (`EmptyState.tsx`), projets masqués (`HiddenProjectsSectionSurface.tsx`, `set-project-hidden.ts`).

- [ ] **Step 1 : test rouge** `a11y_tree_reads_cards` (`simulate_accessibility_activation`, fixture →
  `debug_a11y_tree_json()` contient le rôle `tree`, un `treeitem` « w2, orca, branche … , 2 terminaux actifs, non
  lu » de niveau 3, un en-tête « orca, 5 espaces » déplié).
- [ ] **Step 2-4 :** rouge, implémenter, verts ; suite complète `--workspace`, clippy, fmt ; CI verte sur les trois
  OS.
- [ ] **Step 5 : vérification manuelle par le propriétaire, non faite, à faire** (notée dans le rapport et dans la
  note du vault « Nyris - J3 vérifications manuelles (à faire) ») : Mac, clavier AZERTY, `NYRIS_HOME` temporaire,
  une seule app lancée, arrêtée par son PID, Orca ouvert à côté :
  - **Import** : « Importer depuis Orca » dans l'état vide ; aperçu = 20 projets dont 8 absents décochés, 2 groupes
    imbriqués, une vingtaine d'espaces ; import ; couleurs (8 tons sourds lisibles sur graphite), ordre manuel,
    groupes repliés et statuts identiques à Orca ; relancer : rien de nouveau ; Orca rouvert : intact.
  - **Clavier** : F6 jusqu'à la barre (anneau ambre), ↑/↓, Début, Fin, PgPréc, PgSuiv, Entrée (focus au terminal),
    ←/→, Espace, F2 (avec fn), Maj-F10 et la touche menu si le clavier en a une ; ⌘1–⌘9 sous AZERTY (⌘1 = ⌘&,
    noter ceux qui ne répondent pas), ⌘⇧↑/↓, ⌘⌥P, ⌘O depuis un terminal ; ⌘B.
  - **Espaces** : passer d'un espace à l'autre garde terminaux et panneau actif ; « Hors projet » présent tant que
    `main` a des terminaux ; quitter puis rouvrir : dernier espace ; `nyris daemon stop` puis Réessayer ; redémarrage
    de la machine ; sonnerie (`printf '\a'`) dans un espace inactif → point ambre, effacé à l'activation.
  - **Barre** : cartes v2 et compactes, infobulles, carte grisée « Dossier introuvable » après un `git worktree
    remove` fait dans un terminal ; largeur glissée puis gardée après relance ; options ; masquer puis Annuler,
    puis « Afficher » ; Retirer un projet (dossier intact) ; VoiceOver (⌘F5) lit l'arbre, les niveaux, l'état replié
    et les cartes ; thème clair lisible.
- [ ] **Step 6 :** commit « app : barre de gauche accessible, notices et clôture de J3b ».

---

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| Nouvel espace : `⌘N`, bouton « + » de l'en-tête, « Un projet dossier crée un espace dossier de plus » (spec §5.7, §5.9, §5.10) | J3c tâche 10, avec son dialogue |
| Supprimer l'espace : `⌘⇧⌫`, Suppr dans la barre (spec §5.7, §5.10) | J3c tâche 11, avec son dialogue |
| Lignes en attente d'une opération (spec §5.7) | J3c tâche 10 (`ProjectSnapshot` à partir du champ 6) |
| Alt-↑/↓, glisser-déposer, toast « Tri passé en manuel » (spec §5.10, §5.11) | J3d tâche 3 |
| Lignée : retrait par niveau, puce qui replie, goldens de lignée (spec §5.11, §6) | J3d tâche 6 ; J3b n'affiche que le compte « N ↳ » |
| « N worktrees masqués », « Afficher les worktrees masqués… » (spec §5.11) | J3d tâche 7 ; J3b ne montre que les espaces `VISIBLE` |
| Interface des filtres (projets, veille, branche par défaut, HEAD détachée) et « Mettre en veille » | J3d tâches 8 et 10 ; le planificateur les applique déjà, « Effacer les filtres » est en J3b |
| `workspaces.statuses` dans `settings.json`, menu « Statut › » | J3d tâche 4, placé devant `ui.sidebar` |
| Groupes : créer, renommer, supprimer, « Déplacer vers le groupe » | J3d tâche 1 |
| Icônes image, détection, deux lettres uniques entre projets | J3d tâche 9 |
| Invite de setup en pied de barre | J3c tâche 12 |
| `ProjectGroup.collapsed` de la base | non lu par J3b : les replis vivent dans `ui.sidebar` (spec §5.9) |

## Décisions du planificateur

1. **Une entité `Workspace` neuve par activation**, substituée dans la coquille, plutôt qu'un `Workspace` gardé par
   espace (« `Workspace` par espace », spec §7) : un chargement en retard meurt avec l'ancienne entité, aucune course
   possible ; le prix est un rattachement des flux à chaque changement (`ponytail:` noté).
2. **Document `ui.sidebar` gardé entier** (`Map`), écrit par fusion : nos clés connues gagnent, le reste (dont `orca`)
   vient de la version du démon ; résolution clé par clé « Nyris, sinon `orca`, sinon défaut ». Un import d'Orca
   fait après un premier réglage dans Nyris remplit encore les clés que l'utilisateur n'a pas touchées.
3. **Statuts** : `ui.sidebar.statuses`, sinon ceux d'Orca, sinon les quatre défauts français (identifiants d'Orca) ;
   leur réglage dans `settings.json` (spec §5.11) revient à J3d avec leur interface.
4. **Tri manuel** = rang `manual_order`, sinon `sort_order` non nul, décroissant, puis le libellé (code d'Orca,
   `smart-sort.ts:105-106`, et report de J3a), au lieu de « puis activité » (spec §5.9).
5. **Goldens** : Orca ne livre pas leur générateur au commit `aa011193` ; on porte les scénarios (regroupements,
   tris, ordre des projets, replis, filtres, ⌘1–9, ordre des noms, sans-rang en dernier), le format et les règles du
   jeu sans horloge (`sidebar-list-stamp-order`), avec une fixture Nyris aux mêmes noms. Hôtes, PR, « smart »,
   lignes en attente ou importées et `pinnedInGroups` sont écartés (jalons ultérieurs ou décision 5 de la spec).
6. **Pliage des accents par table latine** (pas de `unicode-normalization`) : l'ordre d'Orca sur ses noms de test
   est reproduit ; un autre alphabet garde l'ordre des points de code.
7. **Navigation de la barre dans l'espace `sidebar::`** : hors palette et hors registre `nyris::`, mais liée dans
   `SPEC` et redéfinissable dans `keybindings.json`.
8. **Racine d'un projet par chemin** (espace au chemin de son emplacement), pas par `kind` : un worktree lié ajouté
   par chemin est sa propre racine (`kind == "worktree"`) ; « Retirer le projet » sur une racine, « Oublier »
   jamais (le démon refuse en `invalid_argument`).
9. **Import** : cases sur les projets et les espaces dossier des groupes ; la sélection par défaut part en
   `orca_ids` vide (tout le `NEW`, groupes vides compris), toute autre en liste explicite ; rien de coché → bouton
   désactivé.
10. **« Hors projet »** visible si `main` a un terminal ou s'il est l'espace courant (spec §5.5 et décision 4 : sinon
    l'espace courant n'aurait pas de ligne).
11. **Focus après le dernier panneau fermé** : à la liste de la barre (spec §6), au lieu de la racine de J2 ; la
    racine reste le repli barre masquée.
12. **Fond de la barre** : jeton `sidebar` du thème Atelier (`#121316`, un cran au-dessus du `#0e0f11` principal),
    pas `#0e0f11` comme l'écrit la spec §5.9 : le thème fait foi, la direction « un cran » est tenue.
13. **Couleurs de projet** : les 8 d'Orca remappées en tons clairs sourds (lettres `#0e0f11` ≥ 4,5:1 dessus) ;
    statuts remappés de même.
14. **Commandes de menu dans la palette** (spec §5.10) : elles visent la ligne sélectionnée si le focus est dans la
    barre, sinon l'espace courant.
15. **Pas de liste virtuelle** : une centaine de lignes au plus chez le propriétaire ; hauteurs mixtes (26, 44, 28)
    hors de portée d'`uniform_list`.
