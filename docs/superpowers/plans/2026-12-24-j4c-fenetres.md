# J4c — Fenêtres : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Amendement (dérive J4b/J4d, 2026-12-25).** Plan écrit contre `b32e68a`, relu contre le code (`j4b-splits`
> `7bc69a6`, qui contient J4a et J4d) et l'audit `.superpowers/sdd/2026-12-24-j4c-fenetres/drift.md` (~70 lignes).
> Noms, signatures, fichiers et comptes remis sur le code ; rulings de pré-vol C1 (T7), C2 (T2), C4 (T1, T2, T5) et
> C5 (T4) repris dans leurs tâches. T4 reçoit un modèle de portée : `Doc.active` reste l'actif de la complète (spec
> §5.2), l'onglet montré d'une fenêtre d'onglets est tenu par l'app (`SpaceDoc.windows`, `WinRecord.active_tab`,
> §5.8). Une seule connexion (`windows::launch`, `Link::ready`) ; `QuitMode::Explicit` **posé** (il ne l'était pas :
> Linux et Windows quittaient sans `begin_quit`). `tear_target` (car `tab_drag::drop_target` existe),
> `windows::FocusWindow`, test J4b réécrit, historique qui saute sans jeter, liste de fenêtres maison sous
> « Fenêtre », `window_stack` avec repli, `zoom::scaled`, `press_origin`, contexte `ViewSlot`. Décisions 20 à 29.

**Découpage :** J4 compte quatre plans, **J4a → (J4b ∥ J4d) → J4c** (spec §7). **J4c** (ce plan, 9 tâches) part de
`main` **après la fusion de J4b** (J4a et J4d y sont déjà ; J4b vit sur `j4b-splits`, `7bc69a6`, et fusionne avant
J4c) : document `ui.windows` lu au lancement et écrit en différé, plusieurs fenêtres complètes (un espace par fenêtre),
espace déplacé vers une nouvelle fenêtre, fenêtres d'onglets (clé `window`, puces, retour), arrachement d'un onglet
au glisser, titre de fenêtre avec indicateur, entrées de fenêtres des menus et action « Ouvrir dans une nouvelle
fenêtre » de la palette ⌘J, reprise multi-fenêtres. Les noms ci-dessous sont ceux du code (`j4b-splits`, relu le
2026-12-25) ; un implémenteur qui trouve un nom changé suit le code et le dit au rapport.

**Goal :** ⌘⇧N ouvre une fenêtre ; un espace se déplace dans sa propre fenêtre et n'est jamais montré par deux
fenêtres complètes ; un onglet lâché hors de la fenêtre ou envoyé par menu part dans une fenêtre d'onglets, sans
qu'aucun terminal ne meure ni ne bouge ; quitter (⌘Q, ou fermer la dernière fenêtre complète) puis relancer rouvre
toutes les fenêtres, fenêtres d'onglets comprises, à leur taille, leur état, leur écran et, hors Wayland, leur
position.

**Architecture :**
- **`ui.windows`.** C'est un document de l'app : opaque pour le démon, son nom est accepté et filtré par J4a T3. Seul
  `Link` l'écrit.
- **`nyris-app/src/windows/`.** Ce module tient le format et deux fonctions pures (placement à la restauration,
  cible d'un arrachement).
  - `Link` y tient le registre des fenêtres ouvertes (`WindowSet`) et leur enregistrement différé.
  - Tout ce qui met à jour une `Shell` est une fonction libre `windows::…(…, cx: &mut App)` : ouvrir, réclamer un
    espace, montrer une fenêtre. Jamais une méthode de `Link` : une `Shell` met `Link` à jour, et `Link` serait repris
    sous sa propre mise à jour (panique de gpui).
- **Une fenêtre = une `Shell`.** Une fenêtre, de l'une ou l'autre sorte, est une `Shell` avec un identifiant `w-…`
  et une sorte. La fenêtre d'onglets n'a pas de barre de gauche, et sa `TabArea` a la portée `Window(id)`.
- **Portée (T4).** Un onglet appartient à la fenêtre que nomme sa clé `window` si elle est vivante, sinon à la
  complète.
  - L'onglet montré de la complète est `Doc.active`. Celui d'une fenêtre d'onglets est tenu par l'app
    (`SpaceDoc.windows`), recopié dans `WinRecord.active_tab`, et jamais écrit dans le document de l'espace.
  - Déplacer un onglet n'écrit que `window` dans son `SpaceDoc` (une écriture). Aucun terminal ne bouge.

**Tech Stack :**
- Rust 1.100.1.
- gpui `=0.3.0` :
  - `WindowOptions.{window_bounds, display_id}` ;
  - `Window::{bounds, window_bounds, is_fullscreen, is_maximized, display, set_window_title, activate_window,
    remove_window}` ;
  - `Context::{observe_window_bounds, observe_window_activation}` ;
  - `App::{displays, primary_display, on_window_closed, compositor_name, window_stack}` ;
  - `Application::with_quit_mode(QuitMode::Explicit)` ;
  - `PlatformDisplay::{id, uuid, visible_bounds}`.
- gpui-kit `1.0.0`.
- `uuid` : déjà une dépendance de `nyris-app`, feature `v7`.
- `serde_json`.

**Aucune dépendance nouvelle, aucun numéro de protocole, aucune migration.**

**Spec :** `docs/superpowers/specs/2026-12-24-j4-onglets-splits-fenetres-design.md`, avec ses errata.
- §3 : glisser et « autres » de gpui, licences.
- §5.1 : fenêtre complète, fenêtre d'onglets.
- §5.2 : `active` = onglet actif de la fenêtre complète.
- §5.3 : `ui.windows`, démon sans `layout.tabs.v1`.
- §5.4 : `TabArea` par fenêtre, vidage à la fermeture d'une fenêtre.
- §5.6 : menu de l'onglet, « Déplacer vers une nouvelle fenêtre » et « Déplacer vers la fenêtre › ».
- §5.8 en entier, sauf le zoom (J4d) : `active_tab` d'un enregistrement `tabs`.
- §5.10 : ⌘⇧N, commandes « Fenêtres », menus Fichier et Fenêtre.
- §5.11 : Ctrl-Tab et palette vers une fenêtre d'onglets, « Ouvrir dans une nouvelle fenêtre », « Aller à l'onglet
  N » dans l'ordre de la fenêtre.
- §5.14 : équivalents clavier, titre lu.
- §5.15 : fenêtres.
- §6 : lignes de J4c.
- §7 « J4c ».
- §8 : plusieurs fenêtres, fenêtre « space », titre de fenêtre, restauration de session.
- §9 : décisions 6, 11, 21, 24.

Plans dont J4c consomme le code : `2026-12-24-j4a-socle-onglets.md`, `2026-12-24-j4b-splits.md` et
`2026-12-24-j4d-navigation-statut.md`. Le code fait foi.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone local (chemin donné au dispatch). Utiles :
- `src/main/window/presentation/remembered-window-bounds.ts` : 500 ms ; rien en plein écran, réduite ni pendant une
  fermeture.
- `src/main/window/presentation/window-bounds-validation.ts:12-22` : moitié de la taille minimale visible.
- `src/main/window/ownership/secondary-window-initial-bounds.ts:9-95` : 1120×740, lâcher à `x − w/2` et `y − 18`,
  cascade +28.
- `src/renderer/src/lib/workspace/ownership/window-drop.ts:12-38` : marge de 36 px.
- `src/main/window/ownership/window-drop-target.ts:11-29` : recouvrement = annulé.
- `src/renderer/src/components/tab-group/panel/TabWindowStripChips.tsx`.
- `src/main/window/window-title-status-coordinator.ts:15-40`.
- `src/main/window/list/window-list-restore-plan.ts` : ordre de restauration.
- `src/main/menu/app-menu-window.ts`.

Chaque fichier qui reprend une valeur ou une règle le dit dans son en-tête ; notices en tâche 8.

## Carte du parallélisme

Ordre : **1 → 2 → (voie A : 3 → 6 ∥ voie B : 4 → 5) → fusion A, B → 7 → 8 → 9** (Amendement (relecture finale J4a) : tâche 9,
passe Windows de J4).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `windows/{mod.rs,doc.rs,place.rs}`, `daemon_link.rs`, `main.rs`, `shell.rs` (et ses appelants de test : `shell.rs`, `tab_area.rs`) |
| 1 | seule | 2 | `windows/mod.rs`, `main.rs`, `menus.rs`, `shell.rs`, `floating.rs`, `history.rs`, `sidebar/{view.rs,card.rs,sleep.rs,org.rs}`, `status_bar.rs`, `daemon_link.rs`, `tab_area.rs`, `tab_switcher.rs`, `jump/mod.rs`, `commands.rs`, `keymap/{defaults.rs,watch.rs}` |
| 2 | **A** | 3, 6 | `shell.rs`, `windows/{mod.rs,title.rs}`, `sidebar/{menu.rs,view.rs}`, `commands.rs` |
| 2 | **B** | 4, 5 | `nyris-runtime/src/tabs.rs`, `space_doc.rs`, `tab_area.rs`, `tab_bar.rs`, `tab_drag.rs`, `tab_switcher.rs`, `floating.rs`, `shell.rs`, `status_bar.rs`, `jump/{mod.rs,model.rs,tests.rs}`, `windows/{mod.rs,place.rs}`, `commands.rs` |
| 3 | seule | 7 | `menus.rs`, `windows/mod.rs`, `jump/{model.rs,mod.rs,tests.rs}` |
| 4 | seule | 8 | `windows/mod.rs` (tests), `nyris-daemon/tests/persistence.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |
| 5 | seule | 9 | `nyris-daemon/src/projects/{mod.rs,discovery.rs,shared_files.rs}` |

- **Voies 3–6 et 4–5, pas « 3–4 ∥ 5–6 » (spec §7)** : l'arrachement (5) ouvre une fenêtre d'onglets et a besoin de
  l'ouvreur de la tâche 4 ; le titre (6) n'a besoin que des fenêtres de la tâche 2. Décision 1.
- **Plafond machine.** J4b et J4d sont finis. A et B sont les deux seules voies lourdes, chacune avec son worktree
  git et son `target/`.
- **Fichiers communs aux deux voies :**
  - `shell.rs` : A y met `move_space_to_new_window` et le titre ; B, la sorte `Tabs`, la transmission C5 et les
    actions d'onglet vers une fenêtre ;
  - `windows/mod.rs` ;
  - `commands.rs`, pour les comptes (voir « Merge notes ») ;
  - `sidebar/view.rs` (A) et `jump/mod.rs` (B), sur des fonctions distinctes.

  Fusion A puis B.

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
- **Valeurs fixées par la spec pour J4c :**
  - format de `ui.windows` : `{"windows": [{"id": "w-…", "kind": "full" | "tabs", "space": "<id>" | "" | null,
    "bounds": {x, y, w, h}, "state": "windowed" | "maximized" | "fullscreen", "display": "<uuid>", "active_tab":
    "t-…"}], "focused": "w-…"}` ;
  - écrit **500 ms** après le dernier déplacement ou redimensionnement, jamais pendant une fermeture ni en plein
    écran ou réduit ;
  - lecture au lancement en **300 ms** au plus ;
  - premier lancement en **1200×760** ; fenêtre d'onglets en **1120×740** ;
  - titre `<indicateur><espace> — <onglet>` ; fenêtre d'onglets `<onglet> — <espace>` ; indicateur `● ` ;
  - ⌘⇧N sous macOS seulement ;
  - pas d'onglets natifs macOS (`tabbing_identifier` absent) ;
  - `QuitMode::Explicit` **posé** : `gpui_platform::application().with_quit_mode(QuitMode::Explicit)` dans
    `main.rs`, tâche 1. `QuitMode::Default` vaut `LastWindowClosed` sous Linux et Windows, où gpui quitterait
    lui-même sans passer par `begin_quit`.

Règles du dépôt et de la machine (reprises de J4a) :

- **Jamais ouvertes ni lues** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane` de Zed (GPL),
  ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca` (données réelles
  du propriétaire) ; le dire à chaque sous-agent. Orca (MIT, clone local) et les sources de gpui dans
  `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; un document n'a qu'un écrivain dans
  l'app (son `SpaceDoc` ; `Link` pour `ui.windows`). **Jamais d'écriture d'un document en lecture seule**, même au
  geste.
- **Une seule liaison, une seule connexion** (spec §5.4) : `Link::connect` n'est appelé que par `windows::launch`
  (lancement) et par la reconnexion de `Link` (« Réessayer », minuteur) ; jamais par une `Shell`.
- **Pas de reprise d'entité** : une méthode de `Link` ne met jamais à jour une `Shell` ni ne lit la `Shell` en cours
  de mise à jour ; un appel qui doit le faire est une fonction libre de `windows` sur `&mut App`, ou passe par
  `cx.defer`. `set_menus` (qui lit le registre de `Link`) part toujours par `cx.defer`.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` (crate bibliothèque) en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`,
  `test_support::Daemon`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec
  échéance (`harness::wait`, `test_support::until`), horloge simulée (`cx.executor().advance_clock`) pour les délais.
  Faux démons : `test_support::fake_daemon_answering(paths, caps, |method| …)` pour tout faux qui répond ou note
  (`NO_REPLY` pour une requête laissée sans réponse) ; `fake_daemon_with` répond `Ok(Empty)` à tout. Réutiliser les
  faux de J4 (`daemon_link::tests::{Fake, fake, layout_reply, status_fake, until, wait}`,
  `view_slot::daemon_tests::{Fake, fake, fake_with}`) plutôt que d'en écrire un troisième.
- **Fenêtres dans les tests** : un test n'ouvre **jamais plus d'une app ni d'une fenêtre GPUI réelles à la fois** sur
  la machine ; tout test à plusieurs fenêtres tourne sur la plateforme de test de gpui (`#[gpui::test]`,
  `TestAppContext`, `VisualTestContext`), fenêtres ouvertes **avec `Root`** (comme le harnais) : `toast_window`,
  `front_order` et la liste du menu filtrent `has_root`. **Jamais `WindowBounds::Maximized` ouvert dans un test** (gpui
  appelle `zoom()`, `unimplemented!()` sur `TestWindow`, `platform/test/window.rs:577`), **jamais `MinimizeWindow` ni
  `ZoomWindow` envoyés** (`TestWindow::{minimize, zoom}`, `window.rs:573-579`). Aucun test n'exige `window_stack()`
  (`None` sur la plateforme de test).
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()`, ambre `#e0a458`
  réservé au focus clavier et au non-lu.
- **Zoom de l'interface (J4d)** : toute dimension fixe d'une UI neuve passe par `nyris_ui::zoom::scaled(px, cx)` :
  puces (largeur par `tab_widths(…, zoom)`, hauteur `scaled(BAR_HEIGHT)`), bloc et bouton « Choisir un espace »,
  ligne « Dans une autre fenêtre » d'une carte (hauteur de carte de `sidebar/card.rs`), barre de titre d'une fenêtre
  d'onglets. Les **tailles de fenêtre** (`DEFAULT_SIZE`, `TAB_WINDOW_SIZE`, `MIN_*`) ne se zooment pas.
- **Glisser** : tout seuil se mesure par `tab_drag::started(self.press_origin(), position)` (`DRAG_START` = 12 px) ;
  `DraggedTab { tab }` n'a pas de champ d'origine (gpui en fige la charge au rendu).
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` (tests `defaults_cover_spec_table`,
  `no_default_chord_shadows_a_single_key`, `no_dead_keys_in_defaults`) ; équivalents de touches décidés par
  `keymap::uses_key_equivalents` seul. Touches déjà prises, à ne pas viser : ⌘J, ⌘= ⌘+ ⌘- ⌘0, Ctrl-Tab /
  Ctrl-Maj-Tab, ⌘⌥] ⌘⌥[, ⌘] ⌘[ (contextes `Terminal` et `ViewSlot`), ⌘⇧↩ / Ctrl-Maj-↩, Maj-F10 / Menu, ⌘M,
  Ctrl-⌘F, ⌘⇧W, Alt-F4, ⌘} ⌘{, ⌘1–9, Ctrl-1–9 (macOS), ⌘R, et `ctrl-shift-n` (`NewWorkspace`, Linux et Windows).
  `cmd-shift-n` est libre.
- **Contexte `ViewSlot`** : ⌘W est `ClosePane` dans les contextes `Terminal` **et** `ViewSlot` (`close_pane` pour un
  terminal, `close_view` pour une vue typée), ⌘] ⌘[ aussi ; tout comportement d'une fenêtre d'onglets lié à ⌘W vaut
  pour les deux.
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
- `App::window_stack() -> Option<Vec<AnyWindowHandle>>` (`app.rs:1726`) : `Some` (avant → arrière) sous macOS et X11,
  `None` sous Wayland, Windows et la plateforme de test.
- `QuitMode` (`app.rs:531`) : `Default` = `Explicit` sous macOS, `LastWindowClosed` ailleurs ; gpui y appelle
  `cx.quit()` lui-même après les rappels `on_window_closed`. `Application::with_quit_mode` (`app.rs:296`).
- Menus macOS : gpui ne branche la liste native des fenêtres (`setWindowsMenu`) que sur un menu nommé exactement
  `"Window"` ; notre menu s'appelle « Fenêtre » et le reste (décision 25).
- `TitleBar::window_options()` (gpui-component 1.0.0, `title_bar.rs:101`) pose `app_owns_titlebar_drag: true` : toute
  `WindowOptions` se construit avec `..TitleBar::window_options()`, comme `main.rs`.
- Plateforme de test : plusieurs fenêtres possibles ; `display_id` ignoré (tout sur l'écran principal, 1920×1080) ;
  `TestWindow::bounds()` rend les bornes d'ouverture, `window_bounds()` toujours `Windowed`, `is_maximized()` toujours
  faux, `is_fullscreen()` suivi par `toggle_fullscreen` ; UUID d'écran aléatoire ; `simulate_display_added/removed`
  existent ; les positions de souris hors fenêtre sont livrées ; `TestWindow::mouse_position()` vaut (0,0) (lire la
  position dans l'événement) ; `cx.active_window()` ne suit `activate_window()` que si le test le fait
  (`vcx.update(|window, _| window.activate_window())`).
- `LinkEvent::Connected { focus }` est émis **une fois par connexion**, environ quand les projets sont relus (jusqu'à
  `REQUEST_TIMEOUT` après que `Link.conn` est posé) : une `Shell` créée après ne le reçoit jamais.

## Review Focus

1. **Quitter avec une fenêtre d'onglets ouverte, ou fermer la dernière fenêtre complète (les trois OS)** : toutes les
   fenêtres restent dans `ui.windows` (la dernière fermée comprise, à ses bornes d'avant la fermeture), et les
   écritures retenues (onglet actif changé dans les 300 ms, fenêtre déplacée dans les 500 ms) partent avant l'arrêt
   → `closing_last_full_window_quits_and_keeps_records`, `quit_flushes_docs_then_windows` (Task 2).
2. **Relancer après avoir débranché l'écran secondaire, ou avec des bornes hors écran ou trop petites** : la fenêtre
   s'ouvre sur l'écran principal, centrée, ramenée à sa zone visible, jamais invisible → `place_*` (Task 1),
   `unplugged_display_restores_on_primary` (Task 8).
3. **Deux enregistrements qui montrent le même espace** (document écrit à la main ou par une version plus ancienne),
   ou activer un espace déjà montré ailleurs : une seule fenêtre complète le montre, l'autre met la première au
   premier plan → `duplicate_space_records_restore_once`, `activating_space_shown_elsewhere_focuses_it` (Task 2).
4. **Arrachement qui n'a pas de cible sûre** : relâché dans la marge de 36 px, sur deux fenêtres qui se recouvrent, sur
   un autre écran, sur Réglages, ou document en lecture seule : aucune écriture parasite, aucune fenêtre vide, aucun
   terminal déplacé → `tear_target_rules`, `tear_off_read_only_does_nothing` (Task 5).
5. **Fenêtre d'onglets qui se vide** (dernier onglet fermé par ⌘W sur un terminal ou une vue, sorti avec 0, fusionné
   dans un split, renvoyé) : elle se ferme d'elle-même ; une clé `window` qui désigne une fenêtre disparue montre
   l'onglet dans la fenêtre complète sans rien écrire → `last_tab_leaving_closes_tab_window`,
   `stale_window_key_shows_in_full_window_no_write` (Task 4).
6. **Jamais deux vues sur un terminal, jamais l'actif de la complète changé par une fenêtre d'onglets** : fenêtre
   d'onglets restaurée, onglet chaud déplacé, clic dans un panneau d'une fenêtre d'onglets → `restored_tab_window_never_attached_in_full`,
   `warm_tab_moved_away_detached_first`, `click_pane_in_tab_window_keeps_full_active` (Task 4).
7. **Veille d'un espace montré par une autre fenêtre** (C2) : refusée, aucun terminal tué →
   `sleep_refused_for_space_shown_by_any_window` (Task 2).

---

### Task 1 : `ui.windows` — format, placement, lecture au lancement, écriture différée (seule)

**Files :**
- Create `crates/nyris-app/src/windows/{mod.rs,doc.rs,place.rs}`.
- Modify `crates/nyris-app/src/{main.rs,daemon_link.rs,shell.rs}`, plus les appelants de test de `Shell::new` et
  `Shell::build`, migrés dans le même commit : `shell.rs` l. ~1449, ~4526, ~4697 et `tab_area.rs` l. ~2080
  (`harness::open_shell`).
- Test : `#[cfg(test)]` de `doc.rs`, `place.rs`, `mod.rs`, `shell.rs`.

**Interfaces :**
- Consumes (code) :
  - `layout::{WINDOWS, LayoutError{Unreadable, TooNew(u32)}}` ;
  - `Link::{install, global, connection, connect, flush_all, offered, projects}`, `Link._quit`
    (`cx.on_app_quit(Self::flush_all)`), `LinkEvent::Connected { focus }` ;
  - `Connection::{supports, named_layouts}`. `named_layouts` (`client.rs` l. ~391) renvoie déjà `unknown_method`
    sans rien envoyer pour `ui.windows` sans `CAP_LAYOUT_TABS`.
  - `CAP_LAYOUT_TABS`, `space_doc::ReadOnly::{TooNew, Unreadable, OldDaemon}` et `ReadOnly::text()` ;
  - `daemon_link::old_daemon_toast`, `menus::show_toast` ;
  - `test_support::fake_daemon_answering`, `NO_REPLY`.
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
      WinPlacement` :
      - écran : celui dont `uuid == rec.display`, sinon le principal ;
      - taille au moins `min` et au plus la zone visible ;
      - bornes gardées si elles recouvrent la zone visible de cet écran d'au moins `min.w / 2` en largeur **et**
        `min.h / 2` en hauteur (Orca) ; sinon centrées dans la zone visible de l'écran principal ;
      - plein écran gardé seulement si l'écran et les bornes l'étaient (Orca `window-list-restore-plan.ts:207-219`),
        sinon `Windowed` ;
      - `positions == false` (Wayland) : origine ignorée, fenêtre centrée (le compositeur décide), taille et état
        gardés.

      Les bornes sont dans l'espace que rendent `Window::bounds()` et `visible_bounds()` sur la plateforme (relatif à
      l'écran sous macOS, global ailleurs) : aucune conversion.
    - `pub(crate) fn window_bounds(p: &WinPlacement) -> WindowBounds` (`Maximized(b)` / `Fullscreen(b)` /
      `Windowed(b)`).
    - `pub(crate) fn positions_supported(cx: &App) -> bool` (`cx.compositor_name() != "Wayland"`).
  - `daemon_link.rs` :
    - `Link.ready: bool` et `pub(crate) fn ready(&self) -> bool`. Posé à `true` **dans la même `update`** qui émet
      `LinkEvent::Connected` ; remis à `false` là où `Disconnected` est émis. Entre la pose de `Link.conn` et
      `Connected`, les projets se relisent (jusqu'à `REQUEST_TIMEOUT`) : `connection().is_some()` ne suffit pas.
    - `pub(crate) fn paths(&self) -> &Paths` : `Shell` ne reçoit plus `Paths`, et `import_config` le lit ici.
  - `windows/mod.rs` :
    - `pub(crate) const WINDOWS_SAVE_DELAY: Duration = 500 ms; LAUNCH_WAIT: Duration = 300 ms`.
    - `pub(crate) struct WindowSet { doc: WindowsDoc, open: HashMap<String, (AnyWindowHandle, WeakEntity<Shell>)>,
      version: Option<u64>, read_only: Option<ReadOnly>, loaded: bool, save: Task<()>, quitting: bool }`, champ
      `Link.windows`.
    - `Link::load_windows(&mut self, cx) -> Task<Option<WindowsDoc>>` : attend `ready()`, puis lit `ui.windows`.
      - Sans `CAP_LAYOUT_TABS`, la garde de `named_layouts` refuse sans rien envoyer : `None`, et
        `read_only = OldDaemon` (toast de `old_daemon_toast`, déjà posé par `Link::connected`).
      - `TooNew` : `None`, lecture seule.
      - `Unreadable` : `None` ; le document est **remplacé** à la première écriture (décision 6).
    - `Link::track(&mut self, rec: WinRecord, handle: AnyWindowHandle, shell: WeakEntity<Shell>, window: &mut
      Window, cx)` : enregistre la fenêtre. `observe_window_bounds` appelle `record_bounds`, et
      `observe_window_activation` tient `focused`.
    - `Link::update_record(&mut self, id: &str, cx, f: impl FnOnce(&mut WinRecord))` : modifie l'enregistrement en
      mémoire tout de suite et écrit `WINDOWS_SAVE_DELAY` après le dernier changement (minuterie relancée).
    - `fn record_bounds(window: &Window, rec: &mut WinRecord)` :
      - `state` = `Fullscreen` si `is_fullscreen()`, `Maximized` si `is_maximized()`, sinon `Windowed` ;
      - `bounds` = `window.bounds()` **seulement** en `Windowed` (Orca : les bornes normales restent) ;
      - `display` = `window.display(cx)` → `uuid()`.
    - `Link::begin_quit(&mut self)` : `quitting = true`, plus aucune écriture différée ni aucun retrait
      d'enregistrement. Appelé **de façon synchrone avant chaque `cx.quit()`** de Nyris : l'action `Quit` de
      `menus.rs` et le rappel `on_window_closed` de `main.rs`. Une fenêtre d'onglets fermée pendant l'arrêt garde
      ainsi son enregistrement.
    - `Link::flush_windows(&mut self, cx) -> impl Future<Output = ()>` envoie l'état en mémoire : c'est la seule
      écriture permise malgré `quitting`.
    - `Link::flush_all` existe déjà et ne vide que les `SpaceDoc`. Il ajoute `flush_windows` à la fin du **même**
      futur : les `SpaceDoc` partent d'abord, puis `ui.windows`. Spec §5.4 : le dernier changement d'onglet part avant
      que les fenêtres cessent d'être écrites.
    - Écriture :
      - **jamais avant que `load_windows` ait abouti** (`WindowSet.loaded`), sinon une fenêtre par défaut déplacée
        pendant un démarrage lent écraserait le document de toutes les autres ;
      - jamais en lecture seule, jamais si `quitting` ;
      - `conflict` : relecture de la version, puis réécriture de l'état en mémoire (l'app possède ce document), en
        3 essais comme `LAYOUT_TRIES`.
  - `windows::launch(cx: &mut App)`, seul appel de `main.rs` à la place du bloc d'ouverture :
    - `Link` est déjà installé (`Link::install` dans `main.rs`, inchangé) ;
    - `windows::launch` appelle **une seule fois** `Link::connect(true)`, qui sort de `Shell::launch` (C4) ;
    - il attend `load_windows` au plus `LAUNCH_WAIT`.
    - **En tâche 1, une seule fenêtre :**
      - le premier enregistrement `Full` (bornes, état et écran par `place`, et son espace) ;
      - faute de document : 1200×760 centrée, `StartSpace::LastActive` (comportement J3 : l'espace que rend le
        démon) ;
      - document arrivé après l'échéance : la fenêtre par défaut **prend l'identifiant** du premier enregistrement
        `Full` et monte son espace, mais pas ses bornes (décision 7). Les enregistrements pas encore ouverts restent
        dans `WindowSet.doc`, et une seule écriture fusionnée suit.
    - Repris **une seule fois**, après la première ouverture, comme le fait `main.rs` aujourd'hui :
      `keymap::show_errors`, `show_watch_off`, `settings::show_warnings`, `terminal::theme::report` et
      `cx.activate(true)`. Si aucune fenêtre ne s'ouvre, `cx.quit()`, après `begin_quit`.
    - **Chemin d'ouverture commun** (fonction privée de `windows/mod.rs`, que la tâche 2 rend publique comme
      `open_window`) :
      - `WindowOptions { window_bounds, display_id, window_min_size: MIN_FULL ou MIN_TABS, titlebar:
        Some(TitlebarOptions { title: Some("Nyris".into()), ..TitleBar::title_bar_options() }),
        ..TitleBar::window_options() }`, sans `tabbing_identifier` ;
      - `nyris_ui::follow_system_appearance(window, cx)` ;
      - `Shell::new(init, …)`, puis `Link::track`.
  - `main.rs` :
    - `gpui_platform::application().with_quit_mode(QuitMode::Explicit)` ;
    - le rappel `on_window_closed` existant appelle `begin_quit` avant son `cx.quit()`. La tâche 2 le réécrit.
  - `Shell` :
    - champs `window_id: String` et `kind: WinKind` ;
    - `pub fn new(init: WindowInit, window, cx) -> Self` = `build(&init, …)` puis `launch(window, cx)`.
    - `pub(crate) struct WindowInit { pub id: String, pub kind: WinKind, pub space: StartSpace }` et
      `pub(crate) enum StartSpace { LastActive, Empty, Space(String) }`. `Empty` et `Tabs` servent aux tâches 2 et 4.
    - `Shell::launch(&mut self, window, cx)` ne se connecte plus. Elle pose `launch_focus`. Si `Link::ready()`,
      elle appelle tout de suite `self.connected(true, window, cx)`, car le `Connected` de la liaison est déjà passé.
      Sinon, l'abonnement existant à `LinkEvent` le fera.
    - Au premier branchement, `attach` monte l'espace de `init.space` : `LastActive` monte `offered` (comme J3),
      `Space(id)` monte `id`, `Empty` ne monte rien. Les branchements suivants gardent l'espace courant.
    - Chaque changement d'espace appelle `update_record(|r| r.space = …)`.
    - `Shell` ne reçoit plus `Paths` et ne peut donc plus installer `Link` : `Shell::build` prend
      `Link::global(cx)`, qui doit exister (`main.rs` l'installe avant toute fenêtre).
  - **Appelants de test.** `#[cfg(test)] impl WindowInit { pub(crate) fn first() -> Self }` (`w-test`, `Full`,
    `LastActive`). Chaque appelant installe d'abord `Link::install(paths, cx)` (ceux de `shell.rs` l. ~1449 et ~4697
    retirent déjà la liaison précédente), puis construit la `Shell`. Les harnais au démon réel, qui comptaient sur la
    connexion de `Shell::new` (`tab_area.rs` `harness::open_shell` l. ~2072, `shell.rs` l. ~4526), appellent ensuite
    eux-mêmes `link.update(cx, |l, cx| l.connect(true, cx))`. Sans cela, tout test `Harness` attendrait une
    connexion qui ne vient jamais.
- [ ] **Step 1 : tests rouges** :
  - `doc.rs` : `windows_doc_round_trip` (deux enregistrements `full` et `tabs`, `space` `""` et `null`, clé inconnue à
    la racine et dans un enregistrement, un enregistrement `"kind": "dashboard"` → égal après
    `parse_windows(to_json_windows(..))`, `dashboard` gardé dans `others`) ; `windows_doc_versions` (`""` → défaut,
    `{"v":2,"windows":[]}` → `TooNew(2)`, `"["` → `Unreadable`, `bounds` sans `w` → `Unreadable`).
  - `place.rs` (écrans injectés ; principal (0,0,1920,1080) zone visible (0,25,1920,1055), secondaire uuid `"B"`
    (0,0,2560,1440)) :
    - `place_on_known_display` : uuid `"B"`, (100,100,1200,760) → écran B, bornes gardées ;
    - `unknown_display_falls_back_to_primary_centered` : uuid `"X"` → principal, (360,185,1200,760) ;
    - `half_min_visible_rule` : min 640×400 ; recouvrement de 319 px en largeur → recentrée ; 320 px → gardée ;
    - `oversized_clamped_to_visible` : 3000×2000 → 1920×1055 ;
    - `undersized_raised_to_min` : 300×200 → 640×400 ;
    - `fullscreen_dropped_when_display_missing` ;
    - `wayland_keeps_size_and_state_only` : `positions: false`, (900,40,800,600) `Maximized` → origine centrée,
      800×600, `Maximized`.
  - `mod.rs` (faux démon `fake_daemon_answering` qui note les requêtes, horloge simulée, plateforme de test) :
    - `windows_write_debounced_500ms` : deux `record_bounds` à 100 ms d'écart → aucun `LayoutSet` de `ui.windows` à
      499 ms après le second ; un seul à 500 ms, avec les secondes bornes ;
    - `fullscreen_keeps_windowed_bounds` : `toggle_fullscreen` → écrit `"state":"fullscreen"` et les `bounds` d'avant ;
    - `launch_restores_first_full_record` : document à un enregistrement (40,60,1000,700), espace `ws:a` → la fenêtre
      ouverte a ces bornes (`window.bounds()`) et affiche `a` ;
    - `launch_waits_300ms_then_default` : `LayoutGet` sans réponse (`NO_REPLY`), `advance_clock(300 ms)` → une
      fenêtre 1200×760 ;
    - `old_daemon_never_touches_windows` : démon sans `layout.tabs.v1` → aucun `LayoutGet` ni `LayoutSet` de
      `ui.windows` envoyé, même après un déplacement ; une fenêtre 1200×760 ;
    - `too_new_windows_doc_never_written` : `{"v":2,…}` → fenêtre par défaut, aucun `LayoutSet` après un déplacement ;
    - `unreadable_windows_doc_replaced` : `"["` → un `LayoutSet` lisible après un déplacement ;
    - `no_windows_write_before_load` : `LayoutGet` retardé ; fenêtre par défaut déplacée, `advance_clock(500 ms)` →
      aucun `LayoutSet`. Réponse à deux enregistrements → la fenêtre porte l'identifiant du premier ; un seul
      `LayoutSet`, qui contient les deux, le second avec ses bornes d'origine ;
    - `windows_conflict_rewrites_own_state` : `conflict` sur la première écriture → relecture, réécriture, contenu =
      l'état en mémoire ;
    - `quit_flushes_windows_after_docs` : `flush_all` → le journal du faux note le `LayoutSet` de `main` avant celui
      de `ui.windows` ;
    - `launch_connects_once` : `windows::launch` → une seule connexion au faux. Une `Shell` créée après `ready()`
      monte son espace sans autre `Connected`, et `Fake::asked("Status")` == 1 (C4).
  - `shell.rs` : `shell_built_after_ready_attaches_at_once` : liaison prête, puis `Shell::new(WindowInit { space:
    Space("a"), .. })` → `a` affiché sans nouvel événement de la liaison ; aucun `LayoutGet` de `main`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes. `QuitMode` n'a pas de test
  automatique (constructeur de `main.rs`) : vérification manuelle sous Linux, ligne ajoutée plus bas.
- [ ] **Step 5 :** commit « app : document des fenêtres, lu au lancement, écrit en différé ».

### Task 2 : plusieurs fenêtres complètes, un espace par fenêtre, nouvelle fenêtre, fermeture et sortie (seule)

**Files :**
- Modify `crates/nyris-app/src/` :
  - `windows/mod.rs`, `main.rs`, `menus.rs`, `shell.rs`, `floating.rs`, `history.rs` ;
  - `sidebar/{view.rs,card.rs,sleep.rs,org.rs}` ;
  - `status_bar.rs`, `daemon_link.rs`, `tab_area.rs`, `tab_switcher.rs`, `jump/mod.rs` (lecteurs de
    `Shell.workspace`) ;
  - `commands.rs`, `keymap/defaults.rs` ;
  - `keymap/watch.rs`, pour ses tests seulement, l. ~778 et ~849 : `MainWindow` disparaît.
- Test : `#[cfg(test)]` de `windows/mod.rs`, `shell.rs`, `history.rs`, `sidebar/{view.rs,sleep.rs,org.rs}`,
  `menus.rs`, `keymap/defaults.rs`, `commands.rs`.

**Interfaces :**
- Consumes :
  - tâche 1 ;
  - `Shell::{activate_workspace(id, focus, window, cx), show_space, mount, current_space, history_step(back, window,
    cx), recent_spaces, attach, connected, hide_floating, toggle_floating}`. `fn mount` est privée et passe en
    `pub(crate)`.
  - `Shell.{areas, _areas, workspace, floating, history, park_policy, park_timer, park_at}` et
    `Shell::{hidden_tabs, schedule_parking, park_due}` ;
  - `Link::doc`, `SpaceDoc::flush`, `Floating::{new, show, hide}`, `TabArea::{park, park_tabs}` ;
  - `History::{back, forward, visit, recent}` ;
  - `jump::open_jump_palette`, `OpenJumpPalette`, `keymap::shortcut_text` ;
  - `menus::{toast_window, has_root, front_order, MainWindow}` ;
  - `sidebar::sleep::{can_sleep, allowed}`, `sidebar::org::workspace_items(ws, snap, shown)` ;
  - `SidebarView`, `Paint` (`sidebar/view.rs`) ;
  - `status_bar::resources(shell, cx)` ;
  - `parking::{TabKey, Policy, to_park, next_deadline}`, inchangés.
- Produces :
  - **Ouverture**. `pub(crate) fn windows::open_window(rec: WinRecord, cx: &mut App) ->
    Task<Option<AnyWindowHandle>>` : `place`, puis le chemin commun de la tâche 1. C'est le seul chemin d'ouverture,
    et une fonction libre (voir Architecture).
  - **`windows::launch` ouvre tous les enregistrements**, l'un après l'autre : les `Full` dans l'ordre du document,
    puis les `Tabs` (tâche 4). Il finit par `activate_window` de `focused` (Orca : principale d'abord, onglets
    ensuite). Deux enregistrements `Full` du même espace : le second s'ouvre vide (`space: None`).
  - **Registre**, lu dans les enregistrements de `WindowSet` et jamais dans les `Shell` :
    - `Link::window_showing(&self, space: &str) -> Option<(String, AnyWindowHandle)>` : la fenêtre complète qui le
      montre ;
    - `Link::spaces_elsewhere(&self, window: &str) -> HashSet<String>` ;
    - `Link::full_windows(&self) -> usize` ;
    - `Link::shown_spaces(&self) -> HashSet<String>` : espaces d'une fenêtre complète **ou** d'un enregistrement
      `Tabs` (C2).

    Réglages n'est jamais dans le registre : ni compté, ni cible, ni écrit.
  - **`pub(crate) fn windows::claim_space(space: &str, by: &str, cx: &mut App)`**. Avant tout montage, elle appelle
    **directement** `Shell::release_space(space)` sur toute **autre** fenêtre, que l'espace y soit affiché ou
    seulement gardé chaud dans `areas`. Les vues sont lâchées tout de suite (pas d'événement différé) ; leurs
    `TerminalDetach` partent ensuite, de leurs tâches Tokio. Elle saute `by` : la fenêtre en cours de mise à jour
    n'est pas joignable par son handle. L'appelant lâche lui-même ses propres vues.
    **Décision (revue T2) :** l'ordre `TerminalDetach` (A) / `TerminalAttach` (B) n'est pas exigé : le démon tient
    chaque flux par `(connexion, stream_id)`, les ids ne se répètent pas, et un détachement ne touche ni vues ni
    pilote.
  - **`Shell::activate_workspace`.** Espace montré par une autre fenêtre complète : `activate_window` de celle-ci, et
    rien d'autre. Sinon, comme avant, via `claim_space`.
    `jump::activate_tab` (onglet d'un autre espace) passe par le même refus avant tout `doc.activate`.
  - **`Shell::release_space(&mut self, space: &str, window, cx)`** retire `areas[space]` et `_areas[space]`. Si
    c'était l'espace affiché, la fenêtre passe à l'état vide et `update_record(|r| r.space = None)`.
  - **État vide.**
    - `Shell.workspace` devient `Option<Entity<TabArea>>`, où `None` est l'état vide. Le compilateur liste les
      lecteurs, dans `shell.rs`, `tab_switcher.rs`, `status_bar.rs`, `jump/mod.rs` et `tab_area.rs`. Sans zone, les
      actions d'onglet et de panneau ne font rien.
    - `Shell::shown_space(&self, cx) -> Option<String>`, où `None` est l'état vide.
    - `current_space` garde sa signature (`String`, `""` pour « Hors projet ») et vaut
      `shown_space().unwrap_or_default()`. Ses quelque 30 appelants (préremplissage de projet dans
      `sidebar/{new_workspace,add,clone,pending}.rs`, `sidebar/menu.rs::target`, `jump`) n'y lisent qu'un projet ou
      un dossier par défaut : « Hors projet » leur convient dans l'état vide.
    - Passent par `shown_space` : `show_space` (`current: Option<&str>`), `activate_workspace`, `history_step`,
      `attach`, `release_space`, `move_space_to_new_window`, le titre et `SidebarView::set_active`. Sinon, une
      fenêtre vide ne pourrait pas ouvrir « Hors projet ».
  - **Rendu de l'état vide** (`StartSpace::Empty`, espace parti) : zone centrée « Choisir un espace » et bouton
    « Palette de saut » (raccourci par `shortcut_text`, `OpenJumpPalette`), toutes dimensions par
    `zoom::scaled`. ⌘T, ⌘W et Ctrl-Tab n'y font rien. F6 garde les régions, et `Main` y tient le bouton.
  - **Barre de gauche par fenêtre.**
    - `SidebarView.active: Option<String>` et `SidebarView::set_active(&mut self, active: Option<String>, cx)`,
      appelé par `Shell` à chaque montage et à chaque `release_space`. Il remplace **tous** les `m.active()` de
      `sidebar/view.rs` : `Paint.active` (l. ~259), le menu de carte (l. ~478) et l. ~1541.
    - `ProjectsModel::{active, set_active, active_project}` gardent leur rôle : projet de l'espace activé en dernier,
      réglages du projet, dialogue de création.
    - `Paint.elsewhere: HashSet<String>`, tiré de `Link::spaces_elsewhere(window_id)`. La carte d'un tel espace
      (`sidebar/card.rs`) porte la mention « Dans une autre fenêtre » : texte `muted`, hauteur de ligne par
      `zoom::scaled`, et ajoutée au libellé AccessKit de la carte.
    - `plan.rs` et ses goldens ne changent pas.
  - **Veille (C2).**
    - `sleep::can_sleep(ws: &v1::Workspace, shown: &HashSet<String>) -> Result<(), &'static str>` refuse tout espace
      de `shown`, avec le texte « L'espace affiché ne se met pas en veille ».
    - `allowed` lit `Link::shown_spaces()`.
    - `org::workspace_items(ws, snap, shown: &HashSet<String>)`, avec `view.rs` qui passe le même ensemble. Le repère
      « J4c, C2 » de `sleep.rs` est retiré.
  - **Historique.**
    - `History::back(&mut self, current: &str, alive: impl Fn(&str) -> bool, skip: impl Fn(&str) -> bool) ->
      Option<String>`, et `forward` à l'identique.
    - `step` dépile jusqu'au premier espace vivant, non sauté et différent de `current` :
      - un espace mort est jeté, comme aujourd'hui ;
      - un espace sauté passe sur l'autre pile, **après** `current` et dans l'ordre où il a été dépilé : jamais jeté ;
      - si aucun espace n'est trouvé, les sautés sont remis à leur place sur leur pile et les morts restent jetés.
    - `Shell::history_step` passe `skip = |id| link.window_showing(id)` (une autre fenêtre que celle-ci).
  - **Stationnement à l'échelle de l'app** (spec §5.5 : « les 4 onglets cachés les plus récents de l'app », carry
    P74).
    - `park_policy`, `park_timer` et `park_at` passent de `Shell` à `Link`.
    - `Shell::schedule_parking` envoie la liste des onglets cachés de ses zones, `Shell::hidden_tabs` inchangé, à
      `Link::hidden_changed(&mut self, window: &str, hidden: Vec<(TabKey, Instant)>, cx: &mut Context<Self>)`. `Link`
      garde une liste par fenêtre et une seule minuterie.
    - À l'échéance, `windows::park_due(cx: &mut App)` (fonction libre, par `cx.defer`) demande à chaque `Shell` de
      stationner ses onglets échus (`TabArea::park_tabs`). `parking::to_park` est inchangé, et la clé `(couche,
      onglet)` ne collisionne pas entre fenêtres.
  - **Ressources.** `status_bar::resources(shell: &Shell, cx: &App)` garde sa signature. Il additionne les vues de
    `shell` et celles des autres `Shell` du registre, la sienne exclue : elle est en cours de rendu. `shown` reste
    celui de la fenêtre.
  - **Terminal flottant** (un seul `SpaceDoc` `floating`, montré par une seule fenêtre).
    - `Link.floating_in: Option<String>`.
    - `Link::doc_entry(&mut self, name: &str, dir: &str, cx) -> Entity<SpaceDoc>` crée ou rend le document **sans**
      `unhide` ni relecture. `Shell::build` prend le flottant par elle, et non plus par `link.doc(FLOATING, …)`, qui le
      réaffichait et le relisait pour chaque fenêtre (C4).
    - `Floating::new` ne stationne le document (`TabArea::park`) que si `floating_in` est `None`. Sinon, il lâche
      seulement ses vues.
    - `Floating::release(&mut self, cx)` lâche les vues (`TabArea::drop_views`, la moitié « vues » de `park`, sans
      `doc.park()`) et pose `visible = false`.
    - ⌘⌥A dans B alors que A le montre : `windows::claim_floating(by: &str, cx: &mut App)` appelle
      `Shell::release_floating` (`Floating::release`) dans A, puis B le montre et `floating_in = Some(B)`.
    - `hide_floating` dans la fenêtre qui le montre : comme aujourd'hui, et `floating_in = None`.
  - **Pas de document partagé relu par fenêtre (C4).** `Shell::build` ne demande à `Link` que le document de son
    espace de départ, au montage (`LastActive` : `main` comme aujourd'hui), et le flottant par `doc_entry`. Ouvrir une
    fenêtre B n'envoie aucun `LayoutGet` de `main` ni de `floating`.
  - **Fermeture** (rappel `cx.on_window_closed` de `main.rs`, réécrit) :
    - fenêtre hors du registre (Réglages) : rien ;
    - fenêtre complète qui n'est pas la dernière : enregistrement retiré, écriture différée ;
    - **dernière fenêtre complète** : enregistrement gardé, puis `begin_quit` et `cx.quit()` (`on_app_quit` →
      `Link::flush_all`). L'arrêt ferme Réglages et les fenêtres d'onglets, dont les enregistrements sont gardés.
      La branche « plus aucune fenêtre » (`cx.windows().is_empty()`) reste.
    - fenêtre d'onglets : voir la tâche 4.

    Le rappel s'exécute avant le test de gpui « dernière fenêtre fermée », et `QuitMode::Explicit` (tâche 1) le rend
    seul juge sur les trois OS. Les écritures retenues des `SpaceDoc` d'une fenêtre fermée sont vidées (J4a,
    inchangé).
  - **`MainWindow` disparaît.**
    - `menus::toast_window` rend l'active si elle a `has_root`, sinon la première fenêtre complète du registre, sinon
      la première qui a `has_root`.
    - Les tests qui posaient `MainWindow` (`menus.rs` `toast_window_skips_windows_without_root`, `keymap/watch.rs`
      l. ~778 et ~849) passent par une fenêtre ouverte avec `Root`.
    - `sidebar/drag.rs` et le test `shell.rs` qui appellent `toast_window` ne changent pas.
  - **`front_order` (`menus.rs`, `BringAllToFront`)** : `cx.window_stack()` quand il rend `Some`, renversée (arrière →
    avant), sinon l'ordre de création actuel, puis l'active en dernier, filtré par `has_root`. Le test
    `bring_all_to_front_activates_active_last` tourne sur `None` et reste vert sans changement.
  - **Démon sans `layout.tabs.v1`** (spec §5.3 : « une seule fenêtre non restaurée ») : `NewWindow`, « Déplacer
    l'espace / l'onglet vers une nouvelle fenêtre » et l'arrachement sont refusés avec `daemon_link::old_daemon_toast`
    (« Démon trop ancien : onglets et fenêtres indisponibles », « Redémarrer le démon »). Test
    `old_daemon_refuses_new_window`.
  - **Commande `NewWindow`** « Nouvelle fenêtre », catégorie « Fenêtres » (libellé et catégorie exacts : le test
    annexe refuse « Fenêtre » sans s) :
    - `open_window` d'un enregistrement `Full`, `space: None`, bornes `None` à l'ouverture (cascade de gpui),
      `new_window_id()` ;
    - liaison `cmd-shift-n` sous macOS, aucune ailleurs (`ctrl-shift-n` est `NewWorkspace` sous Linux et Windows) ;
    - ligne `SPEC` `(mac="cmd-shift-n", linux/windows=aucune, NewWindow)` ;
    - câblée dans `Shell::render` (porte `every_command_is_wired`, `shell.rs` l. ~1566).
- [ ] **Step 1 : tests rouges** (plateforme de test, faux démon sauf mention) :
  - `new_window_opens_empty_state` : `NewWindow` → `cx.windows()` +1, texte « Choisir un espace » ; un `LayoutSet` de
    `ui.windows` à deux enregistrements après 500 ms, le second `space: null`.
  - `second_window_does_not_reload_shared_docs` (C4) : le flottant est montré dans A ; `NewWindow` → aucun
    `LayoutGet` de `main` ni de `floating` envoyé, et le flottant toujours montré dans A, avec ses vues.
  - `activating_space_shown_elsewhere_focuses_it` : fenêtre A sur `a`, B sur `b`. Dans B, activer `a` → B montre
    toujours `b`, A toujours `a`, aucun `TerminalAttach` neuf, et `cx.active_window() == A`. La plateforme de test ne
    suit `activate_window` que si le test l'appelle : compter les appels, et le dire au rapport.
  - `claim_drops_warm_views_first` : A a visité `x` puis `y` (vues de `x` chaudes dans `areas`) ; B active `x` →
    `A.areas` n'a plus `x` avant le montage de B, et un `TerminalDetach` (A) arrive (ordre avec l'attache libre).
  - `duplicate_space_records_restore_once` : deux enregistrements `Full` sur `a` → la seconde fenêtre est vide.
  - `sidebar_marks_space_in_other_window` : deux fenêtres ; chaque barre surligne son espace ; la carte de l'autre
    porte « Dans une autre fenêtre », aussi dans son libellé AccessKit (`a11y_tree`, `a11y_role` de
    `test_support.rs`).
  - `sleep_refused_for_space_shown_by_any_window` (`sleep.rs`, C2) : deux fenêtres sur `x` et `y` → `can_sleep` de `x`
    et de `y` refusé depuis l'une et l'autre, et « Mettre en veille… » absent des deux menus. Les tests existants
    (`shown_space_refused`, `workspace_items_offer_remove_parent_only_when_linked`, et celui de `sleep.rs` l. ~238)
    passent `HashSet::from(["w2".into()])`.
  - `closing_non_last_full_window_drops_record` : fermeture de B → `ui.windows` sans B après 500 ms, app vivante.
  - `closing_last_full_window_quits_and_keeps_records` : une fenêtre complète déplacée 100 ms avant, et une fenêtre
    d'onglets ouverte. La complète fermée → `begin_quit` puis `quit` demandés, puis la fenêtre d'onglets fermée par
    l'arrêt. Le dernier `LayoutSet` de `ui.windows` contient les deux enregistrements, la complète à ses bornes
    nouvelles. En tâche 2, la fenêtre d'onglets du test est un enregistrement `Tabs` ouvert par `open_window` ; la
    tâche 4 le complète.
  - `closing_settings_does_nothing` : Réglages fermé → aucun `quit`, aucune écriture.
  - `quit_flushes_docs_then_windows` (démon réel) : changement d'onglet retenu et déplacement retenu, puis
    `cx.quit()` dans les 300 ms. Relus par la connexion du test après la sortie : `active` et bornes à jour. Ordre
    des `LayoutSet` noté : `main` avant `ui.windows`. Même réserve que `quit_flushes_held_active` de J4a.
  - `warm_limit_is_per_app` : deux fenêtres, cinq onglets cachés entre elles, `advance_clock(31 s)` → exactement
    quatre gardent leurs vues, le plus ancien est stationné.
  - `resources_sum_all_windows` : deux fenêtres avec deux et trois vues → l'élément « Ressources » de chacune compte
    cinq vues.
  - `floating_moves_between_windows` : flottant montré dans A ; ⌘⌥A dans B → caché dans A (vues lâchées, document
    non stationné), montré dans B, une seule vue par terminal.
  - `history_step_skips_space_shown_elsewhere` (`shell.rs`) : A va de `x` à `y` ; `x` est montré par B ; précédent
    dans A → rien, A toujours sur `y`. B fermée → précédent dans A → `x`.
  - `history.rs` :
    - `skip_moves_not_drops` : `walk(["x","y","z"])` ; `back("z", all, |s| s == "y")` == `Some("x")` ;
      `forward("x", all, none)` == `Some("y")`, puis `forward("y", all, none)` == `Some("z")` ;
    - `skip_with_no_target_puts_back` : `walk(["x","y"])` ; `back("y", all, |s| s == "x")` == `None` ;
      `back("y", all, none)` == `Some("x")`. `walk(["w","x","y"])` avec `w` mort : `back("y", |s| s != "w", |s| s
      == "x")` == `None`, puis `back("y", all, none)` == `Some("x")` et `back("x", all, none)` == `None` (`w` jeté).

    Les tests existants passent `|_| false` en `skip`. `skips_gone_spaces` est inchangé : un mort est toujours jeté.
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (`cmd-shift-n` sous macOS), `no_default_chord_shadows_a_single_key`,
    `no_dead_keys_in_defaults`.
  - `commands.rs` : « Fenêtres » == 13 (`every_command_has_label_and_category`). `shell.rs` : `every_command_is_wired`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : plusieurs fenêtres, un espace par fenêtre ».

### Task 3 : déplacer l'espace vers une nouvelle fenêtre (voie A)

**Files :** Modify `crates/nyris-app/src/{shell.rs,windows/mod.rs,sidebar/menu.rs,sidebar/view.rs,commands.rs}` ;
Test : `#[cfg(test)]` de `shell.rs`, `sidebar/menu.rs`, `commands.rs`.

**Interfaces :**
- Consumes : tâche 2 (`open_window`, `claim_space`, `release_space`, `shown_space`, `history_step`,
  `History::back(current, alive, skip)`), `sidebar::menu::{MenuItem, target, Target}`, `SidebarEvent::Activate`.
- Produces :
  - **`Shell::move_space_to_new_window(&mut self, space: &str, window, cx)`.**
    - **`space` montré ici :**
      - la fenêtre lâche d'abord ses propres vues de `space`, par `release_space` direct (pas par `claim_space` : la
        fenêtre en cours de mise à jour n'est pas joignable par son handle) ;
      - elle revient à l'espace précédent de son historique (`history_step` arrière, avec le `skip` de la tâche 2),
        sinon à l'état vide ;
      - puis s'ouvre une nouvelle fenêtre `Full` montrant `space`, aux bornes de l'origine décalées de +28, +28
        (Orca), même taille.

      L'entrée `space` qui part sur la pile « suivant » de l'origine y est sautée tant qu'une autre fenêtre le montre,
      jamais jetée.
    - **`space` montré ailleurs :** `activate_window` de cette fenêtre.
    - **Sinon :** une nouvelle fenêtre complète sur `space`.
    - **Démon sans `layout.tabs.v1` :** refusé (toast de la tâche 2).
  - **Commande `MoveSpaceToNewWindow`** « Déplacer l'espace vers une nouvelle fenêtre » (« Fenêtres », sans
    raccourci). Elle vise la ligne d'espace sélectionnée si le focus est dans la barre (`menu::target`), sinon
    l'espace affiché de la fenêtre active, « Hors projet » compris : `menu::target` rend `None` pour « Hors projet »,
    la commande lit alors `shown_space`.
  - **Menu de carte.**
    - `pub fn menu::window_items(ws: &v1::Workspace, here: bool, elsewhere: bool) -> Vec<MenuItem>`, fonction à part
      que `view.rs` ajoute après `workspace_items`. `workspace_items(ws, snapshot)` n'a accès ni à « montré ici » ni
      à « ailleurs », et ses 8 tests restent tels quels.
    - Espace disparu (`gone_at`) : aucune entrée. Montré ailleurs : `MenuItem::ShowWindow` « Afficher la fenêtre ».
      Sinon : `MenuItem::MoveToNewWindow` « Ouvrir dans une nouvelle fenêtre » (Orca `WorktreeWindowMenuItems.tsx`).
    - `MenuItem::label()` donne ces libellés. `command()` rend `MoveSpaceToNewWindow` pour `MoveToNewWindow`, et
      `NoAction` pour `ShowWindow`, que la vue traite comme `ShowWorktree` : elle émet `SidebarEvent::Activate(id)`,
      et `activate_workspace` met la fenêtre au premier plan.
    - La ligne « Hors projet » (`Row::OutOfProject`) n'a pas de menu de carte aujourd'hui et n'en reçoit pas : la
      commande et la palette (tâche 7) couvrent « Hors projet ».
- [ ] **Step 1 : tests rouges** :
  - `move_space_opens_window_and_origin_goes_back` : A va de `x` à `y` ; `MoveSpaceToNewWindow` → nouvelle fenêtre
    sur `y`, A sur `x` ; `ui.windows` a deux enregistrements, et les bornes de la nouvelle valent celles de A plus
    (28, 28).
  - `move_space_without_history_leaves_empty` : A sur `y` seulement → A vide, « Choisir un espace ».
  - `moved_space_forward_skipped_then_back` : après le déplacement, suivant dans A → rien. Nouvelle fenêtre fermée
    (A n'est pas la dernière) → suivant dans A → `y`.
  - `moved_space_detached_before_attach` : A n'a plus de zone pour `y` (ni affichée ni chaude) avant le montage de
    la nouvelle fenêtre, et un `TerminalDetach` (A) arrive ensuite (ordre avec l'attache libre) ; jamais deux vues
    sur un terminal.
    **Décision (revue T2) :** l'ordre `TerminalDetach` (A) / `TerminalAttach` (nouvelle) n'est pas exigé : le démon
    tient chaque flux par `(connexion, stream_id)`, les ids ne se répètent pas, et un détachement ne touche ni vues
    ni pilote.
  - `move_out_of_project_by_command` : A sur « Hors projet », focus hors de la barre → `MoveSpaceToNewWindow` →
    nouvelle fenêtre sur `""`.
  - `menu.rs` : `window_menu_items` : `window_items(ws, true, false)` == `[MoveToNewWindow]` ;
    `window_items(ws, false, true)` == `[ShowWindow]` ; `window_items(ws, false, false)` == `[MoveToNewWindow]` ;
    disparu → `[]`.
  - `commands.rs` : « Fenêtres » == 14.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : déplacer un espace vers une nouvelle fenêtre ».

### Task 6 : titre de la fenêtre et indicateur (voie A, après 3)

**Files :** Create `crates/nyris-app/src/windows/title.rs` ; Modify `crates/nyris-app/src/shell.rs` ; Test :
`#[cfg(test)]` de `title.rs`, `shell.rs`.

**Interfaces :**
- Consumes :
  - `SpaceDoc::tab_titles()` et `TabArea::tab_title(tab, cx)`. Les titres se dédupliquent sur le document entier
    (« api · 2 ») et « Terminal N » garde le rang du document, y compris dans une fenêtre d'onglets : on ne
    renumérote pas.
  - `Tab::unread`, `sidebar::plan::label`, `v1::Workspace.unread` ;
  - `Link::{spaces_elsewhere, shown_spaces}` ;
  - `Shell.window_title` (champ existant, qui évite des `set_window_title` répétés) et `title_bar(hints, title, cx)`.
  - En voie A, la portée vaut « tous les onglets du document ». En voie B, ce sont les onglets de la portée de la
    tâche 4 : `SpaceDoc::tabs_in`.
- Produces :
  - `title.rs` (en-tête : Orca `window-title-status-coordinator.ts:15-40`) : `pub(crate) const ATTENTION: &str = "● ";`.
  - `pub(crate) fn window_title(kind: WinKind, space: Option<&str>, tab: Option<&str>, attention: bool) ->
    String` :
    - fenêtre complète : `● api — Serveur`, `api` sans onglet, « Nyris » sans espace ;
    - fenêtre d'onglets : `Serveur — api` ;
    - l'indicateur va en tête dans les deux sortes.
  - Attention :
    - un onglet de la portée de cette fenêtre a `unread`. L'onglet montré ne l'a jamais : la garde de `set_unread`
      vient de la tâche 4 ; avant elle, il n'existe aucune fenêtre d'onglets.
    - pour une fenêtre complète seulement : ou un espace `unread` qu'**aucune** fenêtre ne montre
      (`shown_spaces`).

    « Hors projet » s'écrit « Hors projet ».
  - `Shell::render` calcule `window_title(...)`. Il le pose par `set_window_title` quand il change de
    `Shell.window_title`, et la **même** chaîne nourrit la barre de titre intérieure (`title_bar`) : une seule source,
    lue aussi par VoiceOver et par la liste du menu de la tâche 7. Aujourd'hui, `workspace.active_title()` (titre du
    panneau) en tient lieu.
- [ ] **Step 1 : tests rouges** :
  - `title.rs` : `title_forms` (les cinq formes ci-dessus, avec et sans indicateur).
  - `shell.rs` :
    - `unread_hidden_tab_marks_title` : sonnerie dans un onglet caché → « ● api — Serveur » ; activation → sans « ● » ;
    - `unread_space_marks_title_unless_shown` : espace `b` non lu et montré par aucune fenêtre → « ● » ; montré par
      une autre fenêtre → pas de « ● » ;
    - `inner_title_bar_matches_window_title` : la barre intérieure montre la même chaîne que le titre système.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : titre de fenêtre avec indicateur de non-lu ».

### Task 4 : fenêtres d'onglets — portée, clé `window`, menus, puces, retour (voie B)

**Files :**
- Modify `crates/nyris-runtime/src/tabs.rs`.
- Modify `crates/nyris-app/src/` : `space_doc.rs`, `tab_area.rs`, `tab_bar.rs`, `tab_drag.rs`, `tab_switcher.rs`,
  `floating.rs`, `shell.rs`, `status_bar.rs`, `windows/mod.rs`, `jump/{mod.rs,model.rs}`, `commands.rs`.
- Test : `#[cfg(test)]` de `tabs.rs`, `space_doc.rs`, `tab_area.rs`, `tab_bar.rs`, `tab_switcher.rs`,
  `jump/tests.rs`, `commands.rs`.

**Modèle (décision 20).** La spec fixe les deux onglets actifs : `Doc.active` est l'« onglet actif de la fenêtre
complète » (§5.2), et une fenêtre d'onglets a le sien dans `ui.windows` (`active_tab`, §5.8).
- **Portée d'un onglet** : la fenêtre que nomme sa clé `window` si elle est **vivante** pour son document, sinon la
  complète. Elle est vivante quand elle est ouverte, ou enregistrée et pas encore ouverte (restauration).
- **Onglet montré d'une portée** :
  - le panneau d'un champ focalisé dans cette portée (`local`) ;
  - sinon la préférence de la portée, si elle est dans la portée : `Doc.active` pour la complète, la préférence de
    la fenêtre pour une fenêtre d'onglets ;
  - sinon le plus récent de `mru` dans la portée ;
  - sinon le premier onglet de la portée.

  Cette lecture tolérante couvre les clés périmées, un `active` posé par un autre client et l'approximation de
  `settle`.
- **Préférence d'une fenêtre d'onglets** : elle vit dans `SpaceDoc.windows`, qui fait autorité pendant que l'app
  tourne. Elle est recopiée dans `WinRecord.active_tab` par la `TabArea` de cette fenêtre (`update_record`) et
  semée depuis lui à la restauration. Elle n'est jamais écrite dans le document de l'espace.

  `SpaceDoc` ne lit jamais `Link` : un `SpaceDoc` se met à jour sous `Link` (chargements, événements), et lire
  `Link` à ce moment-là ferait paniquer gpui.

**Interfaces :**
- Consumes :
  - `Doc::{activate, settle, remove_tab, merge_tab, move_leaf, leaf_to_tab, next_same_kind, set_unread}`,
    `Tab.window`, `MRU_LEN` ;
  - `SpaceDoc::{shown, tree, update, update_shown, activate, activate_pane, set_active_pane, set_active_local,
    clear_local, after_active, toggle_zoom, equalize, create, close_pane, close_view, close_tabs, merge_tab,
    move_leaf, leaf_to_tab, move_tab, tab_titles, refused}`, `Held`, `TabEdit::Unread`, `Placement::{Tab, Split}` ;
  - `TabArea::{for_doc, activate, bar_target, step_tab, step_same_kind, go_to_tab, tab_at, tab_ids, close_others,
    close_to_right, move_tab_to, park_tabs, sync, show_bar, tab_title, pane_to_tab, new_tab}`, `TabArea.hidden`,
    `Emptied` ;
  - `tab_bar::{render_bar, MenuLevel, Item, BarState.menu, tab_widths, BAR_HEIGHT}` ;
  - `tab_switcher::{switch_order(doc, order), recent_tab, close}`, `TabSwitcher.area` ;
  - `jump::{activate_tab, JumpPalette::confirm}`, `jump::model::{TabItem, Target}` ;
  - `tab_drag::{drop_on_leaf, Dropped::skip}` ;
  - `status_bar::resources` ;
  - tâches 1 et 2 (`open_window`, `update_record`, `doc_entry`, `place::TAB_WINDOW_SIZE`, `old_daemon_toast`).
- Produces, **pur** (`tabs.rs`) :
  - `impl Tab { pub fn scope(&self, live: &dyn Fn(&str) -> bool) -> Option<&str> }` : la clé `window` si `live`,
    sinon `None`, qui désigne la complète.
  - `pub fn tabs_in(&self, window: Option<&str>, live: &dyn Fn(&str) -> bool) -> Vec<&Tab>`, dans l'ordre de la
    barre.
  - `pub fn shown_in(&self, window: Option<&str>, preferred: Option<&str>, live: &dyn Fn(&str) -> bool) ->
    Option<&Tab>`, qui suit la règle du modèle sans `local`.
  - `pub fn touch(&mut self, id: &str) -> bool` : `mru` et `unread` comme `activate`, `active` inchangé. Faux si
    l'onglet est absent.
  - `pub fn show(&mut self, id: &str, live: &dyn Fn(&str) -> bool) -> bool` : `activate` si l'onglet est de la
    complète, sinon `touch`.
  - `pub fn set_window(&mut self, tab: &str, window: Option<&str>, live: &dyn Fn(&str) -> bool) -> bool` : pose ou
    retire la clé. Vrai si elle change.
    - Vers une fenêtre, alors que l'onglet était `active` : `active` devient `shown_in(None, None, live)`, calculé
      après le changement.
    - Vers la complète (`None`) : il en devient l'actif (`activate`).
  - Signatures changées, qui prennent `live` en dernier paramètre :
    - `merge_tab(from, into, target, side, live)` et `move_leaf(leaf, into, target, side, live)` finissent par
      `show(into, live)` au lieu de `activate(into)` ;
    - `leaf_to_tab(leaf, at, live)` donne au nouvel onglet la clé `window` de son onglet source et le montre par
      `show` ;
    - `next_same_kind(from, forward, live)` ne parcourt que la portée de `from`.

    Les tests existants passent `&|_| false`.
  - `settle` préfère les onglets **sans** clé `window` : le plus récent de `mru` sans clé, sinon le premier sans
    clé, sinon comme aujourd'hui. C'est l'approximation pure du runtime ; la portée exacte se lit par
    `SpaceDoc::shown`.
  - `set_unread` est inchangé. La garde de portée est dans `SpaceDoc`.
- Produces, **app** (`space_doc.rs`) :
  - `#[derive(Clone, Debug, PartialEq, Eq, Hash)] pub(crate) enum Scope { Full, Window(String) }`.
  - `SpaceDoc.windows: HashMap<String, Option<String>>` : fenêtres d'onglets vivantes de ce document, et leur
    préférence.
  - `local_tab: Option<String>` devient `local: HashMap<Scope, String>`. Avec un seul champ partagé, la
    `TabArea` d'une fenêtre sans champ effacerait celui d'une autre (`clear_local`).
  - `pub(crate) fn attach_window(&mut self, id: String, active: Option<String>, cx)` et `pub(crate) fn
    detach_window(&mut self, id: &str, cx)`, appelées par `Link` seul :
    - pour chaque enregistrement `Tabs` du document, **dès `load_windows` et avant l'ouverture de toute fenêtre
      complète** (`Link::doc_entry` sur l'espace) ;
    - à `open_tab_window` ;
    - à la fermeture d'une fenêtre d'onglets.

    Elles n'écrivent rien et notifient, pour que les vues se réaccordent.
  - `pub(crate) fn scope_of(&self, tab: &str) -> Scope` et `pub(crate) fn tabs_in(&self, scope: &Scope) ->
    Vec<&Tab>`.
  - Signatures changées, qui prennent `scope: &Scope` :
    - `pub(crate) fn shown(&self, scope: &Scope) -> Option<&Tab>` et `tree(&self, scope)` ;
    - `update_shown(scope, cx, f)`, `after_active(scope, axis)`, `toggle_zoom(scope, cx)`, `equalize(scope, cx)` et
      `set_active_pane(scope, id, cx)` ;
    - `set_active_local(scope, tab, pane)` et `clear_local(scope)`.

    Les deux lectures internes de `tree()` qui testent « plus aucun panneau » (`create` en échec, `apply`) lisent le
    document entier.
  - `activate(tab, cx)` garde sa signature et choisit par `scope_of(tab)` :
    - `Full` : comme aujourd'hui ;
    - `Window(w)` : `Doc::touch`, `windows[w] = tab`, et `Held.touch = Some(tab)`.
  - `Held { seq, pane, tab, touch: Option<String> }` : sur un document relu, `apply` rejoue `touch` par
    `Doc::touch`, **jamais** `active`.
  - `activate_pane(id, cx)` garde sa signature. Il compare l'onglet du panneau à `shown(&scope_of(tab))`, et non
    plus à `doc.active_tab()` : un clic dans une fenêtre d'onglets ne bascule plus la complète.
  - `pub(crate) fn set_window(&mut self, tab: &str, window: Option<&str>, cx) -> bool` fait une écriture par
    `update` :
    - lecture seule : refusé avec son toast (`ReadOnly::text()`, aucun libellé neuf) ;
    - `Some(w)` : `windows[w] = tab`.
  - `merge_tab`, `move_leaf` et `leaf_to_tab` passent à `Doc` le `live` de `windows`.
  - Non-lu : `TabEdit::Unread` n'est posé (sonnerie, `on_event` l. ~603) ni rejoué (`TabEdit::apply`) que si
    l'onglet n'est montré par **aucune** portée : la complète et chaque `windows[w]`.
  - `Placement::Tab` devient `Placement::Tab { window: Option<String> }`, ce qui touche tous les `Placement::Tab`
    (`new_tab`, `after_active`, `create`, les tests). ⌘T dans une fenêtre d'onglets crée l'onglet avec sa clé dans la
    même écriture, montré dans cette fenêtre (`windows[w]`), `active` inchangé.
- Produces, **`TabArea`** :
  - champ `scope: Scope`, et `pub fn for_doc(doc: Entity<SpaceDoc>, scope: Scope, window, cx) -> Self`. Appelants :
    `Shell::area`, `Floating::new` et les tests `drag_tests`, `bar_tests`, `space_tests`, `parking_tests`,
    `pane_tests`, qui passent `Scope::Full`.
  - Consommateurs de `doc.tabs`, du rang ou de `doc.active` qui passent par `tabs_in(&self.scope)` et
    `shown(&self.scope)` :
    - `tab_at` : `step_tab`, `go_to_tab` (le N-ième dans l'ordre de **la fenêtre**, spec §5.11) ;
    - `tab_ids` : `close_others`, `close_to_right`, dans la portée ;
    - `move_tab_to`, dont le rang est dans la portée et converti en place globale ;
    - le repli de `bar_target`, et `step_same_kind` ;
    - `show_bar`, vrai si la portée a des onglets ;
    - la mise en vue de l'actif dans `sync` (l. ~1415) ;
    - `pane_to_tab` ;
    - `new_tab`, qui passe `Placement::Tab { window }` ;
    - dans `tab_drag.rs`, `drop_on_leaf` (fusion dans le montré de la portée) et `Dropped::skip` (l. ~69) ;
    - `status_bar::resources` (l. ~236).

    `tab_title` garde le rang du **document** entier.
  - `sync` :
    - un onglet qui sort de la portée est **lâché tout de suite**, jamais gardé chaud dans `hidden` ;
    - `hidden` et la liste envoyée à `Link::hidden_changed` ne contiennent que des onglets de la portée ;
    - vues accordées par `sync` seul, dans l'observateur : il lâche déjà toute vue hors portée.
      **Décision (revue T4) :** le « deux temps » (`drop_outside` puis `sync` différé) est retiré en T5. Il
      n'imposait qu'un ordre détachement / rattachement, sans effet (décision T2) ; le garde est
      `tab_moves_between_open_tab_windows`.
  - Portée `Window(w)` :
    - quand son onglet montré change, elle le recopie dans `WinRecord.active_tab` (`update_record`) ;
    - elle émet `Emptied` quand `tabs_in(scope)` devient vide **après** un chargement (`loaded.count > 0`) ; jamais
      avant le premier chargement.
- Produces, **fenêtres** (`windows/mod.rs`) :
  - `pub(crate) fn windows::open_tab_window(space: &str, tab: &str, at: Option<Point<Pixels>>, display:
    Option<DisplayId>, cx: &mut App) -> Task<Option<String>>`.
    - Document en lecture seule ou démon ancien : rien n'est ouvert, toast.
    - Sinon : enregistrement `Tabs`, `active_tab = tab`, 1120×740 ; `attach_window(id, Some(tab))` ; **une**
      écriture `set_window(tab, Some(id))` ; puis l'ouverture.
    - Origine : avec `at`, `(at.x − 560, at.y − 18)` (Orca), ramenée dans la zone visible de `display` ; sans `at`,
      la fenêtre source plus (28, 28) ; sous Wayland, centrée.
  - `pub(crate) fn windows::reveal(space: &str, tab: Option<&str>, cx: &mut App) -> bool` met au premier plan la
    fenêtre qui montre `tab` (sa fenêtre d'onglets), sinon la fenêtre complète qui montre `space`, et y active
    `tab`.
    - Vrai si une autre fenêtre l'a pris.
    - Faux si aucune ne le montre ; l'appelant garde alors son chemin, monter l'espace chez lui.
    - Elle sert à Ctrl-Tab, aux lignes d'onglet de ⌘J et aux puces.
  - `pub(crate) fn windows::full_window_of(space: &str, cx: &mut App) -> Task<Option<AnyWindowHandle>>` : la
    fenêtre complète qui montre `space`, sinon une neuve ouverte sur lui (C5).
- Produces, **`Shell` de sorte `Tabs`** :
  - sa `SidebarView` est construite mais jamais rendue (pas de migration en `Option` de ses lecteurs) ;
    `sidebar_open = false` (`cycle_region` saute déjà `Sidebar`) ; `ToggleSidebar` ne
    fait rien ; la barre d'état reste ; un `Floating` comme toute fenêtre.
  - Sa zone : `TabArea::for_doc(doc, Scope::Window(id))`. Le document vient de `Link::doc_entry`. `Link::doc`
    (qui réaffiche et relit) n'est appelé que si aucune fenêtre complète ne montre l'espace **et** que le document
    n'a jamais été chargé (`loaded.count == 0`). Sinon, une relecture chevaucherait l'écriture `set_window` ou un
    chargement en cours (carry J4a : courses de listes périmées dans `SpaceDoc`).
  - Sur `Emptied`, `window.remove_window()`. Sur
    `SpaceGone`, la fenêtre se ferme, sans `activate_workspace("")`.
  - Fermeture d'une fenêtre d'onglets :
    - hors arrêt : enregistrement retiré, `detach_window` ; ses onglets reviennent dans la complète (leur clé
      désigne une fenêtre disparue), et **rien** n'est écrit dans le `SpaceDoc` ;
    - pendant l'arrêt (`quitting`) : enregistrement gardé.
  - `launch` ouvre les enregistrements `Tabs` après les `Full` (tâche 2).
  - **Transmission C5.**
    - `pub(crate) fn forward_to_full(&mut self, action: Box<dyn Action>, window, cx) -> bool`. Dans une `Shell`
      `Tabs`, elle renvoie l'action à `full_window_of(espace de la fenêtre)` (`window.dispatch_action` là-bas, la
      fenêtre au premier plan) et rend vrai. Ailleurs, elle rend faux.
    - Elle est appelée **en tête** des gestionnaires :
      - `GoToWorkspace1`–`9` (`go_to_workspace`) et `NextWorkspace`/`PrevWorkspace` (`step_workspace`), avant
        `nav_plan`, que la fenêtre d'onglets n'a pas ;
      - `HistoryBack`/`HistoryForward` ;
      - `NewWorkspace` (`MoveSpaceToNewWindow`, lui, n'est pas transmise : `move_own_space` vise l'espace de la fenêtre d'onglets, revue de fusion A/B) ;
      - les actions d'espace du menu de carte (`cmd::*` de `sidebar/menu.rs`), dont la cible serait sinon l'espace
        de la fenêtre d'onglets.
    - Palette ⌘J dans une fenêtre d'onglets : une ligne d'espace (`Target::Space`) appelle
      `full_window_of(espace)`, puis `activate_workspace(cible)` là-bas. Un onglet ne change jamais d'espace, et la
      fenêtre d'onglets reste inchangée.
- Produces, **menu de l'onglet** (`tab_bar.rs`) :
  - `MenuLevel::Windows` ;
  - `Item::{MoveToNewWindow, MoveToWindow, ToWindow(String, String), ReturnToMain}`, dont les libellés sont
    « Déplacer vers une nouvelle fenêtre », « Déplacer vers la fenêtre › », le titre de la fenêtre et « Revenir à la
    fenêtre principale ». Ils s'insèrent là où le doc d'`Item` l'annonce.
  - « Déplacer vers la fenêtre › » est absente sans autre fenêtre de l'espace. Son niveau liste « Fenêtre
    principale » (la complète qui montre l'espace) et les fenêtres d'onglets de l'espace par leur titre, sauf la
    sienne.
  - Dans une fenêtre d'onglets : « Revenir à la fenêtre principale » (`set_window(tab, None)`).
  - `MenuLevel::Tabs` (« Déplacer vers un split › ») ne liste que les onglets de la portée.
  - Les tests de `tab_bar.rs` qui comptent les entrées sont mis à jour.
- Produces, **puces** (`tab_bar.rs`, fenêtre complète) :
  - `render_bar` zippe le document **entier** avec `doc.tab_titles()`, à longueur égale, **puis** filtre par portée.
    Ses `Shown` ne gardent que la portée.
  - Une puce par onglet de l'espace montré par une fenêtre d'onglets vivante, mise dans le **suffixe**, avant le
    groupe « + » (`tab-new`, `tab-new-more`). Les indices de `TabBar::on_click(ix → ids.get(ix))` ne bougent pas.
  - Contenu : titre de l'onglet et icône de fenêtre. Largeur par `tab_widths(…, zoom)`, hauteur par
    `scaled(BAR_HEIGHT)`.
  - Clic : `windows::reveal(space, Some(tab))`. Clic droit : « Afficher la fenêtre », « Revenir à la fenêtre
    principale ».
  - AccessKit `Role::Button`, libellé « <titre>, dans une autre fenêtre ». Les puces ont leurs propres poignées de
    focus, que → atteint depuis le dernier onglet et que ← ramène.
- Produces, **Ctrl-Tab et ⌘J** :
  - `switch_order(doc: &Doc, order: CtrlTabOrder, current: Option<&str>, keep: impl Fn(&Tab) -> bool) ->
    Vec<String>`, avec `current` en tête : le montré de la fenêtre qui ouvre la surcouche.
    - Fenêtre complète : `keep` vaut `|_| true`, et la liste porte **tous** les onglets de l'espace, ceux des
      fenêtres d'onglets compris (spec §5.11).
    - Fenêtre d'onglets : `keep` ne garde que les onglets de sa portée (`scope_of(tab) == Scope::Window(w)`),
      dans l'ordre de `mru` (décision 21).
  - Valider : un onglet de la portée de la zone → `area.activate` ; sinon → `windows::reveal(space, Some(tab))`.
  - ⌘J :
    - `jump::model::TabItem` gagne `window: Option<String>`, posé par `freeze` (`scope_of`) ;
    - `jump::activate_tab` : onglet de la portée de cette fenêtre → `area.activate` ; sinon `windows::reveal(space,
      Some(tab))` ; si `reveal` est faux, le chemin d'aujourd'hui (activer dans le document, puis
      `activate_workspace`) ;
    - « Onglets récents » omet le montré de cette fenêtre.
- Produces, **commandes** (« Fenêtres ») :
  - `MoveTabToNewWindow` « Déplacer l'onglet vers une nouvelle fenêtre » (`bar_target`) ;
  - `ReturnTabToMainWindow` « Revenir à la fenêtre principale » : onglet montré d'une fenêtre d'onglets, rien
    ailleurs.
- [ ] **Step 1 : tests rouges** :
  - `tabs.rs` :
    - `set_window_moves_active_away` : A actif, B, C ; `mru` [C, A] ; `set_window(A, Some("w1"), live w1)` →
      `active == C`, et A porte `window == "w1"` ;
    - `set_window_none_activates` : `set_window(A, None, live)` → clé retirée, `active == A` ;
    - `tabs_in_ignores_dead_windows` : B `window: "w9"`, `live` faux pour w9 → B dans `tabs_in(None, live)` ;
    - `shown_in_falls_back_in_scope` : `active` = B dans w1 → `shown_in(None, Some(B), live)` = le plus récent de
      `mru` dans la complète ; `shown_in(Some("w1"), None, live)` = B ;
    - `touch_keeps_active` : `touch(B)` → `active` inchangé, B dernier de `mru`, non-lu effacé ;
    - `leaf_to_tab_inherits_window` : panneau de B (w1 vivant) → nouvel onglet `window == "w1"`, `active` inchangé,
      nouvel onglet dernier de `mru` ;
    - `merge_in_window_keeps_active` : fusion de deux onglets de w1 → `active` inchangé ;
    - `next_same_kind_stays_in_scope` : A, B (w1), C, D (w1), tous des terminaux, w1 vivant →
      `next_same_kind("B", true, live)` == `Some("D")`, `next_same_kind("A", true, live)` == `Some("C")` ;
    - `settle_prefers_unwindowed` : l'actif retiré, le plus récent de `mru` dans w1 → `active` = le plus récent sans
      clé.
  - `space_doc.rs` :
    - `window_activation_touches_not_active` : A et B, B dans w1 (`attach_window`) ; `activate(B)` →
      `doc.active == A`, B dernier de `mru`, `windows[w1] == B` ; après 300 ms, un `LayoutSet` dont `active` vaut A ;
    - `held_touch_replayed_as_touch` : `conflict` relu pendant la retenue → `active` reste celui relu, B dans `mru` ;
    - `unread_spared_on_tab_window_shown` : sonnerie sur B montré par w1 → pas de non-lu, aucune écriture ;
    - `local_tab_per_scope` : un champ dans la complète sur A et un champ dans w1 sur B ; le `sync` de l'une garde
      le local de l'autre.
  - `tab_area.rs` (plateforme de test, faux démon) :
    - `menu_moves_tab_to_new_window` : A, B ; menu de B → « Déplacer vers une nouvelle fenêtre » →
      `cx.windows()` +1, **un** `LayoutSet` de `main` où B porte la clé, aucun `TerminalCreate` ni `TerminalKill`,
      et la barre de la complète montre A et une puce « B ».
    - `warm_tab_moved_away_detached_first` : B montré puis caché (chaud) dans la complète, puis déplacé par menu →
      la complète n'a plus les vues de B avant le montage de la fenêtre d'onglets, et un `TerminalDetach(b)` arrive
      ensuite (ordre avec `TerminalAttach(b)` libre) ; la complète n'a plus B dans `hidden`, et `Link` ne compte pas
      B pour elle. Cela couvre `moved_tab_detached_before_attach`.
      **Décision (revue T2) :** l'ordre `TerminalDetach` / `TerminalAttach` n'est pas exigé (voir la tâche 2).
    - `restored_tab_window_never_attached_in_full` : `ui.windows` avec une complète sur `main` et un `Tabs` qui tient
      B → un seul `TerminalAttach(b)` en tout, aucun `TerminalDetach(b)`.
    - `click_pane_in_tab_window_keeps_full_active` : clic dans un panneau de B dans la fenêtre d'onglets →
      `doc.active == A`, et la complète montre toujours A.
    - `close_others_in_tab_window_stays_in_scope` : « Fermer les autres » dans la fenêtre d'onglets → les onglets de
      la complète sont intacts.
    - `go_to_tab_counts_window_order` : `GoToTab1` dans la fenêtre d'onglets → son premier onglet, pas le premier du document.
    - `closing_tab_window_returns_tabs_without_write` : la fenêtre d'onglets fermée → B revient dans la barre de la
      complète, aucun `LayoutSet` de `main`, et `ui.windows` sans elle après 500 ms.
    - `return_to_main_removes_key` : clé retirée, `active == B`.
    - `move_to_other_window_level` : deux fenêtres d'onglets de l'espace ; le menu de B → « Déplacer vers la
      fenêtre › » liste « Fenêtre principale » et l'autre, pas la sienne.
    - `last_tab_leaving_closes_tab_window` : fenêtre d'onglets à un onglet. La fenêtre se ferme à chaque essai, chacun
      repartant d'une fenêtre neuve :
      - ⌘W sur un terminal (contexte `Terminal`, `close_pane`) ;
      - ⌘W sur une vue typée seule (contexte `ViewSlot`, `close_view`) ;
      - sortie 0 du terminal ;
      - fusion par le menu « Déplacer vers un split ».
    - `stale_window_key_shows_in_full_window_no_write` : document dont B porte `"window":"w-absent"` → B dans la
      barre de la complète, aucune puce, aucun `LayoutSet`.
    - `cmd_t_in_tab_window_keeps_tab_there` : un `LayoutSet` où le nouvel onglet porte la clé ; `active` inchangé.
    - `ctrl_tab_to_tab_in_tab_window_focuses_it` : depuis la complète, Ctrl-Tab sur B (dans w1) → w1 au premier
      plan, B montré là-bas.
    - `ctrl_tab_in_tab_window_lists_only_its_tabs` : w1 tient B et D, la complète A et C ; Ctrl-Tab dans w1 → la
      surcouche liste B et D seulement, et valider n'active jamais A ni C.
    - `tab_window_forwards_space_actions` (C5) : ⌘2 dans la fenêtre d'onglets → la complète de l'espace montre
      l'espace 2, et la fenêtre d'onglets est inchangée. `ToggleSidebar` dans la fenêtre d'onglets → rien.
    - `read_only_doc_refuses_move_to_window` : `"v":3` → aucune fenêtre ouverte, toast `ReadOnly::TooNew.text()`.
    - `tab_window_open_sends_no_layout_get` : la complète montre `main` ; « Déplacer vers une nouvelle fenêtre » → le
      journal du faux n'a aucun `LayoutGet` de `main` après le `LayoutSet` de la clé.
  - `tab_bar.rs` :
    - `chip_roles` : la puce est un `Button` « B, dans une autre fenêtre » ;
    - `chips_keep_click_index` : avec une puce, le clic sur l'onglet de rang 1 active toujours cet onglet.
  - `tab_switcher.rs` : `switch_order_mru`, `switch_order_sequential` et `switch_order_handles_stale_mru` passent
    `current` ; nouveau test `switch_order_puts_current_first` : A, B, C, `mru` [A, B, C], `active` A,
    `current` `Some("B")` → `["B", "C", "A"]` ; nouveau test `switch_order_in_tab_window_lists_its_tabs` : A,
    B (w1), C, D (w1), `mru` [A, B, C, D], `current` `Some("B")`, `keep` sur w1 → `["B", "D"]`.
  - `jump/tests.rs` : `jump_tab_in_tab_window_focuses_it` : B dans w1 ; ligne B de ⌘J validée depuis la complète
    → un appel à `activate_window` de w1, `windows[w1] == B`, `doc.active` inchangé, et l'espace de la complète
    inchangé.
  - `commands.rs` : « Fenêtres » == 15 sur cette voie (13 + 2 ; 16 après la fusion avec A).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : fenêtres d'onglets ».

### Task 5 : arrachement d'un onglet au glisser (voie B, après 4)

**Files :** Modify `crates/nyris-app/src/{windows/place.rs,windows/mod.rs,tab_drag.rs,tab_area.rs}` ; Test :
`#[cfg(test)]` de `windows/place.rs`, `tab_area.rs`.

**Interfaces :**
- Consumes :
  - J4b : `DraggedTab { tab }` (sans origine), `tab_drag::{started, DRAG_START}`, `TabArea::{press_origin,
    released(position, window, cx)}`, `DragState.press`.
  - `released` est appelé par **deux** écouteurs du rendu : `capture_any_mouse_up` (gauche) et
    `on_mouse_up_out(Left)`. Son doc dit « Aucune écriture ici (J4c y branchera l'arrachement) ».
  - Tâche 4 (`windows::open_tab_window`, `SpaceDoc::set_window`, `windows::reveal`), `ReadOnly`.
  - `tab_drag::drop_target(el, leaf, hint, owner, cx)` existe déjà : c'est le style de cible de dépôt de J4b, dont
    le test est `drop_target_is_not_amber`. Le nom n'est pas réutilisé.
- Produces :
  - `windows/place.rs` (en-tête : Orca `window-drop.ts:12-38`, `window-drop-target.ts:11-29`) :
    - `pub(crate) const TEAR_MARGIN: Pixels = px(36.)`.
    - `pub(crate) struct WinGeom { pub id: String, pub display: Option<String>, pub bounds: Bounds<Pixels>, pub
      kind: WinKind, pub space: Option<String> }`.
    - `pub(crate) enum TearTarget { Local, Cancel, Window(String), NewWindow(Option<Point<Pixels>>) }`.
    - `pub(crate) fn tear_target(point: Point<Pixels>, source: &WinGeom, others: &[WinGeom], space: &str,
      positions: bool) -> TearTarget` :
      - point dans `source.bounds` → `Local` (J4b s'en charge) ;
      - `positions == false` (Wayland) → `NewWindow(None)` dès la sortie de la marge ;
      - les candidats sont les fenêtres de `others` **sur l'écran de la source** qui contiennent le point :
        - deux ou plus → `Cancel` (recouvrement, Orca) ;
        - une, du même espace → `Window(id)` ; la complète vaut retour à la fenêtre principale ;
        - une d'un autre espace → `NewWindow(Some(point))` : spec, un onglet ne change jamais d'espace ;
      - aucun candidat : dans la marge de 36 px autour de la source → `Cancel` ; au-delà → `NewWindow(Some(point))`.
  - `Link::geoms(&self) -> Vec<WinGeom>`, lu dans les enregistrements du registre (bornes tenues par
    `record_bounds`). Réglages n'y est pas.
  - Point : `window.bounds().origin + position`, `position` étant celle de l'événement. Sous macOS, c'est le cadre,
    égal au contenu (`FullSizeContentView`), relatif à l'écran ; ailleurs, le contenu. Décision 3 : un lâcher sur un
    autre écran ouvre une fenêtre d'onglets ramenée sur l'écran de la source.
  - **Branchement dans `TabArea::released`**, et dans aucun des deux écouteurs. Aucun champ `tearing` : `drag.press`
    garde déjà l'onglet pressé.
    - Les conditions : un onglet pressé, `cx.has_active_drag()` (vrai en phase de capture, avant que gpui ne
      l'efface), `started(self.press_origin(), position)`, et la position **hors des bornes** de la fenêtre.
    - Alors, par `cx.defer`, `tear_target(...)` décide :
      - `Window(id)` : **une** écriture `set_window(tab, id ou None pour la complète)`, puis `activate_window` ;
      - `NewWindow` : `open_tab_window(space, tab, point, display)` ;
      - `Cancel` / `Local` : rien.

      Le glisser ne porte toujours pas `external_drag_payload`. Un `DraggedPane` relâché hors de la fenêtre ne fait
      toujours rien.
  - Lecture seule : rien d'ouvert, et le toast `ReadOnly::TooNew.text()` repris tel quel (aucun deuxième libellé).
  - **Test J4b réécrit (C4).** `tab_area.rs` `drag_tests::drop_outside_or_on_self_writes_nothing` (l. ~6941)
    relâche aujourd'hui à `point(-40,-40)`, au-delà de la marge, ce qui devient un arrachement.
    - Il devient `drop_in_margin_or_on_self_writes_nothing`. Le point hors fenêtre passe à `point(-30,-30)`, dans la
      marge, et les assertions restent : aucun aperçu, aucun glisser, `sets(&f).is_empty()`, trois onglets.
    - Les branches « centre », « sur soi » et « onglet étranger » restent telles quelles.
    - La branche au-delà de la marge part dans `tear_off_outside_opens_tab_window`.

    Aucun autre test ne relâche hors de la fenêtre. Relu : tous les autres relâchés de `tab_area.rs` (`release`
    l. ~6898 à ~7859, `simulate_mouse_up` l. ~5881) partent de bornes d'éléments de la fenêtre de 1200×800,
    `tab.right() + 40` compris ; `tab_bar.rs` n'en a aucun.
- [ ] **Step 1 : tests rouges** :
  - `place.rs` : `tear_target_rules`. Source (0,0,1200,760) sur l'écran 1 :
    - (600,300) → `Local` ;
    - (1230,300) → `Cancel` ;
    - (1240,300) → `NewWindow(Some)` ;
    - dans une fenêtre d'onglets du même espace → `Window` ;
    - dans la complète du même espace → `Window` ;
    - dans une fenêtre d'un autre espace → `NewWindow` ;
    - dans deux fenêtres qui se recouvrent → `Cancel` ;
    - fenêtre du même espace sur l'écran 2 aux mêmes coordonnées → ignorée, `NewWindow` ;
    - `positions: false`, (1240,300) → `NewWindow(None)`.
  - `tab_area.rs` (plateforme de test, faux démon, simulation souris ; fenêtres ouvertes par `open_window` avec des
    bornes explicites, que `TestWindow::bounds()` rend, et avec `Root`) :
    - `tear_off_outside_opens_tab_window` : source (0,0,1200,760) ; B pressé, déplacé de 20 px, puis à (1300,300),
      relâché. Attendu :
      - nouvelle fenêtre aux bornes (740,282,1120,740) ; aucun recadrage sur l'écran de test de 1920 px, mais à
        (1500,300) elle serait ramenée à (800,282) ;
      - B y vit et a quitté la barre de la complète ;
      - **un** `LayoutSet` de `main` et **un** de `ui.windows` après 500 ms (C4) ;
      - aucun `TerminalCreate` ni `TerminalKill` ;
      - `cx.has_active_drag() == false`.
    - `tear_off_onto_same_space_tab_window_moves_there` ;
    - `tear_off_on_other_space_window_opens_new` ;
    - `tear_off_in_margin_cancels` : relâché à 30 px du bord → rien ;
    - `tear_off_read_only_does_nothing` : `"v":3` → aucune fenêtre, aucun `LayoutSet`, toast ;
    - `short_drag_outside_is_not_a_tear` : relâché hors de la fenêtre avant `started` (moins de 12 px depuis
      `press_origin()`) → rien ;
    - `drop_in_margin_or_on_self_writes_nothing` : le test J4b réécrit.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : arracher un onglet hors de la fenêtre ».

### Task 7 : entrées de fenêtres des menus, « Ouvrir dans une nouvelle fenêtre » de la palette (après fusion A, B)

**Files :** Modify `crates/nyris-app/src/{menus.rs,windows/mod.rs,jump/model.rs,jump/mod.rs}` ; Test :
`#[cfg(test)]` de `menus.rs`, `jump/model.rs`, `jump/tests.rs`, `shell.rs` (`tab_window_title_uses_its_scope`).

**Interfaces :**
- Consumes :
  - `menus::set_menus(cx)`. Ses points d'insertion sont marqués : l. ~112, « Nouvelle fenêtre » après « Nouvel
    onglet » ; l. ~133, entre le séparateur et « Tout ramener au premier plan ». Il est déjà appelé par
    `menus::init`, `choose_theme`, `status_bar.rs` l. ~169 et `keymap/watch.rs` l. ~252.
  - `BringAllToFront`, `front_order` (tâche 2) ;
  - `jump::model::{QuickAction { NewTab, NewSpace, DeleteSpace { id, name } }, QuickAction::label, rank_by,
    Kind, Target { Space, Tab, Narrow, Create, Action, More }, sections(c, query, filter, shown)}` ;
  - `JumpPalette::{confirm, filter}` ;
  - tâches 2 à 6.
- Produces :
  - `set_menus` :
    - « Fichier » = « Nouvel onglet », **« Nouvelle fenêtre »**, « Fermer l'onglet », « Fermer la fenêtre » ;
    - « Fenêtre » = « Réduire », « Zoom », —, « Déplacer l'espace vers une nouvelle fenêtre », « Déplacer l'onglet
      vers une nouvelle fenêtre », « Revenir à la fenêtre principale », —, une entrée par fenêtre du registre (titre
      de la tâche 6, `.checked(active)`), —, « Tout ramener au premier plan ».
  - **Liste des fenêtres (décision 25).** Le menu garde le nom « Fenêtre », et J4c y liste lui-même les fenêtres.
    gpui macOS ne branche sa liste native (`setWindowsMenu`) que sur un menu nommé exactement `"Window"`. Le
    renommer mettrait un libellé anglais et doublerait notre liste sur la sienne. Le commentaire de `set_menus` le
    dit.
  - `#[derive(Clone, PartialEq, Action)] #[action(namespace = windows, no_json)] pub(crate) struct FocusWindow { pub
    id: String }` → `activate_window`.
    - **Hors de l'espace `nyris` (C1)**. `no_json` ne retire pas l'action du registre de gpui (seul `no_register` le
      ferait, `action.rs:69-90`), et `every_command_has_label_and_category` exige que tout `nyris::*` soit dans
      `commands()`.
    - `FocusWindow` n'est ni dans `commands()` ni dans le keymap.
  - `Link` repose les menus par `cx.defer(menus::set_menus)` à l'ouverture et à la fermeture d'une fenêtre et à son
    activation (`observe_window_activation` de `track`), jamais sous `Link::update` : `set_menus` lit le registre.
    Le changement d'un `Shell.window_title` est vu côté rendu (le titre n'est calculé que dans `Shell::render`) :
    `menus::title_changed` y lève un drapeau, et la repose part différée, au plus une fois par 400 ms
    (`TITLE_MENUS_DELAY`), jamais depuis le rendu lui-même (amendement T7/T8).
  - **Palette** (`jump/model.rs`) :
    - `QuickAction::OpenInNewWindow`, libellé « Ouvrir dans une nouvelle fenêtre… » ;
    - `pub(crate) enum Mode { Jump, NewWindow }`, que J4d n'a pas livré et que cette tâche crée ;
    - `sections(c, query, filter, shown, mode)`, dont les quelque 18 appels (`jump/mod.rs`, tests de
      `jump/model.rs` et de `jump/tests.rs`) passent `Mode::Jump`. En `NewWindow`, seules « Espaces récents » (champ
      vide) et « Espaces » (saisie), sans création ni actions.
  - **Validation** (`jump/mod.rs`) :
    - l'action passe la palette en `NewWindow` comme `Target::Narrow` : saisie vidée, indication « Espace à ouvrir
      dans une nouvelle fenêtre… », palette ouverte. `JumpPalette.mode` revient à `Jump` à la fermeture et à Échap,
      comme `filter`.
    - dans `confirm`, après la vérification « supprimé ou masqué » (qui ferme et fait le toast) et **avant**
      `activate_workspace`, `Target::Space` en mode `NewWindow` appelle `Shell::move_space_to_new_window(space)`, qui
      couvre les trois cas : montré ici, ailleurs, ni l'un ni l'autre.
    - Décision 8.
- [ ] **Step 1 : tests rouges** :
  - `menus.rs` (fenêtres de test ouvertes avec `Root`) :
    - `menu_tree_matches_spec` étendu : libellés et séparateurs ci-dessus, avec une entrée de fenêtre ;
    - `window_list_follows_windows` : deux fenêtres → deux entrées avec leurs titres, l'active cochée ; une fermée →
      une entrée ;
    - `focus_window_activates` : `FocusWindow { id }` de la fenêtre inactive → elle devient active ;
    - `focus_window_outside_nyris_namespace` : `FocusWindow` absent de `commands()`, et
      `every_command_has_label_and_category` vert.
  - `jump/model.rs` : `new_window_mode_lists_spaces_only` : « api » → seule la section « Espaces » ; champ vide →
    « Espaces récents » seulement.
  - `jump/tests.rs` :
    - `palette_opens_space_in_new_window` : l'action, puis « b », Entrée → nouvelle fenêtre sur `b`, la fenêtre
      courante inchangée ;
    - `palette_new_window_on_current_space_moves_it` ;
    - `palette_new_window_on_space_elsewhere_focuses` : aucune fenêtre de plus ;
    - `escape_resets_new_window_mode` : l'action, puis Échap, puis la palette rouverte → champ vide, sections
      « Onglets récents » et « Espaces récents » (mode `Jump`).
    - `tab_window_title_uses_its_scope` (après la fusion de A et B) : fenêtre d'onglets de `api` montrant
      « Serveur » → titre « Serveur — api » ; un onglet caché non lu de la **complète** ne lui met pas « ● », un
      onglet caché non lu de la fenêtre d'onglets le lui met.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : menus des fenêtres, ouvrir dans une nouvelle fenêtre depuis la palette ».

### Task 8 : reprise multi-fenêtres de bout en bout, notices

**Files :** Modify `crates/nyris-app/src/windows/mod.rs` (tests), `crates/nyris-daemon/tests/persistence.rs`,
`docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : ceux ci-dessous.

**Interfaces :** aucune API nouvelle. `test_support::{Daemon, stop_daemon, start_daemon}` (`#[cfg(unix)]`) et
`tab_area::harness::{Harness, block, frame, init, open_shell, wait}` (unix).

Ce qui est vérifié où (décision 4) :
- La plateforme de test ignore `display_id`, ouvre tout sur un écran et ne bouge jamais une fenêtre.
- La reprise automatique vérifie donc **le contenu de `ui.windows`** à travers le vrai démon, et **`place`** avec des
  écrans injectés.
- Les vrais écrans, les positions et le plein écran natif restent à vérifier à la main.

- [ ] **Step 1 : tests** :
  - `windows/mod.rs` : `windows_resume_after_daemon_kill`, `#[cfg(all(test, unix))]`, démon réel, plateforme de test.
    - Départ : deux fenêtres complètes, `main` et `ws:a`, aux bornes (0,0,1200,760) et (300,200,1000,700), la
      seconde en plein écran ; une fenêtre d'onglets de `main` qui porte l'onglet B ; `focused` = la fenêtre
      d'onglets.
    - `stop_daemon` (`kill`), puis `start_daemon` → reconnexion, et `ui.windows` identique.
    - Puis relance simulée dans la même app : `begin_quit`, `flush_all`, fenêtres fermées, registre vidé,
      `windows::launch`.
    - Attendu : trois fenêtres, avec les mêmes identifiants, sortes, espaces, bornes (`window.bounds()`) et plein
      écran (`is_fullscreen()`) ; B dans la fenêtre d'onglets, `active_tab` gardé ; les mêmes identifiants de
      terminaux vivants ; un seul `TerminalAttach` de B.
    - Sous Wayland (`!positions_supported`), l'origine n'est pas vérifiée, et le test écrit « position non
      restaurée » sur stderr (spec §5.8 : « La CI le note »).
  - `unplugged_display_restores_on_primary` : un enregistrement sur l'écran ajouté par `cx.simulate_display_added`,
    puis retiré par `simulate_display_removed` → `place` sur les écrans de `displays(cx)` l'ouvre sur l'écran
    principal, centrée.
  - `persistence.rs` `windows_doc_survives_reboot` : `ui.windows` écrit par un client `layout.tabs.v1`, démon **et**
    pty-host arrêtés puis relancés → `LayoutGet` identique. Le test serveur de `ui.windows` existe déjà dans
    `server.rs` (l. ~2006-2040) : ne pas le dupliquer.
- [ ] **Step 2 :** `docs/features.md` (numéros relus sur `j4b-splits`) :
  - l. 176 « Multiple windows; move/tear a tab » → `[x]` ;
  - l. 177, fenêtre « space » → `[x]` (« Déplacer l'espace vers une nouvelle fenêtre » ; le `space.html` d'Orca
    est l'espace disque, J5) ;
  - l. 178 « Session restore » → `[x]` (fenêtres, positions, écrans ; sous Wayland, taille et état), en retirant
    « plusieurs fenêtres → J4c » ;
  - l. 186, menu d'application : « entrées de fenêtres → J4c » mis à jour ;
  - l. 188, titre de fenêtre → `[~]` (`● ` sur non-lu ; « travaille » et attention des agents → J6) ;
  - l. 115, fenêtre de terminal : la fenêtre d'onglets la donne ;
  - l. 580 « Project windows » laissée telle quelle : un espace par fenêtre seulement.

  `THIRD_PARTY_NOTICES.md` : Orca, pour les fichiers de l'en-tête de ce plan. Ajout à la fin d'une section à part,
  car J4b a touché ce fichier (`7bc69a6`).
- [ ] **Step 3 :** portes, CI verte sur les trois OS.
- [ ] **Step 4 :** commit « fenêtres : reprise de bout en bout, notices ».

### Task 9 : passe Windows de J4 (seule, dernière)

Amendement (relecture finale J4a) : J3d a laissé trois `std::fs::canonicalize` qui, sous Windows, rendent des chemins `\\?\` (forme
verbatim) gardés ou comparés tels quels ; elles sont parquées « → passe Windows de J4 », que cette tâche ferme. J4
finit avec elle.

**Files :** Modify `crates/nyris-daemon/src/projects/{mod.rs,discovery.rs,shared_files.rs}` ; Test : `#[cfg(test)]` de ces
trois fichiers.

**Interfaces :** aucune API nouvelle. `dunce = "1.0.5"` est déjà une dépendance du démon
(`nyris-daemon/Cargo.toml:12`, utilisée par `projects/scan.rs:243`, J3d) : aucun crate nouveau dans `Cargo.lock`. Les
trois appels se trouvent à `projects/mod.rs:272` (`path_key`), `discovery.rs:344` (`commons`) et `shared_files.rs:230`
(`resolved`). Les deux `canonicalize` de `runner.rs:1150-1151` sont des tests : ne pas y toucher.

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
  warnings` si la cible est installée (compilateur de remplacement du coffre) ; sinon la CI Windows tranche. Les
  deux tests `tab_area` de menu de panneau déjà rouges sous Windows sur J4b ne relèvent pas de cette tâche.
- [ ] **Step 4 :** commit « démon : chemins sans préfixe \\?\ sous Windows ».

## Merge notes

J4a et J4d sont sur `main` ; J4b est sur `j4b-splits` (`7bc69a6`) et fusionne avant que J4c commence. Les noms de ce
plan ont été relus sur `j4b-splits` le 2026-12-25 ; chaque implémenteur relit tout de même le code avant d'y toucher,
ne vise que des fonctions nommées et, si un nom a changé, suit le code et le dit au rapport.

- **J4a**, dans `daemon_link.rs` :
  - `Link` : `install` (appelé par `main.rs` avant toute fenêtre ; `Shell::build` le rappelait, ce que T1 retire :
    il lit `Link::global`),
    `global`, `doc`, `docs`, `connection`, `connect`, `flush_all`, `offered`, `LinkEvent`, et le registre des
    `SpaceDoc`.
  - Rien à créer pour la liaison elle-même : elle existe. J4c ajoute `ready`, `paths`, `doc_entry`, `windows`,
    `floating_in` et le stationnement.
  - Le reste :
    - `SpaceDoc` (`space_doc.rs`), `Placement`, `ReadOnly` ;
    - `tabs::{Doc, Tab}` : `Tab.window` est déjà lu et écrit tel quel ;
    - `TabArea::{activate, bar_target}`, `BarState.menu`, `Shell.areas`, `Region` ;
    - `layout::WINDOWS` et la garde de `client::named_layouts` sur `ui.windows`.
- **J4b** :
  - `DraggedTab`, `started`, `DRAG_START`, `press_origin` ;
  - `TabArea::released`, branché par deux écouteurs du rendu ;
  - `tab_drag::drop_target`, le style : son nom est pris ;
  - `MenuLevel { Root, Tabs, Sides }`, `Item`, `switch_order`, `TabSwitcher`, `Doc::{merge_tab, move_leaf,
    leaf_to_tab, next_same_kind}` ;
  - le test `drop_outside_or_on_self_writes_nothing`, réécrit en T5 (C4).

  Le glisser n'est pas réécrit.
- **J4d** :
  - `jump::model::{QuickAction, sections, Target, Kind, TabItem}`. `Mode` n'existe pas : T7 le crée.
  - Les tests de palette sont dans `jump/tests.rs`.
  - `jump::activate_tab`, `History::{back, forward}`, `Shell::history_step`.
  - `set_menus`, avec ses points d'insertion commentés ; `front_order` (dans l'ordre de création ; T2 y met
    `window_stack`) ; `BringAllToFront`.
  - Le compte « Fenêtres » vaut **12** : ToggleSidebar, ToggleStatusBar, CloseWindow, ZoomIn/Out/Reset,
    MinimizeWindow, ZoomWindow, ToggleFullScreen, BringAllToFront et HistoryBack/Forward.
  - `nyris_ui::zoom::scaled`.
- **Comptes de `commands.rs`** (« Fenêtres », dans `every_command_has_label_and_category`) : 12 (J4d) → 13 (T2) → 14
  (voie A, T3). Voie B : 13 → 15 (T4). À la fusion de A et B : **16**. Inchangés : « Onglets » 28, « Terminal » 23,
  « Projets » 47. `status_bar_commands()` porte aussi la catégorie « Fenêtres » mais n'entre pas dans le compte.
- **`shell.rs`** : la voie A (`move_space_to_new_window`, titre) et la voie B (sorte `Tabs`, `forward_to_full`,
  actions d'onglet vers une fenêtre) y touchent des fonctions distinctes. Fusion A puis B. À la fusion, l'attention
  du titre de T6 (écrite sur « tous les onglets du document ») passe à `SpaceDoc::tabs_in(scope)` de la fenêtre et
  la forme `<onglet> — <espace>` sert aux `Shell` `Tabs` ; T7 le vérifie (`tab_window_title_uses_its_scope`).
- **`sidebar/`** (J3b–J3d) :
  - `plan.rs` et ses goldens ne changent pas ;
  - `view.rs` gagne `SidebarView.active`, `Paint.elsewhere` et les entrées `window_items` (T3) ;
  - `menu.rs` gagne `window_items` et deux `MenuItem` ; les tests de `workspace_items` sont intacts ;
  - `sleep.rs` et `org.rs` prennent l'ensemble `shown` (C2).

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| `nyris window list|focus` | J8 (CLI complète) ; `windows/doc.rs` passera dans `nyris-runtime` ce jour-là |
| « travaille » `◌ ` et attention des agents dans le titre | J6 |
| Lâcher sur une fenêtre d'un autre écran sous macOS | quand gpui exposera l'origine globale des écrans (décision 3) |
| Pile des fenêtres (lâcher sur deux fenêtres qui se recouvrent) | quand gpui exposera `window_stack` sur les trois OS ; annulé d'ici là (Orca) |
| Fenêtre de projet (« Project windows », plusieurs espaces) | non prévu : un espace par fenêtre |
| Menu de carte de « Hors projet » | non prévu : la commande et la palette le couvrent (décision 27) |
| Notes de version : une CLI J4 rend une app J3 en lecture seule (carry J4a, conforme à la spec) | aucun fichier de notes de version dans le dépôt (pas de `CHANGELOG` hors `third_party/`) : à écrire à la première publication |
| `sidebar/menu.rs::same_path` (app) : `std::fs::canonicalize`, même risque `\\?\` sous Windows | hors du périmètre de T9 (démon seul) : prochaine passe Windows de l'app |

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
11. **Barre de gauche par fenêtre** : l'espace surligné vit dans `SidebarView.active` ; `ProjectsModel::active` reste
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
20. **Portée et onglet montré par fenêtre (Amendement (dérive J4b/J4d), T4).**
    - La spec fixe `Doc.active` à la complète (§5.2) et l'actif d'une fenêtre d'onglets à `ui.windows` (§5.8).
    - Le modèle le plus petit qui le respecte :
      - la portée vient de la clé `window` et des fenêtres vivantes du document (`SpaceDoc.windows`, semées par
        `Link` avant toute ouverture) ;
      - la préférence d'une fenêtre d'onglets est tenue par l'app ;
      - les fonctions pures prennent `live` ;
      - les consommateurs de `doc.active`, de `shown()` et du rang lisent la portée.
    - Écartés :
      - une `TabArea` qui garderait seule son actif : `settle`, `set_unread` et la relecture `Held` ne la verraient
        pas ;
      - un `active` par fenêtre écrit dans le document de l'espace : la spec le met dans `ui.windows`.
21. **Ctrl-Tab selon la fenêtre (ruling du coordinateur, 2026-12-25).**
    - Dans la complète, la surcouche liste tout l'espace (spec §5.11 : « ceux des fenêtres d'onglets compris »).
    - Dans une fenêtre d'onglets, elle ne liste que ses onglets, dans l'ordre de `mru`. Lister tout l'espace
      laisserait Ctrl-Tab y activer un onglet qui vit dans la complète.
    - Coût si faux : un filtre (`keep` de `switch_order`).
22. **Une seule connexion (C4)** : `windows::launch` appelle `Link::connect` une fois. Une `Shell` créée après
    `Connected` se branche par `Link::ready()`. `Shell::build` ne relit ni ne réaffiche `main` ni `floating` pour
    chaque fenêtre (`Link::doc_entry`).
23. **`QuitMode::Explicit` posé, pas « gardé »** : aucun `QuitMode` n'était posé, et `Default` vaut
    `LastWindowClosed` sous Linux et Windows, où gpui quittait après les rappels sans `begin_quit`.
24. **Historique : sauter sans jeter.** Un espace montré par une autre fenêtre passe sur l'autre pile ; un espace mort
    est jeté comme avant. Sinon, déplacer un espace vers une fenêtre l'aurait effacé pour toujours de l'historique de
    l'origine.
25. **Menu « Fenêtre » non renommé, liste maison** : la liste native de gpui exige le nom `"Window"` ; renommer
    mettrait un libellé anglais et doublerait la liste. `FocusWindow` vit dans l'espace `windows` (C1).
26. **État vide = `Shell.workspace: None`.** Une fenêtre vide ne tient aucune vue. `current_space` garde sa
    signature pour ses appelants de préremplissage ; le chemin d'affichage passe par `shown_space`.
27. **Pas de menu de carte pour « Hors projet »** : sa ligne n'en a pas aujourd'hui. `MoveSpaceToNewWindow` (espace
    affiché, « Hors projet » compris) et la palette suffisent. Accepté par le coordinateur (2026-12-25). Coût si
    faux : une entrée de menu sur la ligne `Row::OutOfProject`.
28. **Fenêtre d'onglets et actions d'espace (C5)** : transmises à la fenêtre complète de l'espace (spec §5.8). La
    fenêtre d'onglets ne change jamais d'espace.
    - Si aucune fenêtre complète ne montre l'espace, une nouvelle s'ouvre sur lui (`full_window_of`). Changer
      l'espace de la dernière fenêtre active a été écarté.
    - Accepté par le coordinateur (2026-12-25).
    - Coût si faux : une branche de `full_window_of`.
29. **Notes de version (carry J4a)** : le dépôt n'a aucun fichier de notes de version, donc une ligne dans
    « Reports ». Accepté par le coordinateur (2026-12-25). Coût si faux : la ligne est oubliée à la première
    publication.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J4 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- Deux écrans : une fenêtre sur chacun, quitter, relancer : mêmes écrans, positions, tailles ; débrancher le
  secondaire puis relancer : fenêtre sur le principal, entière. Taille identique après trois relances (aucune
  dérive de la barre de titre).
- Plein écran et fenêtre agrandie (double clic sur la barre) : quitter, relancer.
- Arracher un onglet hors de la fenêtre, le déposer sur une fenêtre d'onglets du même espace, sur la fenêtre d'un
  autre espace, sur l'autre écran, le renvoyer (« Revenir à la fenêtre principale », puce).
- Fermer la dernière fenêtre complète avec une fenêtre d'onglets ouverte, puis rouvrir : toutes reviennent.
- Linux et Windows : fermer la dernière fenêtre complète → l'app quitte, et à la relance toutes les fenêtres
  reviennent (`QuitMode::Explicit`, `begin_quit`).
- ⌘⇧N, « Déplacer l'espace vers une nouvelle fenêtre », carte « Dans une autre fenêtre », menu Fenêtre (liste,
  coche, « Tout ramener au premier plan » dans l'ordre de la pile sous macOS), palette « Ouvrir dans une nouvelle
  fenêtre… ».
- Fenêtre d'onglets : ⌘1–9 et ⌘J sur un espace arrivent dans la fenêtre complète ; cliquer un panneau ne change pas
  l'onglet de la complète.
- Redémarrage de la machine avec trois fenêtres ; VoiceOver lit le titre avec « ● ».
- Linux Wayland : taille et état restaurés, position laissée au compositeur ; X11 et Windows : positions.

## Auto-relecture

- **Couverture de la spec** :
  - §7 J4c : 1 → T1 ; 2 → T2 ; 3 → T3 ; 4 → T4 ; 5 → T5 ; 6 → T6 ; 7 → T7 ; 8 → T8.
  - §5.8 :
    - document, 500 ms, plein écran et fermeture → T1 ;
    - restauration en 300 ms, écran par UUID, recadrage, 1200×760 → T1, T2 ;
    - Wayland → T1 (`place`), T5 (`NewWindow(None)`), T8 ;
    - un espace par fenêtre, carte « Dans une autre fenêtre » → T2 ;
    - nouvelle fenêtre, déplacer l'espace → T2, T3 ;
    - fenêtre d'onglets, `active_tab`, 1120×740, lâcher sur une fenêtre du même ou d'un autre espace, puces, retour,
      fermeture → T4, T5 ;
    - dernière fenêtre complète, sortie qui garde tout, `QuitMode::Explicit` posé → T1, T2 ;
    - pas d'onglets natifs → T1 (`tabbing_identifier` absent) ;
    - titre et indicateur → T6.
  - §5.2, `active` de la complète → T4.
  - §5.6, menu de l'onglet (fenêtres) → T4.
  - §5.10, ⌘⇧N, commandes, menus → T2, T3, T4, T7.
  - §5.11 :
    - Ctrl-Tab et palette vers une fenêtre d'onglets, « Aller à l'onglet N » dans l'ordre de la fenêtre → T4 ;
    - « Ouvrir dans une nouvelle fenêtre » → T7.
  - §5.4, vidage à la fermeture d'une fenêtre, avant l'arrêt des écritures d'`ui.windows`, et une liaison par app →
    T1 (`flush_all`, `connect` unique), T2.
  - §6, lignes de J4c : deux fenêtres (un espace dans une seule) ; onglet déplacé par menu, puis fenêtre fermée et
    onglet revenu ; `ui.windows` relu ; bornes ramenées ; écran absent → T1, T2, T4, T8.
  - Zoom de l'interface : J4d ; toute UI neuve de J4c passe par `zoom::scaled`.
- **Rulings de pré-vol** :
  - C1 → T7 (`windows::FocusWindow`) ;
  - C2 → T2 (`can_sleep(ws, shown)`, `Link::shown_spaces`) ;
  - C4 → T1 et T2 (`connect` unique, `doc_entry`), T5 (test J4b réécrit) ;
  - C5 → T4 (`forward_to_full`, `full_window_of`) ;
  - C19, C20, C21 → décisions 5, 6, 3.
- **Passe Windows de J4** (Amendement (relecture finale J4a)) : les `\\?\` parqués par J3d (`path_key`,
  `discovery.rs`, `shared_files.rs`) → T9, dernière tâche de J4.
- **Étapes** : chaque test est nommé avec ses valeurs, sans aucun corps de fonction. Les seules règles écrites en
  détail sont celles que les signatures ne fixent pas : `place`, `tear_target`, la portée et l'onglet montré,
  `History::step`, l'attention du titre.
- **Types** : définis une fois chacun.
  - `WinRecord`, `WinKind`, `WinState`, `WindowsDoc`, `DisplayInfo`, `WindowInit`, `StartSpace`, `WindowSet`,
    `Scope`, `WinGeom`, `TearTarget`, `Mode`, `FocusWindow`.
  - `WinPlacement` est nommé ainsi parce que J4a a `space_doc::Placement` et J4b `tab_drag::placement` (gpui-base).
  - `TearTarget` est nommé ainsi parce que J4b a `tab_drag::drop_target` et `DropHint`.
- **Noms consommés tels quels** :
  - méthodes de `Link` : `ready`, `paths`, `doc_entry`, `track`, `update_record`, `window_showing`,
    `spaces_elsewhere`, `shown_spaces`, `full_windows`, `geoms`, `hidden_changed`, `flush_windows`, `begin_quit` ;
  - fonctions libres de `windows` : `launch`, `open_window`, `open_tab_window`, `claim_space`, `claim_floating`,
    `reveal`, `full_window_of`, `park_due`.
- **Review Focus** : chaque ligne a son test dans la tâche qui possède le code (T2, T1/T8, T2, T5, T4, T4, T2).
- **Proportion** : neuf tâches, aucun corps de fonction ; tableaux limités aux fichiers et aux comptes.
