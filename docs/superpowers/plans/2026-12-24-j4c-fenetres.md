# J4c — Fenêtres : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J4 compte quatre plans, **J4a → (J4b ∥ J4d) → J4c** (spec §7). **J4c** (ce plan, 9 tâches) part de
`j3-projets` **après la fusion de J4a, J4b et J4d** : document `ui.windows` lu au lancement et écrit en différé,
plusieurs fenêtres complètes (un espace par fenêtre), espace déplacé vers une nouvelle fenêtre, fenêtres d'onglets
(clé `window`, puces, retour), arrachement d'un onglet au glisser, titre de fenêtre avec indicateur, entrées de
fenêtres des menus et action « Ouvrir dans une nouvelle fenêtre » de la palette ⌘J, reprise multi-fenêtres. Écrit
contre `b32e68a` et les plans J4a, J4b, J4d, **qui ne sont pas encore codés** : chaque implémenteur relit le code de
ces plans avant de s'en servir (« Merge notes »).

**Goal :** ⌘⇧N ouvre une fenêtre ; un espace se déplace dans sa propre fenêtre et n'est jamais montré par deux
fenêtres complètes ; un onglet lâché hors de la fenêtre ou envoyé par menu part dans une fenêtre d'onglets, sans
qu'aucun terminal ne meure ni ne bouge ; quitter (⌘Q, ou fermer la dernière fenêtre complète) puis relancer rouvre
toutes les fenêtres, fenêtres d'onglets comprises, à leur taille, leur état, leur écran et, hors Wayland, leur
position.

**Architecture :** `ui.windows` est un document de l'app (opaque pour le démon, nom accepté et filtré par J4a T3),
écrit par `Link` seul. Le format et deux fonctions pures (placement à la restauration, cible d'un lâcher) vivent dans
`nyris-app/src/windows/` ; `Link` y tient le registre des fenêtres ouvertes (`WindowSet`) et leur enregistrement
différé. Une fenêtre, de l'une ou l'autre sorte, est une `Shell` (J4a T6 en a fait une vue par fenêtre) avec un
identifiant `w-…` et une sorte : la fenêtre d'onglets n'a pas de barre de gauche et sa `TabArea` ne montre que les
onglets dont la clé `window` la nomme. Déplacer un onglet n'écrit que `window` dans son `SpaceDoc` (une écriture) ;
aucun terminal ne bouge.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0` (`WindowOptions.{window_bounds, display_id}`, `Window::{bounds,
window_bounds, is_fullscreen, is_maximized, display, set_window_title, activate_window}`,
`Context::observe_window_bounds`, `App::{displays, primary_display, on_window_closed, compositor_name}`,
`PlatformDisplay::{id, uuid, visible_bounds}`), gpui-kit `1.0.0`, `uuid` (déjà dépendance de `nyris-app`, feature
`v7`), `serde_json`. **Aucune dépendance nouvelle, aucun numéro de protocole, aucune migration.**

**Spec :** `docs/superpowers/specs/2026-12-24-j4-onglets-splits-fenetres-design.md` : §3 (gpui glisser et « autres »,
licences), §5.1 (fenêtre complète, fenêtre d'onglets), §5.3 (`ui.windows`, démon sans `layout.tabs.v1`), §5.4
(`TabArea` par fenêtre, vidage à la fermeture d'une fenêtre), §5.6 (menu de l'onglet : « Déplacer vers une nouvelle
fenêtre », « Déplacer vers la fenêtre › »), §5.8 en entier sauf le zoom (J4d), §5.10 (⌘⇧N, commandes « Fenêtres »,
menus Fichier et Fenêtre), §5.11 (Ctrl-Tab et palette vers une fenêtre d'onglets, « Ouvrir dans une nouvelle
fenêtre »), §5.14 (équivalents clavier, titre lu), §5.15 (fenêtres), §6 (lignes de J4c), §7 « J4c », §8 (plusieurs
fenêtres, fenêtre « space », titre de fenêtre, restauration de session), §9 décisions 6, 11, 21, 24. Plans dont J4c
consomme les interfaces : `2026-12-24-j4a-socle-onglets.md` (T1, T3, T6, T7, T8, T10, T11),
`2026-12-24-j4b-splits.md` (T2, T3, T5), `2026-12-24-j4d-navigation-statut.md` (T1, T4, T6).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local (chemin donné au dispatch). Utiles :
`src/main/window/presentation/remembered-window-bounds.ts` (500 ms, rien en plein écran, réduite ni pendant une
fermeture), `src/main/window/presentation/window-bounds-validation.ts:12-22` (moitié de la taille minimale visible),
`src/main/window/ownership/secondary-window-initial-bounds.ts:9-95` (1120×740, lâcher à `x − w/2`, `y − 18`, cascade
+28), `src/renderer/src/lib/workspace/ownership/window-drop.ts:12-38` (marge de 36 px),
`src/main/window/ownership/window-drop-target.ts:11-29` (recouvrement = annulé),
`src/renderer/src/components/tab-group/panel/TabWindowStripChips.tsx`,
`src/main/window/window-title-status-coordinator.ts:15-40`, `src/main/window/list/window-list-restore-plan.ts`
(ordre de restauration), `src/main/menu/app-menu-window.ts`. Chaque fichier qui reprend une valeur ou une règle le
dit dans son en-tête ; notices en tâche 8.

## Carte du parallélisme

Ordre : **1 → 2 → (voie A : 3 → 6 ∥ voie B : 4 → 5) → fusion A, B → 7 → 8 → 9** (Amendement (relecture finale J4a) : tâche 9,
passe Windows de J4).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `windows/{mod.rs,doc.rs,place.rs}`, `daemon_link.rs`, `main.rs`, `menus.rs`, `shell.rs`, `floating.rs`, `parking.rs`, `status_bar.rs`, `sidebar/{view.rs,model.rs}`, `commands.rs`, `keymap/defaults.rs`, `history.rs` |
| 2 | **A** | 3, 6 | `shell.rs`, `sidebar/menu.rs`, `commands.rs`, `windows/title.rs`, `tab_title.rs` (lecture) |
| 2 | **B** | 4, 5 | `nyris-runtime/src/tabs.rs`, `tab_area.rs`, `tab_bar.rs`, `space_doc.rs`, `tab_drag.rs`, `tab_switcher.rs`, `jump/mod.rs`, `commands.rs`, `windows/mod.rs` |
| 3 | seule | 7 | `menus.rs`, `jump/{model.rs,mod.rs}`, `commands.rs`, `keymap/defaults.rs` |
| 4 | seule | 8 | `windows/mod.rs` (tests), `nyris-daemon/tests/persistence.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |
| 5 | seule | 9 | `nyris-daemon/src/projects/{mod.rs,discovery.rs,shared_files.rs}` |

- **Voies 3–6 et 4–5, pas « 3–4 ∥ 5–6 » (spec §7)** : l'arrachement (5) ouvre une fenêtre d'onglets et a besoin de
  l'ouvreur de la tâche 4 ; le titre (6) n'a besoin que des fenêtres de la tâche 2. Décision 1.
- **Plafond machine** : J4b et J4d sont finis, A et B sont les deux seules voies lourdes ; chacune a son worktree
  git et son `target/`. Fichiers communs aux deux : `shell.rs` (A : `release_space`, titre ; B : actions d'onglet)
  et `commands.rs` (comptes, voir « Merge notes ») ; fusion A puis B.

**Fichiers que J4c crée** : `crates/nyris-app/src/windows/{mod.rs,doc.rs,place.rs,title.rs}`.

## Global Constraints

Repris mot pour mot de la spec §3 pour ce qui touche J4c :

- « **J4 n'ajoute aucune requête, réponse ni événement** (§5.3) ; il prend `TerminalCreate` 8–9, `TerminalInfo` 10–11,
  `Status` 7–8 et la migration `0008`. `Request` 47, `Response` 23 et `Event` 12 restent libres pour J5. » — J4c n'en
  prend aucun.
- « **Le démon reste aveugle aux dispositions** (J2 §5.7 point 6) : il garde le JSON tel quel ; il ne lit que la
  version `v` de la racine, pour protéger les clients qui ne savent pas la lire (§5.3). »
- « **gpui 0.3.0, glisser** : `App.active_drag` est un champ unique de l'app, effacé à **tout** relâché de la souris
  (`window.rs:6988-6997`) : `on_drop` ne se déclenche jamais hors d'une fenêtre, et l'arrachement d'onglet se fait à la
  main, par un écouteur de relâché dans la fenêtre source (§5.8). Les déplacements et le relâché hors de la fenêtre
  arrivent bien à la fenêtre source (AppKit sous macOS, `SetCapture` sous Windows). Le glisser d'onglet ne porte
  **jamais** `.external_drag_payload` : sinon, en sortant de la fenêtre, il devient une session de glisser du système et
  la fenêtre source ne suit plus le pointeur (`window.rs:6783-6808`). gpui n'a pas de position globale de la souris :
  elle se calcule `window.bounds().origin + mouse_position()` ; que `bounds()` soit le cadre ou la zone de contenu sous
  macOS est à établir en J4c T5. »
- « **gpui 0.3.0, autres** : […] `Window::window_bounds()`, `Context<T>::observe_window_bounds(window, cb)`,
  `PlatformDisplay::uuid()`, `WindowOptions.display_id`, `set_rem_size`, `on_modifiers_changed` existent. Sous Wayland,
  `bounds()` a une origine forcée à 0 et l'UUID d'écran vient du nom de sortie (`gpui_platform_linux
  wayland/window.rs:935,1183`, `wayland/display.rs:33`) : ni position globale ni position restaurée (§5.8). »
- « **Licences** : comportements et valeurs d'Orca crédités dans `THIRD_PARTY_NOTICES.md` (largeurs d'onglet,
  couleurs d'onglet, zones de dépôt, délais de stationnement, ordre des titres, règles de restauration des
  fenêtres) ; aucun fichier d'Orca repris tel quel. »
- Valeurs fixées par la spec pour J4c : `ui.windows` = `{"windows": [{"id": "w-…", "kind": "full" | "tabs", "space":
  "<id>" | "" | null, "bounds": {x, y, w, h}, "state": "windowed" | "maximized" | "fullscreen", "display": "<uuid>",
  "active_tab": "t-…"}], "focused": "w-…"}` ; écrit **500 ms** après le dernier déplacement ou redimensionnement,
  jamais pendant une fermeture ni en plein écran ou réduit ; lecture au lancement **300 ms** au plus ; premier
  lancement **1200×760** ; fenêtre d'onglets **1120×740** ; titre `<indicateur><espace> — <onglet>`, fenêtre d'onglets
  `<onglet> — <espace>`, indicateur `● ` ; ⌘⇧N (macOS seulement) ; pas d'onglets natifs macOS (`tabbing_identifier`
  absent) ; `QuitMode::Explicit` gardé.

Règles du dépôt et de la machine (reprises de J4a) :

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane` de Zed (GPL),
  ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca` (données réelles
  du propriétaire) ; le dire à chaque sous-agent. Orca (MIT, clone local) et les sources de gpui dans
  `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; un document n'a qu'un écrivain dans
  l'app (son `SpaceDoc` ; `Link` pour `ui.windows`). **Jamais d'écriture d'un document en lecture seule**, même au
  geste.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` (crate bibliothèque) en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`,
  `test_support::Daemon`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec
  échéance (`harness::wait`, `test_support::until`), horloge simulée (`cx.executor().advance_clock`) pour les délais.
- **Fenêtres dans les tests** : un test n'ouvre **jamais plus d'une app ni d'une fenêtre GPUI réelles à la fois** sur
  la machine ; tout test à plusieurs fenêtres tourne sur la plateforme de test de gpui (`#[gpui::test]`,
  `TestAppContext`, `VisualTestContext`). **Jamais `WindowBounds::Maximized` ouvert dans un test** (gpui appelle
  `zoom()`, `unimplemented!()` sur `TestWindow`, `platform/test/window.rs:577`), **jamais `MinimizeWindow` ni
  `ZoomWindow` envoyés** (`TestWindow::{minimize, zoom}`, `window.rs:573-579`).
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()`, ambre `#e0a458`
  réservé au focus clavier et au non-lu.
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; équivalents de touches décidés par
  `keymap::uses_key_equivalents` seul.
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` (tests sans tête) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

**Faits de gpui établis pour ce plan** (lus dans `~/.cargo/registry`, à ne pas re-découvrir) :
- macOS : `bounds()` est le cadre (`frame`), origine **relative à l'écran de la fenêtre**, y vers le bas
  (`gpui_platform_macos window.rs:964-985`) ; avec `TitleBar::title_bar_options()` (`appears_transparent`) la fenêtre a
  `FullSizeContentView` (`window.rs:1064-1065`) : cadre = contenu, aucune dérive de taille à la réouverture ;
  `window_bounds()` ne rend jamais `Maximized` (l'état se lit par `is_maximized()`) ; `MacDisplay::bounds()` a toujours
  l'origine (0,0) et `visible_bounds()` est relative à l'écran : **aucun espace global entre deux écrans**. À
  l'ouverture, l'origine est lue relative à l'écran de `display_id` (`window.rs:1086-1103`), qui retombe en silence
  sur l'écran principal.
- Windows et X11 : `bounds()` et `visible_bounds()` sont globales ; Windows recadre lui-même hors écran
  (`retrieve_window_placement`). Wayland : origine forcée à 0 ; `cx.compositor_name() == "Wayland"`.
- Plateforme de test : plusieurs fenêtres possibles ; `display_id` ignoré (tout sur l'écran principal, 1920×1080) ;
  `TestWindow::bounds()` rend les bornes d'ouverture, `window_bounds()` toujours `Windowed`, `is_maximized()` toujours
  faux, `is_fullscreen()` suivi par `toggle_fullscreen` ; UUID d'écran aléatoire ; `simulate_display_added/removed`
  existent ; les positions de souris hors fenêtre sont livrées ; `TestWindow::mouse_position()` vaut (0,0) (lire la
  position dans l'événement).

## Review Focus

1. **Quitter avec une fenêtre d'onglets ouverte, ou fermer la dernière fenêtre complète** : toutes les fenêtres
   restent dans `ui.windows` (la dernière fermée comprise, à ses bornes d'avant la fermeture), et les écritures
   retenues (onglet actif changé dans les 300 ms, fenêtre déplacée dans les 500 ms) partent avant l'arrêt →
   `closing_last_full_window_quits_and_keeps_records`, `quit_flushes_docs_then_windows` (Task 2).
2. **Relancer après avoir débranché l'écran secondaire, ou avec des bornes hors écran ou trop petites** : la fenêtre
   s'ouvre sur l'écran principal, centrée, ramenée à sa zone visible, jamais invisible → `place_*` (Task 1),
   `unplugged_display_restores_on_primary` (Task 8).
3. **Deux enregistrements qui montrent le même espace** (document écrit à la main ou par une version plus ancienne),
   ou activer un espace déjà montré ailleurs : une seule fenêtre complète le montre, l'autre met la première au
   premier plan → `duplicate_space_records_restore_once`, `activating_space_shown_elsewhere_focuses_it` (Task 2).
4. **Arrachement qui n'a pas de cible sûre** : relâché dans la marge de 36 px, sur deux fenêtres qui se recouvrent, sur
   un autre écran, sur Réglages, ou document en lecture seule : aucune écriture parasite, aucune fenêtre vide, aucun
   terminal déplacé → `drop_target_rules`, `tear_off_read_only_does_nothing` (Task 5).
5. **Fenêtre d'onglets qui se vide** (dernier onglet fermé, sorti avec 0, fusionné dans un split, renvoyé) : elle se
   ferme d'elle-même ; une clé `window` qui désigne une fenêtre disparue montre l'onglet dans la fenêtre complète sans
   rien écrire → `last_tab_leaving_closes_tab_window`, `stale_window_key_shows_in_full_window_no_write` (Task 4).

---

### Task 1 : `ui.windows` — format, placement, lecture au lancement, écriture différée (seule)

**Files :** Create `crates/nyris-app/src/windows/{mod.rs,doc.rs,place.rs}` ; Modify
`crates/nyris-app/src/{main.rs,daemon_link.rs,shell.rs}` ; Test : `#[cfg(test)]` de `doc.rs`, `place.rs`, `mod.rs`.

**Interfaces :**
- Consumes (J4a) : `layout::{WINDOWS, LayoutError}`, `Link::{connection, flush_all}`, `LinkEvent::Connected`,
  `Connection::{supports, layout_get_in, layout_set_in}`, `CAP_LAYOUT_TABS`, `space_doc::ReadOnly`,
  `menus::show_toast`, `test_support::fake_daemon_with`.
- Produces :
  - `windows/doc.rs` (pur) :
    - `pub(crate) enum WinKind { Full, Tabs }` ; `pub(crate) enum WinState { Windowed, Maximized, Fullscreen }`.
    - `pub(crate) struct WinRecord { pub id: String, pub kind: WinKind, pub space: Option<String>, pub bounds:
      Bounds<Pixels>, pub state: WinState, pub display: Option<String>, pub active_tab: Option<String>, extra: Map }`
      (`space` : `Some("")` = « Hors projet », `None` = aucun espace ; toujours `Some` pour `Tabs`).
    - `pub(crate) struct WindowsDoc { pub windows: Vec<WinRecord>, pub focused: Option<String>, others:
      Vec<Value>, extra: Map }` (`others` : enregistrements d'une sorte inconnue, gardés tels quels, jamais ouverts) ;
      `#[derive(Clone, Debug, Default, PartialEq)]`.
    - `pub(crate) fn parse_windows(json: &str) -> Result<WindowsDoc, LayoutError>` : vide → défaut ; `v` > 1 →
      `TooNew(v)` ; JSON ou champ mal formé → `Unreadable`. `pub(crate) fn to_json_windows(doc: &WindowsDoc) ->
      String` (sans `v` : `doc_version` = 1 ; `display`, `active_tab` omis si absents).
    - `pub(crate) fn new_window_id() -> String` : `w-` + `Uuid::now_v7()`.
  - `windows/place.rs` (pur ; en-tête : Orca `window-bounds-validation.ts`, `secondary-window-initial-bounds.ts`) :
    - `pub(crate) const DEFAULT_SIZE: Size<Pixels> = 1200×760; TAB_WINDOW_SIZE = 1120×740; MIN_FULL = 640×400`
      (celle de `main.rs`) ; `MIN_TABS = 400×300` (Orca).
    - `pub(crate) struct DisplayInfo { pub id: DisplayId, pub uuid: Option<String>, pub visible: Bounds<Pixels>, pub
      primary: bool }` ; `pub(crate) fn displays(cx: &App) -> Vec<DisplayInfo>` (`cx.displays()`, `uuid()` en chaîne,
      `visible_bounds()`, `primary_display()`).
    - `pub(crate) struct WinPlacement { pub display: Option<DisplayId>, pub bounds: Bounds<Pixels>, pub state: WinState }`.
    - `pub(crate) fn place(rec: &WinRecord, displays: &[DisplayInfo], min: Size<Pixels>, positions: bool) ->
      WinPlacement` : écran = celui dont `uuid == rec.display`, sinon le principal ; taille ≥ `min` et ≤ la zone
      visible ; bornes gardées si elles recouvrent la zone visible de cet écran d'au moins `min.w / 2` en largeur
      **et** `min.h / 2` en hauteur (Orca), sinon centrées dans la zone visible de l'écran principal ; plein écran
      gardé seulement si l'écran et les bornes l'étaient (Orca `window-list-restore-plan.ts:207-219`), sinon
      `Windowed` ; `positions == false` (Wayland) : origine ignorée, centrée (le compositeur décide), taille et état
      gardés. Les bornes sont dans l'espace que rendent `Window::bounds()` et `visible_bounds()` sur la plateforme
      (relatif à l'écran sous macOS, global ailleurs) : aucune conversion.
    - `pub(crate) fn window_bounds(p: &WinPlacement) -> WindowBounds` (`Maximized(b)` / `Fullscreen(b)` /
      `Windowed(b)`).
    - `pub(crate) fn positions_supported(cx: &App) -> bool` (`cx.compositor_name() != "Wayland"`).
  - `windows/mod.rs` :
    - `pub(crate) const WINDOWS_SAVE_DELAY: Duration = 500 ms; LAUNCH_WAIT: Duration = 300 ms`.
    - `pub(crate) struct WindowSet { doc: WindowsDoc, open: HashMap<String, (AnyWindowHandle, WeakEntity<Shell>)>,
      version: Option<u64>, read_only: Option<ReadOnly>, save: Task<()>, quitting: bool }`, champ `Link.windows`.
    - `Link::load_windows(&mut self, cx) -> Task<Option<WindowsDoc>>` (attend la première connexion ; sans
      `CAP_LAYOUT_TABS` → `None` et `read_only = OldDaemon` ; `TooNew` → `None`, lecture seule ; `Unreadable` →
      `None`, **remplacé** à la première écriture, décision 6).
    - `Link::track(&mut self, rec: WinRecord, handle: AnyWindowHandle, shell: WeakEntity<Shell>, window: &mut
      Window, cx)` : enregistre la fenêtre, `observe_window_bounds` → `record_bounds` ; `observe_window_activation`
      → `focused`.
    - `Link::update_record(&mut self, id: &str, cx, f: impl FnOnce(&mut WinRecord))` : modifie l'enregistrement en
      mémoire tout de suite, écrit `WINDOWS_SAVE_DELAY` après le dernier changement (minuterie relancée).
    - `fn record_bounds(window: &Window, rec: &mut WinRecord)` : `state` = `Fullscreen` si `is_fullscreen()`,
      `Maximized` si `is_maximized()`, sinon `Windowed` ; `bounds` = `window.bounds()` **seulement** en `Windowed`
      (Orca : les bornes normales restent) ; `display` = `window.display(cx)` → `uuid()`.
    - `Link::begin_quit(&mut self)` (`quitting = true` : plus aucune écriture différée ni retrait
      d'enregistrement), appelé **de façon synchrone avant chaque `cx.quit()`** (action `Quit` de `menus.rs`, fermeture
      de la dernière fenêtre complète) : une fenêtre d'onglets fermée pendant l'arrêt garde son enregistrement ;
      `Link::flush_windows(&mut self, cx) -> impl Future<Output = ()>` envoie l'état en mémoire, seule écriture permise
      malgré `quitting` ; `Link::flush_all` (J4a, `on_app_quit`) vide les `SpaceDoc` **puis** `ui.windows` (spec
      §5.4 : le dernier changement d'onglet part avant que les fenêtres ne cessent d'être écrites).
    - Écriture : **jamais avant que `load_windows` ait abouti** (sinon une fenêtre par défaut déplacée pendant un
      démarrage lent écraserait le document de toutes les autres) ; jamais en lecture seule, jamais si `quitting` ; `conflict` → relecture de la version puis réécriture
      de l'état en mémoire (l'app possède ce document), 3 essais comme `LAYOUT_TRIES`.
  - `windows::launch(cx: &mut App)` appelé par `main.rs` à la place de l'ouverture directe : `Link` existe avant
    toute fenêtre ; attend `load_windows` au plus `LAUNCH_WAIT` ; **en tâche 1, une seule fenêtre** : le premier
    enregistrement `Full` (bornes, état, écran par `place`, espace) ou, faute de document, 1200×760 centrée sur
    l'espace que rend le démon (comportement J3) ; document arrivé après l'échéance : la fenêtre par défaut **prend
    l'identifiant** du premier enregistrement `Full` et monte son espace (ses bornes non, décision 7) ; les
    enregistrements pas encore ouverts restent dans `WindowSet.doc` ; une seule écriture fusionnée ensuite. Toasts de `keymap::show_errors` etc. gardés après
    l'ouverture. `WindowOptions` : `TitleBar::window_options()`, `tabbing_identifier: None`, `display_id`.
  - `Shell` : champ `window_id: String` ; `Shell::new(init: WindowInit, window, cx)` avec `pub(crate) struct
    WindowInit { pub id: String, pub kind: WinKind, pub space: StartSpace }` et `pub(crate) enum StartSpace {
    LastActive, Empty, Space(String) }` (`Empty` et `Tabs` servent aux tâches 2 et 4). Chaque changement d'espace
    appelle `update_record(|r| r.space = …)`.
- [ ] **Step 1 : tests rouges** :
  - `doc.rs` : `windows_doc_round_trip` (deux enregistrements `full` et `tabs`, `space` `""` et `null`, clé inconnue à
    la racine et dans un enregistrement, un enregistrement `"kind": "dashboard"` → égal après
    `parse_windows(to_json_windows(..))`, `dashboard` gardé dans `others`) ; `windows_doc_versions` (`""` → défaut,
    `{"v":2,"windows":[]}` → `TooNew(2)`, `"["` → `Unreadable`, `bounds` sans `w` → `Unreadable`).
  - `place.rs` (écrans injectés ; principal (0,0,1920,1080) zone visible (0,25,1920,1055), secondaire uuid `"B"`
    (0,0,2560,1440)) : `place_on_known_display` (uuid `"B"`, (100,100,1200,760) → écran B, bornes gardées) ;
    `unknown_display_falls_back_to_primary_centered` (uuid `"X"` → principal, (360,185,1200,760)) ;
    `half_min_visible_rule` (min 640×400 : recouvrement de 319 px en largeur → recentrée ; 320 px → gardée) ;
    `oversized_clamped_to_visible` (3000×2000 → 1920×1055) ; `undersized_raised_to_min` (300×200 → 640×400) ;
    `fullscreen_dropped_when_display_missing` ; `wayland_keeps_size_and_state_only` (`positions: false`, (900,40,
    800,600) `Maximized` → origine centrée, 800×600, `Maximized`).
  - `mod.rs` (faux démon qui note les requêtes, horloge simulée, plateforme de test) :
    `windows_write_debounced_500ms` (deux `record_bounds` à 100 ms d'écart → aucun `LayoutSet` de `ui.windows` à
    499 ms après le second ; un seul à 500 ms, avec les secondes bornes) ; `fullscreen_keeps_windowed_bounds`
    (`toggle_fullscreen` → écrit `"state":"fullscreen"`, `bounds` d'avant) ; `launch_restores_first_full_record`
    (document à un enregistrement (40,60,1000,700), espace `ws:a` → la fenêtre ouverte a ces bornes
    (`window.bounds()`), affiche `a`) ; `launch_waits_300ms_then_default` (`LayoutGet` sans réponse →
    `advance_clock(300 ms)` → une fenêtre 1200×760) ; `old_daemon_never_touches_windows` (démon sans
    `layout.tabs.v1` : aucun `LayoutGet` ni `LayoutSet` de `ui.windows` envoyé, même après un déplacement ; une
    fenêtre 1200×760) ; `too_new_windows_doc_never_written` (`{"v":2,…}` → fenêtre par défaut, aucun `LayoutSet`
    après un déplacement) ; `unreadable_windows_doc_replaced` (`"["` → un `LayoutSet` lisible après un déplacement) ;
    `no_windows_write_before_load` (`LayoutGet` retardé : fenêtre par défaut, déplacée, `advance_clock(500 ms)` →
    aucun `LayoutSet` ; réponse à deux enregistrements → la fenêtre porte l'identifiant du premier, un seul `LayoutSet`
    contenant les deux, le second avec ses bornes d'origine) ;
    `windows_conflict_rewrites_own_state` (`conflict` sur la première écriture → relecture, réécriture, contenu =
    l'état en mémoire).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : document des fenêtres, lu au lancement, écrit en différé ».

### Task 2 : plusieurs fenêtres complètes, un espace par fenêtre, nouvelle fenêtre, fermeture et sortie (seule)

**Files :** Modify `crates/nyris-app/src/{windows/mod.rs,main.rs,menus.rs,shell.rs,floating.rs,history.rs,
sidebar/view.rs,sidebar/model.rs,parking.rs,status_bar.rs,daemon_link.rs,commands.rs,keymap/defaults.rs}` ;
Test : `#[cfg(test)]` de `windows/mod.rs`,
`shell.rs`, `sidebar/view.rs`, `keymap/defaults.rs`, `commands.rs`.

**Interfaces :**
- Consumes : tâche 1 ; J4a `Shell::{activate_workspace, mount, current_space}` (Amendement (relecture finale J4a) : `fn mount` est
  privée en J4a ; cette tâche la passe en `pub(crate)`, `shell.rs` est déjà dans ses fichiers), `Shell.areas`, `Link::doc`,
  `SpaceDoc::flush` ; J4d `History`, `Shell::history_step`, `jump::open_jump_palette`, `OpenJumpPalette`,
  `keymap::shortcut_text`.
- Produces :
  - `Link::open_window(&mut self, rec: WinRecord, cx) -> Task<Option<AnyWindowHandle>>` : `place` puis
    `gpui_kit::open_window`, `Shell::new`, `track` ; un seul chemin d'ouverture pour toutes les fenêtres.
  - `windows::launch` ouvre **tous** les enregistrements : `Full` dans l'ordre du document, puis `Tabs` (tâche 4),
    l'une après l'autre ; enfin `activate_window` de `focused` (Orca : principale d'abord, onglets ensuite).
    Deux enregistrements `Full` du même espace : le second s'ouvre vide (`space: None`).
  - Registre : `Link::window_showing(&self, space: &str) -> Option<(String, AnyWindowHandle)>` (fenêtre complète qui
    le montre) ; `Link::spaces_elsewhere(&self, window: &str) -> HashSet<String>` ; `Link::full_windows(&self) ->
    usize`. Réglages n'est jamais dans le registre (ni compté, ni cible, ni écrit).
  - `Link::claim_space(&mut self, space: &str, by: &str, cx)` : avant tout montage, appelle **directement**
    `Shell::release_space(space)` sur toute autre fenêtre (ses vues lâchées tout de suite, `TerminalDetach` envoyé),
    pour que le détachement précède le rattachement (pas d'événement différé).
  - `Shell::activate_workspace` : espace montré par une autre fenêtre complète → `activate_window` de celle-ci et
    rien d'autre ; sinon comme avant (via `claim_space`). `Shell::release_space(&mut self, space: &str, window, cx)`
    retire `areas[space]` ; si c'était l'espace affiché, la fenêtre passe à l'état vide.
  - État vide d'une fenêtre complète (`StartSpace::Empty`, espace parti) : zone centrée « Choisir un espace » et
    bouton « Palette de saut » (raccourci par `shortcut_text`, `OpenJumpPalette`) ; ⌘T n'y fait rien ; F6 garde les
    régions.
  - Barre de gauche par fenêtre : `SidebarView.active: String` (posé par `Shell` à chaque montage, lu par
    `PlanInput.active` à la place de `ProjectsModel::active`) ; `ProjectsModel::set_active` garde son rôle (projet de
    l'espace activé en dernier, réglages lus) ; carte d'un espace de `spaces_elsewhere` : mention « Dans une autre
    fenêtre » (texte `muted`, ajoutée au libellé AccessKit de la carte) ; `plan.rs` et ses goldens ne changent pas.
  - `history.rs` (J4d) : `Shell::history_step` passe à `back` / `forward` un `alive` qui saute aussi les espaces
    montrés par une autre fenêtre.
  - Stationnement à l'échelle de l'app (spec §5.5 : « les 4 onglets cachés les plus récents de l'app ») : la
    minuterie unique et la liste des onglets cachés de J4a T10 passent de `Shell` à `Link` (`Link::hidden_changed(…)`
    reçoit les onglets cachés de chaque `TabArea` de toutes les fenêtres ; `parking::to_park` inchangé) ; l'élément
    « Ressources » de J4d additionne les vues de toutes les fenêtres (`shown` = celles de la fenêtre active).
  - Terminal flottant : un seul `SpaceDoc` `floating` (J4a), montré par une seule fenêtre : `Link.floating_in:
    Option<String>` ; ⌘⌥A dans une fenêtre alors qu'il est montré ailleurs → caché là-bas (vues lâchées) puis montré
    ici.
  - Fermeture (`cx.on_window_closed` de `main.rs`, réécrit) : fenêtre complète qui n'est pas la dernière →
    enregistrement retiré, écriture différée ; **dernière fenêtre complète** → enregistrement gardé, `cx.quit()`
    (`on_app_quit` → `Link::flush_all`), fenêtres d'onglets gardées ; fenêtre d'onglets → tâche 4. `MainWindow`
    disparaît : `menus::toast_window` = la fenêtre active si elle est au registre, sinon la première fenêtre complète
    (`has_root` gardé). Les écritures retenues des `SpaceDoc` d'une fenêtre fermée sont vidées (J4a, inchangé).
  - Démon sans `layout.tabs.v1` (spec §5.3 : « une seule fenêtre non restaurée ») : `NewWindow`, « Déplacer l'espace
    / l'onglet vers une nouvelle fenêtre » et l'arrachement sont refusés avec le toast de `Link` (« Démon trop ancien :
    onglets et fenêtres indisponibles », « Redémarrer le démon ») ; test `old_daemon_refuses_new_window`.
  - Commande `NewWindow` « Nouvelle fenêtre » (« Fenêtres ») : `open_window` d'un enregistrement `Full`, `space:
    None`, bornes `None` à l'ouverture (cascade de gpui), `new_window_id()`. Liaison `cmd-shift-n` (macOS), aucune
    ailleurs (ligne `SPEC`).
- [ ] **Step 1 : tests rouges** (plateforme de test, faux démon sauf mention) :
  - `new_window_opens_empty_state` (`NewWindow` → `cx.windows()` +1, texte « Choisir un espace », un `LayoutSet` de
    `ui.windows` à deux enregistrements après 500 ms, le second `space: null`).
  - `activating_space_shown_elsewhere_focuses_it` (fenêtre A sur `a`, B sur `b` ; dans B, activer `a` → B montre
    toujours `b`, A toujours `a`, aucun `TerminalAttach` neuf, `cx.active_window() == A` ; si la plateforme de test ne
    suit pas l'activation, l'implémenteur passe par un compteur d'appels et le dit au rapport).
  - `duplicate_space_records_restore_once` (deux enregistrements `Full` sur `a` → la seconde fenêtre est vide).
  - `sidebar_marks_space_in_other_window` (deux fenêtres : chaque barre surligne son espace ; la carte de l'autre porte
    « Dans une autre fenêtre », aussi dans son libellé AccessKit).
  - `closing_non_last_full_window_drops_record` (fermeture de B → `ui.windows` sans B après 500 ms, app vivante).
  - `closing_last_full_window_quits_and_keeps_records` (une fenêtre complète déplacée 100 ms avant et une fenêtre
    d'onglets ouverte ; la complète fermée → `quit` demandé, puis la fenêtre d'onglets fermée par l'arrêt ; le dernier
    `LayoutSet` de `ui.windows` contient les deux enregistrements, la complète à ses bornes nouvelles). En tâche 2, la
    fenêtre d'onglets du test est un enregistrement `Tabs` ouvert par `open_window` ; la tâche 4 le complète.
  - `quit_flushes_docs_then_windows` (au démon réel : changement d'onglet retenu et déplacement retenu, `cx.quit()`
    dans les 300 ms → lus par la connexion du test après la sortie : `active` à jour et bornes à jour ; ordre des
    `LayoutSet` noté : `main` avant `ui.windows` ; même réserve que `quit_flushes_held_active` de J4a).
  - `warm_limit_is_per_app` (deux fenêtres, cinq onglets cachés entre elles, `advance_clock(31 s)` → exactement
    quatre gardent leurs vues, le plus ancien est stationné) ; `resources_sum_all_windows`.
  - `floating_moves_between_windows` (flottant montré dans A ; ⌘⌥A dans B → caché dans A, montré dans B, une seule
    vue par terminal).
  - `history_skips_space_shown_elsewhere` (A : `x` → `y` ; `x` montré par B ; précédent dans A → rien).
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (`cmd-shift-n` macOS) ; `no_default_chord_shadows_a_single_key`.
  - `commands.rs` : « Fenêtres » == 13 ; `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : plusieurs fenêtres, un espace par fenêtre ».

### Task 3 : déplacer l'espace vers une nouvelle fenêtre (voie A)

**Files :** Modify `crates/nyris-app/src/{shell.rs,windows/mod.rs,sidebar/menu.rs,sidebar/view.rs,commands.rs}` ;
Test : `#[cfg(test)]` de `shell.rs`, `sidebar/menu.rs`, `commands.rs`.

**Interfaces :**
- Consumes : tâche 2 (`open_window`, `claim_space`, `release_space`, `history_step`), J4d `History::back`.
- Produces :
  - `Shell::move_space_to_new_window(&mut self, space: &str, window, cx)` : la fenêtre d'origine revient à l'espace
    précédent de son historique (`back` avec l'`alive` de la tâche 2), sinon à l'état vide ; ses vues de `space` sont
    lâchées **avant** l'ouverture ; nouvelle fenêtre `Full` montrant `space`, bornes : celles de l'origine décalées de
    +28, +28 (Orca), même taille. Rien si la fenêtre ne montre aucun espace.
  - Commande `MoveSpaceToNewWindow` « Déplacer l'espace vers une nouvelle fenêtre » (« Fenêtres », sans raccourci) :
    espace affiché de la fenêtre active.
  - Menu de carte (`sidebar/menu.rs`) : `MenuItem::MoveToNewWindow` « Ouvrir dans une nouvelle fenêtre » sur tout
    espace non disparu (« Hors projet » compris) : espace montré par cette fenêtre → `move_space_to_new_window` ;
    montré ailleurs → entrée « Afficher la fenêtre » (`MenuItem::ShowWindow`) à la place, qui la met au premier plan ;
    sinon nouvelle fenêtre sur lui (Orca `WorktreeWindowMenuItems.tsx`).
- [ ] **Step 1 : tests rouges** :
  - `move_space_opens_window_and_origin_goes_back` (A : `x` puis `y` ; `MoveSpaceToNewWindow` → nouvelle fenêtre sur
    `y`, A sur `x`, `ui.windows` : deux enregistrements, bornes de la nouvelle = A + (28, 28)).
  - `move_space_without_history_leaves_empty` (A sur `y` seulement → A vide, « Choisir un espace »).
  - `moved_space_detached_before_attach` (journal du faux démon : pour chaque terminal de `y`, `TerminalDetach` avant
    le `TerminalAttach` de la nouvelle fenêtre ; jamais deux vues sur un terminal).
  - `menu.rs` : `window_menu_items` (espace affiché ici → « Ouvrir dans une nouvelle fenêtre » ; montré ailleurs →
    « Afficher la fenêtre » ; disparu → aucune des deux).
  - `commands.rs` : « Fenêtres » == 14.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : déplacer un espace vers une nouvelle fenêtre ».

### Task 6 : titre de la fenêtre et indicateur (voie A, après 3)

**Files :** Create `crates/nyris-app/src/windows/title.rs` ; Modify `crates/nyris-app/src/shell.rs` ; Test :
`#[cfg(test)]` de `title.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `tab_title::titles` (J4a T9), `Tab::unread`, `sidebar::plan::label`, `v1::Workspace.unread`,
  `Link::{spaces_elsewhere, window_showing}`, `TabArea` (onglets de sa portée, tâche 4 : en voie A, la portée vaut
  « tous les onglets du document »).
- Produces :
  - `title.rs` (en-tête : Orca `window-title-status-coordinator.ts:15-40`) : `pub(crate) const ATTENTION: &str = "● ";`
    ; `pub(crate) fn window_title(kind: WinKind, space: Option<&str>, tab: Option<&str>, attention: bool) -> String` :
    complète `● api — Serveur`, `api` sans onglet, « Nyris » sans espace ; d'onglets `Serveur — api` ; l'indicateur
    en tête dans les deux sortes.
  - Attention : un onglet **montré par cette fenêtre** a `unread` ; pour une fenêtre complète seulement, ou un espace
    `unread` qu'**aucune** fenêtre ne montre. « Hors projet » s'écrit « Hors projet ».
  - `Shell::render` pose le titre par `set_window_title` à chaque changement (déjà le cas, J2b) : le titre du panneau
    actif (J4a T9) devient ce titre. gpui l'envoie aussi à la liste des fenêtres de macOS et à VoiceOver.
- [ ] **Step 1 : tests rouges** :
  - `title.rs` : `title_forms` (les cinq formes ci-dessus, avec et sans indicateur).
  - `shell.rs` : `unread_hidden_tab_marks_title` (sonnerie dans un onglet caché → « ● api — Serveur » ; activation →
    sans « ● ») ; `unread_space_marks_title_unless_shown` (espace `b` non lu, montré par aucune fenêtre → « ● » ;
    montré par une autre fenêtre → pas de « ● »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : titre de fenêtre avec indicateur de non-lu ».

### Task 4 : fenêtres d'onglets — clé `window`, menus, puces, retour (voie B)

**Files :** Modify `crates/nyris-runtime/src/tabs.rs`, `crates/nyris-app/src/{tab_area.rs,tab_bar.rs,space_doc.rs,
shell.rs,windows/mod.rs,tab_switcher.rs,jump/mod.rs,commands.rs}` ; Test : `#[cfg(test)]` de `tabs.rs`,
`tab_area.rs`, `tab_bar.rs`, `commands.rs`.

**Interfaces :**
- Consumes : J4a `Doc::{activate, tab, tab_mut}`, `Tab.window`, `SpaceDoc::{update, create, activate}`, `Placement`,
  `TabArea::{activate, bar_target}`, `BarState.menu` ; J4b `MenuLevel`, `switch_order`, `TabSwitcher` ; J4d
  `jump::mod` (validation `Target::Tab`) ; tâches 1–2 (`open_window`, `update_record`, `place::TAB_WINDOW_SIZE`).
- Produces :
  - `tabs.rs` (pur) : `impl Doc` — `pub fn set_window(&mut self, tab: &str, window: Option<&str>, live: &dyn Fn(&str)
    -> bool) -> bool` (pose ou retire `window` ; si l'onglet était `active` et part, `active` retombe sur le plus
    récent de `mru` montré par la fenêtre complète, sinon le premier) ; `pub fn full_tabs(&self, live: &dyn Fn(&str) ->
    bool) -> Vec<&Tab>` (sans `window`, ou dont la fenêtre n'est pas `live`) ; `pub fn window_tabs(&self, window: &str)
    -> Vec<&Tab>` ; `pub fn touch(&mut self, tab: &str) -> bool` (`mru` et `unread` comme `activate`, `active`
    inchangé : activation dans une fenêtre d'onglets). `live` = enregistrements du registre de `Link` (ouverts **ou**
    en cours de restauration).
  - `TabArea` : `pub(crate) enum Scope { Full, Window(String) }` ; `TabArea::for_doc(doc, scope)` ; onglets montrés
    et barre selon la portée ; onglet actif d'une fenêtre d'onglets = `WinRecord.active_tab` (écrit par
    `update_record`), sinon le plus récent de `mru` qu'elle montre ; son activation passe par `SpaceDoc::touch(&mut self,
    tab: &str, cx)` (nouvelle, retenue 300 ms comme `activate`). Vues accordées en **deux temps** : celles qui sortent de la portée lâchées dans
    l'observateur, les nouvelles créées dans `cx.defer` (tout détachement précède tout rattachement, d'une fenêtre à
    l'autre).
  - `Placement::Tab { window: Option<String> }` (J4a) : ⌘T dans une fenêtre d'onglets crée l'onglet avec sa clé
    `window`, dans la même écriture.
  - `Link::open_tab_window(&mut self, space: &str, tab: &str, at: Option<Point<Pixels>>, display: Option<DisplayId>,
    cx) -> Task<Option<String>>` : enregistrement `Tabs`, `active_tab = tab`, 1120×740 ; `at` → origine `(at.x − 560,
    at.y − 18)` (Orca), ramenée dans la zone visible de `display` ; sans `at` : fenêtre source + (28, 28) ; sous
    Wayland centrée ; puis **une** écriture `set_window(tab, Some(id))`. Document en lecture seule : rien ouvert, toast
    de J4a.
  - Menu de l'onglet (J4a T8, niveaux de J4b) : « Déplacer vers une nouvelle fenêtre » ; « Déplacer vers la fenêtre ›
    » (absente sans autre fenêtre de l'espace ; `MenuLevel::Windows` liste « Fenêtre principale » — la complète qui
    montre l'espace — et les fenêtres d'onglets de l'espace par leur titre, la sienne exclue) ; dans une fenêtre
    d'onglets : « Revenir à la fenêtre principale » (`set_window(tab, None)`).
  - Puces (`tab_bar.rs`, fenêtre complète, après les onglets et avant « + ») : une par onglet de l'espace montré par
    une fenêtre d'onglets, titre de l'onglet et icône de fenêtre ; clic → `activate_window` de sa fenêtre ; clic droit
    → « Afficher la fenêtre », « Revenir à la fenêtre principale » ; AccessKit `Role::Button`, libellé « <titre>, dans
    une autre fenêtre » ; atteintes par ←/→ dans la barre après les onglets.
  - Fenêtre d'onglets : `Shell` de sorte `Tabs` (pas de barre de gauche, région F6 « Barre de gauche » sautée) ; se
    ferme d'elle-même quand son document chargé ne lui laisse aucun onglet ; sa fermeture retire son enregistrement
    et **n'écrit rien** dans le `SpaceDoc` (la clé désigne une fenêtre disparue, ses onglets reviennent dans la
    complète) ; `launch` ouvre les enregistrements `Tabs` (tâche 2).
  - Ctrl-Tab (J4b) et ligne d'onglet de la palette ⌘J (J4d) : onglet montré par une autre fenêtre → `activate_window`
    de celle-ci puis activation de l'onglet là-bas.
  - Commandes (« Fenêtres ») : `MoveTabToNewWindow` « Déplacer l'onglet vers une nouvelle fenêtre » (`bar_target`) ;
    `ReturnTabToMainWindow` « Revenir à la fenêtre principale » (onglet actif d'une fenêtre d'onglets ; rien
    ailleurs).
- [ ] **Step 1 : tests rouges** :
  - `tabs.rs` : `set_window_moves_active_away` (A actif, B, C ; `mru` [C, A] ; `set_window(A, w1)` → `active == C`,
    A `window == "w1"` ; `set_window(A, None)` → clé retirée) ; `full_tabs_ignore_dead_windows` (B `window: "w9"`,
    `live` faux pour w9 → B dans `full_tabs`) ; `touch_keeps_active`.
  - `tab_area.rs` (plateforme de test, faux démon) : `menu_moves_tab_to_new_window` (A, B ; menu de B → « Déplacer
    vers une nouvelle fenêtre » → `cx.windows()` +1, **un** `LayoutSet` de `main` où B porte la clé, aucun
    `TerminalCreate` ni `TerminalKill`, la barre de la complète montre A et une puce « B ») ;
    `moved_tab_detached_before_attach` (journal : `TerminalDetach(b)` avant `TerminalAttach(b)`) ;
    `closing_tab_window_returns_tabs_without_write` (fermer la fenêtre d'onglets → B revient dans la barre de la
    complète, aucun `LayoutSet` de `main`, `ui.windows` sans elle après 500 ms) ;
    `return_to_main_removes_key` ; `move_to_other_window_level` (deux fenêtres d'onglets de l'espace ; menu de B →
    « Déplacer vers la fenêtre › » liste « Fenêtre principale » et l'autre, pas la sienne) ;
    `last_tab_leaving_closes_tab_window` (fenêtre d'onglets à un onglet : ⌘W, puis — nouvel essai — sortie 0 du
    terminal, puis fusion par menu « Déplacer vers un split » → la fenêtre se ferme chaque fois) ;
    `stale_window_key_shows_in_full_window_no_write` (document dont B porte `"window":"w-absent"` → B dans la barre de
    la complète, aucune puce, aucun `LayoutSet`) ; `cmd_t_in_tab_window_keeps_tab_there` ;
    `ctrl_tab_to_tab_in_tab_window_focuses_it` ; `read_only_doc_refuses_move_to_window` (`"v":3` → aucune fenêtre
    ouverte, toast « version plus récente »).
  - `tab_bar.rs` : `chip_roles` (puce `Button` « B, dans une autre fenêtre »).
  - `commands.rs` : « Fenêtres » == 15 sur cette voie (13 + 2 ; 16 après la fusion avec A).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : fenêtres d'onglets ».

### Task 5 : arrachement d'un onglet au glisser (voie B, après 4)

**Files :** Modify `crates/nyris-app/src/{tab_drag.rs,tab_area.rs,windows/mod.rs}` ; Test : `#[cfg(test)]` de
`tab_drag.rs`, `tab_area.rs`.

**Interfaces :**
- Consumes : J4b `DraggedTab`, `started`, l'écouteur `on_mouse_up_out(MouseButton::Left)` de la `TabArea`, `DropHint` ;
  tâche 4 (`open_tab_window`, `set_window`).
- Produces :
  - `tab_drag.rs` (en-tête : Orca `window-drop.ts:12-38`, `window-drop-target.ts:11-29`) :
    `pub(crate) const TEAR_MARGIN: Pixels = px(36.)` ; `pub(crate) struct WinGeom { pub id: String, pub display:
    DisplayId, pub bounds: Bounds<Pixels>, pub kind: WinKind, pub space: Option<String> }` ; `pub(crate) enum
    DropTarget { Local, Cancel, Window(String), NewWindow(Option<Point<Pixels>>) }` ;
    `pub(crate) fn drop_target(point: Point<Pixels>, source: &WinGeom, others: &[WinGeom], space: &str, positions:
    bool) -> DropTarget` :
    - point dans `source.bounds` → `Local` (J4b s'en charge) ;
    - `positions == false` (Wayland) → `NewWindow(None)` dès la sortie de la marge ;
    - candidats = fenêtres de `others` **sur l'écran de la source** contenant le point ; deux ou plus → `Cancel`
      (recouvrement, Orca) ; une, du même espace → `Window(id)` (la complète : retour à la fenêtre principale) ; une
      d'un autre espace → `NewWindow(Some(point))` (spec : un onglet ne change jamais d'espace) ;
    - aucune : dans la marge de 36 px autour de la source → `Cancel` ; au-delà → `NewWindow(Some(point))`.
  - Point : `window.bounds().origin + event.position` (cadre = contenu sous macOS, `FullSizeContentView` ; contenu
    ailleurs), dans l'espace de l'écran de la source sous macOS. Décision 3 : `bounds()` est le cadre, relatif à
    l'écran ; un lâcher sur un autre écran ouvre une fenêtre d'onglets ramenée sur l'écran de la source.
  - `TabArea` : `tearing: Option<String>` (onglet tiré, posé par le `on_drag_move::<DraggedTab>` de J4b une fois
    `started`) lu dans `on_mouse_up_out` — on ne compte pas sur `active_drag`, effacé à tout relâché ; `others` = les
    fenêtres du registre de `Link` (Réglages n'y est pas) ; `Window(id)` → **une** écriture `set_window(tab, id ou
    None)` puis `activate_window` ; `NewWindow` → `open_tab_window(space, tab, point, display)` ; `Cancel` / `Local`
    → rien. Le glisser ne porte toujours pas `external_drag_payload`.
- [ ] **Step 1 : tests rouges** :
  - `tab_drag.rs` : `drop_target_rules` (source (0,0,1200,760) écran 1 : (600,300) → `Local` ; (1230,300) → `Cancel` ;
    (1240,300) → `NewWindow(Some)` ; dans une fenêtre d'onglets du même espace → `Window` ; dans la complète du même
    espace → `Window` ; dans une fenêtre d'un autre espace → `NewWindow` ; dans deux fenêtres qui se recouvrent →
    `Cancel` ; fenêtre du même espace sur l'écran 2 aux mêmes coordonnées → ignorée, `NewWindow` ; `positions: false`,
    (1240,300) → `NewWindow(None)`).
  - `tab_area.rs` (plateforme de test, faux démon, simulation souris ; fenêtres ouvertes par `open_window` avec des
    bornes explicites, que `TestWindow::bounds()` rend) : `tear_off_outside_opens_tab_window` (source
    (0,0,1200,760) ; B pressé, déplacé de 20 px, puis à (1300,300), relâché → nouvelle fenêtre aux bornes
    (740,282,1120,740) (aucun recadrage sur l'écran de test de 1920 px ; à (1500,300) elle serait ramenée à
    (800,282)), B y vit, un seul `LayoutSet` de `main`, aucun `TerminalCreate` ni `TerminalKill`,
    `cx.has_active_drag() == false`) ; `tear_off_onto_same_space_tab_window_moves_there` ;
    `tear_off_on_other_space_window_opens_new` ; `tear_off_in_margin_cancels` (relâché à 30 px du bord → rien) ;
    `tear_off_read_only_does_nothing` (`"v":3` → aucune fenêtre, aucun `LayoutSet`, toast) ;
    `short_drag_outside_is_not_a_tear` (relâché hors fenêtre avant 12 px de déplacement → rien).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : arracher un onglet hors de la fenêtre ».

### Task 7 : entrées de fenêtres des menus, « Ouvrir dans une nouvelle fenêtre » de la palette (après fusion A, B)

**Files :** Modify `crates/nyris-app/src/{menus.rs,windows/mod.rs,jump/model.rs,jump/mod.rs}` ; Test :
`#[cfg(test)]` de `menus.rs`, `jump/{model.rs,mod.rs}`.

**Interfaces :**
- Consumes : J4d `set_menus` (points d'insertion), `BringAllToFront`, `QuickAction`, `sections`, `Target`,
  `open_jump_palette` ; tâches 2–6.
- Produces :
  - `set_menus` : « Fichier » = « Nouvel onglet », **« Nouvelle fenêtre »**, « Fermer l'onglet », « Fermer la
    fenêtre » ; « Fenêtre » = « Réduire », « Zoom », —, « Déplacer l'espace vers une nouvelle fenêtre », « Déplacer
    l'onglet vers une nouvelle fenêtre », « Revenir à la fenêtre principale », —, une entrée par fenêtre du registre
    (titre de la tâche 6, cochée si active), —, « Tout ramener au premier plan ».
  - `#[derive(Clone, PartialEq, Action)] #[action(namespace = nyris, no_json)] pub(crate) struct FocusWindow { pub
    id: String }` (`no_json` : ni `serde` ni `schemars` requis, gpui `action.rs:69-78` ; jamais lié dans le keymap) (hors registre et hors palette) → `activate_window`. `Link` repose les menus
    (`set_menus`) à l'ouverture, la fermeture, l'activation d'une fenêtre et au changement d'un titre.
  - Palette (`jump/model.rs`) : `QuickAction::OpenInNewWindow`, libellé « Ouvrir dans une nouvelle fenêtre… » ;
    `pub(crate) enum Mode { Jump, NewWindow }` ; `sections(c, query, filter, shown, mode)` : en `NewWindow`, seules
    « Espaces récents » (champ vide) et « Espaces » (saisie), sans création ni actions. Validation (`jump/mod.rs`) :
    l'action passe la palette en `NewWindow` (saisie vidée, indication « Espace à ouvrir dans une nouvelle
    fenêtre… », palette ouverte, comme `Narrow`) ; un espace choisi dans ce mode : montré par cette fenêtre →
    `move_space_to_new_window` ; montré ailleurs → `activate_window` de celle-ci ; sinon nouvelle fenêtre complète sur
    lui. Décision 8.
- [ ] **Step 1 : tests rouges** :
  - `menus.rs` : `menu_tree_matches_spec` étendu (libellés et séparateurs ci-dessus) ; `window_list_follows_windows`
    (deux fenêtres → deux entrées avec leurs titres, l'active cochée ; une fermée → une entrée) ;
    `focus_window_activates` (`FocusWindow { id }` de la fenêtre inactive → elle devient active).
  - `model.rs` : `new_window_mode_lists_spaces_only` (« api » → seule la section « Espaces » ; champ vide → « Espaces
    récents » seulement).
  - `mod.rs` : `palette_opens_space_in_new_window` (action, puis « b », Entrée → nouvelle fenêtre sur `b`, la fenêtre
    courante inchangée) ; `palette_new_window_on_current_space_moves_it` ; `palette_new_window_on_space_elsewhere_focuses`
    (aucune fenêtre de plus).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : menus des fenêtres, ouvrir dans une nouvelle fenêtre depuis la palette ».

### Task 8 : reprise multi-fenêtres de bout en bout, notices

**Files :** Modify `crates/nyris-app/src/windows/mod.rs` (tests), `crates/nyris-daemon/tests/persistence.rs`,
`docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : ceux ci-dessous.

**Interfaces :** aucune API nouvelle.

Ce qui est vérifié où (décision 4) : la plateforme de test ignore `display_id`, ouvre tout sur un écran et ne bouge
jamais une fenêtre ; la reprise automatique vérifie donc **le contenu de `ui.windows`** à travers le vrai démon et
**`place`** avec des écrans injectés ; les vrais écrans, positions et plein écran natif restent à la main.

- [ ] **Step 1 : tests** :
  - `windows/mod.rs` (démon réel, plateforme de test) `windows_resume_after_daemon_kill` : deux fenêtres complètes
    (`main` et `ws:a`, bornes (0,0,1200,760) et (300,200,1000,700)), la seconde en plein écran, une fenêtre d'onglets
    de `main` portant l'onglet B, `focused` = la fenêtre d'onglets ; `stop_daemon` (`kill`) puis `start_daemon` →
    reconnexion, `ui.windows` identique ; puis relance simulée dans la même app (`begin_quit`, `flush_all`, fenêtres
    fermées, registre vidé, `windows::launch`) → trois fenêtres, mêmes identifiants, sortes, espaces, bornes
    (`window.bounds()`), plein écran (`is_fullscreen()`), B dans la fenêtre d'onglets, `active_tab` gardé, mêmes
    identifiants de terminaux vivants. Sous Wayland (`!positions_supported`) : l'origine n'est pas affirmée et le test
    écrit « position non restaurée » sur stderr (spec §5.8 : « La CI le note »).
  - `unplugged_display_restores_on_primary` : enregistrement sur l'écran `cx.simulate_display_added` puis
    `simulate_display_removed` → `place` sur les écrans de `displays(cx)` : écran principal, centrée.
  - `persistence.rs` `windows_doc_survives_reboot` : `ui.windows` écrit par un client `layout.tabs.v1`, démon **et**
    pty-host arrêtés puis relancés → `LayoutGet` identique.
- [ ] **Step 2 :** `docs/features.md` : l. 176 (« Multiple windows; move/tear a tab ») `[x]` ; l. 177 (fenêtre
  « space ») `[x]` (« Déplacer l'espace vers une nouvelle fenêtre » ; `space.html` d'Orca = espace disque, J5) ; l. 178
  (« Session restore ») `[x]` (fenêtres, positions, écrans ; Wayland : taille et état) ; l. 188 (titre de fenêtre)
  `[~]` (`● ` sur non-lu ; « travaille » et attention des agents → J6) ; l. 115 (fenêtre de terminal) : la fenêtre
  d'onglets la donne ; l. 580 (« Project windows ») laissée, un espace par fenêtre seulement. `THIRD_PARTY_NOTICES.md`
  : Orca (fichiers de l'en-tête de ce plan).
- [ ] **Step 3 :** portes, CI verte sur les trois OS.
- [ ] **Step 4 :** commit « fenêtres : reprise de bout en bout, notices ».

### Task 9 : passe Windows de J4 (seule, dernière)

Amendement (relecture finale J4a) : J3d a laissé trois `std::fs::canonicalize` qui, sous Windows, rendent des chemins `\\?\` (forme
verbatim) gardés ou comparés tels quels ; elles sont parquées « → passe Windows de J4 », que cette tâche ferme. J4
finit avec elle.

**Files :** Modify `crates/nyris-daemon/src/projects/{mod.rs,discovery.rs,shared_files.rs}` ; Test : `#[cfg(test)]` de ces
trois fichiers.

**Interfaces :** aucune API nouvelle. `dunce` est déjà une dépendance du démon (`projects/scan.rs`, J3d) : aucun crate
nouveau dans `Cargo.lock`.

- [ ] **Step 1 : tests**, `#[cfg(windows)]` (la CI Windows les lance). Amendement (relecture finale J4a) : seul le test de
  `discovery.rs` (l. 344) peut être rouge avant l'étape 2 : `path_key` retire déjà `\\?\` (`fold`, `mod.rs`), et
  `resolved` de `shared_files.rs` canonicalise les deux opérandes de la même façon. Les deux autres tests verrouillent
  ce comportement (verts dès l'écriture, à dire au rapport) :
  - `mod.rs` `path_key_has_no_verbatim_prefix` : `path_key` d'un dossier temporaire existant et d'un chemin dont seul
    le parent existe → ni l'un ni l'autre ne commence par `\\?\` ; égal à la clé du même dossier écrit `C:\…`.
  - `discovery.rs` `common_dir_is_not_verbatim` : dépôt git temporaire, le dossier commun gardé dans `commons` ne
    commence pas par `\\?\`.
  - `shared_files.rs` `our_link_matches_plain_and_verbatim` : lien de dossier dont la cible est écrite sans `\\?\`,
    source passée avec `\\?\` et l'inverse → reconnu comme le nôtre dans les deux cas.
- [ ] **Step 2 :** `std::fs::canonicalize` → `dunce::canonicalize` dans `path_key` (`projects/mod.rs`), dans la mise à
  jour de `commons` (`discovery.rs`) et dans `resolved` (`shared_files.rs`), comme J3d l'a fait dans `scan.rs`.
  `dunce` rend le chemin sans `\\?\` quand il est représentable, verbatim sinon (chemin de plus de 260 caractères,
  nom réservé) ; le repli de `path_key` sur l'orthographe reste pour ce cas.
- [ ] **Step 3 :** portes, plus `cargo clippy --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D
  warnings` (compilateur de remplacement du coffre) ; CI verte sur les trois OS.
- [ ] **Step 4 :** commit « démon : chemins sans préfixe \\?\ sous Windows ».

## Merge notes

J4c commence après la fusion de J4a, J4b et J4d, **aucun encore codé au moment d'écrire** : chaque implémenteur
relit le code avant d'y toucher, ne vise que des fonctions nommées, et si un nom a changé suit le code et le dit au
rapport.

- **J4a** : J4c consomme `Link` (`daemon_link.rs` : `global`, `doc`, `connection`, `flush_all`, `LinkEvent`, registre
  des `SpaceDoc`), `SpaceDoc::{update, activate, create, flush}`, `Placement`, `ReadOnly`, `tabs::{Doc, Tab}` (`Tab.window`
  déjà lu et écrit tel quel par J4a), `TabArea::{activate, bar_target}`, `BarState.menu`, `Shell.areas`, `Region`,
  `layout::WINDOWS`, la garde de `client::named_layouts` sur `ui.windows`, `test_support::fake_daemon_with`,
  `stored_doc`. Si J4a crée `Link` dans `Shell::new`, la tâche 1 le crée dans `main.rs` avant toute fenêtre. Le
  `on_window_closed` et `MainWindow` de `main.rs` / `menus.rs` sont réécrits (tâche 2) ; `toast_window` garde
  `has_root`.
- **J4b** : `DraggedTab`, `started`, `DRAG_START`, l'écouteur `on_mouse_up_out` de la `TabArea` (« J4c y branchera
  l'arrachement »), `MenuLevel` (J4c ajoute `Windows`), `switch_order` et la validation de `TabSwitcher`. Le glisser
  n'est pas réécrit.
- **J4d** : `jump::model::{QuickAction, sections, Target, Mode}` (J4c ajoute `OpenInNewWindow` et le paramètre
  `mode` : les appels de `sections` des tests de J4d passent `Mode::Jump`), la validation `Target::Tab` de
  `jump/mod.rs`, `History::{back, forward}` et `Shell::history_step` (nouvel `alive`), `set_menus` (points
  d'insertion « Nouvelle fenêtre » après « Nouvel onglet », entrées de fenêtres entre le séparateur et « Tout ramener
  au premier plan »), `BringAllToFront` (sa boucle sur les fenêtres à `Root` reste), compte « Fenêtres » = 12.
- **Comptes de `commands.rs`** (« Fenêtres ») : 12 (J4d) → 13 (T2) → 14 (voie A, T3) ; voie B : 13 → 15 (T4) ; à la
  fusion de A et B : **16**. « Onglets » inchangé (28, J4b).
- **`shell.rs`** : voie A (`move_space_to_new_window`, titre) et voie B (`Scope`, actions d'onglet vers une fenêtre)
  y touchent des fonctions distinctes ; fusion A puis B.
- **`sidebar/`** (J3b–J3d) : `plan.rs` et ses goldens ne changent pas ; `view.rs` gagne `active` par fenêtre et la
  mention « Dans une autre fenêtre » ; `menu.rs` gagne deux entrées dans `workspace_items`, dont les tests de liste
  sont à compléter.

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| `nyris window list|focus` | J8 (CLI complète) ; `windows/doc.rs` passera dans `nyris-runtime` ce jour-là |
| « travaille » `◌ ` et attention des agents dans le titre | J6 |
| Lâcher sur une fenêtre d'un autre écran sous macOS | quand gpui exposera l'origine globale des écrans (décision 3) |
| Pile des fenêtres (lâcher sur deux fenêtres qui se recouvrent) | quand gpui exposera `window_stack` sur les trois OS ; annulé d'ici là (Orca) |
| Fenêtre de projet (« Project windows », plusieurs espaces) | non prévu : un espace par fenêtre |

## Décisions du planificateur

1. **Voies 3 → 6 ∥ 4 → 5** au lieu de « 3–4 ∥ 5–6 » (spec §7) : l'arrachement a besoin de l'ouvreur de fenêtre
   d'onglets de la tâche 4.
2. **Une `Shell` pour les deux sortes de fenêtres** (sorte `Tabs` sans barre de gauche, `TabArea` à portée
   `Window`) : régions, actions, toasts, barre d'état et titre viennent d'un seul code.
3. **Coordonnées (question laissée par la spec à J4c T5)** : sous macOS, `bounds()` est le cadre, égal au contenu
   (`FullSizeContentView`), relatif à l'écran ; aucun espace global entre écrans. L'arrachement ne vise que les
   fenêtres de l'écran de la source ; ailleurs, nouvelle fenêtre d'onglets ramenée sur cet écran. `ui.windows`
   garde les bornes dans l'espace de `bounds()` et l'UUID de l'écran, que `place` compare aux `visible_bounds()` du
   même espace : aucune conversion, sur aucun OS.
4. **Vérification de la reprise** : la plateforme de test ne sait ni plusieurs écrans d'ouverture ni positions ; la
   reprise automatique porte sur `ui.windows` (vrai démon, `kill -9`, relance simulée) et sur `place` avec des écrans
   injectés ; écrans réels, positions et plein écran natif à la main.
5. **Plein écran et agrandi écrits, bornes figées** : la spec dit « jamais […] en plein écran ou réduit » ; lu
   littéralement, l'état plein écran ne serait jamais restauré. Décision : en plein écran ou agrandie, seules les
   bornes ne sont plus mises à jour (Orca garde les bornes normales) ; `state` est écrit (même délai de 500 ms).
   L'agrandi se lit par `is_maximized()` (macOS ne le rend jamais dans `window_bounds()`) ; aucun test n'ouvre
   `Maximized`. gpui 0.3 n'expose pas l'état réduit : une fenêtre réduite garde ses bornes (macOS ne change pas le
   cadre en réduisant), rien n'est écrit pour elle.
6. **`ui.windows` illisible remplacé, trop récent jamais écrit** : perdre des positions ne coûte rien, et un document
   gelé n'enregistrerait plus jamais une fenêtre ; `v` > 1 suit la règle des onglets (spec §5.2).
7. **Document arrivé après 300 ms** : la fenêtre par défaut prend l'identifiant et l'espace du premier enregistrement
   complet, pas ses bornes (gpui 0.3 n'a pas de déplacement de fenêtre) ; les autres s'ouvrent à la connexion.
8. **« Ouvrir dans une nouvelle fenêtre » de la palette** = un mode qui demande l'espace (comme le filtre de J4d),
   pas un doublon de ⌘⇧N ni de « Déplacer l'espace » : l'action rapide de J4d vise toujours l'espace affiché, celle-ci
   en choisit un.
9. **Valeurs d'Orca quand la spec se tait** : lâcher à `x − 560`, `y − 18` ; marge de 36 px ; recouvrement annulé ;
   cascade +28 ; fenêtre d'onglets 400×300 au plus petit ; ordre de restauration complètes puis onglets, `focused`
   en dernier. Quand la spec parle, elle lie : 1120×740 toujours (Orca hérite de la taille source) ; recadrage écrit
   (Orca laisse le système placer).
10. **Une puce par onglet parti** (spec), pas une par fenêtre comme Orca (« 1 tab in Window 4 »).
11. **Barre de gauche par fenêtre** : l'espace surligné vit dans `SidebarView` ; `ProjectsModel::active` reste
    « dernier activé » (réglages du projet, dialogue de création).
12. **Terminal flottant dans une seule fenêtre** : le montrer ailleurs le déplace (même conflit de pilote que deux
    fenêtres sur un espace, spec §5.8).
13. **Fermer une fenêtre d'onglets n'écrit rien** dans le document : la clé `window` désigne alors une fenêtre
    disparue (spec) ; une fenêtre d'onglets vide se ferme d'elle-même.
14. **Détachement avant rattachement** : `claim_space` libère l'espace dans les autres fenêtres par appel direct, et
    la `TabArea` crée ses vues neuves dans `cx.defer` : jamais deux vues sur un terminal.
15. **Identifiant de fenêtre `w-` + UUIDv7** (`uuid` déjà dépendance de `nyris-app`) ; une fenêtre restaurée garde
    le sien, pour que les clés `window` des onglets la retrouvent.
16. **Indicateur `● `** : onglet non lu montré par la fenêtre, ou, pour une fenêtre complète, espace non lu qu'aucune
    fenêtre ne montre ; Orca ne met pas le non-lu dans le titre (attention des agents seulement, J6).
17. **Menu de carte « Ouvrir dans une nouvelle fenêtre » / « Afficher la fenêtre »** (Orca) en plus de la commande
    « Déplacer l'espace vers une nouvelle fenêtre » (spec), qui vise l'espace affiché.
18. **Démon trop ancien = une fenêtre** : ⌘⇧N et les déplacements vers une fenêtre sont refusés avec le toast de J4a
    plutôt qu'ouverts sans être enregistrés (spec §5.3).
19. **Stationnement remonté dans `Link`** : avec plusieurs `Shell`, la règle des 4 onglets chauds de J4a T10 serait
    devenue « 4 par fenêtre ».

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J4 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- Deux écrans : une fenêtre sur chacun, quitter, relancer : mêmes écrans, positions, tailles ; débrancher le
  secondaire puis relancer : fenêtre sur le principal, entière. Taille identique après trois relances (aucune
  dérive de la barre de titre).
- Plein écran et fenêtre agrandie (double clic sur la barre) : quitter, relancer.
- Arracher un onglet hors de la fenêtre, le déposer sur une fenêtre d'onglets du même espace, sur la fenêtre d'un
  autre espace, sur l'autre écran, le renvoyer (« Revenir à la fenêtre principale », puce).
- Fermer la dernière fenêtre complète avec une fenêtre d'onglets ouverte, puis rouvrir : toutes reviennent.
- ⌘⇧N, « Déplacer l'espace vers une nouvelle fenêtre », carte « Dans une autre fenêtre », menu Fenêtre (liste,
  coche, « Tout ramener au premier plan »), palette « Ouvrir dans une nouvelle fenêtre… ».
- Redémarrage de la machine avec trois fenêtres ; VoiceOver lit le titre avec « ● ».
- Linux Wayland : taille et état restaurés, position laissée au compositeur ; X11 et Windows : positions.

## Auto-relecture

- **Couverture de la spec** : §7 J4c 1 → T1 ; 2 → T2 ; 3 → T3 ; 4 → T4 ; 5 → T5 ; 6 → T6 ; 7 → T7 ; 8 → T8. §5.8 :
  document, 500 ms, plein écran et fermeture → T1 ; restauration 300 ms, écran par UUID, recadrage, 1200×760 → T1,
  T2 ; Wayland → T1 (`place`), T5 (`NewWindow(None)`), T8 ; un espace une fenêtre, carte « Dans une autre fenêtre » →
  T2 ; nouvelle fenêtre, déplacer l'espace → T2, T3 ; fenêtre d'onglets, 1120×740, lâcher sur une fenêtre du même ou
  d'un autre espace, puces, retour, fermeture → T4, T5 ; dernière fenêtre complète, sortie qui garde tout,
  `QuitMode::Explicit` → T2 ; pas d'onglets natifs → T1 (`tabbing_identifier: None`) ; titre et indicateur → T6.
  §5.6 menu de l'onglet (fenêtres) → T4. §5.10 ⌘⇧N, commandes, menus → T2, T3, T4, T7. §5.11 Ctrl-Tab et palette
  vers une fenêtre d'onglets → T4, « Ouvrir dans une nouvelle fenêtre » → T7. §5.4 vidage à la fermeture d'une
  fenêtre, avant l'arrêt des écritures d'`ui.windows` → T1 (`flush_all`), T2. §6 lignes J4c (deux fenêtres : un
  espace dans une seule, onglet déplacé par menu puis fenêtre fermée → onglet revenu, `ui.windows` relu, bornes
  ramenées, écran absent) → T1, T2, T4, T8. Zoom de l'interface : J4d.
- **Passe Windows de J4** (Amendement (relecture finale J4a)) : les `\\?\` parqués par J3d (`path_key`,
  `discovery.rs`, `shared_files.rs`) → T9, dernière tâche de J4.
- **Étapes** : chaque test nommé avec ses valeurs ; aucun corps de fonction ; les seules règles écrites en détail sont
  celles que les signatures ne fixent pas (`place`, `drop_target`, attention du titre).
- **Types** : `WinRecord`, `WinKind`, `WinState`, `WindowsDoc`, `DisplayInfo`, `WinPlacement` (nommé ainsi : J4a a
  `space_doc::Placement`, J4b `KitPlacement`), `WindowInit`, `StartSpace`,
  `WindowSet`, `Scope`, `WinGeom`, `DropTarget`, `Mode`, `FocusWindow` définis une fois ; `Link::{open_window,
  open_tab_window, update_record, claim_space, window_showing, spaces_elsewhere, flush_windows, begin_quit}`
  consommés sous ces noms.
- **Review Focus** : chaque ligne a son test dans la tâche qui possède le code (T2, T1/T8, T2, T5, T4).
- **Proportion** : neuf tâches, aucun corps de fonction ; tableaux limités aux fichiers et aux comptes.
