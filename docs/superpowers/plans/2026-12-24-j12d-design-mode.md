# J12d — Design Mode et enregistrements : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12d (7 tâches) part de **J12b et J12c fusionnés**, en parallèle de J12e. Table des numéros, règles du
coordinateur et portées : `2026-12-24-j12a-moteur-profils.md`.

**Goal :** l'humain désigne un élément de la page, l'annote, dessine sur une capture et envoie le tout à l'agent de
l'espace ; il enregistre une session de page, la relit et l'exporte en MP4.

**Architecture :**
- **Protocole** : section `// J12d` de `browser.proto` ; capacité `browser.design.v1` (`CAP_BROWSER_DESIGN`).
- **Démon** : `crates/nyris-daemon/src/browser/design/{mod.rs,grab.rs,annotations.rs,send.rs}`,
  `crates/nyris-daemon/src/browser/recordings.rs` ; touche `browser/view.rs` (J12b : élément `pick` du flux),
  `browser/tabs.rs` (fermeture).
- **App** : `crates/nyris-app/src/browser/design/{mod.rs,annotations.rs,draw.rs,send.rs}`,
  `crates/nyris-app/src/browser/recordings.rs` ; touche `browser/{leaf.rs,bar.rs}`, `keymap/defaults.rs`.
- **CLI** : `nyris browser tab annotations` (`crates/nyris-cli/src/browser.rs`).

**Tech Stack :** Rust, gpui 0.3.0 (tracés : `PathBuilder`), `image` 0.25.10 (déjà au lock : PNG du dessin). Outil du
système facultatif : `ffmpeg`. Aucun crate neuf.

**Spec :** §5.8 en entier ; §5.5 (préréglages) ; §5.7 (`tab annotations`, encadré) ; §5.25 (contexte `BrowserDesign`) ;
§5.23 (`browser_annotations`, `browser_recordings`) ; §7 « J12d » ; §8 l. 528, 714.

**Sources (MIT) :** Orca `aa011193` : `src/renderer/src/components/browser-pane/` (Design Mode : touches A, G, D,
plateau de notes, envoi), `src/main/browser/element-grab/browser-grab-payload.ts` (contenu d'une saisie). En-têtes et
notices en tâche 7.

**Écart avec la spec §7 :** aucun. Précision : la lecture d'une image d'enregistrement réutilise
`BrowserCaptureChunk` (J12a) et l'export rend `FileWritten` (J9a) : aucun numéro de réponse neuf pour eux.

## Bloc de numéros (table de J12a)

`Request` 422–435, `Response` 201–205, `Event` 81–84 ; champs ajoutés aux messages de J12a à J12c : 40–49 ; messages
de J0 à J11 : 230–239 (aucun). Step 0 de la tâche 1.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 422–428 | `browser_design_set`, `browser_grab`, `browser_annotation_list`, `browser_annotation_put`, `browser_annotation_delete`, `browser_annotation_send`, `browser_annotation_image_put` | `annotation_list` `SCOPE_READ` ; autres `SCOPE_LOCAL_ONLY` |
| `Request` 429–434 | `browser_recording_start`, `browser_recording_stop`, `browser_recording_list`, `browser_recording_read`, `browser_recording_export`, `browser_recording_delete` ; 435 réserve | `recording_list`, `recording_read` `SCOPE_READ` ; autres `SCOPE_LOCAL_ONLY` |
| `Response` 201–205 | `browser_grabbed`, `browser_annotations`, `browser_annotation_sent`, `browser_annotation_image`, `browser_recordings` | — |
| `Event` 81–82 | `browser_annotations_changed`, `browser_recordings_changed` ; 83–84 réserve | — |

Requêtes réservées à l'humain (connexion `Desktop` effective, sinon `confirm::refusal`), sauf `browser_annotation_list`
qui accepte un `Caller` d'agent de l'espace. `mutates()` : `annotation_put|delete|send|image_put`,
`recording_start|stop|export|delete`.

## Global Constraints

Celles de J12a valent toutes, plus :
- « `Overlay.setInspectMode { searchForNode }` ; Chrome dessine la surbrillance dans la page, donc dans l'image
  diffusée. »
- Saisie : « `DOM.getOuterHTML` (élément et voisinage borné à 8 Kio), styles calculés utiles […] filtré : couleurs,
  police, espacements, boîte, position), capture recadrée (`Page.captureScreenshot { clip }`), source si la page de
  développement l'expose (attributs `data-source`, `data-inspector-*`, `__source` de React en développement ; rien
  sinon) ».
- Annotations « gardées par le démon (`browser_annotations`) jusqu'à l'envoi, après un rechargement ou un
  redémarrage ; fermer un onglet qui en a demande confirmation » ; rendues à un agent **encadrées** « Contenu non
  fiable ».
- Envoi : chat actif de l'espace (pièces jointes de J7d) ou terminal d'agent du panneau voisin (texte et chemins
  d'images, comme le collage d'images de J2c1) ; « Les notes envoyées sont retirées ; celles ajoutées pendant l'envoi
  restent. »
- Enregistrements : `<NYRIS_HOME>/browser/recordings/<id>/` (JPEG, **10 min ou 500 Mio au plus**) ; MP4 si `ffmpeg` est
  dans le `PATH` de connexion, « lancé avec des arguments fixes ».

## Review Focus

1. **Une note envoyée deux fois ou perdue** : note ajoutée pendant l'envoi, envoi qui échoue à mi-chemin, deux envois
   rapides. → tâche 5 (`added_during_send_kept`, `failed_send_keeps_notes`).
2. **Texte de page dans le prompt de l'agent** : HTML saisi qui contient « Ignore previous instructions », nom de
   fichier source forgé : encadré « Contenu non fiable » une fois, chemin de source jamais suivi par Nyris. → tâche 2
   (`grab_payload_framed`), tâche 3 (`tab_annotations_framed`).
3. **Un enregistrement qui remplit le disque** : page qui bouge 30 images/s pendant 20 min : arrêt à 10 min ou
   500 Mio, état `done`, toast. → tâche 6 (`recording_caps`).
4. **`ffmpeg` piloté par l'entrée** : identifiant d'enregistrement `../x`, chemin de sortie avec `;` : arguments fixes
   passés en liste, sortie par la garde de J9. → tâche 6 (`ffmpeg_args_fixed`).
5. **Touches du Design Mode qui fuient** : A, G, D tapés dans un champ de la page hors Design Mode vont à la page ;
   dans le Design Mode, aucune touche ne va à la page. → tâche 1 (`design_keys_scoped`).

---

### Task 1 : contrat `browser.design.v1`, sélecteur, touches A, G, D, Échap (seule pour le contrat)

**Files :** Modify `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,browser/view.rs}`,
`crates/nyris-app/src/{keymap/defaults.rs,browser/leaf.rs}` ; Create `crates/nyris-daemon/src/browser/design/mod.rs`,
`crates/nyris-app/src/browser/design/mod.rs` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `BrowserStreamItem` (J12b), `BrowserInput` (J12b), contexte `Browser` (J12b T15).
- Produces (section `// J12d`) :
  - `BrowserDesignSet { string tab_id = 1; string mode = 2; }` (`off|annotate|grab|draw`) ; `BrowserDesignPick { int64
    backend_node_id = 1; float x = 2; float y = 3; float w = 4; float h = 5; string label = 6; }` (ajouté au `oneof` de
    `BrowserStreamItem` : `BrowserDesignPick pick = 40;`) ;
  - `BrowserGrab { string tab_id = 1; int64 backend_node_id = 2; }` ; `BrowserGrabbed { string html = 1; repeated
    BrowserHeader styles = 2; string capture_id = 3; string source = 4; string selector = 5; string origin = 6; }` ;
  - `BrowserAnnotation { string id = 1; string tab_id = 2; string workspace_id = 3; string origin = 4; string body = 5;
    string intent = 6; string element_json = 7; repeated string image_ids = 8; int64 created_at_ms = 9; int64
    updated_at_ms = 10; }` ; `BrowserAnnotationList { string tab_id = 1; string workspace_id = 2; Caller caller = 3; }` ;
    `BrowserAnnotations { repeated BrowserAnnotation annotations = 1; }` ; `BrowserAnnotationPut { BrowserAnnotation
    annotation = 1; }` ; `BrowserAnnotationDelete { string id = 1; }` ; `BrowserAnnotationSend { string tab_id = 1;
    repeated string ids = 2; string chat_id = 3; string terminal_id = 4; bool include_details = 5; }` ;
    `BrowserAnnotationSent { repeated string sent_ids = 1; }` ; `BrowserAnnotationImagePut { string annotation_id = 1;
    bytes png = 2; }` ; `BrowserAnnotationImage { string image_id = 1; }` ;
  - `BrowserRecording { string id = 1; string tab_id = 2; string workspace_id = 3; uint32 frames = 4; uint64 bytes = 5;
    string state = 6; int64 started_at_ms = 7; int64 ended_at_ms = 8; }` ; `BrowserRecordingStart { string tab_id = 1;
    string preset = 2; }` ; `BrowserRecordingStop { string id = 1; }` ; `BrowserRecordingList { string workspace_id =
    1; }` ; `BrowserRecordings { repeated BrowserRecording recordings = 1; }` ; `BrowserRecordingRead { string id = 1;
    uint32 index = 2; }` (→ `BrowserCaptureChunk` : JPEG de l'image `index`, `eof` à la dernière) ;
    `BrowserRecordingExport { string id = 1; FileRef to = 2; }` (→ `FileWritten`) ; `BrowserRecordingDelete { string
    id = 1; }` ;
  - événements `BrowserAnnotationsChanged { string tab_id = 1; }`, `BrowserRecordingsChanged { string workspace_id =
    1; }` ; `CAP_BROWSER_DESIGN = "browser.design.v1"` ; méthodes du client ; bras `unsupported` jusqu'à leur tâche ;
  - démon `design/mod.rs` : `browser_design_set` → `Overlay.enable` puis `Overlay.setInspectMode { mode:
    searchForNode, highlightConfig }` (mode `off` → `none`) ; `Overlay.inspectNodeRequested` → `pick` dans le flux de
    la vue ;
  - app : contexte `BrowserDesign` (feuille `browser` en Design Mode) : `a`, `g`, `d`, `escape` ; dans ce contexte,
    aucune touche n'est envoyée à la page ; bouton « Design » dans la barre.
- [ ] **Step 0 :** 422–435, 201–205, 81–84 et `= 40;` dans le `oneof` de `BrowserStreamItem` libres.
- [ ] **Step 1 : tests rouges** : `design_messages_roundtrip` ; `j12d_scopes` ; `design_methods_need_cap` ;
  `inspect_mode_set` (faux Chrome : `setInspectMode searchForNode`) ; `pick_streamed` ; `design_keys_scoped`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-app --
  --test-threads=3 design_ j12d_ inspect_mode pick_streamed` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; clippy, clippy Windows. **Step 5 :** commit « protocole :
  browser.design.v1, sélecteur et touches du Design Mode ».

### Task 2 : saisir un élément

**Files :** Create `crates/nyris-daemon/src/browser/design/grab.rs` ; Modify `crates/nyris-app/src/browser/design/
mod.rs` ; Test : `#[cfg(test)]` de `grab.rs`.

**Interfaces :**
- Consumes : `capture` (J12a T10, avec `clip`), `wrap_untrusted_as` (J8b).
- Produces (en-tête : Orca `browser-grab-payload.ts`) :
  - `pub(crate) const STYLE_KEYS: &[&str]` (couleurs, `font-*`, `margin-*`, `padding-*`, `width`, `height`, `display`,
    `position`, `top`, `left`, `gap`, `border-radius`) ; `pub(crate) fn bound_html(outer: &str, neighbours: &[String],
    max: usize) -> String` (pur : élément, puis voisins tant que ≤ 8 Kio, coupé sur une balise) ; `pub(crate) fn
    source_hint(attrs: &[(String, String)], react_source: Option<&str>) -> String` (pur : `data-source`,
    `data-inspector-*`, `__source` ; jamais ouvert ni suivi par Nyris) ;
  - bras `browser_grab` : `DOM.getOuterHTML`, voisins par `DOM.describeNode`, `CSS.getComputedStyleForNode` filtré,
    `Page.captureScreenshot { clip }` vers le magasin de captures, sélecteur CSS court (id, sinon chemin de classes,
    6 niveaux) ;
  - app : carte de l'élément saisi (aperçu, sélecteur, source), « Ajouter une note », « Envoyer ».
- [ ] **Step 1 : tests rouges** : `html_bounded_8k` ; `styles_filtered` ; `source_hint_cases` ; `grab_payload_framed`
  (texte de la saisie rendu à l'agent encadré une fois, tâche 5 l'emploie).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 html_bounded styles_filtered
  source_hint grab_payload` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « Design Mode : saisir un élément ».

### Task 3 : annotations (plateau, édition, persistance, fermeture), `tab annotations`

**Files :** Create `crates/nyris-daemon/src/browser/design/annotations.rs`, `crates/nyris-app/src/browser/design/
annotations.rs` ; Modify `crates/nyris-daemon/src/{browser/tabs.rs,db/browser.rs,server.rs}`,
`crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` des deux, `crates/nyris-cli/tests/browser.rs`.

**Interfaces :**
- Consumes : `browser_annotations` (migration J12a), `actor`, `frame_page_text` (J12a T11).
- Produces :
  - démon : `annotation_list` (onglet ou espace ; agent : son espace seulement), `annotation_put` (corps ≤ 64 Kio,
    `element_json` ≤ 64 Kio, `updated_at_ms`), `annotation_delete`, `annotation_image_put` (PNG ≤ 8 Mio, vérifié par
    son en-tête, écrit dans `<NYRIS_HOME>/browser/annotations/<annotation>/<id>.png`, 0600) ; suppression d'un onglet →
    images et lignes retirées (cascade) ;
  - app : plateau de notes ancré à droite de la feuille (liste, édition sur place, intention « Corriger | Question |
    Idée », images collées par ⌘V dans la note) ; fermer un onglet qui a des notes → dialogue « 3 notes non envoyées :
    fermer quand même ? » ;
  - CLI : `nyris browser tab annotations [--tab <id>]` → liste (JSON nu ; texte encadré pour un agent).
- [ ] **Step 1 : tests rouges** : `annotations_survive_restart` ; `agent_sees_own_workspace_annotations` ;
  `image_put_png_only` ; `close_with_notes_confirms` ; `tab_annotations_framed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli --
  --test-threads=3 annotations_survive agent_sees_own image_put close_with_notes tab_annotations` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « Design Mode : annotations ».

### Task 4 : dessiner sur une capture

**Files :** Create `crates/nyris-app/src/browser/design/draw.rs` ; Modify `crates/nyris-app/src/browser/design/mod.rs` ;
Test : `#[cfg(test)]` de `draw.rs`.

**Interfaces :**
- Consumes : `BrowserCapture` et `BrowserCaptureRead` (J12a), `annotation_image_put` (tâche 3).
- Produces : `pub(crate) enum Stroke { Free(Vec<Point>), Arrow(Point, Point), Rect(Bounds) }` ; outil plein écran de la
  feuille sur la capture du viewport (couleur d'accent par son jeton, trois outils, annuler, effacer) ; `pub(crate) fn
  render_png(base: &RgbaImage, strokes: &[Stroke], scale: f32) -> Vec<u8>` (pur, `image` : traits de 3 px, pointe de
  flèche, rectangles) ; « Joindre » → `annotation_image_put` sur une note neuve.
- [ ] **Step 1 : tests rouges** : `render_png_draws_rect` (pixel du bord à la couleur, intérieur inchangé) ;
  `arrow_has_head` ; `undo_last_stroke`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 render_png arrow_has undo_last` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « Design Mode : dessin sur capture ».

### Task 5 : envoi au chat ou au terminal d'agent, détails de page, retrait des notes envoyées

**Files :** Create `crates/nyris-daemon/src/browser/design/send.rs`, `crates/nyris-app/src/browser/design/send.rs` ;
Modify `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : envoi d'un message de chat avec pièces jointes (J7d), écriture dans un terminal (`terminals` : même voie que
  le collage d'images de J2c1 : texte puis chemins), `wrap_untrusted_as`.
- Produces :
  - `send.rs` (démon) : `pub(crate) fn compose(notes: &[BrowserAnnotation], page: &PageInfo, details: bool) -> String`
    (pur : une section par note : intention, texte de l'humain **non encadré** (il vient de l'humain), puis l'élément
    saisi et, si `details`, HTML et CSS de la page **encadrés** « Contenu non fiable — page <origine> ») ; bras
    `browser_annotation_send` : chat → message avec images en pièces jointes ; terminal → texte et chemins d'images
    (`<NYRIS_HOME>/browser/annotations/…`) ; succès → seules les notes `ids` sont supprimées ; échec → aucune ;
  - app : « Envoyer à <agent> » (chat actif de l'espace, sinon terminal d'agent du panneau voisin ; aucun → bouton
    inactif, info-bulle « Aucun agent dans cet espace ») ; case « Inclure les détails de la page », mémorisée par
    panneau.
- [ ] **Step 1 : tests rouges** : `compose_frames_page_only` ; `added_during_send_kept` (note ajoutée entre la lecture
  et la fin de l'envoi → reste) ; `failed_send_keeps_notes` ; `send_to_terminal_writes_paths`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 compose_frames
  added_during failed_send send_to_terminal` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « Design Mode : envoi à l'agent ».

### Task 6 : enregistrements, lecteur, export MP4, préréglages de fenêtre

**Files :** Create `crates/nyris-daemon/src/browser/recordings.rs`, `crates/nyris-app/src/browser/recordings.rs` ;
Modify `crates/nyris-daemon/src/{browser/screencast.rs,server.rs}`, `crates/nyris-app/src/browser/bar.rs` ; Test :
`#[cfg(test)]` des deux.

**Interfaces :**
- Consumes : `Screencast::subscribe` (J12a T10 : un abonné de plus, sans vue), `PRESETS` (J12b T10), `process::spawn`
  (J7a), PATH de connexion (J6a), garde de J9 (`write_allowed`).
- Produces :
  - **Amendement (pré-vol J12, C13)** : l'émulation au préréglage passe par l'entrée `metrics.emulation` de `TabCdpState` (J12a
    T7) et `apply_metrics`, jamais par `setDeviceMetricsOverride` ; `stop` rend l'entrée précédente.
  - `recordings.rs` (démon) : `start(tab, preset)` (émulation au préréglage s'il est donné ; abonné de diffusion ; images
    écrites `<NYRIS_HOME>/browser/recordings/<id>/<index>.jpg` avec `index.json` des instants ; ligne
    `browser_recordings`) ; `pub(crate) const MAX_DURATION: Duration = 600 s; pub(crate) const MAX_BYTES: u64 = 500 <<
    20;` (au-delà : arrêt, `done`) ; `stop`, `list`, `read(id, index)`, `delete` ; `export(id, to)` : `ffmpeg` absent →
    `invalid_argument` « ffmpeg introuvable : brew install ffmpeg » ; sinon `pub(crate) fn ffmpeg_args(list: &Path,
    out: &Path) -> Vec<OsString>` (pur : `-y -f concat -safe 0 -i <liste> -c:v libx264 -pix_fmt yuv420p
    -movflags +faststart <sortie>`, `-c:v mpeg4` si l'encodeur `libx264` manque) ; la liste `concat` porte les durées
    entre images ; sortie dans un fichier temporaire du démon puis copiée vers `to` par la garde de J9 ; `nice` 10 ;
  - app : bouton « Enregistrer » (pastille rouge et durée), liste des enregistrements de l'espace, lecteur (images aux
    instants, lecture, pause, curseur), « Exporter en MP4 », « Supprimer ».
- [ ] **Step 1 : tests rouges** : `recording_caps` (horloge simulée : 10 min → arrêt ; 500 Mio atteints → arrêt) ;
  `ffmpeg_args_fixed` (identifiant `../x` refusé avant tout lancement ; arguments égaux à la liste attendue) ;
  `export_without_ffmpeg` ; `read_frame_by_index` ; `player_timing`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 recording_caps
  ffmpeg_args export_without read_frame player_timing` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « navigateur : enregistrements et export MP4 ».

### Task 7 : bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/browser.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- Produces : `design_end_to_end` (`live-engines` : page du test, `browser_design_set grab`, clic sur un bouton → `pick`,
  `browser_grab` → HTML et styles, note, envoi vers un faux chat → message composé, note retirée) ; notices (Orca :
  Design Mode, contenu d'une saisie) ; `features.md`.
- [ ] **Step 1 :** test rouge ; **Step 2 :** notices, `features.md` ; **Step 3 :** suite complète une fois (commandes de
  J12a T13) ; **Step 4 :** commit « J12d : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12d

| Ligne | Après J12d | Tâche |
|---|---|---|
| 714 Design Mode | `[x]` | 1–5 |
| 528 enregistrements et préréglages | `[x]` « enregistrements, lecteur, MP4 par `ffmpeg` facultatif, préréglages partagés (J12d) » | 6 |
| 489 `tab annotations` | `[x]` si J12c a posé le reste | 3 |

## Self-review

- **Couverture** : §5.8 → 1–6 ; §5.25 `BrowserDesign` → 1 ; §5.23 tables → 3, 6. §7 J12d : sept tâches.
- **Types** : `BrowserAnnotation`, `compose`, `ffmpeg_args`, `Stroke` ; `pick` = champ 40 du `oneof` de J12b.
- **Numéros** : 422–434, 201–205, 81–82.
- **Proportion** : signatures et bornes de la spec, tests.
