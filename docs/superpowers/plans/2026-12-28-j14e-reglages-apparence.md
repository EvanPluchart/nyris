# J14e — Fenêtre Réglages, apparence et thèmes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de la chaîne de sortie (spec §10.1). Part de J14a fusionné ; tourne en parallèle de J14b, J14d,
J14g. J14f, J14i et J14k l'attendent. Numéros : table de `2026-12-28-j14a-socle.md` (`Request` 398, `Response` 186,
`AppCommand` 41, capacité `themes.catalog.v1`).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14E`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « une fenêtre Réglages avec recherche sur toutes les pages, l'apparence que le propriétaire avait dans Orca,
les thèmes VS Code d'OpenVSX et la publication d'un thème » (spec §5.9, §5.10, §5.12).

**Architecture :**
- **App** : `crates/nyris-app/src/settings_window/{mod.rs,pages.rs,rows.rs,search.rs,nav.rs,appearance.rs,
  themes_import.rs,statuses.rs,quick_commands.rs,publish.rs}` (la fenêtre de J1 grandit ; `keybindings.rs` garde son
  éditeur) ; `palette/` (entrées du registre dans ⌘K) ; `nyris-ui` : `appearance.rs` (accent, densité, police, teinte,
  image de fond), `zoom.rs` (facteur de densité composé), `tokens.rs` (accent réglable).
- **Démon** : `crates/nyris-daemon/src/themes/{mod.rs,openvsx.rs,vsix.rs,jsonc.rs,convert.rs}` (recherche, téléchargement,
  lecture du `.vsix`, conversion) ; usage `OpenVsx` de `net`.
- **Protocole** : section `// J14e (themes.catalog.v1)` de `settings.proto` ; `Request` 398 `theme_catalog_op`,
  `Response` 186 `theme_catalog` ; `AppCommand` 41 `settings_open` (`cli.proto`, J8a).
- **CLI** : `nyris settings open [<page>] [--query <t>]`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` ; **crate neuf `zip`** (MIT ; lecture seule ici,
`default-features = false`, `deflate` par `flate2` au lock) ; `serde_json` ; `objc2-app-kit` 0.2 (icône du Dock).

**Spec :** §2 objectif 5 ; §3.6 ; §5.9 ; §5.10 ; §5.12 ; §5.2 (registre) ; §5.24 lignes J14e ; §6 (recherche < 4 ms) ;
§7 (fenêtre Réglages) ; §8 (archives) ; §9 (`settings_search_*`, `vscode_theme_convert_golden`,
`vsix_rejects_traversal`) ; §11.1 l. 773, 774, 778, 793 ; §11.2 (J1 §5.2, §8 ; J2 §8 ; J3d statuts ; J2c1 commandes
rapides) ; §12 Rulings 25, 26.

**Sources (MIT) :** Orca `aa011193` : `src/renderer/src/components/settings/` (liste et ordre des pages),
`search/{settings-search,settings-search-fuzzy,setting-labels}.ts` (paliers, Damerau-Levenshtein ≤ 1 dès 4 lettres,
2 Kio, diacritiques), `src/shared/settings/global-settings-types.ts` (`leftSidebarAppearanceMode`, `leftSidebarTintColor`,
`leftSidebarTintOpacity`, `appIcon`, `appFontFamily`). T3Code (`apps/web/src/openVsxThemes.ts`, via `docs/features.md`
l. 76 seulement : pas de code lu).

## Amendements de la relecture (spec §14, font foi sur les tâches)

- **R14** : l'AppCommand 41, l'énumération `Page`, la navigation, `open_settings` et `register_block` sont faits par **J14a** (tâche 5 bis) : la tâche 1 ne garde que `themes.catalog.v1` ; la tâche 2 ne garde que les **lignes générées** (`rows.rs`) ; la tâche 9 est faite par J14a (supprimée ici) ; la tâche 4 garde la navigation **par la recherche** et les verrous.
- **R28** : police appliquée = `ui_font_size × zoom` (base `rem`) ; densité = facteur sur les seules hauteurs de ligne et marges passées par `zoom::scaled` (liste des composants touchés écrite dans `nyris-ui/src/appearance.rs`) ; les espacements `rem` de gpui-kit n'en dépendent pas ; test `density_scales_lists_not_terminal` inchangé, `density_does_not_touch_rem`.
- **R29** : icône de fenêtre : X11 `WindowOptions.icon`, Windows `WM_SETICON` sur le `HWND` (raw-window-handle), macOS Dock (`objc2-app-kit` **0.3**) ; Wayland : sans objet (icône du `.desktop`) ; test `window_icon_per_platform` (sans tête : la fonction choisie par plateforme).
- **R8, R9** : les lignes lisent le registre partagé de `nyris_runtime::settings_registry` et écrivent par nom pointé.
- **R39** : `Page` n'a pas de variante pour les pages d'Orca placées ailleurs (spec R39) ; le test `orca_pages_all_placed` lit la table de R39.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → (5 ∥ 6) → 7 → 8 → 9 → 10**. 5 (apparence, `nyris-ui`) et 6 (OpenVSX, démon) sont disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{settings,cli,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | app | 2, 3, 4 | `settings_window/{mod,pages,rows,search,nav}.rs`, `palette/*` |
| 3 | ui | 5 | `nyris-ui/src/{appearance,zoom,tokens,contrast}.rs`, `settings_window/appearance.rs` |
| 3 | démon | 6 | `nyris-daemon/{Cargo.toml,src/themes/*}`, `net/hosts.rs` |
| 4 | app | 7, 8 | `settings_window/{themes_import,publish,statuses,quick_commands}.rs` |
| 5 | CLI | 9 | `nyris-cli/src/settings.rs` |
| 6 | seule | 10 | accessibilité, bout en bout, `features.md` |

## Global Constraints

- **Pages** : énumération fermée `Page` de la spec §5.12, ordre exact ; « une page dont la capacité manque au démon est
  masquée, et absente des résultats ».
- **Lignes** générées depuis le registre (J14a) : « libellé, description en texte atténué, contrôle, bouton « Rétablir »
  quand la valeur diffère du défaut, mention « Géré par votre organisation » quand la clé est verrouillée ; changer un
  contrôle appelle `SettingsPatch` ; erreur → le contrôle revient et la ligne dit l'erreur ».
- **Recherche** : valeurs d'Orca de la spec §5.9, mot pour mot (paliers 900/850/800, 700/650/600, 500/450/400, 100,
  80/60/40 ; 2 Kio ; 8 mots ; Damerau-Levenshtein ≤ 1 dès 4 lettres) ; surlignage 1 s en fond d'information, **jamais
  ambre** ; Échap vide puis ferme.
- **Accent** : « remplace la valeur de l'ambre, jamais ses usages » ; refusé sous 3:1 sur le fond de la barre.
- **Densité** : 0,85 / 1 / 1,15, composée avec le zoom **dans `zoom::scaled`** ; le terminal garde sa grille.
- **Image de fond** : PNG, JPEG, WebP, 8 Mio, copiée dans `<NYRIS_HOME>/appearance/`, opacité 0 à 15 %, jamais derrière
  le terminal ni l'éditeur, retirée en mode sans échec.
- **OpenVSX** : `.vsix` ≤ 25 Mio ; entrées `extension/package.json` et `contributes.themes[*].path` seulement ; `..`,
  absolu, lien → refus ; 2 000 entrées, 50 Mio décompressés, taux > 100 → refus ; noms assainis ; licence montrée avant
  l'import.
- **Publier un thème** : rien n'est envoyé par Nyris.
- Fenêtre 1100 × 720 par `zoom::scaled` ; textes français ; Atelier.
- Portes de J14a ; porte Windows pour la tâche 6 ; aucun réseau réel (faux `curl`) ; tests de l'app sans tête.

## Review Focus

1. **Aucun chemin d'un `.vsix` ne sort du dossier temporaire** ; une bombe de compression est refusée. → tâche 6
   (`vsix_rejects_traversal`, `vsix_rejects_zip_bomb`).
2. **Les paliers d'Orca sont tenus** (titre de page exact avant entrée, faute de frappe en dernier) et la recherche
   reste sous 4 ms pour 1 500 entrées. → tâche 3 (`settings_search_tiers`, `settings_search_bench`).
3. **Un accent ne colore jamais autre chose que les quatre usages de l'ambre.** → tâche 5
   (`accent_only_replaces_amber_uses`).
4. **Une clé verrouillée ne peut pas être changée depuis la fenêtre**, et le lecteur d'écran le dit. → tâche 4
   (`locked_row_disabled_and_announced`).

---

### Task 1 : contrat `themes.catalog.v1` et `settings_open`

**Files :** Modify `proto/nyris/v1/{settings.proto,cli.proto,daemon.proto}`, `nyris-protocol`, `client.rs`, `server.rs` ;
Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `ThemeCatalogOp { oneof op { ThemeSearch search = 1; ThemeImport import = 2; ThemeExportPlugin export = 3;
  } }` ; `ThemeSearch { string query = 1; uint32 page = 2; }` ; `ThemeImport { string namespace = 1; string name = 2;
  string version = 3; bool accept_license = 4; }` (opération longue : réponse `OperationStarted`, fin `OperationDone`) ;
  `ThemeExportPlugin { string theme = 1; string dir = 2; }` ; `CatalogItem { string namespace = 1; string name = 2;
  string version = 3; string display_name = 4; string description = 5; string license = 6; uint64 downloads = 7; string
  icon_url = 8; }` ; `ThemeCatalog { repeated CatalogItem items = 1; uint32 total = 2; repeated string written = 3; }` ;
  `cli.proto` : `AppCommand` 41 `SettingsOpen settings_open` (`SettingsOpen { string page = 1; string query = 2; string
  action = 3; }`) ; `daemon.proto` : 398, 186 ; `CAP_THEMES_CATALOG`.
- [ ] **Step 0 :** `cli.proto` existe (J8a) et 40–41 libres dans `AppCommand` ; sinon table de J14a.
- [ ] **Step 1 : tests rouges** : `theme_catalog_roundtrip`, `settings_open_app_command_roundtrip`,
  `theme_catalog_needs_cap`. **Step 2–4 :** → FAIL ; écrire ; → PASS ; portes. **Step 5 :** commit « protocole :
  themes.catalog.v1 et settings_open ».

### Task 2 : fenêtre à pages, navigation, lignes générées

**Files :** Modify `crates/nyris-app/src/settings_window/mod.rs` ; Create `settings_window/{pages.rs,rows.rs,nav.rs}` ;
Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `APP_ENTRIES`, `client.settings_registry`, `SettingsDoc.locked_keys`, `menus::save_settings` (J14a), capacités
  du démon.
- Produces : `pub enum Page { General, Appearance, Terminal, Editor, Chat, Agents, Accounts, Git, Projects, Project,
  Shortcuts, Notifications, Voice, Network, Updates, Secrets, Privacy, Permissions, Diagnostics, Windows, Mcp, Skills,
  Plugins, Experimental }` (ordre de la spec ; `Section` de J1 devient un alias déprécié vers `Page`) ; `fn
  visible_pages(caps, os) -> Vec<Page>` ; `open_settings(page: Page, cx)` ; `rows::row_for(entry, value, locked) ->
  impl IntoElement` (interrupteur, liste, champ borné, couleur, chemin, liste éditable) ; blocs faits main : Raccourcis
  (J1), et une fonction d'enregistrement `register_block(page, fn)` pour les plans suivants ; fenêtre 1100 × 720.
- [ ] **Step 1 : tests rouges** : `pages_in_spec_order` ; `page_hidden_without_capability` ; `row_resets_to_default` ;
  `row_error_reverts_control` ; `open_settings_brings_window_front` (deux ⌘, rapprochés → une fenêtre, règle de J1).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : pages et lignes générées ».

### Task 3 : recherche (paliers d'Orca) et ⌘K

**Files :** Create `crates/nyris-app/src/settings_window/search.rs` ; Modify `crates/nyris-app/src/palette/mod.rs` ;
Test : `#[cfg(test)]`.

**Interfaces :** `pub fn normalize(q: &str) -> Option<String>` (minuscules, diacritiques retirés par décomposition NFD
de `unicode-normalization` **si au lock**, sinon table maison des lettres latines ; > 2 Kio → `None`) ; `pub fn
settings_search(entries: &[SearchEntry], query: &str) -> Vec<Hit>` (`Hit { entry_id, page, score }`, triés) ; `fn
damerau_levenshtein_le1(a, b) -> bool` ; mots-clés dans les deux langues ; ⌘K : la palette ajoute un fournisseur
« Réglages : <titre> » qui ouvre la fenêtre sur l'entrée.
- [ ] **Step 1 : tests rouges** : `settings_search_tiers` (une entrée par palier, ordre attendu) ;
  `settings_search_typo_needs_4_letters` ; `settings_search_strips_diacritics` (« securite » trouve « Sécurité ») ;
  `settings_search_bilingual_keywords` (« proxy » trouve « Mandataire ») ; `settings_search_caps_2kib` ;
  `settings_search_8_words` ; `settings_search_bench` (1 500 entrées, < 4 ms par requête sur la machine de test, marqué
  `#[ignore]` hors tâche 10) ; `palette_lists_settings`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : recherche ».

### Task 4 : navigation par la recherche, verrous, liens

**Files :** Modify `settings_window/{mod.rs,nav.rs,rows.rs}`, `crates/nyris-app/src/daemon_link.rs` (AppCommand 41) ;
Test : `#[cfg(test)]`.

**Interfaces :** la navigation de gauche ne montre que les pages qui ont un résultat, avec leur nombre ; ↑ ↓ parcourent ;
Entrée ouvre, fait défiler, surligne 1 s ; Échap vide puis ferme ; ligne verrouillée désactivée, « Géré par votre
organisation » lu ; AppCommand 41 → `open_settings(page, query, action)` ; `action` est transmise au bloc de la page
(`set:<nom>` pour Secrets, J14d).
- [ ] **Step 1 : tests rouges** : `search_filters_nav_with_counts` ; `enter_scrolls_and_highlights_not_amber` ;
  `escape_clears_then_closes` ; `locked_row_disabled_and_announced` ; `app_command_opens_page_with_query`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : navigation, verrous,
  liens ».

### Task 5 : apparence (thème par nom, accent, densité, police, icône, teinte, image de fond)

**Files :** Modify `crates/nyris-ui/src/{appearance.rs,zoom.rs,tokens.rs,contrast.rs}`, `crates/nyris-app/src/
settings_window/appearance.rs`, `crates/nyris-app/src/main.rs` (icône du Dock) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : clés `appearance.theme_light`, `appearance.theme_dark`, `appearance.accent` (`#rrggbb` ou vide),
  `appearance.density` (`compacte` | `normale` | `aérée`), `appearance.ui_font_family`, `appearance.ui_font_size` (12–16),
  `appearance.app_icon` (`défaut` | `monochrome-sombre` | `monochrome-clair`), `appearance.sidebar_mode`
  (`thème` | `claire` | `sombre`), `appearance.sidebar_tint` (couleur), `appearance.sidebar_tint_opacity` (0–40),
  `appearance.background_image` (nom de fichier dans `appearance/`), `appearance.background_opacity` (0–15),
  `appearance.background_blur` (bool) — toutes au registre (J14a) ;
  - `nyris-ui` : `pub fn apply_accent(theme: &mut Theme, accent: Hsla)` (remplace le jeton d'accent et ses dérivés
    **seulement**) ; `pub fn density_factor(d: Density) -> f32` ; `zoom::scaled(px)` = `px × zoom × densité` pour les
    espacements et hauteurs de lignes de liste (une fonction `scaled_text` garde le texte au seul zoom) ; `contrast::
    accent_ok(accent, sidebar_bg) -> bool` (≥ 3:1) ;
  - icônes : `assets/brand/icons/{defaut,monochrome-sombre,monochrome-clair}.{icns,png}` (dessinées depuis le logo de
    J1) ; macOS `NSApplication.setApplicationIconImage` ; Windows et Linux : icône des fenêtres ;
  - image de fond : copie (≤ 8 Mio, format vérifié par signature d'octets), flou fait au chargement, peinte sous les
    panneaux de la fenêtre principale seulement.
- [ ] **Step 1 : tests rouges** : `accent_only_replaces_amber_uses` (rendu des jetons : seuls focus, non-lu, setup,
  ligne de dépôt changent) ; `pale_accent_refused` ; `density_scales_lists_not_terminal` ; `ui_font_size_bounds` ;
  `background_image_too_big_refused` ; `background_never_under_terminal` ; `sidebar_tint_opacity_bounds` ;
  `theme_by_name_for_each_mode`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Apparence : accent, densité, police,
  icône, teinte, fond ».

### Task 6 : OpenVSX dans le démon (recherche, `.vsix`, conversion)

**Files :** Create `crates/nyris-daemon/src/themes/{mod.rs,openvsx.rs,vsix.rs,jsonc.rs,convert.rs}` ; Modify
`crates/nyris-daemon/{Cargo.toml,src/server.rs,src/net/hosts.rs}` ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/themes.rs` (fixtures : petits `.vsix` construits par le test, thèmes VS Code d'exemple MIT
écrits à la main).

**Interfaces :**
- Produces : `openvsx::search(query, page) -> Result<Vec<CatalogItem>, v1::Error>` (API de recherche GET
  `https://open-vsx.org/api/-/search?category=Themes&query=…&offset=…&size=20`) ; `openvsx::download(ns, name,
  version, dest)` (URL de fichier de l'API, ≤ 25 Mio) ; `vsix::read_themes(path) -> Result<Vec<VsThemeFile>, VsixError>`
  (règles de la spec) ; `jsonc::strip(&str) -> String` ; `convert::convert(&Value) -> Result<NyrisTheme, ConvertError>`
  (table `colors` → jetons de l'UI dans `convert.rs`, `terminal.ansi*` → palette ; `tokenColors` → captures tree-sitter
  de J9, la portée la plus longue gagne) ; écriture `themes/<nom assaini>.json` et `terminal-themes/<nom>.json` ;
  `ThemeExportPlugin` écrit un plugin au profil `data` de J8e (manifeste du plugin, thème) dans le dossier choisi ;
  usage `OpenVsx` : hôtes `open-vsx.org` et son stockage (Step 0 : relevé sur une vraie réponse de l'API, noté).
- [ ] **Step 1 : tests rouges** : `vsix_rejects_traversal` (`../../x`, `/etc/x`, lien) ; `vsix_rejects_zip_bomb` ;
  `vsix_rejects_too_many_entries` ; `vsix_reads_only_declared_themes` ; `jsonc_strips_comments_and_trailing_commas` ;
  `vscode_theme_convert_golden` (deux thèmes d'exemple → JSON Nyris attendu) ; `theme_name_sanitized` ;
  `openvsx_search_parses_page` (faux `curl`) ; `license_required_before_import`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : thèmes
  OpenVSX ».

### Task 7 : app — importer un thème VS Code, publier un thème

**Files :** Create `settings_window/{themes_import.rs,publish.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :** dialogue « Importer un thème VS Code… » (recherche, liste, licence, « Importer », progression par
`OperationProgress`) ; aperçu en direct du thème importé ; « Exporter en plugin… » (sélecteur de dossier) ; « Proposer
au catalogue » ouvre l'URL de nouvelle pull request du catalogue officiel (J8 §5.12) dans le navigateur.
- [ ] **Step 1 : tests rouges** : `import_dialog_shows_license_first` ; `import_progress_then_selectable` ;
  `export_plugin_calls_daemon` ; `propose_opens_browser_only`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Apparence : importer et publier un
  thème ».

### Task 8 : éditeur des statuts, commandes rapides, page Terminal

**Files :** Create `settings_window/{statuses.rs,quick_commands.rs}` ; Modify `settings_window/pages.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :** statuts : liste `workspace_statuses` de `settings.json` (forme de J3d) : ajouter, renommer, couleur
(jetons, **jamais l'ambre**), icône (liste de J1), ordre (glisser, Alt-↑/↓) ; retrait d'un statut utilisé → « Remplacer
par… » (le démon change les espaces par `WorkspaceUpdate`) ; commandes rapides (`quick_commands`) : nom, commande,
dossier, ordre ; page Terminal : entrées du registre (police, curseur, shell, arguments, shell Windows, défilement,
OSC 52), plus les emplacements réservés « Citer les chemins selon » (J14j) et « ConPTY » (J14j, Windows).
- [ ] **Step 1 : tests rouges** : `status_editor_never_offers_amber` ; `remove_used_status_asks_replacement` ;
  `quick_commands_reorder_patches_once` ; `terminal_page_lists_registry_entries`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : statuts, commandes
  rapides, Terminal ».

### Task 9 : CLI `nyris settings open`

**Files :** Modify `crates/nyris-cli/src/settings.rs`, guide `settings.md` ; Test : `crates/nyris-cli/tests/settings.rs`.

**Interfaces :** `nyris settings open [<page>] [--query <t>]` → AppCommand 41 ; page inconnue → code 2 avec la liste.
- [ ] **Step 1 : tests rouges** : `cli_settings_open_sends_app_command`, `cli_settings_open_unknown_page_exit_2`.
- [ ] **Step 2–4 :** → FAIL ; écrire ; → PASS. **Step 5 :** commit « CLI : settings open ».

### Task 10 : accessibilité, bout en bout, `features.md` (seule)

- [ ] **Step 1 :** accessibilité (spec §7) : champ nommé « Rechercher dans les réglages » ; résultats annoncés avec
  nombre et position ; chaque contrôle avec libellé et description ; navigation de gauche en liste ; Tab dans l'ordre
  visuel ; tests `settings_a11y_*` (arbre AccessKit de la fenêtre sans tête).
- [ ] **Step 2 :** banc `settings_search_bench` (une mesure, notée dans le commit).
- [ ] **Step 3 :** `docs/features.md` : l. 773, 774, 778, 793 `[x]` ; l. 71, 76, 85, 149 annotées « fait (J14e) » ;
  `THIRD_PARTY_NOTICES.md` : fichiers d'Orca repris, `zip`.
- [ ] **Step 4 :** portes complètes. **Step 5 :** commit « J14e : accessibilité et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Libellés et mots-clés du registre au catalogue de traduction | J14i |
| Blocs des pages Secrets, Mises à jour, Confidentialité, Autorisations, Diagnostics, Réseau, Windows, Voix, Hébergeurs | J14d, J14c, J14g, J14h, J14j, J14m, J14n (par `register_block`) |
| Pages des jalons J10 à J13 | leur plan ou J14k |
| Import d'Orca depuis la page Général | J14f |

## Self-review

- **Couverture** : §5.9 → 2, 3, 4, 9 ; §5.10 → 5, 6, 7, 8 ; §5.12 → 2 ; §7 → 10 ; §9 → 3, 6.
- **Types** : `Page` (T2) consommé par tous les plans suivants ; `register_block` (T2) seul point d'entrée des blocs faits
  main ; `SearchEntry` (T3) construit depuis `Entry` de J14a.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
