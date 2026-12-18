# J1a — Fondations UI : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal :** `nyris-app` s'ouvre dans le thème Atelier (clair ou sombre selon le système), affiche la coquille de
l'app (barre de titre, barre de gauche, zone principale, barre d'état) et l'état du démon en direct.

**Architecture :** un nouveau crate `nyris-ui` porte thèmes (JSON au format gpui-kit), polices, assets, jetons
Nyris et `init`. `nyris-runtime` apprend à attendre la fermeture d'une connexion. `nyris-app` remplace la vue
d'état de J0 par la coquille, sous `Root` de gpui-kit.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui_platform `=0.3.0`, gpui-kit `1.0.0`, tokio, serde/serde_json.

**Spec :** `docs/superpowers/specs/2026-12-18-j1-design.md` (§3, §5.1–5.4, §5.6, §5.7). API gpui-kit relevées,
avec chemins dans les sources : `docs/design/gpui-kit-notes.md` (à lire avant toute tâche UI).

## Global Constraints

- `gpui-kit = "1.0.0"` ajouté aux `[workspace.dependencies]`, features par défaut ; **jamais** la feature `gpui-fast`. `gpui` et `gpui_platform` restent `=0.3.0`.
- Licences permissives seulement. Nouvelles licences à documenter dans `THIRD_PARTY_NOTICES.md` (+ texte dans `LICENSES/`) : Lucide ISC (MIT pour les icônes issues de Feather), Geist et JetBrains Mono OFL-1.1, `xxhash-rust` BSL-1.0.
- Aucun code du crate `settings` de Zed (GPL-3.0).
- Chaque fenêtre a `Root` de gpui-kit pour racine (`gpui_kit::open_window` ou `Root::new`).
- Couleurs uniquement dans les `ThemeConfig` d'`atelier.json` ; jamais par `Theme::update` (effacées à chaque bascule de mode). Jetons hors des 140 couleurs gpui-kit : `NyrisTokens`.
- `Keystroke::parse` / `KeyBinding::new` seulement sur des chaînes littérales du code.
- Builds et tests : `nice -n 10 cargo … -j 3` ; tests `--workspace` avec au plus 3 threads (`-- --test-threads=3`). Vérifier `uptime` avant un build complet (11 cœurs).
- Pas de processus laissé derrière soi (`nyris-app`, `nyris-daemon` lancés pour un test : arrêtés par PID).
- CI : `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` doivent passer.
- Interface et messages en français. Commits signés par la config locale du dépôt (ne pas la changer).

## Review Focus

1. Système passé de clair à sombre pendant que l'app tourne, réglage « system » → l'app bascule ; réglage « dark » → elle reste sombre (Task 3, `mode_for`).
2. `settings.json` invalide ou avec des clés inconnues → l'app démarre avec les défauts et ne détruit jamais le fichier de l'utilisateur (Task 4).
3. Démon tué brutalement (pas d'arrêt propre) → la barre d'état passe en « Démon arrêté » (Task 1, test EOF ; Task 5, `DaemonState`).
4. Thème utilisateur invalide dans `themes/` → l'app démarre quand même, en Atelier (Task 3).
5. Lancement avec le système en sombre → pas de première image en clair : le thème est appliqué avant l'ouverture de la fenêtre (Task 3, test `init`).

---

### Task 1 : `nyris-runtime` — fermeture de connexion, chemins utilisateur, binaire absolu

**Files :**
- Modify : `crates/nyris-runtime/src/client.rs` (`Connection`, `daemon_binary`)
- Modify : `crates/nyris-runtime/src/paths.rs`
- Test : `crates/nyris-daemon/tests/client.rs`, `crates/nyris-runtime/tests/paths.rs`, `crates/nyris-runtime/tests/resolve_env.rs`

**Interfaces :**
- Produces :
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum ClosedReason { ShuttingDown, Eof, Error(String) }` (exporté par `nyris_runtime::client`)
  - `impl Connection { pub async fn closed(&mut self) -> ClosedReason }` : lit les trames ; `Event::ShuttingDown` → `ShuttingDown` ; fin de flux → `Eof` ; erreur d'E/S ou de décodage → `Error(message)`. Les autres trames sont ignorées. Annulable (drop du futur).
  - `impl Paths { pub fn settings_path(&self) -> PathBuf; pub fn keybindings_path(&self) -> PathBuf; pub fn themes_dir(&self) -> PathBuf }` → `data_dir/settings.json`, `data_dir/keybindings.json`, `data_dir/themes`.
  - `daemon_binary()` : une valeur relative de `NYRIS_DAEMON_BIN` est rendue absolue avec `std::path::absolute` (dette J0).

- [ ] **Step 1 : tests qui échouent**
  - `closed_reports_shutting_down` (tokio) : `ensure_daemon` sur un `NYRIS_HOME` temporaire (helpers existants de `tests/client.rs`), connexion A après `status()`, connexion B → `shutdown()` ; `timeout(5 s, A.closed())` vaut `ClosedReason::ShuttingDown`.
  - `closed_reports_eof_when_daemon_killed` (`#[cfg(unix)]`) : PID lu dans `status()`, `libc::kill(pid, SIGKILL)` ; `timeout(5 s, A.closed())` vaut `ClosedReason::Eof`.
  - `user_file_paths` (tests/paths.rs) : `Paths::from_home(tmp)` → `settings_path() == tmp/settings.json`, `keybindings_path() == tmp/keybindings.json`, `themes_dir() == tmp/themes` (chemins absolus).
  - `relative_daemon_bin_is_made_absolute` (tests/resolve_env.rs, même style que les tests d'env existants) : `NYRIS_DAEMON_BIN=bin/nyris-daemon` → `daemon_binary().is_absolute()` et se termine par `bin/nyris-daemon`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test client -p nyris-runtime` → échecs attendus (symboles absents).
- [ ] **Step 3 :** implémenter les interfaces ci-dessus.
- [ ] **Step 4 :** relancer → tout passe ; aucun `nyris-daemon` restant (`pgrep -fl nyris-daemon` filtré sur les dossiers temporaires du test).
- [ ] **Step 5 :** commit `runtime : attente de fermeture, chemins utilisateur, NYRIS_DAEMON_BIN absolu`.

### Task 2 : crate `nyris-ui` — thèmes Atelier et contraste WCAG

**Files :**
- Create : `crates/nyris-ui/Cargo.toml`, `crates/nyris-ui/src/lib.rs`, `crates/nyris-ui/src/contrast.rs`, `crates/nyris-ui/themes/atelier.json`
- Modify : `Cargo.toml` (workspace : `gpui-kit = "1.0.0"`, `serde = { version = "1", features = ["derive"] }`, `nyris-ui = { path = "crates/nyris-ui" }`), `THIRD_PARTY_NOTICES.md`, `LICENSES/` (texte BSL-1.0 ; texte ISC de Lucide copié de `gpui-kit-assets-1.0.0/LICENSE-LUCIDE`)

**Interfaces :**
- Produces :
  - `pub const ATELIER_THEMES: &str` (`include_str!("../themes/atelier.json")`), `pub const DARK_THEME: &str = "Atelier Sombre"`, `pub const LIGHT_THEME: &str = "Atelier Clair"`.
  - `contrast::parse_hex(s: &str) -> Option<[u8; 3]>` (`#rgb`, `#rrggbb`, `#rrggbbaa` → alpha ignoré seulement si `ff`, sinon `None`) ; `contrast::ratio(a: [u8; 3], b: [u8; 3]) -> f32` (formule WCAG 2.x, luminance relative sRGB).

- `atelier.json` : format `ThemeSet` (`name: "Atelier"`, `themes: [...]`), deux thèmes `is_default: true`, `mode: "dark"` / `"light"`. Clés de couleur = celles de `ThemeConfigColors` (`gpui-component-1.0.0/src/theme/schema.rs:267`). Renseigner au minimum : fond, texte, texte atténué, bordure, entrée, anneau de focus (`ring`), primaire (fond + texte), accent, survol et sélection de liste, barre de gauche (fond, texte, bordure, accent), barre de titre, barre d'onglets, popover, danger, succès, avertissement. Scalaires : `font.family "Geist"`, `font.size 13`, `mono_font.family "JetBrains Mono"`, `mono_font.size 12`, `radius 4`, `radius.lg 6`, `shadow true`.
- Valeurs de départ (spec §5.2) pour Atelier Sombre : fond `#0e0f11`, panneaux `#121316`, survol/sélection `#1d1f23`, bordure `#22252a`, texte `#d6d8dc`, texte fort `#f0f1f3`, atténué `#6c717a`, primaire/accent/ring `#e0a458` (texte sur primaire : `#0e0f11`), succès `#8cc59a`, danger `#d9695f`. Atelier Clair : papier chaud, fond proche de `#f7f6f3`, panneaux un cran plus sombres, texte graphite, ambre assombri. **Si une paire échoue au test, ajuster la luminosité au minimum** et lister les valeurs changées dans le rapport.

- [ ] **Step 1 : tests qui échouent** (`contrast.rs`, `#[cfg(test)]`)
  - `ratio_known_values` : `ratio([0,0,0],[255,255,255])` ≈ 21.0 (±0.01) ; `ratio(x, x) == 1.0` ; symétrique.
  - `parse_hex_forms` : `#fff`, `#0e0f11`, `#0e0f11ff` → `Some`, `#0e0f1180`, `0e0f11`, `#zzz` → `None`.
  - `atelier_meets_wcag_aa` : désérialise `ATELIER_THEMES` en `serde_json::Value` ; pour chacun des deux thèmes et chaque ligne de `const PAIRS: &[(&str, &str, f32)]` (clé texte, clé fond, minimum) vérifie le ratio et, en cas d'échec, affiche thème, clés, couleurs et ratio. Lignes minimales : texte/fond 4.5 ; texte/barre de gauche 4.5 ; atténué/fond 4.5 ; atténué/barre de gauche 4.5 ; texte de la barre de gauche/barre de gauche 4.5 ; primaire/fond 4.5 (l'ambre sert de texte) ; texte sur primaire/primaire 4.5 ; danger/barre de gauche 4.5 ; succès/barre de gauche 4.5 ; ring/fond 3.0 ; texte popover/popover 4.5. Une clé absente fait échouer le test.
  - `atelier_parses_as_theme_set` : `serde_json::from_str::<gpui_kit::component::theme::ThemeSet>(ATELIER_THEMES)` (chemin exact à confirmer dans `gpui-component`) réussit, contient `DARK_THEME` et `LIGHT_THEME`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-ui` → échecs attendus.
- [ ] **Step 3 :** écrire `contrast.rs`, `atelier.json`, `lib.rs` ; ajouter le crate et les dépendances ; notices et licences.
- [ ] **Step 4 :** `nice -n 10 cargo test -j 3 -p nyris-ui` et `nice -n 10 cargo clippy -j 3 -p nyris-ui --all-targets -- -D warnings` passent. Premier build de gpui-kit long (≈ +100 crates) : `uptime` avant.
- [ ] **Step 5 :** commit `ui : crate nyris-ui, thèmes Atelier clair et sombre, test de contraste WCAG AA`.

### Task 3 : `nyris-ui` — polices, assets, jetons, `init` et suivi du système

**Files :**
- Create : `crates/nyris-ui/src/{fonts.rs,assets.rs,tokens.rs,appearance.rs}`, `crates/nyris-ui/fonts/*.ttf`
- Modify : `crates/nyris-ui/src/lib.rs`, `crates/nyris-ui/Cargo.toml` (dev : `gpui` et `gpui-kit` avec `test-support`), `THIRD_PARTY_NOTICES.md`, `LICENSES/OFL-1.1.txt`

**Interfaces :**
- Consumes : `ATELIER_THEMES`, `DARK_THEME`, `LIGHT_THEME` (Task 2).
- Produces :
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)] #[serde(rename_all = "lowercase")] pub enum ThemeChoice { #[default] System, Light, Dark }`
  - `pub fn mode_for(choice: ThemeChoice, appearance: gpui::WindowAppearance) -> ThemeMode` (pure ; `Vibrant*` traités comme leur base).
  - `pub fn init(cx: &mut App, choice: ThemeChoice, themes_dir: &Path)` : polices → `gpui_kit::init` → `load_themes_from_str(ATELIER_THEMES)` → sélection Atelier pour les deux modes → `ThemeRegistry::watch_dir(themes_dir, …)` (erreur loggée, jamais fatale) → mode appliqué selon `choice` et `cx.window_appearance()` → `NyrisTokens` posé et recalculé sur `observe_global::<Theme>`. À appeler avant toute fenêtre.
  - `pub fn set_theme_choice(choice: ThemeChoice, window: Option<&mut Window>, cx: &mut App)` : mémorise le choix (Global) et applique le mode.
  - `pub fn follow_system_appearance(window: &mut Window, cx: &mut App)` : abonne la fenêtre ; ne bascule que si le choix courant est `System`.
  - `pub struct NyrisAssets;` (`impl AssetSource`) : sert `icons/nyris/mark.svg` (= `assets/brand/nyris-mark-mono.svg` du dépôt, `include_bytes!`), puis la sélection `icon_assets!` (au minimum : `Folder`, `FolderOpen`, `Bot`, `Terminal`, `Settings`, `Search`, `Keyboard`, `RefreshCw`, `CircleAlert`, `PanelLeft`), puis `gpui_kit::assets::Assets`. Chemin inconnu → `Ok(None)` (ne pas propager l'`Err` d'`Assets`).
  - `#[derive(Clone)] pub struct NyrisTokens { pub agent_working: Hsla, pub agent_waiting: Hsla, pub agent_done: Hsla, pub agent_idle: Hsla, pub relaunched_bg: Hsla, pub relaunched_fg: Hsla, pub daemon_ok: Hsla, pub daemon_down: Hsla }` + `impl Global` + `pub fn tokens(cx: &App) -> &NyrisTokens`. Dérivés du thème courant : travaille = primaire, attend = danger, terminé = succès, au repos = texte atténué, relancé = primaire en texte sur primaire à 15 % d'opacité, démon OK = succès, démon arrêté = danger.
- Polices : Geist Regular/Medium/SemiBold et JetBrains Mono Regular/Medium, TTF statiques téléchargés depuis les releases officielles (vercel/geist-font, JetBrains/JetBrainsMono) ; version et SHA-256 de chaque fichier notés dans `THIRD_PARTY_NOTICES.md`. Chargement `Cow::Borrowed(include_bytes!(…))`. Vérifier que les noms de famille internes sont bien « Geist » et « JetBrains Mono » (`all_font_names()`), sinon corriger `atelier.json`.

- [ ] **Step 1 : tests qui échouent**
  - `mode_for_table` (pur) : `(System, Dark)→Dark`, `(System, VibrantLight)→Light`, `(Light, Dark)→Light`, `(Dark, Light)→Dark`.
  - `theme_choice_serde` : `"system"`, `"light"`, `"dark"` ↔ variantes ; `"blue"` → erreur.
  - `assets_serve_mark_and_icons` : `NyrisAssets.load("icons/nyris/mark.svg")` → `Some` non vide ; un chemin Lucide choisi → `Some` ; `"icons/absent.svg"` → `Ok(None)`.
  - `#[gpui::test] init_applies_atelier(cx)` : `init(cx, ThemeChoice::Dark, tmp)` → `cx.theme().mode` sombre, `cx.theme().background` égale `#0e0f11` (ou la valeur ajustée en Task 2), le registre contient les deux noms ; `set_theme_choice(Light, None, cx)` → mode clair, fond Atelier Clair.
  - `#[gpui::test] invalid_user_theme_is_ignored(cx)` : `tmp/broken.json` contenant `{ "nope"` ; `init(cx, ThemeChoice::Dark, tmp)` ne panique pas et le thème courant reste Atelier Sombre.
  - `#[gpui::test] tokens_follow_theme(cx)` : après bascule Dark→Light, `tokens(cx).agent_working` change et égale la couleur primaire du thème clair.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-ui` → échecs attendus.
- [ ] **Step 3 :** implémenter. Si la plateforme de test de gpui ne charge pas de polices, `init` ne doit pas échouer pour autant (`register_fonts` renvoie `Result`, erreur loggée).
- [ ] **Step 4 :** tests et clippy du crate passent.
- [ ] **Step 5 :** commit `ui : polices, icônes, jetons Nyris, init et suivi du thème système`.

### Task 4 : `nyris-app` — `settings.json`

**Files :**
- Create : `crates/nyris-app/src/settings.rs`
- Modify : `crates/nyris-app/Cargo.toml` (`nyris-ui`, `serde`, `serde_json`, dev `tempfile`), `crates/nyris-app/src/main.rs` (`mod settings;`)

**Interfaces :**
- Consumes : `ThemeChoice` (Task 3), `Paths::settings_path` (Task 1).
- Produces :
  - `#[derive(Debug, Clone, PartialEq, Default)] pub struct Settings { pub theme: ThemeChoice, rest: serde_json::Map<String, Value> }` — `rest` garde les clés inconnues.
  - `pub enum Loaded { Missing, Ok(Settings), Invalid(String) }` ; `pub fn load(path: &Path) -> Loaded`.
  - `pub fn save(settings: &Settings, path: &Path) -> io::Result<()>` : JSON indenté, écriture atomique (fichier temporaire dans le même dossier puis `rename`).
  - Règle d'usage (à appliquer en Task 5) : `Invalid` → défauts en mémoire, avertissement loggé, **aucune écriture** tant que le fichier reste invalide.

- [ ] **Step 1 : tests qui échouent** : `missing_file` → `Missing` ; `reads_theme` (`{"theme":"dark"}` → `Dark`) ; `invalid_json_is_reported` (`{"theme":` → `Invalid(_)`) ; `unknown_theme_value_is_invalid` (`{"theme":"blue"}` → `Invalid(_)`) ; `unknown_keys_survive_save` (`{"theme":"light","editor":{"x":1}}` → charge, passe à `Dark`, sauve, relit : `editor.x == 1` et `theme == "dark"`) ; `save_creates_file_atomically` (aucun fichier temporaire restant dans le dossier).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app settings` → échecs attendus.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** tests passent.
- [ ] **Step 5 :** commit `app : settings.json (thème), clés inconnues conservées, écriture atomique`.

### Task 5 : `nyris-app` — coquille de la fenêtre et démon en direct

**Files :**
- Create : `crates/nyris-app/src/shell.rs` (vue racine : barre de titre, barre de gauche, zone principale, barre d'état), `crates/nyris-app/src/daemon_state.rs` (remplace `status_view.rs`), `crates/nyris-app/src/menus.rs`
- Delete : `crates/nyris-app/src/status_view.rs`
- Modify : `crates/nyris-app/src/main.rs`

**Interfaces :**
- Consumes : `nyris_ui::{init, NyrisAssets, set_theme_choice, follow_system_appearance, tokens, ThemeChoice}` (Task 3) ; `settings::{load, save, Loaded, Settings}` (Task 4) ; `Connection::closed`, `ClosedReason`, `Paths::{settings_path, themes_dir}` (Task 1).
- Produces :
  - `pub enum DaemonState { Connecting, Connected(v1::Status), Stopped, Failed(String) }` ; `pub fn status_label(client_version: &str, state: &DaemonState) -> String` (pur) ; `pub fn after_close(reason: ClosedReason) -> DaemonState` (`ShuttingDown | Eof → Stopped`, `Error(m) → Failed(m)`).
  - `gpui::actions!(nyris, [Quit, CloseWindow, RetryDaemon, ThemeSystem, ThemeLight, ThemeDark]);` — J1b les reprendra dans son registre de commandes ; ne pas en créer d'autres ici.
- Comportement :
  - `main` : `gpui_platform::application().with_assets(NyrisAssets)` ; `settings::load` ; `nyris_ui::init(cx, choice, &paths.themes_dir())` **avant** la fenêtre ; `gpui_kit::open_window` avec `TitleBar::window_options()`, taille 1200×760 centrée, minimum 640×400 ; en cas d'échec : `tracing::error!` puis `cx.quit()` (dette J0) ; `follow_system_appearance` sur la fenêtre.
  - Menus (`cx.set_menus`) : « Nyris » (Quitter, ⌘Q), « Fichier » (Fermer la fenêtre, ⌘W), « Affichage » > « Thème » (Système, Clair, Sombre). Raccourcis par défaut littéraux : `cmd-q` (macOS) / `ctrl-q` (Linux) / `alt-f4` (Windows) pour `Quit`, `secondary-w` pour `CloseWindow` (via `KeyBinding::new` + `cfg!(target_os)` ; `secondary-` n'est pas compris par `KeyBinding::new` : écrire `cmd-w` sur macOS et `ctrl-w` ailleurs).
  - Les actions `Theme*` appellent `set_theme_choice` puis `settings::save` (sauf si le fichier était `Invalid`).
  - Barre de titre : `TitleBar` de gpui-kit, « Nyris » + indice « ⌘K Palette » à droite (texte seulement en J1a ; la palette arrive en J1b).
  - Barre de gauche (`Sidebar`, 240 px) : sections « Projets » et « Agents » ; états vides « Aucun projet ouvert » / « Aucun agent en cours » avec une ligne atténuée disant d'où ils viendront (« Les projets arrivent avec la barre de projets. »). Pas de bouton mort.
  - Zone principale : marque `icons/nyris/mark.svg` (64 px, couleur texte atténué), « Rien d'ouvert pour l'instant. », puis les indices ⌘K Palette de commandes et ⌘, Réglages (rendus avec `Kbd`).
  - Barre d'état (24 px) : point coloré (`tokens(cx).daemon_ok` / `daemon_down`) + `status_label` ; si `Stopped` ou `Failed`, bouton « Réessayer » (gpui-kit `Button`, focusable, activable par Entrée et Espace, libellé accessible) qui relance la connexion.
  - Connexion : comme J0 (`ensure_daemon`, `status()` avec délai de 5 s), puis la tâche garde la connexion et attend `closed()` ; au retour, `after_close` met l'état à jour. Une nouvelle connexion remplace la tâche précédente (annulation).
  - Fermer la fenêtre principale quitte l'app ; le démon détaché continue.

- [ ] **Step 1 : tests qui échouent** (`daemon_state.rs`, pur, reprendre l'esprit des tests J0 de `status_view.rs`) : `label_connecting` (« Connexion au démon… ») ; `label_connected` (contient « Démon connecté », la version du démon et le PID) ; `label_stopped` (« Démon arrêté ») ; `label_failed` (contient le message) ; `after_close_mapping` (les trois cas).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app` → échecs attendus.
- [ ] **Step 3 :** implémenter la coquille, les menus, la connexion en direct.
- [ ] **Step 4 :** `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` et `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` passent ; `cargo fmt --check` propre.
- [ ] **Step 5 : vérification manuelle (macOS)** : `NYRIS_HOME=$(mktemp -d)` ; lancer `target/debug/nyris-app` en arrière-plan (`nice -n 10`), attendre 5 s, vérifier dans `$NYRIS_HOME/logs/app.log` « connecté au démon » ; puis `target/debug/nyris shutdown` (même `NYRIS_HOME`) et vérifier que le log ou la fenêtre passe à l'état arrêté ; arrêter `nyris-app` par son PID. Noter le résultat dans le rapport.
- [ ] **Step 6 :** commit `app : coquille Atelier, démon en direct, menus et ⌘Q`.

---

## Après le plan (contrôleur)

- Captures de la fenêtre en sombre et en clair (`settings.json` forcé), regardées puis jointes au rapport final.
- `docs/features.md` : cocher « État de connexion en direct », « Design tokens », « Thème sombre et thème clair soignés… », « Jeu d'icônes », « Logo Nyris » ; déplacer les items du §8 de la spec vers leurs jalons.
- Note de vault mise à jour.
