# J12f — HTML des agents dans le chat : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12f (7 tâches) part de **J12e fusionné**, en parallèle de J12h. Table des numéros, règles du
coordinateur et portées : `2026-12-24-j12a-moteur-profils.md`.

**Goal :** un agent montre dans le chat des visuels HTML autonomes vérifiés hors réseau, Nyris affiche les artefacts de
Claude et les interfaces MCP Apps sous les appels d'outil, et un appel d'outil d'écriture demandé par une interface
passe par une carte que seul l'humain accepte.

**Architecture :**
- **Protocole** : capacité `chat.html.v1` (`CAP_CHAT_HTML`) ; section `// J12f` de `chat.proto` (`ChatVisual`,
  `McpAppView`, `McpAppCall`, `McpAppConfirm`, `McpAppMessage`, `VisualCheck`) ; champs ajoutés aux messages de J7
  (`ChatItem`, `ToolItem`) dans la dizaine 250–259.
- **Démon** : `crates/nyris-daemon/src/chat/{mcp_app.rs,artifact.rs}`, `crates/nyris-daemon/src/visual_check.rs` ;
  touche les adaptateurs de J7 (`chat/claude/*` : artefacts et résultats d'outil `ui://`), `approval_cards.rs`.
- **App** : `crates/nyris-app/src/chat/{visual.rs,mcp_app.rs,artifact.rs}` ; touche `chat/rows.rs` (J7a),
  `approval_cards.rs` (texte de la carte `mcp_app_tool`), `preview/host*.rs` (canal, J12e).
- **CLI** : `crates/nyris-cli/src/visual.rs` (`nyris visual check`) ; skill livrée `nyris-visuals`.

**Tech Stack :** Rust, `serde_json`, vue d'aperçu de J12e. Aucun crate neuf.

**Spec :** §5.11 en entier ; §5.9 (isolement, canal) ; §5.21 (« appel d'outil d'une MCP App ») ; §5.22 (`visual check`,
skill) ; §5.26 (variables CSS) ; §6 (App : visuel rendu, image `https:` non chargée ; MCP App → carte) ; §7 « J12f » ;
§8 l. 374, 375, 384, 411, 412.

**Sources :** T3 Code n'est pas lu (pas de clone fourni) : les règles viennent de la spec. Norme MCP `ext-apps` : sa
version publiée, lue au Step 0 de la tâche 5 (texte de la norme, pas de code). Orca : aucun fichier repris.

**Écart avec la spec §7 :** aucun. Précisions :
- Un bloc ` ```nyris-visual ` est rendu par l'app à la lecture du message (aucun message de protocole) ; `ChatVisual`
  porte les **artefacts** reconnus dans le flux de l'adaptateur.
- Nyris ne contacte jamais le serveur MCP : un appel d'outil demandé par une interface, une fois accordé, est transmis
  **à l'agent** comme une demande encadrée « Contenu non fiable (MCP App <nom>) » ; l'agent l'exécute par son client
  MCP ; le résultat d'outil suivant du même nom revient à l'interface.

## Bloc de numéros (table de J12a)

`Request` 442–447, `Response` 210–212, `Event` 86 ; champs ajoutés aux messages de J0 à J11 : 250–259 ; messages neufs
de `chat.proto` : section `// J12f`, champs 1–19.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 442–444 | `mcp_app_call`, `mcp_app_message`, `visual_check` ; 445–447 réserve | `SCOPE_LOCAL_ONLY` |
| `Response` 210–211 | `mcp_app_call_status`, `visual_checked` ; 212 réserve | — |
| `Event` 86 | réserve | — |
| `ChatItem.kind` | `ChatVisual visual = 250;` | — |
| `ToolItem` | `McpAppView mcp_app = 250;` | — |

`mcp_app_call` et `mcp_app_message` : connexion `Desktop` effective seulement (la vue d'aperçu vit dans l'app) ;
`visual_check` : tout appelant (un agent vérifie son visuel). `mutates()` : `mcp_app_call`, `mcp_app_message`.

## Global Constraints

Celles de J12a valent toutes, plus :
- Visuels : « vue d'aperçu insérée dans le fil (hauteur mesurée, 1 200 px au plus, « Agrandir » ouvre un onglet) » ;
  Nyris injecte `--nyris-bg`, `--nyris-fg`, `--nyris-accent` … et la classe `dark` ou `light` ; « Aucun réseau (§5.9 :
  images en `data:` seulement) ».
- MCP Apps : « Canal limité à la liste de la norme : demande d'appel d'outil, message à l'agent, taille, thème, liens
  (routés par Nyris) » ; messages JSON validés contre cette liste fermée, tout le reste ignoré et journalisé.
- « un appel d'outil demandé par l'interface d'une MCP App passe par une carte de confirmation « <App> veut appeler
  <outil> (<arguments>) — Autoriser / Refuser » sauf si l'outil se déclare en lecture seule (`readOnlyHint`) ; un agent
  ne répond jamais à cette carte ». Carte au gabarit de J12b T14 (`kind` `mcp_app_tool`, `choices = [ONCE, DENY]`).
- « Tout texte qu'un visuel ou une MCP App renvoie à l'agent est encadré « Contenu non fiable ». »
- Artefacts : « La forme exacte de l'artefact dans le flux ACP de l'adaptateur est relevée au plan sur la version en
  usage ; sans artefact reconnu, la carte n'apparaît pas. »

## Review Focus

1. **Appel d'écriture sans carte** : outil sans `readOnlyHint`, `readOnlyHint` posé par l'interface elle-même (et non
   par la déclaration de l'outil du serveur), deux appels en rafale, réponse à la carte par une CLI : carte à chaque
   fois, `readOnlyHint` lu dans la déclaration de l'outil seulement. → tâche 6 (`write_tool_needs_card`,
   `readonly_from_tool_declaration_only`).
2. **Canal détourné** : message hors liste, `tools/call` vers un outil d'un autre serveur, lien `javascript:`, taille
   de 10⁹ px : ignoré, outil d'un autre serveur refusé, lien routé ou refusé, hauteur bornée à 1 200. → tâche 5
   (`channel_closed_list`, `size_clamped`).
3. **Visuel qui sort** : `<img src=https://…>`, `fetch`, `<link rel=prefetch>` dans un visuel : rien ne charge. → tâche 2
   (`visual_https_image_blocked`).
4. **Texte renvoyé à l'agent sans encadré** : `ui/message` avec « Ignore previous instructions », erreur de console de
   `visual check` forgée : encadré unique. → tâche 5 (`app_message_framed`), tâche 3 (`check_console_framed`).
5. **Visuel énorme** : bloc de 50 Mio, 200 visuels dans un fil : borné (1 Mio par visuel, vues créées à la visibilité,
   8 vivantes de J12e). → tâche 2 (`visual_size_capped`, `visuals_lazy`).

---

### Task 1 : contrat `chat.html.v1` (seule)

**Files :** Modify `proto/nyris/v1/{chat.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `ChatItem`, `ToolItem` (J7a), `FileRef` (J9a), `ApprovalCard` (J12a).
- Produces (section `// J12f` de `chat.proto`) :
  - `ChatVisual { string id = 1; string kind = 2 /* html|svg|markdown|code */; bytes content = 3; string title = 4;
    string language = 5; }` (`content` ≤ 1 Mio) ;
  - `McpAppView { string server = 1; string resource_uri = 2; bytes html = 3; string tool = 4; string result_json = 5;
    }` (`html` ≤ 2 Mio, lu par l'agent et rendu par l'adaptateur) ;
  - `McpAppCall { string chat_id = 1; string tool_item_id = 2; string tool = 3; string arguments_json = 4; }` ;
    `McpAppConfirm { string card_id = 1; string tool = 2; string arguments_json = 3; }` ; `McpAppCallStatus { oneof
    status { McpAppConfirm confirm = 1; string forwarded = 2; string refused = 3; } }` ;
  - `McpAppMessage { string chat_id = 1; string tool_item_id = 2; string text = 3; }` ;
  - `VisualCheck { FileRef file = 1; uint32 width = 2; uint32 height = 3; bool dark = 4; Caller caller = 5; }` ;
    `VisualChecked { string capture_id = 1; uint32 width = 2; uint32 height = 3; repeated string console_errors = 4; }`
    ;
  - champs `ChatItem.kind` `ChatVisual visual = 250;` et `ToolItem.mcp_app = 250;` ; `CAP_CHAT_HTML = "chat.html.v1"` ;
    méthodes du client ; bras `unsupported` jusqu'à leur tâche.
- [ ] **Step 0 :** 442–447, 210–212, 86, `= 250` dans `ChatItem` et `ToolItem` libres.
- [ ] **Step 1 : tests rouges** : `chat_html_roundtrip` ; `j12f_scopes` ; `chat_html_needs_cap`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  chat_html j12f_` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; clippy, clippy Windows. **Step 5 :** commit « protocole :
  chat.html.v1 ».

### Task 2 : visuels ` ```nyris-visual ` dans le fil, thème, hauteur

**Files :** Create `crates/nyris-app/src/chat/visual.rs` ; Modify `crates/nyris-app/src/chat/rows.rs` (rendu des
blocs de code du message), `crates/nyris-app/src/preview/host.rs` (hauteur mesurée) ; Test : `#[cfg(test)]` de
`visual.rs`.

**Interfaces :**
- Consumes : `PreviewHost`, `Root::Memory`, `csp(scripts: true)` (J12e), jetons de thème de J1.
- Produces : `pub(crate) const MAX_VISUAL: usize = 1 << 20;` ; `pub(crate) fn themed(html: &str, theme: &Theme) ->
  String` (pur : insère en tête de `<head>` un `<style>` qui pose `--nyris-bg`, `--nyris-fg`, `--nyris-muted`,
  `--nyris-accent`, `--nyris-border`, `--nyris-font`, `--nyris-mono` depuis les jetons, et la classe `dark`/`light` sur
  `<html>`) ; bloc d'un message d'agent de langue `nyris-visual` → vue d'aperçu insérée (créée quand la ligne devient
  visible, détruite hors écran par le `HostPool`), hauteur mesurée (titre de document posé par un script de mesure
  fixe injecté, aucun canal), 1 200 px au plus, « Agrandir » → onglet `preview` du même contenu ; au-delà de 1 Mio :
  « Visuel trop grand (x Mio) » à la place ; changement de thème → contenu rechargé.
- [ ] **Step 1 : tests rouges** : `themed_injects_vars` ; `visual_size_capped` ; `visuals_lazy` (200 visuels, 3
  visibles → 3 vues) ; `height_clamped_1200` ; `visual_https_image_blocked` (CSP : `img-src 'self' data: blob:`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 themed_injects visual_ visuals_lazy
  height_clamped` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « chat : visuels HTML en ligne ».

### Task 3 : `nyris visual check` et skill `nyris-visuals`

**Files :** Create `crates/nyris-daemon/src/visual_check.rs`, `crates/nyris-cli/src/visual.rs`,
`crates/nyris-runtime/skills/nyris-visuals/SKILL.md` ; Modify `crates/nyris-cli/src/main.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-runtime/src/bundled_skills.rs` (J8c : `BUNDLED`) ; Test :
`#[cfg(test)]` de `visual_check.rs`, `crates/nyris-cli/tests/visual.rs`.

**Interfaces :**
- Consumes : `PreviewEngine::open` (J12e T5), magasin de captures (J12a T10), `files::guard`, `frame_page_text`.
- Produces :
  - démon : bras `visual_check` (fichier de l'espace de l'appelant ; ouvert dans le moteur « Aperçu » à la taille
    donnée (défaut 800 × 600) avec le thème ; console écoutée 2 s après `load` ; capture PNG pleine page bornée
    à 16 384 px ; erreurs de console et exceptions, 50 au plus) ;
  - CLI `nyris visual check <fichier.html> [--width] [--height] [--dark] [--out]` : PNG écrit, `{"path", "width",
    "height", "console_errors": [...]}` ; erreurs de console encadrées pour un agent ; sortie 1 s'il y a des erreurs ;
  - skill `nyris-visuals` : le bloc ` ```nyris-visual `, HTML autonome, variables CSS, images en `data:` seulement,
    aucun réseau, `nyris visual check` avant d'envoyer, 1 Mio au plus.
- [ ] **Step 1 : tests rouges** : `visual_check_offline` (faux Chrome du moteur « Aperçu ») ; `check_console_framed` ;
  `check_exit_1_on_errors` ; `skill_bundled_listed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p
  nyris-runtime -- --test-threads=3 visual_check check_console check_exit skill_bundled` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « cli : nyris visual check, skill
  nyris-visuals ».

### Task 4 : artefacts de Claude

**Files :** Create `crates/nyris-daemon/src/chat/artifact.rs`, `crates/nyris-app/src/chat/artifact.rs`,
`crates/nyris-daemon/tests/fixtures/chat/artifact.jsonl` ; Modify l'adaptateur Claude de J7a (`chat/claude/*` : un
point d'appel) ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : flux de l'adaptateur Claude de J7 (version en usage).
- Produces :
  - **Step 0** : relever la forme de l'artefact dans le flux de l'adaptateur sur la version épinglée par J7 (sortie
    réelle d'une session de test qui demande un artefact, enregistrée en fixture, sans donnée personnelle). Aucune
    forme reconnaissable → `detect` rend toujours `None`, la tâche se limite à ce constat écrit dans `features.md`
    (l. 384 `[ ]` avec la raison) et au test qui le fige ;
  - `artifact.rs` (démon) : `pub(crate) fn detect(event: &serde_json::Value) -> Option<v1::ChatVisual>` (pur, sur la
    forme relevée : HTML, SVG, Markdown, code ; 1 Mio au plus) → `ChatItem.visual` ;
  - app `artifact.rs` : carte d'artefact (titre, type) ; HTML et SVG dans une vue d'aperçu (thème de la tâche 2) ;
    Markdown par J9d ; code coloré ; « Ouvrir dans un onglet », « Copier ».
- [ ] **Step 1 : tests rouges** : `detect_fixture_artifact` ; `detect_ignores_plain_text` ; `artifact_card_kinds`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 detect_ artifact_card`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « chat : artefacts de Claude ».

### Task 5 : MCP Apps — ressource `ui://`, canal de la norme

**Files :** Create `crates/nyris-daemon/src/chat/mcp_app.rs`, `crates/nyris-app/src/chat/mcp_app.rs` ; Modify
`crates/nyris-app/src/preview/{host_macos.rs,host_windows.rs,linux.rs}` (canal : `WKScriptMessageHandler` `nyris`,
`with_ipc_handler`, `Runtime.addBinding`), l'adaptateur Claude de J7a ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `PreviewSpec { channel: true }` (J12e), `ToolItem` (J7a), `links::open_link` (J12b), `wrap_untrusted_as`.
- Produces :
  - **Step 0** : lire la norme `ext-apps` publiée et écrire en constantes la liste fermée de ses méthodes pour : demande
    d'appel d'outil, message à l'agent, changement de taille, ouverture de lien, initialisation et notification du
    thème et du résultat d'outil (`pub(crate) const METHODS: &[&str]` avec la version de la norme en commentaire) ;
  - démon `mcp_app.rs` : un résultat d'outil qui désigne une ressource `ui://` et dont l'agent a lu le HTML →
    `ToolItem.mcp_app` (2 Mio au plus ; sinon rien) ; bras `mcp_app_message` : texte (16 Kio au plus) envoyé au chat
    comme tour de l'interface, encadré `wrap_untrusted_as("MCP App <serveur>", …)` ;
  - app `mcp_app.rs` : vue d'aperçu sous l'appel d'outil (contenu en mémoire, thème de la tâche 2, canal ouvert) ;
    `pub(crate) fn validate(msg: &serde_json::Value) -> Option<AppRequest>` (pur : JSON-RPC 2.0, méthode dans
    `METHODS`, paramètres typés ; outil demandé appartenant au **même serveur** que la ressource ; lien `http(s)`
    seulement ; hauteur bornée 1 200 px) ; demande d'appel → `McpAppCall` (tâche 6) ; message → `McpAppMessage` ;
    lien → `open_link` ; thème et résultat d'outil poussés à la vue.
- [ ] **Step 1 : tests rouges** : `channel_closed_list` ; `other_server_tool_refused` ; `size_clamped` ;
  `app_message_framed` ; `ui_resource_rendered_under_tool`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 channel_closed
  other_server size_clamped app_message ui_resource` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS (canal sous macOS et Windows en CI). **Step 5 :** commit « chat :
  MCP Apps sous les appels d'outil ».

### Task 6 : confirmation des appels d'outil d'écriture

**Files :** Modify `crates/nyris-daemon/src/{chat/mcp_app.rs,approval_cards.rs,server.rs}`,
`crates/nyris-app/src/{approval_cards.rs,chat/mcp_app.rs}` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `ApprovalCards::{open, on_answer}` (J12a T8), `card_text` (J12b T14), déclarations d'outils du serveur MCP
  connues de l'adaptateur (`readOnlyHint` dans les annotations de l'outil, J7).
- Produces : bras `mcp_app_call` : outil déclaré `readOnlyHint: true` par le serveur → transmis à l'agent sans carte
  (`forwarded`) ; sinon carte `mcp_app_tool` (`requester` = nom de l'App, `subject` = outil, `detail` = arguments
  JSON tronqués à 2 Kio, `choices = [ONCE, DENY]`) et `McpAppConfirm` rendu ; `on_answer("mcp_app_tool")` : `ONCE` →
  demande transmise à l'agent (« L'interface <App> demande l'appel de <outil> avec <arguments> », encadrée) ; `DENY` →
  l'interface reçoit l'erreur de la norme « refusé par l'utilisateur » ; aucune réponse d'agent possible (règle 2 du
  coordinateur) ; texte de carte : « <App> veut appeler <outil> (<arguments>) — Autoriser / Refuser ».
- [ ] **Step 1 : tests rouges** : `write_tool_needs_card` ; `readonly_from_tool_declaration_only` (`readOnlyHint` dans
  les paramètres de la demande ignoré) ; `two_calls_two_cards` ; `card_answer_cli_refused` ; `deny_returns_error`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 write_tool readonly_from
  two_calls card_answer_cli deny_returns` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « chat : carte avant tout outil d'écriture
  d'une MCP App ».

### Task 7 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-app/tests/`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` (si la norme `ext-apps`
fournit un fichier repris : non prévu).

- Produces : `chat_visual_end_to_end` (faux adaptateur : message avec un bloc `nyris-visual` → vue rendue, image
  `https:` non chargée) ; `mcp_app_end_to_end` (résultat `ui://` → vue ; demande d'outil d'écriture → carte ; « Une
  fois » → demande transmise au faux agent) ; `features.md`.
- [ ] **Step 1 :** tests rouges ; **Step 2 :** `features.md` ; **Step 3 :** suite complète une fois (commandes de J12a
  T13) ; **Step 4 :** commit « J12f : bout en bout, features.md ».

## `docs/features.md` : lignes de J12f

| Ligne | Après J12f | Tâche |
|---|---|---|
| 374 visuels en ligne | `[x]` | 2 |
| 411 réponses visuelles vérifiées | `[x]` « vérifiées par `nyris visual check` dans le moteur Aperçu (J12f) » | 2, 3 |
| 375 MCP Apps | `[x]` | 5 |
| 412 MCP Apps et confirmation | `[x]` | 5, 6 |
| 384 artefacts de Claude | `[x]`, ou `[ ]` avec la raison relevée au Step 0 de la tâche 4 | 4 |

## Self-review

- **Couverture** : §5.11 → 2–6 ; §5.21 ligne MCP App → 6 ; §6 App (visuel, `https:`, carte) → 2, 6, 7. §7 J12f : sept
  tâches.
- **Types** : `ChatVisual`, `McpAppView`, `McpAppCall`, `McpAppConfirm` (§5.24), `themed`, `validate`, `METHODS`.
- **Numéros** : 442–444, 210–211, champs 250.
- **Proportion** : signatures, règles de la spec, tests ; la liste des méthodes de la norme est relevée, pas inventée.
