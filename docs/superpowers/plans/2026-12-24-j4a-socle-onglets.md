# J4a — Socle des onglets : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J4 compte quatre plans, **J4a → (J4b ∥ J4d) → J4c** (spec §7). **J4a** (ce plan, 12 tâches) donne une
barre d'onglets par espace, restaurée après un redémarrage, sur une seule fenêtre : format de disposition v2, garde
du démon contre les vieux clients, liaison au démon unique (`Link`), un écrivain par document (`SpaceDoc`), barre
d'onglets, titres, non-lu, stationnement des onglets cachés, raccourcis. J4a démarre **après la fusion de J3c et de
J3d** sur `j3-projets` ; il est écrit contre `6f611a9` : chaque implémenteur relit les fichiers partagés avant de
les toucher (section « Merge notes »).

**Goal :** ⌘T ouvre un onglet, ⌘W ferme le panneau puis l'onglet, Ctrl-1–9 et ⌘⇧[ ] naviguent (AZERTY compris) ;
onglets, splits, onglet et panneau actifs reviennent après ⌘Q, `nyris daemon stop`, `kill -9` du démon ou un
redémarrage simulé ; une app J3 face à un démon J4 n'efface jamais les onglets, une app J4 face à un démon J3 non
plus.

**Architecture :** le document `main` / `ws:<id>` devient `{"v":2,"tabs":[…],"active","mru"}` (un arbre nu est lu
comme un onglet). Tout le format vit dans `nyris-runtime::tabs` (fonctions pures, partagées app et CLI). Le démon
reste aveugle aux dispositions : il ne lit que la version de la racine pour refuser `layout_too_new` aux clients de
niveau 1. Dans l'app, une entité globale `Link` porte la connexion, la reconnexion, `ProjectsModel` et le registre
des `SpaceDoc` ; chaque `SpaceDoc` est le seul écrivain de son document (mécanique d'écriture de `Workspace`
déplacée) ; la `TabArea` (ex-`Workspace`) ne garde que les vues des onglets montrés ou chauds.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, `serde_json`, gpui `=0.3.0`, gpui-kit `1.0.0`
(`gpui_kit::component::tab::{TabBar, Tab}`, `hover_card::HoverCard`, `resizable`). **Aucune dépendance nouvelle.**
Seul changement de manifeste : le bloc `[target.'cfg(windows)'.dependencies] windows-sys` du démon (posé par J3c
pour les Job Objects) gagne les features `Win32_System_ProcessStatus` et `Win32_System_Threading` (tâche 5) ; aucun
crate nouveau dans `Cargo.lock`.

**Spec :** `docs/superpowers/specs/2026-12-24-j4-onglets-splits-fenetres-design.md` (révision `35fa28d`) : §3 en
entier, §5.2 (format v2, `reconcile` v2, CLI), §5.3, §5.4, §5.5, §5.6 (sans les entrées de menu J4b/J4c ni les vues
typées), §5.9 (couleurs), §5.10 (régions, lignes J4a de la table, AZERTY, commandes « Onglets »), §5.12 (budgets
mesurés en J4a), §5.14 (rôles de la barre), §5.15 (une fenêtre), §6, §7 « J4a », §9 décisions 1, 3, 4, 5, 7, 8, 9,
14, 17–20, 22. Plans modèles : `2026-12-22-j3c-worktrees-scripts.md`, `2026-12-22-j3d-organisation.md`.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local (chemin donné au dispatch). Utiles :
`src/shared/workspace-layout/tab-groups/tab-order.ts` (`insertTabIdIntoOrder`, `partitionPinnedTabOrder`),
`tab-width-rules.ts`, `tab-title-resolution.ts:104-121`, `TabHoverCard.tsx`, `TabStripTooltipProvider.tsx:4`,
`terminal-hidden-view-parking.ts:11-17`, `TabColorPickerRow.tsx:20-82`, `middle-button-default-guard.ts`. Chaque
fichier qui reprend une valeur ou une règle le dit dans son en-tête ; notices en tâche 12.

## Carte du parallélisme

Ordre : **1 → 3 → (voie D : 4 → 5 ∥ voie A : 7 → 6) → fusion D, A → (app : 8 → 9 → 10 → 11 ∥ CLI : 2) → 12.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 3 | contrat : `proto/nyris/v1/{terminal.proto,daemon.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/{tabs.rs,layout.rs,lib.rs,client.rs}` ; garde : `nyris-daemon/src/server.rs` |
| 2 | **D** (démon) | 4, 5 | `nyris-daemon/src/{db.rs,memory.rs,server.rs (status),terminals/{mod.rs,session.rs}}`, `migrations/0008_tab_hints.sql`, `nyris-daemon/Cargo.toml`, `nyris-daemon/tests/{db.rs,terminals.rs}`, `nyris-cli/src/main.rs` (`nyris status`) |
| 2 | **A** (app) | 7, 6 | `nyris-app/src/{space_doc.rs,daemon_link.rs,workspace.rs,shell.rs,floating.rs,main.rs,menus.rs,test_support.rs,sidebar/model.rs}`, `nyris-runtime/src/client.rs` (une ligne, tâche 7) |
| 3 | **app** ∥ **CLI** | 8, 9, 10, 11 ∥ 2 | `tab_area.rs` (ex-`workspace.rs`), `tab_bar.rs`, `tab_title.rs`, `parking.rs`, `regions.rs`, `shell.rs`, `commands.rs`, `keymap/{defaults.rs,mod.rs}`, `menus.rs`, `settings.rs` ∥ `nyris-cli/src/main.rs`, `nyris-cli/tests/term.rs` |
| 4 | seule | 12 | `tab_area.rs` (tests), `nyris-daemon/tests/persistence.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |

- **Plafond machine** : deux agents lourds au plus ; J3c et J3d sont finis avant J4a, les voies D et A vont donc
  ensemble, chacune dans son worktree git et son propre `target/`, puis l'app (lourde) et la CLI (légère). Fusion D
  puis A, avant la phase 3.
- **Tâches 1 et 3 seules, avant les voies** : 1 fige le contrat (proto, capacité, format) ; 3 met la garde et la
  capacité dans le démon, sans quoi les tests au démon réel de la voie A tourneraient tous en `Format::Bare`. Ensuite
  la voie D ne touche jamais l'app, la voie A jamais le démon.
- **Tâche 2 (CLI) après la fusion de A** (spec : « 2 et 12 en dernier ») : le `Hello` partagé n'annonce
  `layout.tabs.v1` qu'en tâche 7 ; avant, la CLI serait de niveau 1 et la garde refuserait son second `term new`.
- **Voie A : 7 avant 6** (spec : 6 puis 7) : `SpaceDoc` se découpe dans `workspace.rs` avec ses ~70 tests encore
  verts, puis `Link` déplace hors de `Shell` une boucle de connexion qui ne parle déjà plus qu'à des `SpaceDoc`
  (décision 2).

**Numéros** (spec §3, recoupés avec les plans J3c et J3d : J3c prend `Request` 33–44, `Response` 16–21, `Event`
10–11, `0007` ; J3d `Request` 45–46, `Response` 22, ni `Event` ni migration) :

| Message | J4a | Libre après J4 |
|---|---|---|
| `Request` / `Response` / `Event` (oneof) | aucun | 47 / 23 / 12 (J5) |
| `TerminalCreate` | 8 `tab_title`, 9 `tab_color` | 10 |
| `TerminalInfo` | 10 `tab_title`, 11 `tab_color` | 12 |
| `Status` | 7 `resident_bytes`, 8 `terminals_live` | 9 |
| Migration | `0008_tab_hints.sql` | `0009` |
| Capacité | `layout.tabs.v1` (`CAP_LAYOUT_TABS`) | — |

**Fichiers que J4a crée** : `crates/nyris-runtime/src/tabs.rs`, `crates/nyris-daemon/migrations/0008_tab_hints.sql`,
`crates/nyris-daemon/src/memory.rs`, `crates/nyris-app/src/{space_doc.rs,daemon_link.rs,tab_bar.rs,tab_title.rs,
parking.rs}`. **Renommé** : `crates/nyris-app/src/workspace.rs` → `tab_area.rs` (`git mv`, tâche 8). **Partagés
avec J3c / J3d** (déjà fusionnés quand J4a commence) : `shell.rs`, `keymap/defaults.rs`, `commands.rs`,
`server.rs`, `client.rs`, `db.rs`, `daemon.proto`, `sidebar/model.rs`, `settings.rs`, `docs/features.md`,
`THIRD_PARTY_NOTICES.md`.

## Global Constraints

Repris de la spec §3 (mot pour mot pour ce qui touche J4a) :

- **Numéros du protocole** : « J4 n'ajoute aucune requête, réponse ni événement (§5.3) ; il prend `TerminalCreate`
  8–9, `TerminalInfo` 10–11, `Status` 7–8 et la migration `0008`. `Request` 47, `Response` 23 et `Event` 12 restent
  libres pour J5. »
- « **Protocole additif** ; nouvelle capacité `layout.tabs.v1`, annoncée par le démon et par le client (§5.3). »
- « **Le démon reste aveugle aux dispositions** (J2 §5.7 point 6) : il garde le JSON tel quel ; il ne lit que la
  version `v` de la racine, pour protéger les clients qui ne savent pas la lire (§5.3). »
- « **Aucune dépendance nouvelle** : `TabBar` vit dans gpui-component (`tab/tab_bar.rs:52`) et enveloppe
  `gpui_base::Tabs` (rôles AccessKit `TabList` / `Tab`) ; il s'atteint par `gpui_kit::component::…`, déjà employé
  (`shell.rs:14`). […] Aucun crate du kit ne pose `Role::TabPanel` : Nyris le pose. Le `PaneTree` du dock de gpui-kit
  n'est pas repris (§4). »
- « **Licences** : comportements et valeurs d'Orca crédités dans `THIRD_PARTY_NOTICES.md` (largeurs d'onglet,
  couleurs d'onglet, zones de dépôt, délais de stationnement, ordre des titres, règles de restauration des
  fenêtres) ; aucun fichier d'Orca repris tel quel. »
- « **Machine du propriétaire** : macOS 27, AZERTY. ⌘+chiffre passe par les équivalents de touches
  (`keymap::uses_key_equivalents`) ; J4 l'étend (§5.10). »
- Valeurs fixées par la spec : `"v": 2` à la racine ; 200 onglets, 64 panneaux par onglet, `mru` ≤ 30, refusés au
  geste seulement ; `ACTIVE_SAVE_DELAY` 300 ms ; stationnement 30 s, 4 onglets chauds 5 min, réglage
  `tabs.park_after_s` (défaut 30, 0 = jamais) ; barre 32 px, onglets 88–220 px ; carte au survol 600 ms ; 9 couleurs
  par nom (`blue`, `purple`, `pink`, `red`, `orange`, `yellow`, `green`, `teal`, `gray` ; libellés « Bleu », « Violet »,
  « Rose », « Rouge », « Orange », « Jaune », « Vert », « Sarcelle », « Gris »), trait de 2 px, contraste 3:1.

Règles du dépôt et de la machine :

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane` de Zed
  (GPL), ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca` (données
  réelles du propriétaire) ; le dire à chaque sous-agent. Orca (MIT, clone local) et les sources de gpui dans
  `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; un document n'a qu'un écrivain dans
  l'app (son `SpaceDoc`). **Jamais d'écriture d'un document en lecture seule**, même au geste.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` (crate bibliothèque) en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`,
  `test_support::Daemon`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec
  échéance (`harness::wait`, `test_support::until`), horloge simulée (`cx.executor().advance_clock`) pour les délais.
  Goldens éventuels lus comme `sidebar::plan::golden` (`replace("\r\n", "\n")`), dossier déclaré `text eol=lf`
  dans `.gitattributes` ; J4a n'en prévoit aucun.
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()`, ambre `#e0a458`
  réservé au focus clavier et au non-lu.
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; équivalents de touches décidés par
  `keymap::uses_key_equivalents` seul (jamais un booléen écrit à la main).
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` (tests sans tête) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Une app J3 sur un démon J4** : elle lit le v2 comme illisible, reconstruit un arbre et l'écrit à son premier
   geste. Le démon répond `layout_too_new` (après `conflict`, nom normalisé), rien n'est écrit, aucun `LayoutChanged`
   v2 ne lui part, et l'écrivain J3 s'arrête après une relecture (pas de boucle) →
   `level_one_client_cannot_overwrite_tabs` (Task 3).
2. **Changer d'onglet puis ⌘Q dans les 300 ms** : l'écriture retenue d'`active` / `mru` part dans `on_app_quit`
   (budget gpui 200 ms) et le démon la tient après la sortie → `quit_flushes_held_active` (Task 7).
3. **Un terminal d'un onglet caché jamais adopté deux fois** : `reconcile_doc` accorde tous les onglets d'un coup ;
   et une sortie 0 ou une sonnerie dans un onglet stationné (sans vue) est traitée par le `SpaceDoc`, pas par une vue
   → `hidden_tab_terminal_not_readopted` (Task 1), `exit_zero_in_parked_tab_removes_it` (Task 10).
4. **Onglet de la CLI pendant une activation retenue** (spec §5.6, règle J2c1) : un `LayoutChanged` étranger (`term
   new`) pendant les 300 ms : après relecture, l'onglet de la CLI est actif, celui de l'utilisateur juste avant lui
   dans `mru`, le focus clavier n'a pas bougé →
   `cli_tab_survives_held_active_conflict` (Task 7, extension de `layout_conflict_reloads_and_keeps_new_pane`).
5. **Document v2 sur un démon sans `layout.tabs.v1`** : lecture seule, aucune écriture même après ⌘T, ⌘W, un
   changement d'onglet ou une sortie 0 ; toast « Démon trop ancien… » avec « Redémarrer le démon » →
   `old_daemon_v2_doc_is_read_only` (Task 7) et `restart_button_relaunches_daemon` (Task 6).

---

### Task 1 : contrat — format v2, `reconcile` v2, capacité, champs du protocole

**Files :** Create `crates/nyris-runtime/src/tabs.rs` ; Modify `crates/nyris-runtime/src/{lib.rs,layout.rs,
client.rs}`, `proto/nyris/v1/{terminal.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs` ; Test :
`#[cfg(test)]` de `tabs.rs`, `layout.rs`, `client.rs`.

**Interfaces :**
- Consumes : `layout::{Node, parse, to_json, reconcile, add_pane, MAX_PANE_TITLE}`, `v1::TerminalInfo`.
- Produces :
  - `terminal.proto` : `TerminalCreate { … string tab_title = 8; string tab_color = 9; }` (vides = aucun),
    `TerminalInfo { … string tab_title = 10; string tab_color = 11; }`. `daemon.proto` : `Status { … uint64
    resident_bytes = 7; uint32 terminals_live = 8; }` (0 = inconnu) ; commentaire des capacités de `HelloAck`
    complété.
  - `nyris-protocol` : `pub const CAP_LAYOUT_TABS: &str = "layout.tabs.v1";`.
  - `layout.rs` : `pub const WINDOWS: &str = "ui.windows";` ; `clean_title` devient `pub` ; `LayoutError::TooNew(u32)`
    (message « version {v} plus récente ») ; `pub fn doc_version(json: &str) -> u32` (objet avec `tabs` → `v` ou 2 ;
    objet avec `v` → `v` ; tout le reste, y compris vide ou illisible → 1). Les API nues (`parse`, `Node`, `add_pane`,
    `reconcile`) **ne changent pas** : le flottant et le repli sans capacité les gardent.
  - `client.rs` : `named_layouts` exige `CAP_LAYOUT_TABS` pour `WINDOWS` (réponse locale `unsupported` sinon, comme
    `ui.sidebar` sans `CAP_LAYOUT_WORKSPACE`). Le `Hello` **n'annonce pas encore** la capacité (tâche 7).
  - `tabs.rs` (en-tête : crédits Orca `tab-order.ts`) :
    - `pub const DOC_VERSION: u32 = 2; MAX_TABS: usize = 200; MAX_PANES: usize = 64; MRU_LEN: usize = 30;`
      `pub const TAB_COLORS: [&str; 9]` (noms anglais, ordre d'Orca) ; `pub fn clean_color(s: &str) -> Option<&'static
      str>` (nom connu, casse ignorée ; tout le reste → `None`).
    - `pub struct Tab { pub id: String, pub tree: Node, pub title: Option<String>, pub label: Option<String>, pub color:
      Option<&'static str>, pub pinned: bool, pub zoomed: Option<String>, pub window: Option<String>, pub unread:
      bool, extra: Map }` ; `Tab::new(id, tree)`, `Tab::can_split(&self) -> bool` (< `MAX_PANES`).
    - `pub struct Doc { pub tabs: Vec<Tab>, pub active: Option<String>, pub mru: Vec<String>, extra: Map }` ;
      `#[derive(Clone, Debug, PartialEq)]` sur les deux.
    - `pub fn tab_id_for(terminal: &str) -> String` = `t-<terminal>` (identifiants UUIDv7 du démon : déterministe,
      deux clients qui adoptent le même orphelin convergent).
    - `pub fn parse_doc(json: &str) -> Result<Option<Doc>, LayoutError>` : vide → `None` ; racine objet avec `tabs` →
      v2 (`v` > 2 → `TooNew(v)` ; un nœud `{"tabs": …}` dans un arbre → `TooNew(3)` ; feuille `view` → `Unreadable`,
      J4b l'apprend) ; arbre nu → un onglet `tab_id_for(première feuille)` ; plusieurs feuilles actives dans un onglet →
      `Unreadable`. Bornes jamais vérifiées ici. Clés inconnues gardées (racine, onglet).
    - `pub fn to_json_doc(doc: &Doc) -> String` (toujours `"v": 2`, clés `title` / `label` / `color` / `zoomed` /
      `window` omises si absentes, `pinned` / `unread` si vrais).
    - `pub fn reconcile_doc(doc: Option<Doc>, terminals: &[v1::TerminalInfo]) -> (Option<Doc>, Vec<String>)` : les
      trois étapes de la spec §5.2 (retire de **tous** les onglets les absents et les sortis 0, onglet vidé retiré ;
      orphelin vivant de l'espace → onglet en fin de barre, `label` = `clean_title(tab_title)`, `color` =
      `clean_color(tab_color)`, ordre de la liste, actif seulement si le document était vide ; `active` disparu → le
      plus récent de `mru` encore là, sinon le premier ; une feuille active par onglet ; `mru` purgé). Rend les
      terminaux finis, comme `reconcile`. `background && workspace_id.is_empty()` ignorés, comme `reconcile`.
    - Gestes (`impl Doc`) : `tab(&self, id) -> Option<&Tab>`, `tab_mut`, `active_tab(&self) -> Option<&Tab>`,
      `tab_of(&self, terminal) -> Option<&str>`, `can_add_tab(&self) -> bool` (< `MAX_TABS`) ;
      `insert_tab(&mut self, tab: Tab, activate: bool)` (Orca `insertTabIdIntoOrder` sans ancre : fin de sa partition,
      épinglé → fin des épinglés) ; `activate(&mut self, id) -> bool` (`active`, `mru` en fin borné à 30, `unread`
      effacé) ; `remove_tab(&mut self, id) -> Option<Tab>` (actif retombé comme l'étape 3) ;
      `move_tab(&mut self, id, to: usize)` (borné à sa partition) ; `set_pinned(&mut self, id, bool)` (Orca
      `partitionPinnedTabOrder` : épinglé → fin des épinglés, désépinglé → tête des autres) ; `set_title(&mut self,
      id, Option<&str>)` (`clean_title`) ; `set_color(&mut self, id, Option<&str>)` (`clean_color`) ;
      `set_unread(&mut self, id) -> bool` (vrai seulement de faux à vrai, jamais sur l'actif).
    - `pub fn add_tab(doc: Option<Doc>, terminal: &str, label: Option<&str>, color: Option<&str>) -> Doc` : l'onglet
      `tab_id_for(terminal)` en fin de barre, actif (⌘T et `nyris term new`).
- [ ] **Step 1 : tests rouges** (`tabs.rs` sauf mention) :
  - `bare_tree_reads_as_one_tab` (arbre nu à deux feuilles → un onglet `t-<première>`, `active` = lui, `mru` vide).
  - `v2_round_trip_keeps_unknown_keys` (clé `"x"` à la racine et dans un onglet, `pinned`, `color: "green"` → égal
    après `parse_doc(to_json_doc(..))`, `"v":2` écrit).
  - `newer_and_nested_are_too_new` (`"v":3` → `TooNew(3)` ; onglet dont l'arbre contient `{"tabs":[…]}` →
    `TooNew(3)` ; feuille `{"view":"editor"}` → `Unreadable`).
  - `doc_version_levels` (`""` → 1, arbre nu → 1, `{"tabs":[…]}` → 2, `{"v":7,"tabs":[]}` → 7, `"]"` → 1).
  - `hidden_tab_terminal_not_readopted` (onglets A{a} actif et B{b} ; liste a, b → document inchangé, aucun onglet
    de plus).
  - `orphan_becomes_last_tab_with_hints` (liste a, b, c ; c inconnu avec `tab_title = " Dev\u{7}"`, `tab_color =
    "Teal"` → dernier onglet `t-c`, `label == Some("Dev")`, `color == Some("teal")`, `active` inchangé ;
    `tab_color = "#ff0000"` → `color == None`).
  - `exit_zero_removes_tab_and_falls_back_to_mru` (A, B, C, `active` C, `mru` [A, B, C] ; C sorti 0 → onglet C retiré,
    `active == B`, `c` dans les finis ; sortie 3 → panneau gardé).
  - `one_active_leaf_per_tab` (onglet sans feuille active → la première l'est).
  - `bounds_never_refuse_reading` (250 onglets → `parse_doc` et `reconcile_doc` acceptent ; `can_add_tab() ==
    false`).
  - `pinning_partitions` (A, B, C ; épingler C → [C, A, B] ; épingler A → [C, A, B] ; désépingler C → [A, C, B] ;
    `insert_tab` d'un nouvel onglet → fin ; `move_tab(B, 0)` → borné après les épinglés).
  - `activate_bounds_mru_and_clears_unread` (31 activations distinctes → `mru.len() == 30`, plus ancien retiré ;
    `set_unread` sur l'actif → `false` ; sur un caché → `true` puis `false`).
  - `layout.rs` : `windows_name_is_not_a_workspace` (`layout_workspace_id(WINDOWS) == None`).
  - `client.rs` : `windows_layout_needs_tabs_cap` (faux démon sans la capacité → `layout_get_in(WINDOWS)` en erreur
    locale `unsupported`, aucune requête envoyée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes (le proto compile, le démon et
  l'app ignorent les champs nouveaux).
- [ ] **Step 5 :** commit « runtime : format d'onglets v2, reconcile des onglets, capacité layout.tabs.v1 ».

### Task 3 : démon — `CAP_LAYOUT_TABS`, garde `layout_too_new`, filtrage, `ui.windows` (seule, après 1)

**Files :** Modify `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `server.rs`.

**Interfaces :**
- Consumes : `layout::{doc_version, WINDOWS}`, `CAP_LAYOUT_TABS`, `Db::{layout_get, layout_set}`, `layout_name`.
- Produces :
  - `CAPABILITIES` gagne `CAP_LAYOUT_TABS`.
  - `ClientCaps.layout_tabs: bool` (lu dans `from_hello`) ; `fn layout_level(&self) -> u32` (1 ou 2).
  - `ConnHandle.caps: ClientCaps` (posé dans `serve`, `ClientCaps` est `Copy`) : `dispatch` lit le niveau du client.
  - Bras `LayoutSet` : verrou de la base tenu ; `layout_name` ; `db.layout_get(&name)` → `(stored, current)` ;
    `expected_version` fournie et ≠ `current` → `conflict` ; `doc_version(&stored) > conn.caps.layout_level()` →
    erreur `layout_too_new` (« disposition d'une version plus récente : mettez Nyris à jour »), rien d'écrit ; sinon
    `db.layout_set(&name, tree, Some(current))` comme avant. `Db::layout_set` ne change pas (ses 30 appelants).
  - `layout_name` accepte `WINDOWS`.
  - `ClientCaps::forwards` : `LayoutChanged` de `WINDOWS` → `layout_tabs` seulement ; `LayoutChanged` dont
    `doc_version(tree_json) > layout_level()` → non poussé (`ponytail:` une lecture JSON par événement et par
    connexion, à mettre en cache par version si les dispositions grossissent).
- [ ] **Step 1 : tests rouges** (`server.rs`, `accepted(&state, &[caps])`) :
  - `hello_announces_tabs_cap`.
  - `level_one_client_cannot_overwrite_tabs` (client avec `CAP_LAYOUT_TABS` écrit un v2 sur `main` ; client sans :
    `LayoutSet{name: "", expected: v}` → `layout_too_new`, `layout_get` rend toujours le v2 ; `expected: v - 1` →
    `conflict` d'abord ; le client sans n'a reçu aucun `LayoutChanged` du v2 ; puis il écrit un arbre nu sur
    `ws:<id>` nu → accepté).
  - `level_two_refuses_v3` (document `{"v":3,"tabs":[]}` écrit par un client fictif niveau 3 — écrit directement en
    base par `db.layout_set` — → client niveau 2 : `layout_too_new`).
  - `windows_layout_accepted_and_filtered` (`LayoutSet{name: "ui.windows"}` accepté ; `LayoutChanged` reçu par le
    client avec la capacité, pas par celui qui n'a que `CAP_LAYOUT_WORKSPACE`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : garde des documents d'onglets contre les vieux clients ».

### Task 4 : démon — `0008_tab_hints`, titre et couleur d'onglet à la création (voie D)

**Files :** Create `crates/nyris-daemon/migrations/0008_tab_hints.sql` ; Modify `crates/nyris-daemon/src/{db.rs,
terminals/mod.rs,terminals/session.rs}` ; Test : `#[cfg(test)]` de `db.rs`, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `layout::clean_title`, `tabs::clean_color`, `Terminals::{create, list, restore_all}`.
- Produces :
  - `0008_tab_hints.sql` : `ALTER TABLE terminals ADD COLUMN tab_title TEXT; ALTER TABLE terminals ADD COLUMN
    tab_color TEXT;` ; ajoutée à `MIGRATIONS`.
  - `TerminalRow.{tab_title, tab_color}: Option<String>` lus par `terminals()`.
  - `Db::terminal_set_tab_hints(&self, id: &str, title: Option<&str>, color: Option<&str>) -> rusqlite::Result<()>`
    (`UPDATE`, appelé par `create` seulement si l'un est posé : `terminal_insert*` et leurs 12 appelants ne changent
    pas).
  - `Meta.{tab_title, tab_color}: Option<String>` : posés par `create` (titre passé par `clean_title`, couleur par
    `clean_color` : une valeur hors des 9 noms est jetée, jamais une erreur) et par `restore_all` depuis la ligne ;
    lus par `list` → `TerminalInfo` 10–11.
- [ ] **Step 1 : tests rouges** : `db.rs` `migration_0008_applies_on_0007_base` (base `0007` avec un terminal →
  `tab_title == None`) ; `tests/terminals.rs` `tab_hints_survive_restart` (`TerminalCreate{tab_title: "Serveur",
  tab_color: "green"}` → `TerminalList` les rend ; démon redémarré (pty-host gardé) → toujours là ; `tab_color:
  "chartreuse"` → `""`, `tab_title` de 300 caractères → 128).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : titre et couleur d'onglet portés par le terminal ».

### Task 5 : démon — mémoire résidente et terminaux vivants dans `Status` (voie D)

**Files :** Create `crates/nyris-daemon/src/memory.rs` ; Modify `crates/nyris-daemon/src/{server.rs,main.rs (mod),
terminals/mod.rs}`, `crates/nyris-daemon/Cargo.toml` (features Windows), `crates/nyris-cli/src/main.rs` (sortie de
`nyris status`) ; Test : `#[cfg(test)]` de `memory.rs`, `server.rs`.

**Interfaces :**
- Produces :
  - `memory::resident_bytes() -> u64` : macOS `libc::proc_pidinfo(getpid(), PROC_PIDTASKINFO, …)` →
    `pti_resident_size` (pas `getrusage`, qui rend le pic) ; Linux `/proc/self/statm` (2ᵉ champ × `sysconf(_SC_PAGESIZE)`) ;
    Windows `GetProcessMemoryInfo(GetCurrentProcess())` → `WorkingSetSize` ; échec → 0.
  - `Terminals::live_count(&self) -> u32` (terminaux non sortis).
  - `fn status(state)` remplit `resident_bytes` et `terminals_live`.
  - `nyris status` : lignes « Mémoire du démon : 310 Mo » (omise si 0) et « Terminaux vivants : 14 » ; clés JSON
    `resident_bytes`, `terminals_live`.
- [ ] **Step 1 : tests rouges** : `memory.rs` `resident_bytes_is_plausible` (entre 1 Mio et 64 Gio sur les trois OS) ;
  `server.rs` `status_counts_live_terminals` (deux terminaux créés, un sorti → `terminals_live == 1`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : mémoire résidente et terminaux vivants dans l'état ».

### Task 2 : CLI — `nyris term new` ouvre un onglet (`--split`, `--title`, repli) (après fusion de A, ∥ 8–11)

**Files :** Modify `crates/nyris-cli/src/main.rs`, `crates/nyris-cli/tests/term.rs` ; Test : unitaires de `main.rs`,
`tests/term.rs`.

**Interfaces :**
- Consumes : `tabs::{parse_doc, to_json_doc, add_tab, Doc}`, `layout::{parse, add_pane, to_json, doc_version}`,
  `Connection::{supports, terminal_create, layout_get_in, layout_set_in}`.
- Produces :
  - `TermCommand::New` gagne `--split <right|down>` (`#[arg(value_enum)] enum Split { Right, Down }`, en conflit
    avec `--background`) et `--title <T>` (posé dans `TerminalCreate.tab_title`).
  - `fn next_doc(stored: &str, id: &str, split: Option<Split>, tabs: bool) -> Result<String, String>` (pure) :
    `tabs` (capacité annoncée) → `parse_doc` ; sans `--split` : `add_tab` ; avec : panneau inséré à droite / en bas du
    panneau actif de l'onglet actif (`Node::insert`) ; écrit `to_json_doc`. Sans la capacité : `doc_version(stored)
    >= 2` → `Err("démon trop ancien : onglets et fenêtres indisponibles. Redémarrer le démon : nyris daemon stop")` ;
    sinon arbre nu, `add_pane` (`--split down` → axe vertical), jamais de v2. Document illisible ou trop récent →
    erreur avant toute création (règle J2b).
  - `add_to_layout` boucle sur `next_doc` (3 essais sur `conflict`, comme `LAYOUT_TRIES`) ; la vérification
    `next_doc(stored, "probe", …)` a lieu **avant** `TerminalCreate`, pour ne créer aucun terminal en cas de refus.
- [ ] **Step 1 : tests rouges** :
  - unitaires : `new_opens_tab_with_cap` (arbre nu `a` + id `b`, sans `--split` → v2 à deux onglets, actif `t-b`) ;
    `split_right_stays_in_active_tab` (v2 A{a}, B{b} actif ; `--split right` → B{b|c}, A inchangé) ;
    `old_daemon_falls_back_to_split` (sans la capacité, arbre nu → arbre nu à deux feuilles, `doc_version == 1`) ;
    `old_daemon_refuses_v2` (sans la capacité, document v2 → `Err` contenant « Redémarrer le démon »).
  - `tests/term.rs` : `term_new_adds_tab` (démon J4 : `nyris term new --title Dev` → `main` a deux onglets, le
    second `label = "Dev"`, actif) ; `term_new_split_down` ; les tests existants qui lisent `main` comme un arbre nu
    lisent l'onglet actif par `parse_doc` (aide `active_tree(json)` du fichier).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « cli : term new ouvre un onglet, --split et --title ».

### Task 7 : app — `SpaceDoc`, seul écrivain de son document (voie A)

**Files :** Create `crates/nyris-app/src/space_doc.rs` ; Modify `crates/nyris-app/src/{workspace.rs,shell.rs,
floating.rs,main.rs,test_support.rs}`, `crates/nyris-runtime/src/client.rs` (le `Hello` annonce `CAP_LAYOUT_TABS`) ;
Test : `#[cfg(test)]` de `space_doc.rs`, modules de tests de `workspace.rs`.

**Principe : un déplacement, pas une réécriture.** La file `written`, `version`, l'écrivain (`connected`), la
relecture sur `conflict`, l'écho reconnu (`own_echo`), `load`, la partie `reconcile` d'`apply`, `save` / `save_json`,
`kill`, `forget_exited`, `creating` / `launched` et `active_save` passent de `Workspace` à `SpaceDoc`, avec leurs
tests unitaires (`quick_writes_echo_as_own`, `failed_write_leaves_the_queue`, `unstarted_includes_known_panes_once`).
`Workspace` garde vues, splits, focus, rendu, `view_event` et montre **l'onglet actif** du document (pas de barre
avant la tâche 8 ; ⌘T scinde encore). **Deux commits** : 7a, le déplacement seul (`Format::Bare` partout, `Hello`
inchangé, donc l'app reste de niveau 1) — porte : les ~70 tests de `workspace.rs` passent **sous le même nom**,
flottant compris (`toggle_floating_creates_terminal_once`, `hiding_floating_detaches_views`,
`quick_toggles_create_one_terminal`) ; 7b, v2, lecture seule, vidage à la sortie et la ligne du `Hello`.

**Tests existants que 7b change de sens** (relire `terminal_create(` et `layout::parse` dans les modules de tests :
la connexion du test annonce désormais la capacité, et un document v2 ne se lit plus par `layout::parse`) :
- une aide du harnais `foreign_add_pane(&mut Harness, id)` (lit par `parse_doc`, insère dans l'onglet actif par
  `add_pane`, écrit `to_json_doc` avec la version lue) remplace les blocs `layout::parse` → `add_pane` →
  `layout_set` de `opens_on_last_layout`, `layout_changed_event_updates_panes`,
  `layout_conflict_reloads_and_keeps_new_pane`, `foreign_event_before_apply_still_conflicts`,
  `main_ignores_floating_terminals` : leurs assertions sur `panes()` (onglet actif) restent vraies ;
- un terminal créé par un autre client **sans** écriture de disposition n'entre plus dans le split mais devient un
  onglet caché en fin de barre : chaque test qui l'attendait dans `panes()` asserte à la place
  `stored_doc("main").tabs.last()` = `t-<id>` et `active` inchangé (liste dressée par l'implémenteur dans son
  rapport) ;
- `panes()`, `active()`, `settled()`, `view()` du harnais lisent `SpaceDoc` (arbre de l'onglet actif, file
  `written`) au lieu des champs déplacés.

**Interfaces :**
- Consumes : `tabs::*`, `layout::{parse, reconcile, to_json, terminals_for}`, `Connection::{supports, layout_get_in,
  layout_set_in, terminal_list, terminal_create, terminal_kill, terminal_forget}`, `close_guard`.
- Produces (`space_doc.rs`) :
  - `pub(crate) enum Format { Bare, V2 }` : flottant toujours `Bare` ; sinon `V2` ssi
    `conn.supports(CAP_LAYOUT_TABS)`.
  - `pub(crate) enum ReadOnly { TooNew, Unreadable, OldDaemon }` ; `Unreadable` vaut aussi pour un document nu
    illisible (**changement de J2a**, qui l'écrasait au geste ; spec §5.2).
  - `pub(crate) struct SpaceDoc` (entité sans fenêtre) : `name: SharedString`, `dir: String`, `doc: Option<Doc>`,
    `format`, `read_only: Option<ReadOnly>`, `conn`, `written`, `version`, `writer`, `active_save`, `creating`,
    `launched`, `infos: HashMap<String, Info { title: String, cwd: String, exit: Option<i32> }>` (tous les
    terminaux de l'espace, onglets stationnés compris).
  - `pub(crate) enum DocEvent { Inserted { pane: String, focus: bool }, Emptied, SpaceGone, ReadOnly(ReadOnly) }` ;
    `cx.notify()` à chaque changement de `doc`.
  - Méthodes : `new(name, dir) -> Self`, `floating() -> Self` ; `connected(&mut self, conn, cx) -> Task<()>` ;
    `disconnected(&mut self, cx)` ; `resync(&mut self, cx) -> Task<()>` ; `on_event(&mut self, event: &v1::Event,
    cx) -> Option<Task<()>>` (`LayoutChanged` de son nom hors écho → relecture ; `TerminalExited` 0 d'**un terminal
    de n'importe quel onglet** → `forget_exited` ; `TerminalTitle` / `TerminalCwd` → `infos` ; `TerminalBell` d'un
    onglet non actif → `set_unread`, écrit seulement de faux à vrai) ; `doc(&self) -> Option<&Doc>` ; `update(&mut
    self, cx, f: impl FnOnce(&mut Doc) -> bool) -> bool` (refusé et `DocEvent::ReadOnly` émis en lecture seule ;
    sinon écrit si `f` rend vrai) ; `activate(&mut self, tab: &str, cx)` (écriture retenue 300 ms,
    `ACTIVE_SAVE_DELAY`) ; `set_active_local(&mut self, tab: &str, pane: &str)` (focus d'un champ : jamais écrit,
    gardé au rechargement) ; `create(&mut self, placement: Placement, focus: bool, cwd: Option<String>, size: (u16,
    u16), cx)` avec `pub(crate) enum Placement { Tab, Split { tab: String, target: String, axis: Axis } }` (création
    refusée avec toast « 200 onglets au plus » / « 64 panneaux au plus » par onglet) ; `close_tab(&mut self, tab,
    cx)`, `close_pane(&mut self, pane, cx)` (tuer + retirer + écrire, une écriture) ; `flush(&mut self, cx) ->
    impl Future<Output = ()>` (envoie tout de suite l'écriture retenue et attend la réponse du démon).
  - `apply` : en `Bare`, même code qu'avant sur l'arbre ; en `V2`, `parse_doc` + `reconcile_doc` (sortis 0
    masqués comme aujourd'hui) ; écrit **seulement si le document réconcilié diffère du document lu** (un arbre nu
    n'est pas réécrit en v2 à la simple lecture, spec : « à la première modification ») ; sans la capacité et
    `doc_version(json) >= 2` → `ReadOnly::OldDaemon` ; `TooNew` / `Unreadable` → lecture seule, rien d'écrit, jamais.
  - Toasts de lecture seule (`Shell` sur `DocEvent::ReadOnly`, `menus::show_toast`, une fois par document et par
    connexion, puis à chaque geste refusé) : `TooNew` « Ces onglets viennent d'une version plus récente de Nyris » ;
    `Unreadable` « Disposition illisible : laissée telle quelle, rien n'est enregistré » ; `OldDaemon` « Démon trop
    ancien : onglets et fenêtres indisponibles » (sans bouton ; la tâche 6 le remplace par celui de `Link`, avec
    « Redémarrer le démon »).
  - Changement étranger pendant une activation retenue (spec §5.6, arrivée par la CLI) : au rechargement,
    l'activation retenue est rejouée **puis** l'`active` du document étranger s'il a changé : l'onglet de la CLI est
    actif, celui de l'utilisateur juste avant lui dans `mru`, le focus clavier ne bouge pas (règle J2c1).
  - Registre provisoire dans `Shell` : `docs: HashMap<SharedString, Entity<SpaceDoc>>` ; `run_connection` envoie
    chaque événement au `SpaceDoc` de son nom ou de son terminal et attend ses relectures (ordre gardé) ; la tâche 6
    le déplace dans `Link`.
  - `Workspace::for_doc(doc: Entity<SpaceDoc>) -> Self` remplace `new` / `floating` / `for_space` ; elle observe son
    `SpaceDoc` (`cx.observe` + `cx.subscribe` sur `DocEvent`) et accorde ses vues à `doc.active_tab().tree`.
  - `main.rs` : `cx.on_app_quit(|cx| flush de tous les SpaceDoc)` (le budget gpui est `SHUTDOWN_TIMEOUT` = 200 ms :
    aucune relecture, seulement l'écriture retenue) ; `Shell` vide aussi à la fermeture de la fenêtre principale,
    avant `cx.quit()`.
  - `test_support.rs` : `fake_daemon_with` / `fake_daemon_answering` y déménagent (depuis `workspace::close_tests`),
    appelants mis à jour ; le harnais lit le document stocké par `parse_doc` : `stored(name)` rend l'arbre de
    l'onglet actif, `stored_doc(name) -> Option<Doc>` le document.
- [ ] **Step 1 : tests rouges** (`space_doc.rs`, faux démon sauf mention) :
  - `bare_doc_not_rewritten_on_read` (capacité annoncée, arbre nu lu, aucun orphelin → aucun `LayoutSet` envoyé).
  - `first_gesture_writes_v2` (même départ ; ⌘T scinde → un `LayoutSet` dont `doc_version == 2`).
  - `old_daemon_v2_doc_is_read_only` (sans la capacité, document v2 : split, fermeture de panneau, sortie 0 d'un
    terminal → **aucun** `LayoutSet` ; un toast « Démon trop ancien » ; panneaux de l'onglet actif montrés).
  - `old_daemon_bare_doc_stays_bare` (sans la capacité, arbre nu, split → un `LayoutSet` nu, `doc_version == 1`).
  - `too_new_and_unreadable_are_read_only` (`"v":3` → toast « version plus récente », aucune écriture après un
    split ; `"{"` → toast « Disposition illisible », aucune écriture).
  - `bell_in_hidden_tab_marks_unread_once` (deux `TerminalBell` sur l'onglet caché → un seul `LayoutSet`, `unread`
    vrai ; `activate` → `unread` faux dans l'écriture retenue).
  - `held_active_written_after_300ms` (`activate` deux fois en 100 ms simulées → aucune écriture ;
    `advance_clock(300 ms)` → une seule, avec le second).
  - au démon réel (`workspace.rs` harnais) : `quit_flushes_held_active` (deux onglets écrits par la connexion du
    test ; poignée Tokio et connexion du test prises **avant** ; `activate` du premier puis `cx.quit()` dans les
    300 ms ; lecture par `rt.block_on(conn.layout_get_in("main"))`, jamais par `cx.update` après la sortie →
    `active` = le premier ; si le `block_with_timeout` du répartiteur de test ne laisse pas passer l'E/S, le test
    appelle le crochet de sortie directement et un second test vérifie qu'il est enregistré : à dire au rapport) ;
    `cli_tab_survives_held_active_conflict` (extension de `layout_conflict_reloads_and_keeps_new_pane` : onglets A, B
    ; `activate(B)` retenu, puis la connexion du test ajoute l'onglet C actif (comme `term new`) → après relecture,
    écrite ou en `conflict` : `active == C`, `mru` finit par `[B, C]`, le focus clavier est resté dans le panneau de
    A) ;
    `focused_field_pane_survives_foreign_layout_changed` (règle J2c1 : panneau actif tenu localement, jamais écrit,
    gardé après un `LayoutChanged` venu d'ailleurs).
- [ ] **Step 2 :** 7a — déplacer ; anciens tests verts sous leur nom ; portes ; commit « app : SpaceDoc, la
  mécanique d'écriture sort de Workspace ».
- [ ] **Step 3 :** 7b — tests ci-dessus rouges ; v2, lecture seule, vidage, `Hello` ; tests changés de sens réécrits
  (liste ci-dessus).
- [ ] **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : onglets lus et écrits, lecture seule, vidage à la sortie ».

### Task 6 : app — `Link` global (connexion, reconnexion, projets, « Redémarrer le démon ») (voie A, après 7)

**Files :** Create `crates/nyris-app/src/daemon_link.rs` (`terminal/link.rs` porte déjà un `Link` de flux : nom de
module distinct) ; Modify `crates/nyris-app/src/{shell.rs,main.rs,menus.rs,floating.rs,sidebar/model.rs}` ; Test :
`#[cfg(test)]` de `daemon_link.rs`, `shell.rs` (tests de reconnexion existants déplacés ou rebranchés).

**Interfaces :**
- Consumes : `open_connection`, `next_event`, `next_delay`, `Pumped`, `RECONNECT_*`, `REQUEST_TIMEOUT`,
  `DaemonState`, `ProjectsModel::{connected, disconnected, resync, on_event}`, `SpaceDoc` (tâche 7),
  `Connection::shutdown`, `client::connect`.
- Produces :
  - `pub(crate) struct Link` (entité unique, `cx.set_global(LinkHandle(Entity<Link>))`, `Link::global(cx)`) :
    `paths`, `daemon: DaemonState`, `conn: Option<Arc<Connection>>`, champs de reconnexion sortis de `Shell`
    (`connecting`, `reconnect`, `reconnecting`, `delay`, `stable`), `projects: Entity<ProjectsModel>`, `docs`.
  - `Link::doc(&mut self, name: &str, dir: &str, cx) -> Entity<SpaceDoc>` (créé puis gardé ; chargé si connecté) ;
    `Link::connection(&self) -> Option<Arc<Connection>>` ; `Link::retry(&mut self, cx)` ; `Link::flush_all(&mut
    self, cx) -> impl Future` (appelé par `on_app_quit`, remplace celui de la tâche 7) ;
    `Link::restart_daemon(&mut self, cx)` (nouvelle connexion → `shutdown()` → la reconnexion existante relance par
    `ensure_daemon` ; `Connection::shutdown` prend `self`, d'où une connexion à part).
  - `pub(crate) enum LinkEvent { Connected { focus: bool }, Disconnected, Event(v1::Event) }` émis pour les vues ;
    la boucle `run_connection` vit dans `daemon_link.rs`, attend les relectures des `SpaceDoc` et de `ProjectsModel`
    avant l'événement suivant (comportement actuel gardé).
  - Toast « Démon trop ancien : onglets et fenêtres indisponibles » avec le bouton « Redémarrer le démon » : à
    chaque connexion sans `CAP_LAYOUT_TABS` (une fois par connexion).
  - **Façade gardée pour J3c / J3d** : `Shell.projects` reste un champ (clone de l'entité de `Link`), `Shell::
    connection(cx)` délègue à `Link`, `Shell::current_space` inchangée ; `sidebar/*` ne change pas.
  - `Shell` garde `regions`, `sidebar`, `floating`, `workspace`, titre, `activate_workspace` / `mount` (qui demande
    `Link::doc`) et s'abonne à `LinkEvent` ; `daemon_state` et la barre d'état lisent `Link`.
- [ ] **Step 1 : tests rouges** (`daemon_link.rs`, faux démons de `test_support`) :
  - `one_connection_for_projects_and_docs` (connexion → `ProjectList` et `LayoutGet` de `main` passent par la même
    connexion ; deux `Link::doc("main")` → même entité).
  - `reconnect_reloads_every_doc` (déconnexion puis reconnexion → chaque `SpaceDoc` du registre relit son
    document ; `RECONNECT_EVERY` piloté par `advance_clock`).
  - `old_daemon_toast_once_per_connection` (démon sans la capacité, `main` et un `ws:` en v2 → **un seul** toast à
    la connexion, celui de `Link` avec « Redémarrer le démon » (le toast `OldDaemon` des `SpaceDoc` ne s'y ajoute
    pas) ; un second `LayoutChanged` n'en ajoute pas ; un geste refusé le remontre).
  - au démon réel : `restart_button_relaunches_daemon` (démon de test, `Link::restart_daemon` → le démon reçoit
    `Shutdown` et sort ; le test fait `stop_daemon()` (processus récolté) puis `start_daemon()`, `ensure_daemon` étant
    coupé sous test ; la reconnexion aboutit, les terminaux vivants sont les mêmes).
  - Les tests de `shell.rs` sur la reconnexion (`old_daemon_reconnect_falls_back_to_main`,
    `show_focuses_panel_before_load`, `daemon_tests`) passent, rebranchés sur `Link`, sous leur nom.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : liaison unique au démon, hors de la coquille ».

### Task 8 : app — `TabArea` et barre d'onglets (après fusion de D et A)

**Files :** `git mv crates/nyris-app/src/workspace.rs crates/nyris-app/src/tab_area.rs` ; Create
`crates/nyris-app/src/tab_bar.rs` ; Modify `crates/nyris-app/src/{shell.rs,floating.rs,regions.rs,main.rs,
test_support.rs,commands.rs}` ; Test : `#[cfg(test)]` de `tab_bar.rs`, `tab_area.rs`, `regions.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `SpaceDoc` (gestes, `create(Placement::Tab)`), `gpui_kit::component::tab::{TabBar, Tab}`, motif de menu
  de `sidebar/view.rs` (`open_menu`, `menu_key`, `menu_el`), `close_guard::{probe, confirm}`.
- Produces :
  - `TabArea` (type renommé ; champ `Shell::workspace: Entity<TabArea>` gardé sous ce nom) : vues des onglets
    montrés ou chauds `views: HashMap<String /*terminal*/, Entity<TerminalView>>`, splits indexés par `(tab,
    path)`, état de barre `bar: BarState { menu: Option<Menu>, renaming: Option<(String, Entity<InputState>)>,
    scroll: ScrollHandle }`, `show_bar(&self, cx) -> bool` (faux pour le flottant et en `Format::Bare`).
  - `TabArea::{new_tab(window, cx), close_tab(tab, window, cx), activate(tab, window, cx), rename_tab(tab, window,
    cx), toggle_pin(tab, cx), set_color(tab, Option<&str>, cx), move_tab(tab, delta: isize, cx), close_others(tab,
    window, cx), close_to_right(tab, window, cx), bar_target(window, cx) -> Option<String>}` (onglet focalisé dans
    la barre, sinon l'actif). En `Bare`, `new_tab` = `new_terminal(Axis::H)` (J3).
  - Fermer un onglet : sonde de chaque panneau (`close_guard::probe`) ; s'il y en a d'occupés, **une** confirmation
    « Fermer l'onglet ? » listant les titres des panneaux occupés (la sonde ne rend pas le nom de la commande) ;
    onglet épinglé : confirmation « Fermer l'onglet épinglé ? » même au repos ; une seule écriture.
  - `tab_bar.rs` : `render_bar(area: &TabArea, …) -> impl IntoElement` (hauteur 32 px, `TabBar` de gpui-component,
    `key_context("TabBar")`, `track_scroll`, molette verticale convertie, onglet actif ramené en vue ; chaque `Tab`
    : trait de couleur 2 px en haut, pastille ✕ au survol et sur l'actif, clic milieu ferme sauf épinglé (défaut du
    bouton du milieu annulé), libellé AccessKit « <titre>, épinglé, non lu, 2 panneaux »), « + » (nouvel onglet) et
    ▾ (« Nouveau terminal », « Commandes rapides… ») ; `Role::TabPanel` posé sur la zone avec `aria_label` = titre.
    Glisser à la souris pour réordonner **dans la barre seulement** (une écriture au relâché ; partition épinglée
    respectée).
  - `pub(crate) fn tab_widths(natural: &[f32], available: f32) -> Vec<f32>` (88–220 px, les plus larges
    rétrécissent d'abord ; jamais sous 88 : défilement au-delà ; Orca `tab-width-rules.ts`).
  - Menu de l'onglet (clic droit, Maj-F10, touche menu) — entrées J4a seulement : « Renommer », « Épingler » /
    « Désépingler », « Couleur » (rangée de « Aucune » + 9 pastilles), « Fermer », « Fermer les autres », « Fermer à
    droite », « Scinder à droite », « Scinder en bas », « Copier l'identifiant ». Les entrées J4b / J4c (déplacer
    vers un split, une fenêtre) arrivent avec leur plan : aucun bouton mort.
  - Région F6 « Onglets » : `Region { Sidebar, Tabs, Main, StatusBar }`, `Shell.regions: [FocusHandle; 4]`, région
    sautée quand la barre est masquée.
  - Actions de la barre (contexte `TabBar`, liaisons en tâche 11) : `RenameTab`, `CloseTab`, `MoveTabLeft`,
    `MoveTabRight`, `OpenTabMenu` ; ←/→, Début/Fin, Entrée/Espace viennent de `gpui_base::Tabs` (activer rend le focus
    à la zone).
  - Nouvelles actions et catégorie « Onglets » (`commands.rs`) : `NewTerminal` (déplacé de « Terminal », libellé
    « Nouvel onglet »), `CloseTab` « Fermer l'onglet », `CloseOtherTabs` « Fermer les autres onglets »,
    `CloseTabsToRight` « Fermer les onglets à droite », `RenameTab` « Renommer l'onglet… », `ClearTabTitle`
    « Effacer le titre de l'onglet », `TogglePinTab` « Épingler / désépingler l'onglet », `ChooseTabColor` « Couleur
    de l'onglet… » (ouvre le menu sur la rangée des couleurs), `MoveTabLeft` « Déplacer l'onglet à gauche »,
    `MoveTabRight` « Déplacer l'onglet à droite », `OpenTabMenu` (hors palette). Les actions de navigation viennent
    en tâche 11.
- [ ] **Step 1 : tests rouges** :
  - `tab_bar.rs` : `widths_shrink_widest_first` ([300, 100, 90] dans 400 → [210, 100, 90] ; [300, 300] dans 100 →
    [88, 88]) ; `bar_label_reads_state` (« Serveur, épinglé, non lu, 2 panneaux »).
  - `regions.rs` : `region_cycle` réécrit (Barre de gauche → Onglets → Zone → Barre d'état → Barre de gauche).
  - `tab_area.rs` (faux démon ou démon réel selon le test) : `new_tab_button_opens_tab` (clic sur « + » → deux
    onglets, le nouveau actif et focalisé, une écriture v2) ; `click_activates_and_focuses` ;
    `middle_click_closes_but_not_pinned` ; `closing_busy_tab_confirms_once` (deux panneaux occupés → un seul
    dialogue listant deux titres ; « Annuler » → rien) ; `closing_pinned_tab_confirms` ; `close_others_spares_pinned`
    ; `rename_from_menu_writes_title` (128 caractères au plus) ; `color_from_menu_writes_name` (« Vert » → `"green"`)
    ; `drag_reorders_within_partition` (simulation souris : non épinglé lâché avant un épinglé → reste après) ;
    `keyboard_bar_f2_renames_focused_tab` (F6 jusqu'aux onglets, →, F2 → c'est le second onglet qui se renomme, pas
    l'actif) ; `alt_arrows_move_tab` ; `bar_hidden_for_floating_and_bare` ; `bar_roles` (arbre AccessKit : un
    `TabList`, n `Tab` dont un `selected`, un `TabPanel` nommé).
  - `shell.rs` : `f6_moves_focus_between_regions` réécrit avec la région « Onglets ».
  - `commands.rs` : `every_command_is_wired` couvre les actions nouvelles ; décompte « Onglets » = 10 provisoire
    (tâche 11 le porte à 21) ; `tab_colors_contrast` (`tab_bar.rs` : les 9 tons contre le fond de la barre, ≥ 3:1
    par `nyris_ui` `contrast`, thèmes clair et sombre).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : barre d'onglets par espace ».

### Task 9 : app — titres automatiques, carte au survol, non-lu d'onglet

**Files :** Create `crates/nyris-app/src/tab_title.rs` ; Modify `crates/nyris-app/src/{tab_bar.rs,tab_area.rs,
shell.rs}` ; Test : `#[cfg(test)]` de `tab_title.rs`, `tab_area.rs`.

**Interfaces :**
- Consumes : `SpaceDoc.infos`, `Tab::{title, label, unread}`, `close_guard::probe`,
  `gpui_kit::component::hover_card::HoverCard`.
- Produces :
  - `tab_title.rs` (en-tête : Orca `tab-title-resolution.ts:104-121`) : `pub(crate) struct TitleInput<'a> { title:
    Option<&'a str>, label: Option<&'a str>, osc: Option<&'a str>, cwd: Option<&'a str> }` ; `pub(crate) fn
    titles(tabs: &[TitleInput]) -> Vec<String>` : `title`, sinon `label`, sinon titre OSC du panneau actif, sinon nom
    du dossier (doublons dans l'ordre de la barre : « api », « api · 2 », « api · 3 »), sinon « Terminal N » (N =
    position dans la barre, à partir de 1).
  - Carte au survol : `HoverCard` à 600 ms (`TabStripTooltipProvider.tsx:4`), seulement si le titre est tronqué ;
    titre complet, dossier, « Commande en cours » si une sonde rend `Busy`, « 2 panneaux ». Rien qui ne soit aussi
    dans le libellé AccessKit.
  - Non-lu : pastille ambre sur l'onglet quand `unread` ; effacée par `activate` (même écriture retenue). Le titre de
    la fenêtre reste celui du panneau actif (J3).
  - `RenameTab` par la barre ou le menu pose `title` ; `ClearTabTitle` l'efface.
- [ ] **Step 1 : tests rouges** : `tab_title.rs` `title_order` (les quatre sources dans l'ordre ; deux `api` → `api`,
  `api · 2` ; aucune source en 3ᵉ position → « Terminal 3 ») ; `tab_area.rs` `bell_in_hidden_tab_shows_dot`
  (sonnerie dans l'onglet caché → pastille, `stored_doc` `unread` vrai ; activation → effacée, une écriture) ;
  `osc_title_of_parked_tab_updates` (titre OSC d'un terminal d'onglet sans vue → titre de l'onglet suit) ;
  `hover_card_only_when_truncated` (titre court : aucune carte après `advance_clock(600 ms)` ; titre long : carte).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : titres d'onglet, carte au survol, non-lu ».

### Task 10 : app — stationnement des onglets cachés (30 s, 4 chauds, 5 min)

**Files :** Create `crates/nyris-app/src/parking.rs` ; Modify `crates/nyris-app/src/{tab_area.rs,shell.rs,
settings.rs}` ; Test : `#[cfg(test)]` de `parking.rs`, `tab_area.rs`.

**Interfaces :**
- Consumes : `TabArea::park` / `unpark` (ex-`Workspace`, devenus par onglet), `TerminalView` détachée (`TerminalDetach`),
  `executor.now()` / `timer`, `Settings::root_value("tabs")`.
- Produces :
  - `parking.rs` (en-tête : Orca `terminal-hidden-view-parking.ts:11-17`) : `pub(crate) struct Policy { after:
    Duration, warm: usize, warm_for: Duration }` (`Policy::from_settings(&Settings)` : `tabs.park_after_s`, défaut
    30, 0 = jamais ; `warm` 4, `warm_for` 5 min) ; `pub(crate) fn to_park(hidden: &[(TabKey, Instant)], now:
    Instant, policy: &Policy) -> Vec<TabKey>` (caché depuis ≥ `after`, sauf les 4 cachés les plus récents de l'app
    s'ils le sont depuis < `warm_for`) ; `pub(crate) fn next_deadline(…) -> Option<Instant>`.
  - `Shell` garde une `TabArea` par espace visité (`areas: HashMap<SharedString, Entity<TabArea>>`) : `mount` ne
    jette plus l'espace quitté ; ses onglets deviennent cachés. Une seule minuterie par app, posée à la prochaine
    échéance (aucune boucle) ; un onglet stationné lâche ses vues ; au retour, `TerminalAttach` rend l'instantané
    (mécanique J2c2) et le focus va au panneau actif.
  - Un onglet chaud caché garde son flux sans être peint.
- [ ] **Step 1 : tests rouges** : `parking.rs` `policy_rules` (5 cachés depuis 31 s, 2 min, 3 min, 4 min, 6 min →
  stationnés : le plus ancien seul, plus le 6 min ; après 0 → aucun) ; `tab_area.rs` (faux démon qui note les
  méthodes reçues, horloge simulée) `hidden_tab_parks_after_30s` (onglet caché : vues gardées à 29 s, lâchées et
  `TerminalDetach` reçu après `advance_clock(31 s)` ; on revient → `TerminalAttach`, focus au panneau) ;
  `fifth_hidden_tab_parks_first` ; `left_space_follows_rule` (changer d'espace puis revenir dans les 30 s → mêmes
  vues, sans `TerminalAttach`) ; au démon réel `exit_zero_in_parked_tab_removes_it` (onglets A actif et B à un
  panneau, caché ; `advance_clock(31 s)` → vues de B lâchées (asserté) ; **puis** `exit 0\r` envoyé au terminal de B
  par la connexion du test (`terminal_input`) → l'onglet B disparaît du document, `active` reste A, `mru` purgé de B,
  le démon oublie le terminal (`TerminalList`)).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : stationnement des onglets cachés ».

### Task 11 : raccourcis, équivalents AZERTY, commandes, menu Fichier

**Ordre imposé : le test des frappes françaises (Step 1) passe avant toute liaison** (spec §5.10).

**Files :** Modify `crates/nyris-app/src/{keymap/mod.rs,keymap/defaults.rs,commands.rs,shell.rs,menus.rs,
tab_area.rs}`, `docs/superpowers/specs/2026-12-18-j1-design.md` (table §5.5) ; Test : `#[cfg(test)]` de
`keymap/mod.rs`, `keymap/defaults.rs`, `commands.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `KeybindingKeystroke::new_with_mapper`, `gpui::PlatformKeyboardMapper`, `Keystroke::{parse,
  should_match}`.
- Produces :
  - `uses_key_equivalents(os, keys)` : macOS seulement, chaque frappe sans Maj écrite et dont la touche est un
    chiffre avec ⌘ **ou** Ctrl, ou l'un de `[ ] { }` avec ⌘ (Alt permis) — `{` / `}` sont ⌘⇧[ / ⌘⇧] tels que macOS
    les livre.
  - Liaisons (frappes exactes ; « global » = sans contexte) :

    | Action | macOS | Linux | Windows | Contexte |
    |---|---|---|---|---|
    | `NewTerminal` (onglet) | `cmd-t` | `ctrl-shift-t` | `ctrl-shift-t` | global |
    | `CloseTab` | `cmd-w` | `ctrl-shift-w` | `ctrl-shift-w` | global (sans onglet : ferme la fenêtre) |
    | `ClosePane` | `cmd-w` | `ctrl-shift-w` | `ctrl-shift-w` | `Terminal` (inchangé : panneau, puis l'onglet avec son dernier) |
    | `CloseWindow` | `cmd-shift-w` | aucun | `alt-f4` | global |
    | `Quit` | `cmd-q` | `ctrl-shift-q` | aucun | global |
    | `NextTab` / `PrevTab` | `cmd-}` / `cmd-{`, `ctrl-pagedown` / `ctrl-pageup` | `ctrl-pagedown` / `ctrl-pageup` | idem | global |
    | `GoToTab1`…`9` | `ctrl-1`…`ctrl-9` | `alt-1`…`alt-9` | `alt-1`…`alt-9` | global |
    | `RenameTab` | `cmd-r`, `f2` (`TabBar`) | `f2` (`TabBar`) | idem | |
    | `MoveTabLeft` / `Right` | `alt-left` / `alt-right` | idem | idem | `TabBar` |
    | `CloseTab` (barre) | `delete`, `backspace` | `delete` | `delete` | `TabBar` |
    | `OpenTabMenu` | `shift-f10`, `menu` | idem | idem | `TabBar` |

    `NoAction` pour `delete`, `backspace`, `alt-left`, `alt-right`, `f2` dans `TabBarEdit` (champ de renommage) et
    `TabBarMenu`. ⌘[ ⌘] (panneaux) restent à J4b, ⌘⌥[ ] (même sorte) aussi.
  - `commands.rs` : `NextTab` « Onglet suivant », `PrevTab` « Onglet précédent », `GoToTab1..9` « Aller à
    l'onglet N » ; catégorie « Onglets » = **21** (10 de la tâche 8 + 2 + 9) ; « Terminal » = **23** (`NewTerminal`
    parti) ; « Fenêtre » inchangée (nom du code gardé, la spec dit « Fenêtres »).
  - `shell.rs` : `tab_actions(el, &Entity<TabArea>)` câble les actions ; `CloseTab` sans onglet, ou barre masquée
    (flottant, démon sans la capacité), → `CloseWindow` comme en J3 : jamais tous les terminaux d'un arbre nu fermés
    par ⌘W hors terminal.
  - `menus.rs` : Fichier = « Nouvel onglet » (`NewTerminal`), « Fermer l'onglet » (`CloseTab`), « Fermer la
    fenêtre » (`CloseWindow`) ; le reste des menus est J4d.
  - Table J1 §5.5 mise à jour (sens de ⌘T, ⌘W, ⌘⇧W, `alt-f4`).
- [ ] **Step 1 : test rouge d'abord, seul** : `keymap/mod.rs` `french_keystrokes_replay` — un `FrenchMapper` de test
  implémente `gpui::PlatformKeyboardMapper` avec les entrées de `com.apple.keylayout.French` utiles (`[`→`^`,
  `]`→`$`, `{`→`¨`, `}`→`*`, `1`→`&` … `9`→`ç`, `0`→`à` ; table Apache-2.0 de `gpui_platform_macos`
  `keyboard.rs:551-588`, créditée) et reproduit `map_key_equivalent` ; frappes **dérivées** des règles de
  `parse_keystroke` (`events.rs:440-487`), pas enregistrées : ⌘⇧ sur ^ → `cmd-¨`, ⌘⇧ sur $ → `cmd-*`, ⌘ sur ^ →
  `cmd-^`, ⌘ sur $ → `cmd-$`, Ctrl sur & → `ctrl-&`, ⌘⇧] US → `cmd-}`. Assertions (`Keystroke::should_match`
  contre `KeybindingKeystroke::new_with_mapper(parse(b), uses_key_equivalents(MacOs, b), &FrenchMapper)`) :
  `cmd-}` ↔ `cmd-*` vrai, `cmd-{` ↔ `cmd-¨` vrai, `ctrl-1` ↔ `ctrl-&` vrai, `cmd-[` ↔ `cmd-^` vrai, `cmd-shift-]`
  ↔ `cmd-*` **faux** et ↔ `cmd-}` (US) **faux** (d'où l'écriture `cmd-}`) ; avec un mapper identité (US) : `cmd-}` ↔
  `cmd-}` vrai. La ligne « ⌘⇧[ ] sous AZERTY » reste à la vérification manuelle.
- [ ] **Step 2 : tests rouges suivants** : `key_equivalents_only_for_cmd_digits_on_mac` renommé
  `key_equivalents_on_mac_only` (liaisons mappées = `cmd-0`…`cmd-9`, `ctrl-1`…`ctrl-9`, `cmd-{`, `cmd-}` ; aucune
  sous Linux et Windows) ; `defaults_cover_spec_table` (lignes `SPEC` de la table ci-dessus ; lignes `CloseWindow`,
  `Quit`, `NewTerminal` réécrites) ; `no_default_chord_shadows_a_single_key` ; `no_dead_keys_in_defaults` ;
  `alt_arrows_only_in_tab_bar` (`alt-left` / `alt-right` liés seulement dans `TabBar`, jamais dans un contexte où
  l'`Input` du kit les lie) ; `shell.rs` `close_pane_shortcut_beats_close_window` réécrit en
  `cmd_w_closes_pane_then_tab_then_window` (dans un terminal à deux panneaux : panneau ; puis l'onglet avec son
  dernier ; sans onglet hors terminal : fenêtre ; barre masquée, hors terminal : fenêtre, aucun terminal tué) ; `ctrl_digits_go_to_tabs_cmd_digits_to_spaces` ;
  `next_prev_tab_wrap` ; `commands.rs` décomptes « Onglets » 21, « Terminal » 23.
- [ ] **Step 3 :** rouge ; **Step 4 :** implémenter ; **Step 5 :** verts, portes ; commit « app : raccourcis des
  onglets, équivalents AZERTY ».

### Task 12 : reprise de bout en bout, bancs, notices

**Files :** Modify `crates/nyris-app/src/tab_area.rs` (tests), `crates/nyris-daemon/tests/persistence.rs`,
`docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : ceux ci-dessous.

**Interfaces :** aucune API nouvelle.
- [ ] **Step 1 : tests** :
  - `tab_area.rs` (démon réel) `tabs_resume_after_daemon_kill` : trois onglets dont un scindé, onglet 2 actif,
    panneau droit actif, un titre, une couleur, un épinglé ; `stop_daemon` (`kill`) puis `start_daemon` → après
    reconnexion, `stored_doc("main")` identique à avant, mêmes identifiants vivants, même onglet et panneau actifs,
    texte d'avant visible dans le panneau.
  - `persistence.rs` `tabs_survive_reboot` : document v2 de trois onglets écrit, démon **et** pty-host arrêtés
    (redémarrage simulé, comme `simulated_reboot_restores_with_separator`), relancés → `LayoutGet` identique,
    `TerminalList` rend les mêmes identifiants, `tabs::reconcile_doc` ne change rien, séparateur « Session
    précédente » présent.
  - Bancs `#[ignore]` chronométrés (chiffres au rapport final, jamais en CI) : `bench_warm_tab_switch` (≤ 16 ms) ;
    `bench_parked_tab_first_frame` (≤ 100 ms, 120×40, 5 000 lignes) ; `bench_paint_200_tabs` (≤ 4 ms) ;
    `bench_daemon_memory_per_terminal` (`Status.resident_bytes` avant / après un terminal plein 5 000 × 200,
    ≤ 20 Mio) ; mémoire de l'app par onglet stationné (≤ 4 Kio) et par vue chaude (≤ 8 Mio à 200×50) estimées et
    rapportées.
- [ ] **Step 2 :** `docs/features.md` : « Stationnement des terminaux des onglets cachés » coché ; « Tab bar per
  worktree » `[~]` (terminaux, épinglés, carte, titres ; autres sortes → J4b, J5–J12) ; « Session restore on
  relaunch » `[~]` (une fenêtre ; fenêtres → J4c) ; « Ctrl-Tab … next/prev » `[~]` (suivant / précédent ; Ctrl-Tab
  → J4b). `THIRD_PARTY_NOTICES.md` : Orca (`tab-order.ts`, `tab-width-rules.ts`, `tab-title-resolution.ts`,
  `TabHoverCard.tsx`, `TabStripTooltipProvider.tsx`, `terminal-hidden-view-parking.ts`, `TabColorPickerRow.tsx`,
  `middle-button-default-guard.ts`) ; gpui (Apache-2.0) : entrées de la table française reprises dans le test.
- [ ] **Step 3 :** portes, CI verte sur les trois OS.
- [ ] **Step 4 :** commit « onglets : reprise de bout en bout, bancs, notices ».

## Merge notes

J4a commence sur `j3-projets` **après** la fusion de J3c et J3d ; ces notes disent ce qu'ils auront changé dans les
fichiers que J4a touche (relevé : J3c voie B `git diff --stat`, plan J3d). Chaque implémenteur relit le fichier avant
d'y toucher et ne vise que des fonctions nommées, jamais des numéros de ligne.

- **`shell.rs`** : J3c ajoute `focus_lost` (`_observe: [Subscription; 4]`, `FOCUS_LOST`), les actions de dialogue
  (`NewWorkspace`, `DeleteWorkspace`, `RunSetup`, `CloneRepository`, `ProjectSettings`), les bras
  `SidebarEvent::{Pending, ReviewSetup, IgnoreSetup, Delete}`, `pub(crate) mod tests` avec `pub(crate) fn setup` ;
  J3d ajoute `.map(|el| sidebar::org::actions(el, cx))`, le bras `SidebarEvent::Drop` et `statuses::load`. Les
  tâches 6, 7, 8, 10, 11 gardent tout cela ; la tâche 6 ne déplace que connexion, reconnexion, registre et
  `ProjectsModel` (façade `shell.projects`, `Shell::connection`, `current_space` gardée : ~50 appels de `sidebar/*`).
- **`workspace.rs` → `tab_area.rs`** (tâche 8) : J3c ajoute `enter_on_cancel_keeps_the_pane` dans `close_tests`. Les
  chemins `crate::workspace::close_tests::fake_daemon_answering` (J3c : `sidebar/import.rs`,
  `sidebar/new_workspace.rs`) deviennent `crate::test_support::…` en tâche 7 ; `crate::workspace::Workspace`
  (`floating.rs`, `shell.rs`, `test_support.rs`) suit le renommage ; `s.workspace` (J3c `new_workspace.rs` tests)
  garde son nom de champ.
- **`keymap/defaults.rs`** : J3c ajoute `cmd-n` / `ctrl-shift-n` (`NewWorkspace`), `cmd-shift-backspace`
  (`DeleteWorkspace`), `delete` / `backspace` dans `Sidebar` ; J3d `alt-up` / `alt-down` dans `Sidebar` (+ `NoAction`
  dans `SidebarEdit` / `SidebarMenu`). La tâche 11 garde toutes leurs lignes `SPEC` et ne réécrit que `CloseWindow`,
  `Quit`, `NewTerminal`. Aucune frappe en collision (spec §5.10, revérifiée par `no_default_chord_shadows_a_single_key`).
- **`commands.rs`** : après J3c + J3d, « projets » vaut 47 (J3c 29 + J3d) ; J3d ajoute un second bloc `actions!` et
  `organisation_commands()` / `sidebar_commands()`. J4a : « Terminal » 24 → 23, « Onglets » 21 (nouveau), « projets »
  et « Fenêtre » inchangés. J4b et J4d additionneront à « Onglets » et « Fenêtre(s) » (spec §7).
- **`server.rs`** : J3c touche les tests de routage (`worktree_requests_are_routed`) ; J3d ajoute les bras 45–46 de
  `dispatch` et `mutates`. La tâche 3 ne touche que `CAPABILITIES`, `ClientCaps`, `ConnHandle`, `layout_name` et le
  bras `LayoutSet`.
- **`client.rs`** : J3d ajoute ses méthodes (`scan_folder`, `rank_update`) ; la tâche 1 ne touche que
  `named_layouts`, la tâche 7 une ligne du `Hello`.
- **`daemon.proto`** : J3d prend `Request` 45–46, `Response` 22 ; J4a ne touche que `Status`. `terminal.proto` : J4a
  seul. **Migration `0008`** : J4a seul (J3c `0007`, J3d aucune).
- **`nyris-daemon/Cargo.toml`** : J3c pose `[target.'cfg(windows)'.dependencies] windows-sys` (`Win32_Foundation`,
  `Win32_Security`, `Win32_System_JobObjects`) ; la tâche 5 ajoute `Win32_System_ProcessStatus` et
  `Win32_System_Threading` à cette liste.
- **`sidebar/model.rs`** : J3c le modifie (125 lignes) ; la tâche 6 ne change que son propriétaire (`Link`), pas son
  code.

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| Feuilles `view`, vues typées, « <Sorte> — disponible dans une version plus récente » (spec §5.2, §5.6) | J4b T1 ; un document J4b ouvert par J4a est illisible donc en lecture seule (jamais effacé) |
| Entrées de menu « Déplacer vers un split / une fenêtre » | J4b T3, J4c T4 |
| Ctrl-Tab, même sorte, ⌘[ ⌘], zoom du panneau | J4b T5, T6 (équivalents de touches déjà prévus pour ⌘[ ⌘]) |
| `ui.windows` lu et écrit, plusieurs fenêtres | J4c (J4a : nom accepté et filtré par le démon, jamais écrit) |
| Menus complets, barre d'état « Ressources », zoom d'interface, police dans `Terminal` | J4d |
| Nom de la commande en cours dans la confirmation et la carte | quand la sonde rendra le nom (J6) ; J4a liste les titres des panneaux occupés |
| Sortir d'un document illisible (« Réinitialiser la disposition ») | J4d (palette) ; aucun chemin en J4a |
| `defaultTabs` (spec §5.13) | J4b T7 |
| Catégorie « Fenêtre » renommée « Fenêtres » | J4d, avec ses commandes |

## Décisions du planificateur

1. **Le contrat entier en tâche 1** (champs 8–11 de `TerminalCreate` / `TerminalInfo`, `Status` 7–8, capacité,
   `ui.windows`, `doc_version`) alors que la spec range les champs en tâches 4 et 5 : l'étape 2 de `reconcile` v2 lit
   `TerminalInfo.tab_title` / `tab_color`, et les deux voies partent ainsi d'un contrat figé (modèle J3c T1).
2. **Voie A : 7 avant 6** : découper `SpaceDoc` dans `workspace.rs` d'abord garde ses tests verts sous leur nom ;
   `Link` déplace ensuite une boucle qui ne parle plus qu'à des `SpaceDoc`.
3. **Tâche 3 seule juste après 1**, avant les voies (spec : dans la voie démon) : la voie A a besoin d'un démon qui
   annonce `layout.tabs.v1` pour que ses tests au démon réel portent sur le v2.
4. **Le `Hello` annonce `layout.tabs.v1` en tâche 7b**, pas en tâche 1 : une app qui l'annoncerait sans savoir lire le
   v2 lèverait la garde du démon pour un client qui efface. D'où la tâche 2 après la fusion de A (en parallèle de
   8–11), comme le veut la spec.
5. **`Db::layout_set` inchangé** (30 appelants) : la garde lit `layout_get` sous le même verrou dans le bras
   `LayoutSet` ; `ConnHandle` porte les `ClientCaps` (`Copy`) pour donner le niveau du client à `dispatch`.
6. **Titre et couleur posés par un `UPDATE` après l'insertion** (`terminal_set_tab_hints`) plutôt qu'un argument de
   plus à `terminal_insert_in` et ses 12 appelants.
7. **Un arbre nu n'est réécrit en v2 qu'à une vraie modification** (document réconcilié ≠ document lu) : la spec dit
   « à la première modification » ; une simple lecture n'écrit rien.
8. **Document illisible en lecture seule avec son propre toast** (« Disposition illisible : laissée telle quelle,
   rien n'est enregistré ») ; la spec donne le même toast que « version plus récente », qui mentirait pour un JSON
   abîmé. Changement de J2a (qui l'écrasait au geste) voulu par la spec §5.2.
9. **⌘⇧[ ] écrits `cmd-{` / `cmd-}` avec équivalents de touches** (spec : `cmd-shift-[` / `]`, « avec ou sans
   Maj ») : macOS livre ⌘⇧] comme `cmd-}` (Maj retirée, `events.rs:478-487`), donc `cmd-shift-]` ne répondrait sur
   aucune disposition ; la table française de gpui envoie `{`→`¨` et `}`→`*`, exactement ce que livre ⌘⇧ sur les
   touches ^ et $. Le test des frappes (dérivées, pas enregistrées) le fixe ; Ctrl-PgSuiv / PgPréc reste le second
   chemin ; la vérification à la main garde sa ligne.
10. **⌘T place l'onglet en fin de barre** (Orca `insertTabIdIntoOrder` sans ancre), comme l'adoption ; épingler →
    fin des épinglés, désépingler → tête des autres (`partitionPinnedTabOrder`).
11. **Identifiant d'onglet `t-<identifiant du terminal>`** pour un onglet adopté ou créé avec son terminal (au lieu
    d'un UUIDv7 neuf) : deux clients qui adoptent le même orphelin convergent, et `nyris-runtime` ne prend pas `uuid`.
12. **« Terminal N » = position dans la barre**, doublons de dossier « api · 2 » dans l'ordre de la barre.
13. **Confirmation de fermeture d'onglet** : une seule, listant les titres des panneaux occupés (la sonde J2c1 ne
    rend pas le nom de la commande) ; un épinglé demande sa propre confirmation.
14. **Menu d'onglet réduit aux entrées J4a**, ▾ à « Nouveau terminal » et « Commandes rapides… » : pas de bouton mort.
15. **Lecture seule = aussi pour ⌘T** : aucun terminal créé (il serait adopté en onglet par un client J4 plus tard,
    mais l'utilisateur ne le verrait pas) ; le toast revient à chaque geste refusé.
16. **Catégorie « Fenêtre » gardée** (le code ; la spec écrit « Fenêtres ») ; `NewTerminal` passe dans « Onglets ».
    Décomptes J4a : « Onglets » 21, « Terminal » 23.
17. **Quitter sous Windows sans raccourci** (`alt-f4` ferme la fenêtre, dernière fenêtre = sortie, spec §5.10) ;
    Linux perd son raccourci de fermeture de fenêtre (gestionnaire de fenêtres).
18. **Fichier gagne « Nouvel onglet » et « Fermer l'onglet » dès J4a** (le menu montrait ⌘W pour « Fermer la
    fenêtre », devenu faux) ; le reste des menus reste à J4d.
19. **⌘W hors terminal quand la barre est masquée** (flottant, démon J3) ferme la fenêtre comme en J3 : sinon
    « Fermer l'onglet » tuerait tous les terminaux de l'arbre nu, invisible comme onglet.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J4 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- ⌘T, ⌘W dans un terminal puis dans la barre, ⌘⇧W ; Ctrl-1–9 (Ctrl-& …) avec Mission Control réglé sur plusieurs
  bureaux et « Passer au bureau N » activé puis désactivé ; ⌘⇧[ ⌘⇧] sous AZERTY (touches ^ et $) et Ctrl-PgSuiv /
  PgPréc ; F6 jusqu'aux onglets puis ←/→, Alt-←/→, F2, Suppr, Maj-F10.
- Glisser un onglet dans la barre (épinglés respectés) ; clic milieu ; couleur (thèmes clair et sombre) ; carte au
  survol d'un titre long.
- Changer d'onglet puis ⌘Q aussitôt : l'onglet rouvert est le dernier ; `nyris daemon stop` ; redémarrage de la
  machine avec trois onglets dont un scindé.
- Mise à jour avec un démon J3 encore lancé : barre masquée, ⌘T scinde, toast et « Redémarrer le démon » ; puis
  onglets disponibles.
- 30 onglets avec `yes | head -c 50M` : mémoire de l'app (Moniteur d'activité) avant et après 30 s.
- VoiceOver sur la barre d'onglets.
