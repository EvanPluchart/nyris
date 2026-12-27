# J12e — Vue d'aperçu et visionneuses : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12e (12 tâches) part de J12a fusionné (J12b fusionné pour les liens et la page « Mise en place » ;
sinon les tâches 6 et 12 attendent sa fusion pour ces deux points), en parallèle de J12d. Table des numéros, règles du
coordinateur et portées : `2026-12-24-j12a-moteur-profils.md`.

**Goal :** Nyris affiche sans réseau, dans une vue web isolée, les fichiers HTML, Mermaid, PDF, audio, vidéo, HEIC,
EPUB et les carnets Jupyter d'un espace, exporte un HTML en PDF et peut devenir le navigateur par défaut (macOS, Linux).

**Architecture :**
- **Protocole** : capacité `preview.v1` (`CAP_PREVIEW`) ; `FileReadRange` dans la section `// J12e` de `files.proto` ;
  `PreviewOpen`, `PreviewExportPdf` dans la section `// J12e` de `browser.proto`.
- **App** : module neuf `crates/nyris-app/src/preview/` (`mod.rs`, `host.rs`, `host_macos.rs`, `host_windows.rs`,
  `linux.rs`, `scheme.rs`, `overlay.rs`, `keys.rs`, `route.rs`, `html.rs`, `mermaid.rs`, `epub.rs`,
  `notebook.rs`, `export.rs`, `default_browser.rs`) ; ressources `crates/nyris-app/assets/preview/` ; touche
  `view_slot.rs` (sorte `preview`), `open_file.rs` (J9a), `markdown/mod.rs` (J9d : « Aperçu Mermaid : J12 »),
  `diff/` (J5b), `setup_guide.rs` (J12b), `main.rs` (`on_open_urls`).
- **Démon** : `crates/nyris-daemon/src/preview.rs` (`FileReadRange`, moteur « Aperçu », export PDF) ; touche
  `browser/{launch.rs,mod.rs}`.
- Sorte d'onglet `preview` : `{"view": "preview", "path": <chemin>}` ou contenu en mémoire.

**Tech Stack :** crates neufs **nommés par la spec §3**, app seulement : `objc2-web-kit` 0.3.2 (macOS ; Zlib OR
Apache-2.0 OR MIT) ; `wry` et `webview2-com` 0.39.1 (Windows ; Apache-2.0 OR MIT et MIT) — version de `wry` arrêtée au
Step 0 de la tâche 2 : la dernière publiée qui tire `webview2-com` 0.39 (`cargo info wry`), écrite dans le rapport ;
aucune sous Linux. `objc2-core-services` 0.3.2 (déjà au lock, devient direct : Launch Services). Ressources livrées :
`mermaid` (MIT), `epub.js` (BSD-2-Clause), `JSZip` (pris sous MIT) et ce qu'ils embarquent, empreinte SHA-256 vérifiée
au build.

**Spec :** §5.9, §5.10 en entier ; §5.6 (navigateur par défaut) ; §5.20 (ligne « vue d'aperçu ») ; §5.28 ; §3
(ressources livrées) ; §6 (CSP, jeton, `preview_no_webrtc`, App : empilement, clavier) ; §7 « J12e » ; §8 l. 210, 514,
516, 521, 527, 530 ; écart J9 §5.2 (`FileRead` borné à 10 Mio).

**Sources :** aucune forme d'Orca reprise ici hors de la liste des types de fichiers (`src/main/media`, MIT,
créditée) ; `mermaid`, `epub.js`, `JSZip` livrés tels quels sous leur licence.

**Écart avec la spec §7 :** aucun. Précisions :
- Le moteur « Aperçu » (profil jetable, réseau coupé) est une API du démon (`PreviewEngine`, tâche 5) que reprennent
  l'export PDF (tâche 11), `nyris visual check` (J12f) et `nyris plugin shot` (J12g), sur les trois OS.
- Les ressources sont vendues une fois par `scripts/vendor-preview-assets.sh` (seul accès réseau de ce plan, au registre
  npm, par l'implémenteur) puis commitées avec `SHA256SUMS` ; les tests et le build ne touchent jamais le réseau.

## Bloc de numéros (table de J12a)

`Request` 436–441, `Response` 206–209, `Event` 85 ; champs ajoutés aux messages de J12a à J12d : 50–59 ; messages de J0
à J11 : 240–249 (aucun) ; messages neufs de `files.proto` : section `// J12e`, champs 1–19.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 436 | `file_read_range` | `SCOPE_READ` |
| `Request` 437–439 | `preview_open`, `preview_close`, `preview_export_pdf` ; 440–441 réserve | `SCOPE_LOCAL_ONLY` |
| `Response` 206–207 | `file_range`, `preview_opened` ; 208–209 réserve | — |
| `Event` 85 | réserve | — |

Champs ajoutés : `BrowserSettings.fallback_browser = 50` (`string`) et `BrowserSettingsSet.fallback_browser = 50`
(`optional string`) (J12a). `mutates()` : `preview_export_pdf`.

## Global Constraints

Celles de J12a valent toutes, plus :
- Hôte : « sous macOS, une `WKWebView` créée par `objc2-web-kit`, servie par un `WKURLSchemeHandler`, et posée par le
  `NativeView` de gpui 0.3.0 ; pas de `wry` sous macOS. Sous Windows, `wry` (`build_as_child` sur le `HWND` de la
  fenêtre). Sous Linux, un onglet du moteur Chrome ». « Une vue par feuille, 8 vivantes au plus par fenêtre », cachée
  quand l'onglet est caché, détruite après 10 min cachée.
- CSP, exacte, sur chaque réponse du schéma : `default-src 'none'; img-src 'self' data: blob:; media-src 'self' blob:;
  style-src 'self' 'unsafe-inline'; font-src 'self' data:; script-src 'self' 'unsafe-inline'` (scripts seulement pour
  les contenus qui en ont besoin), `connect-src 'none'`, `frame-src 'none'`, `form-action 'none'`, `base-uri 'none'`.
- Schéma : macOS `nyris-preview://<jeton>/<chemin>` ; Windows `https://nyris-preview.<…>/<jeton>/<chemin>` ; Linux
  `https://<jeton>.nyris-preview.invalid/` servi par `Fetch.fulfillRequest`. « une requête hors de la racine, un `..`,
  un autre jeton → 404 ». « **Jamais `file://`.** »
- « WebRTC et DNS coupés hors de la CSP » : WebView2 et le moteur « Aperçu » avec `--host-resolver-rules="MAP *
  ~NOTFOUND"`, un proxy mort et `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` ; sous macOS un
  `WKUserScript` au début du document, dans tous les cadres, retire `RTCPeerConnection`.
- Toute navigation autre que la première refusée ; lien `http(s)` rendu à Nyris (`links::open_link`, J12b) ; nouvelles
  fenêtres et téléchargements refusés ; stockage non persistant ; outils de développement de la vue coupés (sauf
  `nyris plugin dev`, J12g). Les visionneuses n'ont **aucun** canal vers Nyris.
- Clavier : sous macOS `reserve_action` ; sous Windows, tout accord avec Ctrl ou Alt hors de Ctrl+C, V, X, A, Z, F rendu
  à Nyris par `AcceleratorKeyPressed` ; Échap et F6 rendent toujours le focus à GPUI.
- `FileReadRange` : réponses de 4 Mio au plus par plage, garde de J9, sous `preview.v1` seulement (`files.v1` inchangé).
- `./scripts/check-tcc-symbols.sh` vert après `objc2-web-kit`.

## Review Focus

1. **Sortie réseau d'un contenu d'aperçu** : `<img src=https://…>`, `fetch`, `new RTCPeerConnection({iceServers})`,
   `<link rel=dns-prefetch>`, `<form action>`, `<meta http-equiv=refresh>` : rien ne sort, sur les trois OS. → tâche 4
   (`csp_exact_per_kind`, `navigation_refused`), tâche 12 (`preview_no_webrtc`).
2. **Évasion de la racine** : `../`, `%2e%2e/`, `%252e`, lien symbolique qui sort, autre jeton, jeton dans le chemin sous
   Windows. → tâche 4 (`scheme_token_root`).
3. **Raccourci de Nyris mangé par la page** : ⌘K, ⌘W, Ctrl-Tab avec le focus dans une vue ; Échap. → tâche 3
   (`keys_return_to_nyris`).
4. **Palette sous la vue (Windows)** : palette, menu, dialogue, toast, glisser sur une vue d'aperçu : vue cachée,
   image peinte. → tâche 3 (`overlay_hides_webview`).
5. **EPUB ou carnet piégé** : script dans un chapitre EPUB, sortie `text/html` d'un carnet qui appelle `fetch` ou
   `parent.postMessage` : épine sans scripts, sortie dans sa propre vue sans canal. → tâche 9 (`epub_spine_no_scripts`),
   tâche 10 (`notebook_html_isolated`).

---

### Task 1 : contrat `preview.v1`, `FileReadRange` (seule)

**Files :** Modify `proto/nyris/v1/{files.proto,browser.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Create `crates/nyris-daemon/src/preview.rs` ;
Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `FileRef`, `files::guard::{root_of, resolve}` (J9a), `FileWritten`.
- Produces :
  - `files.proto` `// J12e` : `FileReadRange { FileRef ref = 1; uint64 offset = 2; uint32 len = 3; }` ; `FileRange {
    bytes data = 1; uint64 total = 2; string mime = 3; }` ;
  - `browser.proto` `// J12e` : `PreviewRoot { oneof root { FileRef file = 1; bytes inline_html = 2; } string kind = 3;
    }` ; `PreviewOpen { PreviewRoot root = 1; uint32 width = 2; uint32 height = 3; float scale = 4; }` (Linux, export,
    J12f, J12g) ; `PreviewOpened { string tab_id = 1; string origin = 2; }` ; `PreviewClose { string tab_id = 1; }` ;
    `PreviewExportPdf { PreviewRoot root = 1; FileRef to = 2; }` (→ `FileWritten`) ;
  - champs `fallback_browser = 50` ; `CAP_PREVIEW = "preview.v1"` ; méthodes du client (`require(CAP_PREVIEW)`) ;
  - démon `preview.rs` : bras `file_read_range` (`len` ≤ 4 Mio, sinon ramené ; `offset` > taille → `invalid_argument` ;
    MIME par l'extension ; garde de J9 comme `FileRead`).
- [ ] **Step 0 :** 436–441, 206–209, 85, `= 50;` des deux messages de réglages libres.
- [ ] **Step 1 : tests rouges** : `range_reads_4mib_max` ; `range_outside_workspace_refused` ; `range_needs_preview_cap` ;
  `j12e_scopes` ; `preview_messages_roundtrip`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  range_ j12e_ preview_messages` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; clippy, clippy Windows. **Step 5 :** commit « protocole : preview.v1,
  lecture par plages ».

### Task 2 : hôte par OS — `WKWebView` dans le `NativeView`, `wry` sous Windows ; bornes, stationnement

**Files :** Create `crates/nyris-app/src/preview/{mod.rs,host.rs,host_macos.rs,host_windows.rs}` ; Modify
`crates/nyris-app/{Cargo.toml,src/view_slot.rs,src/tab_area.rs}` ; Test : `#[cfg(test)]` de `host.rs`, `host_macos.rs`.

**Interfaces :**
- Consumes : `NativeView::new(view, window, cx)` (gpui 0.3.0, `unsafe`, vue hors hiérarchie), `NativeView::for_test`,
  stationnement de J4.
- Produces :
  - `host.rs` : `pub(crate) struct PreviewSpec { root: Root, kind: Kind, scripts: bool, channel: bool }` ;
    `pub(crate) enum Root { File(v1::FileRef), Memory(Arc<[u8]>, &'static str /* mime */) }` ; `pub(crate) struct
    PreviewHost` (une par feuille) : `new(spec, window, cx)`, `set_bounds`, `hide`, `show`, `close` ; `pub(crate) struct
    HostPool` (par fenêtre : 8 vivantes au plus, la plus ancienne cachée détruite ; détruite après 10 min cachée) ;
  - `host_macos.rs` : `WKWebViewConfiguration` (stockage `nonPersistentDataStore`, `WKUserScript` de retrait de
    `RTCPeerConnection` au début du document dans tous les cadres, gestionnaire du schéma `nyris-preview`),
    `WKNavigationDelegate` (première navigation seule), `WKUIDelegate` (aucune fenêtre neuve), `isInspectable` faux ;
    la vue est posée par `NativeView::new` puis rendue comme élément ;
  - `host_windows.rs` : `wry::WebViewBuilder` (`with_incognito(true)`, `with_https_scheme(true)`,
    `with_custom_protocol("nyris-preview", …)`, `with_navigation_handler`, `with_new_window_req_handler` → refus,
    `with_download_started_handler` → refus, `with_devtools(false)`), `build_as_child` sur le `HWND` de la fenêtre ;
    arguments de WebView2 : `--host-resolver-rules="MAP * ~NOTFOUND" --proxy-server=127.0.0.1:9
    --force-webrtc-ip-handling-policy=disable_non_proxied_udp` (Step 4 vérifie que le schéma répond toujours) ;
  - `view_slot.rs` : sorte `preview` → `PreviewLeaf` (choix de la visionneuse par `route.rs`, tâche 8).
- [ ] **Step 0 :** `cargo info wry` → version ; licences de `objc2-web-kit`, `wry`, `webview2-com` par `cargo tree`.
- [ ] **Step 1 : tests rouges** : `pool_caps_eight` ; `hidden_destroyed_after_10min` (horloge simulée) ;
  `macos_config_non_persistent` (macOS : `websiteDataStore.isPersistent` faux, script de retrait présent) ;
  `parked_leaf_hides_view`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 pool_caps hidden_destroyed
  macos_config parked_leaf_hides` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS (Windows en CI) ; `./scripts/check-tcc-symbols.sh
  target/debug/nyris-app` vert ; clippy.
- [ ] **Step 5 :** commit « aperçu : WKWebView dans le NativeView, wry sous Windows ».

### Task 3 : empilement sous Windows ; clavier sur les deux OS

**Files :** Create `crates/nyris-app/src/preview/{overlay.rs,keys.rs}` ; Modify `crates/nyris-app/src/preview/
{host_macos.rs,host_windows.rs}`, `crates/nyris-app/src/{palette/*,menus.rs}` (signal « superposition ouverte ») ;
Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : palette, menus, dialogues, toasts, glisser, redimensionnement de split (J1, J4), `reserve_action`.
- Produces :
  - `overlay.rs` (Windows) : `pub(crate) fn overlaps(view: Bounds, overlays: &[Bounds]) -> bool` (pur) ; à chaque
    rendu, une superposition qui recoupe une vue → `CapturePreview` de WebView2 (PNG) puis vue cachée et image peinte
    par GPUI à sa place ; sans capture, fond neutre avec le titre ; superposition fermée → vue montrée ;
  - `keys.rs` : `pub(crate) const RESERVED: &[&str]` (actions de Nyris gardées : palette, fermer, onglet suivant,
    précédent, splits, barre latérale…) ; macOS : `reserve_action::<A>()` pour chacune ; Windows :
    `pub(crate) fn give_back(vk, ctrl, alt) -> bool` (pur : `true` pour tout accord Ctrl ou Alt hors de C, V, X, A, Z, F)
    branché sur `AcceleratorKeyPressed` (par `controller()` et `webview2-com` si `wry` ne l'expose pas) ; Échap et F6 →
    focus à GPUI.
- [ ] **Step 1 : tests rouges** : `overlaps_cases` ; `overlay_hides_webview` (Windows, CI : palette ouverte → vue
  cachée et image peinte ; fermée → vue montrée) ; `palette_over_native_view` (macOS : la palette se peint au-dessus) ;
  `give_back_cases` (Ctrl+K vrai, Ctrl+C faux, Alt+D vrai) ; `keys_return_to_nyris` (⌘K, ⌘W, Ctrl-Tab avec le focus
  dans la vue ; Échap rend le focus).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 overlaps_ overlay_hides palette_over
  give_back keys_return` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS (CI macOS et Windows). **Step 5 :** commit « aperçu :
  superpositions sous Windows, clavier rendu à Nyris ».

### Task 4 : schéma de l'aperçu, racines, plages, CSP, réseau coupé, navigation refusée

**Files :** Create `crates/nyris-runtime/src/preview_scheme.rs` (fonctions pures partagées par l'app et le démon),
`crates/nyris-app/src/preview/scheme.rs` (service) ; Modify `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-app/src/preview/{host_macos.rs,host_windows.rs}` ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `FileRead { raw }` (J9a, 10 Mio), `FileReadRange` (tâche 1).
- Produces :
  - `preview_scheme.rs` : `pub fn csp(scripts: bool) -> String` (pur : chaîne de la spec ; `scripts` faux → `script-src
    'none'`) ;
  - `preview_scheme.rs` (suite) : `pub struct Token([u8; 16])` (aléatoire, `rand` déjà au lock) ; `pub fn resolve(os:
    Os, url: &str, known: &dyn Fn(&Token) -> bool) -> Result<(Token, String /* chemin relatif */), NotFound>` (pur : jeton en hôte sous macOS et Linux, en premier segment sous Windows ; décodage `%`
    une seule fois puis refus de `..`, `.` et des séparateurs inverses ; chemin relatif à la racine) ; app `scheme.rs` : `Roots` (jeton → racine) et `pub(crate) async fn serve(…) ->
    Response` (`FileRead` ou, pour `Range:`, `FileReadRange` → `206` avec `Content-Range` ; contenu en
    mémoire ; en-têtes : CSP, `X-Content-Type-Options: nosniff`, `Cache-Control: no-store`) ;
  - navigation : première navigation permise, toute autre refusée ; clic sur un lien `http(s)` → `open_link` (J12b) ;
    `about:blank` des sous-cadres refusé par `frame-src 'none'`.
- [ ] **Step 1 : tests rouges** : `csp_exact_per_kind` ; `scheme_token_root` (`..`, `%2e%2e`, `%252e%252e` (un seul
  décodage : reste le nom littéral `%2e%2e`, introuvable → 404), autre jeton, jeton dans
  le chemin sous Windows, lien symbolique qui sort → 404) ; `range_206_headers` ; `navigation_refused` ;
  `link_routed_to_nyris`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 csp_exact scheme_token range_206
  navigation_refused link_routed` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : schéma à jeton, CSP, plages ».

### Task 5 : Linux — aperçu par le moteur Chrome, profil « Aperçu » (et `PreviewEngine` pour tous)

**Files :** Create `crates/nyris-app/src/preview/linux.rs` ; Modify `crates/nyris-daemon/src/{preview.rs,browser/
launch.rs,browser/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `preview.rs`, `crates/nyris-daemon/tests/browser.rs`.

**Interfaces :**
- Consumes : `Engines`, `launch::args`, `Cdp`, `Screencast::subscribe` (J12a), `BrowserView` (J12b),
  `preview_scheme::{resolve, csp}` (tâche 4, une seule copie pour l'app et le démon).
- Produces :
  - démon `preview.rs` : `pub(crate) struct PreviewEngine` : moteur du profil interne `preview` (absent de
    `browser_profiles`), lancé par une entrée interne de `Engines` qui prend un dossier explicite
    (`Engines::get_at(id, dir, extra_args)`, le dossier ne dérive pas de `browser/profiles/<id>`) ; ses onglets vivent
    **en mémoire seulement** (jamais écrits par `Db::tab_*` : `browser_tabs.profile_id` a une clé étrangère vers
    `browser_profiles`) ; dossier `<NYRIS_HOME>/browser/preview-profile` vidé à chaque lancement, arguments de J12a plus
    `--host-resolver-rules="MAP * ~NOTFOUND"`, `--proxy-server=127.0.0.1:9`,
    `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` ; `open(root) -> tab_id` (cible neuve,
    `Network.emulateNetworkConditions { offline: true }`, entrée `access_patterns = [{ urlPattern: "*" }]` de
    `TabCdpState` (J12a T7) et répartiteur en mode « Aperçu » : seul
    `https://<jeton>.nyris-preview.invalid/` est servi par `Fetch.fulfillRequest` avec la CSP, tout le reste
    `Fetch.failRequest`) ; `close` ; bras `preview_open`, `preview_close` ; les onglets du moteur « Aperçu »
    n'apparaissent dans aucune `BrowserTabList` ;
  - **Amendement (pré-vol J12, C14)** : `Screencast::subscribe` et le bras `browser_view` résolvent l'onglet par une seule
    recherche qui couvre `Tabs` et le moteur « Aperçu » (`PreviewEngine::tab`), sans `Tabs::ensure_live` pour un onglet
    d'aperçu. Test ajouté : `preview_tab_viewable`.
  - app `linux.rs` : la feuille d'aperçu sous Linux est une `BrowserLeaf` (J12b) sur le `tab_id` rendu, sans barre ;
    audio et vidéo : « Ouvrir avec le système » proposé (pas de son par la diffusion).
- [ ] **Step 1 : tests rouges** : `preview_engine_flags` (faux Chrome : drapeaux présents) ; `only_scheme_served`
  (faux Chrome : `Fetch.requestPaused` vers `https://exemple.com` → `failRequest`) ; `preview_tabs_hidden_from_lists` ;
  `preview_profile_wiped`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime --
  --test-threads=3 preview_engine only_scheme preview_tabs preview_profile` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : moteur Chrome Aperçu (Linux,
  export, vérifications) ».

### Task 6 : HTML, conversion en onglet navigateur, aperçu HTML du diff

**Files :** Create `crates/nyris-app/src/preview/html.rs` ; Modify `crates/nyris-app/src/{diff/*,open_file.rs}` ;
Test : `#[cfg(test)]` de `html.rs`, `diff/`.

**Interfaces :**
- Consumes : `PreviewHost` (tâches 2–5), `open_browser_tab` (J12b), contenu d'un blob du diff (J5b).
- Produces : visionneuse HTML (`.html`, `.htm`) : racine = dossier du fichier, scripts permis, barre avec le chemin ;
  une URL tapée dans la barre → `open_browser_tab` à la place de la feuille ; « Ouvrir dans le navigateur » →
  `file:` (règle de J12a T8) ; diff : côté « après » d'un fichier HTML → bouton « Aperçu HTML » qui ouvre la
  visionneuse sur le contenu du blob (racine en mémoire, ressources relatives absentes : 404).
- [ ] **Step 1 : tests rouges** : `html_root_is_parent_dir` ; `url_in_bar_converts` ; `diff_html_preview_memory_root`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 html_root url_in_bar diff_html` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : HTML et aperçu HTML du diff ».

### Task 7 : Mermaid (fichiers et blocs Markdown)

**Files :** Create `crates/nyris-app/src/preview/mermaid.rs`, `scripts/vendor-preview-assets.sh`,
`crates/nyris-app/assets/preview/{package.json,package-lock.json,SHA256SUMS,mermaid.html}` ; Create `crates/nyris-app/build.rs` ; Modify `crates/nyris-app/src/markdown/mod.rs` ; Test : `#[cfg(test)]` de `mermaid.rs`, `build.rs`.

**Interfaces :**
- Consumes : bloc ` ```mermaid ` de J9d (légende « Aperçu Mermaid : J12 »), jetons de thème de J1.
- Produces :
  - `scripts/vendor-preview-assets.sh` : `npm ci` dans un dossier temporaire depuis `package.json` et
    `package-lock.json` verrouillés (`mermaid`, `epub.js`, `jszip`), copie des fichiers de distribution vers
    `assets/preview/`, écrit `SHA256SUMS` et `assets/preview/LICENSES.txt` (licence de chaque paquet embarqué, lue dans
    `node_modules/*/package.json`, pas de mémoire ; `@mermaid-js/*` compris : un paquet qui n'est pas MIT ou compatible
    — `diagram-zenuml` à vérifier — est retiré du paquet livré et la tâche le dit) ;
  - `build.rs` : vérifie chaque empreinte de `SHA256SUMS` (échec du build sinon) ;
  - `mermaid.rs` : visionneuse des `.mmd`, `.mermaid` ; bloc Markdown → vue d'aperçu insérée dans le bloc, contenu en
    mémoire (page `mermaid.html` + source en `<script type="text/plain">`), hauteur mesurée par le contenu
    (`ResizeObserver` → titre de document lu par l'hôte, aucun canal), thème clair ou sombre de Nyris ;
    `pub(crate) fn page(source: &str, dark: bool) -> String` (pur, source échappée).
- [ ] **Step 1 : tests rouges** : `checksums_verified` (octet changé → erreur) ; `page_escapes_source` (`</script>`
  dans la source neutralisé) ; `markdown_block_uses_preview` (la légende « Aperçu Mermaid : J12 » a disparu).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 checksums_verified page_escapes
  markdown_block_uses` → FAIL.
- [ ] **Step 3 :** lancer le script une fois (réseau : registre npm), commiter les fichiers ; implémenter.
- [ ] **Step 4 :** → PASS. **Step 5 :** commit « aperçu : Mermaid livré, blocs Markdown rendus ».

### Task 8 : PDF, audio, vidéo, HEIC par routage MIME

**Files :** Create `crates/nyris-app/src/preview/route.rs` ; Modify `crates/nyris-app/src/{open_file.rs,view_slot.rs}` ;
Test : `#[cfg(test)]` de `route.rs`.

**Interfaces :**
- Consumes : `PreviewHost`, `FileReadRange`.
- Produces : `pub(crate) enum Viewer { Html, Mermaid, Native(&'static str /* mime */), Epub, Notebook, Unsupported(&'static
  str) }` ; `pub(crate) fn route(path: &Path, os: Os) -> Option<Viewer>` (pur : `.pdf` → `application/pdf` ; `.mp3`,
  `.m4a`, `.wav`, `.ogg`, `.flac` ; `.mp4`, `.mov`, `.webm` ; `.heic` → `Native` sous macOS, sinon `Unsupported("HEIC :
  aperçu sous macOS seulement")` ; `.epub` ; `.ipynb`) ; `Native` : la vue charge le fichier par le schéma, rendu par
  le moteur (barre de page, recherche et zoom de WebKit et WebView2 ; visionneuse de Chrome sous Linux) ; audio et vidéo
  par plages (`Range:`) ; « Ouvrir avec le système » sur chaque visionneuse.
- [ ] **Step 1 : tests rouges** : `route_by_extension` (trois OS) ; `media_uses_ranges` (une vidéo de 30 Mio n'appelle
  jamais `FileRead`) ; `heic_unsupported_off_macos`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 route_by media_uses heic_unsupported`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : PDF, audio, vidéo, HEIC ».

### Task 9 : EPUB

**Files :** Create `crates/nyris-app/src/preview/epub.rs`, `crates/nyris-app/assets/preview/epub.html` ; Test :
`#[cfg(test)]` de `epub.rs`.

**Interfaces :**
- Consumes : `epub.js`, `JSZip` (tâche 7), schéma.
- Produces : visionneuse EPUB : `epub.html` (scripts de la visionneuse seulement) charge le livre par le schéma ; mode
  paginé ou défilé ; table des matières ; **épine rendue dans un cadre `sandbox` sans `allow-scripts`** (option de
  `epub.js`) ; CSP de la page avec `frame-src 'self'` pour ce seul cadre (`csp_epub()` dans `nyris-runtime/src/preview_scheme.rs`).
- [ ] **Step 1 : tests rouges** : `epub_spine_no_scripts` (chapitre de test avec `<script>` qui change le titre → titre
  inchangé) ; `epub_csp_frame_self_only`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 epub_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : EPUB ».

### Task 10 : carnets Jupyter en lecture

**Files :** Create `crates/nyris-app/src/preview/notebook.rs` ; Test : `#[cfg(test)]` de `notebook.rs`, fixtures
`crates/nyris-app/tests/fixtures/notebooks/*.ipynb`.

**Interfaces :**
- Consumes : `FileRead`, aperçu Markdown de J9d, coloration tree-sitter Python de J9, `nyris_term` ou l'analyseur ANSI
  de J2 pour les erreurs.
- Produces : `pub(crate) struct Notebook { cells: Vec<Cell> }` ; `pub(crate) fn parse(json: &[u8]) -> Result<Notebook,
  String>` (pur, nbformat 4 : `source` en chaîne ou liste, sorties `stream`, `execute_result`, `display_data`, `error`)
  ; rendu : Markdown par J9d, code coloré, sorties `text/plain`, flux, erreurs (ANSI colorées), `image/png`,
  `image/jpeg` (base64), `image/svg+xml` (en image) peintes par GPUI ; `text/html` et `application/javascript` et
  widgets → une vue d'aperçu par sortie, contenu en mémoire, sans réseau ni canal ; « Exécuter » absent (J14).
- [ ] **Step 1 : tests rouges** : `parse_v4_multi_outputs` ; `ansi_error_colored` ; `notebook_html_isolated` (sortie
  `text/html` avec `fetch` et `parent.postMessage` → vue sans canal, CSP `connect-src 'none'`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 parse_v4 ansi_error notebook_html`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : carnets Jupyter en lecture ».

### Task 11 : export HTML → PDF ; Nyris navigateur par défaut (macOS, Linux)

**Files :** Create `crates/nyris-app/src/preview/{export.rs,default_browser.rs}` ; Modify
`crates/nyris-daemon/src/preview.rs`, `scripts/macos-dev-app.sh` (J6c : `CFBundleURLTypes` `http`/`https`,
`CFBundleDocumentTypes` `public.html`), `crates/nyris-app/src/main.rs` (`on_open_urls`) ; Test : `#[cfg(test)]` des
mêmes.

**Interfaces :**
- Consumes : `PreviewEngine` (tâche 5), `FileWrite` (J9a), `links::route` (J12b), `objc2-core-services` (Launch
  Services ; fonctions vérifiées au Step 0, sinon bloc `extern` de trois fonctions).
- Produces :
  - démon : bras `preview_export_pdf` (onglet « Aperçu », chargement complet, `Page.printToPDF` en flux par `IO.read`,
    écrit par la garde de J9) ; app `export.rs` : « Exporter en PDF » sur un aperçu HTML ou Markdown (Markdown rendu
    en HTML par J9d) → fichier à côté ou sélecteur d'enregistrement ;
  - `default_browser.rs` : macOS : « Faire de Nyris le navigateur par défaut » note le gestionnaire actuel
    (`LSCopyDefaultHandlerForURLScheme("http")`) dans `browser.fallback_browser` puis
    `LSSetDefaultHandlerForURLScheme` pour `http` et `https` (le système demande confirmation) ; Linux : fichier
    `~/.local/share/applications/nyris.desktop`, ancien navigateur par `xdg-settings get default-web-browser`, puis
    `xdg-settings set default-web-browser nyris.desktop` ; URL reçue (`on_open_urls`) → `links::route` : locale → Nyris,
    sinon le navigateur de repli (`open -b <id>` sous macOS, `gtk-launch <fichier.desktop>` sous Linux) ; fichier
    `.html` reçu → visionneuse HTML ; Windows : entrée absente (J14).
- [ ] **Step 1 : tests rouges** : `export_pdf_streams` (faux Chrome : `printToPDF` puis `IO.read`) ;
  `export_writes_through_guard` ; `incoming_url_routing` (`http://localhost:3000` → Nyris ; `https://github.com` →
  repli) ; `fallback_recorded_before_switch` ; `info_plist_declares_http`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 export_ incoming_url fallback_recorded info_plist` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « aperçu : export PDF, navigateur par
  défaut ».

### Task 12 : accessibilité, bout en bout, notices, page « Mise en place », `features.md`

**Files :** Modify `crates/nyris-app/src/{setup_guide.rs,preview/*}`, `crates/nyris-daemon/tests/browser.rs`,
`THIRD_PARTY_NOTICES.md`, `LICENSES/`, `docs/features.md`.

- Produces :
  - ligne « Vue d'aperçu » de la page « Mise en place » (macOS : toujours ; Windows : WebView2 présent, lu par
    `webview2-com` `GetAvailableCoreWebView2BrowserVersionString`, sinon lien d'installation ; Linux : moteur Chromium
    de J12a) ;
  - accessibilité : vue native lue par le lecteur d'écran (WebKit, WebView2) ; barre de la visionneuse au clavier ;
  - `preview_no_webrtc` (macOS en CI : `typeof RTCPeerConnection` = `undefined` ; Windows en CI et moteur « Aperçu »
    sous `live-engines` : une page qui crée une `RTCPeerConnection` avec un serveur STUN du test et fait un `fetch` →
    aucune connexion reçue par le serveur du test, résolution DNS en échec) ;
  - notices : `mermaid` et chaque paquet embarqué de `LICENSES.txt`, `epub.js` (BSD-2-Clause), `JSZip` (MIT),
    `dompurify` (pris sous Apache-2.0), `localforage`, `pako`, `lodash`, `core-js`, `@xmldom/xmldom` ; textes de licence
    dans `LICENSES/` ;
  - `features.md`.
- [ ] **Step 1 :** tests rouges (`setup_preview_line`, `preview_no_webrtc`) ; **Step 2 :** implémenter, notices,
  `features.md` ; **Step 3 :** suite complète une fois (commandes de J12a T13, plus `./scripts/check-tcc-symbols.sh`) ;
  **Step 4 :** commit « J12e : accessibilité, bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12e

| Ligne | Après J12e | Tâche |
|---|---|---|
| 514 visionneuses | `[x]` « HTML, Mermaid, PDF, images, HEIC (macOS), audio, vidéo (J12e) » | 6–8 |
| 530 EPUB, audio, vidéo, HTML | `[x]` | 6, 8, 9 |
| 516 carnets Jupyter | `[~]` « affichage (J12e) ; noyaux et environnements Python : J14 » | 10 |
| 521 export HTML → PDF | `[x]` | 11 |
| 527 navigateur par défaut | `[~]` « macOS, Linux (J12e) ; Windows : J14 » | 11 |
| 210 aperçu HTML du diff | note « aperçu HTML (J12e) » | 6 |
| 723 guide | note « ligne de la vue d'aperçu (J12e) » | 12 |

## Self-review

- **Couverture** : §5.9 → 2–5 ; §5.10 → 6–11 ; §5.6 navigateur par défaut → 11 ; §5.20 ligne → 12 ; §6 : CSP, jeton,
  `preview_no_webrtc`, empilement et clavier → 3, 4, 12. §7 J12e : douze tâches.
- **Types** : `PreviewHost`, `Root`, `PreviewSpec { channel }` (J12f, J12g ouvrent le canal), `PreviewEngine::open`
  (J12f `visual check`, J12g `shot`), `preview_scheme::{resolve, csp}` partagés app et démon.
- **Numéros** : 436–439, 206–207, champs 50.
- **Proportion** : signatures, valeurs exactes de la spec (CSP, drapeaux), tests.
