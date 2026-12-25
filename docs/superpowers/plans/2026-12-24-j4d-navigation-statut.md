# J4d — Palette de saut, barre d'état, menus : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J4 compte quatre plans, **J4a → (J4b ∥ J4d) → J4c** (spec §7). **J4d** (ce plan, 7 tâches) part de
`j3-projets` **après la fusion de J4a**, en parallèle de J4b : palette de saut ⌘J, lecture paresseuse des documents
`ws:`, barre d'état à éléments avec « Ressources », menus Fichier / Affichage / Fenêtre, zoom de l'interface (la police
passe dans le contexte `Terminal`), historique des espaces sur `MouseButton::Navigate`, touche morte du menu macOS.
J4d ne touche ni le glisser ni la mécanique de `TabArea` (spec §7) ; il en lit l'état.

**Goal :** ⌘J saute à un espace, un projet, un groupe ou un onglet ouvert de n'importe quel espace et crée un espace
depuis la saisie ; ⌘= / ⌘- / ⌘0 zooment l'interface hors d'un terminal et la police dans un terminal ; la barre d'état
montre « 14 terminaux · 3 affichés · démon 310 Mo » et se règle au clic droit ; les boutons précédent / suivant de la
souris parcourent les espaces visités ; ^ puis e, menus ouverts, ne plante pas Nyris sous macOS 27.

**Architecture :** aucune ligne de démon ni de protocole : `Status` 7–8 sont livrés par J4a T5. La palette est un
modèle pur (`jump/model.rs`, candidats → sections) sous une vue gpui-kit `Command` (`jump/mod.rs`) ; ses documents
viennent du registre de `Link` (J4a), complété à l'ouverture par `Link::load_docs`. Le zoom passe par la taille de
police du thème (`Theme::update`), seule valeur que la `Root` de gpui-kit recopie dans `rem_size` à chaque image, et par
`nyris_ui::zoom::scaled` pour les hauteurs fixes. La barre d'état devient `status_bar.rs` ; le relevé de 5 s vit dans
`Link` (un par app). L'historique est une pile pure par fenêtre (`history.rs`), tenue par `Shell`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`command::{Command, CommandGroup, CommandItem,
CommandState}`, `Theme`), `serde_json`. **Aucun crate nouveau dans `Cargo.lock`** : seule la tâche 7, si la sonde
plante, ajoute `objc2 = "0.6.5"` (macOS), déjà dans l'arbre via `gpui_platform_macos`, même version.

**Spec :** `docs/superpowers/specs/2026-12-24-j4-onglets-splits-fenetres-design.md` (révision `35fa28d`) : §3 (gpui
« autres », dépendances, licences, AZERTY), §5.3 « Ressources » (lecture de `Status` 7–8), §5.4 (`SpaceDoc` chargé par
la palette), §5.8 « Zoom de l'interface », §5.10 (lignes « Palette », « Affichage » et police de la table, commandes
« Fenêtres », menus, touche morte), §5.11 (historique, palette ⌘J), §5.12 (barre d'état), §5.14 (palette), §6 (lignes
de J4d), §7 « J4d » et « À la fusion de J4b et J4d », §8 (palette, barre d'état, menu, balayage, zoom), §9 décision 12.
Plan dont J4d consomme les interfaces : `2026-12-24-j4a-socle-onglets.md` (tâches 6, 7, 8, 9, 10, 11).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : `src/renderer/src/components/cmd-j/
palette-section-render-cap.ts` (50, +20), `components/worktree-jump/` (sections, onglets et espaces récents, ligne de
création), `src/main/menu/register-app-menu.ts`, `src/main/menu/app-menu-window.ts`, `native/macos-menu-dead-key/
{menu-dead-key.m,probe-menu-dead-key.m}`, `components/status-bar/composition/StatusBarVisibilityMenu.tsx`. Chaque fichier
qui reprend une valeur ou une règle le dit dans son en-tête ; notices en tâche 4.

## Carte du parallélisme

Ordre : **5 → 6 → 2 → 1 → 3 → 4**, et **7** à part.

| Voie | Tâches | Fichiers touchés |
|---|---|---|
| **app** (une seule voie lourde ; J4b est l'autre) | 5, 6, 2, 1, 3, 4 | `nyris-ui/src/{zoom.rs,lib.rs}`, `nyris-app/src/{jump/,status_bar.rs,history.rs,shell.rs,commands.rs,menus.rs,main.rs,settings.rs,daemon_link.rs,space_doc.rs,floating.rs,tab_bar.rs,keymap/{defaults.rs,mod.rs},sidebar/{card.rs,view.rs,new_workspace.rs}}`, `docs/` |
| **macOS** (légère) | 7 | `nyris-app/src/dead_key.rs`, `nyris-app/tests/menu_dead_key.rs`, `nyris-app/Cargo.toml`, une ligne de `main.rs` |

- **Pas de voie démon** : J4d n'ajoute ni champ, ni requête, ni migration ; `resident_bytes` et `terminals_live` sont
  posés par J4a T5.
- **Voie app séquentielle** : presque chaque tâche touche `shell.rs`, `commands.rs`, `keymap/defaults.rs`. 5 d'abord
  (les touches ⌘= / ⌘- / ⌘0 changent de sens, la catégorie « Fenêtres » naît) ; 6 avant 1 (la palette lit l'ordre
  d'activation de l'historique) ; 2 avant 1 (la palette attend ses documents) ; 4 en dernier (les menus rassemblent
  les actions de 1, 3, 5).
- **Tâche 7 en parallèle** : elle ne partage avec la voie app qu'une ligne de `main.rs`, posée à la fusion. Elle
  compte comme agent léger : J4b et la voie app restent les deux lourds (règle de la machine).

**Numéros** : J4d n'en prend aucun. Libres après J4 : `Request` 47, `Response` 23, `Event` 12, `TerminalCreate` 10,
`TerminalInfo` 12, `Status` 9, migration `0009`.

**Fichiers que J4d crée** : `crates/nyris-ui/src/zoom.rs`, `crates/nyris-app/src/{jump/mod.rs,jump/model.rs,
status_bar.rs,history.rs,dead_key.rs}`, `crates/nyris-app/tests/menu_dead_key.rs`. **Partagés avec J4b** :
`keymap/defaults.rs`, `keymap/mod.rs` (tests), `commands.rs`, `shell.rs`, `tab_bar.rs` (une ligne) ; **avec J3c** :
`sidebar/new_workspace.rs` (signature d'`open`) ; voir « Merge notes ».

## Global Constraints

Repris de la spec §3 (mot pour mot pour ce qui touche J4d) :

- « **J4 n'ajoute aucune requête, réponse ni événement** (§5.3) ; il prend `TerminalCreate` 8–9, `TerminalInfo` 10–11,
  `Status` 7–8 et la migration `0008`. `Request` 47, `Response` 23 et `Event` 12 restent libres pour J5. »
- « **Aucune dépendance nouvelle** : `TabBar` vit dans gpui-component (`tab/tab_bar.rs:52`) et enveloppe
  `gpui_base::Tabs` (rôles AccessKit `TabList` / `Tab`) ; il s'atteint par `gpui_kit::component::…`, déjà employé
  (`shell.rs:14`). »
- « **gpui 0.3.0, autres** : pas de geste à deux doigts sur macOS ; `MouseButton::Navigate` vient du balayage à **trois
  doigts ou de la Magic Mouse** (`NSEventType::Swipe`) et des boutons 3/4 (`events.rs:223-248`) (§5.11).
  `Window::window_bounds()`, `Context<T>::observe_window_bounds(window, cb)`, `PlatformDisplay::uuid()`,
  `WindowOptions.display_id`, `set_rem_size`, `on_modifiers_changed` existent. »
- « **Licences** : comportements et valeurs d'Orca crédités dans `THIRD_PARTY_NOTICES.md` (largeurs d'onglet,
  couleurs d'onglet, zones de dépôt, délais de stationnement, ordre des titres, règles de restauration des
  fenêtres) ; aucun fichier d'Orca repris tel quel. »
- « **Machine du propriétaire** : macOS 27, AZERTY. ⌘+chiffre passe par les équivalents de touches
  (`keymap::uses_key_equivalents`) ; J4 l'étend (§5.10). »
- Valeurs fixées par la spec : palette — champ vide « Onglets récents » (6, l'onglet courant omis) puis « Espaces
  récents » (5) ; 50 lignes par section, « Voir plus » +20 ; requête ≤ 2 Kio ; Ctrl-N / Ctrl-P ; Tab ouvre le filtre
  par projet ; ligne « Créer l'espace « <saisie> » » ; actions rapides « Nouvel onglet de terminal », « Nouvel
  espace », « Supprimer l'espace » ; liste figée pendant que la palette est ouverte. Zoom : pas de 10 %, de 70 % à
  200 %, réglage `ui.zoom` de `settings.json`, commun à toutes les fenêtres. Barre d'état : masqués dans
  `status_bar.hidden`, « Ressources » relu par `GetStatus` toutes les 5 s tant qu'il est visible, infobulle chauds /
  stationnés / plafond `terminal.max_terminals`. Historique : pile de 50 par fenêtre, aucun raccourci clavier.
  Raccourcis : `cmd-j` / `ctrl-shift-j` ; `cmd-=`, `cmd--`, `cmd-0` hors terminal (`ctrl-=`, `ctrl--`, `ctrl-0`
  ailleurs), la police dans le contexte `Terminal`.

Règles du dépôt et de la machine (reprises de J4a) :

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane` de Zed (GPL),
  ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca` (données réelles
  du propriétaire) ; le dire à chaque sous-agent. Orca (MIT, clone local) et les sources de gpui dans
  `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; un document n'a qu'un écrivain dans
  l'app (son `SpaceDoc`). **Jamais d'écriture d'un document en lecture seule**, même au geste.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-ui` (crate bibliothèque) en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`,
  `test_support::Daemon`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec
  échéance (`harness::wait`, `test_support::until`), horloge simulée (`cx.executor().advance_clock`) pour les délais.
  **Jamais `MinimizeWindow` ni `ZoomWindow` envoyés dans un test** : `TestWindow::{minimize, zoom}` sont
  `unimplemented!()` (gpui `platform/test/window.rs:573-579`).
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()`, ambre `#e0a458`
  réservé au focus clavier et au non-lu.
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; équivalents de touches décidés par
  `keymap::uses_key_equivalents` seul (jamais un booléen écrit à la main).
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` (tests sans tête ; la sonde de la tâche 7 est un binaire de test) ;
  aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Zoom perdu au premier changement de thème** : la `Root` de gpui-kit recopie `theme.font_size` dans `rem_size` à
   chaque image (`gpui-component root.rs:981`), et un `Theme::change` (Clair / Sombre / Système, rechargement de
   `themes_dir`) réécrit `font_size` depuis les jetons. L'utilisateur à 150 % qui bascule en thème sombre doit rester
   à 150 % → `zoom_survives_theme_change`, `rem_follows_zoom` (Task 5).
2. **Ouvrir ⌘J sur trente espaces** ne doit ni écrire trente documents ni montrer le toast de lecture seule d'un
   espace qu'on ne regarde pas → `palette_load_writes_nothing_for_clean_docs`,
   `palette_load_shows_no_read_only_toast` (Task 2).
3. **Une ligne de la palette qui ouvre un dialogue** (« Créer l'espace … », « Supprimer l'espace ») : les dialogues de
   J3c ne s'ouvrent pas tant qu'un dialogue est actif (`has_active_dialog`), et la palette en est un. Rien ne doit se
   perdre en silence → `create_row_opens_prefilled_dialog`, `delete_action_opens_delete_dialog` (Task 1).
4. **Précédent de la souris au-dessus d'un terminal, vers un espace supprimé** : le terminal ne doit ni manger le
   bouton ni le rapporter au programme, et l'historique saute l'espace disparu →
   `navigate_over_pane_walks_history`, `navigate_skips_forgotten_space` (Task 6).
5. **La garde de la touche morte n'avale aucun vrai raccourci** : sous la garde, ⌘C atteint encore son entrée de menu
   → sonde `menu_dead_key`, mode `guarded` (Task 7).

---

### Task 5 : zoom de l'interface, police dans `Terminal`, catégorie « Fenêtres »

**Files :** Create `crates/nyris-ui/src/zoom.rs` ; Modify `crates/nyris-ui/src/lib.rs`, `crates/nyris-app/src/{main.rs,
menus.rs,settings.rs,commands.rs,shell.rs,floating.rs,tab_bar.rs,keymap/defaults.rs,keymap/mod.rs,sidebar/card.rs,
sidebar/view.rs}`, `docs/superpowers/specs/2026-12-18-j1-design.md` (table §5.5) ; Test : `#[cfg(test)]` de `zoom.rs`,
`settings.rs`, `shell.rs`, `keymap/{defaults.rs,mod.rs}`, `commands.rs`.

**Interfaces :**
- Consumes : `gpui_kit::component::Theme::{global, update}`, `menus::{save_settings, show_toast, AppSettings}`,
  `Settings::{root_value, set_root_value}` (J3c T11), `settings::show_warnings`, `Shell::font_size` (gestionnaires
  `FontSize*` gardés sur la racine).
- Produces :
  - `nyris_ui::zoom` (crate bibliothèque) : `pub const MIN: f32 = 0.7; pub const MAX: f32 = 2.0; pub const STEP: f32 =
    0.1;` ; `pub fn step(current: f32, delta: Option<i32>) -> f32` (`None` → 1,0 ; sinon `current + delta × STEP`
    arrondi au dixième puis borné) ; `pub fn set_ui_zoom(factor: f32, cx: &mut App)` ; `pub fn ui_zoom(cx: &App) -> f32`
    (1,0 sans réglage) ; `pub fn scaled(px: f32, cx: &App) -> Pixels` (`px × ui_zoom`).
  - Mécanique (la signature ne la fixe pas) : global `UiZoom { factor: f32, base: Pixels, applied: Pixels }` ;
    `set_ui_zoom` prend `base` = `font_size` du thème au premier appel, pose `applied = base × factor` par
    `Theme::update` (vérifié : `update` appelle `edit` avec `reload_mode = false` et ne recharge pas le thème quand
    le mode ne change pas, gpui-component `theme/mod.rs:308-350`). Un `cx.observe_global::<Theme>` posé dans `nyris_ui::init` : si `font_size != applied`, le thème
    vient d'être réappliqué → `base = font_size`, `applied = base × factor`, `Theme::update` ; au passage suivant
    `font_size == applied`, rien (pas de boucle). Jamais `window.set_rem_size` (la `Root` l'écrase à chaque image).
  - `settings.rs` : `pub fn ui_zoom(&self) -> (f32, Vec<String>)` lit `ui.zoom` (nombre ; hors 0,7–2 → borné,
    avertissement « ui.zoom : {v} ramené à {borne} » ; non nombre → 1,0, avertissement « ui.zoom : valeur invalide
    ({v}), défaut gardé ») ; `pub fn set_ui_zoom(&mut self, zoom: Option<f32>)` (`None` retire la clé, les autres
    sous-clés de `ui` restent ; écrit au dixième, entier sans `.0`, comme `set_terminal_font_size`) ;
    `show_warnings` ajoute ces avertissements.
  - `main.rs` : `nyris_ui::zoom::set_ui_zoom(settings.ui_zoom().0, cx)` juste après `nyris_ui::init`, avant la fenêtre.
  - `commands.rs` : `ZoomIn` « Zoom avant », `ZoomOut` « Zoom arrière », `ZoomReset` « Taille réelle »
    (mots-clés « interface », « agrandir » / « réduire » / « 100 % ») ; la catégorie « Fenêtre » devient
    **« Fenêtres »** (`ToggleSidebar`, `CloseWindow`, puis ces trois).
  - `menus.rs` : gestionnaires globaux `ZoomIn` / `ZoomOut` / `ZoomReset` → `fn zoom_ui(delta: Option<i32>, cx: &mut
    App)` : `step`, `set_ui_zoom`, `cx.refresh_windows()`, enregistrement (`ui.zoom` retiré à 1,0 ; rien d'écrit si
    la valeur ne change pas ; échec → toast « Zoom non enregistré », comme le thème).
  - Liaisons (frappes exactes) :

    | Action | macOS | Linux, Windows | Contexte |
    |---|---|---|---|
    | `ZoomIn` | `cmd-+` puis `cmd-=` (le dernier s'affiche) | `ctrl-+`, `ctrl-=` | global |
    | `ZoomOut` | `cmd--` | `ctrl--` | global |
    | `ZoomReset` | `cmd-0` | `ctrl-0` | global |
    | `FontSizeIncrease` / `Decrease` / `Reset` | mêmes frappes | mêmes frappes | **`Terminal`** (était global) |

  - Hauteurs fixes passées par `zoom::scaled` partout où elles taillent ou placent un élément :
    `shell::STATUS_BAR_HEIGHT` (24), `sidebar::card::{HEADER_HEIGHT, CARD_HEIGHT, COMPACT_HEIGHT}` (26, 44, 28),
    `floating::HEADER_HEIGHT` (28) et le calcul des bornes du flottant (`floating.rs:146-147`), la hauteur de la barre
    d'onglets (32, `tab_bar.rs` de J4a, une ligne). La barre de titre (`TITLE_BAR_HEIGHT` de gpui-kit, feux de
    macOS) reste fixe.
  - Table J1 §5.5 : ⌘= / ⌘- / ⌘0 = zoom de l'interface hors terminal, police dans un terminal.
- [ ] **Step 1 : tests rouges**
  - `zoom.rs` : `step_bounds_and_rounding` (`step(1.0, Some(1)) == 1.1` ; trois pas depuis 1,0 `== 1.3` exactement ;
    `step(2.0, Some(1)) == 2.0` ; `step(0.7, Some(-1)) == 0.7` ; `step(1.95, Some(1)) == 2.0` ; `step(1.4, None) ==
    1.0`) ; `zoom_survives_theme_change` (GPUI : `base` lu ; `set_ui_zoom(1.5)` → `font_size == base × 1.5` ;
    `set_theme_choice(Dark)` puis `Light` → toujours `base × 1.5` ; `set_ui_zoom(1.0)` → `base`) ; `rem_follows_zoom`
    (fenêtre avec `Root`, `set_ui_zoom(1.1)`, une image → `window.rem_size() == base × 1.1`).
  - `settings.rs` : `ui_zoom_read_and_clamped` (absent → (1,0, []) ; `5` → 2,0 et un avertissement contenant
    « ui.zoom » ; `"x"` → 1,0 et un avertissement ; `1.3` → 1,3) ; `ui_zoom_write_keeps_ui_subkeys`
    (`{"ui":{"autre":1}}`, `set_ui_zoom(Some(1.2))` → `{"ui":{"autre":1,"zoom":1.2}}` ; `None` → `{"ui":{"autre":1}}`).
  - `shell.rs` : `cmd_eq_outside_terminal_zooms_ui` (focus dans la liste de la barre de gauche, `secondary-=` →
    `ui_zoom == 1.1`, `settings.json` `ui.zoom == 1.1`, `terminal.font_size` absent, métriques de cellule du
    panneau inchangées ; un `Resize` peut suivre, la zone ayant rétréci) ;
    `font_size_commands_save_and_resize` gardé sous son nom, avec une assertion de départ « le focus est dans le
    panneau » ; `secondary_0_resets_zoom_and_removes_key` (zoom 1,2 → `secondary-0` hors terminal → 1,0, clé `ui.zoom`
    retirée) ; `status_bar_height_scales` (`set_ui_zoom(2.0)`, une image → bornes de `status-bar` hautes de 48 px).
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (lignes `SPEC` de la table ci-dessus, les quatre lignes de
    police passées à `Some("Terminal")`) ; `font_bindings_only_in_terminal` (chaque frappe de `FontSize*` a le
    contexte `Terminal` ; `ZoomIn` / `ZoomOut` / `ZoomReset` aucun). `keymap/mod.rs` : la liste attendue de
    `key_equivalents_on_mac_only` compte `cmd-0` deux fois (`ZoomReset`, `FontSizeReset`).
  - `commands.rs` : `every_command_has_label_and_category` : « Fenêtres » == 5, aucune commande en « Fenêtre ».
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : zoom de l'interface, police dans le terminal ».

### Task 6 : historique des espaces par fenêtre, `MouseButton::Navigate`

**Files :** Create `crates/nyris-app/src/history.rs` ; Modify `crates/nyris-app/src/{main.rs (mod),shell.rs,
commands.rs}` ; Test : `#[cfg(test)]` de `history.rs`, `shell.rs`, `commands.rs`.

**Interfaces :**
- Consumes : `Shell::{activate_workspace, current_space}`, `Shell.projects` (instantané : `gone_at`).
- Produces :
  - `history.rs` : `pub(crate) const HISTORY_LEN: usize = 50;` ; `#[derive(Default)] pub(crate) struct History { back:
    Vec<String>, forward: Vec<String> }` (`""` = « Hors projet ») ; `fn visit(&mut self, from: &str, to: &str)`
    (`from == to` : rien ; `from` empilé sauf s'il est déjà au sommet ; plus de 50 → le plus ancien tombe ; `forward`
    vidé) ; `fn back(&mut self, current: &str, alive: impl Fn(&str) -> bool) -> Option<String>` (dépile jusqu'au
    premier vivant, les morts jetés ; `current` va sur `forward`) ; `fn forward(…)` (symétrique) ; `fn recent(&self,
    current: &str) -> Vec<String>` (du plus récent au plus ancien, sans doublon, sans `current` ; lu par la tâche 1).
  - `Shell.history: History` ; `activate_workspace` appelle `visit(ancien, nouveau)` quand l'espace change
    réellement, sauf pendant un pas d'historique ; `pub(crate) fn history_step(&mut self, back: bool, window, cx)`
    (`alive` : `""`, ou un espace de l'instantané sans `gone_at` ; rien à faire → rien).
  - Racine de `Shell` : `capture_any_mouse_down` ; `MouseButton::Navigate(Back | Forward)` → `history_step` puis
    `cx.stop_propagation()` (phase de capture : un terminal ne voit jamais ces boutons) ; les autres boutons passent.
  - `commands.rs` : `HistoryBack` « Revenir à l'espace précédent », `HistoryForward` « Avancer dans l'historique des
    espaces » (« Fenêtres », sans raccourci : ⌘⌥← / → est « région », J1).
- [ ] **Step 1 : tests rouges**
  - `history.rs` : `visit_back_forward` (A → B → C ; `back` → B, `back` → A, `forward` → B ; `visit(B, D)` vide
    `forward`) ; `cap_at_50` (60 visites → `back.len() == 50`, le plus ancien absent) ; `skips_gone_spaces` (A → B →
    C, B mort : `back` depuis C → A, B retiré) ; `no_duplicate_on_top` ; `recent_order` (A → B → A → C, courant C →
    `[A, B]`).
  - `shell.rs` (harnais à deux espaces de J3b) : `navigate_over_pane_walks_history` (espace A puis B ; le panneau de B
    reçoit `\e[?1000h` (rapports de souris actifs) ; pointeur dessus, `simulate_mouse_down(Navigate(Back))` → espace
    A, aucun octet envoyé au terminal ; `Forward` → B) ;
    `navigate_skips_forgotten_space` (A → B → C, B oublié dans l'instantané → `Back` depuis C → A).
  - `commands.rs` : « Fenêtres » == 7 ; `every_command_is_wired` vert.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : historique des espaces, boutons précédent et suivant ».

### Task 2 : lecture paresseuse des documents `ws:`, disposition illisible réinitialisée

**Files :** Modify `crates/nyris-app/src/{daemon_link.rs,space_doc.rs,shell.rs,commands.rs}` ; Test : `#[cfg(test)]`
de `daemon_link.rs`, `space_doc.rs`.

**Interfaces :**
- Consumes (J4a) : `Link::{doc, connection}`, registre `Link.docs` (Amendement (relecture finale J4a) : champ privé ; cette
  tâche ajoute `pub(crate) fn docs(&self) -> impl Iterator<Item = (&SharedString, &Entity<SpaceDoc>)>`, en lecture
  seule, que la palette de la tâche 1 lit ; `load_docs`, dans `daemon_link.rs`, lit le champ directement et
  n'appelle pas `Link::doc`, qui réaffiche le document et le rattache), `SpaceDoc::{connected, doc, format, read_only}`,
  `ReadOnly::{TooNew, Unreadable, OldDaemon}`, `Format::{Bare, V2}`, `DocEvent::ReadOnly`, `tabs::{reconcile_doc,
  to_json_doc}`, `layout::{reconcile, to_json, workspace_layout}`, `Connection::{terminal_list, layout_set_in}`,
  `menus::show_toast`, `test_support::fake_daemon_answering`.
- Produces :
  - `pub(crate) const PALETTE_LOAD_WAIT: Duration = Duration::from_millis(300);` (`jump/mod.rs`, tâche 1, la lit).
  - `Link::load_docs(&mut self, spaces: &[(String, String)], cx) -> Task<()>` (`(nom, dossier)`) : crée les `SpaceDoc`
    absents du registre par le même chemin que `Link::doc`, lance leurs chargements ensemble, se résout quand tous ont
    fini ; déjà présents : rien ; hors ligne : prête tout de suite. Les documents restent ensuite au registre et suivent
    `LayoutChanged` (mécanique J4a).
  - Règles : un document chargé ainsi n'écrit que si `reconcile_doc` le change (décision 7 de J4a) ; son
    `DocEvent::ReadOnly` ne fait aucun toast tant qu'aucune `TabArea` ne le montre (la souscription aux toasts reste
    celle de l'espace affiché).
  - `SpaceDoc::reset(&mut self, cx) -> Task<Result<(), String>>` : seulement en `ReadOnly::Unreadable` ; sinon
    `Err("La disposition de cet espace est lisible : rien à réinitialiser")` (`None`), `Err("Disposition d'une version
    plus récente : mettez Nyris à jour")` (`TooNew` : le démon la refuserait), `Err("Démon trop ancien : redémarrez le
    démon")` (`OldDaemon`). `terminal_list` relu, terminaux de l'espace ; `V2` → `reconcile_doc(None, …)`, `Bare` →
    `layout::reconcile(None, …)` ; écrit avec `expected_version` = version courante ; `conflict` → `Err("La disposition
    a changé : réessayez")` ; succès → `read_only = None`, rechargement. Aucun terminal tué.
  - `commands.rs` : `ResetLayout` « Réinitialiser une disposition illisible… » (« Général », sans raccourci) ;
    gestionnaire sur la racine de `Shell` : vise l'espace affiché ; confirmation « Réinitialiser la disposition ? »,
    « Les onglets de cet espace sont reconstruits, un par terminal vivant. Aucun terminal n'est fermé ; le document
    illisible est remplacé. », « Annuler » / « Réinitialiser » ; erreur → toast avec le texte de l'`Err`. Le toast
    `Unreadable` de J4a gagne le bouton « Réinitialiser… » qui lance `ResetLayout`.
- [ ] **Step 1 : tests rouges** (faux démon qui note les requêtes)
  - `load_docs_reads_each_missing_doc_once` (`main` et `ws:a` déjà au registre, `load_docs` de `main`, `ws:a`, `ws:b`,
    `ws:c` → `LayoutGet` de `ws:b` et `ws:c` seulement ; second appel → aucune requête).
  - `palette_load_writes_nothing_for_clean_docs` (deux documents v2 sans orphelin → aucun `LayoutSet`).
  - `palette_load_shows_no_read_only_toast` (`ws:b` vaut `{"v":3,"tabs":[]}` → aucun toast après `load_docs` ; activer
    l'espace b → un toast « version plus récente »).
  - `loaded_doc_follows_layout_changed` (`LayoutChanged` de `ws:b` avec un onglet de plus → `doc().tabs.len()` + 1).
  - `reset_rewrites_unreadable_doc` (`ws:b` vaut `"{"`, deux terminaux vivants de l'espace → `reset` : un `LayoutSet`
    v2 à deux onglets, aucun `TerminalKill`, `read_only == None`).
  - `reset_refused_unless_unreadable` (document lisible → `Err`, aucun `LayoutSet` ; `"v":3` → `Err`, aucun
    `LayoutSet`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : documents des espaces lus à la demande, réinitialisation d'une disposition illisible ».

### Task 1 : palette de saut ⌘J

**Files :** Create `crates/nyris-app/src/jump/{mod.rs,model.rs}` ; Modify `crates/nyris-app/src/{main.rs (mod),
shell.rs,commands.rs,keymap/defaults.rs,sidebar/new_workspace.rs,sidebar/view.rs}`,
`docs/superpowers/specs/2026-12-18-j1-design.md` (⌘J) ; Test : `#[cfg(test)]` de `jump/{model.rs,mod.rs}`,
`sidebar/new_workspace.rs`, `keymap/defaults.rs`, `commands.rs`.

**Interfaces :**
- Consumes : tâche 2 `Link::load_docs`, `Link::docs` (Amendement (relecture finale J4a) : accesseur ajouté par la
  tâche 2, `Link.docs` étant privé), `PALETTE_LOAD_WAIT` ; tâche 6 `History::recent` ; J4a `SpaceDoc::{doc,
  activate, infos}`, `tabs::{Doc, Tab}`, `tab_title::{TitleInput, titles}`, `TabArea::activate`,
  `Shell::{activate_workspace, current_space}` ; J3b `sidebar::plan::label` ; J3c `new_workspace::open`,
  `delete::delete_workspace`, `NewWorkspace` ; `palette::fuzzy::score` ; gpui-kit `Command`, `CommandGroup`, `CommandItem`,
  `CommandState::{selected_index, set_selected_index, matched_count}` (les actions `SelectUp` / `SelectDown` du kit
  sont `pub(crate)` : Ctrl-N / Ctrl-P passent par les nôtres).
- Produces — `jump/model.rs` (pur ; en-tête : Orca `palette-section-render-cap.ts`, `worktree-jump/`) :
  - `pub(crate) const RECENT_TABS: usize = 6; RECENT_SPACES: usize = 5; SECTION_CAP: usize = 50; MORE_STEP: usize =
    20; MAX_QUERY: usize = 2048;`
  - `pub(crate) struct SpaceItem { id: String, label: String, project_id: String, project: String, keywords:
    Vec<String> }` (`id` `""` = « Hors projet » ; mots-clés : branche, nom du dossier, projet) ; `TabItem { space:
    String, space_label: String, tab: String, title: String, dir: String, project_id: String }` ; `ProjectItem { id,
    name, group_id }` ; `GroupItem { id, path, parent }` (`path` « Work › Nested »).
  - `pub(crate) struct Candidates { spaces: Vec<SpaceItem>, recent_spaces: Vec<String>, projects: Vec<ProjectItem>,
    groups: Vec<GroupItem>, tabs: Vec<TabItem>, current_tab: Option<(String, String)> }`.
  - `pub(crate) fn candidates(snap: &v1::ProjectSnapshot, docs: &[(String, Doc, Vec<String>, Vec<String>)], history:
    &[String], current_space: &str) -> Candidates` (documents : `(espace, Doc, titres, dossiers)` dans l'ordre de la
    barre) : espaces disparus (`gone_at`) et projets masqués (`hidden_at`) exclus ; `recent_spaces` = `history` (« Hors
    projet » compris s'il y figure) puis les autres par `last_activity_at` décroissant, sans l'espace courant ; `tabs` dans l'ordre :
    espace courant, puis `recent_spaces`, puis les autres ; dans un espace, `mru` du plus récent au plus ancien, puis
    les onglets absents de `mru` dans l'ordre de la barre.
  - `pub(crate) enum Filter { All, Project(String), Group(String) }` ; `pub(crate) fn filters(c: &Candidates) ->
    Vec<Filter>` (`All` puis les projets par nom : ce que Tab / Maj-Tab parcourent en boucle).
  - `pub(crate) enum QuickAction { NewTab, NewSpace, DeleteSpace { id: String, name: String } }` : `label()`
    « Nouvel onglet de terminal », « Nouvel espace… », « Supprimer l'espace « <nom> »… » ; `DeleteSpace` vise toujours
    l'espace affiché, nommé dans le libellé, et n'existe pas sur « Hors projet ». J4c ajoute « Ouvrir dans une
    nouvelle fenêtre ».
  - `pub(crate) enum Kind { RecentTabs, RecentSpaces, Create, Spaces, Projects, Groups, Tabs, Actions }` ;
    `heading()` : « Onglets récents », « Espaces récents », « » (sans titre), « Espaces », « Projets », « Groupes »,
    « Onglets ouverts », « Actions ».
  - `pub(crate) enum Target { Space(String), Tab { space: String, tab: String }, Narrow(Filter), Create { project:
    Option<String>, name: String }, Action(QuickAction), More(Kind) }` ; `pub(crate) struct Row { label: String,
    detail: String, target: Target }` ; `pub(crate) struct Section { kind: Kind, rows: Vec<Row> }`.
  - `pub(crate) struct TooLong;` ; `pub(crate) fn sections(c: &Candidates, query: &str, filter: &Filter, shown:
    &HashMap<Kind, usize>) -> Result<Vec<Section>, TooLong>` :
    - `query.len() > MAX_QUERY` → `Err(TooLong)` ;
    - vide : `RecentTabs` (6 au plus, l'onglet courant omis), `RecentSpaces` (5 au plus) ;
    - saisie : `Create` (une ligne, seulement si aucun espace ne correspond), `Spaces`, `Projects`, `Groups`, `Tabs`,
      `Actions` ; tri de chaque section comme `fuzzy::rank` (libellé d'abord, mots-clés ensuite, ordre gardé à
      égalité) ; `Spaces` groupés par projet (projets dans l'ordre de leur meilleur espace, espaces par score dans
      leur projet) ; `Tabs` : correspondance du titre avant celle du dossier seul ;
    - filtre : restreint espaces, onglets et récents au projet (groupe : ses projets et ceux de ses sous-groupes) ;
      masque `Projects` et `Groups` ;
    - chaque section coupée à `shown[kind]` (défaut `SECTION_CAP`), suivie s'il reste N lignes de « Voir plus (N) »
      (`More(kind)`).
  - Libellés : espace = `plan::label`, détail = nom du projet (« Hors projet », détail vide) ; onglet = titre de J4a,
    détail « <espace> · <dossier> » ; projet = nom, détail « Projet » ; groupe = chemin, détail « Groupe » ; création
    « Créer l'espace « <saisie> » », détail = projet visé ; action = libellé, détail « Action ».
- Produces — `jump/mod.rs` (vue) :
  - `pub(crate) fn open_jump_palette(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>)` : rien si
    `window.has_active_dialog(cx)` ; focus de l'app capturé (comme `palette::open_palette`) ; le dialogue s'ouvre
    **tout de suite** (son champ prend le focus : aucune frappe ne part au terminal) ; `Link::load_docs` des espaces
    de l'instantané ; les `Candidates` sont construits une fois, au premier des deux (chargements finis,
    `PALETTE_LOAD_WAIT`), avec d'ici là une seule ligne « Chargement… » ; la saisie déjà tapée s'applique alors à la
    liste, qui ne change plus (figée ; un document fini plus tard sert à l'ouverture suivante).
  - Dialogue 640 px, `key_context("JumpPalette")`, `Command::new(&state).filterable(false).placeholder("Aller à un
    espace, un onglet, un projet…").aria_label("Palette de saut")`, une `CommandGroup` par section, puces du filtre en
    en-tête (« Tous » puis les projets ; la puce active a le libellé a11y « Filtre : <nom> ») ; `.empty` : « Aucun
    résultat », ou « Requête trop longue (2 Kio au plus) » sur `TooLong`. Chaque ligne a `.label("<libellé>, <détail>")`.
  - `actions!(jump, [SelectNext, SelectPrev, NextFilter, PrevFilter])` (hors registre, comme `sidebar::`).
  - Validation : `Space` → fermer, `activate_workspace(id, true)` ; `Tab` → fermer ; espace courant :
    `TabArea::activate(tab)` ; sinon `SpaceDoc::activate(tab)` puis `activate_workspace(space, true)` ; `Narrow` →
    filtre posé, saisie vidée, palette ouverte ; `More` → `shown[kind] += MORE_STEP`, palette ouverte, sélection sur
    la même ligne ; `Create` → fermer puis `window.defer` → `new_workspace::open(shell, project, Some(name), supported,
    …)` (projet : celui du filtre `Project`, sinon celui de l'espace courant) ; `Action` → fermer puis `window.defer` :
    `NewTab` / `NewSpace` → `app_focus.dispatch_action(NewTerminal / NewWorkspace)` ; `DeleteSpace { id, .. }` →
    `delete::delete_workspace(shell, &id, true, …)` de J3c (`ask = true` : toujours le dialogue, même avec
    `confirm_delete == false`).
  - J3c : `new_workspace::open(shell, project_id, name: Option<String>, supported, window, cx)` : `name` remplit le
    champ « Nom » (texte, pas l'indication) ; `new_workspace::new_workspace` et le bouton « + » (`sidebar/view.rs`)
    passent `None`.
  - `commands.rs` : `OpenJumpPalette` « Palette de saut » (« Général », mots-clés « espace », « onglet », « aller »,
    « worktree ») ; gestionnaire sur la racine de `Shell`.
  - Liaisons : `cmd-j` / `ctrl-shift-j` global → `OpenJumpPalette` ; contexte `JumpPalette` : `ctrl-n` →
    `jump::SelectNext`, `ctrl-p` → `jump::SelectPrev`, `tab` → `jump::NextFilter`, `shift-tab` → `jump::PrevFilter`
    (mêmes frappes sur les trois OS : hors terminal, aucune frappe du shell n'est prise).
- [ ] **Step 1 : tests rouges**
  - `model.rs` : `empty_query_shows_recents` (trois espaces, onglets courants ; « Onglets récents » = 6 au plus, sans
    l'onglet courant, ceux de l'espace courant d'abord par `mru` ; « Espaces récents » = historique puis
    `last_activity_at`, sans l'espace courant) ; `typed_query_section_order` (Espaces, Projets, Groupes, Onglets
    ouverts, Actions) ; `spaces_grouped_by_project` ; `tab_title_beats_dir` ; `create_row_only_when_no_space_matches`
    (« zzz » → première ligne « Créer l'espace « zzz » », projet de l'espace courant ; « api » qui correspond → aucune) ;
    `cap_and_more` (60 espaces → 50 lignes et « Voir plus (10) » ; `shown = 70` → 60 lignes, pas de « Voir plus ») ;
    `query_over_2_kib_is_refused` (2 048 octets → `Ok`, 2 049 → `Err(TooLong)`) ; `project_and_group_filters` (groupe
    parent → espaces des projets du sous-groupe compris ; `Projects` et `Groups` absents) ;
    `gone_and_hidden_excluded` ; `filters_cycle_order`.
  - `mod.rs` (harnais de `shell.rs`, faux démon) : `cmd_j_opens_and_enter_activates_space` ;
    `tab_row_activates_tab_in_other_space` (espace courant = b après validation, `doc().active` de `ws:b` = l'onglet
    choisi, focus dans son panneau actif) ; `ctrl_n_p_and_tab_filter` ; `narrow_keeps_palette_open` ;
    `create_row_opens_prefilled_dialog` (« feature-x » sans espace correspondant, Entrée → un seul dialogue,
    « Nouvel espace », champ « Nom » = « feature-x ») ; `delete_action_opens_delete_dialog` (espace affiché « api »,
    `workspaces.confirm_delete == false`, worktree propre ; « supprimer » → ligne « Supprimer l'espace « api »… »,
    Entrée → exactement un dialogue, celui de J3c, rien de supprimé) ; `cmd_j_inert_while_dialog_open` ; `escape_restores_focus` ;
    `slow_doc_never_feeds_the_terminal` (`LayoutGet` de `ws:c` sans réponse ; ⌘J puis « api » tapé aussitôt → le
    champ a le focus, le terminal n'a reçu aucun octet, ligne « Chargement… » ; `advance_clock(300 ms)` → lignes de
    « api », l'espace c listé, ses onglets absents) ; `rows_are_labelled` (libellé « <libellé>, <détail> » sur chaque
    ligne ; la ligne sélectionnée porte `aria_active_descendant`, posé par le `Command` du kit, sinon par nous).
  - `sidebar/new_workspace.rs` : `open_prefills_name`.
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (lignes ⌘J et `JumpPalette`) ;
    `no_default_chord_shadows_a_single_key`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : palette de saut ⌘J ».

### Task 3 : barre d'état à éléments, « Ressources »

**Files :** Create `crates/nyris-app/src/status_bar.rs` ; Modify `crates/nyris-app/src/{main.rs (mod),shell.rs,
daemon_link.rs,menus.rs,settings.rs,commands.rs,keymap/defaults.rs}` ; Test : `#[cfg(test)]` de `status_bar.rs`,
`shell.rs`, `daemon_link.rs`, `commands.rs`.

**Interfaces :**
- Consumes : J4a `Link.daemon`, `Link::connection`, `v1::Status.{resident_bytes, terminals_live}`, `Shell.areas`,
  `TabArea.views` (lu seulement ; s'il est privé, le passer `pub(crate)` est la seule ligne permise dans
  `tab_area.rs`), `SpaceDoc::doc`, `Region::StatusBar` et le saut de région de J4a, `daemon_state::status_label`,
  `Settings::{root_value, set_root_value}`, `menus::{save_settings, set_menus}`, motif de menu de `sidebar/view.rs`,
  `zoom::scaled`.
- Produces :
  - `pub(crate) enum Item { Daemon, Resources }` : `ALL`, `id()` (`"daemon"`, `"resources"`), `label()` (« État du
    démon », « Ressources »).
  - `pub(crate) struct Prefs { visible: bool, hidden: Vec<String> }` (global `StatusPrefs`, posé au lancement) ;
    `Prefs::read(&Settings) -> (Prefs, Vec<String>)` (`status_bar.visible`, booléen, défaut vrai ; `status_bar.hidden`,
    liste de chaînes, identifiants inconnus gardés ; autre type → avertissement, défaut) ; `Prefs::write(&self, &mut
    Settings)` (autres sous-clés de `status_bar` gardées) ; `Prefs::shows(&self, Item) -> bool`.
  - `pub(crate) struct Resources { live: u32, shown: u32, warm: u32, resident: u64, cap: Option<u64> }` ;
    `pub(crate) fn resources_label(r: &Resources) -> String` → « 14 terminaux · 3 affichés · démon 310 Mo » (« 1
    terminal · 1 affiché » ; `resident == 0` → segment « démon » omis ; Mo = octets / 1 048 576 arrondis, comme
    `nyris status`) ; `pub(crate) fn resources_detail(r: &Resources) -> String` → « Chauds : 2 · Stationnés : 9 ·
    Plafond : 256 » ou « … · Plafond : automatique » (stationnés = `live − shown − warm`, saturé à 0).
  - Comptes : `shown` = feuilles de terminal de l'onglet actif de l'espace affiché, plus les panneaux du flottant s'il
    est montré ; `warm` = somme des `views.len()` des `Shell.areas` moins `shown` (saturé) ; `cap` =
    `terminal.max_terminals` de `settings.json` s'il est un nombre, sinon `None` (le démon le déduit de la machine).
  - `pub(crate) const STATUS_POLL: Duration = Duration::from_secs(5);` ; `Link` observe `StatusPrefs` et sa
    connexion : tant que `visible && shows(Resources)` et connecté, `GetStatus` puis 5 s d'attente, jamais deux
    requêtes en vol ; la réponse remplace le `Status` de `DaemonState::Connected` ; sinon la tâche est lâchée.
  - `status_bar::render(shell: &Shell, window, cx) -> impl IntoElement` remplace `Shell::status_bar` : id
    `status-bar`, hauteur `scaled(24)`, « État du démon » à gauche (texte et « Réessayer » de J1), « Ressources » à
    droite (infobulle = `resources_detail` ; libellé a11y « Ressources : <label>, <detail> ») ; `key_context
    ("StatusBar")` ; clic droit, `shift-f10` ou `menu` (action `status_bar::OpenMenu`, `actions!(status_bar, …)`) →
    menu à cocher : « État du démon », « Ressources », —, « Masquer la barre d'état » (↑/↓, Entrée ou Espace,
    Échap ; Orca `StatusBarVisibilityMenu.tsx`).
  - `commands.rs` : `ToggleStatusBar` « Afficher ou masquer la barre d'état » (« Fenêtres ») ; gestionnaire global
    dans `menus.rs` : inverse `visible`, enregistre, `set_menus`, `cx.refresh_windows()`. Barre masquée → non rendue,
    F6 saute la région « Barre d'état ».
  - `settings::show_warnings` ajoute les avertissements de `status_bar`.
- [ ] **Step 1 : tests rouges**
  - `status_bar.rs` : `prefs_read_write` (`{"status_bar":{"hidden":["resources","x"],"autre":1}}` → `hidden` gardé
    tel quel ; `write` garde `autre`) ; `resources_label_forms` (14 / 3 / 310 Mio → « 14 terminaux · 3 affichés ·
    démon 310 Mo » ; 1 / 1 → « 1 terminal · 1 affiché · … » ; `resident == 0` → sans « démon » ; `live < shown + warm`
    → « Stationnés : 0 » ; `cap: None` → « Plafond : automatique »).
  - `daemon_link.rs` (faux démon qui compte `GetStatus`) : `status_polled_every_5s_while_visible` (connecté,
    `advance_clock(10 s)` → deux de plus ; `StatusPrefs` passé à `visible: false` → `advance_clock(20 s)` → aucun ;
    de nouveau visible → reprend ; « Ressources » masqué seul → aucun) ; `slow_status_never_stacks` (`GetStatus` sans réponse, `advance_clock(12 s)` → un seul en vol).
  - `shell.rs` : `hiding_item_writes_settings` (menu, « Ressources » décoché → `settings.json`
    `status_bar.hidden == ["resources"]`, élément absent, relevé arrêté) ; `status_menu_by_keyboard` (F6 jusqu'à la
    barre d'état, `shift-f10`, ↓, Entrée → « Ressources » basculé) ; `f6_skips_hidden_status_bar` ;
    `resources_counts_shown_and_warm` (onglet affiché à deux panneaux, un onglet caché chaud à un panneau → « 3
    terminaux · 2 affichés », infobulle « Chauds : 1 »).
  - `commands.rs` : « Fenêtres » == 8 ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : barre d'état à éléments, ressources ».

### Task 4 : menus Fichier / Affichage / Fenêtre, clôture

**Files :** Modify `crates/nyris-app/src/{menus.rs,commands.rs,keymap/defaults.rs}`, `docs/features.md`,
`THIRD_PARTY_NOTICES.md` ; Test : `#[cfg(test)]` de `menus.rs`, `keymap/defaults.rs`, `commands.rs`, `shell.rs`.

**Interfaces :**
- Consumes : actions des tâches 1, 3, 5 (`OpenJumpPalette`, `ToggleStatusBar`, `ZoomIn`, `ZoomOut`, `ZoomReset`),
  J4a `NewTerminal`, `CloseTab`, `CloseWindow`, `StatusPrefs`, `Window::{minimize_window, zoom_window,
  toggle_fullscreen, activate_window}`, `cx.get_menus()` (tests).
- Produces :
  - `commands.rs` (« Fenêtres ») : `MinimizeWindow` « Réduire la fenêtre », `ZoomWindow` « Zoom de la fenêtre »,
    `ToggleFullScreen` « Plein écran », `BringAllToFront` « Tout ramener au premier plan » ; gestionnaires globaux dans
    `menus::init`, différés comme `CloseWindow`, sur la fenêtre active ; `BringAllToFront` : `cx.activate(true)`, puis
    `activate_window()` de chaque fenêtre qui a une `Root`, la fenêtre active en dernier.
  - Liaisons, macOS seulement : `cmd-m` → `MinimizeWindow`, `ctrl-cmd-f` → `ToggleFullScreen` (rien ailleurs : Ctrl-M
    est Entrée dans un terminal, F11 reste aux programmes).
  - `set_menus` (libellés exacts ; les raccourcis viennent du keymap) :
    - « Nyris » : inchangé.
    - « Fichier » : celui de J4a (« Nouvel onglet », « Fermer l'onglet », « Fermer la fenêtre ») ; J4c insère
      « Nouvelle fenêtre » après « Nouvel onglet ».
    - « Affichage » : « Zoom avant », « Zoom arrière », « Taille réelle », —, « Plein écran », « Afficher la barre
      d'état » (coché selon `StatusPrefs.visible`), « Palette de saut », —, « Thème › » (inchangé).
    - « Fenêtre » : « Réduire », « Zoom », —, « Tout ramener au premier plan ». J4c insère ses entrées et la liste des
      fenêtres entre le séparateur et « Tout ramener au premier plan ».
  - `docs/features.md` : l. 180 (palette ⌘J) `[~]` — espaces, projets, groupes, onglets, création, actions locales ;
    hôtes → J11, PR et git → J5, « needs you » → J6, fichiers → J9 ; l. 184 (barre d'état) `[~]` — cadre à éléments
    et Ressources ; le reste selon spec §8 ; l. 186 (menu) `[~]` — Fichier / Affichage / Fenêtre, touche morte (tâche
    7) ; Recharger / DevTools et panneau GPU écartés ; l. 187 (balayage) `[~]` — historique sur `MouseButton::Navigate`,
    geste à deux doigts → J14 ; l. 189 (zoom) `[x]` — zoom de l'interface, zoom par fenêtre compagne écarté.
  - `THIRD_PARTY_NOTICES.md` : Orca (fichiers de l'en-tête de ce plan).
- [ ] **Step 1 : tests rouges** : `menus.rs` `menu_tree_matches_spec` (`cx.get_menus()` : noms « Nyris »,
  « Fichier », « Affichage », « Fenêtre » ; libellés et séparateurs des listes ci-dessus ; « Afficher la barre
  d'état » cochée, puis décochée après `ToggleStatusBar`) ; `fullscreen_toggles` (`ToggleFullScreen` →
  `window.is_fullscreen()` vrai, puis faux) ; `bring_all_to_front_activates_active_last` (deux fenêtres à `Root`,
  la seconde active → après l'action, la seconde est active) ; `defaults_cover_spec_table` (`cmd-m`, `ctrl-cmd-f`
  sous macOS seulement) ; `commands.rs` « Fenêtres » == **12** ; `shell.rs` `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes, CI verte sur les trois OS.
- [ ] **Step 5 :** commit « app : menus Fichier, Affichage, Fenêtre ; notices ».

### Task 7 : touche morte du menu macOS (vérification, contournement si elle plante)

**Files :** Create `crates/nyris-app/tests/menu_dead_key.rs`, et si la sonde plante `crates/nyris-app/src/
dead_key.rs` ; Modify `crates/nyris-app/Cargo.toml`, `crates/nyris-app/src/main.rs` (une ligne, si contournement),
`docs/features.md` (l. 729).

**Interfaces :**
- Consumes : `objc2` 0.6.5 (`runtime::{AnyClass, Sel, Imp}`, `msg_send!`), déjà dans `Cargo.lock`.
- Produces :
  - `Cargo.toml` : `[[test]] name = "menu_dead_key" harness = false` ;
    `[target.'cfg(target_os = "macos")'.dev-dependencies] objc2 = "0.6.5"` (passé en `dependencies` si `dead_key.rs`
    est créé). `Cargo.lock` : aucune entrée de paquet nouvelle.
  - `tests/menu_dead_key.rs` (en-tête : Orca `probe-menu-dead-key.m`, MIT) : `fn main()` ; hors macOS, écrit
    « ignoré hors macOS » et sort à 0. Sous macOS, sans `NYRIS_DEAD_KEY_PROBE`, il se relance lui-même
    (`std::env::current_exe()`) en mode `raw`, puis en mode `guarded` si `dead_key.rs` existe ; en mode enfant, sur le
    fil principal : `NSApplication sharedApplication`, un `NSMenu` (`autoenablesItems = NO`) avec « Copy », équivalent
    `c` + ⌘, cible un `NSMutableArray` d'un élément, action `removeAllObjects` ; en `guarded`, `dead_key::install()`
    (inclus par `#[path = "../src/dead_key.rs"]`) ; puis `performKeyEquivalent:` avec la frappe morte (`characters`
    et `charactersIgnoringModifiers` vides, drapeau `NSEventModifierFlagNumericPad` = `1 << 21`, `keyCode` 33), puis
    avec ⌘C ; sortie 0 si le tableau est vide (⌘C a atteint son entrée), 3 sinon ; une `NSException` non rattrapée
    tue l'enfant (signal). Le binaire de test n'embarque pas gpui : `#[link(name = "AppKit", kind = "framework")]`, de
    même `Foundation` ; l'enfant vérifie d'abord que `NSApplication`, `NSMenu`, `NSEvent`, `NSMutableArray` se
    résolvent (`AnyClass::get`), sinon il sort à 2. Le parent distingue 0, 2 (« sonde mal montée » : échec du test,
    jamais lu comme « plante » ni « ne plante pas »), 3 et la mort par signal.
  - `dead_key.rs` (`#![cfg(target_os = "macos")]`, en-tête : Orca `menu-dead-key.m`, MIT) : `pub fn install() -> bool`
    — remplace une fois `-[NSMenu performKeyEquivalent:]` (idempotent ; faux hors du fil principal ou si la méthode
    n'a pas la forme attendue) par une fonction qui rend `NO` pour un `NSEventTypeKeyDown` (10) portant
    `NumericPad` et dont `charactersIgnoringModifiers` est vide, et appelle l'original sinon. Aucune condition de
    version (décision 10).
  - `main.rs` : `#[cfg(target_os = "macos")] if !dead_key::install() { tracing::warn!(…) }` avant `menus::init`.
- [ ] **Step 1 : la vérification d'abord** : écrire la sonde en mode `raw` seul ; `uptime` ; la lancer sur cette
  machine (macOS 27.0.1) : `nice -n 10 cargo test -j 3 -p nyris-app --test menu_dead_key -- --nocapture`. Noter au
  rapport : « sans garde : plante (signal …) » ou « sans garde : ne plante pas ».
- [ ] **Step 2a (elle plante) :** le parent exige `guarded` → 0 ; rouge (pas de `dead_key.rs`) ; écrire
  `dead_key.rs` et la ligne de `main.rs` ; vert ; portes. Le mode `raw` n'est pas affirmé (il plante sur macOS 27,
  pas sur les runners plus anciens), seulement écrit sur stderr.
- [ ] **Step 2b (elle ne plante pas) :** aucun contournement ; le parent affirme `raw` → 0 (une mise à jour de macOS
  qui ferait planter rougirait la CI) ; portes ; le rapport le dit.
- [ ] **Step 3 :** `docs/features.md` l. 729 : « dead-key menu fix » coché (2a) ou noté « vérifié, inutile sous
  macOS 27.0.1 » (2b). Commit « app : touche morte du menu macOS » (2a) ou « tests : sonde de la touche morte du
  menu macOS » (2b).

## Merge notes

J4d commence après la fusion de J4a, donc après J3c et J3d (que J4a attend) ; il court en parallèle de J4b. Chaque
implémenteur relit le fichier avant d'y toucher et ne vise que des fonctions nommées, jamais des numéros de ligne.

- **J3c** — `sidebar/new_workspace.rs` : `open(shell, project_id, supported, window, cx)` (relevé sur `j3c-voie-b`)
  gagne `name: Option<String>` après `project_id` ; ses appelants J3c (`new_workspace`, le bouton « + » de
  `sidebar/view.rs`, d'éventuels tests) passent `None`. `Settings::set_root_value` (J3c T11) sert à `ui.zoom` et à
  `status_bar`. `delete::delete_workspace(shell, id, ask, …)` : la palette l'appelle avec `ask = true` sur l'espace
  affiché, après sa propre fermeture (`window.defer`), parce que J3c refuse tout dialogue tant qu'un autre est
  ouvert ; ⌘J suit la même règle
  (`cmd_j_inert_while_dialog_open`, pendant de `shortcuts_inert_while_dialog_open`).
- **J3d** — `commands.rs` porte un second bloc `actions!` et `organisation_commands()` / `sidebar_commands()` : J4d
  ajoute ses actions au premier bloc, ne touche pas au compte « Projets ». Les actions internes de J4d (`jump::…`,
  `status_bar::OpenMenu`) sont hors registre, comme `sidebar::…`. `picker::open_picker` n'est pas repris : la palette
  a besoin de sections et de puces, `Command` les donne. `ProjectGroup.parent_group_id` sert au filtre de groupe.
- **J4a** — J4d appelle sans les réécrire `Link::doc`, `SpaceDoc::{activate, doc, infos, read_only}`,
  `TabArea::activate`, `tab_title::titles`, `Shell::activate_workspace`. Il modifie `daemon_link.rs`
  (`load_docs`, relevé de l'état), `space_doc.rs` (`reset`), le toast `Unreadable` (bouton) et une ligne de
  `tab_bar.rs` (hauteur `scaled(32)`). `TabArea` : lecture de `views` seulement.
- **J4b** (spec §7, « À la fusion de J4b et J4d ») — `keymap/defaults.rs` : J4b possède les lignes `SPEC` « Onglets »
  et « Panneaux » (Ctrl-Tab, ⌘⌥[ ], ⌘[ ⌘] dans `Terminal`, ⌘⇧↩) ; J4d « Palette » (⌘J, `JumpPalette`), « Affichage »
  (zoom, ⌘M, ⌃⌘F, `StatusBar`) et la police dans `Terminal`. Le second à fusionner garde les lignes des deux. La liste
  attendue de `key_equivalents_on_mac_only` réunit les ajouts des deux (`cmd-0` en double pour J4d, `cmd-[` / `cmd-]`
  et `cmd-alt-{` / `}` pour J4b, selon son plan). `commands.rs` : J4b possède le compte « Onglets », J4d le compte
  « Fenêtres » (12) ; si J4b range une commande en « Fenêtre », elle passe en « Fenêtres » et le compte s'ajoute.
  `tab_bar.rs` : J4b le remanie (glisser) ; garder la ligne `scaled(32)` de J4d. `shell.rs` : J4d remplace
  `Shell::status_bar` par `status_bar::render` et ajoute `capture_any_mouse_down` à la racine ; J4b y ajoute la
  surcouche Ctrl-Tab : les deux se gardent.
- **J4c** (après J4b et J4d) — ajoute à `jump::model::QuickAction` « Ouvrir dans une nouvelle fenêtre » ; insère
  « Nouvelle fenêtre » dans « Fichier » et ses entrées dans « Fenêtre » (points d'insertion ci-dessus) ; consomme
  `Shell::history_step` / `History::back` pour « Déplacer l'espace vers une nouvelle fenêtre » ; le zoom (thème
  global) et le relevé de `Link` valent déjà pour toutes les fenêtres. Le menu s'appelle « Fenêtre », pas « Window » :
  gpui ne branche `setWindowsMenu` que sur ce nom anglais (`gpui_platform_macos platform.rs:299`), la liste des
  fenêtres est donc à construire par J4c.

## Décisions du planificateur

1. **Zoom par `Theme::update` de `font_size`, pas par `set_rem_size`** : la `Root` de gpui-kit recopie
   `theme.font_size` dans `rem_size` à chaque image ; un observateur rétablit le zoom après chaque réapplication du
   thème. Les hauteurs fixes (barre d'état, cartes de la barre, flottant, barre d'onglets) suivent par
   `zoom::scaled` ; la barre de titre de gpui-kit reste fixe (`ponytail:` dans le code : texte agrandi dans une
   hauteur fixe, à revoir si la vérification à 200 % la montre coupée).
2. **Espaces récents** = l'historique de la fenêtre (activations de la session), puis `last_activity_at` : ce champ
   bouge aussi avec l'activité des terminaux, il ne dit pas seul « par activation ».
3. **Onglets récents entre espaces** : `mru` n'a pas d'horodatage ; ordre = espace courant, puis espaces récents, puis
   les autres, et dans chaque espace son `mru` du plus récent au plus ancien.
4. **Palette ouverte aussitôt, liste construite au plus 300 ms après** (chargements finis ou délai écoulé) : le champ
   a le focus d'emblée, aucune frappe ne part au terminal ; la liste est ensuite figée, un document chargé plus tard
   sert à l'ouverture suivante.
5. **« Supprimer l'espace « <nom> »… » vise l'espace affiché, nommé, et passe toujours par le dialogue** (`ask =
   true`) : `DeleteWorkspace` sauterait le dialogue d'un worktree propre quand « Ne plus demander » est coché.
6. **Une ligne de projet ou de groupe resserre la palette** (puce de filtre, saisie vidée) au lieu de révéler la
   ligne dans la barre comme Orca : marche au clavier quel que soit le regroupement de la barre.
7. **Plafond de l'infobulle** : `terminal.max_terminals` de `settings.json` s'il est posé, sinon « automatique » ; le
   démon le déduit de la machine et J4 ne prend pas `Status` 9.
8. **Relevé de 5 s dans `Link`** (un par app, jamais deux requêtes en vol), piloté par les préférences globales de la
   barre : J4c n'aura pas à le dédoubler.
9. **Catégorie « Fenêtres »** (renommée) : `ToggleSidebar`, `CloseWindow`, zoom (3), historique (2), barre d'état,
   Réduire, Zoom de la fenêtre, Plein écran, Tout ramener au premier plan = 12. `OpenJumpPalette` et `ResetLayout` en
   « Général ».
10. **Touche morte : la vérification devient une sonde automatique** (le propriétaire est absent ; cette machine est
   sous macOS 27.0.1), lancée dans un sous-processus parce qu'une `NSException` tue le processus. Garde posée sans
   condition de version, contrairement à Orca : une frappe dont `charactersIgnoringModifiers` est vide ne correspond à
   aucun équivalent de menu, sur aucune version.
11. **⌘M et ⌃⌘F (macOS seulement)** ajoutés à la table : conventions macOS qu'AppKit n'ajoute pas seul à un menu
    nommé « Fenêtre ».
12. **« Réinitialiser une disposition illisible »** (report de J4a vers J4d) : commande de la palette ⌘K et bouton du
    toast `Unreadable`, seulement pour `ReadOnly::Unreadable` ; jamais pour `TooNew` (le démon la refuserait, et ce
    serait effacer un document plus récent).
13. **Navigate en phase de capture** à la racine : le terminal ne rapporte pas ces boutons au programme ; l'historique
    les prend partout dans la fenêtre.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J4 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- ⌘J : champ vide, saisie, Tab (puces), Ctrl-N / Ctrl-P, « Voir plus », « Créer l'espace … », « Supprimer
  l'espace… » ; VoiceOver sur la palette.
- ⌘= / ⌘- / ⌘0 dans un terminal (police) et hors terminal (interface), jusqu'à 200 % : barre d'état, barre de gauche,
  barre d'onglets lisibles, barre de titre (hauteur fixe) non coupée ; bascule clair / sombre à 150 %.
- Barre d'état : clic droit, Maj-F10, masquer « Ressources », « Afficher la barre d'état » du menu Affichage.
- Menus : Réduire, Zoom, Plein écran, ⌘M, ⌃⌘F, Tout ramener au premier plan.
- Boutons 4 / 5 de la souris et balayage à trois doigts au-dessus d'un terminal.
- ^ puis e avec la barre de menus active, sous macOS 27 (la sonde couvre `NSMenu` seul, pas le chemin de gpui).

## Self-review

1. **Couverture de la spec** : §7 J4d 1 → tâche 1 ; 2 → tâche 2 ; 3 → tâche 3 ; 4 → tâche 4 ; 5 → tâche 5 ; 6 →
   tâche 6 ; 7 → tâche 7. §5.11 palette (sections, 6 / 5, 50 / +20, 2 Kio, Tab, Ctrl-N / P, création, actions,
   lecture d'une vingtaine de `LayoutGet`, liste figée) → tâches 1–2 ; « Ouvrir dans une nouvelle fenêtre » laissée à
   J4c. §5.12 → tâche 3 ; §5.8 zoom → tâche 5 ; §5.10 commandes « Fenêtres », menus, touche morte → tâches 4, 5, 6,
   7 ; §5.14 palette → `rows_are_labelled` et la liste de `Command` ; §8 → `features.md` (tâches 4, 7). Reports de
   J4a vers J4d : menus, Ressources, zoom, police, « Fenêtres », réinitialisation → couverts.
2. **Étapes** : chaque test nommé avec ses valeurs ; les seuls algorithmes décrits sont ceux que les signatures ne
   fixent pas (observateur du zoom, ordre des récents, sonde).
3. **Types** : `Link::load_docs` et `PALETTE_LOAD_WAIT` (tâche 2) consommés par la tâche 1 sous ces noms ;
   `History::recent` (tâche 6) → `candidates(…, history: &[String], …)` ; `zoom::scaled` (tâche 5) → tâches 3, 4 ;
   `StatusPrefs` (tâche 3) → tâche 4 ; comptes « Fenêtres » 5 → 7 → 8 → 12 dans l'ordre d'exécution.
4. **Review Focus** : chaque ligne a son test dans la tâche qui possède le code.
5. **Proportion** : sept tâches, aucun corps de fonction ; les tableaux ne portent que des frappes et des libellés
   fixés par la spec ou décidés ici.
