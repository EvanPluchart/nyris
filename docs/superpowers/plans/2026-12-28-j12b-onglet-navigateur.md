# J12b — Onglet navigateur dans l'app, routage des liens, guide (squelette) : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7, après R58). **J12b** (ce
plan, **15 tâches**, capacité `browser.view.v1`) est le deuxième, **en parallèle de J12c** (un agent lourd chacun) ;
il part de `main` après la fusion de J12a. J12c ne touche à la feuille `browser` que par sa tâche du curseur de
l'agent, qui attend la fusion de J12b (§7). J12d, J12e, J12j, J12l et J12m partent de J12b fusionné.

Dépendances (§7 : J12a, J4, J9b ; §3 : tout J12 suppose fusionnés J6a, J7a, J7d, J8a à J8e, J9a à J9d, J10). **À la
date de ce plan (2026-12-28), aucun d'eux n'est fusionné hors J4** : `main` est à `788e0d1` (J0 à J5) ; J6a est poussé
sur `origin/j6a` ; J6b à J11 n'existent qu'en plans du 2026-12-24 ; **J12a est en cours d'écriture**
(`2026-12-28-j12a-moteur-profils.md`, lu à la rédaction). Ce plan reprend les noms de J12a (`Screencast::{subscribe,
set_motion, unsubscribe}`, `ViewSize`, `StreamChunk`, `chunk`, `ConnHandle.bulk`, `Tabs::{ensure_live,
note_human_gesture, note_agent_action}`, `TabSession`, entrée `metrics.panel` de l'onglet, `Engines::relaunch`,
`ConsentCards::{open, on_answer}`, `CardSpec`, `escape_field`, `may_answer`, `Actor`, `BrowserSettings`,
`BrowserEngineProbe`), et ceux des plans J4 à J9 du 2026-12-24 (`rail.rs` de J8c, `Closed` de
J9b, `AppCommand` et `app_command.rs` de J8a, `peer::effective_kind` de J8a). **La tâche 1 relève leurs noms réels**
(Step 0) et corrige ce plan avant tout le reste si l'un a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12B`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** l'humain voit et pilote dans un panneau de Nyris la page que le démon pilote : image fluide, saisie complète
(AZERTY, IME, presse-papiers par Nyris), barre, nouvel onglet, menus et dialogues natifs, outils, émulation, étagère de
téléchargements, fenêtre détachée, autorisations de site ; les liens de Nyris sont routés (`browser_route::open_url`) ;
le terminal flottant a ses onglets navigateur ; les noms d'hôte `localhost` par espace existent ; le geste
d'historique marche ; les cartes d'accord de tout J12 s'affichent dans l'app ; la page « Mise en place » existe avec la
ligne du navigateur (spec §7, « Livré par plan »).

**Architecture :**
- **Protocole** : section `// J12b (browser.view.v1)` de `proto/nyris/v1/browser.proto` (créée vide par J12a) ;
  `Request` 330–333, `Response` 160, `Event` 57 dans `daemon.proto` ; `AppCommand` 35 dans `cli.proto` (J8a) ;
  `ProjectSettings.localhost_hostnames` 43 et `ProjectSettingsSet.localhost_hostnames` 32 (`worktree.proto`) ;
  `CAP_BROWSER_VIEW = "browser.view.v1"` dans `crates/nyris-protocol/src/lib.rs` ; `skip_debug` de
  `crates/nyris-protocol/build.rs` étendu à `BrowserInput`, `BrowserPage`, `BrowserPageEvent`.
- **Démon** (`crates/nyris-daemon/src/browser/`, modules neufs) : `view.rs` (vues, abonnés, événements de page
  adressés), `input.rs` (saisie de l'humain ; la part agent est à J12c), `natives.rs` (`<select>`, sélecteur de
  fichier, dialogues, authentification HTTP), `page.rs` (zoom par site, trouver, émulation, historique, téléchargement
  ouvert), `tools.rs` (Console, Réseau, Éléments), `detach.rs` (fenêtre détachée), `site.rs` (autorisations de site),
  `swipe.rs` n'existe pas (le geste est côté app) ; touchés : `browser/{mod.rs,tabs.rs}` (J12a), `server.rs` (bras
  330–333, `mutates`), `db/browser.rs` (J12a : zoom, accords de site, recherche d'historique).
- **App** (`crates/nyris-app/src/`) : module neuf `browser/` (`mod.rs`, `leaf.rs`, `frames.rs`, `frames_macos.rs`,
  `input.rs`, `swipe.rs`, `bar.rs`, `new_tab.rs`, `natives.rs`, `tools.rs`, `emulation.rs`, `downloads.rs`,
  `detach.rs`, `site_grants.rs`, `a11y.rs`) ; modules neufs `browser_route.rs` (routage des liens, nom imposé par la spec
  §5.6), `consent_cards.rs` (cartes d'accord de tout J12), `setup_guide.rs` (page « Mise en place »),
  `settings_window/browser.rs` (volet « Navigateur ») ; touchés : `view_slot.rs` (sorte `browser`), `tab_area.rs`,
  `space_doc.rs`, `daemon_link.rs`, `parking.rs` (feuille stationnée), `floating.rs`, `terminal/hyperlink.rs`
  (`open`), `ports_panel.rs` (`url_of`, « Ouvrir dans le navigateur »), `keymap/defaults.rs`, `commands.rs`,
  `menus.rs`, `rail.rs` (J8c), `app_command.rs` (J8a), `settings_window/mod.rs`, `main.rs`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0` (`surface()`, `Window::drop_image`, événements de défilement à phase),
gpui-kit 1.0.0, tokio 1.54, prost 0.14.6. Dépendances directes neuves de `nyris-app`, **déjà au `Cargo.lock` à la même
version** : `zune-jpeg = "0.5.17"` (décodage hors macOS), `objc2-core-video = "0.3.2"` et `objc2-core-foundation =
"0.3.2"` (macOS, `CVPixelBuffer`, `CFRetained`). **Crates neufs nommés par la spec §3** (seuls absents du lock) :
`objc2-video-toolbox` et `objc2-core-media` (Zlib OR Apache-2.0 OR MIT, macOS seulement, app seulement), à la version
de la famille `objc2-*` 0.3.2 déjà au lock ; version exacte arrêtée à la tâche 4 par `cargo tree` (le registre n'est
pas joignable à la rédaction), licence contrôlée par la commande de J12a. Aucun autre crate.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (version `cc4b3d8`).
Sections utilisées : §1 ; §2 objectif 2 ; §3 (numéros, protocole additif, crates, secrets, Atelier, machine) ; §4
« Comment l'image de Chrome arrive dans un panneau » ; §5.1 (vocabulaire, **R13**) ; §5.3 (R18 : bandeau) ; §5.4
(permissions de site, téléchargements, téléversements, presse-papiers : parts de l'app) ; **§5.5 en entier** ; **§5.6
en entier sauf « Nyris navigateur par défaut » (J12f)** ; §5.11 (panneau latéral et action d'extension : menu ⋯ qui
ouvre la fenêtre détachée, en J12e) ; **§5.21** (squelette, ligne du navigateur, R50) ; **§5.24** (cartes dans l'app,
« Texte des cartes ») ; §5.25 (codes repris) ; §5.27 (`browser.proto` J12b, champs partagés 43/32, flux) ; **§5.28**,
**§5.29** (lignes J12b), **§5.30** ; §5.31 ; §6 (App, moteurs réels de J12b) ; §7 ; vérification manuelle (accords
AZERTY). Rulings : R3, R4, R13, R16, R18, R19 (bandeau), R22, R23, R24, R27 (donnée transmise à J12c), R40, R50, R54,
R55. Plans amont cités : `2026-12-28-j12a-moteur-profils.md` (types et modules du moteur, cartes côté démon,
diffusion, trames de 256 Kio), `2026-12-24-j4a-socle-onglets.md` à `j4d` (`Doc`, `SpaceDoc`, `TabArea`, `parking.rs`,
`dead_key.rs`), `2026-12-24-j8a-socle-cli.md` (`AppCommand`, `app_command.rs::execute`, `peer::effective_kind`,
`ClientKind`), `2026-12-24-j8c-skills-rail.md` (`rail.rs` : `RailPrefs`, `visible_items`),
`2026-12-24-j9b-editeur.md` (`recent.rs` : `Closed`, `ReopenClosedTab`), `2026-12-24-j9a-socle-fichiers.md`
(`external_open`, `launchable`), `2026-12-24-j7d-composeur.md`, `2026-12-24-j9d-markdown-csv-plugins.md`,
`2026-12-24-j9b-editeur.md` (points d'ouverture d'un lien du chat, du Markdown, de l'éditeur).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
- `src/renderer/src/components/browser-pane/{navigate,new-tab,devtools-dock,page-prompts,history}/` (barre, nouvel
  onglet, outils, dialogues natifs, historique) ;
- `src/shared/browser/guest-lifecycle/browser-viewport-presets.ts` et
  `src/renderer/src/components/browser-pane/assemble-chrome/viewport/browser-viewport-preset-label.ts` (préréglages) ;
- `src/main/browser/routing/` (où s'ouvre un lien, Maj inverse) ;
- `src/renderer/src/app-shell/chrome/HistorySwipeIndicator.tsx` et `native/macos-history-swipe/` (en-têtes : flèche
  qui suit le geste, armée à 100 %) ;
- `src/renderer/src/components/setup-guide/` (une ligne par prérequis, relue ; **sans** l'anneau de progression ni la
  télémétrie).
Chaque fichier qui reprend une valeur ou une forme le dit dans son en-tête ; notices en tâche 15. Aucun code GPL lu ;
aucune donnée d'Orca, d'agent ni de navigateur lue.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Champs hors `oneof` de `BrowserPage` et `BrowserPageEvent`** : ils partagent l'espace de numéros des variantes ;
   les plages du §7 vont jusqu'à 59 (`BrowserPage.op`) et 49 (`BrowserPageEvent.kind`), J12b les numérote donc 60–69
   et 50–59 (même règle que l'écart 3 de J12a pour `BrowserAct`).
2. **Retour des résultats de `BrowserPage`** : la table du §7 ne donne à J12b qu'une réponse (160,
   `browser_view_opened`). `BrowserPage` répond `ok` (`Empty`, 3) ; ses résultats (trouver, outils, test de point,
   sélection copiée, historique, accords de site) arrivent par `BrowserPageEvent` (événement 57) portant le
   `request_id` de la requête et **adressés à la seule connexion qui a demandé ou qui regarde l'onglet** (`conn.tx`,
   comme `TextSearch` de J9a), jamais diffusés à toutes les connexions.
3. **Préréglages d'appareil** : la spec dit « iPhone, Pixel, iPad, bureau 1280, 1440, 1920 ; liste d'Orca ». La liste
   d'Orca (`browser-viewport-presets.ts`) est **Mobile S 320 × 568, Mobile M 375 × 667, Mobile L 425 × 812, Tablet
   768 × 1024 (×2, mobiles), Laptop 1024 × 768, Laptop L 1440 × 900, Desktop 1920 × 1080 (×1)**. J12b reprend la liste
   d'Orca, créditée, aux libellés français (« Mobile S — 320 × 568 » …) ; aucun nom de marque d'appareil, aucun agent
   utilisateur d'appareil inventé (agent mobile : celui du moteur avec `Mobile` posé par les « client hints »).
4. **Favicon** : `BrowserTab` (message de J12a) n'a pas de favicon et ses champs sont au plan créateur seul ; le
   favicon voyage dans `BrowserPageState` (événement de la vue) et l'onglet de la barre le garde en mémoire de l'app.
5. **Résultats de l'historique** : J12a crée `browser_history_fts` (§5.26 ; ses reports la donnent à J12b). Si le
   Step 0 de la tâche 1 ne la trouve pas dans `0017_browser.sql`, la recherche du nouvel onglet passe par `LIKE` sur
   `browser_history` (aucune migration de plus, §5.26) et l'écart est signalé au coordinateur.
6. **Volet Réglages « Navigateur »** (l. 793) : la spec ne le nomme pas pour J12b ; il porte les réglages que J12b
   rend visibles (`open_links`, split ou onglet, moteur de recherche, Memory Saver, noms d'hôte, chemin de Chromium,
   profils) ; tâche 13.

## Numéros de J12b

Ligne de J12b dans la table du §7, recopiée telle quelle (colonnes de J12b de la table des numéros et des variantes
imbriquées) :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12b | Onglet navigateur dans l'app, routage des liens, guide (squelette) | 15 | J12a, J4, J9b | `browser.view.v1` |

| Ressource | J12b |
|---|---|
| `Request` | 330–333 |
| `Response` | 160 |
| `Event` | 57 |
| `AppCommand` | 35 |
| `ProjectSettings` / `Set` | 43 / 32 |
| `Status` | — |
| `Error` | — |
| Migration | — |

| `oneof` ou énumération | Plage de J12b |
|---|---|
| `BrowserChanged.kind` | 20–29 |
| `BrowserPageEvent.kind` | 1–29 |
| `BrowserPage.op` | 1–39 |

Noms : `Request` 330 `browser_view`, 331 `browser_view_close`, 332 `browser_input`, 333 `browser_page` ; `Response`
160 `browser_view_opened` ; `Event` 57 `browser_page_event` ; `AppCommand` 35 `browser_open` ; `ProjectSettings` 43
`localhost_hostnames`, `ProjectSettingsSet` 32 (même nom, `optional`).

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour la table avant tout le reste, dans la spec et dans son plan. Chaque plan écrit dans sa section
commentée de `browser.proto` ; les messages qu'un plan crée gardent leurs champs à ce plan. **Réponse réutilisée sans
numéro neuf** : `ok` (`Empty`, 3) pour `browser_view_close`, `browser_input`, `browser_page`. **`ConsentKind` repris de
J12a** : `CONSENT_BROWSER_DETACH = 4` (« posée par J12b », R23) ; J12b n'ajoute aucune valeur.

## Lignes de docs/features.md

La tâche qui coche est la tâche 15 (dernière du plan). Une note entre guillemets est la fin de ligne écrite après « — ».

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 703 lien du terminal dans le navigateur de Nyris | T13 (`browser_route::open_url` depuis `terminal/hyperlink.rs::open`) | T15 `[x]` « routage `local-in-nyris` par défaut, Maj inverse (J12b) » |
| 704 onglets navigateur du terminal flottant | T13 (feuille `browser` en split dans `floating`) | T15 `[x]` |
| 708 navigateur Chromium par espace | J12a (moteur, onglets, historique, téléchargements) ; T3–T10 (vue, saisie, barre, outils, zoom, émulation, étagère) | T15 `[x]` « Chrome installé sans tête, piloté par CDP sur un tube (J12a) ; vue, barre, outils natifs, zoom par site, émulation, étagère (J12b) » |
| 709 profils, import, identité, clés USB | T11 (fenêtre détachée : clés USB) ; le reste J12a, J12e | T15 complète la note « clés USB par la fenêtre détachée (J12b) » ; `[x]` par J12e T13 |
| 713 Web Store, panneau latéral | T11 (fenêtre détachée, sa voie) ; J12e (proposition, bandeau R34) | T15 complète la note ; `[x]` par J12e T13 |
| 717 routage des liens (Maj inverse) | T13 | T15 `[x]` |
| 723 guide de mise en place | T14 (squelette, ligne du navigateur, R50) ; lignes des plans suivants | T15 `[~]` « page et ligne du navigateur (J12b) ; coffre : J12e ; aperçu : J12f ; computer use : J12j, J12k ; émulateurs : J12l » |
| 729 aides macOS (geste d'historique) | T6 | T15 complète la note « geste d'historique (J12b) » ; reste `[~]` (part J14) |
| 101 lien du terminal | T13 | T15 complète la note « ouvert dans le navigateur de Nyris (J12b) » |
| 112 flottant | T13 | T15 complète la note « onglets navigateur en split dans le flottant (J12b) » |
| 156 ports | T13 | T15 complète la note « Ouvrir dans le navigateur de Nyris (J12b) » |
| 157 noms d'hôte `localhost` par espace | T13 (`ProjectSettings.localhost_hostnames` 43) | T15 `[x]` « opt-in, `http://<espace>.localhost:<port>` (J12b) » |
| 173 barre d'onglets (sorte navigateur) | T3 | T15 complète la note « feuille `browser` (J12b) ; onglets de plugin : J12h » |
| 175 tout en split (navigateurs) | T3 | T15 complète la note « feuilles `browser` dans les splits (J12b) » ; `[x]` si agents et diffs y sont déjà |
| 181 omnibox du nouvel onglet | T7 | T15 `[x]` « page Nouvel onglet : onglets, historique plein texte, URL, recherche ; aucune suggestion du réseau (J12b) » |
| 528 préréglages de fenêtre | T10 (préréglages) ; enregistrements J12d | aucune coche ici ; J12d T7 `[x]` |
| 793 fenêtre de réglages (volet Navigateur) | T13 | T15 complète la note « volet Navigateur (J12b) » |

Aucune ligne de report (§8 ne nomme pas J12b).

## Carte du parallélisme

Ordre : **1 → (voie D : 2 → 5 → 8 → 9 → 11 ∥ voie A : 3 → 4 → 6 → 7 → 10 → 12 → 13 → 14) → 15.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{browser.proto,daemon.proto,cli.proto,worktree.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` |
| 2 | **D** (démon d'abord, puis l'app de la tâche) | 2, 5, 8, 9, 11 | `crates/nyris-daemon/src/{browser/view.rs,browser/input.rs,browser/natives.rs,browser/tools.rs,browser/detach.rs,browser/site.rs,browser/mod.rs,browser/tabs.rs,server.rs}`, `crates/nyris-daemon/tests/browser_view.rs`, puis `crates/nyris-app/src/browser/{input.rs,natives.rs,tools.rs,detach.rs,site_grants.rs}` |
| 2 | **A** (app) | 3, 4, 6, 7, 10, 12, 13, 14 | `crates/nyris-app/src/{browser/*,view_slot.rs,tab_area.rs,space_doc.rs,daemon_link.rs,parking.rs,floating.rs,terminal/hyperlink.rs,ports_panel.rs,browser_route.rs,consent_cards.rs,setup_guide.rs,settings_window/*,rail.rs,app_command.rs,main.rs,Cargo.toml}`, `crates/nyris-daemon/src/browser/page.rs` (tâches 6, 7, 10), `crates/nyris-daemon/src/db/browser.rs` |
| 3 | seule | 15 | `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,menus.rs,browser/a11y.rs,browser/leaf.rs}`, `crates/nyris-daemon/tests/browser_live.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Deux agents lourds au plus** : la voie D compile le démon, la voie A l'app ; chaque voie est séquentielle.
- Fichiers touchés par les deux voies : `crates/nyris-app/src/browser/leaf.rs` (chaque tâche y ajoute un élément) et
  `crates/nyris-daemon/src/server.rs` (bras). Règle : une tâche ne touche `leaf.rs` que par **un appel** à son module
  (`natives::render(…)`, `tools::render(…)`), et `server.rs` que par son bras ; la voie qui fusionne en second garde les
  lignes des deux (règle de J6). `crates/nyris-daemon/src/browser/page.rs` est à la voie A (tâches 6, 7, 10) ; la voie
  D ne l'ouvre pas.
- **Plan parallèle J12c** : fichiers communs `proto/nyris/v1/{browser,daemon}.proto` (sections et bras disjoints),
  `crates/nyris-protocol/{src/lib.rs,build.rs}` (`CAP_*`, `skip_debug`), `crates/nyris-runtime/src/client.rs`,
  `crates/nyris-daemon/src/{server.rs,browser/mod.rs,browser/cdp.rs,browser/tabs.rs,browser/input.rs}`,
  `crates/nyris-cli/src/main.rs` (J12b n'y touche pas), `commands.rs`, `keymap/defaults.rs`, `THIRD_PARTY_NOTICES.md`,
  `docs/features.md`. Règle (§7, J6) : le second fusionné garde les lignes des deux. **`browser/input.rs`** : J12b y
  écrit la saisie de l'humain (`dispatch_key`, `dispatch_mouse`, `dispatch_wheel`, `strip_clipboard_commands`,
  `is_paste_chord`) ; J12c y ajoute la part agent (presse-papiers de l'onglet) sans dupliquer ces fonctions ; le premier
  fusionné crée le fichier. **Dialogues JavaScript** : un seul écouteur `Page.javascriptDialogOpening` par onglet, dans
  `tabs.rs` (champ `pending_dialog`) ; le second fusionné reprend celui du premier.

**Fichiers que J12b crée :**
- démon : `crates/nyris-daemon/src/browser/{view.rs,input.rs,natives.rs,page.rs,tools.rs,detach.rs,site.rs}`,
  `crates/nyris-daemon/tests/browser_view.rs` ;
- app : `crates/nyris-app/src/browser/{mod.rs,leaf.rs,frames.rs,frames_macos.rs,input.rs,swipe.rs,bar.rs,new_tab.rs,
  natives.rs,tools.rs,emulation.rs,downloads.rs,detach.rs,site_grants.rs,a11y.rs}`,
  `crates/nyris-app/src/{browser_route.rs,consent_cards.rs,setup_guide.rs,settings_window/browser.rs}`,
  `crates/nyris-app/tests/fixtures/browser/frame_64x32.jpg` (image de test produite par le test lui-même au premier
  lancement si absente : aucune image réelle).

## Global Constraints

Toutes celles de `2026-12-28-j12a-moteur-profils.md` valent (protocole, moteur, accès, secrets, licences, machine,
portes, porte Windows du démon). S'y ajoutent, mot pour mot entre guillemets pour ce qui touche J12b :

**Protocole**
- « **Protocole additif**, derrière une capacité par sous-plan du démon » : `browser.view.v1`. « Sans la capacité,
  l'app masque la page et la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> … ») » : sans
  `browser.view.v1`, la feuille `browser` montre la place de J4b (`slot_text("browser")`).
- Toutes les requêtes de J12b sont **humaines** : genre effectif `Desktop` (`peer::effective_kind`, J8a), sinon
  `confirmation_required` (sortie 3 côté CLI ; aucune CLI ne les envoie). Le mobile à preuve humaine arrive en J12m.
- « Flux : images de l'onglet […] passent par `StreamData` (même voie que le terminal, trames de 16 Mio au plus) » ;
  « les images de navigateur et d'émulateur sont découpées en trames `StreamData` de 256 Kio au plus, entrelacées avec
  les terminaux, qui passent en priorité dans la file d'envoi de la connexion » (posé par J12a, consommé ici).
  « Aucun CDP brut ne sort vers un client ou un agent » : chaque expression évaluée par J12b est une **constante du
  code** ; la seule évaluation libre est la ligne de la Console de l'humain (tâche 9).
- « Le démon accuse une image (`screencastFrameAck`) dès qu'il l'a passée au flux, 2 images en vol au plus par
  client. »

**Image et saisie**
- R22 : « Chrome envoie des images plus petites plutôt que l'app ne décode plus vite : taille du panneau en pixels
  physiques au repos, moitié pendant le mouvement (défilement, saisie depuis moins de 300 ms) ; sous macOS, décodage
  JPEG matériel (VideoToolbox) vers un `CVPixelBuffer` peint par `surface()` de gpui (adossé à une IOSurface, format
  `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`, `kCVPixelBufferIOSurfacePropertiesKey` posé […]) ; ailleurs
  `zune-jpeg` hors du fil d'interface, puis `Window::drop_image` de l'image précédente ; temps de décodage journalisé
  (médiane, 95e centile, menu ⋯ > Outils) ».
- « Les raccourcis de Nyris passent d'abord (contexte `Browser`) ; ⌘A, ⌘C, ⌘X, ⌘Z, ⌘⇧Z vont à la page, portés sous
  macOS par le paramètre `commands` (`selectAll`, `copy`, `cut`, `undo`, `redo`) ; ⌘V passe par la lecture du
  presse-papiers par Nyris. » « la page ne lit pas celui du système. Copier : Nyris lit la sélection et écrit le
  presse-papiers ; coller : Nyris lit le presse-papiers au geste de l'humain et l'insère (`Input.insertText`) » ; un
  accord de collage n'est jamais transmis brut, `copy`, `cut`, `paste` jamais envoyés dans `commands` (« Blink exécute
  Ctrl+V depuis le clavier sous Windows et Linux »).
- « **Téléversements** : `DOM.setFileInputFiles` reçoit des chemins […] choisis par l'humain dans le sélecteur du
  système ; rien d'autre. » « Jamais ouverts ni lancés tout seuls ; un fichier `launchable` (J9) ne s'ouvre qu'après
  confirmation. »

**Consentement et cartes**
- R13 : « une carte d'accord ne prend jamais le focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage, et
  « Toujours » demande un clic (jamais Entrée) ».
- « **Texte des cartes** : chaque champ venu d'un agent ou d'un tiers (URL, nom d'app, arguments d'outil MCP) est
  échappé, borné à 120 caractères et marqué « fourni par <agent | app> » ; les arguments d'outil sont montrés en JSON
  replié. » « `ConsentAnswer` refusé à tout genre autre que `Desktop` et mobile à preuve humaine » (démon, J12a).
- R23 : « détacher est un geste humain, précédé d'une carte « N onglets de M espaces passent dans la fenêtre. Les pages
  seront rechargées ; ce qui n'est pas enregistré sera perdu — Continuer » (règle R13) ; fermer la fenêtre vaut
  « Rattacher » ».
- « changer `agent_access`, cloner un profil `ask` ou `deny`, détacher, autorisations de site : humain seulement » ;
  « un agent n'en accorde aucune, sauf la position simulée sur un profil `allow` ».

**Secrets** : « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal (`tracing`),
la base, une trame d'événement […] ; les tests utilisent des valeurs factices nommées `factice-…` ». J12b : les
identifiants d'authentification HTTP (« rien n'est gardé »), le texte collé, le texte des touches, le texte d'une
réponse à `prompt` et la ligne de la Console ne sont **jamais** journalisés ; `Debug` écrit à la main
(`debug_never_prints_values` par message) ; aucune URL complète dans un journal (origine seulement).

**Atelier** (R40) : « Graphite `#0e0f11`, barre latérale `#121316`, accent ambre `#e0a458` réservé au focus, au
non-lu, à un setup en cours et à la ligne de dépôt » ; « les cartes d'accord sont neutres (fond `#121316`, bordure du
thème, boutons neutres), l'ambre n'y marque que le focus » ; barre du navigateur « 28 px avant zoom, rangées de
22 px », « toutes les tailles par `zoom::scaled` » (`nyris_ui::zoom::scaled`), jetons de `nyris-ui/src/tokens.rs`,
icônes Lucide, textes d'interface en français. La couleur d'un agent (badge de carte) est
`TAB_TONES[hash(agent_session_id) % 6]` parmi bleu, violet, rose, rouge, vert, sarcelle (indices 0, 1, 2, 3, 6, 7 de
`TAB_TONES`), jamais l'ambre ; « aucune information portée par la seule couleur (le badge de l'agent dit son nom) ».

**Clavier** (§5.28) : « Chaque accord est vérifié sous ses deux formes (`cmd-`, `ctrl-`) contre `keymap/defaults.rs`
et les tables des plans J4 à J11 ; sous Windows et Linux, règle AltGr de J8 (pas de `ctrl-alt-` qui produirait un
caractère). » Le coupe-circuit (`ctrl-alt-cmd-k`, `ctrl-alt-shift-k`) n'est jamais dans `defaults.rs`.

**Dépendances** : aucun crate hors du §3 ; `objc2-video-toolbox` et `objc2-core-media` sous
`[target.'cfg(target_os = "macos")'.dependencies]` de `nyris-app` seulement ; contrôle de licence par `nice -n 10 cargo
tree -p nyris-app -e normal --prefix none --format '{p} {l}' | sort -u` (pas de GPL ; LGPL seulement en liaison
dynamique et signalée). Aucune API TCC dans l'app (R7) : VideoToolbox n'en est pas une ; le contrôle de symboles de
J12j, s'il existe à la fusion, reste vert.

**Machine et tests** : au plus deux agents lourds ; `nice -n 10 cargo … -j 3`, `-- --test-threads=3` ; tests de
moteurs réels derrière la feature `live-engines` du démon et `--test-threads=1` ; **pas de `sleep` fixe** : attente
par `test_support::until` (app) et les `until` du démon, délais par horloge simulée (`advance_clock` de gpui,
`tokio::time::pause`) ; **aucune commande réseau** (pages servies par un serveur du test sur `127.0.0.1:0`) ; aucun
implémenteur ne lance `nyris-app` ni `Nyris.app` (fenêtres sans tête de gpui-kit, `gpui::TestAppContext`, faux démon
`test_support::fake_daemon_with`). Portes à chaque tâche : `nice -n 10 cargo build -j 3 -p nyris-daemon -p
nyris-pty-host` (construit aussi `nyris-fake-chrome`) ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p
<crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
`cargo fmt --all --check` ; porte Windows du démon (faux compilateur C de J12a) pour toute tâche qui touche le démon.
Aucun code GPL lu.

## Review Focus

1. **Le presse-papiers du système fuit vers la page, ou un collage brut l'atteint** : ⌘V de l'humain dans un champ,
   Ctrl+Maj+V, Maj+Inser, menu contextuel « Coller », `commands: ["paste", "pasteAndMatchStyle"]` : le démon n'envoie
   jamais `Input.dispatchKeyEvent` pour un accord de collage ni `commands` qui commence par `copy`, `cut` ou `paste` ;
   le texte arrive par `Input.insertText`. → tâche 5 (`paste_chord_never_forwarded`, `clipboard_commands_stripped`,
   `human_paste_is_insert_text`).
2. **Une carte accordée par une frappe** : Entrée tapée dans un terminal à l'instant où une carte s'affiche, Espace sur
   « Toujours », clic à 999 ms : rien d'accordé, focus gardé par le terminal. → tâche 12 (`card_never_takes_focus`,
   `card_armed_after_1s`, `always_click_only`).
3. **Le raccourci de l'app avalé par la page, ou l'inverse** : ⌘K, ⌘W, ⌘L dans une feuille `browser` restent à Nyris ;
   ⌘= zoome la page, pas l'interface ; ⌘R recharge (pas `RenameTab`) ; ⌘← va à la page dans un champ. → tâche 15
   (`browser_context_keys`, `zoom_targets_page`, `cmd_r_reloads_in_browser`, `cmd_left_by_focus`).
4. **Une page qui gèle l'app** : 60 images/s de 2 880 × 1 800 : décodage hors du fil d'interface, seule la dernière
   image en attente décodée, l'image précédente rendue par `drop_image`, demi-taille pendant le défilement. → tâche 4
   (`decode_off_main_thread`, `latest_frame_wins`, `previous_image_dropped`, `motion_half_size`).
5. **Détacher fait sortir les onglets d'autres espaces sans le dire, ou un agent détache** : la carte compte N onglets
   de M espaces ; un `ConsentAnswer` d'une connexion `Cli` est refusé ; fermer la fenêtre Chrome rattache. → tâche 11
   (`detach_card_counts`, `detach_needs_desktop_answer`, `window_close_reattaches`).
6. **Un identifiant d'authentification HTTP ou un texte collé dans un journal ou un `Debug`** : dialogue
   d'authentification rempli `factice-motdepasse`, collage `factice-colle` : aucune ligne de `tracing` ni `format!("{:?}")`
   ne les contient. → tâche 1 (`debug_never_prints_values`), tâche 8 (`auth_never_logged`).

---

### Task 1 : contrat `browser.view.v1`, `AppCommand.browser_open`, `localhost_hostnames` (seule)

**Files :** Modify `proto/nyris/v1/{browser.proto,daemon.proto,cli.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `crates/nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`.

**Interfaces :**
- Consumes : section `// J12a (browser.v1)` de `browser.proto` (`BrowserTab`, `BrowserFrame`, `BrowserChanged`,
  `ConsentKind`, `BrowserDownloadItem`), `StreamData` (`daemon.proto`), `AppCommand` (`cli.proto`, J8a : `{ string id
  = 1; bool focus = 2; oneof kind {…} }`), `ProjectSettings`, `ProjectSettingsSet` (`worktree.proto`), `require` du
  client (J5a), `CAPABILITIES`, `dispatch`, `mutates` (`server.rs`), `peer::effective_kind` (J8a).
- Produces :
  - `browser.proto`, section `// J12b (browser.view.v1)` :
    - vue : `BrowserView { string tab_id = 1; uint32 width = 2; uint32 height = 3; float scale = 4; }` (pixels CSS du
      panneau et facteur de l'écran) ; `BrowserViewOpened { uint64 stream_id = 1; BrowserPageState state = 2; }` ;
      `BrowserViewClose { uint64 stream_id = 1; }` ;
    - saisie : `BrowserInput { string tab_id = 1; uint64 stream_id = 2; oneof ev { BrowserMouse mouse = 3;
      BrowserWheel wheel = 4; BrowserKey key = 5; BrowserIme ime = 6; BrowserText text = 7; BrowserDropFiles drop_files
      = 8; } }` ; `enum MouseKind { MOUSE_KIND_UNSPECIFIED = 0; MOUSE_DOWN = 1; MOUSE_UP = 2; MOUSE_MOVE = 3; }` ;
      `BrowserMouse { MouseKind kind = 1; float x = 2; float y = 3; uint32 button = 4; uint32 click_count = 5; uint32
      modifiers = 6; }` (`x`, `y` en pixels CSS de la page ; `modifiers` : masque de CDP, Alt 1, Ctrl 2, Méta 4, Maj 8) ;
      `BrowserWheel { float x = 1; float y = 2; float dx = 3; float dy = 4; uint32 modifiers = 5; }` (deltas en
      pixels) ; `enum KeyKind { KEY_KIND_UNSPECIFIED = 0; KEY_DOWN = 1; KEY_UP = 2; KEY_RAW_DOWN = 3; KEY_CHAR = 4; }` ;
      `BrowserKey { KeyKind kind = 1; string code = 2; string key = 3; string text = 4; uint32 modifiers = 5; int32
      windows_vk = 6; repeated string commands = 7; bool auto_repeat = 8; }` ; `BrowserIme { string text = 1; int32
      selection_start = 2; int32 selection_end = 3; bool commit = 4; }` ; `BrowserText { string text = 1; }` (collage de
      l'humain) ; `BrowserDropFiles { float x = 1; float y = 2; repeated string paths = 3; }` ;
    - page : `BrowserPage { oneof op { BrowserDialogAnswer dialog_answer = 1; BrowserSelectChoose select_choose = 2;
      BrowserFileChoose file_choose = 3; BrowserAuthAnswer auth_answer = 4; BrowserFind find = 5; BrowserZoom zoom = 6;
      BrowserEmulate emulate = 7; BrowserToolsSet tools_set = 8; BrowserToolsQuery tools_query = 9; bool detach = 10;
      bool attach = 11; BrowserSiteGrant site_grant = 12; BrowserContextAction context_action = 13; BrowserHitTest
      hit_test = 14; BrowserCopySelection copy_selection = 15; BrowserHistorySearch history_search = 16;
      BrowserViewResize resize = 17; string site_grant_list = 18; BrowserDownloadOpen download_open = 19; } string tab_id
      = 60; string profile_id = 61; uint64 stream_id = 62; uint32 request_id = 63; }` (20–39 : réserve de J12b ; 40–49
      J12d ; 50–59 J12e ; `profile_id` sert le nouvel onglet sans onglet et `detach`, `attach`, `site_grant`) ;
    - opérations : `BrowserDialogAnswer { string dialog_id = 1; bool accept = 2; string prompt_text = 3; }` ;
      `BrowserSelectChoose { string select_id = 1; repeated int32 indices = 2; }` (vide = annulé) ;
      `BrowserFileChoose { string chooser_id = 1; repeated string paths = 2; }` (vide = annulé) ; `BrowserAuthAnswer {
      string auth_id = 1; string username = 2; string password = 3; bool cancel = 4; }` ; `BrowserFind { string query =
      1; bool forward = 2; bool stop = 3; }` ; `BrowserZoom { double factor = 1; }` (0 = 100 %, retire la ligne) ;
      `BrowserEmulate { string preset = 1; uint32 width = 2; uint32 height = 3; float scale = 4; bool mobile = 5; bool
      touch = 6; bool clear = 7; }` ; `BrowserToolsSet { bool console = 1; bool network = 2; bool elements = 3; }` ;
      `BrowserToolsQuery { oneof q { string response_body = 1; int64 dom_children = 2; int64 computed_style = 3; int64
      highlight = 4; string evaluate = 5; bool hide_highlight = 6; } }` ; `BrowserSiteGrant { string origin = 1; string
      permission = 2; bool granted = 3; }` ; `enum ContextAction { CONTEXT_ACTION_UNSPECIFIED = 0; CONTEXT_COPY = 1;
      CONTEXT_PASTE = 2; CONTEXT_OPEN_LINK_NEW_TAB = 3; CONTEXT_COPY_LINK = 4; CONTEXT_INSPECT = 5; CONTEXT_OPEN_SYSTEM =
      6; }` ; `BrowserContextAction { ContextAction action = 1; float x = 2; float y = 3; string paste_text = 4; }` ;
      `BrowserHitTest { float x = 1; float y = 2; }` ; `BrowserCopySelection { bool cut = 1; }` ;
      `BrowserHistorySearch { string query = 1; uint32 limit = 2; }` (limite 50 au plus) ; `BrowserViewResize { uint32
      width = 1; uint32 height = 2; float scale = 3; }` ; `BrowserDownloadOpen { string id = 1; bool confirmed = 2; }` ;
    - événements de page : `BrowserPageEvent { oneof kind { BrowserPageState page_state = 1; BrowserDialog dialog = 2;
      BrowserSelectOpen select_open = 3; BrowserFileChooser file_chooser = 4; BrowserAuth auth = 5; BrowserFindResult
      find_result = 6; BrowserToolsEntry tools_entry = 7; BrowserToolsResult tools_result = 8; BrowserEditableFocus
      editable_focus = 9; string hovered_link = 10; BrowserHit hit = 11; string selection_text = 12;
      BrowserHistoryEntries history_entries = 13; BrowserSiteGrants site_grants = 14; BrowserA11ySummary a11y_summary
      = 15; string allow_profile_password = 16; BrowserDialogClosed dialog_closed = 17; } string tab_id = 50; uint32
      request_id = 51; }` (18–29 : réserve de J12b ; 30–39 J12d ; 40–49 J12e ; `allow_profile_password` : origine du
      bandeau R18) ;
    - `BrowserPageState { string url = 1; string title = 2; bool loading = 3; bool can_back = 4; bool can_forward = 5;
      double zoom = 6; bool blanked = 7; bytes favicon = 8; string profile_id = 9; AgentAccess agent_access = 10; bool
      detached = 11; bool emulated = 12; string emulation_label = 13; bool at_left_edge = 14; bool at_right_edge = 15;
      }` (`favicon` : PNG ≤ 16 Kio ; `blanked` : page remplacée par R19 ; bords : défilement horizontal de la page,
      pour le geste) ;
    - `BrowserDialog { string dialog_id = 1; string kind = 2; string message = 3; string default_prompt = 4; string
      origin = 5; }` (`kind` : `alert`, `confirm`, `prompt`, `beforeunload`) ; `BrowserDialogClosed { string dialog_id =
      1; }` ; `BrowserSelectOption { string label = 1; bool disabled = 2; bool selected = 3; string group = 4; }` ;
      `BrowserSelectOpen { string select_id = 1; repeated BrowserSelectOption options = 2; float x = 3; float y = 4;
      float w = 5; float h = 6; bool multiple = 7; }` ; `BrowserFileChooser { string chooser_id = 1; bool multiple = 2;
      string accept = 3; }` ; `BrowserAuth { string auth_id = 1; string origin = 2; string realm = 3; string scheme = 4;
      bool proxy = 5; }` ; `BrowserFindResult { uint32 matches = 1; uint32 active = 2; }` ;
    - outils : `BrowserConsoleEntry { string level = 1; string text = 2; string source = 3; int64 at_ms = 4; }` ;
      `BrowserHeader { string name = 1; string value = 2; }` ; `BrowserNetworkEntry { string request_id = 1; string
      method = 2; string url = 3; int32 status = 4; string kind = 5; uint64 size = 6; uint32 duration_ms = 7; repeated
      BrowserHeader request_headers = 8; repeated BrowserHeader response_headers = 9; }` ; `BrowserToolsEntry { oneof
      entry { BrowserConsoleEntry console = 1; BrowserNetworkEntry network = 2; } }` ; `BrowserDomNode { int64
      backend_node_id = 1; string name = 2; repeated BrowserHeader attributes = 3; uint32 child_count = 4; string text =
      5; }` ; `BrowserToolsResult { string text = 1; bytes body = 2; repeated BrowserDomNode children = 3; repeated
      BrowserHeader styles = 4; bool truncated = 5; }` ;
    - `BrowserEditableFocus { bool focused = 1; int64 backend_node_id = 2; string input_type = 3; string autocomplete =
      4; bool password_like = 5; string origin = 6; int64 form_username_node = 7; int64 form_password_node = 8; float x
      = 9; float y = 10; float w = 11; float h = 12; }` (`password_like` : `input[type=password]` ou `autocomplete`
      `current-password|new-password|one-time-code`, règle du §5.3 ; les nœuds de formulaire servent J12e, §5.10) ;
    - `BrowserHit { string link_url = 1; bool editable = 2; bool has_selection = 3; string image_url = 4; int64
      backend_node_id = 5; }` ; `BrowserHistoryEntry { string url = 1; string title = 2; int64 visited_at_ms = 3; }` ;
      `BrowserHistoryEntries { repeated BrowserHistoryEntry entries = 1; }` ; `BrowserSiteGrants { string origin = 1;
      repeated string granted = 2; }` ; `BrowserA11ySummary { string title = 1; string url = 2; repeated string
      headings = 3; repeated string links = 4; }` (200 entrées au plus, R54) ;
    - `BrowserChanged.kind` (plage 20–29) : `BrowserSiteGrantsChanged site_grants_changed = 20;`
      `BrowserDetachChanged detach_changed = 21;` `BrowserZoomChanged zoom_changed = 22;` (23–29 réserve) ;
      `BrowserSiteGrantsChanged { string profile_id = 1; string origin = 2; }` ; `BrowserDetachChanged { string
      profile_id = 1; bool detached = 2; }` ; `BrowserZoomChanged { string profile_id = 1; string origin = 2; double
      zoom = 3; }` ;
    - `BrowserOpen { string tab_id = 1; string workspace_id = 2; }` (relayé par `AppCommand`, sans focus : J8 §5.4).
  - `daemon.proto` : `Request` 330 `BrowserView browser_view`, 331 `BrowserViewClose browser_view_close`, 332
    `BrowserInput browser_input`, 333 `BrowserPage browser_page` ; `Response` 160 `BrowserViewOpened
    browser_view_opened` ; `Event` 57 `BrowserPageEvent browser_page_event`.
  - `cli.proto` : `AppCommand.kind` 35 `BrowserOpen browser_open`.
  - `worktree.proto` : `ProjectSettings.localhost_hostnames = 43` (`bool`) ; `ProjectSettingsSet.localhost_hostnames =
    32` (`optional bool`).
  - `nyris-protocol` : `pub const CAP_BROWSER_VIEW: &str = "browser.view.v1";` (après `CAP_BROWSER`, commentaire :
    J12b) ; `build.rs` : `skip_debug` de `.nyris.v1.BrowserInput`, `.nyris.v1.BrowserPage`, `.nyris.v1.BrowserPageEvent`
    avec un `Debug` écrit à la main dans `lib.rs` (variante et tailles seulement : `BrowserInput { tab_id, ev: Key {
    code, text_len } }`, `BrowserPage { op: AuthAnswer { auth_id, username_len, password: "••••" } }`, `BrowserPageEvent
    { kind: SelectionText { len } }`, URL réduite à l'origine).
  - `client.rs` : `browser_view(&self, req: v1::BrowserView) -> Result<(v1::BrowserViewOpened, StreamRx),
    ClientError>` (modèle de `terminal_attach`), `browser_view_close(&self, stream_id: u64) -> Result<(), _>`,
    `browser_input(&self, req: v1::BrowserInput) -> Result<(), _>` (sans attente de réponse au-delà de l'accusé),
    `browser_page(&self, req: v1::BrowserPage) -> Result<(), _>` ; chacune `require(CAP_BROWSER_VIEW)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER_VIEW` ; bras 330–333 qui rendent `unsupported` (« not yet ») jusqu'à
    leur tâche ; garde commune `require_desktop(&conn) -> Result<(), v1::Error>` (`effective_kind` ≠ `Desktop` →
    `confirmation_required`) ; `mutates()` vrai pour `BrowserPage` dont l'op est `zoom`, `site_grant`, `detach`,
    `attach`, `download_open`, faux sinon (lit l'op imbriquée) ; `ProjectSettings` lit et écrit
    `localhost_hostnames` (`projects/config.rs`, clé `browser.localhost_hostnames`, comme `forge.remote`).
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; J12a fusionné (sinon arrêt) ;
  pour chaque nom repris (en-tête « Spec » et ci-dessous : `Screencast::{subscribe, set_motion, unsubscribe}`,
  `ViewSize`, `StreamChunk`, `chunk`, `ConnHandle.bulk`, `Tabs::{ensure_live, note_human_gesture}`, l'entrée
  `metrics.panel` de l'onglet et sa fonction d'application, `Engines::relaunch`, `ConsentCards::{open, on_answer}`,
  `CardSpec`, `may_answer`, `Actor`, `BrowserSettings`, `BrowserEngineProbe`, `peer::effective_kind`, `ClientKind`,
  `AppCommand`, `app_command::execute`, `rail.rs`, `Closed` de J9b),
  `grep -rn` dans `crates/` et `proto/` → nom et chemin réels ; un nom changé est corrigé **dans ce plan** et signalé ;
  un manque arrête la tâche. `grep -n` de 330–333, 160, 57 dans `daemon.proto`, de `= 35` dans le `oneof` de
  `AppCommand`, de 43 et 32 dans `worktree.proto`, et des plages 20–29, 1–39, 1–29 dans `browser.proto` → libres (sinon
  règle de la table). `grep -n browser_history_fts crates/nyris-daemon/migrations/0017_browser.sql` → noté pour la
  tâche 7 (écart 5).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `browser_view_messages_roundtrip` (`BrowserPage { find }` avec `tab_id`, `request_id = 7` ;
    `BrowserPageEvent { editable_focus }` complet ; `BrowserInput { key: { code: "KeyQ", key: "a", text: "a" } }` ;
    `AppCommand { browser_open }` → identiques après encodage et décodage) ; `j12b_numbers` (descripteurs : `Request`
    330 = `browser_view`, 333 = `browser_page` ; `Response` 160 ; `Event` 57 ; `AppCommand` 35 = `browser_open` ;
    `ProjectSettings` 43 et `ProjectSettingsSet` 32 = `localhost_hostnames` ; `BrowserPage.op` 1–19 ;
    `BrowserPageEvent.kind` 1–17 ; `BrowserChanged.kind` 20–22 ; champs hors `oneof` 60–63 et 50–51) ;
    `debug_never_prints_values` (`BrowserInput { text: "factice-colle" }`, `BrowserInput { key: { text: "factice-k" }
    }`, `BrowserPage { auth_answer: { password: "factice-motdepasse" } }`, `BrowserPage { context_action: { paste_text:
    "factice-colle" } }`, `BrowserPage { dialog_answer: { prompt_text: "factice-p" } }`, `BrowserPage { tools_query: {
    evaluate: "factice-expr" } }`, `BrowserPageEvent { selection_text: "factice-sel" }` → aucune chaîne `factice-` dans
    `format!("{:?}")`).
  - `client.rs` : `view_methods_need_cap` (faux démon sans `browser.view.v1` → `unsupported`, aucune trame envoyée).
  - `server.rs` : `hello_ack_announces_browser_view` ; `j12b_human_only` (connexion `Cli` → `BrowserInput` et
    `BrowserPage` refusés en `confirmation_required`) ; `page_mutates_by_op` (`zoom` → vrai ; `find` → faux) ;
    `localhost_hostnames_roundtrip` (`ProjectSettingsSet { localhost_hostnames: Some(true) }` puis `ProjectSettings`
    → vrai).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  browser_view_messages j12b_ debug_never_prints view_methods_need_cap hello_ack_announces_browser_view page_mutates
  localhost_hostnames` → FAIL.
- [ ] **Step 3 : implémenter** le proto, la constante, `build.rs`, les `Debug` réduits, les méthodes du client, les
  bras « not yet », `require_desktop`, `mutates`, le réglage de projet.
- [ ] **Step 4 :** même commande → PASS ; `scope_rule_exhaustive` (J11a2) vert ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « protocole : browser.view.v1 (vue, saisie, page, événements), AppCommand.browser_open,
  noms d'hôte par espace ».

### Task 2 : démon — vue d'un onglet, abonnés, état de page, événements adressés (voie D)

**Files :** Create `crates/nyris-daemon/src/browser/view.rs`, `crates/nyris-daemon/tests/browser_view.rs` ; Modify
`crates/nyris-daemon/src/{browser/mod.rs,browser/tabs.rs,server.rs}` ; Test : `#[cfg(test)]` de `view.rs`,
`tests/browser_view.rs` (démon réel, faux Chrome de J12a).

**Interfaces :**
- Consumes : `Screencast::subscribe(tab_id, view: ViewSize, conn: &ConnHandle, stream_id) ->
  Result<SubscriptionId, v1::Error>`, `Screencast::{set_motion, unsubscribe}` (J12a `screencast.rs` : accusés, 2
  images en vol, `BrowserFrame` découpé en `StreamChunk` de 256 Kio sur `ConnHandle.bulk`), `Tabs::ensure_live(tab_id)
  -> TabSession`, `last_visible_ms` (J12a `tabs.rs`), `Cdp::call`, `Cdp::subscribe` (J12a `cdp.rs`),
  `BrowserChanged.tabs` (J12a).
- Produces (`view.rs`) :
  - `pub(crate) struct Views` (dans `Browser`) : `pub(crate) async fn open(&self, state: &State, conn: &ConnHandle,
    req: v1::BrowserView) -> Result<v1::BrowserViewOpened, v1::Error>` (`require_desktop` ; `ensure_live` ; `subscribe`
    à la taille demandée ; `last_visible_ms` posé à l'ouverture et à la fermeture ; un `stream_id` par vue, tiré du
    compteur des flux du terminal ; `state` initial rempli) ; `pub(crate) fn close(&self, stream_id: u64)` (fin du
    flux par `StreamEnd` ; `unsubscribe` ; dernier abonné → J12a arrête la diffusion) ; fermeture de la connexion → toutes ses vues
    fermées ;
  - `pub(crate) fn emit(&self, tab_id: &str, request_id: u32, kind: v1::browser_page_event::Kind, to: Option<ConnId>)`
    (événement 57 envoyé aux connexions qui regardent l'onglet, ou à la seule connexion `to` qui a posé la requête ;
    **jamais** à une connexion sans vue ni requête) ;
  - suivi de l'état de page par onglet regardé (`Page.frameNavigated`, `Page.loadEventFired`,
    `Page.navigatedWithinDocument`, `Target.targetInfoChanged`, `Page.getNavigationHistory` après chaque navigation) →
    `page_state` ; favicon : URL de `link[rel~=icon]` lue par une expression fixe, octets par
    `Page.getResourceContent` (≤ 16 Kio, PNG ou ICO converti par `image`, sinon rien ; jamais de requête réseau du
    démon) ; bords horizontaux (`at_left_edge`, `at_right_edge`) lus de `scroll_x` et `css_width` de la dernière image ;
    `blanked` repris de l'état R19 de l'onglet (J12a) ;
  - `pub(crate) const PAGE_STATE_MIN_INTERVAL: Duration = Duration::from_millis(50);` (états regroupés).
- [ ] **Step 1 : tests rouges** :
  - `view.rs` : `events_addressed_not_broadcast` (deux connexions, une seule regarde l'onglet → seule elle reçoit
    `page_state` ; une requête `find` de la seconde → `find_result` à elle seule) ; `page_state_coalesced_50ms`
    (horloge simulée : dix navigations en 20 ms → un état).
  - `tests/browser_view.rs` : `view_opens_stream_with_frames` (faux Chrome qui émet trois `Page.screencastFrame` →
    trois `BrowserFrame` reçus sur le `stream_id`, accusés `Page.screencastFrameAck` dans le journal du faux Chrome) ;
    `view_sets_last_visible` ; `view_close_ends_stream` (`StreamEnd`, puis `Page.stopScreencast` au journal) ;
    `conn_drop_closes_views` ; `view_needs_desktop` (`Cli` → `confirmation_required`) ; `favicon_bounded_16k`
    (icône factice de 40 Kio → `favicon` vide) ; `blanked_in_state` (onglet marqué R19 par J12a → `blanked` vrai).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 events_addressed page_state_coalesced view_opens
  view_sets_last view_close conn_drop_closes view_needs_desktop favicon_bounded blanked_in_state` → FAIL.
- [ ] **Step 3 : implémenter** `Views`, les bras 330 et 331, l'état de page.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : vue d'un onglet, état de page, événements adressés ».

### Task 3 : app — feuille `browser`, stationnement, onglet fermé, `AppCommand.browser_open` (voie A)

**Files :** Create `crates/nyris-app/src/browser/{mod.rs,leaf.rs}` ; Modify `crates/nyris-app/src/{view_slot.rs,
tab_area.rs,space_doc.rs,daemon_link.rs,parking.rs,app_command.rs,tab_title.rs,main.rs}` ; Test : `#[cfg(test)]` de
`leaf.rs`, `view_slot.rs`, `space_doc.rs`, `app_command.rs`.

**Interfaces :**
- Consumes : `make_view`, `view_title`, `kind_label` (`view_slot.rs` : `"browser" => "Navigateur"` existe déjà),
  `render_view_slot`, `slot_text`, `TabKey`, `to_park` (`parking.rs`), `SpaceDoc::update`, `Doc::insert_tab` (J4a),
  `app_command::execute` (J8a), `client.browser_view`, `browser_tab_list`, `browser_tab_open`, `browser_tab_close`
  (J12a), `BrowserChanged.tabs` (J12a), `BrowserPageEvent` (tâche 1).
- Produces :
  - `leaf.rs` : `pub(crate) struct BrowserLeaf { leaf_id: String, tab_id: String, stream: Option<u64>, state:
    v1::BrowserPageState, size: ViewSize, … }` (entité tenue par `TabArea` par identifiant de feuille, comme `DiffTab`)
    ; `impl BrowserLeaf { pub(crate) fn new(leaf: String, extra: &Map<String, Value>, doc: Entity<SpaceDoc>, window,
    cx) -> Self; pub(crate) fn park(&mut self, cx); pub(crate) fn unpark(&mut self, window, cx); pub(crate) fn
    on_event(&mut self, ev: &v1::BrowserPageEvent, cx); }` ; feuille stationnée → `browser_view_close` et images
    lâchées (`drop_image`) ; revenue → `browser_view` ;
  - `view_slot.rs` : bras `"browser"` de `make_view` (`{"view": "browser", "tab": "<id>"}` ; `"tab": ""` = page « Nouvel
    onglet », tâche 7) ; `view_title("browser", extra)` → titre de la page gardé par la feuille (sinon « Nouvel
    onglet ») ; `view_focus` → focus de la feuille ;
  - `space_doc.rs` : une feuille `browser` dont l'onglet n'existe plus (`BrowserTabGone`, J12a) montre « Onglet
    fermé » puis est retirée au `reconcile` suivant ; **seule** la sorte `browser` est concernée ;
  - `browser/mod.rs` : `pub(crate) enum Placement { Tab, SplitRight, Beside(String) }` ; `pub(crate) fn
    open_browser_tab(workspace_id: &str, url: &str, profile: Option<String>, placement: Placement, focus: bool, window:
    &mut Window, cx: &mut App)` (`BrowserTabOpen { show: true }` puis feuille `{"view": "browser", "tab": <id>}`) ;
    `pub(crate) fn show_tab(workspace_id: &str, tab_id: &str, focus: bool, window, cx)` (feuille existante activée,
    sinon ajoutée) ;
  - `app_command.rs` : bras `browser_open` → `show_tab(…, focus: command.focus)` ; un onglet créé par un agent entre
    dans la disposition de son espace **sans voler le focus** (J8 §5.4 : `focus` faux) ; `AppCommandDone { focused:
    false }` ;
  - veille d'un espace (J3d) : `BrowserTabClose { workspace_id, keep: true }` (J12a) pour tous ses onglets.
- [ ] **Step 1 : tests rouges** (faux démon `test_support::fake_daemon_with`) : `browser_leaf_from_slot` (feuille
  `{"view":"browser","tab":"t1"}` → `BrowserLeaf`, `browser_view` reçu par le faux démon avec la taille du panneau) ;
  `browser_title_from_page` (`page_state { title: "Accueil" }` → titre d'onglet « Accueil ») ;
  `parked_leaf_closes_stream` (feuille cachée au-delà de la politique de `parking.rs` → `browser_view_close`, aucune
  image gardée ; revenue → nouveau `browser_view`) ; `closed_tab_leaf_removed_on_reconcile` (sorte `diff` non
  retirée) ; `agent_tab_added_without_focus` (`AppCommand { focus: false, browser_open }` → feuille ajoutée, focus
  inchangé sur le terminal) ; `no_view_cap_shows_slot` (sans `browser.view.v1` → `slot_text("browser")`) ;
  `sleep_unloads_tabs` (espace mis en veille → `BrowserTabClose { keep: true, workspace_id }`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 browser_leaf_from browser_title
  parked_leaf closed_tab_leaf agent_tab_added no_view_cap sleep_unloads` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « app : feuille browser, stationnement, onglet fermé, ouverture sans focus ».

### Task 4 : app — images : VideoToolbox et `surface()` sous macOS, `zune-jpeg` ailleurs, mesure (voie A)

**Files :** Create `crates/nyris-app/src/browser/{frames.rs,frames_macos.rs}` ; Modify `crates/nyris-app/Cargo.toml`,
`crates/nyris-app/src/browser/leaf.rs` ; Test : `#[cfg(test)]` de `frames.rs`, `frames_macos.rs`.

**Interfaces :**
- Consumes : `StreamChunk { item, index, count, part, mime, total }` et `BrowserFrame` (J12a : `jpeg`, `width`,
  `height`, `css_width`, `css_height`, `scroll_x`, `scroll_y`, `page_scale`, `captured_at_ms`, `dropped`), recollage
  des morceaux d'un même `item` (forme de `collect_stream` du client, J12a), flux de la vue (tâche 3), `cx.background_executor()`,
  `Window::drop_image`, `surface()` (gpui 0.3.0), `BrowserViewResize` (tâche 1).
- Produces :
  - `frames.rs` : `pub(crate) enum Decoded { #[cfg(target_os = "macos")] Pixel(CFRetained<CVPixelBuffer>),
    Image(Arc<RenderImage>) }` ; `pub(crate) struct FrameSlot` (image peinte, une en décodage, **une** en attente : la
    plus récente remplace l'attente) ; `pub(crate) fn decode_jpeg(bytes: &[u8]) -> Result<RenderImage, DecodeError>`
    (`zune-jpeg` vers BGRA, hors du fil d'interface) ; à chaque nouvelle image peinte : `window.drop_image(précédente)`
    ; `pub(crate) struct DecodeStats` (512 derniers temps ; `median_ms()`, `p95_ms()`) ; `pub(crate) fn
    source_size(panel_css: (f32, f32), scale: f32, moving: bool) -> (u32, u32)` (pur : repos `css × scale`,
    mouvement la moitié) ; `pub(crate) const MOTION_REST: Duration = Duration::from_millis(300);` ; la feuille envoie
    `BrowserPage.resize` (op 17) à chaque changement de taille du panneau ou de mouvement (défilement, saisie de moins de
    300 ms), J12a relance la diffusion à la nouvelle taille ;
  - `frames_macos.rs` (`#[cfg(target_os = "macos")]`) : `pub(crate) struct VtDecoder` (session `VTDecompressionSession`
    créée sur une description `CMVideoFormatDescription` de codec `kCMVideoCodecType_JPEG` à la taille de l'image ;
    attributs de sortie `kCVPixelBufferPixelFormatTypeKey = kCVPixelFormatType_420YpCbCr8BiPlanarFullRange` et
    `kCVPixelBufferIOSurfacePropertiesKey = {}`) ; `pub(crate) fn decode(&mut self, jpeg: &[u8]) ->
    Result<CFRetained<CVPixelBuffer>, DecodeError>` ; session recréée si la taille change ; échec de création ou de
    décodage → repli `decode_jpeg` pour la session de la feuille, journalisé une fois (taille et code d'erreur, jamais
    les octets) ; `leaf.rs` peint `surface(pixel)` sous macOS, `img(render_image)` ailleurs ;
  - **vérification de gpui 0.3.0 au Step 0** (spec R22 : « vérifié à la tâche 1 de J12b dans les sources de gpui
    0.3.0 ») : lecture des sources de gpui 0.3.0 (Apache-2.0) du registre local, `surface()` et le moteur Metal :
    format accepté et IOSurface exigée ; si le format diffère, le format accepté par gpui est pris et noté ici.
    (Déplacée de la tâche 1 à celle-ci, qui est la première à en dépendre ; même vérification.)
- [ ] **Step 1 : tests rouges** : `decode_off_main_thread` (le décodage tourne sur l'exécuteur de fond ; le fil
  d'interface ne voit que le résultat) ; `latest_frame_wins` (trois images arrivées pendant un décodage → seule la
  troisième décodée) ; `previous_image_dropped` (trois images peintes → deux `drop_image`) ; `stats_median_p95`
  (valeurs connues → médiane, 95e centile exacts) ; `motion_half_size` (`source_size((800., 600.), 2., true)` =
  (800, 600), au repos (1600, 1200)) ; `motion_rest_after_300ms` (horloge simulée : saisie à t, `resize` au repos à
  t + 300 ms) ; `vt_decodes_fixture` (macOS : JPEG de 64 × 32 produit par `image` dans le test → `CVPixelBuffer` de
  64 × 32, format bi-planaire plein) ; `vt_failure_falls_back` (macOS : octets invalides → repli `zune-jpeg`, une ligne
  de journal).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 decode_off latest_frame previous_image
  stats_median motion_half motion_rest vt_decodes vt_failure` → FAIL.
- [ ] **Step 3 : implémenter** ; `objc2-video-toolbox` et `objc2-core-media` ajoutés sous la cible macOS, version de
  la famille 0.3.2 relevée par `cargo tree -i objc2-core-video`, licence contrôlée.
- [ ] **Step 4 :** → PASS ; `nice -n 10 cargo tree -p nyris-app -e normal --prefix none --format '{p} {l}' | sort -u`
  sans GPL ; portes.
- [ ] **Step 5 : commit** « app : images du navigateur, VideoToolbox sous macOS, zune-jpeg ailleurs, mesure ».

### Task 5 : saisie de l'humain — souris, molette, clavier, IME, fichiers glissés, presse-papiers (voie D)

**Files :** Create `crates/nyris-daemon/src/browser/input.rs`, `crates/nyris-app/src/browser/input.rs` ; Modify
`crates/nyris-daemon/src/{browser/view.rs,browser/tabs.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test :
`#[cfg(test)]` des deux `input.rs`, `tests/browser_view.rs`.

**Interfaces :**
- Consumes : `Cdp::call`, `Tabs::note_human_gesture(tab_id)` (J12a `tabs.rs` : la table du §5.4 traite comme
  « Humain » une navigation qui suit un geste de moins de 2 s), `dead_key.rs` (J4d), `InputHandler` de
  gpui, presse-papiers de gpui (`cx.read_from_clipboard`, `cx.write_to_clipboard`).
- Produces :
  - démon `input.rs` (signatures communes avec J12c, voir Carte) : `pub(crate) fn strip_clipboard_commands(cmds:
    &[String]) -> Vec<String>` (retire toute commande dont le nom en minuscules commence par `copy`, `cut` ou
    `paste`) ; `pub(crate) fn is_paste_chord(key: &v1::BrowserKey) -> bool` (`KeyV` avec Méta **ou** Ctrl sur tous les
    OS, quels que soient les autres modificateurs ; `Insert` avec Maj) ; `pub(crate) async fn dispatch_key(cdp: &Cdp,
    session: &str, key: &v1::BrowserKey, paste_text: Option<&str>) -> Result<(), v1::Error>` (accord de collage :
    `paste_text` présent → `Input.insertText`, absent → ignoré ; `commands` filtrés ; sinon `Input.dispatchKeyEvent` avec
    `type` (`keyDown`, `keyUp`, `rawKeyDown`, `char`), `code`, `key`, `text`, `modifiers`, `windowsVirtualKeyCode`,
    `autoRepeat`) ; `pub(crate) async fn dispatch_mouse(cdp, session, m: &v1::BrowserMouse)` (`Input.dispatchMouseEvent`
    `mousePressed|mouseReleased|mouseMoved`, `button` `left|middle|right|back|forward`, `clickCount`) ; `pub(crate) async
    fn dispatch_wheel(cdp, session, w: &v1::BrowserWheel)` (`mouseWheel`, `deltaX`, `deltaY` en pixels) ; bras 332 pour
    l'humain : `paste_text = None` (le collage de l'humain arrive en `BrowserText`) ; `BrowserText` → `Input.insertText`
    ; `BrowserIme` → `Input.imeSetComposition { text, selectionStart, selectionEnd }`, `commit` → `Input.insertText` ;
    `BrowserDropFiles` → `DOM.getNodeForLocation` puis `DOM.setFileInputFiles` sur le champ fichier visé (chemins de
    l'humain), sinon `Input.dispatchDragEvent` (`dragEnter`, `dragOver`, `drop` avec `data.files`) ; chaque souris
    pressée, touche Entrée ou `BrowserText` appelle `note_human_gesture` (table §5.4) et pose l'instant de saisie
    humaine que J12c lit pour R27 (« une entrée humaine dans l'onglet suspend les actions d'agent sur cet onglet 3 s »
    : J12b pose la donnée, J12c applique la règle) ; mouvement → `set_motion(tab, true)`, repos 300 ms après la
    dernière saisie (horloge du démon) ;
  - app `input.rs` : `pub(crate) fn key_event(ev: &KeyDownEvent, platform: Platform) -> KeyRoute` (pur ; `enum
    KeyRoute { Send(v1::BrowserKey), Copy, Cut, Paste, Nyris }`) : texte produit pour AZERTY (touche physique `KeyQ` →
    texte `a`), `windows_vk` pour Entrée 13, Tab 9, Échap 27, Retour arrière 8, Suppr 46, flèches 37–40, Début 36, Fin
    35, Page 33/34, F1–F12 112–123 ; sous macOS ⌘A → `commands: ["selectAll"]`, ⌘Z → `["undo"]`, ⌘⇧Z → `["redo"]` ;
    ⌘C → `Copy`, ⌘X → `Cut`, ⌘V → `Paste` (Ctrl hors macOS) ; ⌘C → `BrowserPage.copy_selection { cut: false }`, la
    `selection_text` reçue est écrite dans le presse-papiers par l'app ; ⌘X → `cut: true` (le démon lit la sélection,
    puis `Input.dispatchKeyEvent` Suppr) ; ⌘V → texte du presse-papiers lu par l'app → `BrowserText` ; souris en pixels
    CSS (`css_width / largeur peinte`) ; molette en pixels, phase inertielle relayée ; IME par l'`InputHandler` de la
    feuille (`replace_and_mark_text_in_range` → `BrowserIme`, `replace_text_in_range` → `commit`) ; boutons 4 et 5 →
    précédent, suivant ; fichiers glissés du Finder → `BrowserDropFiles`.
  - **Vérification sur la version minimale** (Step 4, `live-engines`) : `Input.imeSetComposition` et
    `Input.dispatchDragEvent` sur Chrome 142 ; s'ils échouent, `insertText` seul et glisser refusé avec le toast
    « Glisser des fichiers : non pris en charge par ce Chrome ».
- [ ] **Step 1 : tests rouges** :
  - démon : `clipboard_commands_stripped` (`["copy", "selectAll", "paste", "pasteAndMatchStyle", "cutX"]` →
    `["selectAll"]`) ; `paste_chord_never_forwarded` (`Meta+KeyV`, `Ctrl+KeyV`, `Ctrl+Shift+KeyV`, `Meta+Alt+Shift+KeyV`,
    `Shift+Insert` → aucun `Input.dispatchKeyEvent` au journal du faux Chrome) ; `human_text_is_insert_text`
    (`BrowserText { "factice-colle" }` → `Input.insertText`) ; `drop_sets_file_input` ; `human_gesture_marked`
    (clic → instant du geste humain posé) ; `input_never_logged` (abonné `tracing` de test : aucune ligne ne contient
    `factice-`).
  - app : `azerty_text_keys` (`KeyQ` → `a` ; `é`, `@`, `€`) ; `named_keys_carry_vk` ; `mac_commands_mapped` (⌘A, ⌘Z,
    ⌘⇧Z) ; `human_paste_is_insert_text` (⌘V → `BrowserText` avec le texte du presse-papiers de test, aucune `BrowserKey`)
    ; `copy_reads_selection` (⌘C → `copy_selection`, puis `selection_text` → presse-papiers) ; `mouse_css_coordinates` ;
    `ime_composition_forwarded` ; `back_forward_buttons`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 clipboard_commands paste_chord human_text human_gesture_marked drop_sets input_never_logged
  azerty_text named_keys mac_commands human_paste copy_reads mouse_css ime_composition back_forward_buttons` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `ime_and_drag_live` (`live-engines`, CI) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : saisie de l'humain, presse-papiers par Nyris seulement ».

### Task 6 : barre — adresse et recherche, navigation, zoom par site, trouver, lien survolé, bandeaux, geste d'historique (voie A)

**Files :** Create `crates/nyris-app/src/browser/{bar.rs,swipe.rs}`, `crates/nyris-daemon/src/browser/page.rs` ; Modify
`crates/nyris-app/src/browser/leaf.rs`, `crates/nyris-daemon/src/{browser/mod.rs,db/browser.rs,server.rs}` ; Test :
`#[cfg(test)]` de `bar.rs`, `swipe.rs`, `page.rs`.

**Interfaces :**
- Consumes : `BrowserTabNavigate { goto, back, forward, reload, reload_no_cache, stop }` (J12a), `BrowserSettings
  { search_engine }` (J12a), entrée `metrics.panel` de l'onglet (J12a `screencast.rs` : « zoom et émulation de J12b s'y
  ajoutent sans rappeler la méthode CDP ») et sa fonction d'application,
  `browser_site_zoom` (migration J12a), `Db` (`db/browser.rs`), événements de défilement à phase de gpui
  (`ScrollWheelEvent { touch_phase }`).
- Produces :
  - app `bar.rs` : `pub(crate) const SEARCH_ENGINES: [(&str, &str); 5] = [("duckduckgo",
    "https://duckduckgo.com/?q={query}"), ("google", "https://www.google.com/search?q={query}"), ("bing",
    "https://www.bing.com/search?q={query}"), ("brave", "https://search.brave.com/search?q={query}"), ("kagi",
    "https://kagi.com/search?q={query}")];` ; `pub(crate) fn resolve_input(text: &str, engine: &str) -> String` (pur :
    `?` en tête → recherche ; schéma connu, `localhost`, `*.localhost`, `hôte.tld`, `hôte:port`, IPv4, `[IPv6]` → URL,
    `http://` pour la boucle locale et `*.localhost`, `https://` sinon ; sinon recherche, requête encodée en
    pourcentage dans le modèle) ; barre de 28 px avant zoom (`zoom::scaled(28.)`) : précédent, suivant, recharger (Maj :
    sans cache), arrêter, adresse, pastille de zoom si ≠ 100 %, pastille d'émulation (tâche 10), menu ⋯ (profils,
    autorisations du site, outils, fenêtre détachée, navigateur du système, journal des agents posé par J12c) ; « Trouver
    » (⌘F) : champ, compte « 3 sur 12 », Entrée et Maj+Entrée, Échap ferme et envoie `stop` ; lien survolé
    (`hovered_link`) en bas à gauche de l'image ; bandeaux : R19 (`blanked`) « Cette page a changé d'adresse vers le
    réseau local : remplacée par une page vide » ; R18 (`allow_profile_password`) « Les agents lisent ce profil — Créer
    un profil à vous » (lien vers le volet Navigateur, tâche 13), une fois par origine et par feuille ;
  - app `swipe.rs` (en-tête : `HistorySwipeIndicator.tsx` d'Orca) : `pub(crate) struct Swipe` ; `pub(crate) fn
    on_scroll(&mut self, phase: TouchPhase, dx: f32, dy: f32, at_left: bool, at_right: bool) -> SwipeOutcome` (pur ;
    `enum SwipeOutcome { None, Progress { back: bool, progress: f32 }, Back, Forward, Cancel }`) : geste à deux doigts du
    trackpad seulement (événements à phase), delta horizontal dominant (|dx| > 2 |dy| sur le cumul), page déjà au bord
    (`at_left_edge` pour précédent, `at_right_edge` pour suivant), progression = cumul / 120 px, armé à 1, `Back` ou
    `Forward` à la fin du geste armé, sinon `Cancel` ; flèche qui suit le geste (cercle de 32 px, icône Lucide
    `arrow-left`/`arrow-right`, opacité = progression ; aucune animation si « réduire les animations ») ; macOS
    seulement (les autres OS n'ont pas d'événement à phase dans gpui 0.3.0 : relevé au Step 3) ;
  - démon `page.rs` : op `zoom` (CDP n'a pas de zoom de navigateur ; zoom `z` posé dans l'entrée `metrics.panel`
    de l'onglet : largeur CSS `largeur / z`, `deviceScaleFactor = scale × z`, ce qui refait la mise en page comme le zoom
    de Chrome ; valeur gardée dans `browser_site_zoom` par profil et origine, reprise à chaque navigation vers cette
    origine ; `factor = 0` retire la ligne) ; paliers de Chrome `pub(crate) const ZOOM_STEPS: [f64; 17] = [0.25, 0.33,
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];` (bornes du `CHECK` de J12a) ;
    `BrowserChanged.zoom_changed` ; op `find` (expression fixe `window.find(q, false, !forward, true)` et décompte par un
    `TreeWalker` sur le texte, écrite dans le code, `q` passé en argument par `Runtime.callFunctionOn`, jamais
    concaténé ; `stop` → sélection vidée) → `find_result` ; `editable_focus` et `hovered_link` par une liaison
    `Runtime.addBinding { name: "__nyrisPage" }` et un script fixe posé par `Page.addScriptToEvaluateOnNewDocument`
    (écouteurs `focusin`, `focusout`, `mouseover` sur `a[href]`) ; `allow_profile_password` émis au premier
    `editable_focus { password_like }` sur une origine non locale d'un profil `allow` (R18).
- [ ] **Step 1 : tests rouges** :
  - `bar.rs` : `resolve_input_cases` (`localhost:5173` → `http://localhost:5173/` ; `api.localhost` →
    `http://api.localhost/` ; `exemple.fr` → `https://exemple.fr/` ; `? rust` → DuckDuckGo `q=rust` ; `rust gpui` →
    `q=rust%20gpui` ; modèle `https://s.test/?q={query}` ; `[::1]:8080` → `http://[::1]:8080/`) ;
    `banners_shown_once` (R19 et R18 : texte exact, une fois).
  - `swipe.rs` : `swipe_back_at_left_edge` (cumul de 130 px vers la droite, `at_left` → `Back`) ;
    `swipe_ignored_off_edge` ; `swipe_vertical_dominant_ignored` ; `swipe_cancel_below_threshold`.
  - `page.rs` (faux Chrome) : `zoom_per_site_and_profile` (deux origines, deux profils → quatre valeurs distinctes,
    reprises à la navigation) ; `zoom_relayout_metrics` (`z = 1.25`, panneau 1 000 px, échelle 2 → largeur 800,
    `deviceScaleFactor` 2,5) ; `find_counts` ; `find_query_not_concatenated` (requête `"');alert(1);//"` → envoyée en
    argument, l'expression du journal est la constante) ; `editable_focus_tracked` ; `allow_password_banner_once`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 resolve_input banners_shown swipe_ zoom_per_site zoom_relayout find_counts find_query
  editable_focus_tracked allow_password_banner` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `zoom_relayout_live` (`live-engines` : `innerWidth` lu après un zoom de 125 % = largeur /
  1,25) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : barre, zoom par site, trouver, bandeaux, geste d'historique ».

### Task 7 : page « Nouvel onglet », historique plein texte, rouvrir l'onglet navigateur fermé (voie A)

**Files :** Create `crates/nyris-app/src/browser/new_tab.rs` ; Modify `crates/nyris-app/src/browser/{leaf.rs,mod.rs}`,
`crates/nyris-app/src/recent.rs` (J9b), `crates/nyris-daemon/src/{browser/page.rs,db/browser.rs}` ; Test :
`#[cfg(test)]` de `new_tab.rs`, `page.rs`, `db/browser.rs`.

**Interfaces :**
- Consumes : `browser_history` et `browser_history_fts` (J12a ; écart 5), `browser_tab_list` (J12a), `resolve_input`
  (tâche 6), `Closed` et `ReopenClosedTab` (J9b `recent.rs`).
- Produces :
  - démon : op `history_search` (profil de `profile_id`, sinon celui de l'onglet ; `browser_history_fts MATCH` sur
    les jetons de la requête, chacun entre guillemets doubles avec `"` doublé, suffixe `*` ; 50 au plus, plus récentes
    d'abord ; requête vide → 50 dernières visites) → `history_entries` ; `Db::history_search(profile_id, query, limit)
    -> Result<Vec<HistoryRow>>` dans `db/browser.rs` ;
  - app `new_tab.rs` (en-tête : `browser-pane/new-tab/` d'Orca) : page « Nouvel onglet » de la feuille `{"view":
    "browser", "tab": ""}` : champ, sections « Onglets ouverts » (de l'espace, tous profils), « Historique » (profil par
    défaut de l'espace), « Aller à » (URL), « Rechercher » ; flèches, Entrée ; **aucune suggestion du réseau** (aucune
    requête autre que `browser_tab_list` et `history_search`) ; choisir un onglet ouvert l'active, le reste crée
    l'onglet dans la feuille ; `pub(crate) fn rank(query: &str, open: &[OpenEntry], history: &[v1::BrowserHistoryEntry])
    -> Vec<Entry>` (pur : préfixe d'hôte d'abord, puis sous-chaîne du titre, puis récence ; doublons d'URL fusionnés) ;
  - rouvrir : la pile `Closed` de J9b garde `{url, profile_id}` d'une feuille `browser` fermée ; « Rouvrir l'onglet
    navigateur fermé » la recrée à sa position (l'historique arrière n'est pas rendu : URL seule).
- [ ] **Step 1 : tests rouges** : `history_fts_by_profile` (deux profils, mêmes mots → seul le profil demandé) ;
  `history_query_quoted` (requête `a" OR 1` → aucune erreur FTS, jeton cherché tel quel) ; `rank_prefers_host_prefix` ;
  `new_tab_no_network` (saisie dans la page → seules `browser_tab_list` et `history_search` vues par le faux démon) ;
  `reopen_closed_browser_tab` (feuille fermée → rouverte avec son URL et son profil).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 history_fts history_query_quoted rank_prefers new_tab_no reopen_closed_browser` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : nouvel onglet, historique plein texte, rouvrir ».

### Task 8 : natifs — `<select>`, sélecteur de fichier, dialogues JavaScript, authentification HTTP, menu contextuel (voie D)

**Files :** Create `crates/nyris-daemon/src/browser/natives.rs`, `crates/nyris-app/src/browser/natives.rs` ; Modify
`crates/nyris-daemon/src/{browser/view.rs,browser/tabs.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test :
`#[cfg(test)]` des deux `natives.rs`, `tests/browser_view.rs`.

**Interfaces :**
- Consumes : `Cdp`, `Views::emit` (tâche 2), entrée `Fetch` de l'onglet (J12a : `Fetch.enable` posé sur la cible
  navigateur par J12a ; J12b n'appelle jamais `Fetch.enable` lui-même, il demande `handleAuthRequests` par l'entrée de
  J12a), `browser_route::open_url` (tâche 13 ; `cx.open_url` en attendant), `cx.prompt_for_paths`.
- Produces :
  - démon `natives.rs` : à la création de chaque onglet (`tabs.rs`) : `Page.setInterceptFileChooserDialog { enabled:
    true }` ; liaison `__nyrisSelect` (script fixe : écouteur `mousedown` en capture sur `select` qui empêche l'ouverture
    native et envoie options, position, `multiple`) → `select_open` ; un **seul** écouteur
    `Page.javascriptDialogOpening` par onglet (`tabs.rs`, champ `pending_dialog` ; voir Carte) → `dialog` (sans vue :
    dialogue laissé en attente pour J12c `dialog accept|dismiss`) ; `Page.javascriptDialogClosed` → `dialog_closed` ;
    `Fetch.authRequired` → `auth` ; réponses : `Page.handleJavaScriptDialog { accept, promptText }` ;
    `select_choose` par une expression fixe (`Runtime.callFunctionOn` sur l'objet du `select`, indices en argument)
    qui règle les options puis émet `input` et `change` ; `file_choose` → `DOM.setFileInputFiles { files,
    backendNodeId }` (chemins de l'humain ; vide = annulé) ; `auth_answer` → `Fetch.continueWithAuth {
    authChallengeResponse: { response: ProvideCredentials | CancelAuth, username, password } }` (identifiants jamais
    gardés ni journalisés) ; répartiteur de `Fetch.authRequired` : une vue ouverte → dialogue ; sinon (et sans
    identifiants de test de J12c) `CancelAuth` (aucune requête ne reste suspendue) ; `hit_test` →
    `DOM.getNodeForLocation`, lien parent, éditable, sélection → `hit` ; `copy_selection` → expression fixe
    `getSelection().toString()` → `selection_text` (64 Kio au plus), `cut` → `Input.dispatchKeyEvent` Suppr ;
    `context_action` : `CONTEXT_PASTE` → `Input.insertText(paste_text)`, `CONTEXT_OPEN_LINK_NEW_TAB` →
    `BrowserTabOpen` dans le même espace et profil, `CONTEXT_INSPECT` → outils Éléments sur le nœud (tâche 9) ;
  - app `natives.rs` : menu GPUI d'un `<select>` à la position rendue (groupes, désactivés, choisi, multiple) ;
    dialogue de Nyris (alerte, confirmation, saisie, « Quitter la page ? ») ; dialogue d'identifiants (« Nyris ne garde
    pas ces identifiants ») ; sélecteur de fichier du système (`cx.prompt_for_paths`, `multiple`, `accept` traduit en
    extensions) ; menu contextuel (Copier, Coller, Ouvrir le lien dans un nouvel onglet, Copier l'adresse du lien,
    Inspecter, Ouvrir dans le navigateur du système) ; champs `date` et `color` : saisie au clavier (aucun sélecteur
    refait).
- [ ] **Step 1 : tests rouges** : démon `dialog_forwarded_to_view` ; `dialog_waits_without_view` ;
  `select_choose_emits_change` (l'expression du journal est la constante, les indices en argument) ;
  `auth_without_view_cancelled` ; `auth_never_logged` (réponse `factice-motdepasse` → abonné `tracing` sans
  `factice-`, journal du faux Chrome : `continueWithAuth` reçu) ; `file_chooser_human_paths` ;
  `paste_context_is_insert_text` ; app `native_select_menu` ; `js_dialog_shown` ; `context_menu_items` (six entrées,
  ordre exact).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 dialog_forwarded dialog_waits select_choose auth_without auth_never file_chooser_human
  paste_context native_select js_dialog context_menu` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `select_menu_native` et `file_chooser_intercepted` (`live-engines`, spec §6) ; portes ;
  porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : select, fichiers, dialogues, authentification, menu contextuel natifs ».

### Task 9 : outils — Console, Réseau, Éléments (voie D)

**Files :** Create `crates/nyris-daemon/src/browser/tools.rs`, `crates/nyris-app/src/browser/tools.rs` ; Modify
`crates/nyris-daemon/src/{browser/view.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs` ; Test : `#[cfg(test)]`
des deux `tools.rs`, `tests/browser_view.rs`.

**Interfaces :**
- Consumes : `Views::emit`, `Cdp`, `DecodeStats` (tâche 4), masquage des en-têtes de J12a (s'il existe ; sinon posé
  ici dans `tools.rs` et repris par J12c).
- Produces :
  - **Step 0 (essai, 30 min au plus)** sous `live-engines` : `Target.openDevTools` sur un onglet sans tête, puis
    `Page.startScreencast` sur la cible des DevTools (spec §5.5 : « Le plan essaie d'abord la diffusion de la cible de
    `Target.openDevTools` »). Si l'image arrive et la saisie y marche, la tâche se réduit à montrer cette cible dans le
    panneau des outils (même chemin d'images que la feuille) et le reste ci-dessous est retiré ; le rapport de tâche dit
    lequel des deux est livré ;
  - démon `tools.rs` : op `tools_set` (console : `Runtime.enable`, `Log.enable`, `Runtime.consoleAPICalled`,
    `Log.entryAdded`, `Runtime.exceptionThrown` → `tools_entry.console` ; réseau : `Network.enable`,
    `requestWillBeSent`, `responseReceived`, `loadingFinished`, `loadingFailed` → `tools_entry.network`, **500 entrées
    au plus par vue**, les plus anciennes lâchées) ; en-têtes `Authorization`, `Cookie`, `Set-Cookie`,
    `Proxy-Authorization` rendus `••••` à l'humain aussi (le panneau n'est pas un outil de secrets ; « Copier la
    valeur » absent) ; op `tools_query` : `response_body` (`Network.getResponseBody`, 4 Mio au plus, `truncated`),
    `dom_children` (`DOM.requestChildNodes { depth: 1 }`), `computed_style` (`CSS.getComputedStyleForNode`),
    `highlight` (`Overlay.highlightNode`), `hide_highlight`, `evaluate` (ligne de la Console de l'humain :
    `Runtime.evaluate { returnByValue: false }`, résultat en texte, 64 Kio au plus ; seule évaluation libre de J12b,
    réservée à `Desktop`, jamais journalisée) → `tools_result` ;
  - app `tools.rs` (en-tête : `browser-pane/devtools-dock/` d'Orca) : panneau ancré au bord de la feuille (bas ou
    droite), onglets Console, Réseau, Éléments ; ligne d'évaluation ; liste des requêtes, détail, corps à la demande ;
    arbre DOM, styles, surbrillance au survol ; ligne « Décodage des images : médiane x ms, 95e centile y ms » ;
    empreinte mémoire du moteur (`BrowserEngine.footprint_bytes`, J12a) ; rangées de 22 px avant zoom.
- [ ] **Step 1 : tests rouges** : démon `console_entries_streamed` ; `network_entries_capped_500` (600 requêtes → 500
  entrées, les 100 premières lâchées) ; `response_body_capped_4m` ; `secret_headers_masked_for_human`
  (`Authorization: Bearer factice-jeton` → `••••`) ; `evaluate_never_logged` ; app `tools_tabs_render` ;
  `decode_stats_line`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 console_entries network_entries response_body secret_headers evaluate_never tools_tabs
  decode_stats_line` → FAIL.
- [ ] **Step 3 : implémenter** (après l'essai du Step 0).
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : outils Console, Réseau, Éléments ».

### Task 10 : émulation d'appareil, tailles de viewport, étagère de téléchargements (voie A)

**Files :** Create `crates/nyris-app/src/browser/{emulation.rs,downloads.rs}` ; Modify
`crates/nyris-daemon/src/{browser/page.rs,server.rs}`, `crates/nyris-app/src/browser/{bar.rs,leaf.rs}` ; Test :
`#[cfg(test)]` de `emulation.rs`, `downloads.rs`, `page.rs`.

**Interfaces :**
- Consumes : entrée `metrics.panel` de l'onglet (J12a) et sa fonction d'application,
  `BrowserDownload { list, save_to, cancel, remove, reveal }`, `BrowserDownloadsChanged`, `BrowserDownloadItem
  { launchable, reason }` (J12a), `files::guard::launchable` (J9a), `confirm` de l'app (J8a, `menu::confirm`).
- Produces :
  - app `emulation.rs` (en-tête : `browser-viewport-presets.ts` et `browser-viewport-preset-label.ts` d'Orca, écart 3)
    : `pub(crate) struct Preset { pub id: &'static str, pub label: &'static str, pub width: u32, pub height: u32, pub
    scale: f32, pub mobile: bool }` ; `pub(crate) const PRESETS: [Preset; 7]` (`mobile-s` « Mobile S — 320 × 568 » ×2
    mobile ; `mobile-m` 375 × 667 ; `mobile-l` 425 × 812 ; `tablet` « Tablette — 768 × 1024 » ×2 mobile ; `laptop`
    « Portable — 1024 × 768 » ×1 ; `laptop-l` « Portable L — 1440 × 900 » ×1 ; `desktop` « Bureau — 1920 × 1080 » ×1) ;
    `pub(crate) fn fit(dev_w: u32, dev_h: u32, panel_w: f32, panel_h: f32) -> (f32, f32)` (pur : rapport gardé,
    centré, jamais agrandi au-delà de 1) ; pastilles dans la barre ; taille libre (« Largeur × hauteur ») ; `PRESETS`
    est repris par J12d (enregistrements) ;
  - démon `page.rs` : op `emulate` → entrée `metrics.panel` (largeur, hauteur, `deviceScaleFactor`,
    `mobile`) et application, puis `Emulation.setTouchEmulationEnabled { enabled: touch }`,
    `Emulation.setUserAgentOverride` (agent du profil, J12a, avec `userAgentMetadata.mobile = mobile`) ; `clear` →
    taille du panneau ; tant qu'une émulation est posée, `resize` ne change plus la taille de la page ; zoom et
    émulation se composent (la dernière surcharge envoyée garde les deux) ; op `download_open` : genre `Desktop` ;
    fichier `launchable` sans `confirmed` → `confirmation_required` (« <nom> est un programme : l'ouvrir l'exécute ») ;
    ouvert par le système (`open` sous macOS, `xdg-open` sous Linux, `ShellExecuteW` sous Windows) sur le seul fichier
    du téléchargement, par `spawn::isolated` (J12a) ;
  - app `downloads.rs` : étagère en bas de la feuille (dernier téléchargement, progression, « Afficher dans le Finder »
    (`reveal`), « Ouvrir » (`download_open`, `menu::confirm` « Ce fichier est un programme. L'ouvrir l'exécute. » si
    `launchable`), « Enregistrer dans l'espace… » (`save_to` vers un chemin choisi), « Retirer » (`remove`)) ; toasts
    `reason` : `file_cap` « Téléchargement annulé : plus de 2 Gio », `profile_cap` « Dossier du profil plein
    (5 Gio) ».
- [ ] **Step 1 : tests rouges** : `presets_from_orca` (sept entrées, valeurs exactes, quatre mobiles) ;
  `fit_keeps_ratio` ; `emulation_survives_resize` (faux Chrome) ; `zoom_and_emulation_compose` ;
  `launchable_open_needs_confirm` (sans `confirmed` → refus, rien lancé ; avec → lancé) ; `shelf_shows_progress` ;
  `cap_toast_texts`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 presets_from fit_keeps emulation_survives zoom_and_emulation launchable_open shelf_shows cap_toast`
  → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : émulation d'appareil, étagère de téléchargements ».

### Task 11 : fenêtre détachée, carte de détachement, rattacher ; autorisations de site (voie D)

**Files :** Create `crates/nyris-daemon/src/browser/{detach.rs,site.rs}`, `crates/nyris-app/src/browser/{detach.rs,
site_grants.rs}` ; Modify `crates/nyris-daemon/src/{browser/mod.rs,browser/engines.rs,server.rs,db/browser.rs}`,
`crates/nyris-app/src/browser/{bar.rs,leaf.rs}` ; Test : `#[cfg(test)]` des quatre, `tests/browser_view.rs`.

**Interfaces :**
- Consumes : `Engines::relaunch(profile_id, headless: bool)` (J12a), `launch::args(…, headless)` (J12a),
  `ConsentCards::{open, on_answer}`, `CardSpec` (J12a `consent_cards.rs`), `ConsentKind::CONSENT_BROWSER_DETACH`
  (4), `ConsentChoice::{CONSENT_CONTINUE, CONSENT_DENY}`, `BrowserTabState::BROWSER_TAB_DETACHED`,
  `BrowserEngineState::BROWSER_ENGINE_DETACHED` (J12a), `Browser.setPermission` posé par J12a (refus par défaut, une
  fois par moteur), `browser_site_grants` (migration J12a).
- Produces :
  - démon `detach.rs` : op `detach` (genre `Desktop`) → `ConsentCards::open(CardSpec { kind: CONSENT_BROWSER_DETACH,
    requester: "Vous", dedup_key: profile_id, … })` (`subject` : nom du profil ;
    `detail` « N onglets de M espaces passent dans la fenêtre. Les pages seront rechargées ; ce qui n'est pas
    enregistré sera perdu », compté par le registre des onglets de J12a sur le profil, tous espaces ;
    `choices` : `CONTINUE`, `DENY`) ; rappel `on_answer(CONSENT_BROWSER_DETACH, …)` sur `CONTINUE` (la réponse passe
    par `ConsentAnswer` de J12a, `may_answer` : `Desktop` seulement) →
    moteur sans tête arrêté, relancé **avec fenêtre** (`relaunch(profile, false)` : `--headless` et
    `--use-fake-device-for-media-stream` absents) sur un nouveau tube, mêmes onglets rouverts à leur URL, état
    `DETACHED`, `BrowserChanged.detach_changed { detached: true }`, vues ouvertes → `StreamEnd` ; fin du processus de la
    fenêtre (l'humain ferme Chrome) **ou** op `attach` → relance sans tête, onglets rouverts, `detached: false` ;
    pendant le détachement, les commandes d'agent passent par le même `Cdp` (règles de J12c, R26) ;
  - démon `site.rs` : op `site_grant_list` (origine) → `site_grants` ; op `site_grant` (genre `Desktop` ; permission
    dans la liste du `CHECK` de J12a : `camera`, `microphone`, `geolocation`, `notifications`, `clipboard_read`,
    `local_network`, `usb`, `serial`, `hid`, `bluetooth`, `midi`, `display_capture` ; sinon `invalid_argument`) : écrit
    ou retire la ligne, puis `Browser.setPermission { permission: { name }, setting: granted | denied, origin }` sur le
    moteur vivant du profil ; `BrowserChanged.site_grants_changed` ; caméra et micro accordés restent le faux
    périphérique dans le moteur sans tête (vrais dans la fenêtre détachée seulement, §5.2) ;
  - app `detach.rs` : « Ouvrir dans une fenêtre Chrome » (menu ⋯ et palette) → op `detach` ; la carte arrive par le
    panneau des cartes (tâche 12) ; feuille d'un onglet détaché : « Ouvert dans une fenêtre Chrome — Rattacher » ;
  - app `site_grants.rs` : « Autorisations du site » dans le menu ⋯ : douze lignes, interrupteur par ligne, origine en
    titre, « Réinitialiser » ; une ligne caméra ou micro dit « Faux périphérique tant que la page n'est pas dans une
    fenêtre Chrome ».
- [ ] **Step 1 : tests rouges** : démon `detach_opens_card` (op `detach` → carte de sorte 4, `detail` exact pour 3
  onglets de 2 espaces) ; `detach_needs_desktop_answer` (`ConsentAnswer` d'une connexion `Cli` → refusé, moteur
  inchangé) ; `detach_relaunches_headful` (journal du faux Chrome : arguments sans `--headless` ni
  `--use-fake-device-for-media-stream`, onglets rouverts) ; `window_close_reattaches` (processus de la fenêtre tué →
  relance sans tête, `detached` faux) ; `site_grant_human_only` ; `grant_applied_to_engine` ;
  `unknown_permission_refused` ; app `detach_card_counts` (texte exact de la carte montrée) ;
  `detached_leaf_placeholder` ; `site_grants_menu`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 detach_ window_close site_grant grant_applied unknown_permission detached_leaf site_grants_menu` →
  FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `detach_and_reattach_keeps_tabs` (`live-engines`, spec §6) ; portes ; porte Windows du
  démon.
- [ ] **Step 5 : commit** « navigateur : fenêtre détachée sous carte, rattacher, autorisations de site ».

### Task 12 : cartes d'accord de tout J12 dans l'app (voie A)

**Files :** Create `crates/nyris-app/src/consent_cards.rs` ; Modify `crates/nyris-app/src/{daemon_link.rs,shell.rs,
main.rs}` ; Test : `#[cfg(test)]` de `consent_cards.rs`.

**Interfaces :**
- Consumes : `ConsentCard { id, kind, requester, subject, scope_options, workspace_id, detail, created_at_ms,
  expires_at_ms, requester_tone, supplied_by }`, `ConsentRequested { card, removed_id }`, `consent_list`,
  `consent_answer` (J12a ; le démon a déjà échappé et borné chaque fragment fourni par `escape_field` et rempli
  `supplied_by`), `TAB_TONES`
  (`nyris-ui/src/tokens.rs`), `zoom::scaled`.
- Produces (`consent_cards.rs`) :
  - pile de cartes en bas à droite de la fenêtre (au-dessus des toasts), une par carte ouverte ; fond `#121316`,
    bordure du thème, boutons neutres ; pastille de l'agent à `TAB_TONES[requester_tone]` **avec son nom écrit** ;
    jamais l'ambre hors du focus (R40) ;
  - `pub(crate) const ARM_DELAY: Duration = Duration::from_secs(1);` ; **jamais de focus pris** (aucun `focus()` à
    l'ouverture) ; boutons inactifs pendant `ARM_DELAY` d'affichage (horloge de l'app) ; « Toujours » ne répond qu'au
    clic (aucune action clavier liée) ; Tab l'atteint et Espace sur « Une fois », « Continuer » ou « Refuser » répond ;
    annonce au lecteur d'écran (AccessKit, région vive) ; libellés : `CONSENT_ONCE` « Une fois », `CONSENT_ALWAYS`
    « Toujours », `CONSENT_DENY` « Refuser », `CONSENT_CONTINUE` « Continuer » ;
  - `pub(crate) fn card_text(card: &v1::ConsentCard) -> CardText` (pur ; `struct CardText { title: String, body:
    String, supplied_by: Option<String> }`) : texte de la carte rédigé par le démon (J12a, français, fragments déjà
    passés par `escape_field`) ; l'app **refait la garde** avant de dessiner (défense en profondeur : caractères de
    contrôle et de direction U+202A–U+202E, U+2066–U+2069 retirés, 120 caractères au plus par fragment, coupé avec « … »)
    et montre `supplied_by` (« fourni par l'agent », « fourni par l'app ») sous le fragment ; un champ JSON
    (arguments d'outil MCP, J12g) est montré replié (« Arguments (JSON) — Afficher ») ; titres par sorte pour celles de
    J12a et J12b : `CONSENT_BROWSER_PROFILE` « <agent> veut piloter le profil <nom> », `CONSENT_BROWSER_LOCAL_PORT`
    « <agent> veut ouvrir localhost:<port> », `CONSENT_BROWSER_PRIVATE_HOST` « <agent> veut ouvrir <hôte:port> (réseau
    privé) », `CONSENT_BROWSER_DETACH` « Ouvrir <profil> dans une fenêtre Chrome » ; une sorte inconnue → titre générique
    « Demande d'accord » et corps du démon (les plans suivants ajoutent leurs titres : J12c, J12g, J12j, J12l, J12m) ;
  - carte expirée ou retirée (`removed_id`) → enlevée sans réponse ; une carte d'un autre espace porte le nom de
    l'espace.
- [ ] **Step 1 : tests rouges** : `card_never_takes_focus` (terminal focalisé, carte arrivée → focus inchangé ; Entrée
  → rien envoyé) ; `card_armed_after_1s` (`advance_clock` 999 ms → clic sans effet ; 1 000 ms → `consent_answer`) ;
  `always_click_only` (Espace sur « Toujours » → rien ; clic → `CONSENT_ALWAYS`) ; `card_text_escaped_bounded`
  (sujet de 300 caractères avec U+202E → 120 caractères au plus, sans U+202E, « fourni par agent ») ;
  `card_text_kinds` (quatre sortes de J12a : titres exacts ; sorte 99 → « Demande d'accord ») ;
  `card_colors_neutral` (fond `#121316`, aucune couleur `#e0a458` hors du focus ; pastille au ton de l'agent avec son
  nom) ; `removed_card_disappears`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 card_ always_click
  removed_card` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « app : cartes d'accord de J12, sans focus, armées après 1 s ».

### Task 13 : routage des liens, panneau Ports, terminal flottant, noms d'hôte par espace, volet « Navigateur » (voie A)

**Files :** Create `crates/nyris-app/src/browser_route.rs`, `crates/nyris-app/src/settings_window/browser.rs` ; Modify
`crates/nyris-app/src/{terminal/hyperlink.rs,ports_panel.rs,floating.rs,settings_window/mod.rs}`, les points
d'ouverture d'un lien du chat (J7), du Markdown (J9d) et de l'éditeur (J9b) relevés au Step 0 de la tâche 1 (un appel
chacun), `crates/nyris-daemon/src/browser/access.rs` (J12a) ; Test : `#[cfg(test)]` de `browser_route.rs`,
`hyperlink.rs`, `ports_panel.rs`, `floating.rs`, `settings_window/browser.rs`, `access.rs`.

**Interfaces :**
- Consumes : `open_browser_tab`, `show_tab`, `Placement` (tâche 3), `url_of` (`ports_panel.rs`), `hyperlink::open`
  (`terminal/hyperlink.rs` : seul `http(s)` va au navigateur, `file` jamais par `open_url`), `BrowserSettings {
  open_links }`, `BrowserProfileUpsert` (J12a), `ProjectSettings.{browser_profile_id, localhost_hostnames}`, `Floating`
  (`floating.rs`), `PortService` (J5e, `upkeep/ports/`).
- Produces :
  - `browser_route.rs` (en-tête : `src/main/browser/routing/` d'Orca) : `pub(crate) enum Origin { Terminal(String),
    Floating, Markdown, Editor, Chat, Ports, External }` ; `pub(crate) enum Dest { Nyris, System }` ; `pub(crate) fn
    route(url: &Url, setting: &str, invert: bool, workspace_hosts: &[String]) -> Dest` (pur, R24 : `local-in-nyris` →
    boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `[::1]`) et noms d'hôte d'espace dans Nyris, le reste au
    système ; `nyris` → tout dans Nyris ; `system` → tout au système ; `invert` (Maj au clic) inverse ; schémas autres
    que `http`, `https` → `System` toujours, `file` jamais ici) ; `pub(crate) fn place(url: &str, workspace: &str,
    profile: &str, open: &[OpenLeaf], focused: Option<&str>, origin_leaf: Option<&str>, mode: SplitOrTab) -> Placement`
    (pur, règle d'Orca : même URL déjà ouverte dans l'espace et le profil → l'activer ; sinon un panneau navigateur
    visible (focus, puis le plus récent) ; sinon un split à côté du panneau d'origine ; réglage « split | onglet ») ;
    `pub(crate) fn open_url(url: &str, origin: Origin, modifiers: Modifiers, window: &mut Window, cx: &mut App)` —
    **seule fonction** qui remplace les `cx.open_url` directs : `terminal/hyperlink.rs::open` (l. 101, 703),
    `ports_panel.rs` (« Ouvrir dans le navigateur »), Markdown, éditeur, chat ;
  - `pub(crate) fn workspace_host(name: &str) -> String` (pur : minuscules, `[a-z0-9-]`, autres caractères → `-`, tirets
    répétés fusionnés, 63 caractères au plus, vide → `espace`) ; option `localhost_hostnames` du projet (champ 43) : le
    panneau Ports ouvre `http://<espace>.localhost:<port>` au lieu de `http://localhost:<port>` ; démon `access.rs`
    (J12a) : `<espace>.localhost` est la boucle locale (sans DNS) et, pour la colonne « Agent ou page », un port de
    l'espace **nommé** compte comme port vu ouvert par cet espace ;
  - terminal flottant (l. 704) : un lien ouvert depuis le flottant, ou ⌘T dans lui, ajoute une feuille `browser` en
    split dans la disposition `floating` (`Floating.workspace`) ;
  - volet `settings_window/browser.rs` « Navigateur » : liens (`open_links` : « Locaux dans Nyris (défaut) »,
    « Tout dans Nyris », « Tout dans le navigateur du système » ; « Ouvrir comme split | onglet »), moteur de recherche,
    Memory Saver (heures, 0 = coupé), noms d'hôte par espace (case du projet), chemin de Chromium (sélecteur de fichier
    ; écrit par l'app, geste humain), profils (liste, créer, renommer, `agent_access` par `ProfileSetAccess`, cloner,
    supprimer avec confirmation destructive de J8), profil par défaut du projet (`browser_profile_id`) ; textes « Ce que
    `ask` et `deny` veulent dire » (§5.3 : un garde de consentement, pas une frontière contre l'utilisateur).
- [ ] **Step 1 : tests rouges** : `route_cases` (`http://localhost:5173` → Nyris ; `http://api.localhost` → Nyris ;
  `https://github.com` → System ; même avec `invert` → inversés ; `nyris`, `system` ; `mailto:` → System ; `file:` →
  jamais Nyris) ; `place_prefers_existing` ; `place_split_beside_origin` ; `workspace_host_sanitized` (`Mon Espace_2` →
  `mon-espace-2` ; 80 caractères → 63) ; `hyperlink_uses_route` (lien `http://localhost:3000` du terminal → feuille
  `browser`, aucun `cx.open_url`) ; `ports_open_in_nyris` (option vraie → `http://<espace>.localhost:<port>`) ;
  `floating_link_splits` ; `settings_browser_pane` (chaque réglage écrit sa valeur) ; démon `workspace_host_is_loopback`
  (`http://w1.localhost:5173` d'un agent de l'espace `w1`, port vu ouvert → permis ; depuis l'espace `w2` → carte de
  port).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 route_cases place_prefers place_split workspace_host hyperlink_uses_route ports_open floating_link
  settings_browser` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `grep -rn 'cx.open_url' crates/nyris-app/src` ne rend plus que `browser_route.rs` ; portes
  ; porte Windows du démon.
- [ ] **Step 5 : commit** « app : routage des liens, Ports, flottant, noms d'hôte par espace, volet Navigateur ».

### Task 14 : page « Mise en place » (squelette, ligne du navigateur) (voie A)

**Files :** Create `crates/nyris-app/src/setup_guide.rs` ; Modify `crates/nyris-app/src/{rail.rs,browser/leaf.rs,
main.rs}` ; Test : `#[cfg(test)]` de `setup_guide.rs`.

**Interfaces :**
- Consumes : `RailPrefs`, `visible_items` (J8c `rail.rs`), `BrowserSettings.probe` (`BrowserEngineProbe { path,
  product, major, error_code }`, J12a), `browser_missing`, `browser_too_old` (J12a), `cx.write_to_clipboard`.
- Produces (`setup_guide.rs`, en-tête : `src/renderer/src/components/setup-guide/` d'Orca, sans anneau ni télémétrie) :
  - `pub(crate) enum SetupState { Ok, Missing, InProgress }` ; `pub(crate) struct SetupLine { pub id: &'static str,
    pub group: &'static str, pub label: String, pub state: SetupState, pub detail: String, pub command: Option<String>,
    pub action: Option<SetupAction> }` ; `pub(crate) trait SetupSource { fn lines(&self, cx: &App) -> Vec<SetupLine>;
    }` ; `pub(crate) fn register(source: Box<dyn SetupSource>, cx: &mut App)` (chaque plan suivant y ajoute ses lignes
    : coffre J12e, aperçu J12f, computer use J12j et J12k, émulateurs et outils facultatifs J12l, R50) ;
  - ligne J12b « Navigateur Chromium » : trouvé → chemin, produit, version ; `browser_missing` → rouge, « Installez
    Chrome ou Chromium » et commande par OS (`brew install --cask google-chrome` sous macOS ; `winget install
    Google.Chrome` sous Windows ; paquet natif de la distribution sous Linux, « Chromium en bac à sable (snap/flatpak) :
    installez le paquet natif » si c'est la raison) ; `browser_too_old` → « Chrome <n> est trop ancien : 142 ou plus
    récent » ; bouton « Copier » (Nyris n'installe rien) ;
  - page relue à l'ouverture et **toutes les 2 s** tant qu'elle est visible ; vert et rouge doublés d'une icône et d'un
    texte (aucune information portée par la seule couleur) ; une ligne « en cours » prend l'ambre (setup en cours, R40) ;
  - entrée du rail « Mise en place » (icône Lucide `list-checks`) ; palette « Mise en place » ; le bandeau d'erreur
    `browser_missing` ou `browser_too_old` d'une feuille `browser` y mène (« Voir Mise en place »).
- [ ] **Step 1 : tests rouges** : `setup_browser_line_states` (trouvé 142 → vert avec chemin ; absent → rouge, commande
  macOS ; 141 → texte exact) ; `setup_refresh_2s` (`advance_clock` 2 s → nouvelle lecture du sondage) ;
  `setup_registers_sources` (source de test enregistrée → sa ligne affichée après celle du navigateur) ;
  `setup_copy_button` (presse-papiers = commande) ; `error_banner_links_setup` ; `setup_not_color_only` (chaque état a
  une icône et un texte).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 setup_ error_banner_links` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « app : page Mise en place, ligne du navigateur ».

### Task 15 : clavier et palette, accessibilité, budgets, bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-app/src/browser/a11y.rs` ; Modify `crates/nyris-app/src/{keymap/defaults.rs,
commands.rs,menus.rs,browser/leaf.rs}`, `crates/nyris-daemon/src/browser/view.rs` (résumé R54),
`crates/nyris-daemon/tests/browser_live.rs` (J12a), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`#[cfg(test)]` de `defaults.rs`, `commands.rs`, `a11y.rs`, `leaf.rs`, `tests/browser_live.rs`.

**Interfaces :**
- Consumes : tout ce qui précède ; contrôle de conflits de J1 (`keymap/conflicts.rs`), `pick` de `defaults.rs`,
  `with_platform_text`, `a11y_tree`, `a11y_role` (`test_support.rs`).
- Produces :
  - contexte `Browser` (feuille `browser` focalisée) et accords du §5.28 (macOS / Windows, Linux) : `cmd-shift-l` /
    `alt-d` (aller à l'adresse) ; `cmd-t` / `ctrl-shift-t` (nouvel onglet navigateur, l'emporte sur `NewTerminal` dans
    une feuille `browser` seulement) ; `cmd-shift-t` / `alt-shift-t` (rouvrir l'onglet navigateur fermé) ; `cmd-left` /
    `cmd-right` hors champ éditable, `alt-left` / `alt-right` (précédent, suivant ; dans un champ, ⌘← va à la page
    d'après `editable_focus`) ; `cmd-r` / `f5` et `cmd-shift-r` / `shift-f5` (recharger, sans cache ; `RenameTab` global
    de `defaults.rs` n'agit pas dans `Browser`, renommer passe par F2 sur la barre) ; `cmd-f` / `ctrl-f` ; `cmd-=`
    `cmd-+` `cmd--` `cmd-0` / `ctrl-=` `ctrl-+` `ctrl--` `ctrl-0` (zoom de la page, l'emporte sur le zoom de l'interface
    de J4) ; `cmd-alt-i` / `f12` (outils) ; global : `cmd-alt-b` / `ctrl-shift-alt-b` (nouvel onglet navigateur en split
    à droite) ; ⌘A, ⌘C, ⌘X, ⌘Z, ⌘⇧Z à la page (tâche 5) ; palette (`commands.rs`) : « Nouvel onglet navigateur »,
    « Rouvrir l'onglet navigateur fermé », « Ouvrir dans une fenêtre Chrome », « Mise en place » ; menu « Fichier >
    Nouvel onglet navigateur » (`menus.rs`) ;
  - accessibilité (R54, §5.30) : démon `view.rs` relève à chaque navigation `Accessibility.getFullAXTree` filtré aux
    rôles `heading` et `link`, 200 entrées au plus, texte borné à 120 caractères chacun → `a11y_summary` ; app `a11y.rs`
    : la feuille expose à AccessKit le titre, l'URL et ce résumé (nœud `Document` nommé du titre, enfants `Heading` et
    `Link`) ; barre, cartes, page « Mise en place » au clavier, libellés, focus visible (ambre) ;
  - budgets du §5.29 en `live-engines` (`tests/browser_live.rs`, CI, `--test-threads=1`) : `first_paint_localhost_300ms`
    (page fixe du serveur du test, moteur déjà lancé : de `BrowserTabOpen` à la première `BrowserFrame` reçue ≤ 300 ms,
    médiane de 5) ; `frame_latency_50ms_30fps` (page animée fixe : horodatage `captured_at_ms` à la réception ≤ 50 ms en
    médiane, ≥ 30 images/s sur 3 s) ; `key_echo_80ms` (frappe `BrowserKey` dans un champ → image où le caractère paraît
    ≤ 80 ms, détecté par un changement de titre posé par le script de la page) ; `decode_stats_reported` (médiane et
    95e centile présents, pas de cible) ; `screencast_ack_two_in_flight` (spec §6) ;
  - bout en bout `browser_leaf_end_to_end` (`live-engines`) : page du test ouverte dans une feuille, image reçue, clic
    sur un bouton qui change le titre, texte AZERTY tapé dans un champ puis relu par `tools_query { evaluate }`, ⌘C d'une
    sélection → presse-papiers de test, lien `http://localhost:<port>` du terminal → même feuille ;
  - `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`, « Copyright (c) 2026 Lovecast Inc. ») : barre, nouvel
    onglet, outils, dialogues natifs (`browser-pane/{navigate,new-tab,devtools-dock,page-prompts}`), préréglages
    (`browser-viewport-presets.ts`), routage des liens (`src/main/browser/routing/`), geste d'historique
    (`HistorySwipeIndicator.tsx`), page de mise en place (`setup-guide/`) ; `objc2-video-toolbox`, `objc2-core-media`
    (Zlib OR Apache-2.0 OR MIT) ;
  - `docs/features.md` : lignes de la section « Lignes de docs/features.md » ci-dessus.
- [ ] **Step 1 : tests rouges** : `browser_context_keys` (⌘K, ⌘W, ⌘L restent à Nyris dans une feuille `browser`) ;
  `zoom_targets_page` (⌘= → `BrowserPage.zoom`, zoom de l'interface inchangé) ; `cmd_r_reloads_in_browser` (⌘R →
  `reload`, pas `RenameTab` ; hors `Browser` → `RenameTab`) ; `cmd_t_browser_only` ; `cmd_left_by_focus` ;
  `no_conflicts_both_forms` (chaque accord de la table sous `cmd-` et `ctrl-` contre `defaults.rs` et la règle AltGr) ;
  `killswitch_chords_absent` (`ctrl-alt-cmd-k`, `ctrl-alt-shift-k` absents de `defaults.rs`) ; `palette_j12b_commands` ;
  `a11y_summary_exposed` (arbre AccessKit de la feuille : titre, URL, 2 titres, 3 liens du résumé de test).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 browser_context zoom_targets
  cmd_r_reloads cmd_t_browser cmd_left no_conflicts killswitch_chords palette_j12b a11y_summary` → FAIL.
- [ ] **Step 3 : implémenter** ; notices ; `features.md`.
- [ ] **Step 4 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon → verts ; série
  `live-engines` en CI : `nice -n 10 cargo test -j 3 -p nyris-daemon --features live-engines --test browser_live --
  --test-threads=1` (budgets du §5.29 : un dépassement est écrit dans le rapport de tâche avec la mesure, pas masqué).
- [ ] **Step 5 : commit** « J12b : raccourcis, accessibilité, budgets, bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `NYRIS_HOME` et `HOME` de test, Nyris
lancé depuis `target/Nyris.app` : chaque accord de la table du §5.28 sous ses deux formes (⌘⇧L, ⌘T dans une feuille
`browser` et hors d'elle, ⌘R, ⌘=, ⌥⌘I, ⌥⌘B) ; frappe d'accents, de `@` et de `€` dans un champ ; composition IME
(japonais) ; balayage à deux doigts au bord d'une page ; ⌘V d'un texte du système dans un champ ; détacher puis
fermer la fenêtre Chrome ; une carte qui arrive pendant une frappe dans un terminal.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Curseur de l'agent et badge « Claude pilote » sur la feuille (couleur de l'agent, R40) ; suspension de 3 s sur saisie humaine (R27, `browser_human_active`) à partir de l'instant posé par la tâche 5 | J12c (tâche du curseur, après fusion de J12b) |
| Part agent de `browser/input.rs` (presse-papiers de l'onglet, `paste_text`) ; `dialog accept|dismiss` sur `pending_dialog` | J12c |
| Journal des agents dans le menu ⋯ ; titres de carte `workspace_access` | J12c |
| Mode `BrowserDesign` (A, G, D, Échap) sur la feuille ; `PRESETS` repris pour les enregistrements | J12d |
| Proposition et remplissage de mots de passe sur `editable_focus` (`form_username_node`, `form_password_node`) ; bandeau R34 du Web Store ; menu ⋯ des extensions qui ouvre la fenêtre détachée ; ligne « coffre » de la Mise en place ; palette « Importer des données de navigateur… », « Mots de passe » | J12e |
| Ligne « vue d'aperçu » de la Mise en place ; « Faire de Nyris le navigateur par défaut » (repli R25 par `browser_route`) | J12f |
| Titres de carte `mcp_app_tool` (JSON replié) | J12g |
| Lignes computer use de la Mise en place, titres de carte des apps | J12j, J12k |
| Lignes émulateurs et outils facultatifs de la Mise en place ; titres de carte d'appareil | J12l |
| Vue d'un onglet d'un espace distant (qualité selon le débit), mobile à preuve humaine pour `BrowserView` et les cartes | J12m |

## Self-review

- **Couverture de la spec** : §5.5 Feuille → 3 ; Image → 4 (et 2 pour le flux, J12a pour taille et accusés) ; Saisie →
  5 ; Geste d'historique → 6 ; Ce qu'un Chrome sans tête ne dessine pas → 8 ; Barre → 6 ; Nouvel onglet → 7 ; Outils →
  9 ; Fenêtre détachée → 11 ; Émulation → 10 ; Terminal flottant → 13. §5.6 Routage → 13 ; Noms d'hôte → 1, 13 ;
  navigateur par défaut → **J12f** (hors plan). §5.4 parts de l'app : permissions de site → 11 ; téléchargements (étagère,
  `launchable`) → 10 ; téléversements → 5, 8 ; presse-papiers → 5. §5.3 R18 bandeau → 6. §5.1 R13 et §5.24 cartes → 12
  (et 11 pour la carte de détachement). §5.21 → 14. §5.28 → 15 (et 6 pour la barre de 28 px). §5.29 lignes J12b → 4
  (mesure du décodage), 15 (budgets en `live-engines`). §5.30 → 15 (R54), 12 et 14 (clavier, libellés). §6 App →
  3, 5, 12, 13, 14, 15 ; moteurs réels de J12b (`select_menu_native`, `file_chooser_intercepted`,
  `detach_and_reattach_keeps_tabs`, `screencast_ack_two_in_flight`) → 8, 11, 15. Hors plan et nommés : moteur, profils,
  diffusion côté démon, trames de 256 Kio, cartes côté démon (J12a) ; curseur de l'agent, R27 appliqué (J12c) ; Web
  Store, R34, clés d'accès (J12e) ; navigateur par défaut (J12f) ; distant (J12m).
- **Types** : produits ici et repris : `BrowserPageState`, `BrowserEditableFocus` (J12c pour ⌘← et l'état du champ,
  J12e pour le remplissage), `BrowserPage` (plages 40–49 J12d, 50–59 J12e), `BrowserPageEvent` (30–39 J12d, 40–49
  J12e), `Views::emit` (J12d, J12e), `BrowserLeaf`, `Placement`, `open_browser_tab` (J12c, J12d), `PRESETS` (J12d),
  `browser_route::open_url` (J12f, J12g), `SetupLine`, `SetupSource`, `register` (J12e, J12f, J12j, J12k, J12l),
  `card_text`, `CardText` (J12c, J12g, J12j, J12l, J12m). Repris de J12a, noms relevés au Step 0 de la tâche 1 :
  `BrowserTab`, `BrowserFrame`, `BrowserChanged`, `ConsentCard`, `ConsentKind` (4), `ConsentChoice`, `AgentAccess`,
  `BrowserSettings`, `BrowserEngineProbe`, `BrowserDownloadItem`, `Screencast`, `Tabs`, `Engines::relaunch`, magasin
  des cartes, `spawn::isolated`. Numéros conformes à la table du §7 (330–333, 160, 57, 35, 43/32, 20–22, 1–19, 1–17).
- **Review Focus** : six lignes, chacune avec son test nommé dans la tâche propriétaire (5, 12, 15, 4, 11, 1 et 8).
- **Proportion** : signatures, messages et numéros, valeurs (paliers de zoom, 120 px du geste, 300 ms, 500 entrées,
  4 Mio, 64 Kio, 16 Kio, 1 s, 2 s, 120 caractères), assertions ; aucun corps de fonction ; **15 tâches**, nombre de la
  table du §7.
