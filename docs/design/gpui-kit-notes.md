# gpui-kit 1.0.0 / gpui 0.3.0 : reconnaissance pour Nyris J1

Relevé fait le 2026-12-18 en lisant les sources de `gpui-kit` 1.0.0 et `gpui` 0.3.0 du registre cargo (rien compilé).

`R` = `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`. Les points marqués (déduit) sont des
conclusions tirées de la lecture du code, non vérifiées par exécution.

---------------------------------------------------------------------------------------------------

## 0. Architecture réelle de gpui-kit

`gpui-kit` 1.0.0 n'est **qu'une façade** (`src/lib.rs`, ~200 lignes) :

| Chemin Rust           | Crate               | Feature          |
|-----------------------|---------------------|------------------|
| `gpui_kit::*`         | `gpui` 0.3.0 (`pub use ::gpui::*`) | `gpui-pre` (défaut) |
| `gpui_kit::platform`  | `gpui_platform` 0.3.0 | desktop         |
| `gpui_kit::base`      | `gpui-base` 1.0.0   | toujours         |
| `gpui_kit::component` | `gpui-component` 1.0.0 | `component` (défaut) |
| `gpui_kit::assets`    | `gpui-kit-assets` 1.0.0 | `assets` (défaut) |

`gpui-component` n'est pas renommé : c'est la couche stylée (60+ modules) ; `gpui-base` est la couche
sans style (Root, input, dock, resizable, tooltip, popover, scrollbar...). C'est le MÊME crate `gpui 0.3.0`
que celui épinglé par Nyris : les types sont interchangeables.

Features (`R/gpui-kit-1.0.0/Cargo.toml`) :
```
default = ["gpui-pre", "component", "assets", "x11", "web-threads"]
gpui-pre  = ["dep:gpui", "dep:gpui_platform", "dep:gpui_web", "gpui-base/gpui-pre", ...]   # = GPUI officiel (nom trompeur)
gpui-fast = [...]   # backend alternatif "GPUI Fast" : NE PAS activer (autres types que le gpui épinglé par Nyris)
inspector, profiler, test-support, driver, decimal, speech, syntect, tree-sitter(+langages)
```
`gpui-kit` dépend de `gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"` (features font-kit, wayland,
runtime_shaders : identiques aux nôtres, `x11` en plus) et `gpui-pre-macros = "=0.3.16"`.

---------------------------------------------------------------------------------------------------

## 1. Setup

**Crate à importer** : `gpui_kit` (`use gpui_kit::*;` == GPUI). Deux options de dépendance, compatibles avec `gpui =0.3.0` :
- `gpui-kit = "1.0.0"` en plus de `gpui`/`gpui_platform` déjà épinglés (résolution propre, voir Q7) ; apporte `gpui_kit::open_window`, `gpui_kit::init`, `gpui_kit::actions!`.
- `gpui-component = "1.0.0"` + `gpui-kit-assets = "1.0.0"` directement (même contenu, sans la façade).

**Init** (`R/gpui-kit-1.0.0/src/lib.rs`) :
```rust
pub fn init(cx: &mut App) {
    #[cfg(feature = "component")] gpui_component::init(cx);   // initialise aussi gpui_base
    #[cfg(not(feature = "component"))] gpui_base::init(cx);
}
```
`gpui_component::init` (`R/gpui-component-1.0.0/src/lib.rs`) : `theme::init` (crée `ThemeRegistry` et **fait `Theme::change(ThemeMode::Light)` :
le thème démarre toujours en clair**), `global_state`, `inspector` (debug seulement), `root`, `gpui_base::init`, `input`, `diff`, `date_picker`,
`dock`, `sheet`, `list`, `command`, `carousel`, `notification`, `popover`, `questionnaire`, `menu`, `table`, `tooltip`. Chacun appelle
`cx.bind_keys(...)` pour ses raccourcis internes (voir Q4). À appeler avant d'ouvrir une fenêtre.

**Wrapper racine** : la racine de CHAQUE fenêtre doit être `gpui_base::Root` (alias `gpui_component::Root`, `gpui_kit::base::Root`),
sinon `WindowExt::open_dialog` / `push_notification` et les tooltips paniquent (`expect(ROOT_MISSING)`, `R/gpui-component-1.0.0/src/root.rs:259,277`).
`gpui_kit::open_window` le fait :
```rust
pub fn open_window<V: Render>(options: WindowOptions, cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static)
    -> Task<Result<(AnyWindowHandle, Entity<V>)>>
// interne : cx.new(|cx| base::Root::new(view, window, cx))
```
Sans la façade : `cx.open_window(opts, |window, cx| { let v = cx.new(|cx| MyView::new(cx)); cx.new(|cx| gpui_component::Root::new(v, window, cx)) })`.
**Changement par rapport au J0** : `crates/nyris-app/src/main.rs` appelle `cx.open_window(...)` sans `Root`.

Exemple minimal officiel (doc du `lib.rs`) :
```rust
gpui_kit::application()                      // = gpui_platform::application()
    .with_assets(gpui_kit::assets::Assets)   // sans ça, les icônes des composants sont blanches
    .run(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Hello))
            .detach_and_log_err(cx);
    });
```

**Assets / icônes** (`R/gpui-kit-assets-1.0.0`) : les icônes sont **embarquées** (Lucide, `rust-embed`), mais il faut **enregistrer la source** :
`.with_assets(gpui_kit::assets::Assets)`.
- `Assets` n'embarque que **101 icônes** (`default-icons.txt`, 44 Kio) : celles que les composants dessinent eux-mêmes (check, chevron-*, close, search...).
- Catalogue complet : **1830** SVG (Lucide 1.43.0 = 1818 + 12 icônes GPUI Kit), énumérable via `IconName::ALL`, mais embarqué (731 Kio) seulement si on enregistre `AllAssets`.
- Quelques icônes en plus : `gpui_kit::assets::icon_assets!(ExtraIcons, [Search, GitBranch, Terminal]);` puis une `AssetSource` maison qui compose
  (exemple `R/gpui-kit-assets-1.0.0/examples/extra_assets.rs`) : `ExtraIcons.load(path)?` d'abord, puis `Assets.load(path)`.
- Piège : `Assets::load` renvoie `Err("could not find asset at path ...")` (pas `Ok(None)`) pour un chemin inconnu (`native_assets.rs`) ; l'ordre de composition compte.
- Piège : `Assets` ET `AllAssets` dérivent `rust_embed::RustEmbed` (`build.rs` génère `#[derive(RustEmbed)] #[folder = "assets"] #[include = "icons/..."]` pour `Assets` ; `AllAssets` est dérivé dans `native_assets.rs`). En build debug, `rust-embed` lit donc les SVG sur disque depuis le dossier du crate dans `~/.cargo/registry` (feature `debug-embed` non activée) : un binaire debug copié ailleurs perd ses icônes. En release : embarqué. (La macro `icon_assets!` utilise `include_bytes!` : toujours embarquée, elle.)
- `AssetSource` (`R/gpui-0.3.0/src/assets.rs`) : `fn load(&self, path:&str)->Result<Option<Cow<'static,[u8]>>>; fn list(&self, path:&str)->Result<Vec<SharedString>>`. Notre source doit aussi servir nos SVG maison (chemins `icons/xxx.svg`).

**Mécanisme `IconName`** : deux enums.
- `gpui_kit::assets::IconName` : catalogue complet, généré par `build.rs` depuis `assets/icons/*.svg` (`git-branch.svg` -> `IconName::GitBranch`), `.path() -> "icons/git-branch.svg"`, `IconName::ALL`.
- `gpui_kit::component::IconName` : ancien enum `#[non_exhaustive]` limité aux 101 icônes par défaut ; `.into()` vers le nouveau.
- `gpui_component::Icon::new(impl Into<Icon>)` accepte les deux ; `.path("icons/x.svg")`, `.data(&[u8])`, `.size(..)`, `.rotate(..)`, `.transform(..)`.
  Trait `IconNamed { fn path(self) -> SharedString }` pour **notre propre jeu d'icônes** (enum maison -> `Icon::new(MonIcone::X)`), macro `gpui_component::icon_named!`.
- Style d'icônes à chaud : `gpui_component::set_icon_resolver(cx, |path, cx| Option<SharedString>)` (+ `cx.refresh_windows()`).
- `IconNameExt::view(cx)` à importer pour `assets::IconName.view(cx)`. En debug, un avertissement est loggé une fois par chemin non chargeable.

**Licence des icônes** : SVG Lucide **ISC** ; icônes dérivées de Feather **MIT** (Cole Bemis) : `R/gpui-kit-assets-1.0.0/LICENSE-LUCIDE`. Code du crate Apache-2.0.
À reprendre dans `THIRD_PARTY_NOTICES.md` (ISC est dans la liste permissive de Nyris).

---------------------------------------------------------------------------------------------------

## 2. Thème

**Struct** (`R/gpui-component-1.0.0/src/theme/mod.rs`), `impl Global for Theme`, `#[non_exhaustive]` :
```rust
pub struct Theme {
    pub colors: ThemeColor,          // 140 champs ; Theme: Deref<Target = ThemeColor>
    pub tokens: ThemeTokens,         // mêmes couleurs en Background (dégradés possibles), legacy
    pub highlight_theme: Arc<HighlightTheme>,   // coloration syntaxique (format Zed)
    pub light_theme: Rc<ThemeConfig>, pub dark_theme: Rc<ThemeConfig>,
    pub mode: ThemeMode,             // Light | Dark
    pub font_family: SharedString,   // défaut ".SystemUIFont"
    pub font_size: Pixels,           // défaut 16
    pub mono_font_family: SharedString, // défaut Menlo (mac) / Consolas / DejaVu Sans Mono
    pub mono_font_size: Pixels,      // défaut 13
    pub radius: Pixels,              // défaut 6
    pub radius_lg: Pixels,           // défaut 8
    pub window_radius: Pixels,       // défaut 0
    pub shadow: bool, pub focus_ring: bool, pub transparent: Hsla,
    pub scrollbar_mode: ScrollbarMode, pub notification: .., pub list: .., pub sheet: ..,
    pub motion: MotionTokens, pub cursor_blink: ..,
}
```
Lecture : `use gpui_kit::component::ActiveTheme as _;` puis `cx.theme().background`, `.foreground`, `.primary`, `.muted_foreground`, `.border`,
`.sidebar`, `.title_bar`, `.tab_bar`, `.list_hover`, `.danger`, `.red/.green/.blue/.yellow/.magenta/.cyan` (+ `_light`), `cx.theme().is_dark()`.
Il n'y a PAS de palette terminal 16 couleurs ni de jetons applicatifs (statuts de sessions...) : à porter par un `Global` Nyris recalculé au changement de thème.
Jetons sémantiques en plus : `theme.semantic_tokens() -> SemanticThemeTokens { colors, radius, spacing, typography, shadow }` ;
`Theme::apply_semantic_config_str(json)` accepte `{ "tokens": { "colors": {...}, "radius": {...}, "spacing": {...}, "typography": {...} } }`.

**Thème en JSON** (`theme/schema.rs`) : `ThemeSet { name, author?, url?, themes: Vec<ThemeConfig> }` :
```json
{ "name": "Nyris", "themes": [
  { "name": "Nyris Dark", "mode": "dark", "is_default": true,
    "font.family": "Geist", "font.size": 14, "mono_font.family": "JetBrains Mono", "mono_font.size": 13,
    "radius": 6, "radius.lg": 10, "window.radius": 10, "shadow": true,
    "colors": { "background": "#0b0b0d", "foreground": "#e8e8ea", "primary.background": "#7c5cff",
                "border": "#26262b", "sidebar.background": "#101014", "title_bar.background": "#0b0b0d",
                "base.red": "#ff5f56" },
    "highlight": { "...": "style au format Zed" } } ] }
```
Couleurs : `#rgb/#rrggbb/#rrggbbaa`, noms Tailwind (`neutral-100`, `white`), `nom-échelle/opacité` (`neutral-200/60`), `linear-gradient(...)` 2 arrêts pour les fonds.
Une clé absente retombe sur `ThemeColor::light()/dark()`. ~150 clés (liste : struct `ThemeConfigColors`, `schema.rs:267`) ; JSON Schema publié :
`https://github.com/longbridge/gpui-kit/raw/refs/heads/main/.theme-schema.json`. Thèmes embarqués : `theme/default-theme.json` ("Default Light"/"Default Dark", palette shadcn neutral).

**Source de vérité du design system = des `ThemeConfig` enregistrés, PAS `Theme::update`** (vérifié dans le code) :
`Theme::change` (donc `sync_system_appearance`, chaque bascule clair/sombre et chaque rechargement du `ThemeRegistry`) passe par `Theme::edit(cx, reload_mode = true, ..)` -> `theme.apply_config(&config)`
-> `ThemeColor::apply_config(&config, &ThemeColor::light()|dark())` (`schema.rs:699`), dont la macro `apply_color!` réécrit **chacun des 140 champs de couleur** :
valeur de la config si présente, sinon la couleur par défaut (`self.field = default_theme.field`). Toute couleur posée à la main via `Theme::update(.., |t| t.colors = ..)` / `t.primary = ..`
est donc **effacée à la prochaine bascule de mode OS ou rechargement de thème**. Seuls les scalaires (`font_family`, `font_size`, `mono_*`, `radius`, `radius_lg`, `window_radius`, `shadow`) survivent,
et seulement si la config ne les définit pas (`if let Some(..)` dans `apply_config`). Conséquence : les jetons de couleur de Nyris (clair + sombre) doivent être exprimés comme deux `ThemeConfig`
(`mode: Light` / `mode: Dark`) : JSON embarqué (`include_str!` + `ThemeRegistry::load_themes_from_str`) ou construits en code (`ThemeConfig` et `ThemeConfigColors` sont `#[non_exhaustive]` + `Default` :
`let mut c = ThemeConfig::default(); c.name = ..; c.mode = ..; c.colors.background = Some("#0b0b0d".into());` ou `serde_json::from_value`), puis sélectionnés via
`Theme::global_mut(cx).light_theme/.dark_theme = Rc` et `Theme::change`. Les jetons propres à Nyris (hors des 140 couleurs) vivent dans un `Global` recalculé par `cx.observe_global::<Theme>(..)`.
`Theme::update` reste correct pour les réglages scalaires utilisateur (taille de police, rayon) et resynchronise `tokens` + la projection Base ; `Theme::global_mut(cx)` seul ne synchronise pas :
ajouter `Theme::sync_base(cx)` + `cx.refresh_windows()`. Avec un changement de `mode` dans `update`, la config du mode est rechargée et écrase les éditions de la même fermeture.

**ThemeRegistry** (`theme/registry.rs`, Global) :
```rust
ThemeRegistry::global(cx).themes() -> &HashMap<SharedString, Rc<ThemeConfig>>   // + sorted_themes(), default_themes(), theme_path(name), failed_files()
ThemeRegistry::global_mut(cx).load_themes_from_str(&str) -> anyhow::Result<()>  // ignore les noms déjà présents
ThemeRegistry::watch_dir(themes_dir: PathBuf, cx, on_load: impl Fn(&mut App)) -> Result<()>  // cfg(not wasm)
```
`watch_dir` : crée le dossier s'il manque, surveille les `*.json` (non récursif, crate `notify` 9), **hot reload** (recharge tout et ré-applique le thème actif par son NOM
via `observe_global::<ThemeRegistry>`), expose les fichiers invalides (`failed_files`). Un thème `"is_default": true` remplace le défaut de son mode. Un nom déjà pris n'est pas écrasé.
Sélection : `Theme::global_mut(cx).light_theme / .dark_theme = registry.themes()[name].clone()` puis `Theme::change(mode, None, cx)`.
**Correction (constatée en J1a, Task 3)** : `ThemeRegistry::reload()` (lancé par `watch_dir` au démarrage et à chaque rechargement à chaud) **vide** les thèmes ajoutés par `load_themes_from_str`. Nyris les remet depuis un `observe_global::<ThemeRegistry>` (voir `nyris-ui`). Autre piège de test : tout `#[gpui::test]` qui démarre `watch_dir` doit appeler `cx.executor().allow_parking()` (thread FSEvents de `notify`).

**Clair/sombre selon l'OS** (aucune synchro automatique, à câbler) :
```rust
// App::window_appearance() -> WindowAppearance ; Window::appearance() ; Window::observe_window_appearance(cb) ; Context<T>::observe_window_appearance(window, cb)
gpui_kit::init(cx);
Theme::sync_system_appearance(None, cx);                       // juste après init : évite le flash clair
// dans le builder de fenêtre :
Theme::sync_system_appearance(Some(window), cx);               // préférable à cx.window_appearance() (issue Linux #104 citée dans le code)
window.observe_window_appearance(|window, cx| Theme::sync_system_appearance(Some(window), cx)).detach();
```
`ThemeMode: From<WindowAppearance>` (Dark|VibrantDark -> Dark, Light|VibrantLight -> Light). `Theme::change(mode, None, cx)` recharge le thème enregistré pour le mode,
même s'il est inchangé. Réglage utilisateur "Clair / Sombre / Système" : `Theme::change(ThemeMode::X, ..)` ou `sync_system_appearance`, et n'abonner l'observateur que pour "Système".

---------------------------------------------------------------------------------------------------

## 3. Composants (`gpui_kit::component::...` == `gpui_component::...`)

| Besoin J1 | Chemin / types | Note |
|---|---|---|
| Button | `button::{Button, ButtonVariants, ButtonGroup, DropdownButton, Toggle}` | `Button::new("id").primary()/.ghost()/.outline()/.danger().label().icon().tooltip().tooltip_with_action(text,&action,ctx).loading(b).on_click(..)` |
| Liste (virtuelle) | `list::{List, ListState<D>, ListDelegate, ListItem, ListEvent}` ; `virtual_list::{v_virtual_list, h_virtual_list, VirtualList}` ; `tree::Tree` | `ListState::new(delegate, window, cx)`, `List::new(&state)` |
| Input | `input::{Input, InputState, Textarea, NumberInput, OtpInput, Editor}` | `cx.new(\|cx\| InputState::new(window, cx).placeholder("..").default_value(..))`, `Input::new(&state)`, `.value()`, `.set_value()`, événement `InputEvent` ; `window.focused_input(cx)` |
| Popover | `popover::Popover` ; `hover_card::HoverCard` | `Popover::new("id")` |
| Modal / Dialog | `dialog::{Dialog, AlertDialog}` + `WindowExt::{open_dialog, open_alert_dialog, close_dialog, close_all_dialogs, open_sheet(_at)}` | nécessite `Root` ; `Dialog::new(cx).title(..).content(..).footer(..).width(px).overlay(bool).keyboard(bool).close_button(bool).on_close(..)` |
| Tooltip | `tooltip::Tooltip::new(text)`, `Button::tooltip(..)` | `tooltip_with_action` affiche le raccourci lié à l'action |
| Kbd | `kbd::Kbd` : `Kbd::new(Keystroke)`, `Kbd::label("Esc")`, `Kbd::format(&Keystroke) -> String` (glyphes macOS ⌃⌥⇧⌘ ⎋ ⏎ ⌫ ←→↑↓), `Kbd::binding_for_action(&dyn Action, Option<&str>, &Window)`, `binding_for_action_in(.., &FocusHandle, ..)`, `global_binding_for_action` | **n'affiche que la 1re frappe d'un chord** (`from_binding` prend `keystrokes().first()`) : prévoir notre rendu pour les chords (`KeybindingKeystroke::display(os)` par frappe, joint par un espace) |
| Tabs | `tab::{TabBar, Tab, TabVariant}` ; onglets déplaçables via `dock::TabPanel` | |
| Sidebar | `sidebar::{Sidebar, SidebarHeader, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarFooter}`, `SidebarCollapsible::{Icon, Offcanvas, None}`, `COLLAPSED_WIDTH` = 48px | |
| Panneaux redimensionnables | `resizable::{h_resizable, v_resizable, resizable_panel, ResizablePanelGroup, ResizableState, resize_handle}` | |
| Dock | `dock::{DockArea, DockSkin, DockPlacement, Panel, PanelView, TabPanel, DockAreaState, PanelRegistry, ...}` | `DockArea::new("main", Some(version), window, cx).with_renderer(DockSkin::new(cx))` ; layout sérialisable (`DockAreaState`) : utile pour la reprise de session ; actions `dock::ToggleZoom`, `dock::ClosePanel` |
| Notification / toast | `notification::{Notification, NotificationType}` + `window.push_notification(note, cx)`, `remove_notification`, `clear_notifications` | nécessite `Root` |
| Switch / Checkbox / Radio | `switch::Switch::new("id")`, `checkbox::Checkbox::new("id")`, `radio::{Radio, RadioGroup}` | |
| Table | `table::{DataTable, TableState<D>, TableDelegate, Column}` : `DataTable::new(&state)`, `TableState::new(delegate, window, cx)` | virtualisée |
| Barre de titre | `TitleBar` (Q5), `status_bar::StatusBar`, `toolbar::Toolbar` | |
| Menus | `menu::{PopupMenu, ContextMenuExt, DropdownMenu, AppMenuBar}`, `native_menu::NativeMenu` | |
| Select / Combobox / Réglages | `select::*`, `combobox::*`, `setting::{Settings, SettingSection, ...}` (page de réglages déclarative) | pistes pour l'écran Réglages |
| **Palette de commandes** | **`command::{Command, CommandState, CommandGroup, CommandItem, CommandEntry}` : EXISTE** | voir ci-dessous |

**Palette prête à l'emploi** (`R/gpui-component-1.0.0/src/command/`) : champ de recherche + liste virtualisée filtrée, groupes, séparateurs, navigation clavier
(contexte `"Command"` : escape/enter/up/down), affichage automatique du raccourci d'une action (`Kbd::binding_for_action_in`, puis fallback global).
```rust
let state = cx.new(|cx| CommandState::new(window, cx));
Command::new(&state)
    .group(CommandGroup::new().label("Suggestions")
        .item(CommandItem::new().label("Ouvrir…").icon(IconName::FolderOpen)
              .keywords(["open","fichier"]).action(Box::new(OpenProject))))
    .placeholder("Taper une commande…")
    .highlight_matches(true).max_h(px(400.)).bordered(false)
    .filterable(true)                       // false : filtrage/tri par nous via .on_query(|q, w, cx| ..)
    .on_query(..).on_select(|IndexPath, w, cx| ..).on_confirm(..).on_cancel(..)
```
Limites constatées :
1. Filtrage = **sous-chaîne insensible à la casse** sur label + `keywords` (`contains_ignore_case`, `item.rs`), pas de fuzzy. Fuzzy : `.filterable(false)` + `.on_query` et reconstruire les entrées triées (ex. `nucleo-matcher`).
2. `CommandItem::action(Box<dyn Action>)` est dispatché par `window.dispatch_action(action, cx)` depuis le focus de la palette (`state.rs`, `fn confirm`, ~l.718). `Window::dispatch_action` (`window.rs:3208`) capture l'id du focus **au moment de l'appel** (`self.focused(cx)`) puis dispatche en différé sur ce nœud. Si la palette vit dans un `Dialog` (rendu par `Root`, hors de l'arbre de notre vue), le chemin de dispatch ne contient pas nos vues : leurs `.on_action(..)` ne sont pas atteints, seuls les `cx.on_action` globaux et `Root` le sont (déduit).
   Contournement robuste, indépendant du moment où le dialog se ferme et où le focus est restauré (le `Root` a un `pending_focus_restore` et un `ActiveDialog.closing` jusqu'à la fin de l'animation de sortie) : **dispatcher sur un `FocusHandle` capturé**. `FocusHandle::dispatch_action(&self, action: &dyn Action, window: &mut Window, cx: &mut App)` (`window.rs:652`) retrouve le nœud de ce handle dans la frame rendue (`focusable_node_id`) et appelle `dispatch_action_on_node` (no-op s'il n'est pas rendu). Recette :
   ```rust
   let app_focus: FocusHandle = window.focused(cx).unwrap_or(workspace_focus.clone());  // capturé AVANT window.open_dialog
   // sans .action() sur les CommandItem ; ids -> commandes dans un Vec côté vue :
   Command::new(&state).on_confirm(move |ix: IndexPath, window, cx| {
       let action = registry.action_at(ix).boxed_clone();
       window.close_dialog(cx);
       app_focus.dispatch_action(action.as_ref(), window, cx);   // la vue applicative reste dessinée sous le dialog
   })
   ```
   À valider par un test headless (`test-support`).
3. **Même cause, indications de raccourcis fausses** : pour un item avec `.action(..)`, la palette résout le `Kbd` par `Kbd::binding_for_action_in(action, &son_focus_handle, window)` puis `Kbd::binding_for_action(action, None, window)` (`state.rs:1152-1153`) = `window.highest_precedence_binding_for_action`, calculé sur la pile de contextes du FOCUS COURANT (celui du dialog : `Root > Dialog > Command > Input`). Les bindings liés à un contexte applicatif (ex. `"Workspace"`) n'afficheront donc **aucun `Kbd`** ; seuls les bindings sans contexte (`None`) apparaîtront. Correctif : rendre la ligne via `CommandItem::child(|window, cx| ..)` et résoudre le raccourci avec `window.bindings_for_action_in(&action, &app_focus)` (ou `highest_precedence_binding_for_action_in`) en utilisant le `FocusHandle` capturé, toujours présent dans la frame rendue ; afficher les chords avec `KeybindingKeystroke::display(os)`. (Un item avec `.child()` ne dessine plus son propre indice de raccourci : « Custom children own their complete visual presentation ».)
4. Pas de "fenêtre palette" prête : l'afficher dans `window.open_dialog(cx, |dialog, ..| dialog.keyboard(true)....)` ou un `Popover`. `.on_cancel` est appelé avant propagation du `Cancel` (le Dialog se ferme lui-même).
5. Rien ne remplit la palette depuis toutes les actions : à construire (Q4).

Manques : **éditeur de raccourcis** (aucun widget "key recorder"/"shortcut input"), terminal, composant "arbre de projets" métier (`tree::Tree` générique existe).

---------------------------------------------------------------------------------------------------

## 4. GPUI 0.3.0 : actions et keymap

**Déclarer** (`R/gpui-0.3.0/src/action.rs`) :
```rust
gpui::actions!(nyris, [OpenPalette, ToggleSidebar]);           // structs unitaires, noms "nyris::OpenPalette"
#[derive(Clone, PartialEq, serde::Deserialize, schemars::JsonSchema, gpui::Action)]
#[action(namespace = nyris)]                  // aussi : name="..", no_json, no_register, deprecated_aliases=[..], deprecated=".."
pub struct OpenProject { pub path: String }   // action à données : Deserialize + JsonSchema requis (sauf no_json)
```
Les `///` deviennent `Action::documentation()`. L'enregistrement par nom est automatique (`inventory`) ; un doublon de nom panique au lancement. `gpui_kit::actions!` n'est utile
que sans dépendance directe à `gpui` : chez Nyris `gpui::actions!` suffit. Le derive avec données demande `serde` (derive) et `schemars = "1"` (déjà dans l'arbre).

**Lier des touches** :
```rust
KeyBinding::new("cmd-k", OpenPalette, Some("Workspace"))     // &'static str, PANIQUE si invalide ; contexte = prédicat
cx.bind_keys([KeyBinding::new("secondary-shift-p", OpenPalette, None)])
// dynamique (JSON utilisateur) :
KeyBinding::load(keystrokes: &str, action: Box<dyn Action>, context_predicate: Option<Rc<KeyBindingContextPredicate>>,
                 use_key_equivalents: bool, action_input: Option<SharedString>, cx: &App) -> Result<KeyBinding, InvalidKeystrokeError>
```
- Plusieurs frappes séparées par des espaces = chord : `"cmd-k cmd-s"`.
- Syntaxe d'une frappe : `[ctrl-][alt-][shift-][cmd-][fn-]key` ; `cmd`/`super`/`win` -> `platform` ; **`secondary-`** (cmd sur macOS, ctrl ailleurs) seulement via
  `Keystroke::parse_with_os(src, cx.platform_info().os)` / `KeyBinding::load`. `Keystroke::parse` prend un `&'static str` en 0.3.0 : inutilisable sur du JSON.
  Touches nommées : `escape enter tab space backspace delete up down left right pageup pagedown home end f1..f35` ; lettre majuscule = shift + minuscule.
- `use_key_equivalents` : remappe via le `PlatformKeyboardMapper` (`MacKeyboardMapper`, dispositions non-QWERTY ; pertinent en AZERTY) ; `cx.on_keyboard_layout_change(cb)` pour recharger.
- `KeyBinding` : `.keystrokes() -> &[KeybindingKeystroke]`, `.action()`, `.predicate()`, `.action_input()`, `.with_meta(KeyBindingMetaIndex(u32))` (étiquette libre : source défaut/utilisateur, ligne du fichier).

**Contextes** : `div().key_context("Workspace mode=terminal")` (`InteractiveElement::key_context<C: TryInto<KeyContext>>`) ; une chaîne = identifiants et paires `cle=valeur` séparés par des espaces.
Prédicat (`KeyBindingContextPredicate::parse`, `keymap/context.rs`) : `Ident`, `a == b`, `a != b`, `!x`, `x && y`, `x || y`, `Parent > Child`, parenthèses ; `context = None` = global.
`os=macos|linux|windows` fait partie du contexte par défaut (`KeyContext::new_with_defaults`). Précédence : contexte le plus profond d'abord, à profondeur égale le binding ajouté le plus
tard gagne : ajouter les bindings utilisateur APRÈS les défauts.
Contextes posés par les composants : `Root`, `Dialog`, `Popover`, `PopupMenu`, `AppMenuBar`, `Command`, `Input`, `NumberInput`, `Select`, `Combobox`, `Tree`, `Sheet`, `ColorPicker`, `TimeField`, `GridLayout`, `Carousel`.
Actions partagées namespace `ui` : `Confirm{secondary}` (**`no_json` : non constructible par nom**), `Cancel`, `SelectUp/Down/Left/Right/First/Last/PrevColumn/NextColumn/PageUp/PageDown` ; `root::Tab/TabPrev` ; et toutes les actions `input::*` (`Backspace`, `MoveLeft`, `Copy`, `Paste`, `Undo`...).

**Charger depuis un JSON à l'exécution : rien dans gpui ni gpui-component** (aucun `KeymapFile`, recherche textuelle faite). Le loader de Zed (`KeymapFile`, crate `settings` de
zed-industries/zed) est sous **GPL-3.0-or-later** (vérifié : `crates/settings/Cargo.toml`, champ `license`) : inutilisable (Nyris est MIT), ne pas le recopier. La doc gpui-kit
(`https://gpui-kit.com/docs/keybinding`) décrit le chemin à écrire soi-même :
> "A loader can resolve an Action name and payload with cx.build_action(...), parse the context with KeyBindingContextPredicate::parse(...), and construct a binding with the fallible KeyBinding::load(...)."

Briques gpui : `cx.build_action(name: &str, data: Option<serde_json::Value>) -> Result<Box<dyn Action>, ActionBuildError>` (`NotFound` / `BuildError`),
`KeyBindingContextPredicate::parse`, `KeyBinding::load`, `Keystroke::parse_with_os`, `cx.platform_info().os`.
Format possible (le nôtre, inspiré du principe, pas du code Zed) : `[{ "context": "Workspace", "bindings": { "cmd-k": "nyris::OpenPalette", "cmd-o": ["nyris::OpenProject", {"path":"/x"}], "cmd-w": null } }]`.
- `null` (désactiver) : `gpui::NoAction` (nom `zed::NoAction`) ; unbind ciblé : `gpui::Unbind(SharedString)` (nom `zed::Unbind`, désérialisable : `["zed::Unbind", "ui::Cancel"]`).
  Le keymap les gère (`keymap.rs`, `disabled_binding_indices` ; `bindings_for_action` filtre un binding masqué par un `NoAction`/`Unbind` ajouté plus tard, mêmes frappes, contexte plus large).

**Piège du rechargement à chaud** : `cx.clear_key_bindings()` vide TOUT le keymap, y compris les raccourcis internes enregistrés par `gpui_component::init` (Input, List, Dialog... : ~185 appels `KeyBinding::new` hors tests dans gpui-component/-base, certains `cfg` par plateforme).
`Keymap` n'a pas de `remove`. Schéma sûr :
```rust
// après gpui_kit::init(cx) et nos bindings par défaut :
let defaults: Vec<KeyBinding> = cx.key_bindings().borrow().bindings().cloned().collect();   // KeyBinding: Clone ; Keymap::bindings() est pub
// à chaque rechargement de keybindings.json :
cx.clear_key_bindings();
cx.bind_keys(defaults.iter().cloned());
cx.bind_keys(user_bindings);     // chacun .with_meta(..) pour savoir d'où il vient
```
`bind_keys` / `clear_key_bindings` déclenchent `Effect::RefreshWindows`. Surveillance du fichier : rien dans gpui ; `notify 9` est déjà dans l'arbre via gpui-component
(à déclarer chez nous, même version) ; modèle à imiter : `ThemeRegistry::_watch_themes_dir` (watcher + `smol::channel` + `cx.spawn`).

**Lister actions et raccourcis** (palette, éditeur) :
```rust
cx.all_action_names() -> &[&'static str]                                   // "namespace::Name" (alias dépréciés inclus)
cx.build_action(name, None) -> Result<Box<dyn Action>, ActionBuildError>   // Err pour données obligatoires et pour `no_json`
cx.action_documentation() -> &FxHashMap<&'static str, &'static str>        // docs `///`
cx.action_deprecation_messages(); cx.deprecated_actions_to_preferred_actions()
cx.action_schemas(&mut SchemaGenerator) / cx.action_schema_by_name(name, ..)   // JSON Schema par action : validation / complétion du fichier
gpui::generate_list_of_all_registered_actions()                            // MacroActionData { name, type_id, build, documentation, .. }
window.available_actions(cx) -> Vec<Box<dyn Action>>                       // actions disponibles pour l'élément focus
window.is_action_available(&action, cx) ; cx.is_action_available(&action)
window.bindings_for_action(&action) -> Vec<KeyBinding>                      // effectifs pour le focus courant (contexte + non masqués) ; dernier = prioritaire
window.highest_precedence_binding_for_action(&action) -> Option<KeyBinding>
window.bindings_for_action_in(&action, &FocusHandle) ; ..._in_context(&action, KeyContext)
window.keystroke_text_for(&action, cx) -> String                           // ex. "⌘K", sinon le nom de l'action
window.possible_bindings_for_input(&[Keystroke]) ; window.pending_input_keystrokes()   // chord en cours
cx.key_bindings() -> Rc<RefCell<Keymap>> ; Keymap::{bindings(), bindings_for_action(&action), all_bindings_for_input(&[Keystroke]), version() -> KeymapVersion}
```
`all_action_names()` inclut toutes les actions internes (`ui::*`, `root::*`, `input::*`, `dock::*`, `zed::NoAction`, ...) : filtrer par namespace `nyris::` ou, mieux, tenir un
**registre de commandes Nyris** (id, libellé, action, mots-clés, catégorie) comme source de vérité de la palette ; les bindings viennent de `Keymap::bindings_for_action`
(toutes sources, sans filtre de focus : à préférer pour l'éditeur) ou de `window.bindings_for_action` (filtré par le contexte courant : à préférer pour la palette/les tooltips).

**Enregistrer une frappe** (éditeur) : pas de widget. Primitives : `cx.intercept_keystrokes(|ev: &KeystrokeEvent, window, cx| { ..; cx.stop_propagation(); })`
(déclenché AVANT la résolution des actions ; `stop_propagation` empêche le dispatch ; `KeystrokeEvent { keystroke, input_preference, action: Option<Box<dyn Action>>, .. }`),
ou `.capture_key_down(|ev: &KeyDownEvent, ..|)` sur un élément. Un modificateur seul arrive à son relâchement (`key: "shift"|"control"|"alt"|"platform"|"function"`).
Sérialiser : `Keystroke::unparse(os)` / `KeybindingKeystroke::unparse(os)` (écrit `cmd-k`, `ctrl-shift-p`). Afficher : `Keystroke::display(os)` / `KeybindingKeystroke::display(os)` -> `KeystrokeDisplay`
(Display ; macOS `^ ⌥ ⌘ ⇧` + touche, Windows `ctrl-`/`⊞`, ...) ; `Kbd::format` (gpui-component) rend les glyphes macOS dans l'ordre ⌃⌥⇧⌘.

---------------------------------------------------------------------------------------------------

## 5. Chrome de fenêtre macOS

gpui 0.3.0 (`R/gpui-0.3.0/src/platform.rs`) :
```rust
pub struct TitlebarOptions { pub title: Option<SharedString>, pub appears_transparent: bool, pub traffic_light_position: Option<Point<Pixels>> }
WindowOptions { titlebar: Option<TitlebarOptions>, app_owns_titlebar_drag: bool /* macOS : l'app gère le drag de sa barre */,
  window_bounds, focus, show, kind, is_movable, is_resizable, is_minimizable, window_min_size: Option<Size<Pixels>>,
  window_background: WindowBackgroundAppearance /* Opaque | Transparent | Blurred.. */, window_decorations: Option<WindowDecorations> /* Server|Client, Linux */, app_id, display_id, .. }
Window::{start_window_move(), zoom_window(), titlebar_double_click(), set_native_titlebar_visibility(bool), show_window_menu(pt), window_decorations(), window_bounds()}
```
gpui-component fournit **`TitleBar`** (`R/gpui-component-1.0.0/src/title_bar.rs`) : `TITLE_BAR_HEIGHT = 34px`, padding gauche 80px sur macOS (place des feux), min/max/fermer dessinés
sur Windows/Linux (`.window_controls(false)` pour les masquer), accepte des enfants (`TitleBar::new().child(..)`), gère drag et double-clic.
```rust
TitleBar::title_bar_options() -> TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(9.), px(9.))) }
TitleBar::window_options() -> WindowOptions { titlebar: Some(title_bar_options()), app_owns_titlebar_drag: true, ..Default::default() }
// usage : WindowOptions { window_bounds: .., window_min_size: Some(..), ..TitleBar::window_options() }
```
Position des feux = `traffic_light_position` (px depuis le coin haut-gauche), à régler avec la hauteur de notre barre. Couleurs : `cx.theme().title_bar`, `title_bar_border`.
Fenêtres décorées côté client (Linux) : `window_border::{WindowBorder, window_corner_radii}` + `Theme::window_radius`.

---------------------------------------------------------------------------------------------------

## 6. Polices

API exacte (`R/gpui-0.3.0/src/text_system.rs:304`) :
```rust
cx.text_system().add_fonts(vec![
    std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Regular.ttf").as_slice()),
    std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").as_slice()),
]).expect("polices");                                    // Result<()>
cx.text_system().all_font_names() -> Vec<String>          // vérifier le nom de famille interne
```
- À faire **avant la première frame** (invalide les caches). Sur macOS (`gpui_platform_apple/src/text_system.rs:280`) : `Cow::Borrowed` -> `CGDataProvider::from_slice` sans copie ; `Cow::Owned` -> `Handle::from_memory`.
  Un élément = un fichier (une graisse/style) : charger chaque graisse (Regular, Medium, SemiBold, Bold, Italic...). Préférer des TTF/OTF statiques aux polices variables (non garanties).
- Le nom de famille à utiliser est le nom **interne** de la police, pas le nom de fichier.
- Brancher dans le thème : `Theme::update(cx, |t| { t.font_family = "Geist".into(); t.mono_font_family = "JetBrains Mono".into(); t.font_size = px(14.); })`, ou `"font.family"`, `"mono_font.family"`, `"font.size"`, `"mono_font.size"` dans le JSON de thème. Hors thème : `div().font_family("JetBrains Mono")`.
  Le terminal lira `cx.theme().mono_font_family`.
- gpui-kit n'embarque **aucune police**. Défauts : `.SystemUIFont` (SF Pro) et `Menlo` (repli automatique si absent).
- Geist et JetBrains Mono : OFL-1.1 : joindre texte OFL + copyright dans `LICENSES/` et `THIRD_PARTY_NOTICES.md` ; ne pas vendre la police seule ni la renommer.

---------------------------------------------------------------------------------------------------

## 7. Compatibilité, dépendances, features, MSRV

Test fait : copie du workspace Nyris avec son `Cargo.lock`, `gpui-kit = "1.0.0"` ajouté à `nyris-app`, `cargo fetch` (aucun build) :
- **Aucune version existante n'a changé** (`tokio 1.54.2`, `gpui 0.3.0`, `rusqlite 0.44.0` / `libsqlite3-sys 0.41.0`, `sha2 0.11.3` inchangés). Aucun conflit `links`.
- Lockfile : 708 -> 866 paquets (incluant les optionnels de toutes plateformes). Graphe compilé pour `aarch64-apple-darwin` (`cargo tree -p nyris-app -e normal`) : **305 -> 407 crates (+102)**.
- Doublons sans gravité : `jiff 0.2.46` (gpui) et `1.1.1` (gpui-base/component), `objc2 0.5/0.6`, `itertools 0.11/0.14/0.15`, `hashbrown`, `bitflags 1/2`.
- Ajouts notables : `notify 9.0.0` (+`xxhash-rust`), `markdown 1.0.0`, `html5ever 0.27`, `markup5ever_rcdom`, `lsp-types 0.97`, `ropey =2.0.0-beta.1`, `rust-i18n 4.2`, `smol 2`, `regex`, `similar`, `schemars 1`, `sys-locale`, `unicode-bidi`, `enum-iterator`, `rust-embed 8.14`, `core-text`, `objc2-app-kit 0.3`.
- **Ne pas activer `gpui-fast`**. Laisser `default` (ou `default-features = false, features = ["gpui-pre","component","assets","x11"]`). `web-threads` n'a d'effet que sur wasm. `tree-sitter*`, `syntect`, `speech`, `decimal` : inutiles pour J1.
  Le module `inspector` est compilé en debug de toute façon. `test-support` (dev-dependency) active `#[gpui_kit::test]`, `TestAppContext`, `gpui_kit::test::{TestWindowExt, ..}` : tests UI headless utiles pour la palette et le keymap.
- Macros : `gpui_kit::Action` / `gpui_kit::actions!` viennent de `gpui-pre-macros 0.3.16` (expansion via le crate `gpui_kit`, commentaire de `lib.rs`), `gpui::actions!` de `gpui-macros 0.3.0` (expansion via `::gpui`). Utiliser l'une ou l'autre
  dans nyris-app (déduit : même crate `gpui` derrière, donc même registre d'actions) ; garder `gpui::actions!` comme en J0 pour ne pas mélanger.
- `smol 2` (gpui-component) coexiste avec le pont `gpui_tokio.rs` : aucune dépendance de gpui-kit sur tokio.
- **MSRV** : aucun `rust-version` dans gpui-kit/-component/-base/-assets ni dans gpui ; édition **2024** (>= 1.85) ; README gpui : "GPUI makes no guarantees about a minimum supported Rust version ... tracks the latest stable". Nyris épingle `1.100.1` (installé) : OK.
- À surveiller : `rust-embed` sans `debug-embed` (Q1) ; thème initial clair (Q2) ; `gpui_component::init` avant toute fenêtre (plugin Root enregistré à l'init).

---------------------------------------------------------------------------------------------------

## 8. Licences

| Élément | Licence |
|---|---|
| gpui-kit, gpui-component, gpui-base, gpui-kit-assets (code) | **Apache-2.0** (champ `license` des Cargo.toml ; `LICENSE-APACHE` dans gpui-base et gpui-component). Texte de la doc du site : CC BY 4.0 (sans incidence) |
| gpui 0.3.0 | Apache-2.0 |
| Icônes Lucide (1818 SVG) | ISC (Copyright 2026 Lucide Icons and Contributors) ; icônes dérivées de Feather : MIT (Cole Bemis). Fichier : `gpui-kit-assets-1.0.0/LICENSE-LUCIDE` |
| 12 icônes "GPUI Kit" retenues | pas de licence séparée annoncée ; couvertes par l'Apache-2.0 du crate (dont `github.svg`, marque tierce : éviter) |
| Polices | **aucune** embarquée. Geist / JetBrains Mono : OFL-1.1 (à ajouter par nous) |
| Loader de keymap de Zed (`settings::KeymapFile`) | **GPL-3.0-or-later** : exclu, à écrire de zéro |

Audit des licences du graphe macOS (`cargo tree -f '{p}|{l}'`), nouvelles crates vs baseline J0 : tout est MIT / Apache-2.0 / Unlicense OR MIT / Zlib / Unicode-3.0 / BSD-3-Clause, sauf :
`enum-iterator` + `enum-iterator-derive` **0BSD** (dans la liste autorisée), `notify 9.0.0` **CC0-1.0** (autorisé), `encoding_rs` `(Apache-2.0 OR MIT) AND BSD-3-Clause` (autorisé),
`xxhash-rust 0.8.21` **BSL-1.0** (Boost, permissive mais **absente de la liste de `THIRD_PARTY_NOTICES.md`** : à ajouter ou à autoriser explicitement ; tirée par `notify`).
Aucune GPL/LGPL/AGPL ni nouvelle MPL-2.0.

---------------------------------------------------------------------------------------------------

## Résumé des points qui changent le plan

1. **Palette de commandes déjà fournie** (`command::Command`), mais filtre sous-chaîne seulement (fuzzy : `filterable(false)` + `on_query`) et `CommandItem::action` dispatche depuis le focus du Dialog, hors arbre applicatif, ce qui casse aussi l'affichage des raccourcis de contexte : capturer le `FocusHandle` de l'app avant d'ouvrir le dialog, dispatcher avec `FocusHandle::dispatch_action`, résoudre les `Kbd` avec `window.bindings_for_action_in(.., &app_focus)` (déduit, à tester en headless).
2. **Aucun loader `keybindings.json` réutilisable** : celui de Zed est GPL ; à écrire (`cx.build_action`, `KeyBindingContextPredicate::parse`, `KeyBinding::load`, `Keystroke::parse_with_os`) avec hot reload (`notify 9` déjà dans l'arbre). Piège : `clear_key_bindings` efface aussi les raccourcis internes des composants : snapshotter `cx.key_bindings().borrow().bindings()` après init.
3. **Aucun widget d'enregistrement de raccourci** : éditeur à construire (`cx.intercept_keystrokes` + `Keystroke::display`) ; `Kbd` n'affiche que la 1re frappe d'un chord.
4. **Racine de fenêtre obligatoire = `Root`** : migrer `cx.open_window` (J0) vers `gpui_kit::open_window` (ou `Root::new`), sinon panique au premier dialog/toast/tooltip.
5. **Thème** : démarre en clair, aucune synchro OS automatique (`Theme::sync_system_appearance` + `observe_window_appearance` à câbler) ; **les couleurs posées via `Theme::update` sont effacées à chaque `Theme::change`** (`ThemeColor::apply_config` réécrit les 140 champs) : les jetons J1 doivent être des `ThemeConfig` clair/sombre enregistrés dans `ThemeRegistry` (JSON embarqué ou construit en code) ; format JSON + `ThemeRegistry::watch_dir` (hot reload) existent ; pas de palette ANSI ni de jetons applicatifs : `Global` Nyris recalculé sur `observe_global::<Theme>`.
6. **Icônes** : `Assets` = 101 icônes seulement ; le reste via `icon_assets!` ou `AllAssets` (+1 Mio) ; source composée à écrire pour nos SVG ; `Assets::load` renvoie `Err` si absent ; `rust-embed` lit le disque en debug.
7. **Polices** : `add_fonts` OK (zéro copie en `Cow::Borrowed`), rien d'embarqué ; OFL à documenter.
8. **Dépendances** : +102 crates, aucune régression de version (tokio 1.54.2 inchangé) ; seul point de politique de licence : `xxhash-rust` BSL-1.0 via `notify`.
