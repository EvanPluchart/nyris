# J14c — Fenêtre Réglages, recherche, apparence : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**. J14c (11 tâches) part de
`j3-projets` **après la fusion de J14b** et avance en parallèle de J14e. Le second fusionné des deux garde les lignes
des deux dans les fichiers listés par la table de J14a (« À la fusion de deux plans parallèles »). Numéros, codes,
portées et **Global Constraints** : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** une seule fenêtre Réglages (⌘,) réunit toutes les pages des jalons précédents, avec une recherche sur toutes
les entrées, reprise aussi dans ⌘K. Les pages qui n'existaient que comme fichier sont dessinées. L'apparence se règle :
thème par nom, accent, densité, police d'UI, icône d'app, teinte de la barre de gauche, image de fond. Un thème se
publie, et un thème VS Code s'importe d'OpenVSX. Un chemin collé est cité selon le vrai shell du terminal.

**Architecture :**
- **App** (`crates/nyris-app/src/settings_window/`) :
  - `mod.rs` : `Section` devient un `PageId` ; navigation, recherche, masquage par capacité, réglages verrouillés ;
  - `registry.rs` (le `settings_registry.rs` de la spec, rangé dans ce dossier) : tableau statique des entrées ;
  - `search.rs` : fonction pure ;
  - une page par fichier : `general.rs`, `appearance.rs` (agrandie), `terminal.rs`, `quick_commands.rs`,
    `notifications.rs`, `hosts.rs`, `keybindings.rs` (existante), et les pages des jalons J2 à J14b déplacées ici
    telles quelles ;
  - `crates/nyris-app/src/appearance/{mod.rs,accent.rs,density.rs,icon.rs,background.rs,publish.rs,vscode_import.rs}`.
- **nyris-ui** : `tokens.rs`, `contrast.rs` (accent et ses dérivés), `density.rs` (facteur d'espacement), `fonts.rs`
  (police d'UI).
- **Démon** :
  - `crates/nyris-daemon/src/settings_registry.rs` : entrées des réglages qu'il tient ;
  - `crates/nyris-daemon/src/openvsx/{mod.rs,vsix.rs,jsonc.rs,convert.rs}` : recherche, téléchargement, lecture du
    `.vsix`, conversion ;
  - `terminals/` : `shell_kind`.
  Le démon convertit et rend le JSON du thème. **L'app seule écrit `themes/`**, comme elle seule écrit
  `settings.json` (J10 §5.6).
- **CLI** : `nyris settings open <entrée>`.

**Tech Stack :** Rust 1.100.1, gpui 0.3, gpui-kit 1.0 (`ThemeRegistry`, `Theme`, `highlighter`), `serde_json`,
`unicode-normalization` si déjà au lock (sinon une table de diacritiques latins écrite dans `search.rs`),
`objc2-app-kit` (au lock par gpui), `zip` (crate neuf du démon, admis par la spec §3 : MIT, lecture seule, sans
feature par défaut, `deflate` par `flate2` déjà au lock).

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.9, §5.10, §3 (`zip`, `net::fetch` usage `openvsx`), §6 (« JSON avec commentaires, conversion d'un
  thème VS Code (golden), `.vsix` avec `..` refusé ; citation de chemin par `shell_kind` ») ;
- §7 J14c ; §8.1 l. 773, 774, 778, 781, 793 ;
- §8.2 : J1 §5.2 et §8, J2 §8 (OpenVSX, citation des chemins), J2b, J2c1, J2c2, J3, J5d, J6c ;
- §9 décisions 14, 15, 16.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/renderer/src/components/settings/search/settings-search-fuzzy.ts` (paliers de score) ;
- `src/shared/text/edit-distance.ts` (Damerau-Levenshtein) ;
- `src/renderer/src/components/settings/` (ordre des pages) ;
- `src/shared/types/global-settings-types.ts` (`leftSidebarAppearanceMode`, `leftSidebarTintColor`,
  `leftSidebarTintOpacity`, `appIcon`).
Ces valeurs sont créditées dans `packaging/notices/manual.md` (J14a T11).

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- **`settings_registry.rs`** vit dans `settings_window/registry.rs`, à côté des pages qu'il décrit. Son nom de type
  reste `SettingsRegistry` côté démon.
- **Textes du registre du démon en français.** La convention « messages du démon en anglais » vise les erreurs et les
  journaux. Le registre est un texte d'interface que l'app affiche tel quel : le démon le rend donc en français, et ses
  mots-clés dans les deux langues.

## Numéros (bloc de J14c dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 646 `settings_registry_get` (`SCOPE_READ`), 647 `openvsx_search`, 648 `openvsx_inspect`, 649 `openvsx_convert`, 650 `settings_open` (les quatre `SCOPE_LOCAL_ONLY`) | 651 |
| `Response` | 305 `settings_registry`, 306 `openvsx_results`, 307 `vsix_themes` | — |
| `Event` | 125 `settings_registry_changed` | — |
| `AppCommand` | 32 `app_open_settings` | — |
| Champs ajoutés (J0–J13) | 420 `TerminalInfo.shell_kind` | 421…429 |

Capacité : `settings.registry.v1` (`CAP_SETTINGS_REGISTRY`). Codes : `theme_refused`, `vsix_refused`, `accent_contrast`
(sortie 1).

## Global Constraints

Toutes celles de J14a, et en plus :
- **Texte de l'interface en français**, mots-clés de recherche dans les deux langues. Direction Atelier, un seul accent
  ambre `#e0a458` par défaut : toute couleur passe par les jetons de J1, même l'accent choisi par l'utilisateur.
- « Réglages écrits par l'app seule » (J10 §5.6) : la fenêtre écrit `settings.json` ou appelle la requête du démon qui
  tient le réglage ; jamais une écriture générique de `daemon_settings`.
- « Une page dont la capacité manque au démon est masquée (et absente des résultats). »
- Thèmes importés : « Licence de l'extension montrée avant l'import » ; « un chemin avec `..` ou absolu est refusé ;
  2 000 entrées et 50 Mio décompressés au plus » ; `.vsix` de 25 Mio au plus ; « Rien n'est envoyé par Nyris » pour la
  publication d'un thème.
- Image de fond « jamais derrière la grille du terminal ni l'éditeur ».
- Tests de l'app avec `gpui::TestAppContext` ; aucun lancement de `nyris-app` ; aucune requête réelle vers
  `open-vsx.org` (faux `curl`).

## Review Focus

1. **Un `.vsix` hostile.** Entrées `../x`, `/etc/x`, `C:\x`, lien symbolique, bombe de décompression (taux > 100,
   total > 50 Mio), 2 001 entrées, `contributes.themes[*].path` qui sort de `extension/`, JSON de 10 Mio : refus
   (`vsix_refused`), rien écrit, rien décompressé hors mémoire. → T8 (`vsix_rejects_traversal`,
   `vsix_rejects_bomb`, `vsix_theme_path_confined`).
2. **Un nom de thème qui sort de `themes/`.** Nom tiré d'un `.vsix` ou d'un plugin : `../x`, `a/b`, `.`, `CON`, nom
   vide, 300 caractères → assaini ou refusé (`theme_refused`), jamais écrit ailleurs. → T5 (`theme_name_sanitized`),
   T8.
3. **Un chemin collé mal cité.** Chemin avec `'`, `$`, `` ` ``, `%`, `!`, `;`, espace, retour à la ligne, collé dans
   `pwsh` sous macOS, dans `fish`, dans `nushell` : jamais exécuté. → T9 (`quote_by_shell_kind`, golden par genre).
4. **Une page cachée qui reste trouvable.** Capacité absente du démon, ou réglage verrouillé : la page manque à la
   navigation **et** aux résultats de recherche et de ⌘K ; un réglage verrouillé ne s'écrit pas. → T2
   (`hidden_page_not_searchable`, `locked_entry_read_only`), T3.
5. **Un accent illisible.** Accent sous 3:1 sur le fond du thème clair **ou** sombre → refusé avec la raison ; les
   dérivés calculés restent au-dessus du seuil. → T5 (`accent_contrast_refused`).

---

### Task 1 : registre des réglages (app et `SettingsRegistry` du démon), test de couverture des clés (seule)

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14c T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14c' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :**
- Create `crates/nyris-app/src/settings_window/registry.rs`, `crates/nyris-daemon/src/settings_registry.rs` ;
- Modify `proto/nyris/v1/daemon.proto`, `proto/nyris/v1/cli.proto`, `proto/nyris/v1/terminal.proto` (`ShellKind`,
  champ 420, utilisé en T9), `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs`,
  `crates/nyris-app/src/settings.rs` ;
- Test : `#[cfg(test)]` de `registry.rs` et de `settings_registry.rs`, tests de `nyris-protocol`.

**Interfaces :**
- Consumes : `Settings`, `TerminalSettings` (`settings.rs`) ; `daemon_settings` (J5a) et les requêtes du démon qui
  écrivent des réglages (J8 à J14b).
- Produces :
  - `daemon.proto`, section `// J14c` :
    - `SettingsEntry { string id = 1; string page = 2; string title = 3; string description = 4; repeated string
      keywords = 5; string target = 6; string capability = 7; string locked_by = 8; }` ;
    - `SettingsRegistryGet {}`, `SettingsRegistry { repeated SettingsEntry entries = 1; }` ;
    - `OpenVsxSearch { string query = 1; }`, `OpenVsxResults { repeated OpenVsxExtension items = 1; }`,
      `OpenVsxExtension { string namespace = 1; string name = 2; string version = 3; string display_name = 4; string
      description = 5; string license = 6; uint64 downloads = 7; }` ;
    - `OpenVsxInspect { string namespace = 1; string name = 2; string version = 3; }`,
      `OpenVsxConvert { string namespace = 1; string name = 2; string version = 3; string theme_label = 4; }`,
      `VsixThemes { string license = 1; string version = 2; repeated VsixTheme themes = 3; repeated string
      unmapped_scopes = 4; }`, `VsixTheme { string label = 1; string ui_theme = 2; string json = 3; }` ;
    - `SettingsOpen { string entry_id = 1; }` ; `SettingsRegistryChanged {}`.
  - `cli.proto` : `AppOpenSettings { string entry_id = 1; }` en `AppCommand` 32.
  - `terminal.proto`, section `// J14c` : `enum ShellKind { SHELL_KIND_UNSPECIFIED = 0; POSIX = 1; FISH = 2; PWSH = 3;
    CMD = 4; NUSHELL = 5; }` et `ShellKind shell_kind = 420;` dans `TerminalInfo`.
  - `registry.rs` (app) :
    - `pub struct Entry { pub id: &'static str, pub page: PageId, pub title: &'static str, pub description: &'static
      str, pub keywords: &'static [&'static str], pub target: Target, pub capability: Option<&'static str> }` ;
    - `pub enum Target { SettingsKey(&'static str), Daemon(&'static str), Action(&'static str) }` (clé pointée de
      `settings.json`, entrée du démon, commande du registre de J1) ;
    - `pub enum PageId`, une variante par page du §5.9, dans l'ordre :
      - Général, Apparence, Chat, Git, Terminal, Commandes rapides ;
      - Agents, MCP, Comptes, Navigateur, Artefacts, Intégrations ;
      - Notifications, Voix, SSH, Machines, Raccourcis, Projet ;
      - Espace flottant, Plugins, Skills, Automatisations et bots, Réseau, Mises à jour ;
      - Secrets, Confidentialité, Autorisations, Appareils, Environnements, WSL, Expérimental ;
    - `PageId::title()` et `PageId::capability()` ;
    - `pub static ENTRIES: &[Entry]` : une entrée par réglage existant, recensé au Step 0 ;
    - `pub fn merged(daemon: &[v1::SettingsEntry], caps: &Capabilities) -> Vec<MergedEntry>` : les entrées de l'app
      et du démon ensemble, filtrées par capacité.
  - `settings.rs` : `pub fn known_keys() -> Vec<String>` (clés pointées que `Settings` lit), tirée des lecteurs
    existants (`read("font_size", …)`) par une liste écrite à côté de chacun.
  - `settings_registry.rs` (démon) :
    - `pub(crate) static DAEMON_ENTRIES: &[(&str /*id*/, &str /*page*/, &str /*titre*/, &str /*description*/, &[&str]
      /*mots-clés*/, &str /*cible*/, &str /*capacité*/)]` ;
    - `pub(crate) const DAEMON_SETTING_KEYS: &[&str]` : clés de `daemon_settings` et des tables de réglages
      (`update_state`, réglages du lien, proxy…) relevées au Step 0 ;
    - `SettingsRegistryGet` servi ; `SettingsRegistryChanged` émis quand une capacité change (plugin, J14b).
  - `server.rs` : `CAP_SETTINGS_REGISTRY = "settings.registry.v1"` ; 647 à 650 rendent `capability_missing` jusqu'à
    leur tâche.
  - `output.rs` : `theme_refused`, `vsix_refused`, `accent_contrast` → 1.
- [ ] **Step 0 : recensement.**
  - Lister chaque clé lue dans `settings.json` : `grep -n 'read("' crates/nyris-app/src/settings.rs` et les lecteurs
    des jalons suivants (`grep -rn "rest.get(\"" crates/nyris-app/src`).
  - Lister les clés de `daemon_settings` : `grep -rn "daemon_settings" crates/nyris-daemon/src`.
  - Lister les pages déjà dessinées par J2 à J14b : `ls crates/nyris-app/src/settings_window/` et
    `grep -rn "Section::" crates/nyris-app/src`.
  - Vérifier que les numéros 646…651, 305…307, 125, `AppCommand` 32 et le champ 420 sont libres.
- [ ] **Step 1 : tests rouges** :
  - `every_settings_key_has_entry` (app) : chaque clé de `known_keys()` est la cible d'une entrée ;
  - `every_daemon_setting_has_entry` (démon) : chaque clé de `DAEMON_SETTING_KEYS` a une entrée ;
  - `entry_ids_unique` ;
  - `keywords_bilingual` : chaque entrée a au moins un mot-clé anglais (liste de contrôle de quelques termes :
    `proxy`, `font`, `theme`, `update`) ;
  - `sensitive_requests_classified` (lignes neuves) ;
  - `every_request_has_explicit_scope`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -p nyris-app --
  --test-threads=3 registry every_settings every_daemon_setting entry_ids keywords_ scope` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire les entrées recensées (titres et descriptions en français, mots-clés dans les
  deux langues).
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réglages : registre de l'app et du démon, couverture des clés ».

### Task 2 : fenêtre — navigation, pages existantes réunies, masquage par capacité, réglages verrouillés

**Files :** Modify `crates/nyris-app/src/settings_window/{mod.rs,appearance.rs,keybindings.rs}`, les pages de J2 à
J14b relevées en T1, `crates/nyris-app/src/{commands.rs,menus.rs}` ; Test : `#[cfg(test)]` de `mod.rs`
(`TestAppContext`).

**Interfaces :**
- Consumes : `PageId`, `merged` (T1) ; capacités du démon (`daemon_state.rs`) ; `open_settings` (J1).
- Produces :
  - `pub fn open_settings(page: PageId, cx: &mut App)` remplace `open_settings(section: Section, …)`. Chaque appel
    existant est repris : `Section::Appearance` devient `PageId::Appearance`, et de même pour les autres.
  - `pub fn open_settings_at(entry_id: &str, cx: &mut App)` : ouvre la page de l'entrée, fait défiler jusqu'à elle et
    la surligne 1 s (bordure à l'accent, puis fondu).
  - Mise en page : navigation à gauche (pages dans l'ordre de `PageId`), barre de recherche en haut (T3), page à
    droite ; une seule fenêtre (garde « ouverture en cours » de J1 conservée).
  - Masquage : une page dont `capability()` manque au démon est retirée de la navigation et des résultats. Une page
    sans contenu sur cet OS l'est aussi (WSL hors Windows).
  - **Réglages verrouillés**, forme prête pour J14p : `MergedEntry.locked_by: Option<String>`. Un contrôle verrouillé
    est rendu inactif, avec la mention « Géré par <locked_by> ». L'écriture est refusée dans l'app, avant toute
    requête. J14p remplit `locked_by` par la politique gérée ; ici, seul le démon peut le remplir.
  - Erreurs de `settings.json` (relu à chaud, J1) : bandeau en haut de la page concernée, avec la ligne fautive.
  - Clavier : ↑/↓ dans la navigation, Tab vers la page, ⌘F vers la recherche, Échap ferme.
- [ ] **Step 1 : tests rouges** :
  - `all_pages_in_order` ;
  - `hidden_page_not_searchable` (capacité retirée → page absente de la navigation et de `search`) ;
  - `locked_entry_read_only` ;
  - `open_at_scrolls_and_highlights` ;
  - `settings_error_banner_on_page` ;
  - `existing_sections_still_open` (chaque ancien appel `open_settings` ouvre la bonne page).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 settings_window::` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « réglages : une fenêtre, toutes les pages, masquage et verrouillage ».

### Task 3 : recherche (règles d'Orca), résultats, saut et surlignage ; registre dans ⌘K

**Files :** Create `crates/nyris-app/src/settings_window/search.rs` ; Modify
`crates/nyris-app/src/settings_window/mod.rs`, `crates/nyris-app/src/palette/mod.rs` ; Test : `#[cfg(test)]` de
`search.rs`, `palette/mod.rs`.

**Interfaces :**
- Consumes : `MergedEntry` (T1, T2) ; la palette de J1 (`palette/mod.rs`, `fuzzy::score`).
- Produces :
  - `search.rs` (pur) :
    - `pub fn normalize(s: &str) -> String` : minuscules et diacritiques retirés (décomposition NFD, puis marques
      supprimées) ; même écriture conservée ;
    - `pub fn damerau_levenshtein_le1(a: &str, b: &str) -> bool` ;
    - `pub struct Hit { pub entry: usize, pub score: u32 }` ;
    - `pub fn search(entries: &[MergedEntry], query: &str) -> Vec<Hit>`. Règles :
      - requête de plus de 2 Kio → tronquée à 2 Kio ; 8 mots au plus (les suivants sont ignorés) ;
      - titre de page : égal 900, préfixe 850, sous-chaîne 800 ;
      - titre d'entrée : 700, 650, 600 ;
      - description et mots-clés : 500, 450, 400 (sous les titres, ordre d'Orca) ;
      - tous les mots trouvés, répartis dans les champs : 100 ;
      - faute de frappe (Damerau-Levenshtein ≤ 1, mots de 4 lettres au moins, même écriture) : 80 sur un titre, 60
        sur une description, 40 sur un mot-clé ;
      - le meilleur palier compte ; à égalité, l'ordre du registre ;
      - résultats groupés par page, dans l'ordre de leur meilleur score.
  - Liste des résultats sous la barre de recherche : nom de la page, puis les entrées avec le mot surligné. Entrée →
    `open_settings_at`.
  - ⌘K : la palette ajoute une source « Réglages : <titre> » (même `search`, scores ramenés à l'échelle de la
    palette). Entrée → `open_settings_at`.
- [ ] **Step 1 : tests rouges** :
  - `tiers_order` (page exacte > préfixe > entrée > description) ;
  - `diacritics_ignored` (« thème » = « theme ») ;
  - `typo_one_edit` (« termnial » trouve Terminal ; « tem » n'est pas une faute admise, mot de moins de 4 lettres) ;
  - `bilingual_keyword` (« proxy » trouve « Mandataire ») ;
  - `query_bounds` (2 Kio, 8 mots) ;
  - `palette_lists_settings`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 settings_window::search palette::` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « réglages : recherche sur toutes les entrées, aussi dans ⌘K ».

### Task 4 : pages qui n'avaient qu'un fichier — Terminal (police, shell), Commandes rapides, Notifications, Hébergeurs

**Files :** Create `crates/nyris-app/src/settings_window/{terminal.rs,quick_commands.rs,notifications.rs,hosts.rs}` ;
Modify `crates/nyris-app/src/settings_window/{mod.rs,registry.rs}`, `crates/nyris-app/src/settings.rs` ; Test :
`#[cfg(test)]` de chaque page.

**Interfaces :**
- Consumes :
  - `TerminalSettings` et ses lecteurs (`settings.rs`, J2b, J2c2) ;
  - la liste des commandes rapides du démon (J2c1, J11 §5.17, requêtes relevées au Step 0) ;
  - les défauts de notifications (J6c) ;
  - les comptes d'hébergeurs (J5d : `gh`, `glab`, plusieurs comptes par hôte).
- Produces :
  - **Terminal** : famille de police (liste des polices du système), taille, hauteur de ligne, curseur et
    clignotement, défilement, contraste minimum, marges, copie à la sélection, clic droit qui colle, Option comme Alt,
    shell par défaut et ses arguments, shell Windows (J2c2), thèmes clair et sombre du terminal, citation des chemins
    (T9). Chaque contrôle écrit sa clé de `terminal` dans `settings.json` par les écrivains existants.
  - **Commandes rapides** : liste éditable (nom, commande, dossier), ajout, suppression, ordre. Écriture par les
    requêtes du démon de J2c1 et J11.
  - **Notifications** : les défauts de J6c (sons, bannières, par genre d'événement), écrits par leurs requêtes.
  - **Hébergeurs** (page Git) : comptes `gh` et `glab` par hôte, compte par défaut, « Ajouter un compte » (lance le
    flux de J5d).
  - Les entrées de ces pages sont ajoutées au registre.
- [ ] **Step 0 :** relever les requêtes du démon pour les commandes rapides, les notifications et les comptes
  d'hébergeurs (`grep -n "QuickCommand\|Notif\|ForgeAccount\|HostAccount" proto/nyris/v1/*.proto`).
- [ ] **Step 1 : tests rouges** :
  - `terminal_page_writes_keys` (taille de police changée → `settings.json` relu) ;
  - `quick_commands_roundtrip` (faux démon) ;
  - `notifications_defaults_shown` ;
  - `hosts_lists_accounts` ;
  - `every_settings_key_has_entry` reste vert.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 settings_window::` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « réglages : pages Terminal, Commandes rapides, Notifications, Hébergeurs ».

### Task 5 : thème par nom, accent, densité, police d'UI

**Files :**
- Create `crates/nyris-app/src/appearance/{mod.rs,accent.rs,density.rs}`, `crates/nyris-ui/src/density.rs`,
  `crates/nyris-runtime/src/names.rs` ;
- Modify `crates/nyris-app/src/settings_window/appearance.rs`, `crates/nyris-app/src/settings.rs`,
  `crates/nyris-ui/src/{lib.rs,tokens.rs,contrast.rs,fonts.rs}` ;
- Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `ThemeRegistry` (gpui-kit, `nyris_ui::init`) ; `contrast::{parse_hex, ratio, luminance}` ; `NyrisTokens` ;
  `ThemeChoice`.
- Produces :
  - `settings.json`, objet `appearance` :
    - thèmes : `theme_light`, `theme_dark` (noms) ;
    - accent : `accent` (`#rrggbb`) ;
    - densité : `density` (`compact` | `normal` | `comfortable`) ;
    - police : `ui_font_family`, `ui_font_size` (12 à 16).
    Les clés d'apparence de T6 suivent dans le même objet. `ThemeChoice` (`theme`) garde son sens : système, clair ou
    sombre.
  - **Thème par nom** : sélecteur des thèmes livrés, des plugins (J8e) et de `themes/`, un pour le clair, un pour le
    sombre. L'aperçu est en direct (le thème est appliqué tant que la page est ouverte, et rétabli sur « Annuler »).
  - `pub fn sanitize_theme_name(s: &str) -> Result<String, ThemeNameError>`, dans `nyris-runtime/src/names.rs` (sans
    gpui : le démon s'en sert en T8 et en J14d). Il
    garde `[A-Za-z0-9 ._()-]`, retire les points de tête, refuse un nom vide, `.`, `..`, un nom réservé de Windows
    (`CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`) et plus de 64 caractères → `theme_refused`.
  - `contrast.rs` :
    - `pub fn accent_ok(accent: [u8; 3], light_bg: [u8; 3], dark_bg: [u8; 3]) -> Result<(), AccentError>` : refusé
      si le contraste est sous 3:1 sur l'un des deux fonds. Messages : « trop pâle sur fond clair », « trop sombre sur
      fond sombre » ;
    - `pub fn derive_accent(accent) -> AccentSet` : survol, pressé, sélection et texte sur l'accent, calculés comme
      les dérivés de J1, et vérifiés de même.
  - `tokens.rs` : le jeton `accent` du thème actif est remplacé par celui du réglage, au chargement et à chaque
    changement ; défaut `#e0a458`.
  - `density.rs` : `pub enum Density { Compact, Normal, Comfortable }`, `factor()` = 0,85 / 1 / 1,15. Il s'applique à
    l'échelle d'espacement et à la hauteur des lignes de liste de `nyris-ui`, **jamais à la grille du terminal**.
  - `fonts.rs` : famille d'UI (liste des polices du système par `cx.text_system().all_font_names()`) et taille (12 à
    16 ; défaut de J1).
- [ ] **Step 1 : tests rouges** :
  - `theme_name_sanitized` (`../x`, `a/b`, `CON`, vide, 300 caractères) ;
  - `accent_contrast_refused` (`#fff8e0` sur fond clair → refus ; `#e0a458` admis sur les deux fonds de J1) ;
  - `derived_accents_readable` ;
  - `density_factor_not_on_terminal` (la métrique de cellule du terminal ne change pas) ;
  - `ui_font_size_bounds` ;
  - `theme_preview_reverts_on_cancel`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-ui -p nyris-app -- --test-threads=3 theme_ accent_ density_
  ui_font` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « apparence : thème par nom, accent vérifié, densité, police d'UI ».

### Task 6 : icône d'app, barre de gauche, image de fond

**Files :**
- Create `crates/nyris-app/src/appearance/{icon.rs,background.rs}`,
  `assets/brand/variants/{default,mono-dark,mono-light}.{png,ico,svg}` ;
- Modify `crates/nyris-app/src/sidebar/mod.rs`, `crates/nyris-app/src/workspace.rs`,
  `crates/nyris-app/src/settings_window/appearance.rs` ;
- Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `assets/brand/` (J1) ; `objc2-app-kit` (`NSApplication::applicationIconImage`, macOS) ; l'icône des
  fenêtres de gpui (Windows, Linux) ; `paths.data_dir`.
- Produces :
  - Clés de l'objet `appearance` : `app_icon` (`default` | `mono-dark` | `mono-light`), `sidebar_mode` (`theme` |
    `lighter` | `darker`), `sidebar_tint` (`#rrggbb` ou absent), `sidebar_tint_opacity` (0 à 40), `background_image`
    (nom du fichier sous `<NYRIS_HOME>/appearance/`), `background_opacity` (0 à 15), `background_blur` (booléen).
  - `icon.rs` :
    - macOS : l'icône du Dock change à chaud (`applicationIconImage`) ; Windows et Linux : l'icône des fenêtres ;
    - l'icône du paquet reste celle par défaut ;
    - les variantes sont dessinées depuis les fichiers de marque (même dessin, couleurs plates) et vérifiées à 16 px.
  - Barre de gauche : apparence et teinte, peinte par-dessus le fond de la barre, avec l'opacité choisie. Le texte
    garde son contraste (test de J1 sur le résultat composé).
  - `background.rs` :
    - « Choisir une image… » : PNG, JPEG ou WebP, 8 Mio au plus, type reconnu par sa signature (jamais par
      l'extension seule) ;
    - copie dans `<NYRIS_HOME>/appearance/background.<ext>` (0600 ; l'ancienne est supprimée) ;
    - peinte derrière les panneaux de la fenêtre principale, avec l'opacité choisie, et floutée une fois au chargement
      si demandé ;
    - **jamais derrière la grille du terminal ni l'éditeur** : ces vues gardent un fond opaque ;
    - image refusée (taille, type) → message en français, aucun fichier copié.
- [ ] **Step 1 : tests rouges** :
  - `icon_variant_switch` (macOS : appel enregistré par une fonction injectable) ;
  - `sidebar_tint_bounds` ;
  - `sidebar_text_contrast_kept` ;
  - `background_rejects_large_and_fake` (8 Mio + 1 ; un `.png` qui est un texte) ;
  - `background_not_behind_terminal` (la vue du terminal peint un fond opaque).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 icon_variant sidebar_ background_` →
  FAIL.
- [ ] **Step 3 :** dessiner les variantes ; implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « apparence : icône d'app, teinte de la barre, image de fond ».

### Task 7 : publier un thème (plugin, pull request vers `plugins/`)

**Files :** Create `crates/nyris-app/src/appearance/publish.rs`, `docs/site/guides/publier-un-theme.md` ; Modify
`crates/nyris-app/src/settings_window/appearance.rs` ; Test : `#[cfg(test)]` de `publish.rs`.

**Interfaces :**
- Consumes : la forme d'un plugin au profil `data` (J8e : `nyris-plugin.json`, `themes/`, `terminal/`, `LICENSE`) ;
  le contrôle d'arbre de J8e (`check_tree`) ; `RELEASE_REPO` (J14a).
- Produces :
  - « Exporter en plugin » :
    - dans un dossier choisi par l'utilisateur, écrit `<nom>/nyris-plugin.json` (profil `data`, nom, version
      `1.0.0`, auteur saisi, licence choisie dans une liste : MIT par défaut), `themes/<nom>.json`,
      `terminal/<nom>-{light,dark}.json` s'ils existent, et `LICENSE` ;
    - relu par `check_tree` avant d'être annoncé : un plugin refusé par J8e n'est jamais produit ;
    - nom passé par `sanitize_theme_name`.
  - « Proposer au catalogue » : ouvre dans le navigateur
    `https://github.com/<RELEASE_REPO>/new/main/plugins?filename=<nom>/nyris-plugin.json`, ainsi que le guide. Rien
    n'est envoyé par Nyris.
  - `publier-un-theme.md` (français) : forme du plugin, licence, captures demandées, relecture.
- [ ] **Step 1 : tests rouges** :
  - `export_plugin_passes_check_tree` ;
  - `export_refuses_bad_name` ;
  - `propose_url_shape` (URL construite, aucune requête réseau).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 appearance::publish` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire le guide.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « apparence : exporter un thème en plugin, proposer au catalogue ».

### Task 8 : thèmes VS Code d'OpenVSX (`zip`, JSONC, conversion)

> **Amendement (pré-vol J14, C13)** : `zip` entre au `[workspace.dependencies]` (`default-features = false`, la
> feature deflate par `flate2`, lecture et écriture). Si J14e l'a déjà ajouté, garder une seule ligne : la version la
> plus haute, l'union des features ; notices régénérées.

**Files :**
- Create `crates/nyris-daemon/src/openvsx/{mod.rs,vsix.rs,jsonc.rs,convert.rs,scopes.rs}`,
  `crates/nyris-app/src/appearance/vscode_import.rs`, `crates/nyris-daemon/tests/fixtures/openvsx/` (un `.vsix`
  d'exemple sous licence MIT, fait par le test, et des `.vsix` hostiles) ;
- Modify `crates/nyris-daemon/{Cargo.toml,src/server.rs}`, `crates/nyris-daemon/src/net/mod.rs` (hôte de stockage
  d'OpenVSX relevé par J14a T2) ;
- Test : `#[cfg(test)]` de chaque fichier, `crates/nyris-daemon/tests/openvsx.rs`.

**Interfaces :**
- Consumes : `net::fetch` et `net::download` (`Usage::OpenVsx`, J14a T2) ; `sanitize_theme_name` (T5) ; la forme des
  thèmes de gpui-kit (clés de couleur et `highlight.syntax`) ; la forme des thèmes de terminal de J2c2.
- Produces :
  - `Cargo.toml` du démon : `zip = { version = "<relevée au Step 0>", default-features = false, features =
    ["deflate-flate2"] }`. Sa licence est vérifiée par le travail `licenses` de J14a.
  - `openvsx/mod.rs` :
    - `OpenVsxSearch` : `GET https://open-vsx.org/api/-/search?query=<q>&category=Themes&size=20` par `net::fetch`
      (`Usage::OpenVsx`, 1 Mio, 10 s). La requête est encodée et limitée à 200 caractères ;
    - `OpenVsxInspect` : métadonnées (`/api/<ns>/<name>/<version>`) puis téléchargement du `.vsix` (25 Mio, 2 min)
      dans `<data_dir>/cache/openvsx/<ns>.<name>-<v>.vsix` (0700) ; rend la licence et les libellés des thèmes, sans
      convertir ;
    - `OpenVsxConvert` : relit le `.vsix` en cache, convertit le thème demandé et rend son JSON ; le démon n'écrit
      rien dans `themes/`.
  - `vsix.rs` : `pub(crate) fn read_themes(file: &Path) -> Result<VsixContent, v1::Error>`. Règles :
    - 2 000 entrées au plus ;
    - somme des tailles décompressées annoncées ≤ 50 Mio, **et** lecture bornée par entrée (`take`) : une taille
      annoncée fausse ne passe pas ;
    - taux de compression > 100 sur une entrée → refus ;
    - nom d'entrée avec `..`, absolu, lecteur Windows (`C:`), `\`, ou lien symbolique (attributs Unix) → refus de tout
      le fichier ;
    - seules sont lues `extension/package.json` et les entrées nommées par `contributes.themes[*].path`, résolues sous
      `extension/` et normalisées sans sortir. Chaque fichier lu fait 4 Mio au plus ;
    - tout refus → `vsix_refused` avec la raison, en anglais.
  - `jsonc.rs` : `pub(crate) fn strip(s: &str) -> String`. Il retire les commentaires `//` et `/* */` hors chaînes et
    les virgules finales, puis le texte passe à `serde_json`.
  - `convert.rs` : `pub(crate) fn convert(theme: &serde_json::Value, label: &str, ui_theme: &str) -> Converted`. Les
    sorties :
    - `colors` → palette de l'UI de gpui-kit (table de correspondance des clés VS Code : `editor.background`,
      `sideBar.background`, `focusBorder`, `button.background`…) ;
    - `terminal.ansi*`, `terminal.foreground`, `terminal.background` → un thème de terminal au format de J2c2 ;
    - `tokenColors` → `highlight.syntax`, par `scopes.rs` ;
    - `Converted { ui_json, terminal_json, unmapped_scopes }`.
  - `scopes.rs` : table des portées TextMate vers les noms de syntaxe du surligneur de gpui-kit, relevés au Step 0.
    Elle est versionnée et testée en golden. Le préfixe le plus long l'emporte (`keyword.control` → `keyword`,
    `entity.name.function` → `function`, `string` → `string`, `comment` → `comment`, `constant.numeric` → `number`,
    `entity.name.type` → `type`, `variable.other.property` → `property`, …).
  - `vscode_import.rs` (app), « Importer un thème VS Code… » (page Apparence) :
    1. recherche ;
    2. choix ;
    3. `OpenVsxInspect` ;
    4. **licence affichée avant l'import** (« Licence : MIT ») ;
    5. choix du thème ;
    6. `OpenVsxConvert` ;
    7. l'app écrit `themes/<nom assaini>.json` et `terminal-themes/<nom>.json`, puis applique le thème ;
    8. les portées non reprises sont listées.
- [ ] **Step 0 :**
  - relever la version publiée de `zip`, sa licence (MIT), et le nom de sa feature d'inflate par `flate2` ;
  - relever les noms de syntaxe de `highlight.syntax` dans la source de gpui-kit présente dans
    `~/.cargo/registry/src/*/gpui-kit-1.0.0/` (code MIT ou Apache, lisible) ;
  - relever la forme de l'API de recherche d'OpenVSX dans sa documentation publique.
- [ ] **Step 1 : tests rouges** :
  - `jsonc_strip` (commentaires dans une chaîne gardés, virgules finales retirées) ;
  - `vscode_theme_convert_golden` (thème d'exemple → JSON de l'UI, du terminal et des portées non reprises, fichiers
    golden) ;
  - `vsix_rejects_traversal` (`../x`, `/x`, `C:x`, lien symbolique) ;
  - `vsix_rejects_bomb` ;
  - `vsix_too_many_entries` ;
  - `vsix_theme_path_confined` (`path: "../../x"`) ;
  - `openvsx_search_uses_allowed_host` (faux `curl` : seul `open-vsx.org` ; une redirection ailleurs → refus) ;
  - `license_shown_before_import` (app).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 jsonc_
  vscode_theme vsix_ openvsx_ license_shown` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « thèmes : import des thèmes VS Code d'OpenVSX ».

### Task 9 : `shell_kind` et citation des chemins

**Files :** Modify `crates/nyris-daemon/src/terminals/mod.rs` (et le module du processus au premier plan de J6a),
`crates/nyris-app/src/terminal/{clipboard.rs,view.rs}`, `crates/nyris-app/src/settings.rs`,
`crates/nyris-app/src/settings_window/terminal.rs` ; Test : `#[cfg(test)]` de `clipboard.rs`, tests du démon.

**Interfaces :**
- Consumes : `TerminalInfo.shell_kind` (T1) ; le processus au premier plan de J6a ; `quote_paths(paths, windows)`
  (`clipboard.rs`).
- Produces :
  - Démon : `pub(crate) fn shell_kind_of(exe: &str) -> ShellKind`, par le nom de fichier sans extension ni casse :
    - `bash`, `zsh`, `sh`, `dash`, `ksh` → `POSIX` ;
    - `fish` → `FISH` ;
    - `pwsh`, `powershell` → `PWSH` ;
    - `cmd` → `CMD` ;
    - `nu` → `NUSHELL` ;
    - autre → `UNSPECIFIED`.
    Il est calculé au lancement, puis recalculé quand le processus au premier plan est un shell connu (un `pwsh` lancé
    depuis `zsh`). `TerminalInfo` est mis à jour par l'événement existant.
  - App :
    - `pub fn quote_paths(paths: &[PathBuf], style: QuoteStyle) -> (String, usize)`, avec `pub enum QuoteStyle {
      Posix, Fish, Pwsh, Cmd, Nushell }`. Les appels existants passent `QuoteStyle::from_os()` ;
    - règles par style (les règles d'Orca restent celles de `Posix` et des cas Windows) :
      - `Posix` : apostrophes ;
      - `Fish` : apostrophes, avec `\` et `'` échappés ;
      - `Pwsh` : apostrophes doublées ;
      - `Cmd` : guillemets, `None` si `%`, `!`, `^` ou `"` ;
      - `Nushell` : chaîne brute `r#'…'#` ;
      - un caractère de contrôle → `None` partout ;
    - réglage `terminal.quote_paths_by` = `shell` (défaut) ou `os` : `shell` prend `shell_kind` du terminal (repli sur
      l'OS si `UNSPECIFIED`).
- [ ] **Step 1 : tests rouges** :
  - `quote_by_shell_kind` (golden par style : `a b`, `it's`, `$HOME`, `` a`b ``, `100%`, `x!y`, `a;b`, `é`) ;
  - `control_char_refused` ;
  - `shell_kind_detection` (démon : `/bin/zsh`, `C:\…\pwsh.exe`, `nu`, `fish`) ;
  - `foreground_pwsh_updates_kind` ;
  - `dropped_paths_are_quoted` (test existant, adapté).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 quote_ shell_kind foreground_pwsh dropped_paths` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « terminal : chemins cités selon le vrai shell ».

### Task 10 : accessibilité de la fenêtre

**Files :** Modify `crates/nyris-app/src/settings_window/*.rs`, `crates/nyris-app/src/appearance/*.rs` ; Test :
`#[cfg(test)]` de `mod.rs`.

**Interfaces :**
- Consumes : les règles d'accessibilité de J1 §5.4 (rôles, libellés, ordre du focus, contraste) ; ce que gpui 0.3
  expose pour l'accessibilité (relevé au Step 0).
- Produces :
  - chaque contrôle a un libellé lisible (titre de l'entrée) et un rôle ; l'ordre du focus suit la lecture
    (navigation, recherche, page) ;
  - tout se fait au clavier : interrupteurs à Espace, listes aux flèches, curseurs aux flèches avec pas déclaré,
    sélecteurs de couleur avec saisie hexadécimale ;
  - focus visible (anneau à l'accent), contraste vérifié par le test de J1 sur les états survol, focus et
    désactivé ;
  - « Réduire les animations » du système respecté par le surlignage de T2 (pas de fondu) ;
  - textes des contrôles qui tiennent à 200 % de la taille de police d'UI sans être coupés (retour à la ligne).
- [ ] **Step 0 :** relever ce que gpui 0.3 offre pour les rôles et libellés d'accessibilité (`grep -rn
  "accessib\|aria" ~/.cargo/registry/src/*/gpui-0.3.0/src | head`). Sans API, le plan s'en tient au clavier, au
  focus et au contraste, et le note dans les Reports.
- [ ] **Step 1 : tests rouges** :
  - `keyboard_only_walkthrough` (ouvrir, chercher, changer une entrée de chaque genre au clavier) ;
  - `focus_order` ;
  - `states_contrast` ;
  - `reduced_motion_no_fade`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 keyboard_only focus_order
  states_contrast reduced_motion` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « réglages : accessibilité au clavier, focus, contraste ».

### Task 11 : bout en bout, `features.md`

**Files :** Create `crates/nyris-app/tests/settings_e2e.rs` (ou `#[cfg(test)]` de `settings_window/mod.rs` si les tests
d'intégration de l'app n'ont pas de contexte gpui) ; Modify `crates/nyris-cli/src/main.rs` (`nyris settings open`),
`crates/nyris-daemon/src/server.rs` (`SettingsOpen` → `AppRelay::send(AppOpenSettings)`), `docs/features.md`,
`THIRD_PARTY_NOTICES.md` (régénéré : `zip`).

**Interfaces :**
- Consumes : tout ce qui précède ; `AppRelay::send` (J8a).
- Produces :
  - `nyris settings open [<entrée>]` : `SettingsOpen` → le démon relaie `AppOpenSettings`. Entrée inconnue → message
    en français, sortie 1. Sans app → `app_unavailable` (J8a).
  - Bout en bout (`TestAppContext` et faux démon) : ⌘, → recherche « accent » → entrée → changer l'accent → `settings.json`
    relu → jeton appliqué. Puis importer un thème d'exemple par un faux OpenVSX → thème choisi → chemin collé dans un
    terminal `pwsh` → citation `Pwsh`.
- [ ] **Step 1 :** écrire le bout en bout → FAIL tant que `nyris settings open` manque.
- [ ] **Step 2 :** CLI et relais.
- [ ] **Step 3 : suite complète, une fois** :
  - `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` ;
  - clippy du workspace ; clippy Windows du démon ; `cargo fmt --all --check` ;
  - `nyris-release notices --check` (J14a).
- [ ] **Step 4 :** `docs/features.md` (table ci-dessous).
- [ ] **Step 5 :** commit « J14c : bout en bout, nyris settings open, features.md ».

## `docs/features.md` : lignes de J14c

| Ligne | Après J14c | Tâche |
|---|---|---|
| 793 fenêtre Réglages avec recherche | `[x]` « une fenêtre, toutes les pages des jalons, recherche (règles d'Orca), aussi dans ⌘K (J14c) » | 1–3, 10 |
| 773 accent, densité, police d'UI, icône, barre de gauche | `[x]` « (J14c) » | 5, 6 |
| 774 publier un thème ; image de fond | `[x]` « export en plugin, proposition au catalogue ; image derrière les panneaux (J14c) » | 6, 7 |
| 778 thèmes VS Code d'OpenVSX | `[x]` « palette de l'UI, du terminal et coloration ; licence montrée (J14c) » | 8 |
| 781 chemins cités selon le vrai shell | `[x]` « `shell_kind` du démon ; posix, fish, pwsh, cmd, nushell (J14c) » | 9 |

Reports tenus ici, sans case propre :
- J1 §5.2 (thème par nom, accent) → T5 ;
- J1 §8 (publier un thème) → T7 ;
- J2 §8 (OpenVSX, citation) → T8, T9 ;
- J2b et J2c2 (page Terminal) → T4 ;
- J2c1 (Commandes rapides) → T4 ;
- J3 (une fenêtre Réglages) → T2 ;
- J5d (Hébergeurs) → T4 ;
- J6c (page Notifications) → T4.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Chaque page neuve de J14 (Secrets, Confidentialité, Réseau, WSL, Voix…) déclare ses entrées dans `registry.rs` et passe `every_settings_key_has_entry` | chaque plan de J14 qui ajoute une page |
| `locked_by` rempli par la politique gérée | J14p |
| `sanitize_theme_name` repris pour les thèmes d'Orca | J14d T4 |
| Rôles et libellés d'accessibilité si gpui 0.3 n'en offre pas (Step 0 de T10) | J14h |
| Langue de l'interface (les titres du registre passent par le catalogue) | J14g |

## Self-review

- **Couverture** :
  - §5.9 : une fenêtre et les pages → 2, 4 ; registre → 1 ; recherche → 3 ; ⌘K → 3 ; écrit par l'app seule → 2, 5 ;
    `shell_kind` → 9 ;
  - §5.10 : thème par nom, accent, densité, police → 5 ; icône, barre, image de fond → 6 ; publier → 7 ; OpenVSX → 8 ;
  - §6 : JSONC, golden VS Code, `.vsix` avec `..`, citation par `shell_kind` → 8, 9 ;
  - §7 J14c : onze tâches, une pour une.
- **Types** : `Entry`, `PageId`, `Target`, `merged` (1) ; `open_settings`, `open_settings_at` (2) ; `search`,
  `normalize` (3) ; `sanitize_theme_name`, `accent_ok`, `Density` (5) ; `read_themes`, `strip`, `convert` (8) ;
  `QuoteStyle`, `shell_kind_of` (9). Mêmes noms d'une tâche à l'autre.
- **Numéros** : dans le bloc de J14c ; réserve 651, champs 421…429.
- **Review Focus** : cinq lignes, chacune avec ses tests.
- **Proportion** : règles, bornes, signatures ; aucun corps de fonction.
