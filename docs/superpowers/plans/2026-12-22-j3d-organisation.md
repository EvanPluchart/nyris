# J3d — Organisation de la barre : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J3 compte quatre plans, J3a → J3b → (J3c ∥ J3d) (spec §7). **J3d** (ce plan, 11 tâches) organise la
barre : groupes, parcours de dossier, statuts, détails, lignée, worktrees externes, veille, icônes et couleurs, filtres,
glisser-déposer et Alt-↑/↓, puis les actions `sidebar::` dans l'éditeur des raccourcis. J3c (worktrees et scripts)
tourne en parallèle ; la carte ci-dessous dit qui possède quoi.

**Goal :** ranger cinquante espaces sans quitter le clavier : groupes imbriqués, ordre manuel au glisser ou à
Alt-↑/↓, statuts réglables, lignée parent → enfants, worktrees externes triés, icônes reconnaissables ; chaque geste
de souris a son équivalent clavier ou menu.

**Architecture :** J3a a déjà posé presque tout le côté démon : `GroupUpdate`, `GroupRemove`, `ProjectUpdate`
(`group_id`, `group_rank`, `icon_json`, `badge_color`, `external_visibility`, `shown_external_paths`),
`WorkspaceUpdate` (`status`, `comment`, `links`, `display_name`, `manual_order`, `parent_id` avec refus
`invalid_parent` hors projet ou en boucle). J3d ajoute au démon **deux requêtes** seulement : `ScanFolder` (parcours
d'un dossier, `ignore`) et `RankUpdate` (rangs posés en une transaction). Le reste vit dans l'app : un planificateur
pur (`sidebar/plan.rs` + modules J3d appelés par une ligne), des dialogues et un sélecteur commun (`sidebar/picker.rs`),
l'état de vue dans `ui.sidebar` (écrit par `ProjectsModel::update_doc`). Le glisser-déposer se résout dans une
fonction pure (`sidebar/drag.rs`) : la vue émet un `SidebarEvent::Drop(DropEffect)`, la coquille l'applique.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, `serde_json`, gpui `=0.3.0`, gpui-kit `1.0.0`.
Dépendances ajoutées, **toutes déjà dans `Cargo.lock`** (aucun crate nouveau) : `ignore = "0.4.35"` (démon, tâche 2),
`base64 = "0.22.1"` (app, tâche 8).

**Spec :** `docs/superpowers/specs/2026-12-21-j3-projets-sidebar-design.md` (§5.10 Alt-↑/↓ et palette, §5.11 en
entier sauf les commandes rapides par projet (J3c), §6 « Barre » et vérifications manuelles, §7 « J3d », §8 reports,
errata). Plans modèles : `2026-12-22-j3b-barre-laterale.md` (barre, `menu`, `SPEC`, harnais `S`),
`2026-12-22-j3c-worktrees-scripts.md` (format, numéros réservés). Pré-vol de J3b :
`.superpowers/sdd/2026-12-22-j3b-barre-laterale/preflight.md` (C5, C6, C7, C9, C11, C20).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local d'Orca (chemin donné au dispatch), commit
`aa011193`. Utiles : `worktree-manual-order-ranks.ts` (pas 1000, milieu, matérialisation),
`worktree-lineage-drag-drop.ts` (gouttière 20 %, 8 px au plus), `worktree-lineage-projection.ts` (lien valide,
18 px par niveau), `nested-repo-scan-rules.ts` et `nested-repo-discovery.ts` (dossiers sautés, profondeur 3, 100
dépôts), `folder-scan-group-reuse.ts`, `manual-sort-switch-toast.ts` (8 s), `repo-mark-appearance.ts` et
`repo-monogram.ts` (lettres uniques), `repo-icon.ts` (256 Kio, 400 Kio). Chaque fichier qui reprend une valeur ou
une règle le dit dans son en-tête ; notices en tâche 11.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11**, une seule voie. Le plafond de deux agents lourds est commun
à J3c et J3d, et J3c en occupe un : J3d n'a **jamais plus d'un agent lourd** (implémenteur ou relecteur qui compile) à
la fois. Le glisser-déposer (10) vient après toutes ses cibles (groupes, statuts, lignée) ; l'éditeur des raccourcis
(11) après Alt-↑/↓.

| Tâche | Spec §7 | Côté | Fichiers J3d nouveaux | Fichiers partagés touchés |
|---|---|---|---|---|
| 1 groupes | 1 | app | `sidebar/{org,picker}.rs` | `sidebar/{mod,menu,view}.rs`, `commands.rs`, `shell.rs` |
| 2 parcours de dossier | 2 | démon + app | `projects/scan.rs`, `sidebar/folder.rs` | `project.proto`, `daemon.proto`, `server.rs`, `client.rs`, `projects/mod.rs`, `nyris-daemon/Cargo.toml`, `sidebar/{add,mod}.rs`, `commands.rs` |
| 3 statuts | 4 | app | `sidebar/statuses.rs` | `sidebar/{model,menu}.rs`, `shell.rs`, `commands.rs` |
| 4 détails | 5 | app | `sidebar/details.rs` | `sidebar/menu.rs`, `commands.rs` |
| 5 lignée | 6 | app | `sidebar/lineage.rs` | `sidebar/{plan,view,state}.rs`, `commands.rs` |
| 6 worktrees externes | 7 | app | `sidebar/external.rs` | `sidebar/{plan,view,state}.rs`, `commands.rs` |
| 7 veille | 8 | app | `sidebar/sleep.rs` | `sidebar/menu.rs`, `commands.rs` |
| 8 icônes et couleurs | 9 | app | `sidebar/icon.rs` | `sidebar/{card,view}.rs`, `nyris-app/Cargo.toml`, `commands.rs` |
| 9 filtres | 10 | app | `sidebar/filters.rs` | `sidebar/view.rs`, `commands.rs` |
| 10 glisser-déposer, Alt-↑/↓ | 3 | démon + app | `sidebar/drag.rs` | `project.proto`, `daemon.proto`, `server.rs`, `client.rs`, `projects/mutate.rs`, `sidebar/{view,nav}.rs`, `keymap/defaults.rs`, `shell.rs` |
| 11 éditeur, clôture | — | app, docs | — | `commands.rs`, `settings_window/keybindings.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |

**Numéros** (J3c s'arrête avant) :

| Message | J3d utilise | Laissés libres |
|---|---|---|
| `Request` (oneof) | 45 `scan_folder`, 46 `rank_update` | 47 et suivants |
| `Response` (oneof) | 22 `folder_scan` | — |
| `Event`, `ProjectSnapshot`, `Workspace`, `Checkout`, `Project`, `ProjectUpdate`, `WorkspaceUpdate` | aucun | 12, 7, 34, 12, 13, 10, 11 |
| Migration | aucune | `0008` |
| Capacité | aucune (`unknown_method` → « Démon trop ancien », déjà dans `error_text`) | — |

**Fichiers que J3d possède** (J3c n'y touche pas) : `crates/nyris-daemon/src/projects/scan.rs`,
`crates/nyris-daemon/tests/organisation.rs`, `crates/nyris-app/src/sidebar/{org,picker,folder,statuses,details,
lineage,external,sleep,icon,filters,drag}.rs`. Hors des listes de J3c, donc libres pour J3d : `sidebar/{state,nav,
options,empty}.rs`, `projects/mutate.rs`, `settings_window/keybindings.rs`.

**Partagés : J3d n'y fait que des ajouts en fin de bloc ou des lignes d'appel**, jamais de réécriture :

| Fichier | Ce que J3d y fait |
|---|---|
| `proto/nyris/v1/project.proto` | messages ajoutés en fin de fichier (`ScanFolder`, `FolderScan`, `RankUpdate`, `Rank`) |
| `proto/nyris/v1/daemon.proto` | `scan_folder = 45`, `rank_update = 46` au oneof `Request` ; `folder_scan = 22` au oneof `Response` |
| `crates/nyris-daemon/src/server.rs` | deux bras de `dispatch`, deux entrées de `mutates()` |
| `crates/nyris-runtime/src/client.rs` | deux méthodes ajoutées : `scan_folder`, `rank_update` |
| `crates/nyris-daemon/src/projects/mod.rs` | une ligne `mod scan;` |
| `crates/nyris-daemon/Cargo.toml` | une ligne `ignore` |
| `sidebar/mod.rs` | lignes `mod …;` ; bras ajoutés à `error_text` (`invalid_parent`, `group_too_deep`) |
| `sidebar/model.rs` | un champ `statuses: Option<Vec<Status>>`, `set_statuses`, une ligne dans `state()` |
| `sidebar/plan.rs` | dans `Planner::workspaces`, la boucle de pose devient un appel `lineage::nest(...)` ; un appel `external::rows(...)` après chaque section de projet ; deux variantes de `Row` ajoutées en fin d'enum (jamais une variante existante changée) ; scénarios ajoutés à `SCENARIOS` |
| `sidebar/view.rs` | variante `SidebarEvent::Drop` ajoutée ; dans `open_menu`, une ligne `group:` et une `.chain(org::project_items(..))` ; clic droit étendu aux en-têtes de groupe ; crochets de glisser sur `card()` et les en-têtes ; puce « N enfants » à la place de « N ↳ » dans `line2` ; bouton de filtre en `.child(..)` à côté de ⋯ ; marque lue par `icon::marks` ; deux `on_action` (`MoveUp`, `MoveDown`) |
| `sidebar/menu.rs` | variante `MenuItem::Org(org::Item)` ajoutée et ses bras délégués ; une ligne `.chain(org::workspace_items(..))` dans `workspace_items` ; `target`, `confirm`, `request`, `terminals_closed` passent `pub(super)` |
| `sidebar/card.rs` | variantes `Mark::Icon`, `Mark::Image` ajoutées ; **`dot()` intouché** (J3c change sa signature) |
| `sidebar/add.rs` | `add_path` passe `pub(super)` (une ligne) |
| `commands.rs` | un second bloc `actions!(nyris, [...])` en fin de fichier, `fn organisation_commands()` en fin de fichier et une ligne `v.extend(organisation_commands())` dans `commands()` ; la ligne `assert_eq!(projets, …)` ; tâche 11 : `fn sidebar_commands()` en fin de fichier |
| `keymap/defaults.rs` | `alt-up`/`alt-down` (contexte `Sidebar`) et leurs `NoAction` (`SidebarEdit`, `SidebarMenu`) dans un bloc ajouté après la boucle existante ; lignes `SPEC` en fin de table |
| `shell.rs` | une ligne `.map(|el| sidebar::org::actions(el, cx))` dans la chaîne `on_action` ; un bras `SidebarEvent::Drop` ; une ligne `statuses::load` au montage |

**À la fusion avec J3c** : `assert_eq!(projets, 29 + 18)` (= 47) ; `SPEC` garde les lignes des deux plans ; dans
l'en-tête « PROJETS », garder « + » (J3c) et le bouton de filtre (J3d) ; dans le menu ⊕ de J3c, ajouter « Ajouter un
dossier… » (`AddFolder`) sous « Ajouter un projet… » ; `Row::Pending` (J3c) et `Row::HiddenWorktrees` /
`Row::HiddenWorktree` (J3d) coexistent, chaque `match` reçoit les bras des deux.

## Global Constraints

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni aucune autre
  crate GPL de Zed, ni Kitty, ni Ghostty ; le dire à chaque sous-agent. Code et valeurs d'Orca permis (MIT), cités
  dans l'en-tête du fichier qui les reprend.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit rien que par `nyris_runtime::client::Connection` ou `ProjectsModel::update_doc`
  (document `ui.sidebar`, fusion par clés touchées en cas de conflit) ; aucun état optimiste ; la barre se relit sur
  `ProjectsChanged`. Replis **uniquement** dans `ui.sidebar` `collapsed` (jamais `GroupUpdate.collapsed`).
- **Protocole en ajout seul** : numéros du tableau ci-dessus, aucun champ renuméroté ni retiré, aucune migration. Une
  mutation pendant l'arrêt du démon est refusée en `db` (`WriteGate`) : `ScanFolder` et `RankUpdate` sont dans
  `mutates()`.
- **Errata J3b** : tri manuel départagé par rang, puis libellé (`compare_text`), puis id, jamais l'activité ; une seule
  section « Épinglés » globale ; goldens lus par `plan::golden(name)` (CRLF normalisé), dossier
  `sidebar/goldens/` déjà épinglé `eol=lf` dans `.gitattributes` (aucun dossier de goldens nouveau).
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; toute touche de liste ajoutée au contexte
  `Sidebar` reçoit `NoAction` dans `SidebarEdit` et `SidebarMenu` (C7). J3d n'ajoute **aucun** ⌘+chiffre (sinon :
  `keymap::uses_key_equivalents`, AZERTY).
- **Tests sans données du propriétaire** : dépôts synthétiques (`test_support::git_repo`, `test_git::repo`), `HOME`
  (et `USERPROFILE`) posé sur le dossier temporaire, `XDG_CONFIG_HOME` retiré (C20), `settings.json` temporaire ;
  noms de projets, chemins et hôtes inventés (`/r/…`, `alpha`, `beta`). Rien du disque réel, ni profil Orca réel.
- **Interface en français**, libellés exacts donnés par chaque tâche ; direction « Atelier » : couleurs par
  `cx.theme()`, ambre `#e0a458` (`primary`/`ring`) réservé au focus, au non-lu, au setup en cours **et à la ligne
  d'insertion du glisser** (c'est un focus de dépôt), `danger` pour les erreurs.
- Tests : `nyris-app` est un binaire, tests dans le crate ; **tout item nouveau a un appelant hors test à la porte de
  sa tâche** (C6, `clippy -D warnings`). Tests au démon réel : `#[cfg(all(test, unix))]` (C5),
  `test_support::Daemon`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1` ; attente d'un état réel avec échéance (`test_support::until`),
  **jamais de `sleep`** ni de course avec le démon. GPUI : `allow_parking()`, `window.activate_window()` avant tout
  focus, ligne attendue peinte avant d'être visée (C11). Tests de bout en bout du démon :
  `crates/nyris-daemon/tests/organisation.rs`, harnais `Home` **copié** de `tests/projects.rs` (jamais extrait : J3c
  peut restructurer ce fichier).
- **Machine** : `uptime` avant un build complet (charge > `sysctl -n hw.ncpu` : ne rien lancer, prévenir) ;
  `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; une seule app GPUI à la fois — les implémenteurs ne
  lancent jamais `nyris-app` (tests sans tête seulement) ; un seul agent lourd J3d à la fois ; aucun processus laissé
  derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows à chaque poussée.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch. Jamais l'adresse pro.

## Review Focus

1. **Lignée en boucle ou périmée venue d'Orca** (`a → b → a`, ou `parent_instance_id` ancien après recréation du
   parent) : le démon refuse ces liens à l'écriture, pas à l'import. Le planificateur ne boucle pas, les deux espaces
   sont des racines, aucune puce « N enfants » → `lineage_cycle_and_stale_show_roots` (Task 5).
2. **Glisser une carte sur elle-même, sur un de ses descendants, ou au milieu d'une carte d'un autre projet** : aucune
   ligne d'insertion, rien n'est envoyé → `drop_on_self_descendant_or_foreign_is_none` (Task 10).
3. **Réanalyser le même dossier** sous une autre écriture du chemin (séparateur final, lien symbolique vers lui) :
   aucun groupe ni projet en double, le groupe adossé est repris → `rescan_reuses_group_by_path_key` (Task 2).
4. **Une touche seule (`j`, style vim) reliée à une action `sidebar::` dans l'éditeur** : une liaison du contexte
   `Sidebar` atteint aussi le champ de renommage (`SidebarEdit`) et le menu ; taper « j » dans un nom déplacerait la
   sélection. L'éditeur refuse une frappe unique imprimable (sans modificateur autre que Maj) sur une ligne
   `sidebar::` → `sidebar_row_refuses_bare_printable_key` (Task 11).
5. **Alt-↑ tapé dans le champ de renommage ou dans un menu de la barre** : le curseur bouge dans le champ, la carte
   ne bouge pas, rien n'est envoyé → `alt_arrows_inert_in_rename_and_menu` (Task 10).

---

### Task 1 : groupes

**Files :** Create `crates/nyris-app/src/sidebar/{org.rs,picker.rs}` ; Modify `sidebar/mod.rs` (`mod`, `error_text`),
`sidebar/menu.rs` (variante `Org`, visibilités), `sidebar/view.rs` (`open_menu`, clic droit), `commands.rs`,
`shell.rs` (une ligne) ; Test : `#[cfg(test)]` de `org.rs`, `picker.rs`, `view.rs`.

**Interfaces :**
- Consumes : `Connection::{group_update, group_remove, project_update}`, `menu::{target, confirm, request,
  terminals_closed}`, `ProjectsModel::{snapshot, update_doc}`, `Plan`, palette (`palette/mod.rs`, gpui-kit `Command`).
- Produces :
  - `picker.rs` : `pub(crate) struct PickItem { pub id: String, pub label: String, pub detail: String, pub checked:
    bool }` ; `pub(crate) fn filter(items: &[PickItem], query: &str) -> Vec<usize>` (sous-chaîne, casse et accents
    ignorés par `compare_text`, ordre gardé) ; `pub(crate) fn open_picker(window, cx, title: &'static str, items:
    Vec<PickItem>, on_pick: impl Fn(&str, &mut Window, &mut App) + 'static)` : dialogue de la forme de la palette,
    Entrée choisit, Échap ferme et rend le focus à la liste de la barre.
  - `org.rs` : `pub(crate) enum Item { NewGroup, RenameGroup, RemoveGroup, MoveToGroup, NewGroupFromProject,
    RemoveFromGroup }` (enrichi aux tâches suivantes) avec `label()` et `command()` ;
    `pub(crate) fn group_items(group: &v1::ProjectGroup, snap) -> Vec<Item>` = `NewGroup` (sous-groupe),
    `RenameGroup`, `MoveToGroup`, `RemoveGroup` ; `pub(crate) fn project_items(project: &v1::Project, snap) ->
    Vec<Item>` = `MoveToGroup`, `NewGroupFromProject`, `RemoveFromGroup` si `group_id` non vide ;
    `pub(crate) fn workspace_items(ws, snap) -> Vec<Item>` (vide ici) ;
    `pub(crate) fn group_path(snap, group_id) -> String` (« Work › Nested ») ;
    `pub(crate) fn move_targets(snap, moving: Moving) -> Vec<PickItem>` avec `pub(crate) enum Moving { Project(String),
    Group(String) }` : « Racine » d'abord, puis chaque groupe par `group_path` ; pour un groupe, ni lui ni ses
    descendants ; pour un projet, pas son groupe actuel ;
    `pub(crate) fn actions(el: Div, cx) -> Div` : enregistre les gestionnaires racine de J3d (appelé par `shell.rs`).
  - Commandes « Projets » (palette, sans raccourci) : `NewGroup` « Nouveau groupe… », `RenameGroup` « Renommer le
    groupe… », `RemoveGroup` « Supprimer le groupe… », `MoveToGroup` « Déplacer vers le groupe… »,
    `NewGroupFromProject` « Nouveau groupe depuis le projet… », `RemoveFromGroup` « Sortir du groupe ». Cible : la
    ligne sélectionnée si le focus est dans la barre (en-tête de groupe pour les commandes de groupe ; en-tête de
    projet ou projet de l'espace visé sinon), sinon le projet de l'espace courant ; sans cible : toast « Sélectionnez
    un groupe dans la barre » / « Aucun projet visé ».
  - Effets : nom dans un dialogue « Nouveau groupe » / « Renommer le groupe » (`Input` « Nom », vide refusé « Nom
    requis ») → `GroupUpdate { group_id: "" | id, name, parent_group_id }` (nouveau sous `group:` sélectionné, sinon
    à la racine) ; `RemoveGroup` → `confirm` « Supprimer le groupe <nom> ? » « Ses projets et sous-groupes remontent
    d'un niveau. » + « N espaces dossier seront oubliés. » (omis à 0) + `terminals_closed` → `group_remove` ;
    `MoveToGroup` → `open_picker` « Déplacer vers… » → `ProjectUpdate.group_id` ou `GroupUpdate.parent_group_id`
    (`""` : racine) ; `NewGroupFromProject` → `GroupUpdate` (nom du projet, même parent que le projet) puis
    `ProjectUpdate.group_id` (second refus : toast, le groupe vide reste et se supprime) ; `RemoveFromGroup` →
    `group_id` du groupe parent du groupe actuel (`""` à la racine).
  - `error_text` : `invalid_parent` « Parent impossible (boucle, ou espace d'un autre projet) » (le démon le rend pour
    les groupes comme pour la lignée), `group_too_deep` « Six niveaux de
    groupes au plus ».
  - Menus : clic droit et `shift-f10` sur un en-tête `group:` ouvrent `org::group_items` ; le menu d'un en-tête
    `project:` reçoit `org::project_items` après `menu::project_items()`.

- [ ] **Step 1 : tests rouges**
  - `picker.rs` : `filter_ignores_case_and_accents` (« eclair » trouve « Éclair ») ; `filter_keeps_order`.
  - `org.rs` (fixture du planificateur) : `move_targets_exclude_self_and_descendants` (`g-work` → ni `g-work` ni
    `g-nested`, « Racine » en premier) ; `group_path_joins_with_chevron` (`g-nested` → « Work › Nested ») ;
    `project_items_offer_leave_only_when_grouped` (`p-orca` oui, `p-api` non).
  - `view.rs` (harnais `S`) : `right_click_group_header_opens_group_menu` (en-tête `group:g-work` peint, clic droit →
    entrées « Nouveau groupe… », « Renommer le groupe… », « Déplacer vers le groupe… », « Supprimer le groupe… ») ;
    `toggle_collapse_on_group_writes_ui_sidebar_only` (`ToggleCollapse` sur `group:g-work` → `collapsed` du document
    contient `group:g-work`).
  - `view.rs` `#[cfg(all(test, unix))]` (démon réel) : `create_nest_and_remove_group` (« Nouveau groupe… » « A » ;
    « B » sous A ; projet déplacé dans B ; supprimer A → B et le projet remontent à la racine, `parent_group_id ==
    None` ; replier B dans la barre laisse `GroupRow.collapsed` à `false`) ; `nesting_into_descendant_is_refused`
    (A sous B alors que B est sous A, par `group_update` direct → code `invalid_parent`, et `error_text` de ce code
    = « Parent impossible (boucle, ou espace d'un autre projet) »).
  - `commands.rs` : `assert_eq!(projets, 30)` ; `every_command_is_wired` vert.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : groupes (créer, renommer, imbriquer, supprimer, déplacer) ».

---

### Task 2 : parcours de dossier, groupe adossé, espaces dossier

**Files :** Create `crates/nyris-daemon/src/projects/scan.rs`, `crates/nyris-daemon/tests/organisation.rs`,
`crates/nyris-app/src/sidebar/folder.rs` ; Modify `proto/nyris/v1/{project.proto,daemon.proto}`,
`crates/nyris-daemon/{Cargo.toml,src/server.rs,src/projects/mod.rs}`,
`crates/nyris-runtime/src/client.rs`, `sidebar/{mod.rs,add.rs,org.rs}`, `commands.rs` ; Test : `#[cfg(test)]` de
`scan.rs`, `folder.rs`, `tests/organisation.rs`.

**Interfaces :**
- Consumes : `add::add` (déjà `pub(crate)`, rend `Created.already_known`), `path_key` (résout les liens symboliques), `Db::{groups, workspace_upsert, in_transaction}`,
  `Projects::changed`, `add::add_path` (app, rendu `pub(super)`), `prompt_for_paths`.
- Produces :
  - `project.proto` : `ScanFolder { path=1, dry_run=2, as_group=3 }` ; `FolderScan { repeated string repos=1,
    truncated=2, group_id=3, repeated string added=4, repeated string warnings=5 }` ; `daemon.proto` :
    `ScanFolder scan_folder = 45`, `FolderScan folder_scan = 22`.
  - `scan.rs` : `pub(crate) struct Found { pub repos: Vec<PathBuf>, pub truncated: bool }` ;
    `pub(crate) fn walk(root: &Path) -> Found` : `ignore::WalkBuilder` avec `max_depth(Some(3))`,
    `follow_links(false)`, `hidden(false)`, `git_ignore(true)`, `require_git(false)`, `git_global(false)`,
    `git_exclude(false)`, `parents(false)`, tri par nom ; `filter_entry` écarte les dossiers `node_modules .next dist
    build .cache vendor __pycache__ .turbo .parcel-cache`, les dossiers VCS `.git .svn .hg .jj .sl .repo CVS`, tout
    dossier commençant par `.` sous la racine ; un dossier qui contient `.git` (dossier **ou** fichier) est relevé
    et non parcouru ; arrêt à **100** dépôts avec `truncated`. La racine elle-même dépôt : `repos == [root]`.
    `ponytail:` parcours en profondeur trié là où Orca va en largeur ; la limite de 100 peut garder d'autres dépôts
    qu'Orca sur un très gros dossier.
  - `pub(crate) async fn scan_folder(projects: &Arc<Projects>, req: v1::ScanFolder) -> Result<v1::FolderScan,
    v1::Error>` : chemin vide ou relatif → `invalid_argument` ; absent ou pas un dossier → `not_found` ;
    `dry_run` → `repos` (chaînes du chemin), `truncated` ; sinon `add::add(projects, repo, false)` **par dépôt,
    hors transaction** (il fait sa git puis sa propre transaction ; `external_visibility "hide"`) : nouveau → `added`,
    `already_known` → laissé tel quel, refus → `warnings` sans arrêter. `as_group` : groupe repris si un groupe a `created_from == "folder-scan"` et `path_key(path)` égal,
    sinon créé (`name` = nom du dossier, `path`, `created_from "folder-scan"`, à la racine) ; projets **ajoutés**
    rangés dedans ; espace dossier racine (`kind "folder"`, `group_id`, `path` = racine, comme l'import Orca) créé
    s'il n'existe pas vivant, le tout dans **une** transaction après les ajouts, suivie d'un `changed()` (chaque
    ajout a déjà publié le sien).
  - `server.rs` : bras `Request::ScanFolder` → `scan::scan_folder`, `mutates()` étendu.
  - `client.rs` : `pub async fn scan_folder(&self, req: v1::ScanFolder) -> Result<v1::FolderScan, ClientError>`.
  - `folder.rs` (app) : commande `AddFolder` « Ajouter un dossier… » : sélecteur de dossier → aperçu à blanc → dépôt
    unique égal à la racine : `add::add_path` (ajout ordinaire) ; aucun dépôt : toast « Aucun dépôt git trouvé » avec
    action « Ajouter comme dossier » ; sinon dialogue « Ajouter <dossier> » : « N dépôts trouvés » (liste des 10
    premiers chemins relatifs, « et N autres »), « Limite de 100 dépôts atteinte » si `truncated`, boutons « Projets
    séparés », « Groupe adossé au dossier » (défaut), « Annuler » → `scan_folder { dry_run: false, as_group }` →
    toast « N projets ajoutés » (+ avertissements). `RescanFolder` « Réanalyser le dossier » (cible : en-tête de
    groupe dont `created_from == "folder-scan"`, entrée ajoutée à `org::group_items` pour ces groupes seulement) →
    même requête avec le chemin du groupe et `as_group: true`.

- [ ] **Step 1 : tests rouges**
  - `scan.rs` (dossiers temporaires, dépôts par `git init`) : `finds_repos_to_depth_three` (`a`, `x/b`, `x/y/c`
    trouvés, `x/y/z/d` non) ; `skips_vendor_vcs_and_dot_dirs` (dépôts sous `node_modules/`, `.cache/`, `.hidden/`
    absents) ; `respects_gitignore_without_git_root` (racine non git, `.gitignore` « ignored/ » → `ignored/r` absent) ;
    `does_not_descend_into_repo` (`a/sub` dépôt imbriqué dans `a` absent) ; `git_file_marks_a_repo` (`.git` fichier
    `gitdir: …` relevé) ; `caps_at_one_hundred` (101 dépôts → 100, `truncated`) ; `#[cfg(unix)]`
    `symlinks_not_followed` (lien vers un dépôt hors racine absent) ; `root_repo_is_alone` (racine dépôt → `[root]`).
  - `tests/organisation.rs` (démon réel, `Home`) : `scan_as_group_adds_projects_and_root_space` (3 dépôts → 3 projets
    dans un groupe `folder-scan`, un espace `folder` au chemin racine) ; `rescan_reuses_group_by_path_key`
    (Review Focus 3 : second appel avec `<racine>/` puis par un lien symbolique `#[cfg(unix)]` → même `group_id`,
    `added` vide, un seul groupe, un seul espace racine, nouveau dépôt ajouté au groupe existant) ;
    `known_project_left_alone` (projet déjà rangé ailleurs : ni déplacé ni dupliqué) ;
    `scan_refused_during_shutdown` (arrêt en cours → code `db`).
  - `folder.rs` : `summary_text` (pure : 12 dépôts, `truncated` → « 12 dépôts trouvés », 10 lignes, « et 2 autres »,
    « Limite de 100 dépôts atteinte ») ; `#[cfg(all(test, unix))]` `add_folder_end_to_end` (réponse de dossier
    simulée par `simulate_path_prompt_response`, « Groupe adossé au dossier » → en-tête du groupe peint, projets
    dessous).
  - `commands.rs` : `assert_eq!(projets, 32)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « parcours de dossier : projets séparés ou groupe adossé, réanalyse ».

---

### Task 3 : statuts

**Files :** Create `crates/nyris-app/src/sidebar/statuses.rs` ; Modify `sidebar/{model.rs,menu.rs,org.rs,mod.rs}`,
`shell.rs` (une ligne), `commands.rs` ; Test : `#[cfg(test)]` de `statuses.rs`, `plan.rs` (scénario), `view.rs`.

**Interfaces :**
- Consumes : `Settings::root_value`, `settings::{load, warnings_toast, SettingsPath}`, `state::{Status,
  default_statuses}`, `picker::open_picker`, `Connection::workspace_update`.
- Produces :
  - `statuses.rs` : `pub(crate) fn configured(settings: &Settings) -> (Option<Vec<Status>>, Vec<String>)` lit
    `workspaces.statuses` (`[{ "id", "label", "color" }]`) : entrée gardée si `id` et `label` non vides, `id`
    unique, `color` `#rrggbb` ; chaque refus → avertissement « workspaces.statuses[i] ignoré : <raison> » ; clé
    absente → `(None, [])` ; liste vide après tri → `None` + « workspaces.statuses vide : statuts par défaut ».
    `pub(crate) fn load(model: &Entity<ProjectsModel>, cx: &mut App)` relit `settings.json` par `SettingsPath`
    (absent : rien), pose `set_statuses`, montre les avertissements par `warnings_toast`. Appelé au montage de la
    coquille et à chaque ouverture du sélecteur de statut (« relu à l'ouverture du menu », spec §5.11).
  - `model.rs` : `statuses: Option<Vec<Status>>`, `pub fn set_statuses(&mut self, statuses: Option<Vec<Status>>,
    cx)` (notifie), et dans `state()` : la liste réglée remplace `state.statuses`. **Préséance** : `settings.json` >
    `ui.sidebar` `statuses` > statuts d'Orca > défauts (`todo` « À faire » `#8a9099`, `in-progress` « En cours »
    `#c8b26a`, `in-review` « En revue » `#7fae8a`, `completed` « Terminé » `#a8968c`).
  - `org::Item::Status` « Statut… » dans `workspace_items` ; commande `SetWorkspaceStatus` « Changer le statut de
    l'espace… » → `open_picker` « Statut » : un `PickItem` par statut (● coloré par `status_color`, `checked` sur le
    statut courant, aucun si inconnu) → `WorkspaceUpdate.status`.
  - Les en-têtes `status:<id>`, la ligne 2 et le sélecteur lisent la même liste (`SidebarState.statuses`).

- [ ] **Step 1 : tests rouges**
  - `statuses.rs` : `settings_statuses_parsed` (deux entrées → deux `Status` exacts) ;
    `invalid_entries_dropped_with_warning` (id en double, `color: "red"`, label vide → 1 gardée, 3 avertissements) ;
    `empty_list_keeps_defaults` (`[]` → `None`, 1 avertissement) ; `absent_key_is_silent`.
  - `model.rs` : `settings_statuses_win_over_ui_sidebar_and_orca` (document avec `statuses` et
    `orca.workspaceStatuses`, réglage posé → `state().statuses` = réglage ; `set_statuses(None)` → document).
  - `plan.rs` : scénario `status-override` (regroupé par statut ; statuts `doing` « Doing », `done` « Done » ; `w2`
    garde `in-review`, `api-y` `in-progress`) : `HEADER status:doing "Doing" 12`, `HEADER status:done "Done" 0`, jump
    `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w2 6=w10 7=api 8=api-y 9=ext` (rang 1000 départagé par libellé, puis les
    non rangés par libellé) ; `removed_status_counts_as_first` (`w2` et `api-y` sous `status:doing`, deux en-têtes
    seulement, aucun `status:in-review`).
  - `view.rs` : `picker_rereads_settings` (`settings.json` temporaire réécrit après le montage, sélecteur ouvert →
    nouveaux libellés) ; `#[cfg(all(test, unix))]` `status_picker_sets_status` (« En revue » choisi → `status ==
    "in-review"` relu du démon).
  - `commands.rs` : `assert_eq!(projets, 33)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « statuts : réglables dans settings.json, sélecteur, préséance ».

---

### Task 4 : détails de l'espace

**Files :** Create `crates/nyris-app/src/sidebar/details.rs` ; Modify `sidebar/{org.rs,mod.rs}`, `commands.rs` ;
Test : `#[cfg(test)]` de `details.rs`.

**Interfaces :**
- Consumes : `Connection::workspace_update`, `window.show_character_palette()`, `cx.open_url`.
- Produces :
  - `pub(crate) fn parse_links(text: &str) -> Vec<String>` : une ligne par lien, espaces retirés, lignes vides
    écartées, doublons retirés (premier gardé), texte brut gardé (aucun état, aucune requête réseau).
  - `pub(crate) fn request(ws: &v1::Workspace, name: &str, note: &str, links: &str) -> v1::WorkspaceUpdate` : nom
    vide → `display_name: ""`, `display_name_pinned: false` (nom automatique) ; sinon le nom et `true` ; `comment`
    tel quel (espaces de fin retirés) ; `links` par `parse_links`. Seuls les champs changés sont posés.
  - Dialogue « Détails de l'espace » : « Nom affiché » (`Input` prérempli, aide « Le dossier garde son nom. »,
    bouton « Emoji… » → `show_character_palette` après focus du champ), « Note » (`Input` multiligne), « Liens »
    (multiligne, un par ligne ; sous le champ, chaque lien `http://` ou `https://` est un bouton « Ouvrir » →
    `open_url`), « Enregistrer » (⌘Entrée / ctrl-Entrée), « Annuler ». Commande `EditWorkspaceDetails` « Détails de
    l'espace… » ; `org::Item::Details` « Détails… » dans `workspace_items`.

- [ ] **Step 1 : tests rouges**
  - `details.rs` : `parse_links_trims_and_dedupes` (« a\n\n b \na » → `["a", "b"]`) ; `empty_name_returns_to_auto` ;
    `unchanged_fields_not_sent` (seule la note change → `display_name`, `links` à `None`/vides) ;
    `#[cfg(all(test, unix))]` `details_saved` (« 🚀 tâche », note, deux liens → instantané relu exact ; chemin du
    dossier inchangé sur disque).
  - `commands.rs` : `assert_eq!(projets, 34)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « détails de l'espace : nom affiché, note, liens ».

---

### Task 5 : lignée

**Files :** Create `crates/nyris-app/src/sidebar/lineage.rs` ; Modify `sidebar/plan.rs` (une ligne d'appel,
scénarios), `sidebar/view.rs` (`line2`, retrait, puce), `sidebar/{org.rs,mod.rs}`, `commands.rs` ; Test :
`#[cfg(test)]` de `lineage.rs`, `plan.rs`, `view.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `Plan::parent`, `Planner::workspaces`, `SidebarState.collapsed`, `picker::open_picker`,
  `Connection::workspace_update`.
- Produces :
  - `pub(crate) fn valid_parent<'a>(ws: &v1::Workspace, snap: &'a v1::ProjectSnapshot) -> Option<&'a
    v1::Workspace>` : `parent_id` non vide, parent présent, même `project_id`, `parent_instance_id` **non vide** et
    égal à `parent.instance_id`, aucune boucle (remontée avec ensemble visité, bornée au nombre d'espaces).
  - `pub(crate) fn children(ws, snap) -> usize` : espaces dont `valid_parent` est `ws`.
  - `pub(crate) fn nest<'a>(sorted: Vec<&'a v1::Workspace>, snap, collapsed: &BTreeSet<String>) -> Vec<(&'a
    v1::Workspace, usize)>` : liste déjà triée d'**une** section ; un enfant suit son parent (ordre du tri gardé entre
    frères), niveau +1 ; un enfant dont le parent n'est pas dans la section (épinglé ailleurs, autre statut, filtré)
    reste racine ; descendants omis si `children:<id>` est dans `collapsed`. Dans `Planner::workspaces`, la pose
    devient `Row::Workspace { id, depth: depth + level }` pour chaque paire (forme de `Row::Workspace` inchangée).
  - `pub(crate) fn level(plan: &Plan, index: usize) -> usize` : nombre d'ancêtres `Row::Workspace` par
    `Plan::parent`. Retrait de la carte : `indent(depth - level) + 18 px × level` (Orca, 18 px par niveau).
  - `line2` : « N ↳ » remplacé par la puce « 1 enfant » / « N enfants » (compte de `children`), cliquable : bascule
    `children:<id>` dans `ui.sidebar` `collapsed` ; `sidebar::ToggleCollapse` sur une carte qui a des enfants posés
    fait de même ; ← sur un enfant sélectionne son parent (`Plan::parent`).
  - `org::Item::{SetParent, RemoveParent}` « Définir le parent… » (toujours), « Retirer du parent » (si `parent_id`
    non vide) ; commandes `SetWorkspaceParent` « Définir le parent de l'espace… », `RemoveWorkspaceParent` « Retirer
    l'espace de son parent ». Candidats : espaces du même projet, ni lui, ni ses descendants, ni disparus →
    `WorkspaceUpdate.parent_id` ; retirer → `parent_id: ""`.
  - `shell.rs` `toggle_all_projects` n'efface que `group:`/`project:` : les clés `children:` restent (C9).

- [ ] **Step 1 : tests rouges**
  - `lineage.rs` : `valid_needs_matching_nonempty_instances` (deux `instance_id` vides → pas de lien) ;
    `other_project_parent_is_invalid` ; `lineage_cycle_and_stale_show_roots` (Review Focus 1 : `w10 ↔ Zeta` →
    `valid_parent` `None` pour les deux ; `parent_instance_id` ancien → `None` ; `nest` termine, niveaux 0).
  - `plan.rs` scénarios ajoutés (la `fixture()` ne change pas, les 17 goldens restent ; ids d'instance `i-<id>`
    posés par le scénario). Chaîne `jump` épinglée à la main = celle de `group-by-project`
    (`1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab`) sauf mention ; le bloc de dump est
    l'assertion :
    - `lineage` (`w10` enfant de `w2`, `Zeta` enfant de `w10`) : `  HEADER project:p-orca "orca" 5` puis
      `    WS w2`, `      WS w10`, `        WS Zeta`, `    WS gone gone`, `    WS orca` ;
    - `lineage-collapsed` (même lien, `children:w2` replié) : `    WS w2`, `    WS gone gone`, `    WS orca` (le
      compte de l'en-tête reste 5) ;
    - `lineage-pinned` (`feat-b` et `w10` enfants de `feat-a`, seul `w10` non épinglé) : `HEADER pinned "Épinglés" 3`,
      `  WS feat-a`, `    WS feat-b`, `  WS gitlab-mr` ; sous `project:p-orca`, `w10` reste au niveau de `w2` ;
    - `lineage-status` (regroupé par statut, `w10` enfant de `w2`, statuts différents) : dump et `jump` identiques à
      `group-by-status` (`1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w10 6=api 7=ext 8=gone 9=lab`).
    Goldens écrits par `NYRIS_UPDATE_GOLDENS=1` **après** que ces blocs passent, relus par `plan::golden`.
  - `view.rs` : `child_indent_is_18px_per_level` (bornes de `sidebar-row-ws:Zeta` − celles de `ws:w2` = 36 px) ;
    `chip_counts_children` (« 1 enfant » sur `w2`) ; `chip_click_collapses_children` ; `left_on_child_selects_parent`.
  - `shell.rs` : `toggle_all_keeps_children_keys`.
  - `view.rs` `#[cfg(all(test, unix))]` : `set_and_remove_parent` (deux worktrees synthétiques, « Définir le
    parent… » → `parent_instance_id == parent.instance_id` relu ; « Retirer du parent » → vide).
  - `commands.rs` : `assert_eq!(projets, 36)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « lignée : enfants sous leur parent, puce N enfants, définir le parent ».

---

### Task 6 : worktrees externes

**Files :** Create `crates/nyris-app/src/sidebar/external.rs` ; Modify `sidebar/plan.rs` (deux variantes de `Row`,
un appel, scénarios), `sidebar/state.rs` (`expanded`, `kept_hidden`), `sidebar/view.rs` (peinture des deux lignes),
`sidebar/{org.rs,mod.rs}`, `commands.rs` ; Test : `#[cfg(test)]` de `external.rs`, `plan.rs`, `view.rs`.

**Interfaces :**
- Consumes : `WorkspaceVisibility::HiddenExternal`, `Connection::project_update`, `update_doc`.
- Produces :
  - `state.rs` : `SidebarState.expanded: BTreeSet<String>` (clé `ui.sidebar` `expanded`) et `kept_hidden:
    BTreeSet<String>` (clé `keptHidden`, chemins).
  - `plan.rs` : `Row::HiddenWorktrees { project_id: String, count: usize, open: bool, depth: usize }` (clé
    `external:<id>`, profondeur des cartes du projet) et `Row::HiddenWorktree { id: String, depth: usize }` (clé
    `ext:<id>`, une de plus) ; `Row::depth()` lit ce champ ; `dump` : `EXTERNAL
    <project> <count>[ open]` / `EXTWS <id>`. Ligne posée en fin de section de projet, **regroupé par projet
    seulement**, section du projet dépliée, si le compte des espaces `HiddenExternal` du projet hors `kept_hidden` est
    > 0 ; ouverte si `external:<id>` est dans `expanded` (fermée par défaut). Ces lignes ne sont pas dans
    `workspaces()` : `jump` ne change pas.
  - `external.rs` : `pub(crate) fn rows(snap, project_id, state, depth) -> Vec<Row>` (appelé par le planificateur) ;
    `pub(crate) fn show(project: &v1::Project, path: &str) -> v1::ProjectUpdate` (`shown_external_paths` = actuels +
    `path`, sans doublon) ;
    `pub(crate) fn keep_hidden(doc: &mut SidebarDoc, path)` ; `pub(crate) fn all_hidden(snap) -> Vec<PickItem>`
    (« <projet> › <branche ou dossier> », chemin en détail, gardés masqués compris).
  - Peinture : « N worktrees masqués » (Entrée ou clic : ouvre/ferme) ; ligne de worktree : nom, boutons « Afficher »
    et « Garder masqué » ; Entrée = « Afficher » ; `shift-f10` → menu des deux.
  - Commandes : `ShowHiddenWorktrees` « Afficher les worktrees masqués… » (sélecteur filtrable sur `all_hidden` →
    « Afficher ») ; `ToggleExternalWorktrees` « Afficher ou masquer les worktrees externes du projet »
    (`external_visibility` `show` ↔ `hide`) ; `org::Item::ToggleExternal` dans `project_items` (« Afficher les
    worktrees externes » / « Masquer les worktrees externes » selon l'état).
  - Défauts inchangés et seulement vérifiés : projet ajouté `hide` (`add.rs`), projet importé : valeur d'Orca
    (`orca_import::external_visibility`).

- [ ] **Step 1 : tests rouges**
  - `plan.rs` scénarios (`jump` de chacun = celui de `group-by-project` :
    `1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab`) : `external` (dump de
    `group-by-project` plus la ligne `    EXTERNAL p-orca 1` après `    WS Zeta`) ; `external-open` (`expanded` ∋
    `external:p-orca` → `    EXTERNAL p-orca 1 open` puis `      EXTWS ext-hidden`) ; `external-kept` (`keptHidden` ∋
    `/r/ext-hidden` → dump identique à `group-by-project`) ; `external_line_only_by_project` (regroupé par statut →
    aucune ligne `EXTERNAL`) ; `external_hidden_when_project_collapsed` (`project:p-orca` replié → aucune).
  - `external.rs` : `show_appends_path` ; `keep_hidden_is_idempotent` ; `all_hidden_includes_kept`.
  - `view.rs` `#[cfg(all(test, unix))]` : `show_external_worktree` (dépôt synthétique + `git worktree add` hors Nyris
    → « 1 worktree masqué » peint ; « Afficher » → carte présente, ligne absente) ; `keep_hidden_removes_line`
    (`keptHidden` écrit, ligne absente, worktree toujours dans le sélecteur).
  - `commands.rs` : `assert_eq!(projets, 38)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « worktrees externes : ligne N masqués, afficher ou garder masqué ».

---

### Task 7 : veille

**Files :** Create `crates/nyris-app/src/sidebar/sleep.rs` ; Modify `sidebar/{org.rs,mod.rs}`, `commands.rs` ; Test :
`#[cfg(test)]` de `sleep.rs`.

**Interfaces :**
- Consumes : `Connection::{terminal_list, terminal_kill}`, `menu::{confirm, terminals_closed}`,
  `ProjectsModel::active`.
- Produces :
  - `pub(crate) fn can_sleep(ws: &v1::Workspace, shown: &str) -> Result<(), &'static str>` : `live_terminals == 0` →
    `Err("Aucun terminal ouvert dans cet espace")` ; `ws.id == shown` → `Err("L'espace affiché ne se met pas en
    veille")` ; sinon `Ok`.
  - `org::Item::Sleep` « Mettre en veille… » dans `workspace_items` seulement si `can_sleep` est `Ok` ; commande
    `SleepWorkspace` « Mettre l'espace en veille… » (refus : toast du texte d'`Err`).
  - Effet : `confirm` « Mettre <nom> en veille ? » + `terminals_closed(n)` → `terminal_list`, puis `terminal_kill`
    de chaque terminal vivant dont `workspace_id` est l'espace ; refus d'un kill : toast `error_text`, les autres
    continuent. L'espace reste dans la barre (point « en veille ») ; l'afficher plus tard montre son état vide
    (disposition `ws:<id>` accordée à une liste sans terminal, comme un espace dont on a fermé tous les panneaux) ;
    ⌘T y ouvre un terminal.
  - Filtre « Masquer les espaces en veille » / « Sauf la branche par défaut » : déjà dans le planificateur (J3b) ;
    interface en tâche 9.

- [ ] **Step 1 : tests rouges**
  - `sleep.rs` : `shown_space_refused` ; `no_terminal_refused` ; `menu_offers_sleep_only_when_allowed` (fixture :
    `feat-a` oui quand `w2` est affiché, `w2` non, `Zeta` non).
  - `#[cfg(all(test, unix))]` `sleep_closes_space_terminals` (deux terminaux dans un espace non affiché, un dans un
    autre → confirmation → `terminal_list` ne garde que l'autre ; `live_terminals == 0` relu) ;
    `slept_space_reopens_empty` (l'espace mis en veille, affiché ensuite → `Workspace::is_empty()`, aucun panneau
    mort ; `NewTerminal` → un panneau).
  - `commands.rs` : `assert_eq!(projets, 39)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « veille : Mettre en veille ferme les terminaux de l'espace ».

---

### Task 8 : icônes et couleurs

**Files :** Create `crates/nyris-app/src/sidebar/icon.rs` ; Modify `crates/nyris-app/Cargo.toml` (`base64`),
`sidebar/card.rs` (deux variantes de `Mark`), `sidebar/view.rs` (marque lue par `icon::marks`, peinture image et
icône), `sidebar/{org.rs,mod.rs}`, `commands.rs` ; Test : `#[cfg(test)]` de `icon.rs`, `view.rs`.

**Interfaces :**
- Consumes : `card::{mark, BADGES}`, `gpui::{Image, ImageFormat::{Png, Webp}}`, `gpui_kit::IconName`, `NyrisAssets`,
  `prompt_for_paths`, `Connection::project_update`.
- Produces :
  - `card.rs` : `Mark::Icon(IconName)`, `Mark::Image(Arc<gpui::Image>)` ajoutées.
  - `pub(crate) fn monogram(name: &str, taken: &HashSet<String>) -> String` (Orca `suggestRepoMonogram`) : mots
    coupés aux changements casse/chiffre et aux séparateurs, mots vides `the a an of and js ts jsx tsx py rb rs io
    com org net dev git` écartés (sauf s'il ne reste qu'eux) ; candidats dans l'ordre : initiale + initiale de chaque
    mot suivant, deux premières lettres, initiale + chaque consonne, initiale + chaque lettre, deux premières
    lettres des mots suivants, initiale seule ; premier libre, sinon le premier ; aucun mot → « ? ».
  - `pub(crate) fn marks(snap) -> HashMap<String, Mark>` : projets triés par `created_at` puis `id` ; lettres
    choisies (`letters`) réservées d'abord ; un projet sans icône reçoit `monogram` unique ; emoji, lettres, icône du
    jeu (`{"type":"lucide","name":…}` dont le nom est dans `ICONS`), image `data:` décodée. Image `https:` ou icône
    inconnue → lettres. `ponytail:` images redécodées à chaque instantané nouveau ; cache par `(id, icon_json)`.
  - `pub(crate) const ICONS: [(&str, IconName); 16]` : noms lucide pris dans `gpui_kit::IconName`, chacun servi par
    `NyrisAssets` (vérifié par test).
  - `pub(crate) fn image_icon(bytes: &[u8]) -> Result<String, &'static str>` : > 256 Kio → « Image trop lourde
    (256 Kio au plus) » ; octets magiques PNG `89 50 4E 47 0D 0A 1A 0A` ou WebP `RIFF????WEBP`, sinon « Format non
    pris en charge (PNG ou WebP) » ; rend `{"type":"image","src":"data:image/png;base64,…","source":"upload"}`.
  - `pub(crate) fn detect(root: &Path) -> Option<String>` (local, aucun réseau) : premier fichier valide parmi
    `favicon.png favicon.webp public/favicon.png public/favicon.webp app/icon.png app/icon.webp src/app/icon.png
    src/app/icon.webp static/favicon.png`, puis le `href` d'un `<link rel="…icon…">` de `index.html` ou
    `public/index.html` (chemin relatif résolu dans la racine, `..` qui en sort et URL absolue refusés) ; même
    contrôle que `image_icon`, `"source":"file"`. `ponytail:` dans l'app ; J11 (hôtes distants) la passe au démon.
  - Dialogue « Icône et couleur » (commande `ChangeProjectIcon` « Changer l'icône du projet… », `org::Item::Icon`
    « Icône et couleur… » dans `project_items`) : « Emoji » (champ + « Emoji… » → palette système), « Lettres »
    (une ou deux), grille des 16 icônes, « Choisir une image… » (PNG ou WebP), « Icône détectée » si `detect` trouve,
    « Par défaut » (`icon_json: ""`) ; « Couleur » : les 8 pastilles `BADGES` + « Automatique » →
    `ProjectUpdate.badge_color`.

- [ ] **Step 1 : tests rouges**
  - `icon.rs` : `monogram_rules` (« orca » → « OR » ; « orca » avec « OR » pris → « OC » ; « my-app » → « MA » ;
    « dev » → « DE » ; « 日本 » → « 日 » ; « --- » → « ? ») ; `marks_unique_oldest_first` (« orca », « orchard »
    créés dans cet ordre → « OR », « OC » ; un projet plus récent ne relabellise pas un ancien) ;
    `letters_icon_reserved` ; `image_icon_checks_size_and_magic` (256 Kio + 1 refusé ; GIF refusé ; PNG minimal
    accepté, préfixe `data:image/png;base64,`) ; `detect_prefers_listed_order` (`public/favicon.png` et `index.html`
    → le premier) ; `detect_rejects_escaping_href` (`href="../x.png"` → `None`) ; `icons_are_served`.
  - `view.rs` : `image_mark_painted` (projet à icône `data:` PNG → élément image dans `sidebar-row-project:<id>`).
  - `commands.rs` : `assert_eq!(projets, 40)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « icônes et couleurs : lettres uniques, emoji, jeu Nyris, image, détection locale ».

---

### Task 9 : filtres complets

**Files :** Create `crates/nyris-app/src/sidebar/filters.rs` ; Modify `sidebar/view.rs` (bouton à côté de ⋯),
`sidebar/{org.rs,mod.rs}`, `commands.rs` ; Test : `#[cfg(test)]` de `filters.rs`, `view.rs`.

**Interfaces :**
- Consumes : `state::Filters`, `update_doc`, popover d'options (`options.rs`, même forme).
- Produces :
  - `pub(crate) fn active_count(f: &Filters) -> usize` : un par filtre actif (`projects` non vide compte **un**,
    `hide_sleeping`, `hide_default_branch`, `hide_detached`) ; `except_default_branch` ne compte pas.
  - Bouton `sidebar-filter` (a11y « Filtres », « Filtres (N) » si N > 0, pastille du nombre) ; popover : « Projets »
    (une case par projet visible, choix multiple), « Masquer les espaces en veille » (défaut non) et dessous « Sauf la
    branche par défaut » (défaut oui, grisée si la première est décochée), « Masquer la branche par défaut »,
    « Masquer les HEAD détachées », « Effacer les filtres » ; chaque case écrit `filters` par `update_doc`.
  - Commandes : `EditFilters` « Filtrer la barre… » (ouvre le popover, focus dedans), `ClearFilters` « Effacer les
    filtres » (même effet que le bouton de l'état vide).

- [ ] **Step 1 : tests rouges**
  - `filters.rs` : `count_projects_once` (deux projets + veille → 2) ; `except_default_branch_not_counted`.
  - `view.rs` : `filter_button_shows_count` (deux filtres → a11y « Filtres (2) ») ; `project_checkbox_writes_doc`
    (case `p-api` → `filters.projects == ["p-api"]`) ; `except_default_disabled_without_sleeping` ;
    `clear_filters_resets_all` ; `active_space_survives_new_filters` (espace affiché filtré par « HEAD détachée »
    reste peint).
  - `commands.rs` : `assert_eq!(projets, 42)`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « filtres : bouton avec compte, projets, veille, branche, HEAD détachée ».

---

### Task 10 : glisser-déposer et Alt-↑/↓

**Files :** Create `crates/nyris-app/src/sidebar/drag.rs` ; Modify `proto/nyris/v1/{project.proto,daemon.proto}`,
`crates/nyris-daemon/src/{server.rs,projects/mutate.rs}`, `crates/nyris-runtime/src/client.rs`,
`sidebar/{view.rs,nav.rs,mod.rs}`, `keymap/defaults.rs`, `shell.rs` (un bras) ; Test : `#[cfg(test)]` de `drag.rs`,
`mutate.rs`, `view.rs`, `shell.rs`, `keymap/defaults.rs`, `tests/organisation.rs`.

**Interfaces :**
- Consumes : `Plan::{parent, rows}`, `lineage::{valid_parent, level}`, `state::{SortBy, ProjectOrder}`, gpui
  `on_drag`, `on_drag_move`, `drag_over`, `on_drop`, `ScrollHandle::{offset, set_offset}`.
- Produces :
  - `project.proto` : `Rank { kind=1 ("workspace"|"project"|"group"), id=2, double value=3 }`, `RankUpdate {
    repeated Rank ranks=1 }` ; `daemon.proto` : `RankUpdate rank_update = 46` (réponse `Ok`).
  - `mutate.rs` : `pub(crate) fn rank_update(&self, req: v1::RankUpdate) -> Result<(), v1::Error>` : une
    transaction ; genre inconnu ou valeur non finie → `invalid_argument` ; id absent → `unknown_workspace` /
    `unknown_project` / `unknown_group` et **rien n'est écrit** ; pose `manual_order`, `group_rank` ou `rank` ; un
    seul `changed()`. Bras `dispatch`, entrée `mutates()` ; `client.rs` : `pub async fn rank_update(&self, ranks:
    Vec<v1::Rank>) -> Result<(), ClientError>`.
  - `drag.rs` :
    - `pub(crate) enum Zone { Before, Nest, After }` ; `pub(crate) fn zone(y: f32, height: f32) -> Zone` (gouttière
      `min(0.2 × height, 8 px)` en haut et en bas, milieu = `Nest`).
    - `pub(crate) enum Dragged { Workspace(String), Project(String), Group(String) }` (charge du glisser, fantôme =
      libellé de la ligne).
    - `pub(crate) enum DropEffect { Ranks { ranks: Vec<v1::Rank>, switch: Option<Switch> }, Pin(String),
      Status { workspace_id: String, status: String }, Parent { workspace_id: String, parent_id: String },
      MoveProject { project_id: String, group_id: String, ranks: Vec<v1::Rank> }, MoveGroup { group_id: String,
      parent_group_id: String, ranks: Vec<v1::Rank> } }` ; `pub(crate) enum Switch { Sort(SortBy),
      Order(ProjectOrder) }` (le tri d'avant, pour « Revenir à »).
    - `pub(crate) fn resolve(plan: &Plan, snap, state, dragged: &Dragged, row: usize, zone: Zone, now: f64) ->
      Option<DropEffect>` : carte sur carte `Before`/`After` entre frères (même parent de plan, même niveau de
      lignée) → `Ranks` ; carte sur carte `Nest` du même projet, ni elle ni un descendant → `Parent` ; carte sur
      « Épinglés » non épinglée → `Pin` ; carte sur `status:<id>` → `Status` ; en-tête de projet ou de groupe avant
      ou après un frère de même niveau → `MoveProject`/`MoveGroup` avec le conteneur du frère ; au milieu d'un en-tête
      de groupe → dedans, en dernier ; groupe dans lui-même ou un descendant, tout autre cas → `None`.
    - `now` : millisecondes depuis l'époque Unix (unité d'Orca, les rangs importés et neufs partagent l'échelle).
    - `pub(crate) fn ranks_desc(siblings: &[(String, Option<f64>)], from: usize, to: usize, manual: bool, now: f64)
      -> Vec<(String, f64)>` (espaces, plus haut d'abord, Orca) : en haut `max(now, premier + 1000)` ; en bas `dernier
      − 1000` ; entre deux voisins rangés dont l'écart est > 1 : le milieu ; sinon (voisin sans rang, écart ≤ 1, ou
      tri non manuel) **tous** les frères dans le nouvel ordre visible à `now − i × 1000`.
      `pub(crate) fn ranks_asc(...)` (projets et groupes, plus petit d'abord) : en haut `premier − 1000`, en bas
      `dernier + 1000`, milieu, sinon `(i + 1) × 1000`.
    - `pub(crate) fn step(plan, snap, state, row: usize, delta: i32, now: f64) -> Option<DropEffect>` : déplace la
      carte ou l'en-tête (projet **ou groupe**) d'un rang parmi ses frères ; au bord → `None`.
    - `pub(crate) fn autoscroll(y: f32, height: f32) -> f32` : bande de 32 px en haut et en bas, jusqu'à 12 px par
      mouvement, 0 ailleurs. `ponytail:` le défilement n'avance qu'aux mouvements de souris ; une boucle de trames
      si l'immobilité au bord gêne.
    - `pub(crate) fn apply(shell, effect, window, cx)` : `Ranks` → `rank_update` puis, si `switch`,
      `update_doc` (`sortBy` ou `projectOrder` à `manual`) et toast « Tri passé en manuel » / « Ordre des projets
      passé en manuel » avec action « Revenir à <Récent|Nom|Projet> » pendant **8 s** (remet seulement la clé) ;
      `Pin` → `WorkspaceUpdate.pinned` ; `Status`, `Parent` → `WorkspaceUpdate` ; `MoveProject`/`MoveGroup` →
      `ProjectUpdate`/`GroupUpdate` puis `rank_update`.
  - `view.rs` : `SidebarEvent::Drop(DropEffect)` ; `card()` et les en-têtes reçoivent `on_drag(Dragged)`,
    `on_drag_move` (pose `drop_hint: Option<(usize, Zone)>` d'après `resolve`, appelle `autoscroll` sur
    `ScrollHandle`), `on_drop` (émet l'effet résolu, efface l'indice) ; ligne d'insertion de 2 px `ring` (Before /
    After) ou contour `ring` (Nest), rien si `resolve` rend `None`.
  - `nav.rs` : `MoveUp`, `MoveDown` ajoutées à `actions!(sidebar, …)` ; gestionnaires dans la liste : `step(±1)` →
    émet `Drop`. `keymap/defaults.rs` : `alt-up` → `sidebar::MoveUp`, `alt-down` → `sidebar::MoveDown` (contexte
    `Sidebar`), `NoAction` pour les deux dans `SidebarEdit` et `SidebarMenu` ; lignes `SPEC`.
  - `shell.rs` : bras `SidebarEvent::Drop(e) => drag::apply(shell, e, window, cx)`.

- [ ] **Step 1 : tests rouges**
  - `drag.rs` : `zone_gutters` (h 44 : y 7.9 → `Before`, 8.1 → `Nest`, 36.1 → `After` ; h 28 : 5.5 → `Before`,
    5.7 → `Nest`) ; `midpoint_insert` (rangs 3000, 2000, 1000 ; le dernier entre les deux premiers → un seul rang
    2500) ; `top_uses_now` (`now` 10 000, premier 3000 → 10 000) ; `bottom_minus_stride` (dernier 1000 → 0) ;
    `unranked_materialises` (3000, aucun, 1000 → trois rangs `now − i × 1000` dans le nouvel ordre) ;
    `tight_gap_materialises` (2000 et 1999.5) ; `non_manual_materialises_visible_order` (tri récent : l'ordre visible
    fait foi, `switch == Some(Sort(Recent))`) ; `ranks_asc_mirror` ; `drop_on_self_descendant_or_foreign_is_none`
    (Review Focus 2 : sur elle-même, sur un enfant de lignée, au milieu d'une carte de `p-api` → `None`) ;
    `drop_on_pinned_header_pins` ; `drop_on_status_header_sets_status` ; `project_header_into_group` (`p-api` au
    milieu de `group:g-work` → `MoveProject { group_id: "g-work" }`, dernier rang) ; `group_into_own_descendant_is_none`
    (`g-work` dans `g-nested`) ; `step_at_edge_is_none` ; `step_moves_group_header` ; `autoscroll_edges` (y 0 →
    −12, y 16 → −6, milieu → 0).
  - `mutate.rs` : `rank_update_is_all_or_nothing` (un id inconnu → `unknown_workspace`, aucun rang changé) ;
    `rank_update_rejects_nan` ; `rank_update_sends_one_change` (`projects_in(dir)`, abonné au canal avant l'appel ;
    trois rangs ; après le retour, exactement un message par `try_recv`, puis vide) ; `tests/organisation.rs` :
    `rank_update_refused_during_shutdown` (`db`).
  - `view.rs` (harnais `S`, sans démon, plateforme de test) : `drag_card_between_cards_emits_ranks`
    (`simulate_mouse_down` au centre de `sidebar-row-ws:w10`, `simulate_mouse_move` bouton gauche tenu jusqu'à 3 px
    sous le haut de `sidebar-row-ws:w2`, `simulate_mouse_up` → un `SidebarEvent::Drop(Ranks)` où `w10` passe avant
    `w2`) ; `drag_card_onto_pinned_header_emits_pin` ; `drag_onto_self_emits_nothing` ; `drag_near_bottom_scrolls`
    (offset de `ScrollHandle` changé) ; `alt_down_emits_ranks` (`w2` sélectionné, `MoveDown` → effet) ;
    `alt_arrows_inert_in_rename_and_menu` (Review Focus 5 : F2 puis `alt-up` → aucun événement, champ toujours
    ouvert ; menu ouvert, `alt-down` → aucun événement).
  - `shell.rs` `#[cfg(all(test, unix))]` : `drop_switches_sort_and_offers_undo` (tri « Récent », effet appliqué →
    `sortBy == "manual"`, rangs relus ; action « Revenir à Récent » → `sortBy == "recent"`, rangs gardés).
  - `keymap/defaults.rs` : `defaults_cover_spec_table` avec `alt-up`/`alt-down` (`Sidebar`) ;
    `no_default_chord_shadows_a_single_key` vert.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « glisser-déposer et Alt-↑/↓ : rangs en une transaction, passage au tri manuel ».

---

### Task 11 : actions `sidebar::` dans l'éditeur des raccourcis, clôture

**Files :** Modify `commands.rs` (`sidebar_commands`), `crates/nyris-app/src/settings_window/keybindings.rs`
(`rows`), `docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : `#[cfg(test)]` de `keybindings.rs`, `commands.rs`.

**Interfaces :**
- Consumes : `nav.rs` (`actions!(sidebar, …)`, 13 actions avec `MoveUp`/`MoveDown`), `CommandInfo`, `rows(cx)`,
  `set_binding`, `keymap::conflicts`.
- Produces :
  - `pub fn sidebar_commands() -> Vec<CommandInfo>`, catégorie « Barre de gauche », **hors palette** (jamais dans
    `commands()`) : `SelectPrev` « Ligne précédente », `SelectNext` « Ligne suivante », `SelectFirst` « Première
    ligne », `SelectLast` « Dernière ligne », `SelectPageUp` « Page précédente », `SelectPageDown` « Page
    suivante », `Confirm` « Ouvrir la ligne », `CollapseOrParent` « Replier ou aller au parent », `ExpandOrChild`
    « Déplier ou aller au premier enfant », `ToggleCollapse` « Replier ou déplier », `OpenMenu` « Menu de la
    ligne », `MoveUp` « Monter l'élément », `MoveDown` « Descendre l'élément ».
  - `rows(cx)` parcourt `commands()` puis `sidebar_commands()` ; une ligne `sidebar::` sans liaison a le contexte
    `Some("Sidebar")` (jamais `None` : la relier écrirait une liaison globale).
  - `validate` : sur une ligne `sidebar::`, une frappe unique imprimable sans modificateur (Maj seule permise) est
    refusée : « Une touche seule taperait dans le champ de renommage : ajoutez un modificateur ». Les touches de
    liste (flèches, Début, Fin, Page, Entrée, Espace, F-touches) restent permises : `SidebarEdit`/`SidebarMenu` les
    neutralisent déjà.
  - `docs/features.md` : cochés l. 132 (parcours multi-dépôts), 133 (espaces dossier), 146 (lignée), 148
    (organisation de la barre), 149 (statuts et notes), 151 (veille), 155 (icônes de dépôt) ; l. 150 (Board) marquée
    abandonnée (spec §8). `THIRD_PARTY_NOTICES.md` : sous-section « Organisation de la barre (J3d) » dans la section
    Orca, une ligne par fichier source cité ci-dessus.

- [ ] **Step 1 : tests rouges**
  - `keybindings.rs` : `every_sidebar_action_has_a_row` (toute action enregistrée commençant par `sidebar::` a une
    ligne ; 13) ; `sidebar_rows_not_in_palette` (aucune dans `commands()`) ; `unbound_sidebar_row_uses_sidebar_context`
    (liaison de `SelectNext` retirée par `null`, ligne contexte `"Sidebar"`) ; `rebinding_sidebar_row_writes_context`
    (`ctrl-j` sur `SelectNext` → entrée `keybindings.json` avec `"context": "Sidebar"`) ;
    `sidebar_rebind_conflicts_in_context` (`alt-up` sur `SelectPrev` → conflit avec `MoveUp`) ;
    `sidebar_row_refuses_bare_printable_key` (`j` et `shift-j` refusés, `ctrl-j` et `pagedown` acceptés).
  - `commands.rs` : `assert_eq!(projets, 42)` inchangé ; `every_command_has_a_row` vert.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes, CI verte sur les trois OS.
- [ ] **Step 5 :** commit « éditeur des raccourcis : actions de la barre, clôture de J3d ».

---

## Décisions du planificateur (écarts à la spec)

1. **Une seule voie, ordre 1 → 11** au lieu des voies « démon (1, 2, 6, 7) / app (3–5, 8–10) » de §7 : J3a a déjà
   livré groupes, lignée et visibilité externe côté démon ; seuls le parcours (2) et les rangs (10) touchent le
   démon ; le plafond commun à J3c ne laisse qu'un agent lourd. Correspondance : tâche 1 = §7.1, 2 = §7.2, 3 = §7.4,
   4 = §7.5, 5 = §7.6, 6 = §7.7, 7 = §7.8, 8 = §7.9, 9 = §7.10, 10 = §7.3 (après ses cibles), 11 = report de J3b.
2. **Sélecteur « Statut… »** (et « Déplacer vers le groupe… », « Définir le parent… », « Afficher les worktrees
   masqués… ») au lieu d'un sous-menu « Statut › » : les statuts sont réglables, donc dynamiques ; un sélecteur
   filtrable sert le menu et la palette.
3. **« Garder masqué » dans `ui.sidebar` `keptHidden`** (chemins), pas de colonne `Checkout` ni de migration `0008` :
   c'est un état de vue qui ne change que le compte de la ligne, pas la visibilité.
4. **« Mettre en veille » sans requête démon** : `terminal_list` + `terminal_kill` ; refusé sur l'espace affiché
   (sinon la vue perdrait ses panneaux sous les yeux) et sans terminal vivant.
5. **Requête `RankUpdate` (46)** non prévue par la spec : la matérialisation d'Orca écrit tous les frères ; des
   `WorkspaceUpdate` successifs peindraient des ordres intermédiaires et laisseraient un ordre à moitié écrit en cas
   de refus.
6. **Aucune capacité nouvelle** : face à un démon J3b, `ScanFolder` et `RankUpdate` rendent `unknown_method`, déjà
   affiché « Démon trop ancien ».
7. **Préséance des statuts** : `settings.json` `workspaces.statuses` > `ui.sidebar` `statuses` > Orca > défauts ;
   liste invalide ou vide → défauts avec avertissement.
8. **Lignée par section** : un enfant ne se pose sous son parent que dans la même section (épinglés, statut, projet) ;
   ailleurs il est racine. Lien exigé : `instance_id` **non vides** et égaux (le « N ↳ » de J3b acceptait deux vides).
   « N enfants » remplace « N ↳ ». Repli `children:<id>` dans `ui.sidebar`.
9. **Ligne « N worktrees masqués » seulement en regroupement par projet** ; ouverte par la clé `ui.sidebar`
   `expanded` (fermée par défaut, contrairement à « Projets masqués »).
10. **Icônes dans l'app** (détection locale, décodage `data:`) ; J11 déplace la détection au démon pour les hôtes
    distants. Jeu Nyris = 16 `IconName` de gpui-kit, stockés `{"type":"lucide"}` comme Orca ; un nom lucide hors du jeu
    se peint en lettres.
11. **Parcours en profondeur trié** (Orca : en largeur) ; profondeur 3 = dépôts jusqu'à trois niveaux sous la racine.
    Racine elle-même dépôt : ajout ordinaire.
12. **Alt-↑/↓ aussi sur un en-tête de groupe** (la spec dit espace ou projet) : groupes et projets partagent l'ordre
    de la racine. En tri non manuel, l'ordre visible est matérialisé (Orca).
13. **Compte du bouton de filtre** : le filtre de projets compte un, quel que soit le nombre de projets cochés.
14. **« Ajouter un dossier… » hors du menu ⊕** jusqu'à la fusion (J3c possède ce menu, tâche 12) : palette d'ici là.
15. **Éditeur des raccourcis** : catégorie « Barre de gauche », hors palette ; ligne non liée en contexte `Sidebar`.
16. **Parent à la création** : porté par le dialogue de J3c (`WorkspaceCreate.parent_id`) ; J3d ne fait que « Définir
    le parent… » et « Retirer du parent ».

## Reports

| Report | Sort |
|---|---|
| Éditeur des statuts dans les réglages | J14 (spec §8) ; d'ici là `settings.json` |
| Favicon distant, avatar GitHub | J5 (spec §8) |
| Inférence de la lignée | J10 (spec §8) |
| Board | abandonné (spec §8) |
| Détection d'icône côté démon (hôtes distants) | J11 |
| Défilement automatique sans mouvement de souris | si l'usage le demande (note `ponytail:`) |

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J3 vérifications manuelles (à faire) ». Sur son Mac, AZERTY, `NYRIS_HOME`
temporaire, VoiceOver pour une passe.

- Groupes : créer, renommer, imbriquer sur trois niveaux, supprimer (projets remontés), replier ; « Nouveau groupe
  depuis le projet ».
- « Ajouter un dossier… » sur un dossier de quelques dépôts : « Projets séparés », puis « Groupe adossé au dossier » ;
  « Réanalyser le dossier » après un `git init` de plus ; dossier avec `node_modules` lourd (temps raisonnable).
- Glisser une carte entre deux cartes, sur « Épinglés », sur un en-tête de statut, sur une autre carte (parent) ;
  glisser un projet dans un groupe ; défilement près des bords ; trackpad et souris.
- Alt-↑/↓ (Option-flèches sur AZERTY) en tri « Récent » : toast « Tri passé en manuel », « Revenir à Récent » dans les
  8 s ; Option-flèche dans le champ de renommage ne bouge pas la carte.
- Statuts : `workspaces.statuses` modifié pendant que Nyris tourne, sélecteur rouvert ; statut supprimé.
- Détails : emoji par « Emoji… » (palette macOS), note, liens ouverts dans le navigateur.
- Lignée : enfants sous leur parent, retrait de 18 px, « N enfants » replié, ← vers le parent.
- Worktree créé hors Nyris (`git worktree add`) : ligne « 1 worktree masqué », « Afficher », « Garder masqué ».
- « Mettre en veille… » sur un espace à deux terminaux ; filtre « Masquer les espaces en veille ».
- Icônes : image PNG et WebP, icône détectée d'un projet web, lettres uniques sur deux projets proches, les 8
  couleurs en clair et en sombre.
- Filtres : bouton « Filtres (N) », cases, « Effacer les filtres ».
- Réglages › Raccourcis : catégorie « Barre de gauche », relier « Ligne suivante » à ctrl-j, essayer dans la barre.
