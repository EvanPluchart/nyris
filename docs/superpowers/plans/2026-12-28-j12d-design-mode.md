# J12d — Design Mode, annotations, enregistrements : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7, après R58). **J12d** (ce
plan, **7 tâches**, capacité `browser.design.v1`) part de `main` **après la fusion de J12b et de J12c**, en parallèle
de **J12e** (un agent lourd chacun).

Dépendances (§7 : J12b, J12c, J7d ; §3 : tout J12 suppose fusionnés J6a, J7a, J7d, J8a à J8e, J9a à J9d, J10). **À
la date de ce plan (2026-12-28), aucun d'eux n'est fusionné** : `main` est à `788e0d1` (J0 à J5) ; J6a est poussé sur
`origin/j6a` ; J7 à J11 n'existent qu'en plans du 2026-12-24 ; J12a à J12c sont en cours d'écriture
(`2026-12-28-j12a-moteur-profils.md` lu à la rédaction ; J12b : `2026-12-28-j12b-onglet-navigateur.md` ; J12c : plan
du même jour). Ce plan reprend leurs noms (`Tabs::{ensure_live, note_human_gesture}`, `TabSession`,
`Screencast::{subscribe, unsubscribe}`, `ViewSize`, `StreamChunk`, `chunk`, `CaptureStarted`, `act.rs` et son bras 334,
`spawn::isolated`, `workspace_of`, `Actor` de J12a ; `Views::emit`, `BrowserPageEvent`, `BrowserLeaf`, `PRESETS`,
contexte `Browser` de J12b ; verbes et CLI `nyris browser` de J12c), ceux de J7d (`Attachment`, `ChatSend`,
`Outgoing.attachments`), J8b (`review::wrap_untrusted_as`), J9a (`FileRef`, `FileWritten`,
`files::guard::write_allowed`) et J2c1 (`terminal/clipboard.rs` : `save_pasted_image`, `quote_paths`). **La tâche 1
relève leurs noms réels** (Step 0) et corrige ce plan avant tout le reste si l'un a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12D`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** l'humain désigne un élément de la page (Design Mode), l'annote, dessine sur une capture et envoie le tout,
HTML, CSS et image compris, au chat actif de l'espace ou au terminal d'agent voisin ; un agent de l'espace relit les
notes par `nyris browser tab annotations` ; l'humain enregistre une session de page, la relit dans Nyris et l'exporte
en MP4 si `ffmpeg` est installé (spec §7, « Livré par plan »).

**Architecture :**
- **Protocole** : section `// J12d (browser.design.v1)` de `proto/nyris/v1/browser.proto` ; `Request` 336
  `browser_design`, 337 `browser_recording` ; `Response` 162 `browser_design_result` ; variantes : `BrowserChanged.kind`
  40–49, `BrowserPageEvent.kind` 30–39, `BrowserAct.verb` 120–129, `BrowserActResult.result` 30–39 ;
  `CAP_BROWSER_DESIGN = "browser.design.v1"` (`crates/nyris-protocol/src/lib.rs`).
- **Démon** : module neuf `crates/nyris-daemon/src/browser/design/` (`mod.rs` : mode et sélecteur ; `grab.rs` :
  saisie d'un élément ; `notes.rs` : annotations ; `compose.rs` : texte envoyé ; `send.rs` : envoi au chat ou au
  terminal) et `crates/nyris-daemon/src/browser/recordings.rs` ; touchés : `browser/{mod.rs,screencast.rs,act.rs}`
  (J12a, J12c), `db/browser.rs` (J12a), `server.rs`.
- **Runtime** : `quote_paths` de `crates/nyris-app/src/terminal/clipboard.rs` déplacée telle quelle dans
  `crates/nyris-runtime/src/quote.rs` (l'app et le démon s'en servent).
- **App** : module neuf `crates/nyris-app/src/browser/design/` (`mod.rs`, `tray.rs`, `draw.rs`, `send.rs`) et
  `crates/nyris-app/src/browser/recordings.rs` ; touchés : `browser/{leaf.rs,bar.rs}` (J12b), `keymap/defaults.rs`,
  `commands.rs`, `terminal/clipboard.rs`.
- **CLI** : `nyris browser tab annotations` dans `crates/nyris-cli/src/browser.rs` (J12a, J12c).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, gpui `=0.3.0` (tracés : `PathBuilder`), gpui-kit 1.0.0,
`image` 0.25.10 (déjà direct dans `nyris-app` : PNG du dessin ; entre dans le démon à la même version pour vérifier
l'en-tête d'un PNG reçu), `base64` 0.22.1 (J12a). Outil du système facultatif : `ffmpeg` (architecture §3, spec §3).
**Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (version `cc4b3d8`).
Sections utilisées : §1 (« L'humain pointe un élément (Design Mode) et l'agent reçoit son HTML, son CSS et une
image ») ; §2 objectif 4 ; §3 (numéros, protocole, secrets, Atelier, machine) ; **§5.8 en entier** ; §5.3 (valeurs de
mot de passe jamais rendues : « les captures du Design Mode rendent `••••` ») ; §5.5 (préréglages de fenêtre) ; §5.7
(`tab annotations`, encadré « Contenu non fiable ») ; §5.24 (texte rendu à un agent encadré) ; §5.26
(`browser_annotations`, `browser_recordings`) ; §5.27 (`browser.proto` J12d) ; §5.28 (contexte `BrowserDesign` : `a`,
`g`, `d`, `escape`) ; §5.30 (clavier d'abord) ; §5.31 ; §6 ; §7. Rulings : R1, R26 (pages privilégiées), R40, R55.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` :
`src/renderer/src/components/browser-pane/annotate/` (touches A, G, D, plateau de notes `browser-page-annotation-tray.tsx`,
dessin `drawing/`, `markup-tools/`, envoi `delivery/`), `src/main/browser/element-grab/browser-grab-payload.ts`
(contenu d'une saisie : sélecteur, chemin, classes, voisins, styles calculés `display`, `position`, `width`, `height`,
`margin`, `padding`, `color`, `background-color`, `border`, source React), `browser-grab-payload-privacy.test.ts`
(rien de sensible dans la saisie). Chaque fichier qui reprend une forme le dit en tête ; notices en tâche 7. Aucun code
GPL lu ; aucune donnée d'Orca lue.

**Écarts du plan avec la spec** (justifiés) :
1. **`BrowserRecording` gagne `read`** (lecture d'une image par son rang) : la spec veut une « lecture dans Nyris » sans
   nommer l'opération ; message créé par J12d, aucun numéro partagé.
2. **Une seule réponse (162) pour les deux requêtes** : `BrowserRecording` (337) répond `BrowserDesignResult` (162),
   seule réponse de la table pour J12d ; le `oneof result` de ce message porte les deux familles.
3. **`BrowserPage.op` 40–49 inutilisées** : le Design Mode passe par sa propre requête (336) ; la plage reste réservée à
   J12d.
4. **Colonnes** : J12a crée `browser_annotations` (`url`, `note`, `intent`, `element_json`, `image_paths_json`) et
   `browser_recordings` (`dir`, `frames`, `bytes`, `started_at_ms`, `stopped_at_ms`) ; l'état d'un enregistrement
   (`recording`, `done`, `failed`), sa raison d'arrêt et son préréglage vont dans `browser_recordings_extra` (règle du
   §5.26), aucune migration.
5. **Envoi au terminal fait par le démon** : « texte et chemins d'images, comme le collage d'images de J2c1 » ; le démon
   écrit par la voie de `TerminalInput` (collage entre crochets si le terminal a le mode 2004) avec la règle de
   citation de `quote_paths`, déplacée dans `nyris-runtime` pour être partagée.

## Numéros de J12d

Ligne de J12d dans la table du §7, recopiée telle quelle (colonnes de J12d de la table des numéros et des variantes
imbriquées) :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12d | Design Mode, annotations, enregistrements | 7 | J12b, J12c, J7d | `browser.design.v1` |

| Ressource | J12d |
|---|---|
| `Request` | 336–337 |
| `Response` | 162 |
| `Event` | — |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

| `oneof` ou énumération | Plage de J12d |
|---|---|
| `BrowserChanged.kind` | 40–49 |
| `BrowserPageEvent.kind` | 30–39 |
| `BrowserPage.op` | 40–49 |
| `BrowserAct.verb` | 120–129 |
| `BrowserActResult.result` | 30–39 |

Noms : `Request` 336 `browser_design`, 337 `browser_recording` ; `Response` 162 `browser_design_result`.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour la table avant tout le reste, dans la spec et dans son plan. Chaque plan écrit dans sa section
commentée de `browser.proto` ; les messages qu'un plan crée gardent leurs champs à ce plan ; les champs hors `oneof`
d'un message aux variantes partagées prennent des numéros au-delà de la dernière plage (règle de J12a et J12b).

## Lignes de docs/features.md

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 714 Design Mode : annoter, saisir, envoyer DOM, CSS, capture et notes à l'agent | T1–T5 | T7 `[x]` « Design Mode (A, G, D), saisie d'un élément, notes gardées par le démon, dessin, envoi au chat ou au terminal d'agent (J12d) » |
| 528 enregistrements et préréglages de fenêtre | T6 (enregistrements, lecture, MP4) ; J12b T10 (préréglages) | T7 `[x]` « enregistrements dans Nyris, lecture, MP4 par `ffmpeg` facultatif ; préréglages de J12b » |
| 489 `tab …` (`annotations`) | T3 (`tab annotations`) ; le reste J12a, J12c | T7 `[x]` si J12a et J12c ont posé le reste (leurs `[~]`), sinon complète la note « `tab annotations` (J12d) » |

Aucune ligne de report (§8 ne nomme pas J12d).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → (4 ∥ 6) → 5 → 7**, un agent lourd.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,browser/design/mod.rs}`, `crates/nyris-app/src/{browser/design/mod.rs,browser/leaf.rs,browser/bar.rs,keymap/defaults.rs}` |
| 2 | seule | 2, 3 | `crates/nyris-daemon/src/browser/design/{grab.rs,notes.rs}`, `crates/nyris-daemon/src/{browser/act.rs,db/browser.rs,server.rs}`, `crates/nyris-app/src/browser/design/tray.rs`, `crates/nyris-cli/src/browser.rs`, `crates/nyris-cli/tests/browser.rs` |
| 3 | **G** (app) / **R** (démon puis app) | 4 / 6 | G : `crates/nyris-app/src/browser/design/draw.rs` ; R : `crates/nyris-daemon/src/browser/{recordings.rs,screencast.rs}`, `crates/nyris-app/src/browser/recordings.rs` |
| 4 | seule | 5 | `crates/nyris-daemon/src/browser/design/{compose.rs,send.rs}`, `crates/nyris-runtime/src/quote.rs`, `crates/nyris-app/src/{terminal/clipboard.rs,browser/design/send.rs}` |
| 5 | seule | 7 | `crates/nyris-daemon/tests/{browser_design.rs,browser_live.rs}`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- Les voies G et R de la phase 3 ne partagent aucun fichier (G : app seule ; R : démon puis un fichier d'app neuf) ;
  **deux agents lourds au plus**, et seulement si J12e ne tourne pas au même moment sur la machine (sinon en série).
- **Plan parallèle J12e** : fichiers communs `proto/nyris/v1/{browser,daemon}.proto` (sections, bras et plages
  disjoints : `BrowserChanged.kind` 40–49 contre 50–59, `BrowserPageEvent.kind` 30–39 contre 40–49, `BrowserPage.op`
  40–49 contre 50–59), `crates/nyris-protocol/{src/lib.rs,build.rs}` (`CAP_*`, `skip_debug`),
  `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,browser/mod.rs,db/browser.rs}`,
  `crates/nyris-app/src/{browser/leaf.rs,browser/bar.rs,keymap/defaults.rs,commands.rs}`, `crates/nyris-cli/src/
  browser.rs` (J12e : refus `cookie import|refresh|sources`), `THIRD_PARTY_NOTICES.md`, `docs/features.md`. Règle
  (§7, J6) : le second fusionné garde les lignes des deux ; `leaf.rs` et `bar.rs` ne sont touchés que par **un appel**
  au module du plan.

**Fichiers que J12d crée :** `crates/nyris-daemon/src/browser/design/{mod.rs,grab.rs,notes.rs,compose.rs,send.rs}`,
`crates/nyris-daemon/src/browser/recordings.rs`, `crates/nyris-daemon/tests/browser_design.rs`,
`crates/nyris-runtime/src/quote.rs`, `crates/nyris-app/src/browser/design/{mod.rs,tray.rs,draw.rs,send.rs}`,
`crates/nyris-app/src/browser/recordings.rs`.

## Global Constraints

Toutes celles de `2026-12-28-j12a-moteur-profils.md` et de `2026-12-28-j12b-onglet-navigateur.md` valent. S'y ajoutent,
mot pour mot entre guillemets pour ce qui touche J12d :

- **Protocole** : « **Protocole additif**, derrière une capacité par sous-plan du démon » : `browser.design.v1` ; sans
  elle, l'app masque le bouton « Design », le plateau et « Enregistrer », et la CLI refuse `tab annotations` avec la
  phrase de J8a. « Aucun CDP brut ne sort vers un client ou un agent » : chaque expression de J12d est une constante du
  code, ses arguments passés par `Runtime.callFunctionOn`.
- **Humain d'abord** : toutes les opérations de 336 et 337 exigent le genre effectif `Desktop` (`require_desktop` de
  J12b) ; **seule lecture d'agent** : le verbe `tab_annotations` de `BrowserAct` (334), limité à l'espace de l'agent
  (`workspace_of`, J12a) ; un agent n'écrit, n'envoie ni ne supprime aucune note.
- **Saisir** : « `DOM.getOuterHTML` (élément et voisinage, 8 Kio), styles calculés utiles (couleurs, police,
  espacements, boîte, position), capture recadrée, source si la page de développement l'expose (`data-source`,
  `data-inspector-*`, `__source` de React) » ; le chemin source n'est **jamais ouvert ni suivi par Nyris** ; « Le
  pointeur devient un sélecteur (`Overlay.setInspectMode { searchForNode }`) ».
- **Mots de passe** (§5.3) : « `snapshot`, `get`, `find` […], le journal et les captures du Design Mode rendent `••••`
  pour `input[type=password]` et les champs `autocomplete="current-password|new-password|one-time-code"` » : l'attribut
  `value` de ces champs est remplacé par `••••` dans le HTML saisi, et leur valeur courante n'est jamais lue.
- **Annotations** : « gardées par le démon (`browser_annotations`) jusqu'à l'envoi ; fermer un onglet qui en a demande
  confirmation ; `nyris browser tab annotations` les rend à un agent de l'espace (encadrées « Contenu non fiable ») ».
- **Envoyer** : « au chat actif de l'espace (pièces jointes de J7d) ou au terminal d'agent voisin (texte et chemins
  d'images, comme le collage d'images de J2c1). « Inclure les détails de la page » (HTML, CSS), mémorisé par panneau.
  Les notes envoyées sont retirées, celles ajoutées pendant l'envoi restent. » Tout texte de page (HTML, CSS, titre,
  texte d'élément) passé à un agent est encadré « Contenu non fiable — page <origine> » une fois par envoi
  (`review::wrap_untrusted_as`, J8b) ; la note de l'humain ne l'est pas (elle vient de lui).
- **Enregistrements** : « garde les images diffusées et leurs instants dans `<NYRIS_HOME>/browser/recordings/<id>/`
  (10 min ou 500 Mio) ; lecture dans Nyris ; « Exporter en MP4 » si `ffmpeg` est dans le `PATH` de connexion
  (arguments fixes) ». `ffmpeg` est lancé par `daemon::spawn::isolated` (J12a), `nice` 10, arguments en liste, jamais
  un shell ; dossiers 0700, fichiers 0600 (`private::dir`, `private::open`).
- **Secrets** : aucune note, aucun HTML saisi, aucune valeur dans un journal (`tracing` : identifiants, tailles,
  origine) ; `Debug` écrit à la main pour `BrowserDesign` et `BrowserDesignResult` (`skip_debug`), test
  `debug_never_prints_values` ; valeurs de test `factice-…`.
- **Atelier** (R40) : plateau, barre et lecteur aux jetons de `nyris-ui/src/tokens.rs`, rangées de 22 px avant zoom,
  toutes les tailles par `zoom::scaled` ; l'ambre ne marque que le focus ; la pastille « Enregistrement » est rouge
  (`TAB_TONES` « red ») avec le texte « Enregistrement 01:23 » (jamais la seule couleur) ; les traits du dessin sont
  d'une couleur choisie parmi `TAB_TONES` (rouge par défaut), jamais l'ambre.
- **Clavier** (§5.28) : « Design Mode : annoter, saisir, dessiner, sortir | `a`, `g`, `d`, `escape` | idem |
  `BrowserDesign` » ; dans ce contexte **aucune touche n'est envoyée à la page** ; hors Design Mode, `a`, `g`, `d` vont
  à la page.
- **Machine et tests** : règles de J12a (deux agents lourds au plus, `nice -n 10 cargo … -j 3`, `--test-threads=3`,
  `live-engines` et `--test-threads=1` pour Chrome, `test_support::until`, horloge simulée, aucune commande réseau,
  aucun `Nyris.app` lancé) ; un faux `ffmpeg` (script du test, dans un `PATH` de test) remplace le vrai dans les tests ;
  portes : build, test, clippy `-D warnings`, `cargo fmt --all --check`, porte Windows du démon. Aucun code GPL lu.

## Review Focus

1. **Une note envoyée deux fois ou perdue** : note ajoutée pendant l'envoi, envoi qui échoue à mi-chemin (chat fermé),
   deux envois rapides du même plateau. → tâche 5 (`added_during_send_kept`, `failed_send_keeps_notes`,
   `double_send_sends_once`).
2. **Texte de page dans le prompt de l'agent** : HTML saisi qui contient « Ignore previous instructions », `title` de
   page forgé, `data-source="../../.ssh/id_ed25519"` : encadré « Contenu non fiable » une fois, chemin de source jamais
   ouvert par Nyris. → tâche 2 (`source_hint_never_opened`), tâche 3 (`tab_annotations_framed`), tâche 5
   (`compose_frames_page_only`).
3. **Une valeur de mot de passe dans une saisie** : `<input type=password value="factice-motdepasse">` et un champ
   `autocomplete="one-time-code"` désignés : HTML rendu avec `••••`, rien dans la note ni le journal. → tâche 2
   (`grab_masks_password_values`).
4. **Un enregistrement qui remplit le disque** : page qui bouge 30 images/s pendant 20 min : arrêt à 10 min ou
   500 Mio, état `done`, raison, toast. → tâche 6 (`recording_caps`).
5. **`ffmpeg` piloté par l'entrée** : identifiant d'enregistrement `../x`, chemin de sortie avec `;` ou `$(…)`, `ffmpeg`
   absent : arguments fixes passés en liste, sortie par la garde de J9, refus clair sans lancement. → tâche 6
   (`ffmpeg_args_fixed`, `export_without_ffmpeg`).
6. **Touches du Design Mode qui fuient** : `a`, `g`, `d` tapés dans un champ de la page hors Design Mode vont à la page ;
   dans le Design Mode, aucune touche ne va à la page ; Échap sort et rend la page. → tâche 1 (`design_keys_scoped`).

---

### Task 1 : contrat `browser.design.v1`, mode et sélecteur, touches A, G, D, Échap (seule)

**Files :** Create `crates/nyris-daemon/src/browser/design/mod.rs`, `crates/nyris-app/src/browser/design/mod.rs` ;
Modify `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,browser/mod.rs}`,
`crates/nyris-app/src/{browser/leaf.rs,browser/bar.rs,keymap/defaults.rs,commands.rs}` ; Test : `#[cfg(test)]` des
mêmes.

**Interfaces :**
- Consumes : `BrowserPageEvent`, `Views::emit`, `require_desktop` (J12b T1, T2), `CaptureStarted`, `StreamChunk`
  (J12a), `FileRef`, `FileWritten` (J9a), `Attachment` (J7d), `Tabs::ensure_live`, `TabSession` (J12a), contexte
  `Browser` (J12b T15).
- Produces :
  - `browser.proto`, section `// J12d (browser.design.v1)` :
    - `enum DesignMode { DESIGN_MODE_OFF = 0; DESIGN_MODE_ANNOTATE = 1; DESIGN_MODE_GRAB = 2; DESIGN_MODE_DRAW = 3; }`
      ;
    - `BrowserDesign { string tab_id = 1; oneof op { DesignMode enter = 2; int64 pick = 3; DesignNote annotate = 4;
      DesignNote edit = 5; string remove = 6; DesignList list = 7; DesignSend send = 8; DesignDraw draw = 9; } }`
      (`pick` : `backendNodeId` désigné ; `remove` : identifiant de note) ;
    - `DesignNote { string id = 1; string note = 2; string intent = 3; DesignElement element = 4; repeated DesignImage
      images = 5; }` (`intent` : `fix`, `question`, `idea` ; `id` vide à la création) ; `DesignImage { string id = 1;
      bytes png = 2; }` (`png` ≤ 8 Mio, seulement à l'envoi vers le démon) ; `DesignList { string workspace_id = 1; }`
      (vide = l'onglet) ;
    - `DesignElement { string selector = 1; string html = 2; repeated DesignStyle styles = 3; string source = 4;
      string origin = 5; string url = 6; string capture_id = 7; float x = 8; float y = 9; float w = 10; float h = 11;
      string tag = 12; }` ; `DesignStyle { string name = 1; string value = 2; }` ;
    - `DesignSend { repeated string note_ids = 1; oneof to { string chat_id = 2; string terminal_id = 3; } bool
      include_details = 4; }` ;
    - `DesignDraw { oneof op { uint64 capture_stream_id = 1; DesignImage attach = 2; } string note_id = 3; }`
      (`capture_stream_id` : capture du viewport rendue sur ce flux ; `attach` : PNG dessiné joint à la note
      `note_id`, ou à une note neuve si vide) ;
    - `BrowserRecording { oneof op { RecordingStart start = 1; string stop = 2; string list = 3; RecordingExport
      export_mp4 = 4; string remove = 5; RecordingRead read = 6; } }` (`list` : identifiant d'espace) ;
      `RecordingStart { string tab_id = 1; string preset = 2; uint32 width = 3; uint32 height = 4; float scale = 5;
      bool mobile = 6; }` (préréglage de `PRESETS` de J12b, vide = taille du panneau) ; `RecordingExport { string id =
      1; FileRef to = 2; }` ; `RecordingRead { string id = 1; uint32 index = 2; }` ;
    - `BrowserRecordingInfo { string id = 1; string tab_id = 2; string workspace_id = 3; uint32 frames = 4; uint64 bytes
      = 5; string state = 6; string reason = 7; int64 started_at_ms = 8; int64 stopped_at_ms = 9; uint32 width = 10;
      uint32 height = 11; }` (`state` : `recording`, `done`, `failed` ; `reason` : `stopped`, `cap_time`, `cap_bytes`,
      `tab_closed`, `engine_crashed`) ; `RecordingFrame { uint32 index = 1; int64 at_ms = 2; bytes jpeg = 3; bool last
      = 4; }` ;
    - `DesignAnnotation { string id = 1; string tab_id = 2; string workspace_id = 3; string url = 4; string note = 5;
      string intent = 6; DesignElement element = 7; repeated string image_paths = 8; int64 created_at_ms = 9; int64
      updated_at_ms = 10; }` ; `DesignSent { repeated string sent_ids = 1; string text = 2; }` (`text` : texte composé,
      montré à l'humain) ;
    - `BrowserDesignResult { oneof result { DesignElement grabbed = 1; DesignAnnotation annotation = 2;
      DesignAnnotations annotations = 3; DesignSent sent = 4; CaptureStarted capture = 5; BrowserRecordingInfo
      recording = 6; BrowserRecordings recordings = 7; RecordingFrame frame = 8; FileWritten written = 9; } }` ;
      `DesignAnnotations { repeated DesignAnnotation annotations = 1; }` ; `BrowserRecordings { repeated
      BrowserRecordingInfo recordings = 1; }` ;
    - `BrowserPageEvent.kind` (plage 30–39) : `DesignPick design_pick = 30;` `DesignMode design_mode = 31;` (32–39
      réserve) ; `DesignPick { int64 backend_node_id = 1; float x = 2; float y = 3; float w = 4; float h = 5; string
      label = 6; }` (`label` : balise, id et classes, 80 caractères au plus) ;
    - `BrowserChanged.kind` (plage 40–49) : `DesignNotesChanged design_notes = 40;` `BrowserRecordingInfo recording =
      41;` (42–49 réserve) ; `DesignNotesChanged { string tab_id = 1; string workspace_id = 2; uint32 count = 3; }` ;
    - `BrowserAct.verb` (plage 120–129) : `TabAnnotationsVerb tab_annotations = 120;` (121–129 réserve) ;
      `TabAnnotationsVerb { bool all_tabs = 1; }` (toutes les notes de l'espace de l'agent, sinon celles de l'onglet
      ciblé) ; `BrowserActResult.result` (plage 30–39) : `DesignAnnotations annotations = 30;` (31–39 réserve) ;
    - `BrowserPage.op` 40–49 : aucune variante (écart 3).
  - `daemon.proto` : `Request` 336 `BrowserDesign browser_design`, 337 `BrowserRecording browser_recording` ;
    `Response` 162 `BrowserDesignResult browser_design_result`.
  - `nyris-protocol` : `pub const CAP_BROWSER_DESIGN: &str = "browser.design.v1";` ; `skip_debug` de
    `.nyris.v1.BrowserDesign`, `.nyris.v1.BrowserDesignResult` avec `Debug` à la main (identifiants, tailles, nombre de
    notes ; ni note, ni HTML, ni PNG, ni JPEG).
  - `client.rs` : `browser_design(&self, req: v1::BrowserDesign) -> Result<v1::BrowserDesignResult, ClientError>`,
    `browser_recording(&self, req: v1::BrowserRecording) -> Result<v1::BrowserDesignResult, ClientError>`, chacune
    `require(CAP_BROWSER_DESIGN)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER_DESIGN` ; bras 336, 337 (`require_desktop`, puis `unsupported`
    jusqu'à leur tâche) ; `mutates()` vrai pour `annotate`, `edit`, `remove`, `send`, `draw.attach`, et pour `start`,
    `stop`, `export_mp4`, `remove` de 337.
  - démon `design/mod.rs` : `pub(crate) async fn enter(state, tab: &TabSession, mode: v1::DesignMode) -> Result<(),
    v1::Error>` (`GRAB` ou `ANNOTATE` : `Overlay.enable` puis `Overlay.setInspectMode { mode: "searchForNode",
    highlightConfig: { showInfo: true, contentColor, borderColor } }` aux couleurs neutres du thème (jamais l'ambre) ;
    `DRAW` : inspection coupée ; `OFF` : `Overlay.setInspectMode { mode: "none" }`) ; `Overlay.inspectNodeRequested {
    backendNodeId }` → `design_pick` (`DOM.describeNode` pour `label`, `DOM.getBoxModel` pour la boîte) émis à la vue ;
    `design_mode` émis à chaque changement ; navigation de l'onglet → mode gardé, sélection oubliée ; refus sur une
    page privilégiée (R26 : `chrome:`, `devtools:`, `chrome-extension:` → `browser_url_refused`) ;
  - app `design/mod.rs` : bouton « Design » dans la barre (icône Lucide `pen-tool`) et palette « Design Mode » ;
    contexte clavier `BrowserDesign` (feuille `browser` en Design Mode) : `a` → `ANNOTATE`, `g` → `GRAB`, `d` →
    `DRAW`, `escape` → `OFF` ; dans ce contexte, la feuille n'envoie **aucune** `BrowserInput` de clavier ; la souris
    va au sélecteur de Chrome (l'image montre la surbrillance de `Overlay`) ; bandeau « Design Mode — A : annoter, G :
    saisir, D : dessiner, Échap : sortir ».
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; J12b et J12c fusionnés (sinon
  arrêt) ; `grep -rn` des noms de l'en-tête (`Views::emit`, `require_desktop`, `PRESETS`, `CaptureStarted`,
  `StreamChunk`, `chunk`, `Screencast::{subscribe, unsubscribe}`, `act.rs` et la forme de ses verbes, `workspace_of`,
  `spawn::isolated`, `Attachment`, `ChatSend`, `Outgoing.attachments`, `wrap_untrusted_as`, `write_allowed`,
  `quote_paths`, `TerminalInput`, le terminal d'agent d'un panneau voisin (J6a/J6b)) → corrigés ici et signalés ;
  `grep -n` de 336, 337, 162 dans `daemon.proto` et des plages 40–49, 30–39, 120–129, 30–39 dans `browser.proto` →
  libres (sinon règle de la table).
- [ ] **Step 1 : tests rouges** : `design_messages_roundtrip` (`BrowserDesign { send: { note_ids, chat_id } }`,
  `BrowserRecording { read }`, `BrowserDesignResult { recordings }` identiques après encodage et décodage) ;
  `j12d_numbers` (336, 337, 162 ; `BrowserPageEvent.kind` 30–31 ; `BrowserChanged.kind` 40–41 ; `BrowserAct.verb`
  120 ; `BrowserActResult.result` 30) ; `debug_never_prints_values` (`DesignNote { note: "factice-note" }`,
  `DesignElement { html: "factice-html" }`, `DesignImage { png }` → aucune chaîne `factice-` ni octet dans `Debug`) ;
  `design_methods_need_cap` ; `hello_ack_announces_design` ; `design_human_only` (connexion `Cli` → refus) ;
  `inspect_mode_set` (faux Chrome : `Overlay.setInspectMode` avec `searchForNode`, puis `none` à `OFF`) ;
  `pick_emitted` (événement `Overlay.inspectNodeRequested` → `design_pick` à la vue seulement) ;
  `design_refused_on_privileged` ; app `design_keys_scoped` (hors Design Mode : `a` → `BrowserInput` ; en Design Mode :
  `a`, `g`, `d` changent d'outil, aucune `BrowserInput` ; `escape` → `OFF`, puis `a` repart à la page).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -p nyris-app -- --test-threads=3 design_ j12d_ debug_never_prints hello_ack_announces_design
  inspect_mode pick_emitted` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « protocole : browser.design.v1 ; Design Mode, sélecteur, touches A, G, D ».

### Task 2 : saisir un élément (seule)

**Files :** Create `crates/nyris-daemon/src/browser/design/grab.rs` ; Modify
`crates/nyris-daemon/src/{browser/design/mod.rs,server.rs}`, `crates/nyris-app/src/browser/design/mod.rs` ; Test :
`#[cfg(test)]` de `grab.rs`, `crates/nyris-daemon/tests/browser_design.rs` (démon réel, faux Chrome).

**Interfaces :**
- Consumes : `Cdp::call`, `TabSession` (J12a), capture recadrée (`Page.captureScreenshot { clip }`, même voie que le
  `screenshot` de J12a : octets en `StreamChunk` de 4 Mio, ici gardés dans le magasin de captures du démon), règle des
  champs de mot de passe (§5.3, J12a `snapshot.rs`).
- Produces (`grab.rs`, en-tête : `browser-grab-payload.ts` d'Orca) :
  - `pub(crate) const HTML_MAX: usize = 8 * 1024;` ; `pub(crate) const STYLE_KEYS: [&str; 21] = ["display",
    "position", "top", "left", "width", "height", "margin", "padding", "gap", "border", "border-radius", "color",
    "background-color", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "text-align",
    "box-shadow", "opacity"];` ;
  - `pub(crate) fn bound_html(outer: &str, neighbours: &[String], max: usize) -> String` (pur : l'élément d'abord, puis
    les voisins tant que le total reste ≤ `max` ; un élément seul trop long est coupé sur une fin de balise et suivi de
    `<!-- coupé -->`) ;
  - `pub(crate) fn mask_password_values(html: &str) -> String` (pur : dans toute balise `input` dont `type` vaut
    `password` ou dont `autocomplete` contient `current-password`, `new-password` ou `one-time-code`, la valeur de
    l'attribut `value` devient `••••` ; analyse des balises par un lecteur d'attributs écrit à la main, sans
    expression régulière sur tout le document) ;
  - `pub(crate) fn source_hint(attrs: &[(String, String)], react_source: Option<&str>) -> String` (pur :
    `data-source`, `data-inspector-relative-path` + `data-inspector-line`, `__source` de React en développement
    (`fileName:lineNumber`) ; 300 caractères au plus ; **jamais ouvert ni suivi par Nyris**, texte seulement) ;
  - `pub(crate) fn short_selector(node: &NodeInfo, ancestors: &[NodeInfo]) -> String` (pur : `#id` si unique, sinon
    chemin de balises et classes, 6 niveaux au plus) ;
  - op `pick` (bras 336) : `DOM.getOuterHTML { backendNodeId }`, voisins par `DOM.describeNode { depth: 1 }` du parent,
    `CSS.getComputedStyleForNode` filtré à `STYLE_KEYS`, `Page.captureScreenshot { format: "png", clip }` de la boîte
    (bornée au viewport) gardée dans le magasin de captures (`capture_id`), source par une expression fixe
    (`Runtime.callFunctionOn` sur le nœud : attributs et propriété `__reactFiber$…`/`_debugSource` lus, jamais
    exécutés) → `DesignElement` (HTML passé par `mask_password_values` puis `bound_html`) ;
  - app : carte de l'élément saisi dans le plateau (aperçu de la capture, sélecteur, source en texte), « Ajouter une
    note », « Envoyer ».
- [ ] **Step 1 : tests rouges** : `html_bounded_8k` (élément de 2 Kio et dix voisins de 1 Kio → ≤ 8 192 octets,
  élément entier en tête) ; `styles_filtered` (40 propriétés → les seules `STYLE_KEYS` présentes) ;
  `grab_masks_password_values` (`<input type="password" value="factice-motdepasse">`, `<input autocomplete="one-time-code"
  value="factice-otp">` → `value="••••"` ; `<input type="text" value="visible">` inchangé) ; `source_hint_cases` ;
  `source_hint_never_opened` (`data-source="../../.ssh/id_ed25519"` → texte rendu tel quel, aucun accès fichier :
  le test tourne sous un `HOME` temporaire sans ce fichier et vérifie qu'aucun `open` n'est tenté par le démon,
  journal de test) ; `short_selector_cases` ; `pick_returns_element` (faux Chrome : `DesignElement` complet, capture
  gardée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  html_bounded styles_filtered grab_masks source_hint short_selector pick_returns` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « Design Mode : saisir un élément, mots de passe masqués ».

### Task 3 : annotations — plateau, édition, persistance, fermeture, `tab annotations` (seule)

**Files :** Create `crates/nyris-daemon/src/browser/design/notes.rs`, `crates/nyris-app/src/browser/design/tray.rs` ;
Modify `crates/nyris-daemon/src/{browser/act.rs,db/browser.rs,server.rs}`, `crates/nyris-app/src/browser/leaf.rs`,
`crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` de `notes.rs`, `tray.rs`,
`crates/nyris-daemon/tests/browser_design.rs`, `crates/nyris-cli/tests/browser.rs`.

**Interfaces :**
- Consumes : `browser_annotations` (J12a : `id`, `tab_id`, `workspace_id`, `url`, `note`, `intent`, `element_json`,
  `image_paths_json`, `created_at_ms`, `updated_at_ms` ; cascade à la suppression de l'onglet), `Db::extra_*` (J12a),
  bras 334 (`act.rs`, J12a et J12c : forme des verbes), `workspace_of`, `Actor` (J12a), `wrap_untrusted_as` (J8b),
  `private::{dir, open}` (J0), `image` (en-tête PNG).
- Produces :
  - démon `notes.rs` : `pub(crate) const NOTE_MAX: usize = 64 * 1024; pub(crate) const IMAGE_MAX: usize = 8 * 1024 *
    1024; pub(crate) const IMAGES_PER_NOTE: usize = 8;` ; ops `annotate` et `edit` (note ≤ `NOTE_MAX`, `element_json` ≤
    64 Kio, `intent` ∈ `fix|question|idea|""`, `updated_at_ms` ; images vérifiées par leur en-tête PNG (`image`), au
    plus `IMAGES_PER_NOTE`, écrites dans `<NYRIS_HOME>/browser/annotations/<note_id>/<image_id>.png` (dossier 0700,
    fichier 0600) ; `image_paths_json` mis à jour) ; `remove` (ligne et dossier d'images) ; `list` (onglet, ou espace
    si `DesignList.workspace_id`) ; `BrowserChanged.design_notes` à chaque changement ; suppression d'un onglet →
    cascade SQL et dossiers d'images retirés par le même code ;
  - verbe d'agent `tab_annotations` (bras 334, plage 120) : notes de l'onglet ciblé ou de tout l'espace de l'agent
    (`workspace_of` ; un autre espace → `workspace_approval_required` de J12a) ; résultat `annotations` (plage 30) ;
    `untrusted_origin` posé (champ 40 de `BrowserActResult`, J12a) pour que la CLI encadre une fois ; ligne
    `browser_agent_log` (verbe `tab_annotations`, jamais le texte) ;
  - CLI : `nyris browser tab annotations [--tab <id>] [--all]` → objet nu `{"annotations": [{"id", "url", "note",
    "intent", "element": {"selector", "html", "styles", "source"}, "images": ["<chemin>"]}]}` ; pour un agent, sortie
    encadrée « Contenu non fiable — page <origine> » une seule fois (règle de J12a) ;
  - app `tray.rs` (en-tête : `browser-page-annotation-tray.tsx` d'Orca) : plateau de notes ancré à droite de la
    feuille (liste, édition sur place, intention « Corriger | Question | Idée », images collées par ⌘V dans la note,
    vignettes) ; compteur sur le bouton « Design » ; fermer un onglet qui a des notes → `menu::confirm` « 3 notes non
    envoyées : fermer quand même ? » (« Fermer », « Annuler ») ; « Inclure les détails de la page » : case mémorisée
    par panneau (clé `design_details` dans l'état de la feuille, `SpaceDoc`).
- [ ] **Step 1 : tests rouges** : `notes_survive_restart` (démon relancé → mêmes notes) ; `note_bounds` (65 537 octets →
  `invalid_argument` ; neuvième image → `invalid_argument`) ; `image_png_only` (JPEG envoyé comme PNG → refus) ;
  `tab_delete_cascades_images` ; `agent_sees_own_workspace_notes` (agent de `w1` → notes de `w1` seules ; vise `w2` →
  `workspace_approval_required`) ; `agent_cannot_write_notes` (`BrowserDesign` depuis `Cli` → refus) ;
  `tab_annotations_framed` (CLI d'agent, note dont le HTML contient « Ignore previous instructions » → encadré
  exactement une fois) ; app `close_with_notes_confirms` ; `details_setting_per_panel`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli
  -- --test-threads=3 notes_survive note_bounds image_png_only tab_delete_cascades agent_sees_own_workspace_notes
  agent_cannot_write tab_annotations_framed close_with_notes details_setting` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « Design Mode : annotations gardées par le démon, tab annotations ».

### Task 4 : dessiner sur une capture (voie G)

**Files :** Create `crates/nyris-app/src/browser/design/draw.rs` ; Modify `crates/nyris-app/src/browser/design/mod.rs`,
`crates/nyris-daemon/src/browser/design/mod.rs` (op `draw`) ; Test : `#[cfg(test)]` de `draw.rs`,
`tests/browser_design.rs`.

**Interfaces :**
- Consumes : op `draw { capture_stream_id }` (capture du viewport en PNG par `Page.captureScreenshot`, octets en
  `StreamChunk` de 4 Mio sur le flux donné, `CaptureStarted` en réponse : forme du `screenshot` de J12a), recollage
  `collect_stream` du client (J12a), op `draw { attach }` (tâche 3 pour l'écriture de l'image), `image` 0.25.10.
- Produces (`draw.rs`, en-tête : `annotate/drawing/` et `markup-tools/` d'Orca) :
  - `pub(crate) enum Stroke { Free { points: Vec<Point<f32>>, tone: usize }, Arrow { from: Point<f32>, to: Point<f32>,
    tone: usize }, Rect { bounds: Bounds<f32>, tone: usize } }` ; outil plein cadre de la feuille sur la capture : trois
    outils (main levée, flèche, rectangle), couleur parmi `TAB_TONES` (rouge par défaut, jamais l'ambre), « Annuler »
    (⌘Z), « Effacer », « Joindre », Échap annule ;
  - `pub(crate) fn render_png(base: &RgbaImage, strokes: &[Stroke], scale: f32) -> Vec<u8>` (pur, `image` : traits de
    3 px × `scale`, pointe de flèche de 12 px, rectangles vides) ; « Joindre » → `draw { attach, note_id }` (note neuve
    si aucune n'est ouverte).
- [ ] **Step 1 : tests rouges** : `render_png_draws_rect` (pixel du bord à la couleur du ton, intérieur inchangé) ;
  `arrow_has_head` ; `undo_last_stroke` ; `draw_capture_streams_png` (démon, faux Chrome : `CaptureStarted` puis
  morceaux recollés = PNG du script).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 render_png arrow_has undo_last draw_capture` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « Design Mode : dessin sur capture ».

### Task 5 : envoi au chat ou au terminal d'agent, détails de page, retrait des notes envoyées (seule)

**Files :** Create `crates/nyris-daemon/src/browser/design/{compose.rs,send.rs}`, `crates/nyris-runtime/src/quote.rs`,
`crates/nyris-app/src/browser/design/send.rs` ; Modify `crates/nyris-app/src/terminal/clipboard.rs` (`quote_paths`
importée de `nyris-runtime`), `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/server.rs` ; Test :
`#[cfg(test)]` de `compose.rs`, `send.rs`, `quote.rs`, `tests/browser_design.rs`.

**Interfaces :**
- Consumes : `ChatSend` et `Outgoing.attachments`, `Attachment { id, path, mime, bytes, name }` (J7a, J7d), chat actif
  d'un espace (J7a), terminal d'agent d'un panneau (J6a : terminal marqué agent), `TerminalInput { terminal_id, data }`
  et le mode de collage entre crochets du terminal (`terminals/`, modèle d'écran du démon), `quote_paths`
  (`terminal/clipboard.rs`, J2c1), `wrap_untrusted_as` (J8b), notes (tâche 3).
- Produces :
  - `quote.rs` (runtime) : `pub fn quote_paths(paths: &[PathBuf]) -> String` déplacée telle quelle (mêmes tests) ;
  - `compose.rs` (pur) : `pub(crate) fn compose(notes: &[v1::DesignAnnotation], page: &PageInfo, details: bool) ->
    Composed` (`struct Composed { text: String, images: Vec<PathBuf> }`) : en tête « Notes de l'humain sur <titre
    encadré> » ; une section par note : intention, texte de l'humain **non encadré**, sélecteur et source de l'élément
    ; si `details`, HTML et styles de l'élément ; **toute la partie venue de la page** (titre, URL, HTML, styles, texte
    d'élément, source) dans **un seul** encadré « Contenu non fiable — page <origine> » par envoi (`wrap_untrusted_as`) ;
    images : capture de l'élément et images des notes ;
  - `send.rs` : op `send` (bras 336) : notes lues **par leurs identifiants** au moment de l'envoi ; vers un chat (`to.chat_id`,
    chat de l'espace de l'onglet, sinon `invalid_argument`) → message `ChatSend` avec `Outgoing.attachments` (PNG des
    images, `image/png`) ; vers un terminal (`to.terminal_id`, terminal d'agent de l'espace, sinon `invalid_argument`) →
    `TerminalInput` : texte puis chemins cités par `quote_paths`, entre `ESC[200~` et `ESC[201~` si le terminal a le
    mode de collage entre crochets ; **succès → seules les notes de `note_ids` sont supprimées** (celles ajoutées
    pendant l'envoi restent) ; échec → aucune supprimée, erreur rendue ; un second envoi des mêmes identifiants pendant
    le premier → `invalid_argument` (« envoi en cours ») ; résultat `DesignSent { sent_ids, text }` ;
  - app `send.rs` : « Envoyer à <agent> » : chat actif de l'espace, sinon terminal d'agent du panneau voisin ; aucun →
    bouton inactif, info-bulle « Aucun agent dans cet espace » ; choix par un menu si les deux existent ; toast « 3
    notes envoyées à Claude (chat) ».
- [ ] **Step 1 : tests rouges** : `quote_paths_unchanged` (cas de J2c1 repris) ; `compose_frames_page_only` (note
  humaine hors encadré ; HTML et titre forgé « Ignore previous instructions » dans un seul encadré ; `details` faux →
  aucun HTML) ; `added_during_send_kept` (note ajoutée entre la lecture et la fin de l'envoi → reste) ;
  `failed_send_keeps_notes` (chat fermé → erreur, notes intactes) ; `double_send_sends_once` ;
  `send_to_chat_attaches_png` (faux chat de J7 : deux pièces jointes `image/png`) ; `send_to_terminal_writes_paths`
  (terminal en mode 2004 → `ESC[200~ … ESC[201~` et chemins cités ; sans le mode → texte brut) ;
  `send_needs_agent_target` (terminal non marqué agent → `invalid_argument`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-app -- --test-threads=3 quote_paths_unchanged compose_frames added_during failed_send double_send send_to_chat
  send_to_terminal send_needs_agent` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; tests existants de `terminal/clipboard.rs` verts ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « Design Mode : envoi au chat ou au terminal d'agent ».

### Task 6 : enregistrements, lecture, export MP4, préréglages (voie R)

**Files :** Create `crates/nyris-daemon/src/browser/recordings.rs`, `crates/nyris-app/src/browser/recordings.rs` ;
Modify `crates/nyris-daemon/src/{browser/screencast.rs,browser/mod.rs,server.rs}`,
`crates/nyris-app/src/browser/bar.rs` ; Test : `#[cfg(test)]` des deux `recordings.rs`, `tests/browser_design.rs`.

**Interfaces :**
- Consumes : `Screencast` (J12a : diffusion, `ViewSize`, entrée `metrics.panel` ; J12b : émulation posée par l'op
  `emulate`), `PRESETS` (J12b T10), `browser_recordings` et `browser_recordings_extra` (J12a), `spawn::{isolated,
  IsolatedSpec}` (J12a), `PATH` de connexion (environnement de connexion de J2, lu par le démon), garde de J9
  (`files::guard::write_allowed`, `FileRef`, `FileWritten`), `private::{dir, open}`.
- Produces :
  - `screencast.rs` (J12a) : `pub(crate) async fn subscribe_sink(&self, tab_id: &str, view: ViewSize, sink:
    mpsc::Sender<Arc<v1::BrowserFrame>>) -> Result<SubscriptionId, v1::Error>` (abonné interne du démon, sans
    connexion ; mêmes accusés, même fenêtre de 2 images ; `unsubscribe` inchangé) ;
  - `recordings.rs` (démon) : `pub(crate) const MAX_DURATION: Duration = Duration::from_secs(600); pub(crate) const
    MAX_BYTES: u64 = 500 * 1024 * 1024;` ; op `start` (onglet regardé ou non ; préréglage → émulation de l'onglet par
    l'op `emulate` de J12b, rendue à la fin ; `subscribe_sink` ; dossier `<NYRIS_HOME>/browser/recordings/<id>/` 0700 ;
    images `<index>.jpg` 0600 ; `index.json` `{"frames": [{"i": 0, "t_ms": 0, "w": 1280, "h": 800}]}` réécrit par
    fichier voisin et `rename` toutes les 2 s et à l'arrêt ; ligne `browser_recordings`, `_extra` `{"state":
    "recording", "preset": …}`) ; un seul enregistrement par onglet ; au-delà de `MAX_DURATION` ou `MAX_BYTES` → arrêt,
    `state = done`, `reason = cap_time | cap_bytes` ; onglet fermé ou moteur mort → `done`, `tab_closed` ou
    `engine_crashed` ; `BrowserChanged.recording` à chaque changement d'état (et toutes les 5 s pendant
    l'enregistrement, compte et taille) ; `stop`, `list` (espace), `remove` (dossier et ligne) ; `read { id, index }` →
    `RecordingFrame` (JPEG, instant, `last`) ; identifiant hors UUID v7 → `invalid_argument` avant tout accès disque ;
  - export : `ffmpeg` cherché dans le `PATH` de connexion ; absent → `invalid_argument` « ffmpeg introuvable : installez-le
    (`brew install ffmpeg`, paquet de la distribution, `winget install ffmpeg`) » ; sinon `pub(crate) fn
    ffmpeg_args(list: &Path, out: &Path, encoder: Encoder) -> Vec<OsString>` (pur : `-hide_banner -nostdin -y -f concat
    -safe 0 -i <liste> -vsync vfr -pix_fmt yuv420p -c:v <libx264 | mpeg4> -movflags +faststart <sortie>` ; `Encoder`
    choisi par une lecture de `ffmpeg -hide_banner -encoders` : `libx264` présent, sinon `mpeg4`) ; liste `concat`
    écrite par le démon (`file '<index>.jpg'` puis `duration <s>` entre images, noms générés par le démon seulement) ;
    sortie dans un fichier temporaire du dossier de l'enregistrement, puis copiée vers `to` par la garde de J9
    (`write_allowed` ; humain `Desktop` : chemin absolu choisi dans le dialogue d'enregistrement accepté par la règle
    `files.write_outside` de J9a) → `FileWritten` ; `ffmpeg` lancé par `spawn::isolated` (`nice`, environnement de
    `env_whitelist`, `stdin: Null`, `stderr: Log` 1 Mio), 10 min au plus, tué au-delà ;
  - app `recordings.rs` : bouton « Enregistrer » dans la barre (pastille rouge et durée « Enregistrement 01:23 »),
    choix du préréglage (« Taille du panneau » ou une entrée de `PRESETS`) ; toast d'arrêt par plafond « Enregistrement
    arrêté : 10 min atteintes » ou « … 500 Mio atteints » ; liste des enregistrements de l'espace ; lecteur (images
    lues par `read` à leurs instants, lecture, pause, curseur, image par image au clavier ← →) ; « Exporter en MP4 »
    (dialogue d'enregistrement du système), « Supprimer » (confirmation).
- [ ] **Step 1 : tests rouges** : `recording_caps` (horloge simulée et faux Chrome : 600 s → arrêt `cap_time` ; images
  de 2 Mio jusqu'à 500 Mio → arrêt `cap_bytes` ; `state = done`) ; `recording_survives_unwatched_tab` ;
  `ffmpeg_args_fixed` (arguments égaux à la liste attendue pour les deux encodeurs ; identifiant `../x` refusé avant
  tout lancement ; sortie `a;$(rm).mp4` passée comme un seul argument) ; `export_without_ffmpeg` (`PATH` de test vide →
  message exact, rien lancé) ; `export_with_fake_ffmpeg` (faux `ffmpeg` du test qui écrit son `argv` et un fichier →
  `FileWritten`, environnement sans `NYRIS_*`) ; `read_frame_by_index` ; app `player_timing` (instants respectés à
  l'horloge simulée) ; `record_button_text`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 recording_caps recording_survives ffmpeg_args export_without export_with_fake read_frame
  player_timing record_button` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « navigateur : enregistrements, lecture, export MP4 ».

### Task 7 : bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/{browser_design.rs,browser_live.rs}`, `THIRD_PARTY_NOTICES.md`,
`docs/features.md` ; Test : les deux fichiers de test, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `design_end_to_end` (démon réel, faux Chrome, faux chat de J7) : `enter GRAB`, `Overlay.inspectNodeRequested` →
    `design_pick`, `pick` → `DesignElement`, note, `draw.attach` d'un PNG, `send` au chat → message composé (encadré une
    fois), deux pièces jointes, note retirée ; `tab annotations` d'un agent de l'espace → liste vide ;
  - `design_live` (`live-engines`, Chrome réel, `--test-threads=1`) : page du serveur du test, `enter GRAB`,
    `DOM.getNodeForLocation` d'un bouton puis `pick` → HTML du bouton, styles, capture non vide ; champ mot de passe de
    la page → `••••` ; `recording_live` : 3 s d'enregistrement d'une page animée → images > 0, `index.json` cohérent ;
  - `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : Design Mode et plateau (`browser-pane/annotate/`),
    contenu d'une saisie (`browser-grab-payload.ts`) ;
  - `docs/features.md` : lignes de la section « Lignes de docs/features.md ».
- [ ] **Step 1 :** écrire `design_end_to_end`, `design_live`, `recording_live` → FAIL avant le branchement final s'il
  manque un fil ; corriger la tâche en cause, pas le test.
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon → verts ; série
  `live-engines` en CI (`--test-threads=1`).
- [ ] **Step 4 : commit** « J12d : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY : `a`, `g`, `d`, Échap en Design Mode,
puis `a` tapé dans un champ hors Design Mode ; saisie d'un composant d'une page React de développement (source
affichée) ; envoi à un chat Claude et à un terminal Codex ; un enregistrement de 30 s exporté en MP4 et ouvert par le
lecteur du système.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `subscribe_sink` (abonné interne de la diffusion) pour enregistrer l'image d'un appareil ou un onglet distant | J12l, J12m |
| `quote_paths` dans `nyris-runtime` pour tout envoi de chemins à un terminal | J12j (SnapShot vers un agent), J12l |
| Design Mode sur un onglet d'un espace distant (même requête, moteur sur l'hôte) | J12m |

## Self-review

- **Couverture de la spec** : §5.8 Annoter, Saisir, Dessiner, Échap, contexte `BrowserDesign`, `setInspectMode` → 1 ;
  Saisir (HTML 8 Kio, styles, capture recadrée, source) → 2 ; Annotations (plateau, notes, intention, images collées,
  gardées par le démon, confirmation à la fermeture, `tab annotations` encadré) → 3 ; Dessiner → 4 ; Envoyer (chat,
  terminal, détails mémorisés par panneau, notes envoyées retirées, ajoutées pendant l'envoi gardées) → 3 (case), 5 ;
  Enregistrements (dossier, 10 min ou 500 Mio, lecture, MP4 si `ffmpeg`, arguments fixes) et préréglages → 6 ; §5.3
  captures du Design Mode `••••` → 2 ; §5.28 → 1 ; §5.30 (clavier, libellés) → 1, 3, 6. Hors plan et nommés :
  préréglages eux-mêmes (J12b T10), pièces jointes du chat (J7d), terminal d'agent (J6), distant (J12m).
- **Types** : `DesignMode`, `BrowserDesign`, `DesignNote`, `DesignElement`, `DesignAnnotation`, `DesignSend`,
  `DesignDraw`, `BrowserRecording`, `BrowserRecordingInfo`, `RecordingFrame`, `BrowserDesignResult` (T1) repris en T2
  à T6 ; `bound_html`, `mask_password_values`, `source_hint` (T2) en T5 ; `compose` (T5) ; `ffmpeg_args`,
  `subscribe_sink` (T6). Repris de J12a : `TabSession`, `Screencast`, `ViewSize`, `StreamChunk`, `CaptureStarted`,
  `spawn::isolated`, `workspace_of`, `Db::extra_*`, `browser_annotations`, `browser_recordings` ; de J12b :
  `BrowserPageEvent`, `Views::emit`, `require_desktop`, `PRESETS`, contexte `Browser` ; de J12c : verbes du bras 334 et
  CLI `nyris browser`. Numéros conformes à la table du §7 (336–337, 162, 40–41, 30–31, 120, 30).
- **Review Focus** : six lignes, chacune avec son test nommé (5 ; 2, 3, 5 ; 2 ; 6 ; 6 ; 1).
- **Proportion** : messages et numéros, signatures, bornes (8 Kio, 64 Kio, 8 Mio, 8 images, 10 min, 500 Mio), arguments
  de `ffmpeg`, assertions ; aucun corps de fonction ; **7 tâches**, nombre de la table du §7.
