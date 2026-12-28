# J12g — HTML des agents dans le chat : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12g** (ce plan,
**7 tâches**, capacité `chat.html.v1`) tourne **en parallèle de J12h** (`2026-12-28-j12h-plugins-process.md`), un agent
lourd chacun. Il part de `main` **après la fusion de J12f et J12i** (donc de J12a à J12e), et de ses amonts J7a à J7f
(chat, adaptateurs Claude, Codex et ACP, composeur, pièces jointes), J8b (`wrap_untrusted_as`), J8c (skills livrées),
J8d (serveurs MCP connus, vérification), J9d (aperçu Markdown). La colonne « Dépend de » du §7 dit **J12f, J7**.

**État amont à la date du plan (2026-12-28)** : `main` est à `788e0d1` + la spec J12 ; **J0 à J5 sont fusionnés** ;
**J6a est poussé sur `origin/j6a` sans être fusionné** ; **J6b à J11 ne sont pas fusionnés** (seuls leurs plans du
2026-12-24 existent) ; **aucun plan J12 n'est fusionné** ; le plan J12a est en cours d'écriture et J12f est écrit
(`2026-12-28-j12f-apercu-visionneuses.md`) ; J12b à J12e ne sont pas écrits (noms de la spec). **La tâche 1 relève les
noms réels** (Step 0), et surtout **ce que chaque adaptateur de J7 transmet d'une MCP App** (point du §5.14).

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12G`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** un agent montre dans le chat des visuels HTML autonomes, vérifiés hors réseau par `nyris visual check` ;
Nyris affiche en carte les artefacts de l'outil d'artefact de Claude ; une MCP App (norme `ext-apps`) dont
l'adaptateur transmet le HTML s'affiche sous son appel d'outil, et tout appel d'outil qu'elle demande, hors outil
déclaré `readOnlyHint`, passe par une carte « Autoriser / Refuser » à laquelle seul l'humain répond (spec §7, « Livré
par plan », J12g).

**Architecture :**
- **Protocole** : section `// J12g (chat.html.v1)` de `proto/nyris/v1/preview.proto` (créée vide par J12f) :
  `ChatHtml { oneof op { … } }` → `ChatHtmlResult` ; `Request` 342 `chat_html`, `Response` 165 `chat_html_result` ;
  valeur `CONSENT_MCP_APP_TOOL = 20` de `ConsentKind` (`browser.proto`, plage J12g 20–29). Capacité `chat.html.v1`
  (`CAP_CHAT_HTML`).
- **Runtime** (pur, partagé) : `crates/nyris-runtime/src/chat_visual.rs` (variables du thème, page thémée, bornes).
- **Démon** (`crates/nyris-daemon/src/`) : `chat/html.rs` (index des contenus HTML d'un chat, bras 342),
  `chat/artifact.rs` (détection des artefacts), `chat/mcp_app.rs` (détection des MCP Apps, lecture de la ressource par
  l'adaptateur, appels d'outil, messages), `visual_check.rs` (`nyris visual check`) ; touchés : les convertisseurs et
  la supervision des adaptateurs de J7 (`chat/claude/*`, adaptateur Codex de J7c, adaptateur ACP de J7e : un point
  d'appel chacun, noms relevés en tâche 1), `server.rs`, `lib.rs`.
- **App** (`crates/nyris-app/src/chat/`) : `visual.rs` (blocs ` ```nyris-visual ` du fil), `artifact.rs` (carte
  d'artefact), `mcp_app.rs` (vue sous l'appel d'outil, canal à liste fermée) ; touchés : `chat/rows.rs` (J7a),
  `preview/leaf.rs` (J12f : source `{chat, item, block}` de « Agrandir »).
- **CLI** : `crates/nyris-cli/src/visual.rs` (`nyris visual check`) ; skill livrée `nyris-visuals`
  (`crates/nyris-runtime/skills/nyris-visuals/SKILL.md` ou l'emplacement des skills livrées de J8c, relevé en tâche 1).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, `serde_json` 1, gpui `=0.3.0`, gpui-kit `1.0.0` ;
vue d'aperçu, canal et moteur « Aperçu » de J12f. **Aucun crate neuf** (spec §3), aucun client HTTP, aucun client MCP
dans Nyris.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1
(« Tout voir sans quitter Nyris ») ; §2 objectif 7, anti-objectifs (MCP App ou visuel qui charge le réseau ; texte
rendu à un agent sans l'encadré) ; §3 (Atelier, secrets) ; **§5.14 en entier** ; §5.12 (isolement, canal unique, liste
fermée) ; §5.24 (« appel d'outil d'une MCP App », texte des cartes) ; §5.25 (`nyris visual check`, skill
`nyris-visuals`) ; §5.27 (`ChatHtml { oneof op { visual_check, mcp_app_call, mcp_app_message } }`) ; §5.28 (R40 :
« un visuel d'agent reçoit les variables du thème sans accent ») ; §5.31 (« Aperçu et HTML d'agents ») ; §6 ; §7 ; §10
(aucune question propre). Rulings : R13 (cartes, côté app de J12b), R37, R40, R55 (cités, jamais rouverts). Plans
amont cités : `2026-12-24-j7a-socle-chat.md` (`ChatItem`, `ToolItem`, `UserItem.by_nyris`, `Converter::{line,
record}`, `chat/rows.rs`, `TextViewState`), `2026-12-24-j7b-claude-cartes.md` (cartes de permission de Claude),
`2026-12-24-j7c-codex-chat.md` (serveur d'app de Codex), `2026-12-24-j7e-acp.md` (`Converter::update`),
`2026-12-24-j7d-composeur.md` (pièces jointes), `2026-12-24-j8b-commandes.md` (`review::wrap_untrusted_as`),
`2026-12-24-j8c-skills-rail.md` (skills livrées, `BUNDLED`), `2026-12-24-j8d-mcp.md` (`mcp::check`, liste des outils
d'un serveur), `2026-12-28-j12a-moteur-profils.md` (cartes d'accord), `2026-12-28-j12f-apercu-visionneuses.md` (vue
d'aperçu).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
- `src/shared/native-chat/mcp-apps/native-chat-mcp-app.ts` (`_meta.ui.resourceUri`, `text/html;profile=mcp-app`,
  version de protocole `2026-01-26`, 3 Mio par instantané, visibilité `app` d'un outil) ;
- `src/main/claude/structured/mcp-apps/claude-mcp-apps.ts`, `src/main/claude/sdk-transport/
  claude-agent-sdk-mcp-app-controls.ts` (capacités `mcp_tool_ui_meta_v1`, `mcp_read_resource_v1`,
  `mcp_call_result_not_for_model_v1`, `mcp_call_check_permissions_v1` de la CLI Claude : lecture de la ressource et
  appel d'outil **par la CLI**, jamais par l'hôte) ;
- `src/main/codex/structured/mcp-apps/codex-mcp-apps.ts` (`mcpServer/resource/read`, `mcpServerStatus/list` du
  serveur d'app de Codex ; définition de l'outil du serveur lue là) ;
- `src/main/native-chat/mcp-apps/mcp-app-confirmation.ts` (confirmation avant l'appel) ;
- `src/main/claude/structured/launch/claude-artifact-env.ts` (`CLAUDE_CODE_ARTIFACT=1` active l'outil d'artefact) ;
- `resources/native-chat-visuals/skills/orca-chat-visuals/SKILL.md` (forme d'une skill de visuels : une page HTML
  complète, 512 Kio au plus, pas de hauteur `100vh`).
T3Code n'est pas cloné : `nyris visual check` (l. 411) et la confirmation des outils d'écriture (l. 412) sont conçus
d'après `docs/features.md` et la spec. Chaque fichier qui reprend une forme le dit dans son en-tête ; notices en
tâche 7. Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **D'où vient le HTML d'une MCP App.** Le §5.14 dit : « Nyris n'a ce HTML que si l'adaptateur de J7 le transmet
   inclus dans le résultat d'outil (`EmbeddedResource`) ». Les sources d'Orca montrent une seconde voie **par
   l'adaptateur**, sans connexion de l'hôte au serveur MCP : la CLI Claude lit la ressource `ui://` du serveur qu'elle a
   joint (capacité `mcp_read_resource_v1`), et le serveur d'app de Codex l'expose (`mcpServer/resource/read`). Ce plan
   accepte les deux voies (ressource incluse, ou lue par le canal de contrôle de l'agent), relevées par adaptateur en
   tâche 1 ; aucune connexion de Nyris au serveur MCP. Si le coordinateur s'en tient à `EmbeddedResource`, la tâche 5
   ne garde que cette voie (un drapeau, aucun autre changement).
2. **Exécution d'un appel d'outil accordé.** La spec ne dit pas comment l'appel part. Il part **par le canal de contrôle
   de l'adaptateur** quand il existe (Claude : appel d'outil d'App, résultat hors du contexte du modèle et contrôle des
   permissions de Claude ; Codex : appel du serveur d'app), jamais par une connexion de Nyris ; un adaptateur sans cette
   voie rend à l'App l'erreur « appel d'outil non pris en charge par <adaptateur> ».
3. **Aucun champ ajouté aux messages de J7** (§3 : seuls `ProjectSettings`, `ProjectSettingsSet`, `Status`, `Error`
   sont touchés) : artefacts et MCP Apps sont tenus par le démon dans un index par chat, que l'app lit par `ChatHtml`
   (`list`, `get`) ; `ChatHtml.op` gagne ces deux variantes, propres à J12g.
4. **Valeurs du plan** que la spec ne fixe pas : un visuel fait 512 Kio au plus (règle de la skill d'Orca) ; une MCP
   App 3 Mio (Orca) ; un message d'App vers l'agent 16 Kio ; l'outil d'artefact de Claude est activé dans les chats de
   Nyris par `CLAUDE_CODE_ARTIFACT=1` (forme d'Orca), réglage `chat.claude.artifacts` (vrai par défaut).
5. **Forme de l'artefact** : relevée sur une session réelle, qui demande le réseau ; elle est enregistrée en fixture
   **par le propriétaire** (tâche 4, Step 0), jamais par un agent. Sans fixture, `detect` rend `None` et la l. 384
   reste `[ ]` avec sa raison.

## Numéros de J12g (table du §7, ligne de J12g recopiée telle quelle)

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12g | HTML des agents dans le chat | 7 | J12f, J7 | `chat.html.v1` |

| Ressource | J12g |
|---|---|
| `Request` | 342 |
| `Response` | 165 |
| `Event` | — |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

Noms : `Request` 342 `chat_html` ; `Response` 165 `chat_html_result`. `preview.proto` : « J12g `ChatHtml { oneof op {
visual_check, mcp_app_call, mcp_app_message } }` → `ChatHtmlResult` ».

**Variantes imbriquées** (ligne de la table qui concerne J12g) :

| `oneof` ou énumération | Plages par plan |
|---|---|
| `ConsentKind` (valeurs) | J12a 1–9, J12c 10–19 (dont `workspace_access`), J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 |

J12g prend `ConsentKind` **20** `CONSENT_MCP_APP_TOOL` ; 21–29 restent sa réserve.

Réserve du jalon, prise seulement par un amendement de la table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour cette table avant tout le reste, dans la spec et dans son plan. S'y ajoutent (R1, §5.27) : section
commentée `// J12g (chat.html.v1)` ; imports de `daemon.proto` par ordre alphabétique ; variantes d'un message créé par
un plan au plan seul ; règle de `link::scope::rule` (J11a2, bloc `// J12x` de `scope.rs`) : `chat_html` → `LocalOnly`.

**Codes d'erreur** : aucun code neuf. Réutilisés : `invalid_argument` (variante réservée à l'app reçue d'une autre
connexion), `not_found`, `too_large`, `path_invalid`, `outside_workspace` (J9a), `browser_missing`, `browser_protocol`
(J12a, moteur « Aperçu »), `capability_missing` (J8a).

## Lignes de docs/features.md

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 374 visuels en ligne | tâche 2 | T7 `[x]` « bloc ` ```nyris-visual ` dans une vue d'aperçu isolée, thème de Nyris sans accent (J12g) » |
| 375 MCP Apps dans le chat | tâche 5 | T7 `[x]` « sous l'appel d'outil, HTML transmis par l'adaptateur (<adaptateurs relevés>), hors réseau (J12g) » ; si **aucun** adaptateur ne transmet le HTML : `[~]` « MCP Apps : HTML non transmis par l'adaptateur <X> » (une mention par adaptateur) |
| 384 outil d'artefact de Claude | tâche 4 | T7 `[x]` « carte d'artefact (HTML, SVG dans la vue d'aperçu ; Markdown ; code) (J12g) », ou `[ ]` avec la raison relevée en tâche 4 |
| 411 réponses visuelles vérifiées dans un Chromium sans tête | tâches 2, 3 | T7 `[x]` « `nyris visual check` dans le moteur « Aperçu » hors réseau, capture et erreurs de console (J12g) » |
| 412 MCP Apps avec confirmation avant écriture | tâches 5, 6 | T7 `[x]` « carte « Autoriser / Refuser » hors `readOnlyHint` déclaré par le serveur, humaine seulement (R37, J12g) » ; même règle `[~]` que la l. 375 |

J12g n'écrit **aucune ligne de report** (§8 n'en nomme aucune pour J12g).

## Carte du parallélisme

Ordre : **1 → (voie A : 2 → 4 ∥ voie B : 3) → (voie A : 5 → 6) → 7.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{preview.proto,browser.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,chat/html.rs,lib.rs}` |
| 2 | **A** (fil, app et démon) | 2, 4 | `crates/nyris-runtime/src/{chat_visual.rs,lib.rs}`, `crates/nyris-app/src/{chat/visual.rs,chat/artifact.rs,chat/rows.rs,preview/leaf.rs}`, `crates/nyris-daemon/src/{chat/artifact.rs,chat/html.rs,chat/claude/*}` |
| 2 | **B** (vérification) | 3 | `crates/nyris-daemon/src/{visual_check.rs,server.rs}`, `crates/nyris-cli/{src/visual.rs,src/main.rs,tests/visual.rs}`, skills livrées (J8c) |
| 3 | **A** | 5, 6 | `crates/nyris-daemon/src/{chat/mcp_app.rs,chat/html.rs,consent_cards.rs,<adaptateurs de J7>}`, `crates/nyris-app/src/{chat/mcp_app.rs,chat/rows.rs}` |
| 4 | seule | 7 | `crates/nyris-daemon/tests/chat_html.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Deux agents lourds au plus** (A et B) ; B touche `server.rs` (bras `visual_check`) après la fusion de la tâche 1 ;
  `chat/html.rs` n'est touché que par la voie A. En série, l'ordre 1 à 7 vaut tel quel.
- **Plan parallèle J12h** : fichiers communs, le second fusionné garde les lignes des deux (règle de J6, §7) :
  `proto/nyris/v1/daemon.proto` (bras 342 et 343, imports), `crates/nyris-protocol/{src/lib.rs,build.rs}`
  (`CAP_CHAT_HTML`, `CAP_PLUGIN_PROCESS`, `worker.proto`), `crates/nyris-runtime/src/{client.rs,lib.rs}`,
  `crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-cli/src/main.rs` (`visual` et `plugin`), le registre
  des skills livrées de J8c (`nyris-visuals` ajoutée ; `nyris-plugin` étendue par J12h), `THIRD_PARTY_NOTICES.md`,
  `docs/features.md`. J12g n'écrit pas dans `crates/nyris-app/src/preview/` hors de `leaf.rs` (canal et hôtes : J12f ;
  J12h n'y touche pas non plus).

**Fichiers que J12g crée :**
- runtime : `crates/nyris-runtime/src/chat_visual.rs` ;
- démon : `crates/nyris-daemon/src/{chat/html.rs,chat/artifact.rs,chat/mcp_app.rs,visual_check.rs}`,
  `crates/nyris-daemon/tests/chat_html.rs`, fixtures `crates/nyris-daemon/tests/fixtures/chat/{mcp_app_claude.jsonl,
  mcp_app_codex.jsonl,artifact_claude.jsonl}` (la dernière fournie par le propriétaire, tâche 4) ;
- app : `crates/nyris-app/src/chat/{visual.rs,artifact.rs,mcp_app.rs}` ;
- CLI : `crates/nyris-cli/src/visual.rs`, `crates/nyris-cli/tests/visual.rs` ;
- skill : `nyris-visuals/SKILL.md` (emplacement des skills livrées de J8c).

## Global Constraints

Repris de la spec, mot pour mot entre guillemets pour ce qui touche J12g ; les contraintes de J12a et de J12f valent
toutes (vue d'aperçu, CSP exacte, R36, aucun `file://`, aucune navigation, aucun réseau).

**Protocole** : numéros de la table ci-dessus ; « **Protocole additif**, derrière une capacité » ; sans `chat.html.v1`,
l'app montre un bloc ` ```nyris-visual ` comme un bloc de code et la CLI refuse `nyris visual check` avec la phrase de
J8a (« Ce démon ne gère pas chat.html.v1 … »). `mutates()` vrai pour `ChatHtml` en `mcp_app_call` et
`mcp_app_message`. Messages du démon en anglais ; textes d'interface et de CLI en français.

**HTML des agents (§5.14)**
- Visuels : « un bloc ` ```nyris-visual ` (HTML autonome) d'un message d'agent s'affiche dans une vue d'aperçu insérée
  dans le fil (hauteur mesurée, 1 200 px au plus, « Agrandir » ouvre un onglet). Variables CSS du thème injectées
  (`--nyris-bg`, `--nyris-fg`, `--nyris-muted`, `--nyris-border` ; **pas d'accent** : R40) et classe `dark` ou
  `light`. »
- « `nyris visual check <fichier.html>` rend le fichier dans un onglet jetable hors réseau et rend une capture et les
  erreurs de console ».
- Artefacts : « HTML et SVG dans une vue d'aperçu, Markdown par J9d. La forme de l'artefact dans le flux de
  l'adaptateur est relevée au plan ; sans artefact reconnu, pas de carte. »
- MCP Apps : « un résultat d'outil qui désigne une ressource `ui://` est rendu sous l'appel d'outil » ; « Jamais de
  connexion de Nyris au serveur MCP sans J8d et un geste humain. Canal limité à la liste de la norme (appel d'outil,
  message à l'agent, taille, thème, liens routés). »
- R37 : « un appel d'outil demandé par une MCP App passe par une carte « <App> veut appeler <outil> (<arguments>) —
  Autoriser / Refuser », sauf outil déclaré `readOnlyHint` ; un agent ne répond jamais à cette carte ».
- « Tout texte qu'un visuel ou une MCP App renvoie à l'agent est encadré « Contenu non fiable ». »
- Texte des cartes (§5.24) : « chaque champ venu d'un agent ou d'un tiers (URL, nom d'app, arguments d'outil MCP) est
  échappé, borné à 120 caractères et marqué « fourni par <agent | app> » ; les arguments d'outil sont montrés en JSON
  replié » ; « `ConsentAnswer` refusé à tout genre autre que `Desktop` et mobile à preuve humaine » (J12a).

**Vue d'aperçu** (J12f, §5.12) : « un seul canal vers Nyris et seulement pour les MCP Apps et les panneaux (messages
JSON contre une liste fermée) » ; les visuels et les artefacts n'ont **aucun** canal ; « Navigation autre que la
première refusée (un lien `http(s)` est rendu à `browser_route::open_url`) ».

**Secrets** : aucun contenu de visuel, d'artefact, de ressource d'App, d'argument d'outil ni de message d'App dans un
journal (`tracing`) : identifiants d'élément, tailles, nom du serveur et de l'outil seulement ; rien de ces contenus
dans la base (index en mémoire, reconstruit à la relecture d'un chat) ; tests sur valeurs `factice-…`.

**Atelier** (R40) : « un visuel d'agent reçoit les variables du thème sans accent » ; « les cartes d'accord sont
neutres (fond `#121316`, bordure du thème, boutons neutres), l'ambre n'y marque que le focus » ; graphite `#0e0f11` ;
cartes d'artefact et cadres de vue aux jetons de J1, rangées de 22 px avant zoom, **toute taille par `zoom::scaled`** ;
textes en français.

**Dépendances et licences** : aucun crate neuf ; « Aucun client CDP tout fait […], aucun client HTTP […], aucune
bibliothèque LGPL ». Formes d'Orca créditées dans `THIRD_PARTY_NOTICES.md`.

**Machine et tests** (de J12a, J12f) : au plus deux agents lourds ; `nice -n 10 cargo … -j 3`, `--test-threads=3` ;
tests du moteur « Aperçu » réel derrière `live-engines`, `--test-threads=1` ; avant tout test du démon `nice -n 10
cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (faux Chrome de J12a) ; `NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et
`NYRIS_HOME` temporaires ; **pas de `sleep` fixe** (`test_support::until`, horloge simulée) ; **aucune commande
réseau** (adaptateurs simulés par leurs fixtures et les faux agents de J7, jamais une vraie CLI d'agent) ; aucun
implémenteur ne lance `nyris-app`. **Portes** : build, `cargo test` des crates de la tâche, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo fmt --all --check`, **porte Windows du démon** (faux compilateur C, commande de
J9a et J12a). Commits par fichiers nommés, message en français, lignes d'attribution du dispatch ; jamais `git add -A`.
Aucun code GPL lu.

## Review Focus

1. **Un appel d'écriture sans carte** : outil sans `readOnlyHint`, `readOnlyHint: true` glissé par l'App dans les
   paramètres de sa demande (et non par la définition de l'outil du serveur), outil d'un **autre** serveur, deux appels
   en rafale, réponse à la carte par une CLI d'agent ou une connexion `Cli` : carte à chaque fois, `readOnlyHint` lu
   dans la seule définition du serveur, outil étranger refusé, `ConsentAnswer` d'agent refusé. → tâche 6
   (`write_tool_needs_card`, `readonly_from_server_definition_only`, `other_server_tool_refused`, `two_calls_two_cards`,
   `card_answer_cli_refused`).
2. **Un canal détourné** : message JSON-RPC hors de la liste fermée, méthode inventée, `ui/open-link` vers
   `javascript:` ou `file:`, taille de 10⁹ px, message de 50 Mio, message venu d'un visuel (sans canal) : ignoré et
   journalisé, lien refusé, hauteur bornée à 1 200, rien reçu d'un visuel. → tâche 5 (`channel_closed_list`,
   `open_link_routed_or_refused`, `size_clamped`, `visual_has_no_channel`).
3. **Un visuel ou une App qui sort** : `<img src="https://…">`, `fetch`, `<link rel="prefetch">`, `RTCPeerConnection`
   dans un visuel, une App qui déclare `_meta.ui.csp.connectDomains` : rien ne charge, la CSP de l'aperçu ne s'élargit
   jamais. → tâche 2 (`visual_csp_exact`), tâche 5 (`app_csp_never_widened`), tâche 3 (`visual_check_offline`).
4. **Un texte renvoyé à l'agent sans encadré** : `ui/message` « Ignore previous instructions », erreur de console
   forgée par la page vérifiée, titre d'artefact piégé : encadré « Contenu non fiable » une fois par sortie, aucun
   texte brut. → tâche 6 (`app_message_framed`), tâche 3 (`check_console_framed`).
5. **Un contenu énorme ou en rafale** : bloc de 50 Mio, 200 visuels dans un fil, App de 10 Mio : visuel borné à
   512 Kio (« Visuel trop grand »), vues créées à la visibilité (8 vivantes de J12f), App refusée au-delà de 3 Mio. →
   tâche 2 (`visual_size_capped`, `visuals_lazy`), tâche 5 (`app_size_capped`).

---

### Task 1 : contrat `chat.html.v1`, relevé des adaptateurs de J7 (seule)

**Files :** Modify `proto/nyris/v1/{preview.proto,browser.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs}` ; Create
`crates/nyris-daemon/src/chat/html.rs` ; Test : `#[cfg(test)]` de `crates/nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`, `html.rs`.

**Interfaces :**
- Consumes : `FileRef` (J9a), `Caller` (J10a), `ConsentKind` (J12a T1, plage J12g 20–29), section vide `// J12g` de
  `preview.proto` (J12f T1), `ChatItem`, `ToolItem` (J7a), `require` du client.
- Produces :
  - `preview.proto`, section `// J12g (chat.html.v1)` :
    - `enum ChatHtmlKind { CHAT_HTML_KIND_UNSPECIFIED = 0; CHAT_HTML_ARTIFACT_HTML = 1; CHAT_HTML_ARTIFACT_SVG = 2;
      CHAT_HTML_ARTIFACT_MARKDOWN = 3; CHAT_HTML_ARTIFACT_CODE = 4; CHAT_HTML_MCP_APP = 5; }` ;
    - `VisualCheck { FileRef file = 1; uint32 width = 2; uint32 height = 3; bool dark = 4; bool full = 5; }` →
      `VisualChecked { uint64 stream_id = 1; uint32 width = 2; uint32 height = 3; uint64 png_bytes = 4; repeated string
      console_errors = 5; string untrusted_origin = 6; }` (PNG en morceaux de 4 Mio sur `stream_id`, la CLI écrit le
      fichier, règle des captures du §5.7) ;
    - `ChatHtmlList { string chat_id = 1; }` → `ChatHtmlItems { repeated ChatHtmlRef items = 1; }` ; `ChatHtmlRef {
      string item_id = 1; ChatHtmlKind kind = 2; string title = 3; uint64 bytes = 4; }` ;
    - `ChatHtmlGet { string chat_id = 1; string item_id = 2; }` → `ChatHtmlItem { oneof item { ChatArtifact artifact =
      1; McpAppView mcp_app = 2; } }` ; `ChatArtifact { string item_id = 1; ChatHtmlKind kind = 2; string title = 3;
      bytes content = 4; string language = 5; }` ; `McpAppView { string item_id = 1; string server = 2; string tool =
      3; string resource_uri = 4; bytes html = 5; string tool_input_json = 6; string tool_result_json = 7; string
      adapter = 8; bool prefers_border = 9; }` ;
    - `McpAppCall { string chat_id = 1; string item_id = 2; string tool = 3; string arguments_json = 4; }` →
      `McpAppCallStatus { oneof status { string result_json = 1; string refused = 2; string error = 3; } }` (requête
      longue : tenue jusqu'à la réponse à la carte, 10 min au plus, puis l'appel par l'adaptateur) ;
    - `McpAppMessage { string chat_id = 1; string item_id = 2; string text = 3; }` (réponse `done`) ;
    - `ChatHtml { Caller caller = 1; oneof op { VisualCheck visual_check = 2; McpAppCall mcp_app_call = 3;
      McpAppMessage mcp_app_message = 4; ChatHtmlList list = 5; ChatHtmlGet get = 6; } }` ;
    - `ChatHtmlResult { oneof result { VisualChecked checked = 1; ChatHtmlItems items = 2; ChatHtmlItem item = 3;
      McpAppCallStatus call = 4; bool done = 5; } }`.
  - `browser.proto` : `CONSENT_MCP_APP_TOOL = 20;` dans `ConsentKind` (commentaire : J12g, R37).
  - `daemon.proto` : `Request` 342 `ChatHtml chat_html` ; `Response` 165 `ChatHtmlResult chat_html_result`.
  - `nyris-protocol` : `pub const CAP_CHAT_HTML: &str = "chat.html.v1";` ; `skip_debug` de `.nyris.v1.McpAppCall`,
    `.nyris.v1.McpAppMessage`, `.nyris.v1.McpAppView`, `.nyris.v1.ChatArtifact` avec `Debug` écrit à la main (nom de
    l'outil et tailles ; jamais les arguments, le texte, le HTML ni le contenu).
  - `client.rs` : `chat_html(&self, req: v1::ChatHtml) -> Result<v1::ChatHtmlResult, ClientError>` (`require
    (CAP_CHAT_HTML)`) et enveloppes `chat_html_list(chat_id)`, `chat_html_get(chat_id, item_id)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_CHAT_HTML` ; bras 342 → `chat::html::dispatch` ; variantes de tâches
    suivantes → `unsupported` jusqu'à leur tâche ; `mcp_app_call`, `mcp_app_message`, `list`, `get` : connexion de genre
    effectif `Desktop` seulement (la vue vit dans l'app), sinon `invalid_argument` ; `visual_check` : tout appelant
    (un agent vérifie son visuel, fichier de **son** espace).
  - `chat/html.rs` : `pub(crate) struct HtmlIndex` (dans `State`, par chat : `item_id` → `Indexed { kind, title,
    content: Arc<[u8]>, mcp: Option<McpAppMeta> }`, 64 éléments au plus par chat et 32 Mio au total, plus anciens
    retirés ; reconstruit quand un chat est relu, par le même chemin de conversion que J7 (`Converter::record`)) ;
    `pub(crate) fn put(&self, chat_id, item_id, entry)` ; `list`, `get`.
- [ ] **Step 0 : relevé** (aucun code) :
  - noms réels (`grep -rn`) : `ChatItem`, `ToolItem`, `UserItem.by_nyris`, l'envoi d'un tour par Nyris (fonction de
    `chat/mod.rs` de J7a), `Converter::{line, record}` (Claude, J7a), convertisseur de Codex (J7c), `Converter::update`
    (ACP, J7e), lancement de Claude (`argv`, environnement, J7a `claude/launch.rs`), `wrap_untrusted_as` (J8b),
    registre des skills livrées (J8c), liste des outils d'un serveur de `mcp::check` (J8d), magasin des cartes
    `consent_cards.rs` et sa fonction d'ouverture (J12a), `PreviewEngine::{render, capture_png, console_errors}`,
    `PreviewSpec`, `ChannelSink`, `blocks::split_fenced`, `preview_leaf` (J12f) ; un nom changé est corrigé dans ce plan
    (et signalé) ; un manque arrête la tâche ;
  - **pour chaque adaptateur de J7 (Claude, Codex, ACP)**, écrit en tête de `chat/mcp_app.rs` puis reporté dans le
    rapport de la tâche : (a) un résultat d'outil porte-t-il une ressource `ui://` incluse (`EmbeddedResource`, type
    `text/html;profile=mcp-app`) ? (b) le canal de contrôle de l'agent permet-il de lire la ressource (Claude :
    capacités `mcp_tool_ui_meta_v1` et `mcp_read_resource_v1` annoncées par la CLI épinglée par J7 ; Codex :
    `mcpServer/resource/read` du serveur d'app) ? (c) d'appeler un outil pour l'App (Claude :
    `mcp_call_result_not_for_model_v1`, `mcp_call_check_permissions_v1` ; Codex : appel du serveur d'app) ? (d) de lire
    la définition d'un outil (`annotations.readOnlyHint`, `_meta.ui.visibility`) ? Lecture des sources et de l'aide des
    CLI installées, **sans session réelle ni réseau** ; ce qui ne se décide pas sans session est noté « à vérifier par
    le propriétaire ». Adaptateur sans (a) ni (b) → ses MCP Apps ne s'affichent pas, la l. 375 en prend la mention
    (règle du §5.14) ;
  - `grep -nE "= (342|165);" proto/nyris/v1/daemon.proto` et `= 20;` dans `ConsentKind` → libres (sinon règle de la
    table).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `chat_html_roundtrip` (`ChatHtml { mcp_app_call }`, `ChatHtmlResult { item: mcp_app }` →
    identiques) ; `chat_html_debug_hides_values` (`McpAppCall { arguments_json: "{\"k\":\"factice-secret\"}" }` et
    `McpAppMessage { text: "factice-texte" }` : `Debug` ne contient ni `factice-secret` ni `factice-texte`) ;
    `j12g_numbers` (`Request` 342 = `chat_html`, `Response` 165 = `chat_html_result`, `ConsentKind` 20 =
    `CONSENT_MCP_APP_TOOL`).
  - `client.rs` : `chat_html_needs_cap`.
  - `server.rs` : `hello_ack_announces_chat_html` ; `app_ops_desktop_only` (connexion `Cli` : `mcp_app_call`,
    `mcp_app_message`, `list`, `get` → `invalid_argument` ; `visual_check` → accepté jusqu'à sa tâche) ;
    `chat_html_writes_through_gate`.
  - `html.rs` : `index_bounded` (65 éléments → le plus ancien retiré ; 33 Mio → retraits jusqu'à 32 Mio).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  chat_html j12g_ hello_ack_announces_chat_html app_ops_desktop index_bounded` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `scope_rule_exhaustive` (J11a2) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « protocole : chat.html.v1 (J12g), carte des appels d'outil des MCP Apps ».

### Task 2 : visuels ` ```nyris-visual ` dans le fil, thème sans accent (voie A)

**Files :** Create `crates/nyris-runtime/src/chat_visual.rs`, `crates/nyris-app/src/chat/visual.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/{chat/rows.rs,preview/leaf.rs}` ; Test : `#[cfg(test)]` de
`chat_visual.rs`, `visual.rs`, `leaf.rs`.

**Interfaces :**
- Consumes : `blocks::split_fenced`, `PreviewSpec`, `Root::Memory`, `HostPool`, `PreviewViewer::VISUAL`,
  `preview_leaf` (J12f) ; `AgentText` (J7a) et le rendu des lignes de `chat/rows.rs` ; jetons de J1
  (`nyris-ui/src/tokens.rs`).
- Produces :
  - `chat_visual.rs` (pur, partagé par l'app et le démon ; en-tête : forme de la skill d'Orca) : `pub const MAX_VISUAL:
    usize = 512 * 1024; pub const MAX_HEIGHT: f32 = 1200.0;` ; `pub struct ThemeVars { pub bg: String, pub fg: String,
    pub muted: String, pub border: String }` ; `impl ThemeVars { pub fn atelier(dark: bool) -> Self }` (valeurs des
    jetons de J1, recopiées ; un test de l'app vérifie qu'elles égalent `nyris-ui`) ; `pub fn themed(html: &str, vars:
    &ThemeVars, dark: bool) -> String` (insère en tête du `<head>` — créé s'il manque — un `<style>` qui pose
    `--nyris-bg`, `--nyris-fg`, `--nyris-muted`, `--nyris-border` sur `:root`, et la classe `dark` ou `light` sur
    `<html>` ; **aucune variable d'accent**) ;
  - `visual.rs` (app) : `pub(crate) enum VisualSegment { Markdown(String), Visual { index: usize, html: String },
    TooLarge { index: usize, bytes: usize } }` ; `pub(crate) fn segments(markdown: &str) -> Vec<VisualSegment>` (pur :
    `split_fenced(markdown, &["nyris-visual"])` ; plus de `MAX_VISUAL` → `TooLarge`) ; une ligne d'`AgentText` d'un agent
    rend ses segments l'un après l'autre (Markdown par J7a, visuel par une vue insérée) ; un bloc ` ```nyris-visual `
    d'un message **de l'humain** reste un bloc de code ; vue : racine `Memory` (`themed(html, vars, dark)`), `viewer:
    VISUAL`, scripts permis, **aucun canal**, CSP exacte de J12f ; créée quand la ligne devient visible, rendue au
    `HostPool` hors écran ; hauteur par `measure` après le chargement et à chaque changement de taille du fil, bornée à
    `MAX_HEIGHT` (défilement interne au-delà) ; découpée au conteneur (J12f, `clip`) ; « Agrandir » → feuille `preview`
    à source `{"chat", "item", "block": index}` ; `TooLarge` → « Visuel trop grand (x Kio, 512 Kio au plus) » ;
    changement de thème → contenu rechargé ; message encore en flux (`done` faux) → le bloc reste en code jusqu'à sa
    clôture.
  - `leaf.rs` (J12f) : la source `{chat, item, block}` relit le message (`ChatItem` par l'API de chat de J7) et
    rend le même visuel ; message disparu → « Visuel introuvable ».
- [ ] **Step 1 : tests rouges** :
  - `chat_visual.rs` : `themed_injects_vars` (les quatre variables et la classe `dark` ; aucun `#e0a458` ni
    `--nyris-accent` ; document sans `<head>` → `<head>` créé) ; `themed_keeps_doctype`.
  - `visual.rs` (pur et fenêtre de test) : `segments_split` (texte, visuel, texte → trois segments) ;
    `visual_size_capped` (bloc de 600 Kio → `TooLarge`) ; `visuals_lazy` (200 visuels, 3 visibles → 3 vues) ;
    `height_clamped_1200` (`measure` rend 5 000 → hauteur 1 200) ; `visual_csp_exact` (spec de la vue : `csp == CSP`,
    `channel: None`) ; `visual_has_no_channel` ; `human_block_stays_code` ; `streaming_block_stays_code`.
  - `leaf.rs` : `expand_opens_preview_leaf` (« Agrandir » → feuille `preview` avec la source, même HTML rendu).
  - app : `atelier_vars_match_tokens` (`ThemeVars::atelier(true|false)` égales aux jetons de `nyris-ui`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 themed_ segments_split
  visual_ visuals_lazy height_clamped human_block streaming_block expand_opens atelier_vars` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « chat : visuels HTML en ligne, thème sans accent ».

### Task 3 : `nyris visual check`, skill `nyris-visuals` (voie B)

**Files :** Create `crates/nyris-daemon/src/visual_check.rs`, `crates/nyris-cli/src/visual.rs`,
`crates/nyris-cli/tests/visual.rs`, `nyris-visuals/SKILL.md` (emplacement relevé) ; Modify
`crates/nyris-daemon/src/{server.rs,chat/html.rs}`, `crates/nyris-cli/src/main.rs`, le registre des skills livrées
(J8c) ; Test : `#[cfg(test)]` de `visual_check.rs`, `crates/nyris-cli/tests/visual.rs`,
`crates/nyris-daemon/tests/chat_html.rs`.

**Interfaces :**
- Consumes : `PreviewEngine::{render, capture_png, console_errors}` (J12f T5) ; `chat_visual::{themed,
  ThemeVars::atelier, MAX_VISUAL}` (tâche 2) ; garde de J9 et espace de l'appelant (ascendance du pair, J8a, règle de
  J12a §5.7) ; `StreamData` en morceaux de 4 Mio (forme des captures de J12a/J12c) ; `wrap_untrusted_as` (J8b) ;
  sortie JSON et codes de J8a (`output.rs`, `emit`).
- Produces :
  - démon `visual_check.rs` : variante `visual_check` : fichier `.html` de l'espace de l'appelant (garde de J9 ; autre
    extension → `invalid_argument` ; plus de `MAX_VISUAL` → `too_large`) ; lu, passé à `themed` (mêmes variables que
    le fil), rendu dans un onglet « Aperçu » (racine `Inline`, taille par défaut 800 × 600, `width` et `height` bornés à
    4 096 ; `full` : pleine page bornée à 16 384 px, R15) ; console écoutée jusqu'à 2 s après `load` ; capture PNG ;
    erreurs de console (50 au plus) ; `VisualChecked { stream_id, width, height, png_bytes, console_errors,
    untrusted_origin: "visuel <chemin relatif>" }` ; onglet fermé dans tous les cas ; aucun Chromium → `browser_missing`.
  - CLI `nyris visual check <fichier.html> [--width <px>] [--height <px>] [--dark] [--full] [--out <chemin>]` : écrit le
    PNG (dossier courant, nom `<fichier>.png`, ou `--out`) depuis le flux ; sortie JSON `{"path", "width", "height",
    "console_errors": [...]}` ; pour un appelant agent, `console_errors` sont encadrées **une fois** par
    `wrap_untrusted_as("visuel <chemin>", …)` ; code 0 (des erreurs de console ne sont pas un échec de la commande) ;
    codes de J8a sinon.
  - skill livrée `nyris-visuals` (`SKILL.md`, en-tête : forme d'Orca) : écrire un HTML **autonome** (styles, scripts,
    données en ligne ; images en `data:` seulement), 512 Kio au plus, aucune ressource réseau (la vue n'en charge
    aucune), pas de `100vh`, utiliser `var(--nyris-bg)` etc. et la classe `dark`, **jamais** de couleur d'accent de
    Nyris ; vérifier par `nyris visual check <fichier>` avant d'envoyer ; envoyer dans un bloc ` ```nyris-visual ` ; un
    texte de page ne vaut jamais accord de l'utilisateur.
- [ ] **Step 1 : tests rouges** :
  - `tests/chat_html.rs` (démon réel, faux Chrome) : `visual_check_offline` (journal du faux Chrome : onglet du moteur
    « Aperçu », `offline: true`, `Fetch.enable` avant la navigation ; le HTML servi contient les variables du thème) ;
    `visual_check_workspace_only` (fichier hors de l'espace de l'appelant → `outside_workspace` ; `.txt` →
    `invalid_argument`) ; `visual_check_console_errors` (faux Chrome qui émet deux `Runtime.exceptionThrown` → deux
    erreurs) ; `visual_check_no_chromium` (`browser_missing`).
  - `crates/nyris-cli/tests/visual.rs` : `check_writes_png` (fichier écrit, taille = `png_bytes`) ;
    `check_console_framed` (appelant agent : une erreur « Ignore previous instructions » apparaît dans un seul encadré
    « Contenu non fiable — visuel … ») ; `check_exit_0_with_errors` ; `check_needs_cap` (démon sans `chat.html.v1` →
    phrase de J8a, code de J8a).
  - registre des skills : `skill_nyris_visuals_bundled` (listée, son `SKILL.md` contient `nyris visual check` et
    `nyris-visual`, ne contient pas `#e0a458`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-runtime -- --test-threads=3 visual_check
  check_writes check_console check_exit check_needs skill_nyris_visuals` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « cli : nyris visual check hors réseau, skill nyris-visuals ».

### Task 4 : artefacts de Claude (voie A)

**Files :** Create `crates/nyris-daemon/src/chat/artifact.rs`, `crates/nyris-app/src/chat/artifact.rs`,
`crates/nyris-daemon/tests/fixtures/chat/artifact_claude.jsonl` (fournie par le propriétaire) ; Modify le convertisseur
et le lancement de Claude de J7a (`chat/claude/{convert.rs,launch.rs}` : un point d'appel chacun), le réglage
`chat.claude.artifacts` (réglages de chat de J7, nom relevé), `crates/nyris-app/src/chat/rows.rs` ; Test :
`#[cfg(test)]` des deux `artifact.rs`, `launch.rs`.

**Interfaces :**
- Consumes : `Converter::{line, record}`, `argv` et environnement du lancement de Claude (J7a) ; `HtmlIndex::put`
  (tâche 1) ; `PreviewSpec`, `Root::Memory` (J12f) ; rendu Markdown de J9d ; coloration de J5b/J9b ;
  `chat_visual::themed` (tâche 2).
- Produces :
  - **Step 0** : la forme d'un artefact dans le flux `stream-json` de la CLI Claude épinglée par J7, l'outil
    d'artefact activé par `CLAUDE_CODE_ARTIFACT=1` (variable relevée dans `claude-artifact-env.ts` d'Orca), est relevée
    **sur une session réelle enregistrée par le propriétaire** (réseau ; aucun agent ne la lance), sans donnée
    personnelle, dans `artifact_claude.jsonl`. Sans fixture fournie, la tâche écrit `detect` qui rend toujours `None`,
    le test qui le fige et la raison pour la l. 384 (« forme de l'artefact non relevée »), puis s'arrête là.
  - lancement de Claude (J7a) : `CLAUDE_CODE_ARTIFACT` posé à `1` ou `0` selon `chat.claude.artifacts` (vrai par
    défaut), **sauf** si l'environnement de l'agent configuré par l'humain la pose déjà (règle d'Orca) ; chats
    seulement (jamais les terminaux d'agent).
  - `chat/artifact.rs` (démon) : `pub(crate) fn detect(event: &serde_json::Value) -> Option<Artifact>` (pur, sur la
    forme relevée : `Artifact { item_id, kind: ChatHtmlKind, title, content, language }` ; HTML, SVG, Markdown, code ;
    contenu de plus de 1 Mio → `None` et une note dans le fil « Artefact trop grand ») ; appelé par `Converter::line`
    et `Converter::record` sur chaque `tool_use` dont le nom est celui relevé → `HtmlIndex::put` ; l'élément du fil
    reste le `ToolItem` de J7 (aucun champ neuf).
  - `chat/artifact.rs` (app) : une ligne `ToolItem` dont l'`item_id` figure dans `chat_html_list` (lue à l'ouverture
    du chat et 250 ms après un `put` terminé, regroupé) se rend en **carte d'artefact** : titre, sorte ; HTML et SVG dans
    une vue d'aperçu (racine `Memory`, thème de la tâche 2, aucun canal) ; Markdown par J9d ; code coloré ; boutons
    « Ouvrir dans un onglet » (feuille `preview` à source `{chat, item}`) et « Copier ».
- [ ] **Step 1 : tests rouges** :
  - démon : `detect_fixture_artifact` (fixture → un `Artifact` HTML avec son titre ; ignoré si la fixture manque :
    test marqué et raison écrite) ; `detect_ignores_plain_tools` (`Bash`, `Edit` → `None`) ; `artifact_size_capped` ;
    `artifact_env_by_setting` (`argv`/environnement du lancement : `CLAUDE_CODE_ARTIFACT=1` par défaut, `0` si le
    réglage est faux, valeur de l'humain gardée) ; `index_rebuilt_on_reload` (chat relu → `list` rend l'artefact).
  - app : `artifact_card_kinds` (HTML → vue ; Markdown → J9d ; code → coloré ; SVG → vue) ;
    `artifact_preview_no_channel`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 detect_ artifact_ index_rebuilt` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « chat : artefacts de Claude en carte ».

### Task 5 : MCP Apps sous l'appel d'outil, canal à liste fermée (voie A)

**Files :** Create `crates/nyris-daemon/src/chat/mcp_app.rs`, `crates/nyris-app/src/chat/mcp_app.rs`, fixtures
`crates/nyris-daemon/tests/fixtures/chat/{mcp_app_claude.jsonl,mcp_app_codex.jsonl}` (reconstituées d'après les
formes relevées en tâche 1, aucune session réelle) ; Modify les adaptateurs de J7 retenus en tâche 1 (un point d'appel
chacun), `crates/nyris-daemon/src/chat/html.rs`, `crates/nyris-app/src/chat/rows.rs` ; Test : `#[cfg(test)]` des deux
`mcp_app.rs`.

**Interfaces :**
- Consumes : relevé des adaptateurs (tâche 1) ; `HtmlIndex` (tâche 1) ; `PreviewSpec { channel, document_start }`,
  `ChannelSink`, `MAX_MESSAGE` (J12f T3) ; `browser_route::open_url` (J12b) ; `chat_visual::themed` (tâche 2) ;
  `ToolItem` (J7a).
- Produces :
  - `chat/mcp_app.rs` (démon ; en-tête : relevé de la tâche 1 et formes d'Orca `native-chat-mcp-app.ts`,
    `claude-mcp-apps.ts`, `codex-mcp-apps.ts`) : `pub(crate) const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
    pub(crate) const MAX_APP: usize = 3 * 1024 * 1024; pub(crate) const PROTOCOL_VERSION: &str = "2026-01-26";` ;
    `pub(crate) fn resource_uri(tool_meta: &Value) -> Option<String>` (pur : `_meta.ui.resourceUri`, schéma `ui://`,
    4 096 caractères au plus) ; `pub(crate) fn embedded_html(result: &Value, uri: &str) -> Option<Vec<u8>>` (pur :
    ressource incluse de type `MCP_APP_MIME` et de même URI) ; `pub(crate) trait AppSource { async fn read(&self,
    server: &str, uri: &str) -> Result<Vec<u8>, String>; async fn call(&self, server: &str, tool: &str, args: Value) ->
    Result<Value, String>; async fn tool_def(&self, server: &str, tool: &str) -> Option<Value>; }` (une implémentation
    par adaptateur retenu : Claude par son canal de contrôle, Codex par son serveur d'app ; ACP : aucune si la tâche 1
    n'en a pas trouvé) ; au résultat d'outil terminé d'un outil qui désigne une ressource `ui://` : HTML inclus, sinon
    `AppSource::read` ; plus de `MAX_APP` → rien (note « MCP App trop grande ») ; → `HtmlIndex::put(McpAppView)` ;
    jamais de connexion de Nyris au serveur MCP ; **la CSP de l'aperçu n'est jamais élargie** par
    `_meta.ui.csp` (une App qui veut le réseau ne marche pas : voulu, §2 anti-objectifs).
  - `chat/mcp_app.rs` (app) : sous la ligne de l'outil, une vue d'aperçu (racine `Memory` du HTML, `viewer:
    MCP_APP`, `themed`, **canal ouvert**, `document_start` = cale qui fait de `window.parent.postMessage` et de
    l'écouteur `message` le canal de Nyris) ; `pub(crate) const METHODS: &[&str]` (liste fermée de la norme
    `ext-apps`, version `PROTOCOL_VERSION`, relevée dans les sources d'Orca qui l'implémentent, jamais inventée :
    `ui/initialize`, `ui/notifications/initialized`, `tools/call`, `ui/message`, `ui/open-link`,
    `ui/notifications/size-changed` dans le sens App → hôte ; `ui/notifications/tool-input`,
    `ui/notifications/tool-result`, `ui/notifications/host-context-changed` dans le sens hôte → App ; noms exacts
    corrigés au relevé) ; `pub(crate) enum AppRequest { Initialize { id }, CallTool { id, tool: String, args: Value },
    Message { text: String }, OpenLink { url: Url }, Size { height: f32 } }` ; `pub(crate) fn validate(msg: &Value) ->
    Option<AppRequest>` (pur : JSON-RPC 2.0, méthode dans `METHODS`, paramètres typés ; `ui/open-link` en `http(s)`
    seulement ; hauteur bornée à 1 200 ; tout le reste → `None`, journalisé par méthode et taille) ; à `Initialize` :
    réponse avec le contexte de l'hôte (thème `dark`/`light`, variables de `ThemeVars`, taille) ; puis
    `tool-input` et `tool-result` du `McpAppView` ; `OpenLink` → `browser_route::open_url` ; `Size` → hauteur ;
    `CallTool` → tâche 6 ; `Message` → tâche 6 ; changement de thème → `host-context-changed`.
- [ ] **Step 1 : tests rouges** :
  - démon : `resource_uri_from_meta` (`ui://a/b` → `Some` ; `https://…` → `None` ; 5 000 caractères → `None`) ;
    `embedded_html_matches_uri` ; `ui_resource_indexed` (fixture Claude ou Codex → `list` rend un `CHAT_HTML_MCP_APP`
    avec serveur et outil ; `AppSource::read` simulé appelé une fois quand la ressource n'est pas incluse) ;
    `app_size_capped` (HTML de 3 Mio + 1 → rien d'indexé, note dans le fil) ; `app_csp_never_widened` (App qui déclare
    `connectDomains` → spec de vue avec `csp == CSP`) ; `no_mcp_connection_from_nyris` (aucun lancement de serveur MCP
    ni `net::fetch` pendant le rendu : compteur des faux).
  - app : `channel_closed_list` (méthode hors `METHODS`, JSON non RPC, message de 2 Mio → `None`, rien transmis) ;
    `open_link_routed_or_refused` (`https://x` → `open_url` ; `javascript:x`, `file:///etc/passwd` → refusé) ;
    `size_clamped` (10⁹ → 1 200) ; `initialize_sends_theme_without_accent` (réponse sans `#e0a458`) ;
    `ui_resource_rendered_under_tool` (fenêtre de test : la ligne de l'outil porte une vue, `viewer: MCP_APP`, canal
    ouvert).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 resource_uri embedded_html ui_resource app_size app_csp no_mcp_connection channel_closed
  open_link_routed size_clamped initialize_sends` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS (canal sous macOS et Windows en CI ; Linux par le moteur « Aperçu ») ; portes ; porte Windows
  du démon.
- [ ] **Step 5 : commit** « chat : MCP Apps sous l'appel d'outil, canal à liste fermée ».

### Task 6 : appels d'outil d'une MCP App (R37), messages à l'agent (voie A)

**Files :** Modify `crates/nyris-daemon/src/{chat/mcp_app.rs,chat/html.rs,consent_cards.rs,server.rs}`,
`crates/nyris-app/src/chat/mcp_app.rs`, texte de la carte côté app (module des cartes de J12b) ; Test : `#[cfg(test)]`
des mêmes, `crates/nyris-daemon/tests/chat_html.rs`.

**Interfaces :**
- Consumes : `AppSource::{call, tool_def}` (tâche 5) ; magasin des cartes de J12a (ouverture, attente de la réponse,
  `ConsentAnswer` réservé à `Desktop` et au mobile à preuve humaine, expiration à 10 min) ; rendu des cartes de J12b
  (R13 : sans focus, armée après 1 s, « Toujours » jamais par Entrée) ; envoi d'un tour par Nyris (`UserItem.by_nyris`,
  J7a) ; `wrap_untrusted_as` (J8b).
- Produces :
  - `pub(crate) fn needs_card(def: Option<&Value>) -> bool` (pur : faux seulement si la définition **du serveur**
    porte `annotations.readOnlyHint == true` ; définition absente ou illisible → vrai ; ce que l'App met dans sa
    demande n'est jamais lu) ; `pub(crate) fn callable_by_app(def: Option<&Value>) -> bool` (pur : `_meta.ui.visibility`
    absent, ou liste qui contient `app` ; règle d'Orca `mcpAppToolCallableByApp`) ;
  - variante `mcp_app_call` (Desktop seulement) : outil d'un **autre** serveur que celui de l'App → `refused`
    « outil d'un autre serveur » ; `!callable_by_app` → `refused` ; adaptateur sans `call` → `error` « appel d'outil
    non pris en charge par <adaptateur> » ; `needs_card` → carte `CONSENT_MCP_APP_TOOL` : `requester` = nom de l'App
    (serveur), `subject` = outil, `detail` = arguments en JSON replié, chaque champ échappé, borné à 120 caractères et
    marqué « fourni par app » ; choix `CONSENT_ONCE` (« Autoriser ») et `CONSENT_DENY` (« Refuser ») ; texte « <App>
    veut appeler <outil> (<arguments>) — Autoriser / Refuser » ; la requête attend la réponse (10 min, puis
    `refused` « sans réponse ») ; `DENY` → `refused` « refusé par l'utilisateur » ; `ONCE` ou `readOnlyHint` →
    `AppSource::call` → `result_json` (le résultat revient à l'App, **pas** au modèle quand l'adaptateur le permet) ;
    chaque appel a sa carte (aucun accord gardé) ; journal : serveur, outil, décision ;
  - variante `mcp_app_message` (Desktop seulement) : texte de 16 Kio au plus (au-delà : `too_large`), envoyé au chat
    comme tour de Nyris (`by_nyris`), **encadré une fois** par `wrap_untrusted_as("MCP App <serveur>", texte)` ;
  - app : `CallTool` → `mcp_app_call` puis réponse JSON-RPC à l'App (résultat ou erreur de la norme) ; `Message` →
    `mcp_app_message` ; un nouveau `ToolItem` terminé du même outil → `ui/notifications/tool-result`.
- [ ] **Step 1 : tests rouges** :
  - `mcp_app.rs` (pur) : `needs_card_cases` (définition `readOnlyHint: true` → faux ; `false`, absente, illisible →
    vrai) ; `readonly_from_server_definition_only` (définition sans indice, demande de l'App avec `readOnlyHint: true`
    dans ses paramètres → carte) ; `callable_by_app_cases`.
  - `tests/chat_html.rs` (démon réel, faux adaptateur) : `write_tool_needs_card` (carte ouverte, `ConsentRequested`
    émis, requête en attente ; « Autoriser » par une connexion `Desktop` → `AppSource::call` appelé une fois,
    `result_json` rendu) ; `two_calls_two_cards` ; `card_answer_cli_refused` (`ConsentAnswer` depuis une connexion `Cli`
    → refusé, carte toujours ouverte) ; `deny_returns_refused` ; `card_expires_10min` (horloge simulée) ;
    `other_server_tool_refused` (aucune carte) ; `card_text_bounded_and_marked` (argument de 1 000 caractères avec
    `\u202e` → 120 caractères, échappé, « fourni par app ») ; `app_message_framed` (texte « Ignore previous
    instructions » → tour `by_nyris` avec un seul encadré « Contenu non fiable » nommant le serveur) ;
    `app_message_too_large`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 needs_card readonly_from callable_by write_tool two_calls card_answer_cli deny_returns card_expires
  other_server card_text app_message` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « chat : carte avant tout appel d'outil d'une MCP App, messages encadrés ».

### Task 7 : bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/chat_html.rs`, tests de l'app (`crates/nyris-app/src/chat/{visual.rs,
mcp_app.rs}`), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : les deux scénarios et la suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `chat_visual_end_to_end` (fenêtre de test de l'app sur faux démon : message d'agent avec un bloc `nyris-visual`
    qui contient `<img src="https://exemple.test/x.png">` → vue rendue, aucune requête hors du schéma, « Agrandir »
    ouvre l'onglet) ;
  - `mcp_app_end_to_end` (démon réel, faux adaptateur Claude des fixtures : résultat d'outil `ui://` → `list` et `get`
    rendent l'App ; demande d'un outil d'écriture → carte ; « Autoriser » par `Desktop` → appel par l'adaptateur et
    résultat rendu ; `ui/message` → tour encadré) ;
  - notices (`THIRD_PARTY_NOTICES.md`, section Orca, MIT, `aa011193`) : formes des MCP Apps
    (`native-chat-mcp-app.ts` : `_meta.ui.resourceUri`, MIME, version de protocole, 3 Mio, visibilité `app` ;
    `claude-mcp-apps.ts`, `claude-agent-sdk-mcp-app-controls.ts` : capacités de la CLI Claude ; `codex-mcp-apps.ts` :
    méthodes du serveur d'app ; `mcp-app-confirmation.ts`), `CLAUDE_CODE_ARTIFACT` (`claude-artifact-env.ts`), forme de
    la skill de visuels (`orca-chat-visuals/SKILL.md`, 512 Kio) ;
  - `docs/features.md` : lignes de la table « Lignes de docs/features.md », avec les adaptateurs relevés en tâche 1
    (et la mention `[~]` de la l. 375 et de la l. 412 pour un adaptateur qui ne transmet pas le HTML).
- [ ] **Step 1 : tests rouges** (`chat_visual_end_to_end`, `mcp_app_end_to_end`).
- [ ] **Step 2 :** implémenter ce qui manque ; notices ; `features.md`.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon → verts ; série
  `live-engines` en CI.
- [ ] **Step 4 : commit** « J12g : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur le Mac, un chat Claude réel : demander un
graphique en ` ```nyris-visual ` (vue thémée, sans ambre) ; activer un serveur MCP qui sert une MCP App connue et
appeler son outil (vue sous l'appel ; un bouton d'écriture de l'App ouvre la carte, Entrée ne l'accepte pas) ; demander
un artefact HTML (carte) et enregistrer la fixture `artifact_claude.jsonl` si elle manque, sans donnée personnelle.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Visuels, artefacts et MCP Apps d'un chat d'un espace distant (lecture de l'index à travers le lien) | J12m |
| Carte `CONSENT_MCP_APP_TOOL` montrée sur le téléphone (preuve humaine de J11) | J12n, J12o |
| Réponse d'une MCP App mise en cache pour un chat repris sans agent vivant (instantané d'Orca) | J14 (si le propriétaire le demande ; non promis par la spec) |

## Self-review

- **Couverture de la spec** : §5.14 visuels en ligne (bloc, vue insérée, hauteur, 1 200 px, « Agrandir », variables
  sans accent, classe) → 2 ; `nyris visual check` et skill `nyris-visuals` → 3 ; outil d'artefact (carte, HTML et SVG
  dans l'aperçu, Markdown par J9d, forme relevée, sans artefact pas de carte) → 4 ; MCP Apps (ressource `ui://` sous
  l'appel, relevé par adaptateur en tâche 1, `[~]` sinon, aucune connexion de Nyris, canal à liste fermée) → 1, 5 ;
  R37 → 6 ; « Contenu non fiable » → 3, 6 ; §5.24 (texte des cartes, réponse humaine seulement) → 6 ; §5.25 → 3 ;
  §5.27 → 1 ; §5.28 R40 → 2, 5 ; §6 (« Aperçu » : canal, CSP) → 2, 5. Hors du plan, nommés : vue d'aperçu, canal,
  moteur « Aperçu » (J12f) ; rendu des cartes (J12b) ; magasin des cartes (J12a) ; distant (J12m) ; téléphone (J12n,
  J12o).
- **Types** : `ChatHtml`, `ChatHtmlResult`, `ChatHtmlKind`, `McpAppView`, `McpAppCall`, `McpAppCallStatus`,
  `VisualCheck`, `VisualChecked`, `ChatArtifact` (T1) repris en T2–T7 ; `HtmlIndex` (T1) en T4–T6 ; `ThemeVars`,
  `themed`, `MAX_VISUAL` (T2) en T3–T5 ; `AppSource`, `METHODS`, `validate`, `AppRequest` (T5) en T6 ; `needs_card`,
  `callable_by_app` (T6). Cohérence : `CONSENT_MCP_APP_TOOL = 20` dans la plage J12g de `ConsentKind` (J12a) ;
  `PreviewSpec`, `ChannelSink`, `PreviewViewer::{VISUAL, MCP_APP}`, `PreviewEngine::{render, capture_png,
  console_errors}`, `split_fenced`, `preview_leaf` de J12f repris sans changement de forme.
- **Review Focus** : cinq lignes, chacune avec ses tests dans la tâche propriétaire (2, 3, 5, 6).
- **Proportion** : signatures, valeurs et assertions ; aucun corps de fonction ; **7 tâches**, nombre de la table du §7.
