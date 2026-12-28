# J12f — Vue d'aperçu, visionneuses, export PDF, navigateur par défaut : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12f** (ce plan,
**12 tâches**, capacité `preview.v1`) tourne **en parallèle de J12i** (`2026-12-28-j12i-pile-reseau.md`), un agent
lourd chacun. Il part de `main` **après la fusion de J12d et J12e** (donc de J12a, J12b, J12c), et de leurs amonts :
J9a à J9d (garde de chemin, `FileRead { raw }`, `open_file`, explorateur, aperçu Markdown), J5b (diff), J6c
(`scripts/macos-dev-app.sh`), J8a (genre effectif, `AppCommand`). R57 amendé : J12f passant avant J12j, **le premier des deux plans fusionné crée le crate
`xtask` et `cargo xtask dev-bundle`, l'autre le reprend** ; le plan J12j (`2026-12-28-j12j-computer-use-macos.md`,
tâche 1) en fixe la forme, que la tâche 11 suit à l'identique. La colonne « Dépend de » du §7 dit **J12a, J9** ; J12b
est requis en plus (routage des liens `browser_route::open_url`, feuille `browser` sous Linux, page « Mise en place ») et
il est fusionné avant J12f par l'ordre de R55. J12g et J12h partent de J12f fusionné et reprennent sa vue d'aperçu, son
canal et son moteur « Aperçu ».

**État amont à la date du plan (2026-12-28)** : `main` est à `788e0d1` + la spec J12 ; **J0 à J5 sont fusionnés** ;
**J6a est poussé sur `origin/j6a` sans être fusionné** ; **J6b à J11 ne sont pas fusionnés** (seuls leurs plans du
2026-12-24 existent) ; **aucun plan J12 n'est fusionné**, et le plan J12a (`2026-12-28-j12a-moteur-profils.md`) est en
cours d'écriture (ses tâches 1 à 5 sont sur disque : `daemon::spawn::isolated`, `IsolatedSpec`, `Cdp`, `Engines::get`,
`launch::args`, `access::Resolver` en viennent). Les plans J12b à J12e ne sont pas écrits : leurs noms sont ceux de la
spec. **La tâche 1 relève les noms réels** (Step 0) et corrige ce plan avant tout le reste si l'un a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12F`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** Nyris affiche sans réseau, dans une vue web isolée, les fichiers HTML, Mermaid, PDF, audio, vidéo, HEIC
(macOS), EPUB et les carnets Jupyter d'un espace, ainsi que le côté « après » HTML d'un diff ; il exporte un HTML en
PDF ; il peut devenir le navigateur par défaut sous macOS et Linux, un lien reçu suivant `browser.open_links` et une
URL non locale repartant vers le navigateur de repli (spec §7, « Livré par plan », J12f).

**Architecture :**
- **Protocole** : `proto/nyris/v1/preview.proto` (neuf ; section `// J12f (preview.v1)` remplie, section `// J12g
  (chat.html.v1)` vide), importé par `daemon.proto` ; `Request` 340 `preview_open`, 341 `preview_op`, `Response` 164
  `preview_result`. Capacité `preview.v1` (`CAP_PREVIEW`, `crates/nyris-protocol/src/lib.rs`).
- **Runtime** (pur, partagé par l'app et le démon) : `crates/nyris-runtime/src/preview_scheme.rs` (jeton, URL du schéma
  par OS, résolution d'un chemin, CSP, en-têtes, plages, MIME).
- **Démon** (`crates/nyris-daemon/src/`) : module neuf `preview/` : `mod.rs` (bras 340 et 341), `range.rs` (lecture
  par plages), `engine.rs` (moteur « Aperçu » : profil jetable, onglets en mémoire, schéma servi par `Fetch`, canal par
  `Runtime.addBinding`), `export.rs` (HTML → PDF). Touchés : `browser/engines.rs` (entrée interne pour un profil
  jetable), `browser/view.rs` ou le module de J12b qui sert `browser_view` et `browser_input` (onglets du moteur
  « Aperçu » trouvés par la même recherche ; nom relevé en tâche 1), `server.rs`, `lib.rs`.
- **App** (`crates/nyris-app/src/`) : module neuf `preview/` : `mod.rs`, `host.rs` (contrat commun, `HostPool`),
  `host_macos.rs` (`WKWebView`), `host_windows.rs` (`wry`), `host_linux.rs` (feuille `browser` de J12b sans barre),
  `scheme.rs` (service du schéma côté app), `channel.rs` (canal unique, fermé par défaut), `overlay.rs` (empilement
  Windows, R35), `keys.rs`, `route.rs` (`route_by_mime`), `leaf.rs` (feuille `preview`), `blocks.rs` (blocs clôturés
  d'un Markdown), `html.rs`, `media.rs`, `mermaid.rs`, `epub.rs`, `notebook.rs`, `export.rs`, `default_browser.rs` ;
  ressources `crates/nyris-app/assets/preview/` ; `crates/nyris-app/build.rs` (neuf : empreintes des ressources) ;
  touchés : `view_slot.rs` (sorte `preview`), `open_file.rs`
  (J9a), `diff/` (J5b), module d'aperçu Markdown de J9d, `main.rs` (URL reçues), `commands.rs`, `settings.rs`, la page
  « Mise en place » de J12b.
- **Paquet de développement** (R57 amendé) : crate `crates/xtask` (membre du workspace par `crates/*`), alias `cargo
  xtask` dans `.cargo/config.toml`, `crates/xtask/src/{main.rs,bundle.rs,plist.rs}` — **repris** s'il existe déjà
  (J12j fusionné avant), **créé sinon sous la forme et les noms du plan J12j** (tâche 11) ; `app_plist` y déclare
  `http`, `https` et `public.html`.
- **Scripts** : `scripts/vendor-preview-assets.sh` (neuf, lancé une fois par le propriétaire) ;
  `scripts/macos-dev-app.sh` (J6c, s'il existe) devient une ligne `exec cargo xtask dev-bundle "$@"`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, gpui `=0.3.0`, gpui-kit `1.0.0` (surligneur
tree-sitter Python déjà actif dans `nyris-app`), `serde_json` 1, `url` 2.5.9, `image` 0.25.10, `sha2` 0.11 (build de
l'app), `getrandom` 0.4 (jetons). **Crates neufs, nommés par la spec §3**, app seulement :
- macOS : `objc2-web-kit = "0.3.2"` (Zlib OR Apache-2.0 OR MIT ; même famille que `objc2-foundation` 0.3.2 et
  `objc2-app-kit` 0.3.2 du lock) ;
- Windows : `wry` (Apache-2.0 OR MIT) et `webview2-com` (MIT) ; **version arrêtée au Step 0 de la tâche 4** : la
  dernière publiée de `wry` dont `webview2-com` tire `windows` **0.61.3 ou 0.62.2** (déjà au lock : aucun troisième
  `windows`), écrite dans le rapport et épinglée par `=` ; `windows = "0.62.2"` (celui de gpui) en dépendance directe
  avec la seule feature `Win32_Graphics_Gdi` (spec §3) ;
- Linux : rien (R21).
Entrées **déjà au lock** prises en dépendance directe à la même version, exigées par les signatures d'`objc2-web-kit`
(relevées ici, à ajouter au §3 par amendement, Écart 7) : `objc2-foundation = "0.3.2"`, `block2 = "0.6.2"` (Zlib OR
Apache-2.0 OR MIT). Licences contrôlées par `nice -n 10 cargo tree -p nyris-app -e normal --prefix none --format '{p}
{l}' | sort -u` (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, ou une alternative `OR` qui en contient une ; aucune GPL ;
aucune LGPL). Aucun client HTTP, aucun client CDP tout fait.
**Ressources livrées** (spec §3, vendues dans le dépôt, SHA-256 vérifié au build, jamais tirées par npm au build) :
`mermaid` (MIT, **sans** `@mermaid-js/layout-elk` ni `elkjs`, EPL-2.0), `dompurify` (pris sous Apache-2.0), `epub.js`
(BSD-2-Clause), `JSZip` (pris sous MIT), et ce qu'ils embarquent, listé depuis le `package-lock.json` verrouillé. Le
chargeur du SDK WebView2 (licence Microsoft, tiré par `webview2-com-sys`) est crédité.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1
(« Tout voir sans quitter Nyris ») ; §2 objectif 6, non-objectifs (noyaux Jupyter, navigateur par défaut sous Windows →
J14), anti-objectifs (vue d'aperçu qui charge le réseau, lit `file://` ou navigue ; JavaScript hors d'un moteur web) ;
§3 (crates neufs de la vue d'aperçu, ressources livrées, « Pas de JavaScript dans l'app ni dans le démon », Atelier) ;
§4 « Quel moteur web » (R3) ; §5.1 (« Vue d'aperçu ») ; **§5.12 en entier** ; **§5.13 en entier** ; §5.6 « Nyris
navigateur par défaut » (R25), « Routage des liens » (R24, consommé) ; §5.18 « Paquet de développement » (R57) ;
§5.23 (l. 730 : registre → J14) ; §5.27 (`preview.proto` J12f) ; §5.28 (palette « Faire de Nyris le navigateur par
défaut », Atelier) ; **§5.29** (ouverture d'une vue d'aperçu, PDF de 1 Mio, ≤ 500 ms) ; **§5.30** (vue native lue par
le lecteur d'écran) ; §5.31 (« Aperçu et HTML d'agents ») ; §6 (« Aperçu », routage MIME) ; §7 ; §8 ([J12f]). Rulings :
R3, R21, R25, R35, R36, R40, R55, R57 (cités, jamais rouverts). Plans amont cités : `2026-12-24-j9a-socle-fichiers.md`
(`FileRef`, `FileRead { raw }`, `FileWritten`, `files::guard`, `open_file`, `OpenFileReq`, `external_open::
open_with_system`, `AppCommand.open_file` 23, `CAP_FILES_WRITE_OUTSIDE`), `2026-12-24-j9b-editeur.md` (visionneuse
d'images, onglets d'aperçu), `2026-12-24-j9d-markdown-csv-plugins.md` (aperçu Markdown, légende « Aperçu Mermaid :
J12 »), `2026-12-24-j5b-diff-revue.md` (diff, blobs), `2026-12-24-j6c-attention.md` (`scripts/macos-dev-app.sh`),
`2026-12-24-j8a-socle-cli.md` (genre effectif, `AppCommand`, `exit_for`), `2026-12-24-j10a-socle-orchestration.md`
(`Caller`), `2026-12-28-j12a-moteur-profils.md` (moteur, CDP, capture), plans J12b à J12e (non écrits : noms de la
spec).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction ; le
dispatch donne le chemin à l'implémenteur) :
- `src/main/media/preview-grant-range-read.ts` (`PREVIEW_RANGE_READ_MAX_BYTES = 4 Mio`), `media-range-response.ts`
  (réponses `206`), `preview-grant-registry.ts` (accès par jeton lié à une cible) — formes et valeurs, aucun code ;
- `src/main/lib/html-to-pdf.ts` (`EXPORT_TIMEOUT_MS = 60 000`, attente des images avant l'impression) ;
- `src/main/media/` (liste des types de fichiers des visionneuses) ;
- `src/main/notebook/` (en-têtes seulement : les noyaux sont hors J12).
T3Code n'est pas cloné : le navigateur par défaut (l. 527) et la visionneuse EPUB (l. 530) sont conçus d'après
`docs/features.md` et la spec. Chaque fichier qui reprend une valeur ou une forme le dit dans son en-tête ; notices en
tâche 12. Aucun code GPL lu (crates GPL de Zed, Kitty, Ghostty).

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Paquet de développement (R57 amendé).** La spec amendée règle l'ordre : « le premier des deux plans fusionné crée
   `xtask` et l'assembleur, l'autre le reprend ». Reste un point : la spec dit encore « Aucun `Nyris.app` n'existe
   avant J14a », alors que J6c (`2026-12-24-j6c-attention.md`, tâche 6) assemble `target/Nyris.app` par
   `scripts/macos-dev-app.sh` ; comme J12j, la tâche 11 réduit ce script, s'il existe, à `exec cargo xtask dev-bundle
   "$@"`. Créé par J12f, l'assembleur n'a pas encore l'aide de computer use (`crates/nyris-computer` vient de J12j) :
   l'étape « aide » est sautée tant que ce crate n'existe pas, et J12j l'ajoute sans changer les noms.
2. **Variantes propres à `preview.proto`** (aucun numéro partagé) : `PreviewOp.op` gagne `close`, `resize`, `measure`,
   `channel_send` à côté des trois de la spec (`read_range`, `export_pdf`, `convert_to_browser`) ; `PreviewRoot` a une
   variante `plugin_key` servie par J12h ; `PreviewViewer` nomme aussi les vues de J12g et J12h. Règle des tables :
   les variantes d'un message appartiennent à son plan créateur.
3. **Sous Linux, aucun numéro d'événement pour l'aperçu** (J12f n'a pas de case `Event`) : le canal de la page vers
   l'app passe par un flux `StreamData` (`PreviewOpened.channel_stream_id`), et un clic sur un lien `http(s)` est routé
   par l'app d'après `BrowserPageEvent.hovered_link` de J12b, la navigation elle-même étant refusée par le démon.
4. **CSP de la visionneuse EPUB** : `epub.js` rend chaque chapitre dans un cadre ; la page EPUB (elle seule) reçoit
   `frame-src 'self'` au lieu de `'none'`, et ce cadre est `sandbox` sans `allow-scripts` (règle du §5.13). Toutes
   les autres vues ont la CSP exacte du §5.12.
5. **Moteur « Aperçu »** : `Engines::get` de J12a dérive le dossier de `browser/profiles/<id>` et les onglets vivent
   dans `browser_tabs`, dont `profile_id` référence `browser_profiles`. J12f ajoute une entrée interne pour un profil
   jetable (`Engines::get_ephemeral`), dont les onglets vivent en mémoire, hors de toute `BrowserTabList`.
6. **Navigateur de repli** : `BrowserSettings` est un message de J12a (aucun champ ajouté par un autre plan) ; le
   navigateur de repli (R25) est gardé par l'app (`settings.json`, `browser.fallbackBrowser`), seule à recevoir les
   URL du système.
7. **Entrées de dépendance** hors de la liste du §3, déjà au lock à la même version : `objc2-foundation` 0.3.2 et
   `block2` 0.6.2 (signatures d'`objc2-web-kit`). `LSCopyDefaultHandlerForURLScheme` et
   `LSSetDefaultHandlerForURLScheme` passent par un bloc `extern` écrit à la main (CoreServices), sans
   `objc2-core-services`.
8. **Vendre les ressources demande le réseau une fois** (registre npm) : `scripts/vendor-preview-assets.sh` est lancé
   **par le propriétaire** (les agents n'ont aucune commande réseau), ses sorties sont commitées ; sans elles, la tâche 8
   s'arrête et le signale.
9. **Vérifications reportées au plan par la spec** : l'existence et la forme de `NativeView`, `reserve_action` et
   `on_open_urls` dans gpui 0.3.0 (sources absentes de la machine de rédaction) sont relevées au Step 0 de la tâche 1 ;
   la forme exacte de l'hôte du schéma de `wry` sous Windows (`https://nyris-preview.<…>/`) au Step 0 de la tâche 4.

## Numéros de J12f (table du §7, ligne de J12f recopiée telle quelle)

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12f | Vue d'aperçu et visionneuses, navigateur par défaut | 12 | J12a, J9 | `preview.v1` |

| Ressource | J12f |
|---|---|
| `Request` | 340–341 |
| `Response` | 164 |
| `Event` | — |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

Noms : `Request` 340 `preview_open`, 341 `preview_op` ; `Response` 164 `preview_result`. Fichier neuf : `preview.proto`
(J12f `PreviewOpen`, `PreviewOp { oneof op { read_range, export_pdf, convert_to_browser } }` → `PreviewResult` ; J12g
`ChatHtml` dans la section suivante du même fichier).

**Variantes imbriquées** : aucune plage de la table n'est à J12f (`BrowserChanged.kind`, `BrowserPageEvent.kind`,
`BrowserPage.op`, `BrowserAct.verb`, `BrowserActResult.result`, `BrowserData.op`, `ConsentKind`, `ComputerAct.verb`,
`ComputerCapabilities` : aucune case). J12f ne touche aucun message partagé et n'écrit aucune migration (les tables de
J12 sont toutes dans `0017_browser.sql` de J12a ; J12f n'en lit aucune).

Réserve du jalon, prise seulement par un amendement de la table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour cette table avant tout le reste, dans la spec et dans son plan. S'y ajoutent (R1, §5.27) : chaque
plan écrit dans sa section commentée `// J12x (<capacité>)` ; les `import` de `daemon.proto` s'ajoutent par ordre
alphabétique ; les variantes d'un message créé par un plan sont à ce plan seul ; règles de `link::scope::rule` (J11a2) : `preview_open` et `preview_op` → `LocalOnly` (la vue d'aperçu vit dans l'app locale).

**Codes d'erreur** : aucun code neuf. Réutilisés : `path_invalid`, `outside_workspace`, `file_not_found`,
`not_regular_file`, `too_large` (J9a), `invalid_argument`, `not_found`, `unsupported`, `capability_missing` (J8a),
`browser_missing`, `browser_protocol`, `browser_crashed` (J12a, moteur « Aperçu » sous Linux et export).

## Lignes de docs/features.md

La dernière tâche (tâche 12) coche ; « note » = fin de ligne écrite après « — ».

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 210 visionneuse de diff (aperçu HTML) | tâche 7 (côté « après » d'un HTML du diff dans la vue d'aperçu) | T12 : la fin de note « aperçu HTML → J12 » devient « aperçu HTML du côté « après » dans la vue d'aperçu (J12f) » ; la ligne reste `[x]` (§8) |
| 514 visionneuses HTML, Mermaid, PDF, images, HEIC, audio, vidéo | tâches 5–8 (images : J9b) | T12 `[x]` « HTML, Mermaid, PDF, audio, vidéo dans la vue d'aperçu isolée (J12f) ; images : J9b ; HEIC : aperçu sous macOS, ailleurs « Ouvrir avec le système » » |
| 516 carnets Jupyter | tâche 9 (lecture) ; noyaux → J14 | T12 `[~]` « lecture des carnets, sorties HTML isolées (J12f) ; noyaux et environnements Python : J14 » (report écrit) |
| 521 export HTML → PDF | tâche 10 | T12 `[x]` « moteur « Aperçu » hors réseau, `Page.printToPDF`, écrit sous la garde de J9 (J12f) » |
| 527 Nyris navigateur par défaut | tâche 11 (macOS, Linux) ; Windows → J14 | T12 `[~]` « macOS et Linux, liens suivant `browser.open_links`, repli vers l'ancien navigateur, `.html` dans l'aperçu (J12f) ; Windows (registre) : J14 » (report écrit) |
| 530 visionneuse EPUB, audio, vidéo, HTML | tâches 6–8 | T12 `[x]` « EPUB (`epub.js`, chapitres sans script), audio, vidéo par plages, HTML (J12f) » |
| 723 guide de mise en place | tâche 12 (ligne « Vue d'aperçu ») | non cochée ici (J12b T15 `[~]`, J12l T14 `[x]`) ; T12 ajoute « vue d'aperçu (J12f) » à la note |

**Lignes de report que J12f écrit** (§8, [J12f]) — dans `docs/features.md`, section **J14**, sous le titre
`### Reporté de J12 (spec J12 §8)` créé par la dernière tâche de J12a (s'il manque au moment de la tâche 12 — J12a pas
encore fusionné avec ce titre —, la tâche le crée après les « Reporté de J… » présents, comme J12a l'aurait fait) :
- `- [ ] Noyaux Jupyter : exécuter les cellules, environnements Python (l. 516)` ;
- `- [ ] Nyris navigateur par défaut sous Windows : registre et installateur (l. 527, l. 730)`.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie A : 3 → 4 ∥ voie B : 5 → 10) → (voie A : 6 → 7 → 8 → 9 ∥ voie B : 11) → 12.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{preview.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/{client.rs,lib.rs,preview_scheme.rs}`, `crates/nyris-daemon/src/{server.rs,lib.rs,preview/mod.rs,preview/range.rs}`, `crates/nyris-daemon/tests/preview.rs` |
| 2 | **A** (hôtes natifs, app) | 3, 4 | `crates/nyris-app/{Cargo.toml,src/main.rs,src/preview/{mod.rs,host.rs,host_macos.rs,host_windows.rs,scheme.rs,channel.rs,keys.rs,overlay.rs},src/palette/*,src/menus.rs}` |
| 2 | **B** (démon, moteur « Aperçu ») | 5, puis 10 | `crates/nyris-daemon/src/{preview/engine.rs,preview/export.rs,preview/mod.rs,browser/engines.rs,browser/launch.rs,<module browser_view de J12b>,server.rs}`, `crates/nyris-daemon/tests/{preview.rs,preview_live.rs}`, `crates/nyris-app/src/preview/{host_linux.rs,export.rs}` |
| 3 | **A** (visionneuses) | 6, 7, 8, 9 | `crates/nyris-app/{build.rs,assets/preview/*,src/view_slot.rs,src/open_file.rs,src/diff/*,<module Markdown de J9d>,src/preview/{route.rs,leaf.rs,media.rs,html.rs,blocks.rs,mermaid.rs,epub.rs,notebook.rs}}`, `scripts/vendor-preview-assets.sh` |
| 3 | **B** (navigateur par défaut) | 11 | `crates/nyris-app/{src/preview/default_browser.rs,src/main.rs,src/commands.rs,src/settings.rs}`, `crates/xtask/**`, `.cargo/config.toml`, `scripts/macos-dev-app.sh` |
| 4 | seule | 12 | `crates/nyris-daemon/tests/preview.rs`, `crates/nyris-app/src/<page « Mise en place » de J12b>`, `THIRD_PARTY_NOTICES.md`, `LICENSES/`, `docs/features.md` |

- **Deux agents lourds au plus** : voie A et voie B, un agent chacune ; en série, l'ordre 1 à 12 vaut tel quel.
- Fichiers touchés par deux voies : `crates/nyris-app/src/main.rs` (A en tâche 3 : `mod preview` ; B en tâche 11 : URL
  reçues) et `crates/nyris-daemon/src/preview/mod.rs` (tâche 2, puis B seule). B touche `main.rs` après la fusion de 3.
- **Plan parallèle J12i** : fichiers communs, le second fusionné garde les lignes des deux (règle de J6, §7) :
  `proto/nyris/v1/daemon.proto` (imports `net.proto` et `preview.proto` dans l'ordre alphabétique, bras voisins),
  `crates/nyris-protocol/{src/lib.rs,build.rs}` (`CAP_NET`, `CAP_PREVIEW`), `crates/nyris-runtime/src/{client.rs,
  lib.rs}`, `crates/nyris-daemon/src/{server.rs,lib.rs}` (`CAPABILITIES`, `dispatch`, `mutates`),
  `crates/nyris-app/src/commands.rs`, `crates/nyris-app/src/settings_window/mod.rs` (J12i y ajoute « Réseau » ; J12f
  n'y touche que si la page « Navigateur » de J12b y vit), `Cargo.toml` et `Cargo.lock` (J12f : crates de l'app ; J12i :
  `jsonschema` du démon), `THIRD_PARTY_NOTICES.md`, `docs/features.md` (sections disjointes, même titre de report J14).

**Fichiers que J12f crée :**
- protocole : `proto/nyris/v1/preview.proto` ;
- runtime : `crates/nyris-runtime/src/preview_scheme.rs` ;
- démon : `crates/nyris-daemon/src/preview/{mod.rs,range.rs,engine.rs,export.rs}`,
  `crates/nyris-daemon/tests/{preview.rs,preview_live.rs}` ;
- app : `crates/nyris-app/src/preview/{mod.rs,host.rs,host_macos.rs,host_windows.rs,host_linux.rs,scheme.rs,channel.rs,
  overlay.rs,keys.rs,route.rs,leaf.rs,blocks.rs,media.rs,html.rs,mermaid.rs,epub.rs,notebook.rs,export.rs,
  default_browser.rs}`, `crates/nyris-app/build.rs`,
  `crates/nyris-app/assets/preview/{package.json,package-lock.json,SHA256SUMS,LICENSES.txt,mermaid.html,epub.html,
  mermaid.min.js,epub.min.js,jszip.min.js}` (noms des fichiers de distribution relevés par le script), fixtures
  `crates/nyris-app/tests/fixtures/{notebooks,epub,preview}/` ;
- scripts : `scripts/vendor-preview-assets.sh` ;
- outillage (seulement si J12j n'est pas fusionné avant J12f) : `crates/xtask/{Cargo.toml,src/main.rs,src/bundle.rs,
  src/plist.rs}`, alias dans `.cargo/config.toml`, sous la forme du plan J12j.

## Global Constraints

Repris de la spec, mot pour mot entre guillemets pour ce qui touche J12f ; les contraintes de J12a valent toutes.

**Protocole**
- Numéros : la table ci-dessus, « fixés par le coordinateur ; J12 n'en sort pas ». « **Protocole additif**, derrière
  une capacité par sous-plan du démon » ; « Sans la capacité, l'app masque la page et la CLI refuse avec la phrase de
  J8a ». Sans `preview.v1`, l'app n'ouvre aucune feuille `preview` (les fichiers s'ouvrent comme avant J12f : éditeur
  ou « Ouvrir avec le système ») et l'export PDF est masqué.
- « une requête par domaine et par sens, dont le message porte un `oneof op` des opérations » (R1). Écritures sous la
  `WriteGate` : `mutates()` vrai pour `PreviewOp` dont l'opération est `export_pdf` ou `convert_to_browser`.
- « Flux : […] passent par `StreamData` (même voie que le terminal, trames de 16 Mio au plus) » : images et canal de
  l'aperçu Linux.
- Messages du démon en anglais ; textes d'interface en français.

**Vue d'aperçu (§5.12)**
- « Une vue par feuille, 8 vivantes au plus par fenêtre (la plus ancienne cachée est détruite), cachée au
  stationnement, détruite après 10 min cachée. »
- « sous macOS, une `WKWebView` créée par `objc2-web-kit`, servie par un `WKURLSchemeHandler`, posée par le
  `NativeView` de gpui 0.3.0 (composé **sous** GPUI : palette, menus et toasts se peignent par-dessus ; focus décidé
  par GPUI) ; sous Windows, `wry` (`build_as_child` sur le `HWND`) » ; « sous Linux, la vue d'aperçu est un onglet du
  moteur Chrome dans un profil jetable « Aperçu » sans cookies, aux mêmes règles ; pas de `wry`, pas de GTK » (R21).
- R35 : « quand une superposition de GPUI (palette, menu, dialogue, toast, glisser, redimensionnement de split) recoupe
  une vue d'aperçu, la vue est cachée et sa dernière image (capture de WebView2, sinon fond neutre et titre) est peinte
  à sa place ».
- Clavier : « sous macOS, les raccourcis de Nyris sont gardés par `reserve_action` du `NativeView` ; sous Windows, la
  vue rend à Nyris tout accord avec Ctrl ou Alt hors de Ctrl+C, V, X, A, Z, F (`AcceleratorKeyPressed` de WebView2) ;
  Échap et F6 rendent toujours le focus à GPUI ».
- Schéma : « chaque vue reçoit un jeton aléatoire lié à **une racine** (fichier ou dossier de l'espace, ou contenu en
  mémoire : visuel, MCP App, panneau) ; hors de la racine, `..`, autre jeton → 404 » ; « macOS :
  `nyris-preview://<jeton>/<chemin>` ; Windows : `https://nyris-preview.<…>/<jeton>/<chemin>` (une seule origine pour
  toutes les vues, dit franchement : un panneau de plugin ne fait confiance qu'à son canal) ; Linux :
  `https://<jeton>.nyris-preview.invalid/` servi par `Fetch.fulfillRequest` ». « Octets par `FileRead { raw }` (garde de
  J9, 10 Mio au plus) ou par plages (`PreviewOp.read_range`, 4 Mio par plage, réponses `206`) pour l'audio, la vidéo
  et **tout fichier de plus de 10 Mio**, quelle que soit sa sorte (PDF, EPUB). » « le dossier de données de WebView2
  est `<NYRIS_HOME>/preview/webview2/` » ; « une vue insérée dans un fil qui défile est découpée au rectangle visible de
  son conteneur ». « **Jamais `file://`.** »
- CSP, exacte, sur chaque réponse : « `default-src 'none'; img-src 'self' data: blob:; media-src 'self' blob:;
  style-src 'self' 'unsafe-inline'; font-src 'self' data:; script-src 'self' 'unsafe-inline'; connect-src 'none';
  frame-src 'none'; form-action 'none'; base-uri 'none'` » (seule exception : la page EPUB, Écart 4).
- R36 : « WebView2 et le moteur « Aperçu » lancés avec `--host-resolver-rules="MAP * ~NOTFOUND"`, un proxy mort et
  `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` ; sous macOS, un `WKUserScript` au début du document,
  tous cadres, retire `RTCPeerConnection` ». « Navigation autre que la première refusée (un lien `http(s)` est rendu à
  `browser_route::open_url`), nouvelles fenêtres et téléchargements refusés, stockage non persistant, outils de
  développement fermés sauf `nyris plugin dev`, un seul canal vers Nyris et seulement pour les MCP Apps et les panneaux
  (messages JSON contre une liste fermée). » Les visionneuses de J12f n'ouvrent **aucun** canal.
- « **Pas de JavaScript dans l'app ni dans le démon.** Le JavaScript ne tourne que dans un moteur web. »

**Visionneuses (§5.13)** : « une feuille de sorte `preview` […] quand l'extension la désigne
(`preview::route_by_mime`, un seul routage) » ; HTML « racine = son dossier, scripts permis, aucun réseau » ; EPUB
« contenu du livre sans script (cadre `sandbox` sans `allow-scripts`) » ; carnets « `text/html`,
`application/javascript` et widgets dans une vue d'aperçu par sortie » ; HEIC « ailleurs « HEIC : aperçu sous macOS
seulement — Ouvrir avec le système » » ; export « réseau coupé par `Network.emulateNetworkConditions { offline }` et
`Fetch` limité au schéma », fichier « écrit **par le démon** […] garde de chemin de J9 ».

**Navigateur par défaut** (R25) : « un lien reçu ainsi suit `browser.open_links` ; une URL non locale repart vers le
« navigateur de repli », celui qui était par défaut avant (noté au changement) ; un `.html` reçu s'ouvre dans
l'aperçu » ; Windows → J14.

**Secrets** : aucun contenu de fichier, URL complète ni donnée de page dans un journal (`tracing`) : chemin relatif,
taille et MIME seulement ; aucun contenu d'aperçu dans la base ; tests sur valeurs `factice-…`.

**Atelier** (R40) : « l'ambre `#e0a458` garde ses quatre usages (focus, non-lu, setup en cours, ligne de dépôt) » ;
graphite `#0e0f11`, barre latérale `#121316` ; barres des visionneuses aux jetons de J1 (`nyris-ui/src/tokens.rs`),
icônes Lucide, rangées de 22 px et barre de 28 px avant zoom, **toute taille par `zoom::scaled`** ; textes d'interface
en français ; le thème clair ou sombre de Mermaid et des visionneuses vient des jetons, jamais d'un accent ambre.

**Dépendances et licences** : « Une entrée de plus est relevée dans le plan qui la prend, licence comprise, et ajoutée
ici par amendement » (Écart 7). Aucune bibliothèque LGPL, aucune GPL ; `JSZip` pris sous MIT ; `dompurify` sous
Apache-2.0 ; `@mermaid-js/layout-elk` et `elkjs` retirés du paquet livré. Les ressources ne sont **jamais** téléchargées
à l'exécution ni au build ; leur SHA-256 est vérifié au build (`build.rs`).

**Machine et tests**
- « Au plus deux agents lourds pendant la construction ; un seul Chrome de test à la fois (`--test-threads=1` pour ces
  tests) ; les tests qui lancent Chrome […] sont derrière la feature `live-engines`, en CI et à la main, pas en local
  par défaut. »
- Avant une construction lourde : `uptime` ; charge au-delà du nombre de cœurs → attendre et le dire. Tout processus long
  sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3`.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (construit aussi
  `nyris-fake-chrome`, J12a). Tests au démon réel avec `NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et `NYRIS_HOME`
  temporaires.
- **Pas de `sleep` fixe** : attente d'un état réel par `test_support::until` (app) ou les `until` du démon ; délais
  longs par horloge simulée (`tokio::time::pause`, `advance`).
- **Aucune commande réseau** : pages et fichiers de test servis par le schéma ou par un serveur du test sur
  `127.0.0.1:0` ; le script de vente des ressources n'est lancé que par le propriétaire (Écart 8).
- Les tests de vue native (`WKWebView`, WebView2) tournent en CI macOS et Windows ; en local, seuls ceux de l'OS de la
  machine, sans fenêtre visible (fenêtre de test de gpui). Aucun implémenteur ne lance `nyris-app` ni `Nyris.app`.
- **Portes** (chaque tâche, au vert) : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates de la tâche> -- --test-threads=3 <filtres>` ;
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (toute tâche qui touche le démon ; et l'app pour la tâche 4, en CI Windows), comme J9a :
  ```sh
  stub="$TMPDIR/nyris-cc-stub.sh"
  printf '%s\n' '#!/bin/sh' 'for a; do case $a in [/-]Fo*) : > "${a#??o}";; [/-][Oo][Uu][Tt]:*) : > "${a#*:}";; esac; done' 'exit 0' > "$stub"
  chmod +x "$stub"
  CC_x86_64_pc_windows_msvc="$stub" AR_x86_64_pc_windows_msvc="$stub" \
    nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings
  ```
- Tests `live-engines` : `nice -n 10 cargo test -j 3 -p nyris-daemon --features live-engines --test preview_live --
  --test-threads=1`.
- Commits : `git add <fichiers nommés>` puis `git commit`, message en français, fin de message selon les lignes
  d'attribution du dispatch ; jamais `git add -A`.
- Aucun code GPL lu ; Orca seulement dans son clone MIT.

## Review Focus

1. **Un aperçu qui sort sur le réseau** : `<img src="https://exemple.test/p.png">`, `fetch('https://…')`, `new
   RTCPeerConnection({iceServers:[{urls:'stun:127.0.0.1:<port du test>'}]})`, `<link rel="dns-prefetch">`, `<meta
   http-equiv="refresh" content="0;url=https://…">`, `<form action>`, `new WebSocket('ws://127.0.0.1:<port>')` : rien
   ne sort, sur les trois OS ; le serveur du test ne reçoit rien. → tâche 2 (`csp_exact`), tâche 5
   (`only_scheme_served`, `preview_navigation_refused`, live `preview_no_network`), tâche 12 (`preview_no_webrtc`).
2. **Une évasion de la racine** : `../secret`, `%2e%2e/secret`, `%252e%252e` (un seul décodage : nom littéral
   introuvable), `a\..\b`, `%00`, lien symbolique de l'espace qui sort, jeton d'une autre vue, jeton glissé dans le
   chemin sous Windows : 404, rien lu hors de la racine. → tâche 2 (`scheme_token_root`, `range_symlink_out_refused`),
   tâche 5 (`preview_token_scoped`).
3. **Un raccourci de Nyris mangé par la page** : ⌘K, ⌘W, ⌃Tab, ⌘1 avec le focus dans une vue ; une page qui appelle
   `preventDefault` sur `keydown` ; Échap et F6 : l'action de Nyris part, le focus revient à GPUI. → tâche 3
   (`keys_return_to_nyris`), tâche 4 (`give_back_cases`).
4. **La palette sous WebView2** (Windows) : palette, menu, dialogue, toast, glisser d'onglet, redimensionnement de split
   au-dessus d'une vue ; vue insérée dans un fil qui défile hors du conteneur : vue cachée et image peinte à sa place,
   vue découpée au rectangle visible. → tâche 4 (`overlay_hides_webview`, `clip_cases`).
5. **Un EPUB ou un carnet piégé** : `<script>` dans un chapitre, `onload=` dans une image du livre, sortie `text/html`
   d'un carnet qui appelle `fetch`, `parent.postMessage`, `window.open` : aucun script de chapitre, sortie dans sa propre
   vue sans canal, aucune fenêtre. → tâche 8 (`epub_spine_no_scripts`), tâche 9 (`notebook_html_isolated`).
6. **Le navigateur par défaut détourné** : URL reçue `https://attaquant.test/?d=…` (repart vers le navigateur de repli,
   jamais ouverte dans le profil « Agents »), `javascript:alert(1)` et `data:text/html,…` reçus (refusés), `file:` d'un
   `.html` hors de tout espace (aperçu en lecture seule), Nyris déjà par défaut au moment du clic (le repli n'est pas
   écrasé par Nyris lui-même). → tâche 11 (`incoming_url_routing`, `fallback_recorded_before_switch`).

---

### Task 1 : contrat `preview.proto`, capacité `preview.v1`, client, bras (seule)

**Files :** Create `proto/nyris/v1/preview.proto` ; Modify `proto/nyris/v1/daemon.proto`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `crates/nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`.

**Interfaces :**
- Consumes : `FileRef`, `FileWritten` (`files.proto`, J9a T1) ; `Caller` (`orchestration.proto`, J10a T1) ;
  `BrowserTab` (`browser.proto`, J12a T1) ; `StreamData` (`daemon.proto`) ; `require` du client (J5a) ;
  `CAPABILITIES`, `dispatch`, `mutates` (`server.rs`).
- Produces :
  - `preview.proto` : `syntax = "proto3"; package nyris.v1; import "nyris/v1/browser.proto"; import
    "nyris/v1/files.proto"; import "nyris/v1/orchestration.proto";` ; en-tête : capacité `preview.v1` (J12f),
    `chat.html.v1` (J12g, section suivante), règle des sections ; section `// J12f (preview.v1)` :
    - `enum PreviewViewer { PREVIEW_VIEWER_UNSPECIFIED = 0; PREVIEW_VIEWER_HTML = 1; PREVIEW_VIEWER_MERMAID = 2;
      PREVIEW_VIEWER_NATIVE = 3; PREVIEW_VIEWER_EPUB = 4; PREVIEW_VIEWER_NOTEBOOK_OUTPUT = 5; PREVIEW_VIEWER_VISUAL = 6;
      PREVIEW_VIEWER_MCP_APP = 7; PREVIEW_VIEWER_PLUGIN_PANEL = 8; PREVIEW_VIEWER_EXPORT = 9; }` (6 et 7 : vues de
      J12g ; 8 : panneaux de J12h ; 9 : onglet d'export) ;
    - `PreviewInline { bytes content = 1; string mime = 2; string name = 3; }` (10 Mio au plus, sinon `too_large`) ;
    - `PreviewRoot { oneof root { FileRef file = 1; PreviewInline inline = 2; string plugin_key = 3; } string entry = 4;
      }` (`file` : un fichier, racine = son dossier, `entry` = son nom ; ou un dossier avec `entry` ; `plugin_key` :
      dossier d'un plugin, servi par J12h T7, `unsupported` d'ici là) ;
    - `PreviewOpen { Caller caller = 1; PreviewRoot root = 2; PreviewViewer viewer = 3; uint32 width = 4; uint32 height
      = 5; float scale = 6; bool dark = 7; bool channel = 8; bool devtools = 9; }` → `PreviewOpened { string tab_id = 1;
      uint64 stream_id = 2; uint64 channel_stream_id = 3; }` (moteur « Aperçu » seulement : Linux, et usages internes
      de J12g et J12h ; `channel_stream_id` 0 sans canal ; `devtools` honoré seulement pour un panneau de plugin en mode
      `dev`) ;
    - `PreviewReadRange { FileRef file = 1; uint64 offset = 2; uint32 len = 3; }` ; `PreviewRange { bytes data = 1;
      uint64 offset = 2; uint64 total = 3; string mime = 4; }` ;
    - `PdfOptions { bool landscape = 1; bool background = 2; float scale = 3; string paper = 4; }` (`paper` : `a4`
      ou `letter`, défaut `a4`) ; `PreviewExportPdf { PreviewRoot root = 1; FileRef dest = 2; PdfOptions options = 3;
      bool allow_outside = 4; }` ;
    - `PreviewConvert { string workspace_id = 1; string url = 2; string preview_tab_id = 3; }` ;
    - `PreviewClose { string tab_id = 1; }` ; `PreviewResize { string tab_id = 1; uint32 width = 2; uint32 height = 3;
      float scale = 4; }` ; `PreviewMeasure { string tab_id = 1; }` ; `PreviewChannelSend { string tab_id = 1; string
      json = 2; }` ;
    - `PreviewOp { Caller caller = 1; oneof op { PreviewReadRange read_range = 2; PreviewExportPdf export_pdf = 3;
      PreviewConvert convert_to_browser = 4; PreviewClose close = 5; PreviewResize resize = 6; PreviewMeasure measure =
      7; PreviewChannelSend channel_send = 8; } }` ;
    - `PreviewResult { oneof result { PreviewOpened opened = 1; PreviewRange range = 2; FileWritten pdf_written = 3;
      BrowserTab converted = 4; bool done = 5; float height = 6; } }` ;
    - section `// J12g (chat.html.v1)` vide.
  - `daemon.proto` : `import "nyris/v1/preview.proto";` (ordre alphabétique) ; `Request` 340 `PreviewOpen
    preview_open`, 341 `PreviewOp preview_op` ; `Response` 164 `PreviewResult preview_result`.
  - `nyris-protocol` : `pub const CAP_PREVIEW: &str = "preview.v1";` (commentaire : J12f) ; `build.rs` compile
    `nyris/v1/preview.proto` ; `skip_debug` de `.nyris.v1.PreviewInline`, `.nyris.v1.PreviewRange` avec `Debug` écrit à
    la main (taille des octets, jamais leur contenu).
  - `client.rs` (chacune `require(CAP_PREVIEW)`, `unsupported` local sinon, rien d'envoyé) : `preview_open(&self, req:
    v1::PreviewOpen) -> Result<v1::PreviewOpened, ClientError>` ; `preview_op(&self, req: v1::PreviewOp) ->
    Result<v1::PreviewResult, ClientError>` ; `preview_read_range(&self, file: v1::FileRef, offset: u64, len: u32) ->
    Result<v1::PreviewRange, ClientError>` (enveloppe de `preview_op`).
  - `server.rs` : `CAPABILITIES` gagne `CAP_PREVIEW` ; bras 340 et 341 → `unsupported` (« not yet ») jusqu'à leur
    tâche ; `mutates()` vrai pour `PreviewOp` en `export_pdf` ou `convert_to_browser`, faux sinon (variante lue).
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; `grep -rn` dans `crates/` et
  `proto/` de chaque nom repris : J9a (`FileRef`, `FileRead`, `raw`, `FileWritten`, `files::guard::{root_of, resolve,
  write_allowed, launchable}`, l'écriture atomique de `files/write.rs` et sa forme pour des octets, `open_file`,
  `OpenFileReq`, `external_open::open_with_system`, `CAP_FILES_WRITE_OUTSIDE`, `AppCommand.open_file`) ; J9b
  (visionneuse d'images, onglet d'aperçu) ; J9d (module d'aperçu Markdown et sa légende « Aperçu Mermaid : J12 ») ; J5b
  (lecture du blob « après » dans `diff/`) ; J6c (`scripts/macos-dev-app.sh`) ; J12a (`Engines::get`, `launch::args`,
  `Cdp::{call, subscribe, attach}`, lecteur de flux `IO.read` de `browser/capture.rs`, `spawn::isolated`) ; J12b
  (`browser_route::open_url` et son type d'origine, feuille `browser` et son mode sans barre, module qui sert
  `browser_view`/`browser_input`, `BrowserPageEvent.hovered_link`, page « Mise en place », page Réglages > Navigateur) ;
  J4 (stationnement `parking.rs`, superpositions : palette, menus, dialogues, toasts, glisser, poignée de split).
  **gpui 0.3.0** (sources du registre local après `cargo fetch`, lecture seule ; aucun crate GPL de Zed lu, gpui est
  Apache-2.0) : `NativeView` (constructeur, `reserve_action`, composition sous GPUI, focus), `App::on_open_urls`, accès
  au `HWND` par `raw-window-handle` 0.6.2, `Window::dispatch_keystroke` ou équivalent. **Si `NativeView` n'existe pas
  ou ne compose pas sous GPUI**, la tâche s'arrête et le signale (la spec, §3 et §5.12, en dépend ; un repli par
  sous-vue AppKit au-dessus de GPUI demanderait R35 sous macOS aussi : décision du coordinateur). Un nom changé est
  corrigé **dans ce plan** (et signalé) ; un manque arrête la tâche. `grep -nE "= (34[01]|164);"
  proto/nyris/v1/daemon.proto` → aucun pris (sinon : règle de la table). règle dans `link/scope.rs` (J11a2) → `LocalOnly`
  sur 340 et 341.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `preview_messages_roundtrip` (`PreviewOpen` à racine `inline` de 3 octets, `PreviewOp {
    export_pdf }` avec `PdfOptions`, `PreviewResult { converted }` → identiques après encodage et décodage) ;
    `preview_debug_hides_bytes` (`format!("{:?}", PreviewInline { content: b"factice-contenu".to_vec(), .. })` ne
    contient pas `factice-contenu`, contient `15 octets` ou `len: 15`) ; `j12f_numbers` (descripteurs : `Request` 340 =
    `preview_open`, 341 = `preview_op` ; `Response` 164 = `preview_result`).
  - `client.rs` : `preview_methods_need_cap` (faux démon sans `preview.v1` → les trois méthodes rendent `unsupported`,
    aucune trame reçue).
  - `server.rs` : `hello_ack_announces_preview` ; `preview_export_goes_through_gate` (`mutates` vrai pour `export_pdf`
    et `convert_to_browser`, faux pour `read_range`, `measure`, `PreviewOpen`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  preview_ j12f_ hello_ack_announces_preview` → FAIL.
- [ ] **Step 3 : implémenter** le proto, la constante, `build.rs`, les `Debug` réduits, les méthodes, les bras.
- [ ] **Step 4 :** même commande → PASS ; `scope_rule_exhaustive` (J11a2) vert ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « protocole : preview.proto (J12f), capacité preview.v1 ».

### Task 2 : schéma de l'aperçu (fonctions pures), lecture par plages (seule)

**Files :** Create `crates/nyris-runtime/src/preview_scheme.rs`, `crates/nyris-daemon/src/preview/{mod.rs,range.rs}`,
`crates/nyris-daemon/tests/preview.rs` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{lib.rs,
server.rs}` ; Test : `#[cfg(test)]` de `preview_scheme.rs`, `range.rs`, `tests/preview.rs`.

**Interfaces :**
- Consumes : `files::guard::{root_of, resolve}` et l'ouverture `O_NONBLOCK` d'un fichier régulier de J9a (nom relevé en
  tâche 1), règle de lecture de `FileRead` (genre effectif, espace de l'appelant), `getrandom`.
- Produces :
  - `preview_scheme.rs` (pur, en-tête : Orca `preview-grant-range-read.ts`, `media-range-response.ts`) :
    - `pub const CSP: &str = "default-src 'none'; img-src 'self' data: blob:; media-src 'self' blob:; style-src 'self'
      'unsafe-inline'; font-src 'self' data:; script-src 'self' 'unsafe-inline'; connect-src 'none'; frame-src 'none';
      form-action 'none'; base-uri 'none'";` ; `pub const CSP_EPUB: &str` (la même, `frame-src 'self'` ; Écart 4) ;
    - `pub const RANGE_MAX: u64 = 4 * 1024 * 1024; pub const WHOLE_MAX: u64 = 10 * 1024 * 1024;` ;
    - `#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Token(pub [u8; 16]);` `impl Token { pub fn random() ->
      Self; pub fn to_hex(&self) -> String; pub fn parse(hex: &str) -> Option<Self>; }` (32 hexadécimaux en minuscules) ;
    - `pub enum SchemeOs { Macos, Windows, Linux }` ; `pub fn url_of(os: SchemeOs, token: &Token, path: &str) -> String`
      (macOS `nyris-preview://<hex>/<chemin>` ; Windows `https://<hôte de wry>/<hex>/<chemin>`, hôte relevé en tâche 4 et
      gardé dans `pub const WINDOWS_HOST: &str` ; Linux `https://<hex>.nyris-preview.invalid/<chemin>`) ;
    - `pub enum NotFound { Scheme, Token, Path }` ; `pub fn resolve(os: SchemeOs, url: &str, known: &dyn Fn(&Token) ->
      bool) -> Result<(Token, String), NotFound>` (jeton en hôte sous macOS et Linux, en premier segment sous Windows ;
      requête et fragment ôtés ; décodage `%` **une seule fois** ; refus de `..`, `.`, composant vide, `\`, `:`, NUL,
      chemin absolu ; chemin rendu relatif à la racine, séparateurs `/`) ;
    - `pub fn parse_range(header: &str, total: u64) -> Option<(u64, u64)>` (`bytes=a-b`, `bytes=a-`, `bytes=-n` ; une
      seule plage ; fin bornée à `total - 1` et la longueur à `RANGE_MAX`) ;
    - `pub fn mime_of(path: &str) -> &'static str` (extensions des §5.13 et des ressources : `html`, `htm`, `js`, `css`,
      `svg`, `png`, `jpg`, `jpeg`, `gif`, `webp`, `pdf`, `mp3`, `m4a`, `aac`, `wav`, `ogg`, `oga`, `opus`, `flac`, `mp4`,
      `m4v`, `mov`, `webm`, `ogv`, `heic`, `heif`, `epub`, `json`, `woff`, `woff2`, `ttf`, `otf` ; sinon
      `application/octet-stream`) ;
    - `pub fn headers(mime: &str, csp: &str, range: Option<(u64, u64, u64)>) -> Vec<(&'static str, String)>`
      (`Content-Type`, `Content-Security-Policy`, `X-Content-Type-Options: nosniff`, `Cache-Control: no-store`,
      `Referrer-Policy: no-referrer`, `Accept-Ranges: bytes`, `Content-Range: bytes a-b/total` et statut 206 avec
      plage).
  - `preview/range.rs` (démon) : bras `read_range` de 341 : `len` 0 ou plus de `RANGE_MAX` → ramené à `RANGE_MAX` ;
    `offset` > taille → `invalid_argument` ; garde de J9 comme `FileRead` (lien qui sort → `outside_workspace`, non
    régulier → `not_regular_file`) ; `PreviewRange { data, offset, total, mime: mime_of(path) }` ; journal : chemin
    relatif, plage, taille.
  - `preview/mod.rs` : `pub(crate) async fn dispatch_op(state, conn, op: v1::PreviewOp) -> Result<v1::PreviewResult,
    v1::Error>` (aiguillage des variantes ; celles des tâches 5, 7, 10 → `unsupported` jusqu'à leur tâche).
- [ ] **Step 1 : tests rouges** :
  - `preview_scheme.rs` : `csp_exact` (chaîne égale octet pour octet à celle du §5.12 ; `CSP_EPUB` ne diffère que par
    `frame-src 'self'`) ; `scheme_token_root` (sur les trois OS : `../secret`, `a/../../secret`, `%2e%2e/secret`,
    `%252e%252e/secret` → `Path` ou chemin littéral `%2e%2e/secret` (jamais `..`), `a\..\b`, `a%00b`, `/etc/passwd`,
    `C:/x`, composant vide `a//b` → `Path` ; jeton inconnu → `Token` ; sous Windows, `https://<hôte>/a/<hex>/x` → `Token`
    ; `nyris-preview://<hex>/dir/a.png?x=1#f` → `(token, "dir/a.png")`) ; `token_roundtrip_and_random` (deux jetons
    différents ; `parse(to_hex)` identique ; `parse("XYZ")` → `None`) ; `range_header_parse` (`bytes=0-` sur 10 Mio →
    `(0, 4 Mio - 1)` ; `bytes=100-199` → `(100, 199)` ; `bytes=-500` sur 1 000 → `(500, 999)` ; `bytes=5-1`,
    `bytes=0-1,4-5`, `items=0-1` → `None`) ; `mime_by_extension` ; `headers_206` (plage → `Content-Range: bytes
    0-4194303/31457280`, CSP présente, `nosniff`, `no-store`).
  - `range.rs` et `tests/preview.rs` (démon réel) : `range_reads_4mib_max` (fichier de 9 Mio, `len` 8 Mio → 4 Mio
    rendus, `total` 9 Mio) ; `range_outside_workspace_refused` (`FileRef` avec `..` → `path_invalid`) ;
    `range_symlink_out_refused` (lien de l'espace vers un fichier hors de l'espace → `outside_workspace`) ;
    `range_fifo_not_regular` (Unix : FIFO → `not_regular_file`, sans blocage) ; `range_offset_beyond_total`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 csp_exact scheme_token_root
  token_roundtrip range_header headers_206 mime_by range_` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « aperçu : schéma à jeton, CSP, lecture par plages ».

### Task 3 : hôte macOS (`WKWebView` dans le `NativeView`), contrat commun, réserve de vues, clavier, canal (voie A)

**Files :** Create `crates/nyris-app/src/preview/{mod.rs,host.rs,host_macos.rs,scheme.rs,channel.rs,keys.rs}` ;
Modify `crates/nyris-app/{Cargo.toml,src/main.rs}` ; Test : `#[cfg(test)]` de `host.rs`, `host_macos.rs`, `scheme.rs`,
`keys.rs`, `channel.rs`.

**Interfaces :**
- Consumes : `NativeView` et `reserve_action` de gpui 0.3.0 (relevés en tâche 1) ; `preview_scheme::*` (tâche 2) ;
  `Connection::{file_read, preview_read_range}` (J9a, tâche 1) ; stationnement de J4 (`parking.rs`) ;
  `browser_route::open_url` (J12b) ; actions de Nyris de `keymap/defaults.rs` et `commands.rs`.
- Produces :
  - `Cargo.toml` : `[target.'cfg(target_os = "macos")'.dependencies]` `objc2-web-kit = { version = "0.3.2", features
    = [<WKWebView, WKWebViewConfiguration, WKURLSchemeHandler, WKURLSchemeTask, WKUserScript, WKUserContentController,
    WKScriptMessageHandler, WKNavigationDelegate, WKUIDelegate, WKWebsiteDataStore, WKNavigationAction,
    WKPreferences : liste exacte relevée sur la version>] }`, `objc2-foundation = "0.3.2"`, `block2 = "0.6.2"` (Écart
    7) ; contrôle des licences (commande de la Tech Stack).
  - `host.rs` :
    - `pub(crate) enum Root { File { file: v1::FileRef, entry: String }, Memory { bytes: Arc<[u8]>, mime: &'static
      str, name: String }, Plugin { key: String, entry: String } }` ;
    - `pub(crate) struct PreviewSpec { pub root: Root, pub viewer: v1::PreviewViewer, pub scripts: bool, pub csp:
      &'static str, pub channel: Option<Rc<dyn ChannelSink>>, pub document_start: Option<String>, pub devtools: bool,
      pub title: SharedString }` (`document_start` : script injecté au début du document, tous cadres — thème et cale
      de canal de J12g ; `devtools` : jamais vrai hors mode `dev` de J12h) ;
    - `pub(crate) trait PreviewHost { fn set_bounds(&mut self, bounds: Bounds<Pixels>, clip: Option<Bounds<Pixels>>,
      window: &mut Window); fn show(&mut self); fn hide(&mut self); fn focus(&mut self, window: &mut Window); fn
      post(&mut self, json: &str); fn measure(&mut self, done: Box<dyn FnOnce(f32)>); fn snapshot(&mut self, done:
      Box<dyn FnOnce(Option<RenderImage>)>); fn close(&mut self); }` ;
    - `pub(crate) const MAX_LIVE: usize = 8; pub(crate) const HIDDEN_TTL: Duration = Duration::from_secs(600);` ;
      `pub(crate) struct HostPool` (une par fenêtre, `Global` par `WindowId`) : `acquire(&mut self, leaf: &str, spec:
      PreviewSpec, window, cx) -> HostId`, `hidden(&mut self, id, now)`, `shown(&mut self, id)`, `tick(&mut self,
      now)` (plus de 8 vivantes → la plus ancienne cachée détruite ; cachée depuis 10 min → détruite ; détruite puis
      revue → recréée sur sa racine) ; `pub(crate) fn new_host(spec, window, cx) -> Box<dyn PreviewHost>` (choix par
      OS : `host_macos`, `host_windows` (tâche 4), `host_linux` (tâche 5)).
  - `scheme.rs` : `pub(crate) struct Roots` (jeton → `Root`, retiré à la destruction de la vue) ; `pub(crate) async fn
    serve(roots: &Roots, conn: &Connection, url: &str, range: Option<&str>) -> Response` (`Response { status: u16,
    headers: Vec<(&'static str, String)>, body: Vec<u8> }` ; fichier ≤ `WHOLE_MAX` sans `Range` → `file_read { raw:
    true }` ; plus grand ou avec `Range` → `preview_read_range` (une plage, 206) ; `Memory` → octets en mémoire ;
    inconnu → 404 avec CSP ; erreur du démon → 404, journal : code seul).
  - `channel.rs` : `pub(crate) trait ChannelSink { fn on_message(&self, json: serde_json::Value); }` ; `pub(crate)
    const MAX_MESSAGE: usize = 1 << 20;` (au-delà : message jeté, journalisé par taille) ; messages non JSON jetés ;
    **aucune** vue de J12f n'ouvre de canal (`channel: None`) ; J12g et J12h fournissent leur `ChannelSink` et leur
    liste fermée.
  - `host_macos.rs` : `WKWebViewConfiguration` : `websiteDataStore = WKWebsiteDataStore::nonPersistentDataStore()`,
    `setURLSchemeHandler_forURLScheme(handler, "nyris-preview")` (`startURLSchemeTask` → `scheme::serve` sur le fil de
    l'app, réponse `NSHTTPURLResponse` avec les en-têtes de `headers` ; `stopURLSchemeTask` → requête abandonnée),
    `WKUserScript` à `AtDocumentStart`, `forMainFrameOnly: false`, qui retire `RTCPeerConnection`,
    `webkitRTCPeerConnection`, `RTCDataChannel`, `RTCSessionDescription` (`delete` puis `undefined` non
    configurable), puis `document_start` ; `preferences.javaScriptCanOpenWindowsAutomatically = false` ;
    `isInspectable = devtools` ; `WKNavigationDelegate::decidePolicyForNavigationAction` : première navigation vers
    l'URL du schéma permise ; tout le reste annulé ; une action de type lien vers `http(s)` → `browser_route::open_url`
    (origine « aperçu », modificateurs de l'événement) ; réponse `Download` → annulée ; `WKUIDelegate::
    createWebViewWithConfiguration…` → `nil` ; canal : `WKScriptMessageHandler` nommé `nyris` ajouté **seulement** si
    `channel` est posé ; `post` → `evaluateJavaScript("window.dispatchEvent(new MessageEvent('message',{data:<JSON
    échappé par serde_json>}))")` ; `measure` → `evaluateJavaScript("document.documentElement.scrollHeight")` ;
    `snapshot` → `takeSnapshotWithConfiguration` ; vue posée par `NativeView` (composée sous GPUI), cachée au
    stationnement (`parking.rs`).
  - `keys.rs` : `pub(crate) const RESERVED: &[&str]` (noms d'actions de Nyris gardées quand le focus est dans une vue :
    palette, Quick Open, fermer l'onglet, onglet suivant et précédent, onglets 1 à 9, splits, barre latérale, barre de
    droite, recherche globale, zoom de l'interface hors visionneuse) ; macOS : `reserve_action::<A>()` pour chacune sur
    le `NativeView` ; `pub(crate) fn returns_focus(key: &str) -> bool` (pur : `escape`, `f6`) → focus rendu à GPUI ;
    `pub(crate) fn give_back(vk: u16, ctrl: bool, alt: bool, shift: bool) -> bool` (pur, servi par la tâche 4 : vrai
    pour tout accord avec Ctrl ou Alt hors de Ctrl+C, V, X, A, Z, F sans autre modificateur ; Échap, F6 → vrai).
  - `main.rs` : `mod preview;` ; `HostPool::tick` sur l'horloge de l'app (une fois par minute).
- [ ] **Step 1 : tests rouges** :
  - `host.rs` (pur, horloge simulée) : `pool_caps_eight` (9 vues, 1 cachée → la cachée la plus ancienne détruite ; 9
    visibles → la neuvième reste, aucune visible détruite) ; `hidden_destroyed_after_10min` (cachée à t, `tick(t + 599
    s)` → vivante, `tick(t + 600 s)` → détruite ; revue → recréée sur la même racine).
  - `scheme.rs` (faux démon) : `serve_whole_under_10mib` (fichier de 1 Mio → un `FileRead { raw }`, 200, CSP) ;
    `serve_ranges_over_10mib` (fichier de 12 Mio sans `Range` → `read_range` seulement, jamais `FileRead`) ;
    `serve_unknown_token_404` ; `serve_memory_root`.
  - `keys.rs` : `give_back_pure` (Ctrl+K vrai, Ctrl+C faux, Ctrl+Maj+C vrai, Alt+D vrai, `a` seul faux, Échap vrai, F6
    vrai) ; `reserved_actions_exist` (chaque nom de `RESERVED` est une action enregistrée de `keymap/defaults.rs`).
  - `host_macos.rs` (CI macOS, fenêtre de test) : `macos_config_isolated` (`websiteDataStore.isPersistent` faux ; un
    script de début de document, tous cadres, qui contient `RTCPeerConnection` ; `isInspectable` faux ; aucun
    gestionnaire `nyris` sans canal) ; `navigation_refused_macos` (page qui fait `location = 'https://exemple.test/'` →
    annulée, l'URL de la vue reste celle du schéma ; clic sur `<a href="https://exemple.test/">` → `open_url` appelé
    une fois avec cette URL ; `window.open` → aucune vue créée) ; `native_view_below_gpui` (la vue native est composée
    sous la couche de GPUI : la palette ouverte reçoit le clic au-dessus d'elle) ; `keys_return_to_nyris` (focus dans la
    vue, ⌘K → la palette s'ouvre ; ⌘W → l'onglet se ferme ; page qui appelle `preventDefault` sur `keydown` : idem ;
    Échap → focus de GPUI) ; `parked_leaf_hides_view` (feuille stationnée → `hide` ; revenue → `show`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 pool_caps hidden_destroyed serve_
  give_back reserved_actions macos_config navigation_refused_macos native_view_below keys_return parked_leaf` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS (tests natifs en CI macOS) ; contrôle des licences ; portes.
- [ ] **Step 5 : commit** « aperçu : WKWebView dans le NativeView, réserve de vues, clavier rendu à Nyris ».

### Task 4 : hôte Windows (`wry`), empilement (R35), découpe, clavier (voie A)

**Files :** Create `crates/nyris-app/src/preview/{host_windows.rs,overlay.rs}` ; Modify
`crates/nyris-app/{Cargo.toml,src/preview/host.rs,src/palette/*,src/menus.rs}` et les émetteurs de superpositions de
J4 (toasts, dialogues, glisser d'onglet, poignée de split : un appel `OverlayRegistry::note` chacun) ; Test :
`#[cfg(test)]` de `overlay.rs`, `host_windows.rs`.

**Interfaces :**
- Consumes : `HostPool`, `PreviewSpec`, `scheme::serve`, `keys::give_back` (tâche 3) ; `HWND` de la fenêtre par
  `raw-window-handle` 0.6.2 ; `Paths` (`<NYRIS_HOME>`).
- Produces :
  - **Step 0** : `wry` et `webview2-com` : version (règle de la Tech Stack) ; forme de l'URL d'un protocole
    personnalisé avec `with_https_scheme(true)` sur cette version (hôte écrit dans `preview_scheme::WINDOWS_HOST`) ;
    nom des réglages `with_additional_browser_args`, `WebContext::new`, `with_asynchronous_custom_protocol`,
    `with_navigation_handler`, `with_new_window_req_handler`, `with_download_started_handler`, accès au
    `ICoreWebView2Controller` (`WebViewExtWindows::controller`) ; tout écart arrête la tâche.
  - `Cargo.toml` : `[target.'cfg(windows)'.dependencies]` `wry = { version = "=<arrêtée>", default-features = false,
    features = [<minimum relevé : protocole, os-webview>] }`, `webview2-com = "=<arrêtée>"`, `windows = { version =
    "0.62.2", features = ["Win32_Graphics_Gdi"] }`.
  - `host_windows.rs` : `WebViewBuilder` : `WebContext::new(Some(<NYRIS_HOME>/preview/webview2))` (dossier 0700 créé),
    `with_incognito(true)`, `with_https_scheme(true)`, `with_asynchronous_custom_protocol("nyris-preview", …)` →
    `scheme::serve`, `with_navigation_handler` (première navigation seule ; `http(s)` → `browser_route::open_url`, puis
    refus), `with_new_window_req_handler` → refus, `with_download_started_handler` → refus, `with_devtools(devtools)`,
    `with_additional_browser_args("--host-resolver-rules=\"MAP * ~NOTFOUND\" --proxy-server=127.0.0.1:9
    --force-webrtc-ip-handling-policy=disable_non_proxied_udp")` (R36), canal par `with_ipc_handler` seulement si
    `channel` (cale `window.chrome.webview.postMessage` dans `document_start`), `post` → `evaluate_script` ;
    `build_as_child` sur le `HWND` ; `AcceleratorKeyPressed` (par `controller()` et `webview2-com`) : `give_back` vrai →
    `Handled(true)` et la frappe rejouée dans GPUI (fonction relevée en tâche 1) ; `snapshot` → `CapturePreview`
    (PNG) ; `measure` → `ExecuteScript("document.documentElement.scrollHeight")`.
  - `overlay.rs` : `pub(crate) fn overlaps(view: Bounds<Pixels>, overlays: &[Bounds<Pixels>]) -> bool` (pur) ;
    `pub(crate) fn clip(view: Bounds<Pixels>, container: Bounds<Pixels>) -> Option<Bounds<Pixels>>` (pur :
    intersection, `None` si vide) ; `pub(crate) struct OverlayRegistry` (`Global`, remise à zéro à chaque image) :
    `note(&mut self, bounds)` appelé par la palette, les menus, les dialogues, les toasts, le glisser d'onglet et la
    poignée de split ; à chaque rendu, toute vue qui recoupe une superposition → `snapshot` puis `hide`, image peinte à
    sa place (sans image : fond `#121316` du thème et titre de la feuille) ; superposition fermée → `show` ; une vue
    insérée dans un conteneur qui défile → `set_bounds(view, clip(view, container))` (bornes du contrôleur), jamais
    cachée pour un défilement.
- [ ] **Step 1 : tests rouges** :
  - `overlay.rs` (pur, tous OS) : `overlaps_cases` (disjoints, bord commun, inclus, recouvrement partiel) ;
    `clip_cases` (vue à moitié hors du conteneur → moitié visible ; entièrement hors → `None`).
  - `host_windows.rs` (CI Windows) : `webview2_data_dir_under_home` (dossier de données = `<NYRIS_HOME>/preview/
    webview2`, jamais à côté de l'exécutable) ; `webview2_args_present` (arguments du navigateur lus sur l'environnement
    du contrôleur : les trois de R36) ; `overlay_hides_webview` (palette ouverte au-dessus → vue cachée, image peinte ;
    fermée → vue montrée) ; `navigation_refused_windows` (mêmes cas que `navigation_refused_macos`) ;
    `accelerator_given_back` (Ctrl+K dans la vue → palette ; Ctrl+C → reste à la page) ; `scheme_host_form` (URL de la
    vue = `https://<WINDOWS_HOST>/<hex>/<entrée>`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 overlaps_cases clip_cases webview2_
  overlay_hides navigation_refused_windows accelerator_given_back scheme_host_form` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS (CI Windows pour les tests natifs) ; contrôle des licences (`wry`, `webview2-com`,
  `webview2-com-sys` : MIT ou Apache-2.0 ; chargeur WebView2 sous licence Microsoft, noté pour les notices) ; portes.
- [ ] **Step 5 : commit** « aperçu : wry sous Windows, vue cachée sous les superpositions, découpe au défilement ».

### Task 5 : moteur « Aperçu » (démon) et hôte Linux (voie B)

**Files :** Create `crates/nyris-daemon/src/preview/engine.rs`, `crates/nyris-app/src/preview/host_linux.rs`,
`crates/nyris-daemon/tests/preview_live.rs` (`#![cfg(feature = "live-engines")]`) ; Modify
`crates/nyris-daemon/src/{preview/mod.rs,browser/engines.rs,browser/launch.rs,server.rs}`, le module de J12b qui sert
`browser_view` et `browser_input` (nom relevé en tâche 1) ; Test : `#[cfg(test)]` de `engine.rs`,
`crates/nyris-daemon/tests/{preview.rs,preview_live.rs}`.

**Interfaces :**
- Consumes : `Engines::get`, `launch::args`, `write_preferences` (J12a T5), `Cdp::{call, subscribe, attach}`
  (J12a T4), lecteur `IO.read` et capture de `browser/capture.rs` (J12a), `StreamData` et l'ouverture d'un flux de
  `BrowserView` (J12b), `preview_scheme::*` (tâche 2), garde de J9, `private::dir` (J0).
- Produces :
  - `browser/engines.rs` : `pub(crate) async fn get_ephemeral(&self, state: &State, key: &'static str, dir: &Path,
    extra_args: &[&str]) -> Result<Arc<Engine>, v1::Error>` (entrée interne : même lancement que `get` — découverte,
    garde des dossiers par défaut, `write_preferences`, tube, `Browser.getVersion` ≥ 142 — sur un dossier explicite,
    absent de `browser_profiles`, jamais visible dans `BrowserProfiles` ; même arrêt à 10 min sans onglet) ;
    `launch::args` accepte `extra: &[&str]` ajoutés avant `about:blank` (la liste `FORBIDDEN` de J12a reste vérifiée).
  - `preview/engine.rs` :
    - `pub(crate) const PREVIEW_KEY: &str = "preview";` ; dossier `<NYRIS_HOME>/browser/preview-profile` (0700), **vidé
      avant chaque lancement** ; `pub(crate) const PREVIEW_ARGS: [&str; 3] = ["--host-resolver-rules=MAP * ~NOTFOUND",
      "--proxy-server=127.0.0.1:9", "--force-webrtc-ip-handling-policy=disable_non_proxied_udp"];` (R36) ;
    - `pub(crate) struct PreviewEngine` (dans `Browser`) ; `pub(crate) struct PreviewTab { pub id: String, pub token:
      Token, pub root: PreviewRoot, pub session: String, pub stream_id: u64, pub channel_stream_id: u64 }` (mémoire
      seulement, jamais `Db::tab_*`) ;
    - `pub(crate) async fn open(&self, state: &State, req: &v1::PreviewOpen, conn: &ConnHandle) ->
      Result<v1::PreviewOpened, v1::Error>` : `Target.createTarget { url: "about:blank", newWindow: true }` (R16),
      `attach`, `Emulation.setDeviceMetricsOverride` (taille demandée), `Network.emulateNetworkConditions { offline:
      true, … }`, `Page.setDownloadBehavior { behavior: "deny" }`, `Fetch.enable { patterns: [{ urlPattern: "*" }] }`
      sur la session ; `Fetch.requestPaused` : URL `https://<hex>.nyris-preview.invalid/<chemin>` résolue par `resolve`
      avec le seul jeton **de cet onglet** → octets (racine `File` : garde de J9, `WHOLE_MAX` ou plage ; `Inline` :
      mémoire) → `Fetch.fulfillRequest { responseCode, responseHeaders: headers(..), body }` ; toute autre requête →
      `Fetch.failRequest { errorReason: "BlockedByClient" }` (une requête de document vers une autre URL comprise : la
      navigation est refusée) ; `Target.targetCreated` dont `openerId` est l'onglet → `Target.closeTarget` ;
      `channel` → `Runtime.addBinding { name: "nyrisPost" }` et cale dans `Page.addScriptToEvaluateOnNewDocument` ;
      `Runtime.bindingCalled` (≤ 1 Mio, JSON) → trame `StreamData` sur `channel_stream_id` vers la seule connexion qui
      a ouvert l'onglet ; puis `Page.navigate` vers l'URL du schéma ;
    - `pub(crate) async fn close(&self, tab_id: &str)` ; `resize(…)` ; `pub(crate) async fn measure(&self, tab_id) ->
      Result<f32, v1::Error>` (`Runtime.evaluate` de `document.documentElement.scrollHeight`, monde isolé) ;
      `pub(crate) async fn send(&self, tab_id, json: &str)` (`Runtime.evaluate` d'un `dispatchEvent` dont le JSON est
      échappé par `serde_json`, jamais concaténé brut) ;
    - **API reprise par J12g et J12h** : `pub(crate) async fn render(&self, state, root: PreviewRoot, size: (u32, u32),
      dark: bool) -> Result<PreviewTab, v1::Error>` (onglet sans client, attend `Page.loadEventFired` puis 2 s de
      console) ; `pub(crate) async fn capture_png(&self, tab_id: &str, full: bool) -> Result<Vec<u8>, v1::Error>`
      (`full` borné à 16 384 px de haut, R15) ; `pub(crate) fn console_errors(&self, tab_id: &str) -> Vec<String>`
      (`Runtime.consoleAPICalled` de type `error`, `Runtime.exceptionThrown`, `Log.entryAdded` d'erreur ; 50 au plus,
      500 caractères chacune) ;
    - bras 340 `preview_open` ; variantes `close`, `resize`, `measure`, `channel_send` de 341 ; les onglets « Aperçu »
      n'entrent dans aucune `BrowserTabList` ni `browser_agent_log`, et aucune commande `nyris browser` ne les vise
      (`not_found`).
  - module `browser_view` de J12b : la recherche d'un `tab_id` couvre aussi `PreviewEngine` (une seule fonction de
    recherche, sans `ensure_live` pour un onglet d'aperçu) ; `BrowserInput` y est accepté de la connexion qui a ouvert
    l'onglet seulement.
  - app `host_linux.rs` : `PreviewHost` sur la feuille `browser` de J12b en mode sans barre, liée au `stream_id` de
    `preview_open` ; `post` → `channel_send` ; trames de `channel_stream_id` → `ChannelSink` ; clic pendant qu'un
    `hovered_link` `http(s)` est montré → `browser_route::open_url` ; audio et vidéo : bandeau « Pas de son dans
    l'aperçu sous Linux » et bouton « Ouvrir avec le système » (R21) ; moteur absent → « La vue d'aperçu demande Chrome
    ou Chromium — voir Mise en place » (`browser_missing`).
- [ ] **Step 1 : tests rouges** :
  - `tests/preview.rs` (démon réel, faux Chrome de J12a) : `preview_engine_flags` (journal du faux Chrome : les trois
    `PREVIEW_ARGS`, `--user-data-dir=<NYRIS_HOME>/browser/preview-profile`, aucun élément de `FORBIDDEN`) ;
    `preview_profile_wiped` (fichier `factice-reste` posé dans le dossier → absent après le lancement) ;
    `preview_offline_and_fetch_first` (ordre des méthodes journalisées : `Network.emulateNetworkConditions` avec
    `offline: true` et `Fetch.enable` avant `Page.navigate`) ; `only_scheme_served` (`requestPaused` vers
    `https://exemple.test/a.png` → `failRequest` ; vers l'URL du schéma de l'onglet → `fulfillRequest` avec en-tête
    `Content-Security-Policy` égal à `CSP`) ; `preview_navigation_refused` (requête de document vers
    `https://exemple.test/` → `failRequest`) ; `preview_token_scoped` (jeton de l'onglet A dans une requête de l'onglet
    B → `failRequest` 404, rien lu) ; `preview_tabs_hidden_from_lists` (`BrowserTabList { all_workspaces: true }` vide
    après un `preview_open`) ; `preview_tab_viewable` (`BrowserView` sur l'onglet d'aperçu → flux ouvert ; depuis une
    autre connexion → `not_found`) ; `preview_channel_binding` (`channel: true` → `Runtime.addBinding nyrisPost` ;
    `bindingCalled` → trame sur `channel_stream_id` ; `channel: false` → aucun `addBinding`) ;
    `preview_window_open_closed` (`targetCreated` avec `openerId` = l'onglet → `Target.closeTarget`) ;
    `preview_engine_absent` (aucun Chromium → `browser_missing`).
  - `tests/preview_live.rs` (`live-engines`, Chrome réel, `--test-threads=1`) : `preview_no_network` (page du schéma
    avec `<img src="http://127.0.0.1:<port>/i">`, `fetch`, `new WebSocket("ws://127.0.0.1:<port>")`, `<link
    rel="dns-prefetch" href="//exemple.test">` → le serveur du test ne reçoit aucune connexion) ;
    `preview_engine_serves_offline` (la page du schéma se charge malgré `offline: true` ; sinon le test le dit et la
    tâche garde `offline` seulement pour l'export, en le notant au rapport).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 preview_engine preview_profile preview_offline
  only_scheme preview_navigation preview_token preview_tabs preview_tab_viewable preview_channel preview_window
  preview_engine_absent` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « aperçu : moteur Chrome « Aperçu » hors réseau (Linux, export, vérifications) ».

### Task 6 : feuille `preview`, `route_by_mime`, PDF, audio, vidéo, HEIC (voie A)

**Files :** Create `crates/nyris-app/src/preview/{route.rs,leaf.rs,media.rs}` ; Modify
`crates/nyris-app/src/{view_slot.rs,open_file.rs}` ; Test : `#[cfg(test)]` de `route.rs`, `leaf.rs`, `media.rs`,
`open_file.rs`.

**Interfaces :**
- Consumes : `HostPool`, `PreviewSpec`, `new_host` (tâches 3–5), `open_file`, `OpenFileReq`, `file_of` (J9a T1),
  `external_open::open_with_system` (J9a T11), `make_view`, `kind_label` (`view_slot.rs`).
- Produces :
  - `route.rs` : `pub(crate) enum Os { Macos, Windows, Linux }` ; `pub(crate) enum Viewer { Html, Mermaid, Native {
    mime: &'static str, media: bool }, Epub, Notebook, Unsupported(&'static str) }` ; `pub(crate) fn
    route_by_mime(path: &str, os: Os) -> Option<Viewer>` (pur, seul routage) : `.html`, `.htm` → `Html` ; `.mmd`,
    `.mermaid` → `Mermaid` ; `.pdf` → `Native { application/pdf, media: false }` ; `.mp3`, `.m4a`, `.aac`, `.wav`,
    `.ogg`, `.oga`, `.opus`, `.flac` → `Native { audio/…, media: true }` ; `.mp4`, `.m4v`, `.mov`, `.webm`, `.ogv` →
    `Native { video/…, media: true }` ; `.heic`, `.heif` → `Native { image/heic }` sous macOS, sinon
    `Unsupported("HEIC : aperçu sous macOS seulement")` ; `.epub` → `Epub` ; `.ipynb` → `Notebook` ; autre → `None`
    (éditeur ou visionneuse d'images de J9b) ; casse ignorée.
  - `leaf.rs` : sorte `preview` : `pub(crate) const KIND: &str = "preview";` ; feuille `{"view": "preview", "id",
    "extra": {"file": <FileRef de J9a>, "viewer": "html|mermaid|native|epub|notebook"}}` ou `{"extra": {"source":
    {"chat": <id>, "item": <id>, "block": <n>}}}` (contenu de J12g, relu à l'ouverture ; jamais d'octets dans le
    document) ; `pub(crate) fn preview_leaf(id: &str, file: &v1::FileRef, viewer: Viewer) -> Node` (pure) ;
    `pub(crate) struct PreviewLeaf` (barre de 28 px avant zoom : chemin, « Ouvrir avec le système », « Ouvrir dans
    l'éditeur » pour HTML, Mermaid et carnets ; corps : la vue) ; `view_slot.rs` : `kind_label("preview") = "Aperçu"`,
    bras `"preview"` de `make_view` ; sans `preview.v1` → place de J4b.
  - `open_file.rs` (J9a) : avant la feuille `editor`, `route_by_mime(path)` : `Some(v)` → feuille `preview` (même
    réutilisation d'une feuille du même fichier) ; `Unsupported(t)` → feuille `preview` qui montre `t` et « Ouvrir avec
    le système » ; `OpenFileReq` gagne `pub force_editor: bool` (« Ouvrir dans l'éditeur ») ; explorateur, Quick Open,
    `nyris file open` (`AppCommand.open_file`) passent tous par `open_file`, sans autre changement.
  - `media.rs` : `pub(crate) fn media_page(entry: &str, mime: &str) -> String` (pur : page du schéma avec `<video
    controls>` ou `<audio controls>` dont `src` est l'entrée relative, échappée ; fond du thème) ; PDF et HEIC : la vue
    charge l'entrée directement (visionneuse native de WebKit, WebView2, Chrome : barre de page, recherche, zoom) ;
    tout fichier de plus de 10 Mio et tout média par plages (`scheme::serve`).
- [ ] **Step 1 : tests rouges** :
  - `route.rs` : `route_by_extension` (chaque extension de la table sur les trois OS ; `.HTML` → `Html` ; `.rs` →
    `None`) ; `heic_unsupported_off_macos`.
  - `media.rs` : `media_page_escapes` (`a"><script>.mp4` → attribut échappé, aucun `<script>` ajouté).
  - `leaf.rs` : `preview_leaf_roundtrip` (`file_of(extra(preview_leaf(..)))` → même `FileRef`, `viewer` gardé) ;
    `kind_label_preview`.
  - `open_file.rs` (faux démon) : `open_file_routes_to_preview` (`a.pdf` → feuille `preview` ; `a.rs` → `editor` ;
    `a.html` avec `force_editor` → `editor` ; deux ouvertures de `a.pdf` → une feuille) ; `media_uses_ranges` (vidéo de
    30 Mio ouverte → requêtes `read_range` de 4 Mio au plus, jamais `FileRead`) ; `pdf_over_10mib_ranges` (PDF de 12
    Mio → `read_range` seulement) ; `no_preview_without_cap` (démon sans `preview.v1` → `a.pdf` ouvre « Ouvrir avec le
    système », aucune feuille `preview`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 route_by heic_unsupported media_page
  preview_leaf kind_label_preview open_file_routes media_uses pdf_over no_preview_without` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « aperçu : feuille preview, routage MIME, PDF, audio, vidéo, HEIC ».

### Task 7 : HTML, conversion en onglet navigateur, aperçu HTML du diff (voie A)

**Files :** Create `crates/nyris-app/src/preview/html.rs` ; Modify `crates/nyris-app/src/{diff/*,preview/leaf.rs}`,
`crates/nyris-daemon/src/preview/mod.rs` (variante `convert_to_browser`) ; Test : `#[cfg(test)]` de `html.rs`,
`diff/`, `crates/nyris-daemon/tests/preview.rs`.

**Interfaces :**
- Consumes : `PreviewLeaf`, `Root` (tâches 3, 6) ; blob « après » d'un fichier du diff de J5b (lecture relevée en
  tâche 1) ; `BrowserTabOpen` et le marqueur de navigation humaine de J12a (moins de 2 s, §5.4), feuille `browser` de
  J12b ; genre effectif `Desktop` (J8a).
- Produces :
  - `html.rs` : visionneuse HTML : racine = dossier du fichier, entrée = son nom, scripts permis, CSP exacte ; barre :
    chemin, champ « Adresse… » ; une URL `http(s)` tapée puis Entrée → `PreviewOp.convert_to_browser { workspace_id,
    url, preview_tab_id }` → la feuille `preview` est remplacée **à sa place** par une feuille `browser` de J12b sur le
    `BrowserTab` rendu ; « Ouvrir dans le navigateur » → feuille `browser` sur l'URL `file:` du fichier (ligne `file:`
    du §5.4, geste humain) ; `pub(crate) fn typed_url(text: &str) -> Option<Url>` (pur : `http(s)` seulement, hôte
    présent ; `javascript:`, `data:`, `file:` → `None`).
  - démon, variante `convert_to_browser` : connexion de genre effectif `Desktop` seulement (sinon `invalid_argument`) ;
    ferme l'onglet « Aperçu » s'il y en a un (Linux) ; ouvre l'onglet par le chemin de `BrowserTabOpen` de J12a dans le
    profil par défaut de l'espace, navigation marquée **humaine** ; rend `PreviewResult.converted`.
  - diff (J5b) : côté « après » d'un `.html` ou `.htm` → bouton « Aperçu HTML » dans l'en-tête du fichier → feuille
    `preview` à racine `Memory` (contenu du blob, 10 Mio au plus, sinon bouton grisé « Fichier trop grand pour
    l'aperçu ») ; les ressources relatives ne sont pas servies (404), ce que la barre dit : « Aperçu du blob : les
    ressources liées ne sont pas chargées ».
- [ ] **Step 1 : tests rouges** :
  - `html.rs` : `html_root_is_parent_dir` (`site/index.html` → racine `site/`, entrée `index.html`, `site/style.css`
    servi, `secret.txt` à côté de `site/` → 404) ; `typed_url_cases` ; `url_in_bar_converts` (faux démon :
    `convert_to_browser` envoyé avec l'URL ; la feuille devient `browser` au même emplacement, même onglet de l'espace).
  - `tests/preview.rs` : `convert_is_human_navigation` (connexion `Desktop` → `BrowserTab` ouvert, navigation marquée
    humaine, journal du faux Chrome : `Target.createTarget`) ; `convert_refused_from_cli` (connexion `Cli` →
    `invalid_argument`, aucun onglet).
  - `diff/` (faux démon) : `diff_html_preview_memory_root` (bouton présent sur un `.html` modifié, absent sur un `.rs` ;
    racine `Memory` égale au blob « après ») ; `relative_resource_404_in_memory_root`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 html_root typed_url url_in_bar convert_is_human convert_refused diff_html relative_resource` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « aperçu : HTML, conversion en onglet navigateur, aperçu HTML du diff ».

### Task 8 : ressources livrées, Mermaid (fichiers et blocs Markdown), EPUB (voie A)

**Files :** Create `scripts/vendor-preview-assets.sh`, `crates/nyris-app/build.rs`,
`crates/nyris-app/assets/preview/{package.json,package-lock.json,SHA256SUMS,LICENSES.txt,mermaid.html,epub.html}` et
les fichiers de distribution vendus, `crates/nyris-app/src/preview/{blocks.rs,mermaid.rs,epub.rs}`, fixtures
`crates/nyris-app/tests/fixtures/epub/{piege.epub,simple.epub}` (construits par le test depuis des fichiers texte du
dépôt, aucun livre tiers) ; Modify `crates/nyris-app/Cargo.toml` (`[build-dependencies] sha2`), le module d'aperçu
Markdown de J9d ; Test : `#[cfg(test)]` de `blocks.rs`, `mermaid.rs`, `epub.rs`, `build.rs` (test de script).

**Interfaces :**
- Consumes : `PreviewSpec`, `Root::Memory`, `HostPool` ; module Markdown de J9d (légende « Aperçu Mermaid : J12 ») ;
  jetons de thème de J1 (`tokens.rs`) ; `CSP_EPUB` (tâche 2).
- Produces :
  - `scripts/vendor-preview-assets.sh` (POSIX `sh`, `set -eu`) : `npm ci --ignore-scripts` dans un dossier temporaire
    depuis `package.json` et `package-lock.json` verrouillés (`mermaid`, `epub.js`, `jszip`, versions exactes) ;
    copie des seuls fichiers de distribution vers `assets/preview/` ; **retire** `@mermaid-js/layout-elk` et `elkjs` ;
    écrit `SHA256SUMS` et `LICENSES.txt` (nom, version, licence de chaque paquet embarqué, lus dans
    `node_modules/*/package.json` et `package-lock.json`, jamais de mémoire ; un paquet dont la licence n'est ni MIT, ni
    BSD, ni Apache-2.0, ni ISC, ni une alternative qui en contient une → le script échoue en le nommant, sauf
    `dompurify` pris sous Apache-2.0 et `jszip` pris sous MIT, écrits ainsi). **Lancé une fois par le propriétaire**
    (Écart 8) ; les sorties sont commitées par l'implémenteur.
  - `build.rs` : relit chaque ligne de `SHA256SUMS`, calcule le SHA-256 du fichier, échec du build au premier écart ou
    fichier manquant (message : chemin, attendu, obtenu) ; `cargo:rerun-if-changed=assets/preview`.
  - `blocks.rs` : `pub(crate) enum Segment<'a> { Text(&'a str), Fenced { lang: &'a str, body: &'a str } }` ;
    `pub(crate) fn split_fenced<'a>(markdown: &'a str, langs: &[&str]) -> Vec<Segment<'a>>` (pur : clôtures ` ``` ` et
    `~~~` de CommonMark, longueur de clôture respectée, bloc non fermé laissé en texte ; seules les langues de `langs`
    sont détachées) — repris par J12g (` ```nyris-visual `).
  - `mermaid.rs` : `pub(crate) fn page(source: &str, dark: bool, theme: &MermaidTheme) -> String` (pur : `mermaid.html`
    avec la source dans `<script type="text/plain" id="src">`, `<` échappé en `\u003c` ; `securityLevel: "strict"`,
    `htmlLabels: false` ; variables de thème depuis les jetons, aucun ambre) ; visionneuse des `.mmd`, `.mermaid` ; bloc
    ` ```mermaid ` de l'aperçu Markdown de J9d → vue insérée (racine `Memory`), hauteur par `measure` après le rendu
    (1 200 px au plus, puis défilement interne), recréée au changement de thème ; la légende « Aperçu Mermaid : J12 »
    disparaît.
  - `epub.rs` : `pub(crate) fn page(entry: &str, mode: EpubMode) -> String` (pur : `epub.html` qui charge le livre par
    le schéma, `EpubMode::{Paginated, Scrolled}`) ; `epub.js` configuré `allowScriptedContent: false`, chapitres dans un
    cadre `sandbox="allow-same-origin"` **sans** `allow-scripts` ; table des matières native de la visionneuse ; CSP
    `CSP_EPUB` sur `epub.html` seulement ; un livre de plus de 10 Mio passe par les plages.
- [ ] **Step 1 : tests rouges** :
  - `build.rs` : `checksums_verified` (copie temporaire des ressources, un octet changé → le build de contrôle échoue
    et nomme le fichier) ; `vendored_no_elk` (aucun fichier ni ligne de `LICENSES.txt` ne contient `layout-elk` ni
    `elkjs`).
  - `blocks.rs` : `split_fenced_cases` (deux blocs `mermaid` entre du texte ; clôture de quatre accents ; `~~~mermaid` ;
    bloc non fermé → texte ; langue `rust` gardée en texte).
  - `mermaid.rs` : `mermaid_page_escapes_source` (`</script><script>alert(1)</script>` dans la source → aucune balise
    `<script>` hors des deux de la page) ; `mermaid_theme_no_amber` (la page ne contient pas `#e0a458`).
  - module Markdown de J9d : `markdown_mermaid_block_uses_preview` (un bloc ` ```mermaid ` → une vue insérée ; la
    légende « Aperçu Mermaid : J12 » absente).
  - `epub.rs` (CI macOS et Windows ; fixture `piege.epub` dont un chapitre fait `document.title='pris'` et `fetch`) :
    `epub_spine_no_scripts` (titre de la page inchangé, aucune requête autre que le schéma) ;
    `epub_csp_frame_self_only` (en-tête de `epub.html` = `CSP_EPUB`, celui d'un chapitre = `CSP`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 checksums_verified vendored_no_elk
  split_fenced mermaid_ markdown_mermaid epub_` → FAIL.
- [ ] **Step 3 : implémenter** ; si `assets/preview/` n'a pas encore les fichiers vendus, **s'arrêter** et demander au
  propriétaire de lancer `scripts/vendor-preview-assets.sh` (aucune commande réseau par l'agent).
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « aperçu : ressources livrées vérifiées, Mermaid, EPUB sans script ».

### Task 9 : carnets Jupyter en lecture (voie A)

**Files :** Create `crates/nyris-app/src/preview/notebook.rs`, fixtures
`crates/nyris-app/tests/fixtures/notebooks/{v4_sorties.ipynb,v4_erreur.ipynb,v4_html_piege.ipynb,v3.ipynb}` (écrites à
la main) ; Test : `#[cfg(test)]` de `notebook.rs`.

**Interfaces :**
- Consumes : `FileRead` (J9a), rendu Markdown de J9d, surligneur tree-sitter Python de gpui-kit (feature déjà active),
  `PreviewSpec`, `HostPool` (vues créées à la visibilité), `image` 0.25.10 (PNG, JPEG).
- Produces :
  - `pub(crate) struct Notebook { pub language: String, pub cells: Vec<Cell> }` ; `pub(crate) enum Cell { Markdown(String),
    Code { source: String, count: Option<u32>, outputs: Vec<Output> }, Raw(String) }` ; `pub(crate) enum Output {
    Stream { name: String, text: String }, Data { mime: &'static str, data: String }, Error { ename: String, evalue:
    String, traceback: Vec<String> } }` ;
  - `pub(crate) fn parse(json: &[u8]) -> Result<Notebook, String>` (pur, nbformat 4 : `source` en chaîne ou en liste ;
    sorties `stream`, `execute_result`, `display_data`, `error` ; type de sortie choisi dans l'ordre `text/html`,
    `image/svg+xml`, `image/png`, `image/jpeg`, `text/markdown`, `text/plain`, `application/javascript` ; nbformat 3 →
    `Err("Format nbformat 3 non pris en charge")`) ;
  - `pub(crate) fn ansi_spans(text: &str) -> Vec<(Range<usize>, AnsiStyle)>` (pur : SGR 0, 1, 30–37, 90–97 ; toute
    autre séquence retirée) ;
  - rendu : cellules Markdown par J9d ; code coloré (Python seulement, sinon texte) ; `text/plain`, flux, erreurs
    colorées (`ansi_spans`) et images PNG ou JPEG (40 Mpx au plus, règle de J5b) peintes par GPUI ; `text/html`,
    `image/svg+xml`, `application/javascript` (dans `<script>`) → **une vue d'aperçu par sortie**, racine `Memory`,
    `viewer: NOTEBOOK_OUTPUT`, **aucun canal**, CSP exacte ; widgets (`application/vnd.jupyter.widget-view+json`) →
    « Widget : non affiché en lecture » ; carnet de plus de 10 Mio → « Carnet trop grand pour l'aperçu — Ouvrir dans
    l'éditeur » ; aucun bouton « Exécuter » (J14, report de la tâche 12).
- [ ] **Step 1 : tests rouges** : `parse_v4_multi_outputs` (fixture : 3 cellules, sorties `stream`, `execute_result`
  à `text/plain`, `display_data` à `image/png` → types et ordre exacts) ; `source_string_or_list` ; `v3_refused` ;
  `ansi_error_spans` (`\x1b[31mValueError\x1b[0m` → une plage rouge ; `\x1b]8;;x\x07` retiré) ;
  `notebook_html_isolated` (sortie `text/html` qui appelle `fetch` et `parent.postMessage` → `PreviewSpec` avec
  `channel: None`, `csp: CSP`) ; `widget_placeholder` ; `views_lazy` (100 sorties HTML, 3 visibles → 3 vues créées).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 parse_v4 source_string v3_refused
  ansi_error notebook_html widget_placeholder views_lazy` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « aperçu : carnets Jupyter en lecture ».

### Task 10 : export HTML → PDF (voie B)

**Files :** Create `crates/nyris-daemon/src/preview/export.rs`, `crates/nyris-app/src/preview/export.rs` ; Modify
`crates/nyris-daemon/src/{preview/mod.rs,server.rs}`, `crates/nyris-app/src/{preview/html.rs,commands.rs}` ; Test :
`#[cfg(test)]` de `export.rs` (démon), `crates/nyris-daemon/tests/preview.rs`, `export.rs` (app).

**Interfaces :**
- Consumes : `PreviewEngine::render` (tâche 5) ; lecteur `IO.read` de `browser/capture.rs` (J12a, `pdf` en
  `ReturnAsStream`) ; garde et écriture atomique de J9a (`files::guard::{resolve, write_allowed}`, forme « octets »
  relevée en tâche 1) ; `ClientCaps.files_write_outside` (J9a : capacité déclarée **et** genre effectif `Desktop`).
- Produces :
  - `export.rs` (démon, en-tête : Orca `html-to-pdf.ts`) : `pub(crate) const EXPORT_TIMEOUT: Duration =
    Duration::from_secs(60); pub(crate) const PDF_MAX: u64 = 256 * 1024 * 1024;` ; `pub(crate) fn print_params(o:
    &v1::PdfOptions) -> serde_json::Value` (pur : `transferMode: "ReturnAsStream"`, `printBackground`, `landscape`,
    `scale` borné 0,1–2, `paperWidth`/`paperHeight` en pouces : `a4` 8,27 × 11,69, `letter` 8,5 × 11) ; variante
    `export_pdf` : racine rendue dans un onglet « Aperçu » (`viewer: EXPORT`, hors réseau, `Fetch` limité au schéma),
    `Page.loadEventFired`, puis attente des images (`Runtime.evaluate { awaitPromise: true }` du script d'Orca, en
    lecture seule), `Page.printToPDF`, `IO.read` jusqu'à `eof`, `IO.close` ; plus de `PDF_MAX` → `too_large` ; au-delà
    de 60 s → `browser_protocol` « export timed out » ; destination : `FileRef` de l'espace (garde de J9) ou
    `FILE_ROOT_ABSOLUTE` avec `allow_outside` (seulement si `files_write_outside`, sinon `outside_workspace`) ; écrite
    par l'écriture atomique de J9a ; onglet fermé dans tous les cas ; `PreviewResult.pdf_written`.
  - app `export.rs` : « Exporter en PDF » dans la barre de la visionneuse HTML et dans la palette (feuille `preview`
    HTML active) : destination proposée `<même dossier>/<nom>.pdf` ; fichier existant ou dossier en lecture seule →
    sélecteur d'enregistrement de gpui (`prompt_for_new_path`) → `FILE_ROOT_ABSOLUTE` ; toast « PDF exporté — Afficher »
    ou l'erreur traduite.
- [ ] **Step 1 : tests rouges** :
  - `export.rs` (pur) : `print_params_paper_and_stream` (`a4`, `letter`, `scale: 9` → 2).
  - `tests/preview.rs` (démon réel, faux Chrome) : `export_pdf_streams` (faux Chrome : `printToPDF` rend `{ stream:
    "H1" }`, trois `IO.read` de morceaux puis `eof` → fichier égal à la concaténation, `IO.close` journalisé) ;
    `export_offline_and_scheme_only` (ordre : `emulateNetworkConditions` `offline: true` et `Fetch.enable` avant
    `Page.navigate`) ; `export_writes_through_guard` (`dest` `../x.pdf` → `path_invalid` ; lien de l'espace qui sort →
    `outside_workspace` ; dans l'espace → `FileWritten` avec base) ; `export_outside_needs_desktop_cap` (connexion
    `Cli` qui déclare `files.write_outside` avec `FILE_ROOT_ABSOLUTE` → `outside_workspace` ; `Desktop` → écrit) ;
    `export_timeout_60s` (horloge simulée, faux Chrome muet sur `printToPDF` → `browser_protocol` à 60 s, onglet fermé).
  - app : `export_action_default_dest` (faux démon : `a/b.html` → `dest` `a/b.pdf`) ; `export_hidden_without_cap`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 print_params export_` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « aperçu : export HTML → PDF hors réseau, écrit sous la garde de J9 ».

### Task 11 : Nyris navigateur par défaut (macOS, Linux) (voie B)

**Files :** Create `crates/nyris-app/src/preview/default_browser.rs` ; Create **ou** Modify (R57 amendé, Step 0)
`crates/xtask/{Cargo.toml,src/main.rs,src/bundle.rs,src/plist.rs}`, `.cargo/config.toml` ; Modify
`scripts/macos-dev-app.sh` (J6c, s'il existe), `crates/nyris-app/src/{main.rs,commands.rs,settings.rs}`, la page
Réglages > Navigateur de J12b (bouton) ; Test : `#[cfg(test)]` de `default_browser.rs` et de `crates/xtask/src/
plist.rs`, test de `crates/xtask` sur macOS (CI).

**Interfaces :**
- Consumes : `App::on_open_urls` de gpui 0.3.0 (relevé en tâche 1), `browser_route::open_url` et le réglage
  `browser.open_links` (J12a `BrowserSettings`, J12b), noms d'hôte d'espace (J12b), `open_file` (J9a, racine
  `FILE_ROOT_ABSOLUTE` pour un fichier libre), `AppCommand.browser_open` (J12b, 35) et `AppCommand.open_file` (J9a, 23),
  `Settings::root_value` (J6c), `scripts/macos-dev-app.sh` (J6c T6) ; assembleur `cargo xtask dev-bundle` de la forme
  du plan J12j (`2026-12-28-j12j-computer-use-macos.md`, tâche 1 : `crates/xtask/src/{main.rs,bundle.rs,plist.rs}`,
  `dev_bundle`, `BundleReport`, `app_plist`).
- Produces :
  - **Step 0 (R57 amendé)** : `crates/xtask` existe-t-il sur `main` (J12j fusionné avant) ? **Oui** → il est repris tel
    quel, seule `app_plist` change (ci-dessous). **Non** → la tâche le crée **sous la forme et les noms du plan J12j**,
    sans rien de plus : `crates/xtask` (`publish = false`, dépendances `sha2`, `serde_json`, `anyhow` du workspace),
    alias `[alias] xtask = "run -p xtask --"` dans `.cargo/config.toml` ; `main.rs` : `cargo xtask dev-bundle
    [--release] [--out <dir>]` ; `bundle.rs` : `pub fn dev_bundle(profile: Profile, out: Option<&Path>) ->
    anyhow::Result<BundleReport>` (`nice -n 10 cargo build -j 3` de `nyris-app`, `nyris-daemon`, `nyris-pty-host`,
    `nyris-cli` ; assemble `target/<profil>/Nyris.app/Contents/{Info.plist, MacOS/nyris-app, MacOS/nyris-daemon,
    MacOS/nyris-pty-host, MacOS/nyris, Resources/}` ; signature ad hoc ; hors macOS : erreur « dev-bundle : macOS
    seulement ») ; `pub struct BundleReport { pub path: PathBuf, pub helper_reused: bool, pub fingerprint: String }`
    (sans aide : `helper_reused` faux, `fingerprint` vide) ; l'étape de l'aide (`Helpers/Nyris Computer Use.app`,
    `fingerprint.rs`, cache par empreinte, R28) n'est **pas** écrite ici : J12j l'ajoute à sa tâche 1, mêmes noms ;
    `scripts/macos-dev-app.sh` (s'il existe, J6c) → une ligne `exec cargo xtask dev-bundle "$@"`.
  - `crates/xtask/src/plist.rs` : `pub fn app_plist(version: &str) -> String` (pur ; clés du plan J12j :
    `CFBundleIdentifier` `dev.nyris.app` (J6c), `CFBundleExecutable` `nyris-app`, `CFBundleName` « Nyris »,
    `LSMinimumSystemVersion` `14.0`, `CFBundleShortVersionString` = version ; **plus**, par J12f : `CFBundleURLTypes`
    (`CFBundleURLName` « Lien web », `CFBundleURLSchemes` `http`, `https`, `CFBundleTypeRole` `Viewer`) et
    `CFBundleDocumentTypes` (`LSItemContentTypes` `public.html`, `CFBundleTypeRole` `Viewer`, `LSHandlerRank`
    `Alternate`)).
  - `default_browser.rs` :
    - `pub(crate) trait DefaultHandlers { fn current(&self, scheme: &str) -> Option<String>; fn set(&self, scheme:
      &str, id: &str) -> Result<(), String>; fn own_id(&self) -> String; }` ; macOS : bloc `extern "C"` écrit à la
      main vers CoreServices (`LSCopyDefaultHandlerForURLScheme`, `LSSetDefaultHandlerForURLScheme`, `CFStringRef` par
      le pont sans frais de `NSString`) ; Linux : `xdg-settings get|set default-web-browser` (`std::process::Command`,
      arguments séparés, sans shell) ; Windows : aucune implémentation (commande absente, J14) ;
    - `pub(crate) fn make_default(h: &dyn DefaultHandlers, settings: &mut Settings) -> Result<(), String>` : lit le
      gestionnaire courant de `http` ; s'il n'est pas Nyris, l'écrit dans `browser.fallbackBrowser` **avant** tout
      changement ; puis `set` pour `http` et `https` (macOS : le système demande confirmation) ; Linux : écrit d'abord
      `~/.local/share/applications/nyris.desktop` ;
    - `pub(crate) fn desktop_file(app_exe: &Path) -> String` (pur : `Type=Application`, `Name=Nyris`,
      `Exec=<chemin absolu cité> --open-url %u`, `MimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;`,
      `NoDisplay=true`) ; `pub(crate) fn desktop_exec(desktop: &str, url: &str) -> Option<Vec<String>>` (pur : ligne
      `Exec=` du fichier `.desktop` du navigateur de repli, codes `%u` `%U` `%f` `%F` remplacés par l'URL, autres codes
      retirés, citations du format `.desktop` respectées) ;
    - `pub(crate) enum Incoming { Nyris(Url), Fallback(Url), Preview(PathBuf), Refused }` ; `pub(crate) fn
      route_incoming(raw: &str, open_links: &str, is_workspace_host: &dyn Fn(&str) -> bool) -> Incoming` (pur, R25 :
      `http(s)` vers la boucle locale ou un nom d'hôte d'espace → `Nyris` sauf `open_links = system` ; autre `http(s)` →
      `Fallback` sauf `open_links = nyris` ; `file:` d'un `.html`/`.htm` → `Preview` ; `javascript:`, `data:`, `blob:`,
      autre schéma → `Refused`) ;
    - réception : `on_open_urls` (macOS) et argument `--open-url <url>` (Linux) → `route_incoming` ; `Nyris` →
      `browser_route::open_url(url, Origin::System, Modifiers::default(), cx)` ; `Fallback` → macOS `open -b <id>
      <url>`, Linux `desktop_exec` du fichier `.desktop` noté (cherché dans `XDG_DATA_HOME` puis `XDG_DATA_DIRS`) ;
      aucun repli noté → « Aucun navigateur de repli — choisissez-en un dans Réglages > Navigateur » ; `Preview` →
      `open_file` (racine `FILE_ROOT_ABSOLUTE`) ; `Refused` → toast « Lien refusé : <schéma> ». **Second lancement sous
      Linux** : si l'app tourne déjà (relevé en tâche 1 : instance unique de J4c, sinon relais de J8a), le processus
      lancé par `--open-url` ne crée aucune fenêtre : il passe l'URL par le démon (`BrowserTabOpen { show: true }` →
      `AppCommand.browser_open`, ou `AppCommand.open_file`), puis sort ;
    - palette (`commands.rs`) : « Faire de Nyris le navigateur par défaut » (macOS, Linux ; absente sous Windows) ;
      bouton de Réglages > Navigateur : « Navigateur de repli : <nom> » et « Rétablir <nom> par défaut ».
- [ ] **Step 1 : tests rouges** :
  - `default_browser.rs` : `incoming_url_routing` (`http://localhost:3000` → `Nyris` ; `http://api-fix.localhost:5173`
    avec nom d'hôte d'espace → `Nyris` ; `https://github.com/x` → `Fallback` ; `open_links = nyris` → `Nyris` ;
    `open_links = system` et `localhost` → `Fallback` ; `file:///tmp/a.html` → `Preview` ; `javascript:alert(1)`,
    `data:text/html,x` → `Refused`) ; `fallback_recorded_before_switch` (faux `DefaultHandlers` qui journalise :
    ordre `current` → écriture du réglage → `set http` → `set https` ; gestionnaire courant déjà Nyris → réglage de
    repli inchangé) ; `desktop_file_contents` ; `desktop_exec_field_codes` (`Exec=firefox %u` → `["firefox", url]` ;
    `Exec="/opt/a b/br" --new %U %i` → `["/opt/a b/br", "--new", url]`) ; `windows_command_absent` (sous Windows,
    aucune commande de palette).
  - `crates/xtask/src/plist.rs` : `app_plist_declares_http_https_html` (sortie lue par un analyseur plist de test :
    `http`, `https`, `public.html`, et les clés du plan J12j inchangées) ; CI macOS : `dev_bundle_info_plist`
    (`cargo xtask dev-bundle` → `target/debug/Nyris.app/Contents/Info.plist` validé par `plutil -lint`, contient les
    deux déclarations ; `scripts/macos-dev-app.sh`, s'il existe, mène au même paquet).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 incoming_url fallback_recorded
  desktop_ windows_command_absent` puis `nice -n 10 cargo test -j 3 -p xtask -- --test-threads=3 app_plist_
  dev_bundle_info_plist` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « aperçu : Nyris navigateur par défaut sous macOS et Linux, navigateur de repli ».

### Task 12 : bout en bout, budget, accessibilité, « Mise en place », notices, `features.md`, reports (seule)

**Files :** Modify `crates/nyris-daemon/tests/preview.rs`, `crates/nyris-app/src/preview/{leaf.rs,host_macos.rs,
host_windows.rs}`, la page « Mise en place » de J12b, `THIRD_PARTY_NOTICES.md`, `LICENSES/`, `docs/features.md` ;
Test : `tests/preview.rs`, tests de l'app nommés ci-dessous, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; page « Mise en place » et sa forme de ligne (J12b, R50) ; sonde du moteur de J12a
  (`Engines::probe`).
- Produces :
  - `preview_end_to_end` (démon réel, faux Chrome, connexion `Desktop`) : `read_range` d'un fichier de 9 Mio de
    l'espace ; `preview_open` (racine `inline`) puis `measure` et `channel_send` refusé sans canal (`invalid_argument`) ;
    `export_pdf` vers l'espace ; `convert_to_browser` → `BrowserTab` dans la liste de l'espace ; aucun onglet « Aperçu »
    dans `BrowserTabList`.
  - ligne « Vue d'aperçu » de la page « Mise en place » : macOS → toujours prête ; Windows → version du runtime
    WebView2 lue par `webview2-com` (`GetAvailableCoreWebView2BrowserVersionString`), absente → « Installez le runtime
    WebView2 de Microsoft » ; Linux → moteur Chromium de J12a (`probe`), absent → renvoi à la ligne « Navigateur ».
  - accessibilité (§5.30) : la vue native est lue par le lecteur d'écran (WebKit, WebView2) ; barre des visionneuses au
    clavier (Tab, libellés de chaque bouton, focus visible ambre de J1) ; F6 et Échap rendent le focus.
  - notices (`THIRD_PARTY_NOTICES.md`, textes de licence dans `LICENSES/`) : `mermaid` et chaque paquet de
    `assets/preview/LICENSES.txt` (liste produite par le script, recopiée telle quelle), `epub.js` (BSD-2-Clause),
    `JSZip` (pris sous MIT), `dompurify` (pris sous Apache-2.0) ; `wry`, `webview2-com`, `webview2-com-sys` et le
    chargeur du SDK WebView2 (licence Microsoft) ; `objc2-web-kit` ; Orca (MIT, `aa011193`) : 4 Mio par plage
    (`preview-grant-range-read.ts`), réponses `206` (`media-range-response.ts`), accès par jeton
    (`preview-grant-registry.ts`), 60 s et attente des images de l'export (`html-to-pdf.ts`).
  - `docs/features.md` : lignes de la table « Lignes de docs/features.md » ; reports J14 de la section « Lignes de
    report que J12f écrit ».
- [ ] **Step 1 : tests rouges** :
  - `tests/preview.rs` : `preview_end_to_end`.
  - app : `preview_no_webrtc` (CI macOS : `typeof RTCPeerConnection === "undefined"` dans la page et dans un cadre ; CI
    Windows et moteur « Aperçu » sous `live-engines` : page qui crée une `RTCPeerConnection` vers un serveur STUN du
    test sur `127.0.0.1` en UDP et fait un `fetch` → le serveur du test ne reçoit rien) ; `preview_open_pdf_budget` (CI
    macOS : PDF de 1 Mio, de `acquire` à `didFinishNavigation` ≤ 500 ms, médiane de 5, §5.29 ; dépassement → échec et
    temps au rapport) ; `setup_preview_line` (trois OS : texte et état attendus) ; `preview_a11y_keyboard` (Tab parcourt
    la barre, chaque bouton a un libellé accessible ; F6 rend le focus).
- [ ] **Step 2 :** implémenter ce qui manque ; notices ; `features.md` et reports.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon, contrôle des
  licences de l'app → verts ; série `live-engines` et tests natifs en CI.
- [ ] **Step 4 : commit** « J12f : bout en bout, budget, accessibilité, notices, features.md, reports ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `HOME` et `NYRIS_HOME` de test,
`target/debug/Nyris.app` assemblé par `cargo xtask dev-bundle` : palette, menus et toasts au-dessus d'une vue d'aperçu ;
⌘K, ⌘W et Échap avec le focus dans un PDF ; « Faire de Nyris le navigateur par défaut » (le système demande
confirmation), puis `open http://localhost:3000` (onglet de Nyris) et `open https://example.org` (navigateur de repli) ;
un `.html` ouvert depuis le Finder avec Nyris (aperçu). Windows : palette au-dessus d'une vue (image figée), Ctrl+K et
Ctrl+C dans un PDF. Linux : `xdg-settings get default-web-browser` après le changement, lien `localhost` depuis un
terminal tiers.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Visuels ` ```nyris-visual ` : `blocks::split_fenced`, `PreviewSpec { document_start, channel }`, `PreviewViewer::VISUAL` et `MCP_APP`, cale de canal ; `PreviewEngine::{render, capture_png, console_errors}` pour `nyris visual check` | J12g |
| Panneaux et éditeurs de plugin : `PreviewRoot.plugin_key` (servi par J12h T7), `PreviewViewer::PLUGIN_PANEL`, `ChannelSink`, `devtools` en mode `dev` ; `PreviewEngine::capture_png` pour `nyris plugin shot` | J12h |
| Si J12f fusionne avant J12j : `crates/xtask` existe ; J12j T1 le reprend (ajoute l'aide, `fingerprint.rs`, `check-tcc`) et garde les déclarations `http`, `https`, `public.html` d'`app_plist` (R57 amendé) | J12j T1 |
| Aperçu d'un fichier d'un espace distant (lecture par plages à travers le lien chiffré) | J12m |
| Noyaux Jupyter (exécuter les cellules) ; navigateur par défaut sous Windows (registre, installateur) | J14 (reports écrits en T12) |
| Signature Developer ID : le choix du navigateur par défaut survit aux mises à jour du paquet | J14 (§10 Q1) |

## Self-review

- **Couverture de la spec** : §5.12 hôte par OS → 3 (macOS), 4 (Windows), 5 (Linux, R21) ; 8 vues et 10 min → 3 ;
  empilement Windows (R35) et découpe au défilement → 4 ; clavier → 3, 4 ; schéma à jeton, plages, `206`, `WHOLE_MAX`,
  dossier WebView2 → 2, 3, 4, 5 ; CSP → 2 ; R36 → 3, 4, 5, 12 ; navigation, fenêtres, téléchargements, stockage,
  outils de développement, canal unique → 3, 4, 5. §5.13 routage `route_by_mime` → 6 ; HTML et conversion → 7 ; aperçu
  HTML du diff → 7 ; Mermaid (fichiers et blocs J9d) → 8 ; PDF, audio, vidéo, HEIC → 6 ; EPUB → 8 ; carnets → 9 ;
  export PDF → 10. §5.6 navigateur par défaut (R25) → 11 ; paquet de développement (R57 amendé : créé ou repris) → 11. §5.29 (PDF ≤ 500 ms) →
  12 ; §5.30 → 12 ; §6 Aperçu (`preview_no_network`, `preview_no_webrtc`, `preview_navigation_refused`,
  `preview_token_scoped`, empilement Windows, clavier rendu à Nyris) → 5, 12, 5, 5, 4, 3–4 ; routage MIME → 6 ; §8
  [J12f] → 12. Hors du plan, nommés : visuels, artefacts, MCP Apps et `nyris visual check` (J12g) ; panneaux,
  éditeurs et grammaires de plugin (J12h) ; Windows par défaut, noyaux (J14) ; distant (J12m).
- **Types** : `PreviewOpen`, `PreviewOp`, `PreviewResult`, `PreviewRoot`, `PreviewViewer` (T1) repris en T2–T11, par
  J12g (`VISUAL`, `MCP_APP`) et J12h (`plugin_key`, `PLUGIN_PANEL`) ; `preview_scheme::{Token, resolve, CSP, CSP_EPUB,
  parse_range, headers, mime_of}` (T2) partagés par l'app (T3–T6) et le démon (T5) ; `Root`, `PreviewSpec`,
  `PreviewHost`, `HostPool`, `ChannelSink` (T3) repris en T4–T9 et par J12g, J12h ; `Engines::get_ephemeral` (T5) sur
  `Engines` de J12a ; `PreviewEngine::{open, render, capture_png, console_errors, measure, send}` (T5) repris en T10,
  par J12g et J12h ; `split_fenced` (T8) repris par J12g. `xtask::{dev_bundle, BundleReport, app_plist}` (T11) aux noms et à la forme du plan J12j (repris ou créés, R57 amendé). Cohérence J12a : `spawn::isolated`, `Cdp`, `launch::args`,
  `FORBIDDEN`, `Engines`, R15 (capture bornée), R16 (`newWindow: true`) repris sans changement de forme.
- **Review Focus** : six lignes, chacune avec son test dans la tâche propriétaire (2, 3, 4, 5, 8, 9, 11, 12).
- **Proportion** : signatures, valeurs (CSP, drapeaux, bornes, extensions) et assertions ; aucun corps de fonction ;
  **12 tâches**, nombre de la table du §7.
