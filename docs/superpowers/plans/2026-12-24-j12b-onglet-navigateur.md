# J12b — Onglet navigateur dans l'app : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12b (15 tâches) part de J12a fusionné, **en parallèle de J12c** (un agent lourd chacun). La table des
numéros, les règles du coordinateur 0 à 5, la carte des fichiers de contrat et les portées sont celles de
`2026-12-24-j12a-moteur-profils.md` ; ce plan n'en reprend que son bloc.

**Goal :** l'humain voit et utilise dans un panneau de Nyris la page que le démon pilote : image fluide, saisie
complète (AZERTY, IME), barre, nouvel onglet, menus natifs, téléchargements, outils, émulation, fenêtre détachée,
autorisations de site, liens routés, cartes d'accord et page « Mise en place ».

**Architecture :**
- **Protocole** : section `// J12b` de `browser.proto` ; capacité `browser.view.v1` (`CAP_BROWSER_VIEW`). Le flux
  d'une vue suit celui du terminal (`TerminalAttach` → `stream_id`, éléments dans `StreamData.data`) : `BrowserView`
  → `BrowserViewOpened { stream_id }`, éléments `BrowserStreamItem` (image, état de page, dialogues, menus, console,
  réseau, fin).
- **Démon** : `crates/nyris-daemon/src/browser/{view.rs,input.rs,natives.rs,page.rs,tools.rs,detach.rs,site.rs}` ;
  branche `Screencast::subscribe` et `set_motion` (J12a T10), `human_nav_until` et `last_visible_ms` (J12a T7, T8).
- **App** : module neuf `crates/nyris-app/src/browser/` (`mod.rs`, `leaf.rs`, `frames.rs`, `frames_macos.rs`,
  `input.rs`, `bar.rs`, `omnibox.rs`, `natives.rs`, `downloads.rs`, `tools.rs`, `emulation.rs`, `detach.rs`,
  `site_grants.rs`, `links.rs`), `crates/nyris-app/src/{approval_cards.rs,setup_guide.rs}` ; touche `view_slot.rs`
  (fabrique de J5b), `tab_area.rs`, `space_doc.rs` (`reconcile`), `daemon_link.rs`, `keymap/defaults.rs`,
  `commands.rs`, `menus.rs`, `rail.rs` (J8c), `settings_window/`, `ports_panel.rs` (J5e), `floating.rs`.

**Tech Stack :** gpui 0.3.0 (`surface()` et `objc2-core-video` 0.3.2 sous macOS, `Window::drop_image`), gpui-kit
1.0.0, `zune-jpeg` 0.5.17 (déjà au lock, devient direct pour l'app), **crate neuf nommé par la spec §3** :
`objc2-video-toolbox` 0.3.2 (macOS, app ; licence Zlib OR Apache-2.0 OR MIT ; il tire `objc2-core-media` 0.3.2,
crate transitif neuf, absent du lock, pris en direct pour ses types et contrôlé avec lui). Aucun autre.

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.1 (cartes), §5.3
(bandeau), §5.4 (permissions de site, presse-papiers, téléchargements), §5.5 en entier, §5.6, §5.20, §5.21, §5.25,
§5.26, §5.27, §5.28 ; §6 (App, accords) ; §7 « J12b » ; §8 l. 101, 112, 156, 157, 173, 175, 181, 703, 704, 708, 709,
713, 717, 723, 793 ; « Écarts » J4 §5.2 et J4 (`cmd-r`, `alt-left`, zoom).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
`src/renderer/src/components/browser-pane/` (barre, nouvel onglet, étagère), `…/browser-pane/assemble-chrome/viewport/
browser-viewport-preset-label.ts` (préréglages), `src/main/browser/` (routage des liens), `src/renderer/src/components/
setup-guide/`. Chaque fichier qui reprend une forme le dit en tête. Rien d'autre lu hors du clone.

**Écart avec la spec §7 :** aucun. Précisions :
- Les dialogues, menus `<select>`, sélecteurs de fichier, authentifications, console et réseau arrivent **dans le flux
  de la vue** (seul le client qui regarde l'onglet en a l'usage) ; seuls `BrowserSiteGrantsChanged` et
  `BrowserDetachChanged` sont des événements.
- Le chemin des touches (`browser/input.rs` du démon) est **partagé avec J12c T3** : les deux plans en donnent les
  mêmes signatures ; le premier fusionné le crée, le second y ajoute sa part sans dupliquer `dispatch_key`.
- Le volet Réglages « Navigateur » (l. 793) est en tâche 13 avec les réglages des liens.

## Bloc de numéros (table de J12a)

`Request` 394–417, `Response` 188–197, `Event` 73–78 ; champs ajoutés aux messages de J12a : 20–29 ; champs ajoutés aux
messages de J0 à J11 : 210–219 (aucun utilisé). Step 0 de la tâche 1 : aucun pris.

| Variante | Nom |
|---|---|
| `Request` 394–405 | `browser_view`, `browser_view_close`, `browser_view_resize`, `browser_input`, `browser_dialog_answer`, `browser_select_answer`, `browser_file_chooser_answer`, `browser_auth_answer`, `browser_hit_test`, `browser_copy_selection`, `browser_find`, `browser_zoom_set` |
| `Request` 406–415 | `browser_history_search`, `browser_download_open`, `browser_download_remove`, `browser_site_grant_list`, `browser_site_grant_set`, `browser_tools_set`, `browser_tools_query`, `browser_emulation_set`, `browser_detach`, `browser_attach` ; 416–417 réserve |
| `Response` 188–194 | `browser_view_opened`, `browser_hit`, `browser_selection_text`, `browser_find_result`, `browser_history_entries`, `browser_site_grants`, `browser_tools_result` ; 195–197 réserve |
| `Event` 73–74 | `browser_site_grants_changed`, `browser_detach_changed` ; 75–78 réserve |

Portées : `browser_history_search`, `browser_site_grant_list` → `SCOPE_READ` ; `browser_site_grant_set`,
`browser_detach`, `browser_attach`, `browser_download_open` → `SCOPE_HUMAN_GESTURE` ; les autres → `SCOPE_LOCAL_ONLY`.
**Toutes** les requêtes de J12b sont réservées à l'humain : connexion `Desktop` effective (`peer::effective_kind`,
J8a) ou geste humain ; sinon `confirm::refusal(conn)`. Aucune ne porte de `Caller`.

## Global Constraints

Celles de J12a valent toutes, plus :
- **Image** : « `maxWidth` et `maxHeight` à la taille du panneau en pixels physiques au repos, à la moitié (1×) pendant
  le mouvement (défilement, animation, saisie depuis moins de 300 ms) » ; « sous macOS, décodage JPEG matériel
  (VideoToolbox) vers un `CVPixelBuffer` peint par l'élément `surface()` de gpui, sans copie ; ailleurs, `zune-jpeg`
  hors du fil d'interface, puis `Window::drop_image` sur l'image précédente » ; « aucun temps de décodage promis :
  J12b journalise le temps de décodage de chaque image (médiane et 95e centile […] montrés dans le menu ⋯ > Outils) ».
- **Presse-papiers** : « la page ne lit pas celui du système » ; copier = Nyris lit la sélection et écrit le
  presse-papiers ; coller = Nyris lit le presse-papiers au ⌘V de l'humain et l'insère par `Input.insertText` ;
  « `commands: copy` ne doit pas atteindre le presse-papiers du système » ; ⌘V ne passe jamais par `commands: paste`.
- **Cartes** : « elle ne prend jamais le focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage, et
  « Toujours » demande un clic (jamais Entrée) ». Gabarit des cartes de permission de J7b (`chat/cards.rs`), bordure à
  l'accent tant qu'ouverte.
- **Gestes humains** : autorisations de site, fenêtre détachée, ouverture d'un `launchable`.
- **Clavier** : table du §5.25, chaque accord vérifié sous `cmd-` et `ctrl-` contre `keymap/defaults.rs` (contrôle de
  conflits de J1, règle AltGr de J8, J9 décision 22). Le coupe-circuit (`ctrl-alt-cmd-k`, `ctrl-alt-shift-k`) n'est
  **jamais** dans `defaults.rs` (tenu par l'aide, J12i).
- **Aucun symbole TCC** dans l'app : `scripts/check-tcc-symbols.sh` (J12a T12) repasse vert après VideoToolbox.
- **Apparence** : jetons de J1, icônes Lucide, accent `#e0a458` par son jeton ; textes en français.
- Tests de l'app : fenêtres headless de gpui-kit, faux flux d'images ; aucun implémenteur ne lance `Nyris.app`.

## Review Focus

1. **Le presse-papiers du système fuit vers la page** : ⌘V de l'humain dans un champ, ⌘C sur une sélection, menu
   contextuel « Coller » : le démon ne reçoit jamais `commands` `paste`, `copy` ni `cut`, ni un accord de collage brut.
   → tâche 4 (`clipboard_commands_stripped`, `human_paste_is_insert_text`).
2. **Une carte accordée par une frappe** : Entrée tapée dans un terminal à l'instant où une carte s'affiche, Espace,
   clic avant 1 s : rien d'accordé, focus gardé par le terminal. → tâche 14 (`card_never_takes_focus`,
   `card_armed_after_1s`, `always_click_only`).
3. **Le raccourci de l'app avalé par la page, ou l'inverse** : ⌘K, ⌘W, ⌘= dans une feuille `browser` ; ⌘A, ⌘Z à la
   page ; ⌘← hors et dans un champ. → tâche 15 (`browser_context_keys`, `zoom_targets_page`, `cmd_left_by_focus`).
4. **Une page qui gèle l'app** : 60 images/s de 2 880 × 1 800, client lent : décodage hors du fil d'interface, au plus
   2 images en vol, l'image précédente rendue par `drop_image`. → tâche 3 (`decode_off_main_thread`,
   `previous_image_dropped`, `slow_client_two_in_flight`).
5. **Détacher fait sortir les onglets d'autres espaces sans le dire** : la carte compte N onglets de M espaces ;
   fermer la fenêtre Chrome rattache. → tâche 11 (`detach_card_counts`, `window_close_reattaches`).

---

### Task 1 : contrat `browser.view.v1` (seule)

**Files :** Modify `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : section `// J12a` de `browser.proto`, `StreamEnd` (`terminal.proto`), `StreamData` (`daemon.proto`).
- Produces (section `// J12b`) :
  - `BrowserView { string tab_id = 1; uint32 width = 2; uint32 height = 3; float scale = 4; }` ; `BrowserViewOpened {
    uint64 stream_id = 1; }` ; `BrowserViewClose { uint64 stream_id = 1; }` ; `BrowserViewResize { uint64 stream_id =
    1; uint32 width = 2; uint32 height = 3; float scale = 4; }` ;
  - `BrowserStreamItem { oneof kind { BrowserFrame frame = 1; BrowserPageState page = 2; BrowserDialog dialog = 3;
    BrowserSelectOpen select = 4; BrowserFileChooser file_chooser = 5; BrowserAuth auth = 6; BrowserConsoleEntry
    console = 7; BrowserNetworkEntry network = 8; StreamEnd end = 9; } }` ;
  - `BrowserFrame { bytes jpeg = 1; uint32 width = 2; uint32 height = 3; float css_width = 4; float css_height = 5;
    float scroll_y = 6; int64 at_ms = 7; }` ; `BrowserPageState { string url = 1; string title = 2; bool loading = 3;
    bool can_back = 4; bool can_forward = 5; bool editable_focus = 6; string hover_link = 7; string cursor = 8; double
    zoom = 9; bool poisoned = 10; bytes favicon = 11; }` ;
  - `BrowserInput { string tab_id = 1; oneof ev { BrowserMouse mouse = 2; BrowserWheel wheel = 3; BrowserKey key = 4;
    BrowserIme ime = 5; BrowserTextInsert text = 6; BrowserDropFiles drop = 7; } }` ; `BrowserMouse { string kind = 1
    /* down|up|move */; float x = 2; float y = 3; uint32 button = 4; uint32 click_count = 5; uint32 modifiers = 6; }` ;
    `BrowserWheel { float x = 1; float y = 2; float dx = 3; float dy = 4; uint32 modifiers = 5; }` ; `BrowserKey {
    string kind = 1 /* down|up|char */; string code = 2; string key = 3; string text = 4; uint32 modifiers = 5; int32
    windows_vk = 6; repeated string commands = 7; }` ; `BrowserIme { string text = 1; int32 sel_start = 2; int32 sel_end
    = 3; bool commit = 4; }` ; `BrowserTextInsert { string text = 1; }` ; `BrowserDropFiles { float x = 1; float y = 2;
    repeated string paths = 3; }` ;
  - `BrowserDialog { string dialog_id = 1; string kind = 2; string message = 3; string default_prompt = 4; string
    origin = 5; }` ; `BrowserDialogAnswer { string tab_id = 1; string dialog_id = 2; bool accept = 3; string prompt_text
    = 4; }` ; `BrowserSelectOption { string label = 1; bool disabled = 2; bool selected = 3; string group = 4; }` ;
    `BrowserSelectOpen { string select_id = 1; repeated BrowserSelectOption options = 2; float x = 3; float y = 4; float
    w = 5; float h = 6; }` ; `BrowserSelectAnswer { string tab_id = 1; string select_id = 2; int32 index = 3; }`
    (`-1` = annulé) ; `BrowserFileChooser { string chooser_id = 1; bool multiple = 2; string accept = 3; }` ;
    `BrowserFileChooserAnswer { string tab_id = 1; string chooser_id = 2; repeated string paths = 3; }` (vide =
    annulé) ; `BrowserAuth { string auth_id = 1; string origin = 2; string realm = 3; string scheme = 4; }` ;
    `BrowserAuthAnswer { string tab_id = 1; string auth_id = 2; string username = 3; string password = 4; bool cancel =
    5; }` ;
  - `BrowserHitTest { string tab_id = 1; float x = 2; float y = 3; }` ; `BrowserHit { string link_url = 1; bool editable
    = 2; bool has_selection = 3; string image_url = 4; int64 node_id = 5; }` ; `BrowserCopySelection { string tab_id =
    1; bool cut = 2; }` ; `BrowserSelectionText { string text = 1; }` ; `BrowserFind { string tab_id = 1; string query =
    2; bool forward = 3; bool stop = 4; }` ; `BrowserFindResult { uint32 matches = 1; uint32 active = 2; }` ;
    `BrowserZoomSet { string tab_id = 1; double zoom = 2; }` ;
  - `BrowserHistorySearch { string profile_id = 1; string query = 2; uint32 limit = 3; }` ; `BrowserHistoryEntry {
    string url = 1; string title = 2; int64 visited_at_ms = 3; }` ; `BrowserHistoryEntries { repeated
    BrowserHistoryEntry entries = 1; }` ;
  - `BrowserDownloadOpen { string id = 1; }` ; `BrowserDownloadRemove { string id = 1; }` ;
  - `BrowserSiteGrant { string origin = 1; string permission = 2; int64 granted_at_ms = 3; }` ; `BrowserSiteGrantList
    { string profile_id = 1; string origin = 2; }` ; `BrowserSiteGrants { repeated BrowserSiteGrant grants = 1; }` ;
    `BrowserSiteGrantSet { string profile_id = 1; string origin = 2; string permission = 3; bool granted = 4; }` ;
  - `BrowserToolsSet { uint64 stream_id = 1; bool console = 2; bool network = 3; }` ; `BrowserConsoleEntry { string
    level = 1; string text = 2; string source = 3; int64 at_ms = 4; }` ; `BrowserHeader { string name = 1; string
    value = 2; }` ; `BrowserNetworkEntry { string request_id = 1; string method = 2; string url = 3; int32 status = 4;
    string type = 5; uint64 size = 6; uint32 duration_ms = 7; repeated BrowserHeader request_headers = 8; repeated
    BrowserHeader response_headers = 9; }` ; `BrowserToolsQuery { string tab_id = 1; oneof q { string response_body = 2;
    int64 dom_children = 3; int64 computed_style = 4; int64 highlight = 5; string evaluate = 6; } }` ; `BrowserDomNode {
    int64 node_id = 1; string name = 2; repeated BrowserHeader attributes = 3; uint32 child_count = 4; string text = 5;
    }` ; `BrowserToolsResult { string text = 1; bytes body = 2; repeated BrowserDomNode children = 3; repeated
    BrowserHeader styles = 4; }` ;
  - `BrowserEmulationSet { string tab_id = 1; string preset = 2; uint32 width = 3; uint32 height = 4; float scale = 5;
    bool mobile = 6; bool touch = 7; string user_agent = 8; bool clear = 9; }` ;
  - `BrowserDetach { string profile_id = 1; }` ; `BrowserAttach { string profile_id = 1; }` ;
  - événements `BrowserSiteGrantsChanged { string profile_id = 1; }`, `BrowserDetachChanged { string profile_id = 1;
    bool detached = 2; }` ;
  - champ ajouté à `BrowserTab` (J12a) : `bytes favicon = 20;` (PNG de 32 × 32 au plus, 16 Kio).
  - `daemon.proto` : variantes de la table, portées ; `CAP_BROWSER_VIEW = "browser.view.v1"` ; client : une méthode par
    requête (`browser_view(&self, req) -> Result<(u64, StreamRx), ClientError>` sur le modèle de `terminal_attach`,
    les autres simples), chacune `require(CAP_BROWSER_VIEW)` ; `server.rs` : bras `unsupported` jusqu'à leur tâche ;
    `mutates()` gagne `BrowserZoomSet`, `BrowserDownloadRemove`, `BrowserSiteGrantSet`, `BrowserDetach`,
    `BrowserAttach`.
- [ ] **Step 0 :** `grep` de 394–417, 188–197, 73–78 dans `daemon.proto` et de `= 20;` dans `message BrowserTab` →
  libres.
- [ ] **Step 1 : tests rouges** : `browser_view_messages_roundtrip` ; `j12b_scopes` (406, 409 → `READ` ; 407, 410, 414,
  415 → `HUMAN_GESTURE`) ; `view_methods_need_cap` ; `hello_ack_announces_browser_view` ; `j12b_human_only` (connexion
  `Cli` → `BrowserInput` refusée en `confirmation_required`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  browser_view j12b_ view_methods hello_ack_announces_browser_view` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; `every_request_has_explicit_scope` vert ; clippy, clippy Windows du
  démon.
- [ ] **Step 5 :** commit « protocole : browser.view.v1 (vue, saisie, natifs, outils, détachement) ».

### Task 2 : feuille `browser`, état, stationnement, onglet fermé

**Files :** Create `crates/nyris-app/src/browser/{mod.rs,leaf.rs}`, `crates/nyris-daemon/src/browser/view.rs` ; Modify
`crates/nyris-app/src/{view_slot.rs,tab_area.rs,space_doc.rs,daemon_link.rs,tab_title.rs,main.rs}`,
`crates/nyris-daemon/src/{browser/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `leaf.rs`, `space_doc.rs`, `view.rs`.

**Interfaces :**
- Consumes : `render_view_slot` (fabrique de J5b), parcage de J4 (`parking.rs` : feuille cachée), `SpaceDoc::update`,
  `reconcile_doc` (J4a), `Screencast::subscribe`, `FrameSub`, `ViewSize` (J12a T10), `Tabs::ensure_live` (J12a T7).
- Produces :
  - démon `view.rs` : bras `browser_view` (`ensure_live`, `subscribe` à la taille donnée, `last_visible_ms` posé à
    l'ouverture et à la fermeture, un `stream_id` par vue ; images, `BrowserPageState` à chaque changement : titre,
    URL, chargement, historique, favicon (`Page.getResourceContent` de l'icône déclarée, sinon `/favicon.ico`, ≤ 16 Kio,
    sinon rien), curseur (`Overlay` désactivé ; curseur relevé par `Runtime.addBinding` sur `pointermove` du
    document, CSS `cursor` calculé)) ; `browser_view_close`, `browser_view_resize` ;
  - app `leaf.rs` : `pub(crate) struct BrowserLeaf { tab_id: String, stream: Option<u64>, page: v1::BrowserPageState,
    frame: FrameSlot, size: ViewSize }` (entité gardée par `TabArea` par identifiant de feuille, comme `DiffTab`) ;
    `render_view_slot("browser", id, …)` → `BrowserLeaf` ; feuille stationnée → `browser_view_close` ; revenue →
    `browser_view` ; titre de l'onglet = titre de la page (`tab_title`), favicon de `BrowserTab.favicon` ;
  - `space_doc.rs` : `reconcile` (écart J4 §5.2 relevé par la spec) : une feuille `browser` dont l'onglet n'existe plus
    montre « Onglet fermé » puis est retirée au `reconcile` suivant ; **seule** la sorte `browser` est concernée ;
  - `daemon_link.rs` : `BrowserTabsChanged` → `BrowserTabList` de l'espace ; un onglet créé par un agent ajoute une
    feuille à la disposition de son espace **sans voler le focus** (J8 §5.4) ;
  - `pub(crate) fn open_browser_tab(workspace_id, url, profile: Option<String>, placement: Placement, window, cx)`
    (`Placement::{Tab, SplitRight, Beside(leaf_id)}`) : `BrowserTabCreate` puis feuille `{"view": "browser", "tab":
    <id>}`.
- [ ] **Step 1 : tests rouges** : démon `view_sets_last_visible` ; `view_stream_ends_on_close` ; app
  `browser_leaf_from_slot` ; `parked_leaf_closes_stream` ; `closed_tab_leaf_removed_on_reconcile` (sorte `diff` non
  retirée) ; `agent_tab_added_without_focus`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 view_sets view_stream
  browser_leaf parked_leaf closed_tab_leaf agent_tab_added` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy.
- [ ] **Step 5 :** commit « app : feuille browser, stationnement, onglet fermé ».

### Task 3 : images — taille à la source, VideoToolbox et `surface()` sous macOS, `zune-jpeg` ailleurs, mesure

**Files :** Create `crates/nyris-app/src/browser/{frames.rs,frames_macos.rs}` ; Modify `crates/nyris-app/Cargo.toml`,
`crates/nyris-app/src/browser/leaf.rs`, `crates/nyris-daemon/src/browser/view.rs` ; Test : `#[cfg(test)]` de
`frames.rs`, `frames_macos.rs`, `leaf.rs`.

**Interfaces :**
- Consumes : `BrowserFrame` (tâche 1), `Screencast::set_motion` (J12a T10), `cx.background_executor()`.
- Produces :
  - `frames.rs` : `pub(crate) enum Decoded { #[cfg(target_os = "macos")] Pixel(CFRetained<CVPixelBuffer>), Image(Arc<
    RenderImage>) }` ; `pub(crate) struct FrameSlot` (image courante, une en décodage, une en attente : la plus récente
    remplace l'attente) ; `pub(crate) fn decode_jpeg(bytes: &[u8]) -> Result<RenderImage, DecodeError>` (`zune-jpeg`
    en BGRA) ; à chaque nouvelle image : `Window::drop_image(previous)` ; `pub(crate) struct DecodeStats` (512
    derniers temps, `median_ms()`, `p95_ms()`) ;
  - `frames_macos.rs` : `pub(crate) struct VtDecoder` (`VTDecompressionSessionCreate` avec une description de format
    `kCMVideoCodecType_JPEG` ; `decode(&mut self, jpeg: &[u8]) -> Result<CFRetained<CVPixelBuffer>, DecodeError>`) ;
    échec de création ou de décodage → repli `decode_jpeg` pour la session, journalisé une fois ; `leaf.rs` peint
    `surface(pixel)` sous macOS, `img(render_image)` ailleurs ;
  - démon `view.rs` : chaque `BrowserInput` (saisie, molette) d'une vue → `set_motion(tab, true)` puis retour au repos
    300 ms après la dernière (horloge du démon) ; `browser_view_resize` → `subscribe` à la nouvelle taille.
- [ ] **Step 1 : tests rouges** : `decode_off_main_thread` (le décodage tourne sur l'exécuteur de fond : le fil
  d'interface ne voit que le résultat) ; `previous_image_dropped` (trois images → deux `drop_image`) ;
  `latest_frame_wins` (trois images arrivées pendant un décodage → seule la dernière est décodée) ;
  `stats_median_p95` ; `vt_decodes_fixture` (macOS : JPEG de test de 64 × 32 → `CVPixelBuffer` 64 × 32) ;
  `motion_rest_after_300ms` (démon, horloge simulée) ; `slow_client_two_in_flight` (démon : vue qui ne lit pas →
  2 images en vol, J12a T10 inchangé).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 decode_off previous_image
  latest_frame stats_median vt_decodes motion_rest slow_client` → FAIL.
- [ ] **Step 3 :** implémenter ; licence de `objc2-video-toolbox` contrôlée par `cargo tree` (règle de J12a).
- [ ] **Step 4 :** → PASS ; `./scripts/check-tcc-symbols.sh target/debug/nyris-app` vert ; clippy.
- [ ] **Step 5 :** commit « app : images du navigateur, VideoToolbox sous macOS, zune-jpeg ailleurs, mesure ».

### Task 4 : saisie — souris, molette, clavier, IME, glisser de fichiers, presse-papiers

**Files :** Create `crates/nyris-app/src/browser/input.rs`, `crates/nyris-daemon/src/browser/input.rs` (partagé avec
J12c T3, voir « Écart ») ; Modify `crates/nyris-app/src/browser/leaf.rs`, `crates/nyris-daemon/src/{browser/view.rs,
server.rs}` ; Test : `#[cfg(test)]` des deux `input.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `dead_key.rs` (J4d), `files::guard` et `upload_paths` (J12a T9), `Cdp::call`.
- Produces :
  - démon `input.rs` (mêmes signatures que J12c T3) : `pub(crate) const CLIPBOARD_COMMANDS: [&str; 3] = ["copy", "cut",
    "paste"];` ; `pub(crate) fn strip_clipboard_commands(cmds: &[String]) -> Vec<String>` ; `pub(crate) fn
    is_paste_chord(key: &v1::BrowserKey) -> bool` (`Mod+V` : `KeyV` avec Méta sous macOS ou Ctrl ailleurs, et
    `Shift+Insert`) ; `pub(crate) async fn dispatch_key(cdp: &Cdp, session: &str, key: &v1::BrowserKey, paste_text:
    Option<&str>) -> Result<(), v1::Error>` (un accord de collage n'est **jamais** transmis : avec `paste_text` →
    `Input.insertText`, sans → ignoré ; `commands` filtrés ; sinon `Input.dispatchKeyEvent` avec `code`, `key`, `text`,
    modificateurs, `windowsVirtualKeyCode`) ; `pub(crate) async fn dispatch_mouse(…)`, `dispatch_wheel(…)` ; bras
    `browser_input` pour l'humain : `paste_text = None` (l'app envoie le texte collé par `BrowserTextInsert`) ;
    `BrowserIme` → `Input.imeSetComposition`, `commit` → `Input.insertText` ; `BrowserDropFiles` → `upload_paths` du
    `Human` (chemins du Finder permis à l'humain) puis `Input.dispatchDragEvent` ;
  - **Amendement (pré-vol J12, C3)** (texte identique dans J12c T3) : `is_paste_chord` est vrai pour `KeyV` avec Méta **ou** Ctrl
    sur tous les OS, quels que soient les autres modificateurs (Ctrl+Maj+V, ⌘⌥⇧V), et pour Maj+Inser ;
    `strip_clipboard_commands` retire toute commande dont le nom en minuscules commence par `copy`, `cut` ou `paste`
    (`pasteAndMatchStyle`, `pasteGlobalSelection`). Le test de cette tâche garde ses trois cas et ajoute Ctrl+Maj+V et
    `pasteAndMatchStyle`. Le bras `browser_input` appelle `presence::human_input` (C12) dès que J12c est fusionné.
  - app `input.rs` : `pub(crate) fn key_event(ev: &KeyDownEvent, platform: Platform) -> Option<v1::BrowserKey>` (pur :
    texte produit pour AZERTY, `windows_vk` pour Entrée, flèches, Retour arrière, Tab, Échap, F1–F12, Suppr, Début,
    Fin, Page ; sous macOS, ⌘A → `commands: ["selectAll"]`, ⌘Z → `undo`, ⌘⇧Z → `redo` ; ⌘C, ⌘X, ⌘V → `None`, gérés
    à part) ; ⌘C → `BrowserCopySelection { cut: false }` puis écriture du presse-papiers par l'app ; ⌘X → `cut: true`
    (le démon lit la sélection puis `Input.dispatchKeyEvent` Suppr) ; ⌘V → lecture du presse-papiers de l'app →
    `BrowserTextInsert` ; souris : coordonnées en pixels CSS (`css_width / largeur peinte`) ; molette en pixels, phase
    inertielle relayée ; IME par `InputHandler` de gpui (`replace_and_mark_text_in_range` → `BrowserIme`) ; boutons 4
    et 5 → précédent, suivant ; glisser du Finder → `BrowserDropFiles`.
  - **Vérification sur la version minimale** (Step 4) : `Input.imeSetComposition` et `Input.dispatchDragEvent` sous
    `live-engines` (Chrome 142) ; s'ils échouent, `insertText` seul et glisser refusé avec le toast « Glisser des
    fichiers : non pris en charge par ce Chrome ».
- [ ] **Step 1 : tests rouges** : démon `clipboard_commands_stripped` (`commands: ["copy", "selectAll", "paste"]` →
  `["selectAll"]`) ; `paste_chord_never_forwarded` (`Meta+KeyV`, `Ctrl+KeyV`, `Shift+Insert` → aucun
  `dispatchKeyEvent`) ; app `azerty_text_keys` (`q` physique → texte `a` ; `é`, `@`, `€`) ; `named_keys_carry_vk`
  (Entrée 13, flèche gauche 37, Retour arrière 8) ; `human_paste_is_insert_text` (⌘V → `BrowserTextInsert` avec le
  texte du presse-papiers de test, aucune `BrowserKey`) ; `copy_reads_selection` ; `mouse_css_coordinates` ;
  `ime_composition_forwarded` ; `back_forward_buttons`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 clipboard_commands
  paste_chord azerty_text named_keys human_paste copy_reads mouse_css ime_composition back_forward_buttons` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `ime_and_drag_live` sous `live-engines` ; clippy, clippy Windows.
- [ ] **Step 5 :** commit « navigateur : saisie complète, presse-papiers par Nyris seulement ».

### Task 5 : barre — adresse et recherche, navigation, zoom par site, trouver, lien survolé

**Files :** Create `crates/nyris-app/src/browser/bar.rs`, `crates/nyris-daemon/src/browser/page.rs` ; Modify
`crates/nyris-app/src/browser/leaf.rs`, `crates/nyris-daemon/src/{browser/view.rs,db/browser.rs,server.rs}` ; Test :
`#[cfg(test)]` de `bar.rs`, `page.rs`.

**Interfaces :**
- Consumes : `BrowserTabNavigate`, `human_nav_until` (J12a T8), `browser_site_zoom` (migration J12a).
- Produces :
  - app `bar.rs` : `pub(crate) fn resolve_input(text: &str, engine: &str) -> String` (pur : `?` en tête → recherche ;
    schéma connu ou `localhost`, `*.localhost`, `hôte.tld`, `hôte:port`, IP → URL, `https://` ajouté sauf boucle locale
    en `http://` ; sinon recherche par `duckduckgo|google|bing|brave|kagi` ou modèle `{query}` encodé) ; boutons
    précédent, suivant, recharger (Maj : sans cache), arrêter ; pastille de zoom si ≠ 100 % ; ⌘F → champ « Trouver »
    (`BrowserFind`, compte « 3 sur 12 », Entrée et Maj+Entrée, Échap ferme et envoie `stop`) ; lien survolé
    (`hover_link`) en bas à gauche de l'image ; bandeau de rebond (`poisoned`) « Cette page a changé d'adresse vers le
    réseau local : rechargée à vide » ; menu ⋯ (profils, autorisations du site, outils, fenêtre détachée, ouvrir dans
    le navigateur du système, journal des agents posé par J12c) ;
  - démon `page.rs` : `browser_zoom_set` (CDP n'a pas de zoom de navigateur ; `setPageScaleFactor` est un pincement
    sans nouvelle mise en page. Zoom `z` : entrée `metrics.zoom` de `TabCdpState` (J12a T7), dont `apply_metrics` donne une largeur CSS de
    `largeur / z` et `deviceScaleFactor = scale × z`, ce qui refait la mise en page comme le zoom de Chrome ; vérifié en live au
    Step 4 (`zoom_relayout_live`) ; valeur gardée dans `browser_site_zoom` par origine et profil, reprise à la
    navigation vers cette origine) ; `browser_find` (expression fixe `window.find(q, false,
    !forward, true)` et décompte par un `TreeWalker` sur le texte, écrite dans le code ; `stop` → sélection vidée) ;
    `editable_focus` dans `BrowserPageState` par `Runtime.addBinding("__nyrisFocus")` et écouteurs `focusin`/`focusout`
    injectés par `Page.addScriptToEvaluateOnNewDocument`.
- [ ] **Step 1 : tests rouges** : `resolve_input_cases` (`localhost:5173` → `http://localhost:5173/` ; `exemple.fr` →
  `https://exemple.fr/` ; `? rust` → recherche ; `rust gpui` → DuckDuckGo ; modèle `https://s.test/?q={query}`) ;
  `zoom_per_site_and_profile` (deux origines, deux profils) ; `find_counts` (faux Chrome : décompte rendu) ;
  `editable_focus_tracked` (événement de liaison → `editable_focus` vrai) ; `poisoned_banner_shown`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 resolve_input zoom_per
  find_counts editable_focus poisoned_banner` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « app : barre du navigateur, zoom par site,
  trouver ».

### Task 6 : page « Nouvel onglet », historique, rouvrir le dernier fermé

**Files :** Create `crates/nyris-app/src/browser/omnibox.rs` ; Modify `crates/nyris-app/src/browser/{leaf.rs,mod.rs}`,
`crates/nyris-daemon/src/{browser/page.rs,server.rs}` ; Test : `#[cfg(test)]` de `omnibox.rs`, `page.rs`.

**Interfaces :**
- Consumes : `Db::history_search` (J12a T6), pile des onglets fermés de J9 (`closed_tabs`, par groupe), `resolve_input`.
- Produces :
  - démon : bras `browser_history_search` (profil de l'onglet, `LIKE`, 50 au plus) ;
  - app `omnibox.rs` : page « Nouvel onglet » (feuille `browser` sans onglet : `{"view": "browser", "tab": ""}`) :
    champ, sections « Onglets ouverts » (de l'espace, tous profils), « Historique » (profil par défaut de l'espace),
    « Aller à » (URL), « Rechercher » ; flèches, Entrée ; **aucune suggestion du réseau** ; choisir un onglet ouvert
    l'active, le reste crée l'onglet dans la feuille ; `pub(crate) fn rank(query, open, history) -> Vec<Entry>` (pur :
    préfixe d'hôte d'abord, puis sous-chaîne du titre, puis récence) ;
  - rouvrir : la pile de J9 garde `{url, profile_id}` d'un onglet navigateur fermé ; « Rouvrir l'onglet navigateur
    fermé » le recrée (l'historique arrière n'est pas rendu : `// ponytail:` URL seule, historique complet si demandé).
- [ ] **Step 1 : tests rouges** : `rank_prefers_host_prefix` ; `history_search_by_profile` ; `new_tab_no_network`
  (saisie dans la page « Nouvel onglet » → aucune requête autre que `browser_history_search` et `browser_tab_list`) ;
  `reopen_closed_browser_tab`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 rank_prefers
  history_search_by new_tab_no reopen_closed` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « app : nouvel onglet, historique, rouvrir ».

### Task 7 : natifs — `<select>`, sélecteur de fichier, dialogues JavaScript, authentification, menu contextuel

**Files :** Create `crates/nyris-app/src/browser/natives.rs`, `crates/nyris-daemon/src/browser/natives.rs` ; Modify
`crates/nyris-daemon/src/{browser/view.rs,browser/tabs.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test :
`#[cfg(test)]` des deux `natives.rs`.

**Interfaces :**
- Consumes : `Cdp`, flux de la vue (tâche 2), `upload_paths` (J12a T9), routage des liens (tâche 13 : « Ouvrir dans le
  navigateur du système » passe par `cx.open_url` en attendant).
- Produces :
  - démon `natives.rs` : à la création de chaque onglet (`tabs.rs`) : `Page.setInterceptFileChooserDialog { enabled:
    true }`, liaison `__nyrisSelect` (écouteur `mousedown` sur `select` qui empêche l'ouverture native et envoie les
    options) ; `Page.javascriptDialogOpening` → `BrowserDialog` dans le flux de la vue (sans vue : dialogue laissé en
    attente, J12c `dialog accept|dismiss` y répond) ; `Fetch.authRequired` → `BrowserAuth` (entrée `fetch.handle_auth = true` de
    `TabCdpState`, J12a T7 ; jamais d'appel direct à `Fetch.enable`) ; réponses : `Page.handleJavaScriptDialog`, choix du
    `<select>` posé par une expression fixe qui règle `selectedIndex` et émet `input` puis `change`,
    `DOM.setFileInputFiles` avec les chemins de l'humain, `Fetch.continueWithAuth` (identifiants jamais gardés ni
    journalisés) ; `browser_hit_test` (`DOM.getNodeForLocation`, lien parent, éditable, sélection) ;
    `browser_copy_selection` (expression fixe `getSelection().toString()`, `cut` → `Input.dispatchKeyEvent` Suppr) ;
  - **Amendement (pré-vol J12, C11)** : un seul magasin de dialogues en attente, `Tabs` (champ `pending_dialog` par onglet), rempli
    par l'unique écouteur `Page.javascriptDialogOpening` ; si J12c est fusionné avant, cette tâche reprend le sien et
    n'ajoute aucun second écouteur.
  - **Amendement (pré-vol J12, C10)** : répartiteur de `Fetch.authRequired` : identifiants de test de J12c, puis dialogue de la vue
    (une vue ouverte), sinon `Fetch.continueWithAuth { CancelAuth }` (aucune requête ne reste suspendue sans vue) ;
    `handle_auth` reste vrai tant qu'une vue ou des identifiants de test existent.
  - app `natives.rs` : menu GPUI d'un `<select>` à la position rendue (groupes, désactivés, choisi), dialogue de Nyris
    (alerte, confirmation, saisie, « Quitter la page ? »), dialogue d'identifiants (« Nyris ne garde pas ces
    identifiants »), sélecteur de fichier du système (`cx.prompt_for_paths`), menu contextuel : Copier, Coller, Ouvrir
    le lien dans un nouvel onglet, Copier l'adresse du lien, Inspecter, Ouvrir dans le navigateur du système ; champs
    `date` et `color` : saisie au clavier.
- [ ] **Step 1 : tests rouges** : démon `dialog_forwarded_to_view` ; `select_answer_emits_change` (faux Chrome :
  expression fixe envoyée, jamais une chaîne de la requête) ; `auth_never_logged` (journal du démon sans le mot de
  passe) ; `file_chooser_human_paths` ; app `native_select_menu` ; `js_dialog_shown` ; `context_menu_items`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 dialog_forwarded
  select_answer auth_never file_chooser_human native_select js_dialog context_menu` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `native_select_live` sous `live-engines`. **Step 5 :** commit
  « navigateur : select, fichiers, dialogues, authentification, menu contextuel natifs ».

### Task 8 : étagère de téléchargements

**Files :** Create `crates/nyris-app/src/browser/downloads.rs` ; Modify `crates/nyris-daemon/src/{browser/downloads.rs,
server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `BrowserDownloadList`, `BrowserDownloadsChanged` (J12a T9), `files::guard::launchable` (J9a),
  `human_gesture`.
- Produces :
  - démon : `browser_download_open` (geste humain ; `launchable` → la requête doit venir d'un `consent::confirm` de
    l'app (« <nom> est un exécutable : l'ouvrir ? ») ; ouvert par `open`/`xdg-open`/`ShellExecuteW` sur le fichier,
    jamais un autre chemin) ; `browser_download_remove` (fichier et ligne) ; état `cancelled` pour plafond → raison dans
    `BrowserDownload.state` ;
  - app `downloads.rs` : étagère en bas de la feuille (dernier téléchargement, progression, « Afficher dans le
    Finder », « Ouvrir », « Enregistrer dans l'espace… » (`BrowserDownloadSave` vers un chemin choisi), « Retirer »),
    toast « Téléchargement annulé : plus de 2 Gio » / « Dossier du profil plein (5 Gio) ».
- [ ] **Step 1 : tests rouges** : démon `launchable_open_needs_confirm` (connexion `Desktop` sans confirmation liée →
  refus) ; `remove_deletes_file` ; app `shelf_shows_progress` ; `cap_toast`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 launchable_open
  remove_deletes shelf_shows cap_toast` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « app : étagère de téléchargements ».

### Task 9 : outils — Console, Réseau, Éléments

**Files :** Create `crates/nyris-app/src/browser/tools.rs`, `crates/nyris-daemon/src/browser/tools.rs` ; Modify
`crates/nyris-daemon/src/{browser/view.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test : `#[cfg(test)]`
des deux, `tests/browser.rs`.

**Interfaces :**
- Consumes : flux de la vue, `DecodeStats` (tâche 3).
- Produces :
  - **Step 0 (essai, 30 min au plus)** sous `live-engines` : `Target.openDevTools` sur un onglet sans tête, puis
    `Page.startScreencast` sur la cible des DevTools. Si l'image arrive et la saisie y marche, la tâche se réduit à
    ancrer cette cible dans le panneau des outils (même `BrowserLeaf`), et le reste ci-dessous est retiré ; le rapport
    de tâche dit lequel des deux est livré.
  - démon `tools.rs` : `browser_tools_set` (console : `Runtime.consoleAPICalled`, `Log.entryAdded`,
    `Runtime.exceptionThrown` ; réseau : `Network.requestWillBeSent`, `responseReceived`, `loadingFinished` → entrées,
    500 au plus par vue) ; `browser_tools_query` : `response_body` (`Network.getResponseBody`, 4 Mio au plus),
    `dom_children` (`DOM.requestChildNodes` profondeur 1), `computed_style` (`CSS.getComputedStyleForNode`),
    `highlight` (`Overlay.highlightNode`), `evaluate` (ligne de la Console de l'humain : `Runtime.evaluate`, résultat
    en texte, 64 Kio au plus) ;
  - app `tools.rs` : panneau ancré au bord de la feuille (onglets Console, Réseau, Éléments ; ligne d'évaluation ;
    liste des requêtes, détail, corps à la demande ; arbre DOM, styles, surbrillance au survol) ; ligne « Décodage des
    images : médiane x ms, 95e centile y ms » (tâche 3).
- [ ] **Step 1 : tests rouges** : démon `console_entries_streamed` ; `network_entries_capped_500` ;
  `response_body_capped` ; app `tools_tabs_render` ; `decode_stats_line`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 console_entries
  network_entries response_body tools_tabs decode_stats_line` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « navigateur : outils Console, Réseau,
  Éléments ».

### Task 10 : émulation d'appareil et tailles de viewport

**Files :** Create `crates/nyris-app/src/browser/emulation.rs` ; Modify `crates/nyris-daemon/src/{browser/page.rs,
server.rs}`, `crates/nyris-app/src/browser/{bar.rs,leaf.rs}` ; Test : `#[cfg(test)]` de `emulation.rs`, `page.rs`.

**Interfaces :**
- Consumes : `Screencast::subscribe` (taille), `ViewSize`.
- Produces :
  - `emulation.rs` (en-tête : Orca `browser-viewport-preset-label.ts`) : `pub(crate) struct Preset { id: &'static str,
    label: &'static str, width: u32, height: u32, scale: f32, mobile: bool, touch: bool, user_agent: &'static str }` ;
    `pub(crate) const PRESETS: &[Preset]` (iPhone, Pixel, iPad, bureau 1280, 1440, 1920, valeurs relevées dans le
    fichier d'Orca au Step 3, pas de mémoire) ; `pub(crate) fn fit(preset_w, preset_h, panel_w, panel_h) -> (f32, f32)`
    (pur : rapport gardé, centré) ; pastilles dans la barre ; taille libre ;
  - démon `page.rs` : `browser_emulation_set` → entrée `metrics.emulation` de `TabCdpState` (J12a T7) et
    `apply_metrics`, puis `setTouchEmulationEnabled`, `setUserAgentOverride` ; `clear` → taille du panneau ; tant qu'une émulation est posée, `browser_view_resize` ne
    change plus la taille de la page.
- [ ] **Step 1 : tests rouges** : `presets_from_orca` (liste non vide, iPhone mobile et tactile) ; `fit_keeps_ratio` ;
  `emulation_survives_resize` (démon, faux Chrome) ; `resize_keeps_zoom_and_emulation` (zoom puis émulation puis
  redimensionnement → la dernière surcharge envoyée garde les deux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 presets_from fit_keeps
  emulation_survives resize_keeps` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « navigateur : émulation d'appareil ».

### Task 11 : fenêtre détachée, carte de détachement, rattacher

**Files :** Create `crates/nyris-app/src/browser/detach.rs`, `crates/nyris-daemon/src/browser/detach.rs` ; Modify
`crates/nyris-daemon/src/{browser/launch.rs,browser/mod.rs,server.rs}`, `crates/nyris-app/src/browser/{bar.rs,leaf.rs}` ;
Test : `#[cfg(test)]` des deux, `tests/browser.rs`.

**Interfaces :**
- Consumes : `launch::args(…, headless: bool)`, `Engines` (J12a T4), `human_gesture`, gabarit de carte (tâche 14 ; la
  carte de détachement est locale à l'app, pas une `ApprovalCard`).
- Produces :
  - démon `detach.rs` : `browser_detach` (geste humain) : moteur sans tête arrêté, relancé **avec fenêtre**
    (`headless: false`) sur un nouveau tube, mêmes onglets rouverts à leur URL ; `BrowserProfile.detached` vrai,
    onglets `DETACHED`, `BrowserDetachChanged` ; vues ouvertes → `StreamEnd` ; fin du processus de la fenêtre (l'humain
    ferme Chrome) **ou** `browser_attach` → relance sans tête, onglets rouverts ; pendant le détachement, les commandes
    d'agent passent par le même `Cdp` (règles de J12c, pages privilégiées refusées) ; ouverture de
    `chromewebstore.google.com` dans un profil `allow` → le démon pousse un `BrowserPageState` avec le bandeau
    « Les agents pilotent ce profil : une extension installée ici leur est visible » (injecté par
    `Page.addScriptToEvaluateOnNewDocument` sur cette origine seulement, texte fixe) ;
  - app `detach.rs` : carte « N onglets de M espaces passeront dans la fenêtre — Continuer » (compte par
    `BrowserTabList { all_workspaces }` du profil ; gabarit des cartes, focus non pris) ; feuille d'un onglet détaché :
    « Ouvert dans une fenêtre Chrome — Rattacher ».
- [ ] **Step 1 : tests rouges** : démon `detach_human_only` ; `detach_relaunches_headful` (faux Chrome : arguments
  sans `--headless`, onglets rouverts) ; `window_close_reattaches` (processus de la fenêtre tué → relance sans tête,
  `detached` faux) ; app `detach_card_counts` (3 onglets de 2 espaces → texte exact) ; `detached_leaf_placeholder`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 detach_ window_close
  detached_leaf` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows. **Step 5 :** commit « navigateur : fenêtre
  détachée et rattachement ».

### Task 12 : autorisations de site (menu ⋯)

**Files :** Create `crates/nyris-app/src/browser/site_grants.rs`, `crates/nyris-daemon/src/browser/site.rs` ; Modify
`crates/nyris-daemon/src/{browser/access.rs,server.rs,db/browser.rs}`, `crates/nyris-app/src/browser/bar.rs` ; Test :
`#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `Browser.setPermission` posé par J12a T8, `browser_site_grants` (migration).
- Produces :
  - démon `site.rs` : `browser_site_grant_list`, `browser_site_grant_set` (geste humain ; permission dans la liste du
    `CHECK` ; écrit ou retire la ligne, puis `Browser.setPermission { granted | denied }` pour l'origine sur les onglets
    vivants du profil ; `BrowserSiteGrantsChanged`) ; caméra et micro accordés restent le faux périphérique ;
  - app `site_grants.rs` : « Autorisations du site » dans le menu ⋯ : douze lignes, interrupteur par ligne, origine en
    titre ; « Réinitialiser ».
- [ ] **Step 1 : tests rouges** : `site_grant_human_only` ; `grant_applied_to_live_tabs` (faux Chrome :
  `Browser.setPermission granted` pour l'origine) ; `unknown_permission_refused` ; `site_grants_menu`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 site_grant grant_applied
  unknown_permission site_grants_menu` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « navigateur : autorisations de site ».

### Task 13 : routage des liens, panneau Ports, terminal flottant, noms d'hôte, réglages « Navigateur »

**Files :** Create `crates/nyris-app/src/browser/links.rs`, `crates/nyris-app/src/settings_window/browser.rs` ; Modify
`crates/nyris-app/src/{terminal/*,markdown/mod.rs,editor/*,chat/*}` (points d'ouverture d'un lien, un appel chacun),
`ports_panel.rs` (J5e), `floating.rs`, `settings_window/mod.rs`, `crates/nyris-daemon/src/browser/access.rs` ; Test :
`#[cfg(test)]` de `links.rs`, `ports_panel.rs`, `floating.rs`.

**Interfaces :**
- Consumes : `open_browser_tab` (tâche 2), `PortService::ports_of`, `url_of` (J5e), `BrowserSettings` (J12a).
- Produces :
  - `links.rs` (en-tête : Orca `src/main/browser/`) : `pub(crate) enum Dest { Nyris, System }` ; `pub(crate) fn
    route(url: &Url, setting: &str, invert: bool, workspace_hosts: &[String]) -> Dest` (pur : `local-in-nyris` → boucle
    locale et `<espace>.localhost` dans Nyris, le reste au système ; `nyris` ; `system` ; ⇧⌘-clic / Maj+Ctrl-clic
    inverse) ; `pub(crate) fn place(url, workspace, profile, open, focused, recent, origin_leaf) -> Placement` (pur,
    règle d'Orca : même URL déjà ouverte dans l'espace et le profil → l'activer ; sinon panneau navigateur visible (focus
    puis le plus récent) ; sinon split à côté du panneau d'origine ; réglage « Ouvrir comme split | onglet ») ;
    `pub(crate) fn open_link(url, origin_leaf, modifiers, window, cx)` appelé par le terminal (J2c1, l. 101, 703), le
    Markdown (J9d), l'éditeur (J9) et le chat (J7) ;
  - panneau Ports : « Ouvrir dans le navigateur » → `http://localhost:<port>` (ou `http://<espace>.localhost:<port>`
    si l'option est vraie) dans Nyris (l. 156) ;
  - noms d'hôte par espace (l. 157) : `pub(crate) fn workspace_host(name: &str) -> String` (pur : minuscules, `[a-z0-9-]`,
    63 caractères) ; le démon (`access.rs`) traite `<espace>.localhost` comme la boucle locale de cet espace ;
  - terminal flottant (l. 704) : un lien ou ⌘T dans le flottant ajoute une feuille `browser` en split dans la
    disposition `floating` ;
  - volet Réglages « Navigateur » (l. 793) : liens (`open_links`, split ou onglet), moteur de recherche, Memory Saver
    (heures, 0 = coupé), noms d'hôte par espace, chemin de Chromium (geste humain : `BrowserSettingsSet` depuis l'app),
    profils (liste, créer, renommer, règle `agent_access` par `BrowserProfileSetAccess`, supprimer), profil par défaut
    du projet (`ProjectSettings.browser_profile_id`).
- [ ] **Step 1 : tests rouges** : `route_cases` (localhost → Nyris ; `github.com` → système ; inversé ; `nyris` et
  `system`) ; `place_prefers_existing` ; `workspace_host_sanitized` (`Mon Espace_2` → `mon-espace-2`) ;
  `ports_open_in_nyris` ; `floating_link_splits` ; `settings_browser_pane` (chaque réglage écrit sa valeur).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 route_cases place_prefers
  workspace_host ports_open floating_link settings_browser` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « app : routage des liens, Ports, flottant,
  réglages du navigateur ».

### Task 14 : cartes d'accord de J12, page « Mise en place », bandeau « Les agents lisent ce profil »

**Files :** Create `crates/nyris-app/src/{approval_cards.rs,setup_guide.rs}` ; Modify `crates/nyris-app/src/{rail.rs,
daemon_link.rs,shell.rs,browser/bar.rs}` ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `ApprovalCardList`, `ApprovalCardsChanged`, `ApprovalCardAnswer` (J12a T8), gabarit de `chat/cards.rs`
  (J7b), `RailItem` (J8c), `BrowserSettingsGet.engine`.
- Produces :
  - `approval_cards.rs` : pile de cartes en bas à droite de la fenêtre (au-dessus des toasts), une par
    `ApprovalCard` : demandeur, sujet, portée, détail ; boutons selon `choices` (« Une fois », « Toujours »,
    « Refuser ») ; **jamais de focus pris** (aucun `focus()` à l'ouverture) ; boutons inactifs pendant 1 s
    d'affichage (horloge de l'app) ; « Toujours » ne répond qu'au clic (aucune action clavier liée) ; Tab l'atteint et
    Espace sur « Une fois » ou « Refuser » répond ; annonce `LiveRegion` ; `pub(crate) fn card_text(card:
    &v1::ApprovalCard) -> (String, String)` (titre et corps par `kind` : `browser_profile` « Claude (api-fix) veut
    utiliser le profil Travail », `browser_port` « … veut ouvrir localhost:8080 » ; les `kind` de J12c, J12f, J12i,
    J12k s'y ajoutent dans leur plan) ;
  - `setup_guide.rs` : page « Mise en place » (`RailItem::Setup`, icône Lucide `list-checks`) ; `pub(crate) struct
    SetupLine { id: &'static str, label: String, ok: bool, detail: String, command: Option<String> }` ; `pub(crate) fn
    lines(state: &SetupState) -> Vec<SetupLine>` (J12b : ligne « Navigateur Chromium » : chemin, produit, version ;
    `browser_missing` → « Installez Chrome : https://www.google.com/chrome/ » et `brew install --cask google-chrome`
    sous macOS ; `browser_too_old` → version lue) ; relue à l'ouverture et toutes les 2 s tant que visible ; bouton
    « Copier » ; aucune installation lancée ; le bandeau d'erreur `browser_missing` d'une feuille y mène ;
  - bandeau de la feuille sur un profil `allow` : « Les agents lisent ce profil » (lien vers les réglages du profil).
- [ ] **Step 1 : tests rouges** : `card_never_takes_focus` (terminal focalisé, carte arrivée → focus inchangé ;
  Entrée → rien) ; `card_armed_after_1s` (`advance_clock` 999 ms → clic sans effet ; 1 000 ms → réponse) ;
  `always_click_only` (Espace sur « Toujours » → rien ; clic → `ALWAYS`) ; `card_text_kinds` ;
  `setup_browser_line_states` (trouvé, absent, trop ancien) ; `setup_refresh_2s` ; `agents_read_banner`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 card_ always_click setup_ agents_read`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « app : cartes d'accord, page Mise en place ».

### Task 15 : raccourcis du §5.25, accessibilité, bout en bout, `features.md`

**Files :** Modify `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,menus.rs,browser/leaf.rs}`,
`crates/nyris-app/tests/` (test de bout en bout de l'app), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`keymap/defaults.rs`, `commands.rs`, `leaf.rs`.

**Interfaces :**
- Consumes : tout ce qui précède, contrôle de conflits de J1.
- Produces :
  - contexte `Browser` (feuille `browser` focalisée) et accords du §5.25 : `cmd-shift-l`/`alt-d` (adresse), `cmd-t`/
    `ctrl-shift-t` (nouvel onglet navigateur), `cmd-shift-t`/`alt-shift-t` (rouvrir), `cmd-left`/`cmd-right` hors champ
    et `alt-left`/`alt-right` (précédent, suivant ; dans un champ, ⌘← va à la page d'après `editable_focus`),
    `cmd-r`/`cmd-shift-r` et `f5`/`shift-f5`, `cmd-f`/`ctrl-f`, `cmd-=` `cmd--` `cmd-0` et `ctrl-…` (zoom de la page),
    `cmd-alt-i`/`f12` (outils) ; global : `cmd-alt-b`/`ctrl-alt-b` (nouvel onglet navigateur en split à droite) ; ⌘A,
    ⌘C, ⌘X, ⌘Z, ⌘⇧Z à la page ; palette : « Nouvel onglet navigateur », « Rouvrir l'onglet navigateur fermé »,
    « Ouvrir dans une fenêtre Chrome » ;
  - accessibilité (§5.28) : la feuille expose à AccessKit le titre, l'URL et un résumé (titres et liens de la page,
    relevés par `Accessibility.getFullAXTree` filtré à `heading` et `link`, 200 au plus, à chaque navigation, champ
    `summary` du `BrowserPageState` : `string summary = 12;` ajouté au message de la tâche 1) ; barre, cartes et page
    « Mise en place » au clavier, libellés, focus visible ;
  - bout en bout (`live-engines` en CI) : `browser_leaf_end_to_end` (page du test ouverte, image reçue, clic sur un
    bouton qui change le titre, texte AZERTY tapé dans un champ puis relu par `browser_tools_query { evaluate }`) ;
  - notices (Orca : barre, nouvel onglet, étagère, routage des liens, préréglages, page de mise en place) ;
    `features.md` (table ci-dessous).
- [ ] **Step 1 : tests rouges** : `browser_context_keys` (⌘K, ⌘W restent à Nyris dans une feuille `browser`) ;
  `zoom_targets_page` (⌘= → `BrowserZoomSet`, zoom de l'interface inchangé) ; `cmd_left_by_focus` ;
  `no_conflicts_both_forms` (chaque accord de la table sous `cmd-` et `ctrl-` contre `defaults.rs`, et règle AltGr) ;
  `killswitch_chords_absent` (`ctrl-alt-cmd-k` et `ctrl-alt-shift-k` absents de `defaults.rs`) ; `a11y_summary`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 browser_context zoom_targets cmd_left
  no_conflicts killswitch_chords a11y_summary` → FAIL.
- [ ] **Step 3 :** implémenter ; notices ; `features.md`.
- [ ] **Step 4 :** suite complète une fois (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-chrome`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  clippy, clippy Windows du démon, `cargo fmt --all --check`, `./scripts/check-tcc-symbols.sh` sur les trois binaires).
- [ ] **Step 5 :** commit « J12b : raccourcis, accessibilité, bout en bout, features.md ».

## `docs/features.md` : lignes de J12b

| Ligne | Après J12b | Tâche |
|---|---|---|
| 101 lien du terminal | note « ouverture dans le navigateur de Nyris (J12b) » | 13 |
| 112 flottant | note « onglets navigateur en feuilles d'un split (J12b) » | 13 |
| 156 ports | note « Ouvrir dans le navigateur de Nyris (J12b) » | 13 |
| 157 noms d'hôte par espace | `[x]` « opt-in, `<espace>.localhost` (J12b) » | 13 |
| 173, 175 sorte browser | note « feuille `browser` dans les onglets et les splits (J12b) » | 2 |
| 181 omnibox | `[x]` « page Nouvel onglet : onglets, historique, URL, recherche ; aucune suggestion réseau (J12b) » | 6 |
| 703 lien du terminal | `[x]` | 13 |
| 704 flottant | `[x]` | 13 |
| 708 navigateur par espace | `[~]` → note « barre, zoom, outils, émulation (J12b) » ; `[x]` si J12c est fusionné | 3–10 |
| 709 profils | note « clés USB par la fenêtre détachée (J12b) » | 11 |
| 713 Web Store, panneau latéral | `[~]` « par la fenêtre détachée (J12b) ; `extension list|reload` : J12c » | 11 |
| 717 routage des liens | `[x]` | 13 |
| 723 guide de mise en place | `[~]` « page et ligne du navigateur (J12b) ; aperçu : J12e ; computer use : J12i, J12j ; émulateurs : J12k » | 14 |
| 793 réglages | note « volet Navigateur (J12b) » | 13 |

> **Amendement (pré-vol J12, C12)** : si J12c est fusionné avant, la tâche 15 branche `presence::human_input` dans le bras
> `browser_input` et dessine le curseur de l'agent depuis `BrowserAgentActivity` (événement 79), puis coche 715 `[x]`
> et 713 `[x]` ; si J12c vient après, il le fait (J12c T10).

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Curseur de l'agent, badge « Claude pilote », suspension 3 s sur saisie humaine (`browser_human_active`) | J12c T10 |
| Partie agent de `browser/input.rs` (`paste_text` = presse-papiers de l'onglet) | J12c T3 |
| Journal des agents dans le menu ⋯ | J12c T1 (contrat), T12 |
| Textes de cartes `computer_app`, `android_device`, `mcp_app_tool` ; lignes de la page « Mise en place » | J12f, J12i, J12k ; J12e, J12i, J12j, J12k |
| Mode `BrowserDesign` (touches A, G, D, Échap) sur la feuille | J12d T1 |

## Self-review

- **Couverture** : §5.5 → 2–11 ; §5.4 permissions, presse-papiers, téléchargements → 4, 8, 12 ; §5.6 sauf « navigateur
  par défaut » (J12e) → 13 ; §5.20 squelette → 14 ; §5.25 → 15 ; §5.28 → 15 ; §6 App : faux flux d'images (2, 3), saisie
  relayée (4), `<select>` natif et dialogue (7), étagère (8), carte et ses gestes (14), carte de détachement (11), zoom
  ⌘= (15), ⌘← (15) ; Review Focus : 5 lignes, chacune avec son test. §7 J12b : quinze tâches, une pour une.
- **Types** : `BrowserLeaf`, `FrameSlot`, `DecodeStats`, `open_browser_tab`, `Placement`, `open_link`, `SetupLine`,
  `card_text` repris par J12c (curseur), J12d (feuille), J12e (liens, Mise en place), J12f (cartes).
- **Numéros** : 394–415, 188–194, 73–74, champs 20 de `BrowserTab` ; `summary = 12` ajouté au message créé en tâche 1.
- **Proportion** : signatures, valeurs de la spec, tests ; listes fermées seulement.
