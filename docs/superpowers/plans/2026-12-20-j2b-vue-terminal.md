# J2b — Vue du terminal : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal :** dans l'app GPUI, voir et piloter les terminaux du démon : élément de rendu, clavier et IME AZERTY,
souris, sélection, copier / coller, défilement, thèmes One Dark / Tango et polices, splits, commandes, et
ouverture sur la dernière disposition.

**Architecture :** l'app reste un rendu mince sans émulateur (approche A, spec §4) : un `ScreenModel` pur
applique l'instantané puis les images du démon ; un élément GPUI sur mesure peint une `ShapedLine` par ligne ;
un lien Tokio par terminal porte le flux et une file d'entrée ordonnée. Un `Workspace` tient l'arbre de
disposition (format partagé avec la CLI, déplacé dans `nyris-runtime`) et dispatche les commandes du
registre J1 vers le panneau actif. Le démon gagne les quelques opérations que la vue exige (relance, effacer,
réinitialiser, disposition diffusée, couleurs dynamiques, dernière sortie).

**Tech Stack :** Rust 1.100, gpui `=0.3.0`, gpui-kit `1.0.0` (`h_resizable` / `v_resizable`), tokio 1.54,
prost, rusqlite, `alacritty_terminal` 0.26.0 vendu (démon seulement).

**Spec :** `docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§2 objectifs 1, 2, 3, 6, 7, 8 ; §5.5 ;
§5.6 ; §5.7 points 4, 6, 7 ; §7 « J2b »). Plans voisins : `2026-12-18-j2a-socle-terminal.md` (protocole, démon),
`2026-12-18-j1a-fondations-ui.md` et `2026-12-18-j1b-clavier.md` (coquille, registre, keymap, réglages).
Relevés : `docs/design/j2-terminal-recon.md` (§3 GPUI, §5 réglages d'Orca), `docs/design/gpui-kit-notes.md`.
Reports de J2a : `.superpowers/sdd/2026-12-18-j2a-socle-terminal/progress.md` (tableau en fin de plan).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone à
`/private/tmp/claude-502/s/059139923432/scratchpad/orca` (commit `aa011193`) ; s'il a disparu, `git clone
https://github.com/stablyai/orca.git` puis `git checkout aa011193`. Utiles : `src/shared/terminal-themes/`
(palettes), `src/shared/keybindings/definitions-core-*.ts` (raccourcis), `src/renderer/src/components/terminal-pane/`.

## Global Constraints

- Jamais de code des crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni ouvertes ni lues.
  Code et valeurs d'Orca permis (MIT) avec mention dans `THIRD_PARTY_NOTICES.md`.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **L'app n'a pas d'émulateur** : `nyris-app` ne dépend jamais d'`alacritty_terminal` (vérifié par
  `cargo tree -p nyris-app -i alacritty_terminal`, qui doit échouer). Sélection, mots, copie : sur le modèle client.
- Correctif vendu d'`alacritty_terminal` : accesseurs et correctifs minimes, chaque ligne marquée `nyris-patch`
  et listée dans `third_party/alacritty_terminal/PATCHES.md`.
- Aucun octet tapé perdu ni doublé : une file d'entrée par terminal, une requête en vol, `busy` → même morceau
  renvoyé avant tout octet plus récent.
- Rendu par défaut (spec §5.5, habitudes Orca) : police `SF Mono` si présente, sinon `JetBrains Mono` ; taille
  **14**, graisse **500** (gras **700**) ; interligne **1,0** ; curseur **bloc clignotant** ; historique
  **5000** lignes ; thème sombre **One Dark**, clair **Tango** (valeurs d'Orca à l'octet près) suivant le mode de
  l'app ; Option-comme-Alt **désactivé** ; contraste minimal **auto** (3 sur fond sombre, 4,5 sur fond clair, 1 =
  coupé) ; gras en couleurs vives **activé** ; marge intérieure **8 px** horizontale, **6 px** verticale ;
  panneau inactif à **0,9** d'opacité.
- Raccourcis : `use_key_equivalents = false` ; macOS : ⌘ pour l'app ; Linux et Windows : Ctrl+Maj+lettre pour
  l'app, Ctrl+lettre va au terminal ; `Keystroke::parse` / `KeyBinding::new` seulement sur des littéraux du code.
  Les liaisons de contexte `Terminal` sont dans `default_bindings` (donc dans `KeymapBase`, survivent au
  rechargement).
- Jamais de `TerminalResize` à 0 colonne ou 0 ligne ; redimensionnement envoyé au plus une fois par **50 ms**.
- `settings.json` : clés inconnues et sous-clés inconnues de `terminal` conservées ; fichier invalide au
  lancement (`AppSettings.path == None`) → aucune écriture.
- Couleurs de l'app uniquement par le thème (`cx.theme()`, `nyris_ui::tokens`) ; couleurs du terminal par sa
  palette. Interface en français, libellés accessibles sur nos éléments interactifs.
- Tests GPUI qui appellent `nyris_ui::init` : `cx.executor().allow_parking()` d'abord. `nyris-app` n'a qu'un
  binaire : ses tests restent dans le crate (`#[cfg(test)]`), jamais sous `tests/`. Tests qui lancent le démon :
  aide `crates/nyris-app/src/test_support.rs` (`#[cfg(test)]`), binaires `nyris-daemon` / `nyris-pty-host` cherchés
  à côté de l'exécutable de test (`target/<profil>/`) ; s'ils manquent, test sauté avec un message, **sauf** si
  `NYRIS_REQUIRE_DAEMON_TESTS=1` (posé par la CI) : échec. Les construire avant : `nice -n 10 cargo build -j 3
  -p nyris-daemon -p nyris-pty-host`. Contenu de shell vérifié sous `#[cfg(unix)]`.
- Machine : `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3`, `uptime` avant un build complet. Aucun
  processus laissé derrière soi. CI verte sur macOS, Linux, Windows (`fmt --check`, `clippy -D warnings`, tests).
- Messages de commit en français, terminés par la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Frappe ou collage rapides pendant que le démon répond `busy`** : ordre gardé, rien de perdu ni de doublé →
   `input_queue_keeps_order_under_busy` (Task 7).
2. **Tab, Maj-Tab, Entrée, Échap, Ctrl-lettre et caractères accentués** arrivent au shell **une seule fois**
   (liaisons `Root` de gpui-kit, double chemin touche / IME) → `tab_and_shift_tab_reach_the_shell`,
   `printable_key_sent_once`, `dead_key_composes_once` (Task 8).
3. **Sortie en rafale** (`yes`) : le flux d'un abonné lent est fermé, la vue se réattache sur un instantané neuf
   sans geler l'interface → `lagging_stream_reattaches` (Task 7).
4. **Disposition qui nomme des terminaux oubliés, ou modifiée par `nyris term new` pendant que l'app est ouverte**
   → `reconcile_drops_forgotten_and_exit0_keeps_failed` (Task 4), `layout_changed_event_updates_panes` (Task 10).
5. **Collage qui contient `\e[201~`** (sortie du mode collage forcée) ou des fins de ligne CRLF →
   `paste_strips_bracket_markers`, `paste_newlines_become_cr` (Task 11).

---

### Task 1 : contrat de rendu — constantes, couleurs dynamiques, défilement exact

**Files :** Create `crates/nyris-protocol/src/term.rs`, `crates/nyris-term/tests/bits.rs` ; Modify
`crates/nyris-protocol/src/lib.rs`, `proto/nyris/v1/terminal.proto`, `third_party/alacritty_terminal/src/grid/mod.rs`,
`third_party/alacritty_terminal/PATCHES.md`, `crates/nyris-term/src/{emulator.rs,snapshot.rs}`,
`crates/nyris-daemon/src/terminals/{session.rs,frames.rs}`, `crates/nyris-cli/src/main.rs` (`screen_text` appelle
`logical_lines` : une seule façon de recoller les rangées) ; Test `crates/nyris-term/tests/roundtrip.rs`,
`crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Produces (`nyris_protocol::term`, sans dépendance nouvelle) :
  - `pub mod flags` : `BOLD, DIM, ITALIC, UNDERLINE, DOUBLE_UNDERLINE, UNDERCURL, DOTTED_UNDERLINE,
    DASHED_UNDERLINE, INVERSE, HIDDEN, STRIKEOUT: u32` (bits de `StyleRun.flags`) ; `pub mod modes` :
    `SHOW_CURSOR, APP_CURSOR, APP_KEYPAD, MOUSE_REPORT_CLICK, MOUSE_DRAG, MOUSE_MOTION, FOCUS_IN_OUT, UTF8_MOUSE,
    SGR_MOUSE, ALTERNATE_SCROLL, BRACKETED_PASTE, ALT_SCREEN, LINE_WRAP: u32` (bits de `modes`). Valeurs = bits
    d'alacritty 0.26, épinglées par test.
  - `pub enum Color { Named(u16), Indexed(u8), Rgb([u8; 3]) }`, `pub fn unpack_color(packed: u32) -> Color`
    (encodage documenté en tête de `terminal.proto`).
  - `pub struct Cell<'a> { pub text: &'a str /* caractère + combinants */, pub width: u8 /* 1, 2, 0 = espacement */,
    pub fg: u32, pub bg: u32, pub flags: u32, pub underline: Option<u32> }` ; `pub fn cells(row: &v1::Row) -> Vec<Cell<'_>>`
    (une entrée par colonne, d'après `StyleRun.text` + `widths`) ; `pub fn logical_lines(rows: &[v1::Row]) -> Vec<String>`
    (rangées `wrapped` recollées, espacements sautés, blancs de fin coupés).
- Proto (additif) : `message ColorOverride { uint32 index = 1; uint32 rgb = 2; }` (index alacritty 0–268,
  `rgb` = 0xRRGGBB) ; `TerminalSnapshot.colors = 14` (repeated), `TerminalSnapshot.scrollback_limit = 15` ;
  `Frame.colors = 12` (repeated, liste complète), `Frame.colors_changed = 13`.
- Correctif alacritty : `Grid::history_pushed(&self) -> u64`, total des lignes entrées dans l'historique (compté dans
  `scroll_up`, historique plein compris), ≤ 4 lignes `nyris-patch`.
- `Emulator::lines_pushed(&self) -> u64`, `Emulator::color_overrides(&self) -> Vec<(u16, [u8; 3])>` ;
  `Snapshot` porte `colors` et `scrollback_limit` ; `Emulator::restore` réapplique les couleurs.
- Démon : `View.scrolled` = `lines_pushed()` ; l'époque ne change plus que sur bascule d'écran, historique
  raccourci (effacement) ou redimensionnement (retirer le `ponytail` de `session.rs` sur l'historique plein).
  Une image porte `colors` / `colors_changed` quand les surcharges changent.

- [ ] **Step 1 : tests rouges**
  - `bits.rs` : `flag_bits_match_alacritty` et `mode_bits_match_alacritty` (chaque constante `==
    Flags::X.bits() as u32` / `TermMode::X.bits()`).
  - `term.rs` (`#[cfg(test)]`) : `unpack_color_kinds` (`0x0000_0101` → `Named(257)`, `0x0100_00ff` →
    `Indexed(255)`, `0x0212_3456` → `Rgb([0x12, 0x34, 0x56])`) ; `cells_expand_wide_and_zerowidth` (« a日 » +
    « e\u{301} » → 4 colonnes, `日` largeur 2 suivi d'un espacement largeur 0, `e\u{301}` une seule cellule) ;
    `logical_lines_join_wrapped_and_trim` (rangée `wrapped` « abc » + « def   » → `["abcdef"]`).
  - `roundtrip.rs` : `color_overrides_survive_roundtrip` (`\e]4;1;rgb:12/34/56\a\e]11;rgb:00/00/00\a` → `colors`
    contient `(1, 0x123456)` et `(257, 0)` ; restauré : mêmes surcharges) ; `scrollback_limit_in_snapshot`.
  - `terminals.rs` : `full_history_scrolls_exactly` (`seq 1 6000` puis `echo x` : l'image suivante a
    `history_reset == false` et `scrolled_into_history >= 1`) ; `color_override_reaches_frame`
    (`printf '\e]4;1;rgb:12/34/56\a'` → image avec `colors_changed` et l'index 1).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-term -p nyris-daemon` → échecs attendus.
- [ ] **Step 3 :** implémenter ; `PATCHES.md` complété.
- [ ] **Step 4 :** verts, clippy, fmt.
- [ ] **Step 5 :** commit « terminal : constantes de rendu partagées, couleurs dynamiques, défilement exact ».

### Task 2 : démon — relance, effacer, réinitialiser, disposition diffusée, historique réglable

**Files :** Modify `proto/nyris/v1/{terminal.proto,daemon.proto}`, `crates/nyris-daemon/src/{server.rs,terminals/mod.rs,terminals/session.rs,terminals/restore.rs}`,
`crates/nyris-runtime/src/client.rs` ; Test `crates/nyris-daemon/tests/terminals.rs`, `crates/nyris-daemon/tests/persistence.rs`.

**Interfaces :**
- Requêtes (réponse `Ok`) : `TerminalRelaunch { terminal_id }` (terminal sorti, encore connu : shell par défaut
  neuf dans `Meta.cwd`, même `terminal_id`, même historique ; passe par le chemin `reborn` avec `RESET` puis
  `\r\n` au lieu du séparateur ; sortie effacée en base ; le flux continue ; erreur `not_exited` si vivant,
  `unknown` sinon) ; `TerminalClear { terminal_id }` et `TerminalReset { terminal_id }`.
- Effacer = l'émulateur reçoit `\e[H\e[2J\e[3J` ; réinitialiser = `\ec` (RIS). Les deux sont journalisés comme
  nouvelles marques (`restore::Mark::Clear`, `Mark::Reset`, appliquées par `apply_mark`) pour que la restauration
  rejoue la même chose. Puis `\x0c` est écrit au PTY **seulement** si le dernier repère OSC 133 est A ou B
  (shell à l'invite : il redessine son invite) ; sinon rien n'est écrit.
- Événement `LayoutChanged { tree_json }` diffusé à toutes les connexions après chaque `LayoutSet` réussi.
- Réglage `terminal.scrollback` de `settings.json` (lu comme `terminal.shell_integration`) : défaut 5000, borné à
  `0..=100_000`, appliqué à la création et à la restauration ; porté par `TerminalSnapshot.scrollback_limit`.
- Client : `Connection::{terminal_relaunch, terminal_clear, terminal_reset}(&self, terminal_id: &str) -> Result<(), ClientError>`.

- [ ] **Step 1 : tests rouges** : `relaunch_exited_terminal_keeps_history` (`sh -c 'echo avant; exit 3'` →
  `TerminalExited` code 3 → relance : même id, le flux continue, l'écran montre « avant » puis une invite,
  `terminal_list` dit `exited == false`) ; `relaunch_live_terminal_refused` (code `not_exited`) ;
  `clear_survives_kill9` (historique rempli, effacer → instantané sans historique ; démon tué par PID et relancé :
  toujours vide) ; `reset_leaves_alt_screen` (`\e[?1049h` puis reset → `modes` sans `ALT_SCREEN`, identique après
  relance) ; `clear_writes_ff_only_at_prompt` (sans repère : aucun octet au PTY ; après `\e]133;A\a` : `\x0c`) ;
  `layout_set_broadcasts_layout_changed` (connexion A écrit, B reçoit le même JSON) ;
  `scrollback_setting_caps_history` (`{"terminal":{"scrollback":100}}`, `seq 1 500` → 100 lignes d'historique,
  `scrollback_limit == 100`).
- [ ] **Step 2 :** rouge. **Step 3 :** implémenter. **Step 4 :** verts (suite J2a comprise), clippy, fmt.
- [ ] **Step 5 :** commit « démon : relance, effacement et réinitialisation journalisés, disposition diffusée ».

### Task 3 : démon — repères persistés et sortie de la dernière commande (report M6)

**Files :** Create `crates/nyris-daemon/migrations/0003_terminal_marks.sql` ; Modify `crates/nyris-daemon/src/{db.rs,server.rs,terminals/osc.rs,terminals/session.rs,terminals/mod.rs}`,
`proto/nyris/v1/{terminal.proto,daemon.proto}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-cli/src/main.rs`
(aide de `--scrollback`, commentaire périmé de `term.rs:271` — reports mineurs de J2a) ; Test
`crates/nyris-daemon/tests/shell.rs`, `crates/nyris-daemon/tests/persistence.rs`.

**Interfaces :**
- `osc::Scanner::scan(&mut self, data: &[u8]) -> Vec<(Mark, usize)>` : chaque repère avec la position de sa fin dans
  `data`. La session nourrit l'émulateur par tranches entre les repères, pour lire la ligne du curseur au bon moment.
- Coordonnée de ligne : `(epoch, lines_pushed + cursor.line)`. Au repère C : début de sortie ; au repère D, même
  époque : texte des lignes `[début, ligne de D]` (`logical_lines`, plus la ligne de D jusqu'au curseur s'il n'est
  pas en colonne 0), gardé en fin si > **1 MiB** (`truncated`) ; époque changée entre C et D : pas de sortie.
- Migration `0003` : `ALTER TABLE terminals ADD COLUMN shell_ready INTEGER NOT NULL DEFAULT 0`, `last_output TEXT`,
  `last_exit_code INTEGER`, `last_phase INTEGER`. Écrits au rythme de `CWD_SAVE_EVERY` et à la sortie ; relus au
  démarrage (handover : tout ; redémarrage de la machine : `shell_ready` à faux, le reste gardé).
- Requête `TerminalLastOutput { terminal_id }` → `LastOutput { optional string text; optional int32 exit_code;
  bool truncated }` (texte absent : aucune commande finie connue) ; client `Connection::terminal_last_output(&self,
  terminal_id: &str) -> Result<v1::LastOutput, ClientError>`.

- [ ] **Step 1 : tests rouges** : `last_output_between_c_and_d` (`sh -c` qui imprime `\e]133;C\a`, « un », « deux »,
  `\e]133;D;0\a` → texte `"un\ndeux"`, code 0) ; `mark_split_across_chunks` (repère C coupé entre deux blocs :
  même résultat) ; `resize_between_c_and_d_drops_output` ; `last_output_capped` (2 MiB de sortie → `truncated`,
  ≤ 1 MiB, finit par la dernière ligne) ; `marks_survive_kill9` (sortie, `shell_ready` et dernière phase identiques
  après démon tué et relancé) ; `reboot_keeps_last_output_resets_ready`.
- [ ] **Step 2 :** rouge. **Step 3 :** implémenter. **Step 4 :** verts, clippy, fmt.
- [ ] **Step 5 :** commit « démon : repères persistés et sortie de la dernière commande ».

### Task 4 : arbre de disposition partagé (CLI et app)

**Files :** Create `crates/nyris-runtime/src/layout.rs` ; Modify `crates/nyris-runtime/{Cargo.toml (serde_json),src/lib.rs}`,
`crates/nyris-cli/src/main.rs` (retirer `parse_layout`, `active_panes`, `add_pane`, `insert_right`, `take_active` et
leurs tests, qui migrent) ; Test : `#[cfg(test)]` de `layout.rs`, `crates/nyris-cli/tests/term.rs` inchangé et vert.

**Interfaces :**
- Format figé par la CLI : panneau `{"terminal": "<id>", "active"?: bool}`, scission `{"split": "h"|"v",
  "children": [≥ 1 nœud]}` (`h` = côte à côte) ; au plus un panneau actif ; autres clés conservées. Ajout de l'app :
  `"sizes": [f32…]` (pixels logiques par enfant) sur une scission ; ignoré si sa longueur diffère du nombre d'enfants
  ou si une valeur n'est pas finie et > 0 (la CLI ajoute des enfants sans tailles).
- `pub enum Axis { H, V }` ; `pub enum Node { Pane { terminal: String, active: bool, extra: Map<String, Value> },
  Split { axis: Axis, children: Vec<Node>, sizes: Option<Vec<f32>>, extra: Map<String, Value> } }` ;
  `pub enum LayoutError { Unreadable(String) }`.
- `pub fn parse(json: &str) -> Result<Option<Node>, LayoutError>` (vide → `None`) ; `pub fn to_json(node: &Node) -> String`.
- `impl Node` : `panes(&self) -> Vec<&str>` (ordre en profondeur) ; `active(&self) -> Option<&str>` ;
  `set_active(&mut self, id: &str) -> bool` ; `insert(&mut self, target: &str, new_id: &str, axis: Axis)` (après
  `target` ; parent de même axe → frère, sinon scission imbriquée ; `new_id` devient actif ; `sizes` du parent
  modifié remis à `None`) ; `remove(&mut self, id: &str) -> Option<Option<String>>` (`None` : absent ;
  `Some(None)` : arbre vide ; `Some(Some(next))` : nouveau panneau actif = précédent dans l'ordre, sinon suivant ;
  scission à un enfant remplacée par cet enfant) ; `valid_sizes(&self) -> Option<&[f32]>`.
- `pub fn add_pane(tree: Option<Node>, id: &str) -> Node` (sémantique de la CLI : à droite du panneau actif, sinon à
  droite de tout).
- `pub fn reconcile(tree: Option<Node>, terminals: &[v1::TerminalInfo]) -> Option<Node>` : retire les panneaux
  absents de la liste ou sortis avec le code 0 ; garde les sortis avec un autre code (bandeau) ; ajoute à droite
  de la racine les terminaux vivants, non `background`, absents de l'arbre ; un seul panneau actif (le premier si
  aucun).

- [ ] **Step 1 : tests rouges** : les tests CLI migrés (`parse_layout_rejects_unknown_shapes`, cas d'`add_pane`) sous
  les noms `parse_accepts_cli_shapes`, `parse_rejects_unknown_shapes_and_two_active`, `add_pane_matches_cli` ;
  `unknown_keys_survive_roundtrip` (`{"terminal":"a","active":true,"x":1}`) ; `insert_down_nests_vertical` ;
  `insert_right_in_row_adds_sibling` ; `remove_collapses_and_picks_previous` ; `remove_last_is_empty` ;
  `sizes_mismatch_ignored` ; `reconcile_drops_forgotten_and_exit0_keeps_failed` ; `reconcile_adds_orphans_right`
  (vivant, non `background`, hors arbre) ; `reconcile_fixes_missing_active`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime layout` → rouge.
- [ ] **Step 3 :** implémenter ; la CLI appelle `layout::{parse, add_pane, to_json}`.
- [ ] **Step 4 :** `-p nyris-runtime -p nyris-cli` verts, clippy, fmt.
- [ ] **Step 5 :** commit « disposition : arbre partagé par la CLI et l'app ».

### Task 5 : modèle d'écran du client (pur)

**Files :** Create `crates/nyris-app/src/terminal/{mod.rs,model.rs}` ; Modify `crates/nyris-app/src/main.rs` (`mod terminal;`).

**Interfaces :**
- Consumes : `nyris_protocol::term::{modes, logical_lines}` (Task 1), `v1::{TerminalSnapshot, Frame, Row}`.
- Produces :
  - `pub struct ScreenModel` (champs publics en lecture : `cols, lines, cursor, modes, cursor_shape, cursor_blinking,
    title, colors: HashMap<u16, [u8; 3]>, display_offset, exited: Option<Option<i32>>`) ;
    `ScreenModel::from_snapshot(s: &v1::TerminalSnapshot) -> Self` (écran actif = `alt` si `ALT_SCREEN`, historique
    = `scrollback` de cet écran, limite = `scrollback_limit`, 5000 si 0).
  - `apply_frame(&mut self, f: &v1::Frame) -> FrameEffect`, `pub struct FrameEffect { pub history_reset: bool,
    pub scrolled: u32, pub changed_rows: Vec<u32> }` : ordre du proto (taille, `history_reset` ou défilement des
    lignes du haut vers l'historique, lignes remplacées) ; historique plafonné à la limite (les plus anciennes
    tombent) ; vue remontée : `display_offset += scrolled` (la vue ne bouge pas) ; titre passé par `sanitize_title`
    (vide → `None`) ; `colors` remplacées si `colors_changed`.
  - `row_rev(&self, viewport_row: usize) -> u64` (révision par ligne, clé du cache de l'élément) ;
    `viewport(&self) -> Vec<Option<&v1::Row>>` (`None` = historique pas encore chargé) ;
    `row_at(&self, line: i64) -> Option<&v1::Row>` (0.. = écran, -1 = juste au-dessus).
  - `scroll_lines(&mut self, delta: i32) -> Option<FetchRequest>` (positif = vers l'historique, borné) ;
    `scroll_to_bottom(&mut self)` ; `pub struct FetchRequest { pub ticket: u64, pub start: u32, pub count: u32 /* 500 */ }` ;
    `apply_fetch(&mut self, ticket: u64, rows: Vec<v1::Row>) -> bool` (jeté si une remise à zéro ou un défilement est
    arrivé depuis le ticket ; réponse vide = historique complet). `// ponytail:` sous un flot continu la page peut être
    redemandée plusieurs fois ; numérotation absolue des lignes dans `Rows` si cela gêne.
  - `visible_text(&self) -> Vec<String>`, `cursor_line_text(&self) -> String` (pour la copie et l'accessibilité).
  - `pub fn sanitize_title(raw: &str) -> String` : retire C0, C1, DEL, contrôles bidi (U+202A–202E, U+2066–2069),
    coupe aux blancs, **256** caractères au plus (puis « … »).

- [ ] **Step 1 : tests rouges** (helper `row(text)` = une `Row` à un seul `StyleRun`) : `snapshot_picks_active_grid` ;
  `frame_scrolls_rows_into_history` (écran `[a, b, c]`, `scrolled_into_history: 2`, lignes `{1: d, 2: e}` → historique
  `[b, a]`, écran `[c, d, e]`) ; `history_capped_at_limit` (limite 3, 5 lignes poussées → les 3 plus récentes) ;
  `history_reset_fetches_on_scroll` (remise à zéro puis `scroll_lines(10)` → `FetchRequest { start: 0, count: 500 }` ;
  réponse appliquée → lignes visibles ; réponse vide → plus de requête) ; `stale_fetch_discarded` ;
  `scrolled_back_view_stays_put` (`display_offset` 5 + défilement de 2 → 7) ; `resize_frame_resizes_grid` ;
  `color_overrides_replaced_on_change` ; `title_sanitized` (`"ti\u{1b}[31mtle\u{202e}\u{7}"` → `"ti[31mtle"` ;
  300 caractères → 256 finissant par « … »).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app terminal::model` → rouge.
- [ ] **Step 3-4 :** implémenter ; verts, clippy, fmt.
- [ ] **Step 5 :** commit « app : modèle d'écran du terminal (instantané, images, historique) ».

### Task 6 : couleurs, thèmes, polices, métriques et réglages du terminal

**Files :** Create `crates/nyris-app/src/terminal/theme.rs`, `crates/nyris-app/src/terminal/metrics.rs`,
`crates/nyris-ui/fonts/JetBrainsMono-{Bold,Italic,BoldItalic}.ttf` ; Modify `crates/nyris-ui/src/fonts.rs`,
`crates/nyris-app/src/settings.rs`, `THIRD_PARTY_NOTICES.md` (palettes d'Orca, fichiers de police avec version et
SHA-256).

**Interfaces :**
- `pub type Rgb = [u8; 3]` ; `pub struct TermPalette { pub ansi: [Rgb; 16], pub fg: Rgb, pub bg: Rgb, pub cursor: Rgb,
  pub cursor_text: Rgb, pub selection_bg: Rgb, pub selection_fg: Rgb }` ; `pub const ONE_DARK: TermPalette`,
  `pub const TANGO_LIGHT: TermPalette` (valeurs exactes d'Orca `popular-dark-core.ts` « One Dark » et `defaults.ts`
  « Builtin Tango Light ») ; `pub fn palette_for(mode: ThemeMode) -> &'static TermPalette`.
- `pub struct ColorOpts { pub bold_is_bright: bool, pub min_contrast: f32 }` ;
  `pub struct CellStyle { pub fg: Rgb, pub bg: Rgb, pub bold: bool, pub italic: bool, pub underline: Option<UnderlineKind /* Single | Double | Curly | Dotted | Dashed */>,
  pub strike: bool }` ; `pub fn resolve(fg: u32, bg: u32, flags: u32, p: &TermPalette, overrides: &HashMap<u16, Rgb>,
  opts: ColorOpts) -> CellStyle` : nommées 0–15 = ANSI, 256/257/258 = fg/bg/curseur, 259–266 et 268 = atténuées
  (2/3 de l'intensité), 267 = fg vif ; indexées 16–231 cube, 232–255 gris (formule xterm) ; surcharges d'abord ;
  `BOLD` + ANSI 0–7 → 8–15 si `bold_is_bright` ; `DIM` sur RVB → 2/3 ; `INVERSE` échange ; `HIDDEN` → fg = bg ;
  puis `ensure_contrast`.
- `pub fn min_contrast_auto(bg: Rgb) -> f32` (luminance relative < 0,5 → 3,0, sinon 4,5) ;
  `pub fn ensure_contrast(fg: Rgb, bg: Rgb, min: f32) -> Rgb` (éclaircit ou assombrit `fg` jusqu'au ratio, via
  `nyris_ui::contrast::ratio` ; `min <= 1` → inchangé).
- `pub struct CellMetrics { pub width: Pixels, pub height: Pixels, pub baseline: Pixels }`,
  `CellMetrics::FALLBACK` (8 × 17 px, les valeurs du démon) ; `pub fn cell_metrics(advance: f32, ascent: f32,
  descent: f32, line_height: f32, scale: f32) -> Option<CellMetrics>` (largeur et hauteur arrondies au pixel de
  l'écran ; `None` si une mesure est ≤ 0 : le système de texte des tests est vide) ;
  `pub fn grid_size(area: Size<Pixels>, padding: (f32, f32), m: &CellMetrics) -> Option<(u16, u16)>` (`None` sous
  2 colonnes ou 1 ligne) ; `pub fn pick_family(available: &[String], wanted: Option<&str>) -> String`.
- `settings.rs` : `pub struct TerminalSettings { pub font_family: Option<String>, pub font_size: f32 /* 14, 6..=72 */,
  pub line_height: f32 /* 1.0, 0.8..=2.0 */, pub cursor_style: CursorStyle /* Block | Bar | Underline */,
  pub cursor_blink: bool, pub option_as_alt: bool, pub minimum_contrast: Option<f32> /* None = auto, 1..=21 */,
  pub bold_is_bright: bool, pub padding: (f32, f32) }` ; `impl Settings { pub fn terminal(&self) -> (TerminalSettings,
  Vec<String> /* avertissements */); pub fn set_terminal_font_size(&mut self, size: Option<f32>) }` (clés sous
  `"terminal"` ; valeur invalide → défaut + avertissement, le reste du fichier reste valide ; `None` retire la clé ;
  sous-clés inconnues, dont `shell_integration` et `scrollback` du démon, conservées).
- Polices : ajout de JetBrains Mono Bold, Italic, BoldItalic (release officielle, même version que Regular/Medium).

- [ ] **Step 1 : tests rouges** : `palettes_match_orca` (One Dark : fond `#282c34`, rouge `#e06c75`, blanc vif
  `#ffffff` ; Tango : fond `#ffffff`, texte `#2e3434`, jaune `#8e7700`) ; `indexed_cube_and_grays` (16 → `#000000`,
  196 → `#ff0000`, 231 → `#ffffff`, 232 → `#080808`, 255 → `#eeeeee`) ; `bold_bright_inverse_hidden` ;
  `dim_named_and_rgb` ; `overrides_win` ; `ensure_contrast_reaches_minimum` (`#3a3f4b` sur `#282c34`, min 3 → ratio
  ≥ 3 ; min 1 → inchangé) ; `min_contrast_auto_by_luminance` ; `cell_metrics_round_to_device_pixels` (avance 8,43,
  échelle 2 → 8,5) ; `cell_metrics_none_when_empty` ; `grid_size_never_zero` ; `pick_family_fallbacks` (voulue
  présente → elle ; absente avec « SF Mono » disponible → « SF Mono » ; sinon « JetBrains Mono ») ;
  `terminal_settings_defaults_and_clamps` ; `invalid_terminal_key_warns_and_defaults` (`"font_size": "grand"` → 14
  + un avertissement, `option_as_alt: true` lu) ; `font_size_save_keeps_terminal_subkeys`
  (`{"terminal":{"shell_integration":false,"font_size":14}}` → 16 → `shell_integration` toujours `false`) ;
  `#[gpui::test] terminal_fonts_registered` (`all_font_names()` contient « JetBrains Mono », si la plateforme de test
  charge les polices ; sinon le test le dit et passe).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « app : palettes One Dark et Tango, couleurs du terminal, polices et réglages ».

### Task 7 : élément terminal et lien au démon

**Files :** Create `crates/nyris-app/src/terminal/{view.rs,element.rs,link.rs,input_queue.rs}`,
`crates/nyris-app/src/test_support.rs` (`#[cfg(test)]` : démon et pty-host d'un `NYRIS_HOME` temporaire, arrêtés par
PID au `Drop`) ; Modify `.github/workflows/ci.yml` (`NYRIS_REQUIRE_DAEMON_TESTS: 1` sur `cargo test --workspace`) ;
Test : `#[cfg(test)]` des modules (tests au démon réel dans `link.rs`).

**Interfaces :**
- Consumes : `ScreenModel` (Task 5), `resolve`, `palette_for`, `cell_metrics`, `grid_size`, `TerminalSettings` (Task 6),
  `Connection::{terminal_attach, terminal_input, terminal_resize, terminal_scrollback, terminal_set_client_info,
  terminal_relaunch, terminal_clear, terminal_reset, terminal_list}`.
- `link.rs` : `pub enum Outbound { Input(Vec<u8>), Resize(u16, u16), Scrollback(FetchRequest), ClientInfo(v1::TerminalSetClientInfo),
  Relaunch, Clear, Reset }` ; `pub enum Inbound { Update(TerminalUpdate), Rows { ticket: u64, rows: Vec<v1::Row> },
  Reattaching, Forgotten }` ; `pub struct Link { pub tx: tokio::sync::mpsc::UnboundedSender<Outbound>, pub rx:
  async_channel::Receiver<Inbound>, _task: Task<Result<(), JoinError>> }` ; `pub fn spawn_link(conn: Arc<Connection>,
  terminal_id: String, size: (u16, u16), cx: &App) -> Link` (tâche Tokio, lâchée avec le `Link`, propriétaire du `TerminalStream` : son `Drop`, qui envoie déjà
  `TerminalDetach`, s'exécute là où tourne un exécuteur) ; `#[cfg(test)] pub fn test_link() -> (Link,
  UnboundedReceiver<Outbound>, async_channel::Sender<Inbound>)`.
- Fin de flux (`next() == None`) : `terminal_list` ; terminal absent → `Forgotten` ; sinon `Reattaching` puis
  réattache (attente 100 ms doublée jusqu'à 2 s), l'instantané neuf arrive comme un `Update`.
- `input_queue.rs` : `pub struct InputQueue` ; `push(&mut self, op: QueuedOp)` (`QueuedOp::{Input(Vec<u8>), Resize(u16, u16)}`) ;
  `next_request(&mut self) -> Option<QueuedOp>` (rien tant qu'une requête est en vol ; octets en attente recollés
  jusqu'à **64 KiB**, jamais à travers un `Resize`) ; `on_result(&mut self, r: SendResult)`, `pub enum SendResult { Ok, Busy, Exited, Failed }` (`Ok` → suivant ;
  `Busy` → le même morceau repart en premier après 10 ms doublés jusqu'à 200 ms ; `Exited` → octets en attente
  jetés, le bandeau le montre ; `Failed` (connexion perdue) → octets en attente jetés, la réattache repart d'un
  instantané neuf). La file vit dans la tâche du lien, qui seule voit les réponses.
- `view.rs` : `pub struct TerminalView` (`Entity`) avec `terminal_id`, `ScreenModel`, `Link`, `FocusHandle`, métriques,
  `cwd: Option<String>` ; `pub fn new(terminal_id: String, link: Link, settings: &TerminalSettings, window: &mut Window,
  cx: &mut Context<Self>) -> Self` ; `pub fn send(&mut self, bytes: Vec<u8>)` (défile en bas) ; `set_exited(&mut self,
  code: Option<i32>, cx)` ; `focus_handle(&self) -> &FocusHandle`. Racine : `key_context("Terminal")`,
  `track_focus`. Focus gagné → `Resize` (devient pilote, spec §5.7.4), `ClientInfo` (fg/bg de la palette, taille de
  cellule), `\e[I` si `FOCUS_IN_OUT` ; perdu → `\e[O`. Thème ou police changés → cache vidé, `ClientInfo` renvoyé.
- `element.rs` : `pub struct TerminalElement` (`impl Element`) : `prepaint` mesure la grille (`grid_size`, `Resize`
  retardé à 50 ms si la taille change), prépare par ligne un `LineInput { text: SharedString, runs: Vec<TextRun>,
  bgs: Vec<(Range<u16>, Hsla)> }` en cache clé `(row_rev, génération palette/police)`, `shape_line(text, size, runs,
  Some(cell_w))` ; `paint` : fond, plages de fond (`paint_quad`), sélection, texte (soulignés et barrés par
  `TextRun`), curseur (bloc plein avec le caractère recoloré en `cursor_text` ; barre 2 px ; souligné 2 px ; bloc
  creux sans focus ; caché si `SHOW_CURSOR` absent), surimpression de pré-édition IME au curseur, puis
  `window.handle_input`. Clignotement : 530 ms, panneau focalisé seulement, relancé à chaque frappe. Grille d'une autre taille que la
  vue (client non pilote, spec §5.7.4) : peinte telle quelle dans un masque de contenu (`with_content_mask`),
  rognée ou avec marge.
  `#[cfg(test)] painted_lines: Vec<SharedString>` relevé dans la vue.
- Bandeau de sortie (sous la grille, hors grille) : « [processus terminé (code N)] — Entrée pour relancer », ou
  « [processus terminé] — Entrée pour relancer » si le code est inconnu ; `debug_selector("exit-banner")`.

- [ ] **Step 1 : tests rouges**
  - `input_queue_keeps_order_under_busy` (pur : « a », « b » → une requête « ab » ; `Busy` → « ab » de nouveau,
    puis « c » poussé pendant le vol part après ; un `Resize` entre deux entrées reste à sa place).
  - `#[gpui::test] snapshot_renders_rows` (`test_link`, instantané « hello » → `painted_lines[0] == "hello"`).
  - `#[gpui::test] resize_sent_once_after_debounce` (fenêtre 800 × 600, `CellMetrics::FALLBACK`, horloge avancée de
    60 ms → exactement un `Resize(cols, rows)` avec `cols = floor((800 - 16) / 8)`).
  - `#[gpui::test] zero_size_never_resizes`.
  - `#[gpui::test] focus_sends_resize_and_focus_report` (`FOCUS_IN_OUT` → `\e[I` puis `\e[O` au départ du focus).
  - `#[gpui::test] foreign_size_is_clipped` (images 200 × 80 dans une vue plus petite : aucune ligne peinte hors des
    bornes, `painted_lines.len()` = lignes visibles).
  - `#[gpui::test] theme_switch_repaints_and_resends_client_info` (`set_theme_choice(Light)` → palette Tango, cache
    vidé, un `Outbound::ClientInfo` avec fond `0xffffff` et texte `0x2e3434`).
  - `link.rs` (démon réel, `#[cfg(unix)]`) : `link_echo_roundtrip` (`echo hi` → le modèle montre « hi ») ;
    `lagging_stream_reattaches` (pendant `yes`, ne pas lire `Inbound` 2 s → `Reattaching` puis un instantané,
    modèle cohérent, aucun panic) ; `forgotten_terminal_reports_forgotten` (sortie puis `terminal_kill`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-app terminal -- --test-threads=3` → rouge.
- [ ] **Step 3 :** implémenter (le `Shell` n'est pas encore branché : Task 10).
- [ ] **Step 4 :** verts, clippy, fmt ; `cargo tree -p nyris-app -i alacritty_terminal` échoue.
- [ ] **Step 5 :** commit « app : élément terminal, lien au démon et file d'entrée ordonnée ».

### Task 8 : clavier, IME, Option comme Alt, contexte `Terminal`

**Files :** Create `crates/nyris-app/src/terminal/keys.rs` ; Modify `terminal/view.rs`, `terminal/element.rs`,
`crates/nyris-app/src/keymap/defaults.rs`, `docs/superpowers/specs/2026-12-18-j1-design.md` (§5.5 : défauts Linux /
Windows en Ctrl+Maj, spec J2 §5.7 point 7).

**Interfaces :**
- `pub struct KeyEncodeCtx { pub app_cursor: bool, pub option_as_alt: bool, pub macos: bool }` ;
  `pub fn encode(ks: &gpui::Keystroke, ctx: &KeyEncodeCtx) -> Option<Vec<u8>>` (`None` : la frappe continue vers
  le gestionnaire de texte). Table (recon §3.3) : Entrée `\r`, Tab `\t`, Maj-Tab `\e[Z`, Retour arrière `\x7f`,
  Ctrl-Retour arrière `\x08`, Échap `\e` ; flèches `\e[A..D` (`\eOA..D` en `APP_CURSOR`), modifiées `\e[1;<m>A`
  avec `m = 1 + Maj + 2·Alt + 4·Ctrl` ; Début / Fin `\e[H` / `\e[F` (`\eOH` / `\eOF`) ; Insérer, Suppr, Page préc.,
  Page suiv. `\e[2~ \e[3~ \e[5~ \e[6~` (modifiées `\e[3;<m>~`) ; F1–F4 `\eOP..\eOS` (modifiées `\e[1;<m>P`) ; F5–F12
  `\e[15~ \e[17~ \e[18~ \e[19~ \e[20~ \e[21~ \e[23~ \e[24~` ; Ctrl-a..z `0x01..0x1a` (Ctrl-Maj-lettre non liée :
  même octet), Ctrl-Espace / Ctrl-@ `\x00`, Ctrl-[ `\e`, Ctrl-\ `\x1c`, Ctrl-] `\x1d`, Ctrl-/ `\x1f` ; Alt (Linux,
  Windows, ou macOS avec `option_as_alt`) + touche → `\e` + caractère de `key` (Maj appliquée) ; macOS sans
  `option_as_alt` : Option-Gauche / Option-Droite → `\eb` / `\ef` (habitude xterm.js d'Orca), autre Option-touche →
  `None` ; ⌘-Gauche / ⌘-Droite → `\x01` / `\x05` (Orca) ; touche imprimable sans Ctrl ni Alt → `None` ; ⌘ + autre →
  `None`.
- `TerminalView` : `on_key_down` sur la racine : texte en composition (`marked`) → rien (l'IME décide) ; bandeau de
  sortie et Entrée → `Outbound::Relaunch` ; Maj-Page préc. / Page suiv. / Début / Fin → défilement local ;
  sinon `encode` → `send` + `stop_propagation`.
- `impl EntityInputHandler for TerminalView` : `replace_text_in_range` → texte UTF-8 envoyé, pré-édition effacée ;
  `replace_and_mark_text_in_range` → pré-édition affichée, rien d'envoyé ; `unmark_text` ; `marked_text_range` /
  `text_for_range` / `selected_text_range` sur la seule pré-édition ; `bounds_for_range` → cellule du curseur (fenêtre
  de candidats IME) ; `character_index_for_point` → `None`.
- `struct TerminalInputHandler { inner: ElementInputHandler<TerminalView> }` (`impl gpui::InputHandler`, délègue tout)
  avec `apple_press_and_hold_enabled() -> false` : une touche maintenue se répète (vim) au lieu d'ouvrir le menu
  d'accents. Passé à `window.handle_input`.
- `default_bindings` : contexte `Terminal`, `tab`, `shift-tab`, `shift-f10` → `gpui::NoAction` (masquent
  `Root` et le menu contextuel de gpui-kit) ; Linux et Windows : `ctrl-k` → `ctrl-shift-k`, `ctrl-b` →
  `ctrl-shift-b`, `ctrl-w` → `ctrl-shift-w`, `ctrl-q` → `ctrl-shift-q` (Linux) ; macOS inchangé.
  `defaults_cover_spec_table` devient une table `(mac, linux, windows, action, contexte)` comparée telle quelle.
  Repli si `NoAction` ne laisse pas la frappe atteindre `on_key_down` (vu par `tab_and_shift_tab_reach_the_shell`) :
  un `cx.intercept_keystrokes` qui, terminal focalisé, encode ces trois touches et arrête la propagation.

- [ ] **Step 1 : tests rouges** : `encode_table` (≈ 45 lignes `(frappe, app_cursor, option_as_alt, macos, octets)`) ;
  `printable_goes_to_input_handler` (`a`, `shift-a`, `alt-e` sur macOS sans `option_as_alt` → `None`) ;
  `#[gpui::test] tab_and_shift_tab_reach_the_shell` (vue dans une fenêtre `Root` avec les défauts installés :
  `tab shift-tab` → `\t`, `\e[Z`) ; `#[gpui::test] printable_key_sent_once` (`simulate_input("é")` → octets
  exactement `"é"`) ; `#[gpui::test] dead_key_composes_once` (`replace_and_mark_text_in_range("^")` → rien ;
  `replace_text_in_range("ê")` → `"ê"` seul) ; `#[gpui::test] keys_during_composition_go_to_ime` (pré-édition
  active, `backspace` → rien) ; `#[gpui::test] app_shortcut_wins_over_terminal` (`secondary-k` ouvre la palette sans
  octet ; sous Linux et Windows `ctrl-k` → `\x0b`) ; `#[gpui::test] ctrl_c_reaches_shell` ;
  `#[gpui::test] enter_relaunches_exited_pane` ; `defaults_cover_spec_table` (nouvelle table) ;
  `no_dead_keys_in_defaults`, `no_default_chord_shadows_a_single_key` toujours verts.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt ; spec J1 §5.5 mise à jour.
- [ ] **Step 5 :** commit « app : clavier du terminal, IME et touches mortes, Ctrl+Maj sous Linux et Windows ».

### Task 9 : souris, sélection, défilement

**Files :** Create `crates/nyris-app/src/terminal/{selection.rs,mouse.rs}` ; Modify `terminal/view.rs`, `terminal/element.rs`.

**Interfaces :**
- `selection.rs` : `pub struct GridPoint { pub line: i64 /* 0.. écran, < 0 historique */, pub col: u16 }` ;
  `pub enum SelectionKind { Simple, Word, Line, Block }` ; `pub struct Selection` avec `new(at: GridPoint, kind)`,
  `extend(&mut self, to: GridPoint)`, `shift(&mut self, lines: i64)` (défilement vers l'historique),
  `contains(&self, p: GridPoint, model: &ScreenModel) -> bool`, `text(&self, model: &ScreenModel) -> String`
  (rangées `wrapped` recollées, espacements de caractères larges sautés, blancs de fin coupés ; `Block` : colonnes
  par ligne) ; `pub const WORD_SEPARATORS: &str = ",│`|:\"' ()[]{}<>\t";` (défaut d'alacritty). La vue efface la
  sélection si `FrameEffect.history_reset` ou si `changed_rows` la touche ; `shift(scrolled)` sinon.
- `mouse.rs` : `pub enum MouseMode { Off, Click, Drag, Motion }`, `pub fn mouse_mode(modes: u32) -> MouseMode` ;
  `pub enum ReportButton { Left, Middle, Right, WheelUp, WheelDown }`, `pub enum MouseAction { Press, Release, Move }` ;
  `pub fn encode_mouse(b: Option<ReportButton>, a: MouseAction, cell: (u16, u16), mods: Modifiers, modes: u32) ->
  Option<Vec<u8>>` (SGR `\e[<b;x;yM` / `m` si `SGR_MOUSE`, sinon `\e[M` + 3 octets `32 + …`, `None` au-delà de la
  colonne ou ligne 223 sans `UTF8_MOUSE` ; bits : Maj 4, Alt 8, Ctrl 16, mouvement 32, molette 64) ;
  `pub struct ScrollAccumulator` avec `lines(&mut self, delta_px: f32, cell_h: f32, sensitivity: f32) -> i32`
  (fractions gardées ; sensibilité Orca **1,15**, **5** avec Alt, **1** quand l'application reçoit la molette) ;
  `pub fn cell_at(pos: Point<Pixels>, origin: Point<Pixels>, padding: (f32, f32), m: &CellMetrics, cols: u16,
  lines: u16) -> (u16, u16)` (borné).
- Comportement de la vue : clic → focus du panneau ; rapport souris actif et Maj non tenue → `encode_mouse` envoyé ;
  sinon sélection locale (1 clic `Simple`, Alt `Block`, 2 clics `Word`, 3 clics `Line`, Maj-clic étend) ;
  molette : rapport actif → boutons de molette ; écran alternatif + `ALTERNATE_SCROLL` → flèches (`\eOA`/`\eOB` en
  `APP_CURSOR`) ; sinon défilement local (`scroll_lines`, `Outbound::Scrollback` au besoin) ; curseur de souris
  I-beam sur la grille, flèche quand l'application reçoit la souris ; saisie → retour en bas.

- [ ] **Step 1 : tests rouges** : `word_selection_uses_separators` (« ls /tmp/foo bar », double-clic sur `f` →
  « /tmp/foo ») ; `line_selection_joins_wrapped` ; `block_selection_columns` ; `copy_skips_wide_spacers_and_trims`
  (« 日本   » → « 日本 ») ; `selection_shifts_with_scroll` ; `selection_cleared_when_rows_change` ;
  `sgr_mouse_encoding` (gauche en (0, 0) → `\e[<0;1;1M`, relâché → `\e[<0;1;1m`, molette haut avec Ctrl →
  `\e[<80;1;1M`) ; `x10_mouse_encoding_and_limit` (colonne 300 → `None`) ; `scroll_accumulator_fractions`
  (3 × 0,4 ligne → 0, 0, 1) ; `cell_at_clamps` ; `#[gpui::test] shift_bypasses_reporting` (`MOUSE_REPORT_CLICK`,
  Maj-clic → aucun octet, une sélection) ; `#[gpui::test] alternate_scroll_sends_arrows` (`ALT_SCREEN |
  ALTERNATE_SCROLL`, 3 lignes vers le bas → `\e[B` × 3, `\eOB` × 3 en `APP_CURSOR`) ;
  `#[gpui::test] wheel_scrolls_history_and_fetches` (après remise à zéro → `Outbound::Scrollback` `start 0, count 500`).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « app : souris, sélection et défilement du terminal ».

### Task 10 : espace de travail — splits, focus, dernière disposition, événements

**Files :** Create `crates/nyris-app/src/workspace.rs` ; Modify `crates/nyris-app/src/{shell.rs,main.rs,commands.rs,keymap/defaults.rs}` ;
Test : `#[cfg(test)]` de `workspace.rs` (dont les tests au démon réel, `#[cfg(unix)]`) et de `shell.rs`.

**Interfaces :**
- Consumes : `layout::{Node, Axis, parse, to_json, reconcile}` (Task 4), `TerminalView`, `spawn_link` (Task 7),
  `Connection::{layout_get, layout_set, terminal_list, terminal_create, terminal_kill}`.
- Produces (dans `commands.rs`, catégorie « Terminal », avec entrée de registre, gestionnaire sur la racine du
  `Shell` et défauts de Task 11) : `NewTerminal` « Nouveau terminal », `SplitRight` « Scinder à droite »,
  `SplitDown` « Scinder en bas », `ClosePane` « Fermer le panneau », `FocusNextPane` « Panneau suivant »,
  `FocusPrevPane` « Panneau précédent ». `every_command_has_label_and_category` et `every_command_is_wired` restent
  verts à ce commit.
- `pub struct Workspace { tree: Option<Node>, panes: HashMap<String, Entity<TerminalView>>, conn: Option<Arc<Connection>>,
  splits: HashMap<Vec<usize>, Entity<ResizableState>>, last_written: Option<String> }` ; méthodes :
  `connected(&mut self, conn: Arc<Connection>, window, cx)` (`layout_get` + `terminal_list` → `reconcile` → vues et
  liens ; `layout_set` si l'arbre a changé ; disposition illisible → avertissement loggé, `reconcile(None, …)`) ;
  au **lancement**, `reconcile` qui rend `None` → `new_terminal` (pas d'écran d'accueil, spec §2 objectif 3) ;
  `disconnected(&mut self, cx)` (liens lâchés, écrans gardés, atténués) ; `on_event(&mut self, e: v1::Event, window, cx)` ;
  `resync(&mut self, window, cx)` ; `new_terminal(&mut self, axis: Axis, window, cx)` (dossier = `cwd` du panneau actif,
  sinon le dossier personnel ; taille = celle du panneau actif, sinon 80 × 24 ; inséré après le panneau actif) ;
  `close_active(&mut self, window, cx)` (`terminal_kill`, retrait, focus au nouveau panneau actif) ;
  `focus_pane(&mut self, forward: bool, window, cx)` ; `active_view(&self) -> Option<Entity<TerminalView>>` ;
  `focus_active(&self, window, cx) -> bool`. Toute modification (insertion, retrait, panneau actif, fin de glissement
  d'un séparateur) → `layout_set(to_json)` et `last_written`.
- Événements : `TerminalExited` code 0 → panneau fermé (`terminal_kill` pour l'oublier) ; autre code ou inconnu →
  `set_exited` (bandeau) ; `TerminalTitle` → titre (déjà nettoyé par le modèle) ; `TerminalCwd` → `cwd` de la vue ;
  `LayoutChanged` différent de `last_written` → `reconcile` avec la liste, nouvelles vues au besoin.
- `shell.rs` : la connexion devient `Arc<Connection>` partagée avec le `Workspace` ; la boucle d'événements relaie
  tous les événements par un canal ; `pub(crate) enum Pumped { Event(v1::Event), Resync, Closed }` et
  `pub(crate) async fn next_event(rx: &mut broadcast::Receiver<v1::Event>) -> Pumped` (`Lagged` → `Resync` :
  `status`, `terminal_list` et `layout_get` relus) ; zone principale = `Workspace` (état vide J1 gardé quand l'arbre
  est vide, avec l'indication du raccourci de `NewTerminal` lu dans le keymap) ; F6 vers `Main` → `focus_active`
  sinon la région ; titre de la fenêtre et barre de titre : titre du panneau actif.
- Rendu : panneau = vue, `opacity(0.9)` s'il n'est pas actif ; scission `h` / `v` = `h_resizable` / `v_resizable`
  de gpui-kit avec un `ResizableState` par chemin de nœud, `size` initiale depuis `valid_sizes`, `on_resize` →
  `sizes` = `state.sizes()` puis sauvegarde. Tout changement de structure (insertion, retrait, `LayoutChanged`)
  jette tous les `ResizableState`, recréés depuis `sizes` : un chemin de nœud ne désigne plus le même nœud.
- Dernier panneau fermé pendant la session → état vide J1, avec l'indication du raccourci de `NewTerminal`.

- [ ] **Step 1 : tests rouges** : `lagged_becomes_resync` (tokio : `broadcast` de capacité 1 débordé → `Pumped::Resync`) ;
  `f6_moves_focus_between_regions` mis à jour (aide `focused_region` en `contains_focused`) et
  `#[gpui::test] f6_lands_in_active_pane` ; démon réel : `opens_on_last_layout` (deux terminaux et une
  disposition `h` avec le second actif → deux vues, le second focalisé) ; `split_and_close_update_layout`
  (`NewTerminal`, `SplitDown`, `ClosePane` → `layout_get` du démon a la forme attendue, le terminal fermé est absent
  de `terminal_list`) ; `exit_zero_closes_pane_nonzero_keeps_banner` (`exit` → panneau retiré ; `exit 3` →
  `exit-banner` présent, Entrée → relance) ; `layout_changed_event_updates_panes` (une autre connexion fait
  `add_pane` + `layout_set` → deux panneaux sans relance de l'app) ; `reconnect_reattaches_panes` (démon arrêté puis
  `RetryDaemon` → mêmes panneaux, écrans restaurés) ; `empty_layout_at_launch_opens_a_terminal` (démon neuf →
  un panneau, focalisé) ; `closing_last_pane_shows_empty_state`.
- [ ] **Step 2-4 :** binaires du démon construits, rouge (`NYRIS_REQUIRE_DAEMON_TESTS=1`), implémenter, verts +
  clippy + fmt.
- [ ] **Step 5 :** commit « app : splits, focus entre panneaux, ouverture sur la dernière disposition ».

### Task 11 : commandes du terminal, presse-papiers, taille de police

**Files :** Create `crates/nyris-app/src/terminal/clipboard.rs` ; Modify `crates/nyris-app/src/{commands.rs,keymap/defaults.rs,shell.rs,workspace.rs}`,
`terminal/view.rs`.

**Interfaces :**
- `actions!` ajoutées (dans `commands.rs`, catégorie « Terminal » ; les six de Task 10 existent déjà) :
  `TerminalCopy` « Copier », `TerminalPaste` « Coller », `TerminalSelectAll`
  « Tout sélectionner », `TerminalClear` « Effacer l'écran et l'historique », `TerminalReset` « Réinitialiser le
  terminal », `FontSizeIncrease` « Augmenter la taille de police », `FontSizeDecrease` « Diminuer la taille de
  police », `FontSizeReset` « Rétablir la taille de police », `CopyTerminalContext` « Copier le contexte du
  terminal ». Gestionnaires sur la racine du `Shell` (joignables depuis la palette et `every_command_is_wired`),
  qui agissent sur le panneau actif ; sans panneau, seules `NewTerminal` et la taille de police agissent.
- Défauts de toutes les actions du terminal (macOS / Linux et Windows / contexte ; ceux des six actions de Task 10
  arrivent ici) : `NewTerminal` `cmd-t` / `ctrl-shift-t` / global ; `SplitRight`
  `cmd-d` / `ctrl-shift-d` / `Terminal` ; `SplitDown` `cmd-shift-d` / `alt-shift-d` / `Terminal` ; `ClosePane`
  `cmd-w` / `ctrl-shift-w` / `Terminal` (gagne sur `CloseWindow` dans un terminal) ; `FocusNextPane` `cmd-alt-down` /
  `ctrl-alt-down` / `Terminal` ; `FocusPrevPane` `cmd-alt-up` / `ctrl-alt-up` / `Terminal` ; `TerminalCopy` `cmd-c` /
  `ctrl-shift-c` / `Terminal` ; `TerminalPaste` `cmd-v` / `ctrl-shift-v` et `shift-insert` / `Terminal` ;
  `TerminalSelectAll` `cmd-a` / `ctrl-shift-a` / `Terminal` ; `FontSizeIncrease` `secondary-=` et `secondary-+` ;
  `FontSizeDecrease` `secondary--` ; `FontSizeReset` `secondary-0` (globaux) ; `TerminalClear`, `TerminalReset`,
  `CopyTerminalContext` : sans raccourci (Orca).
- `clipboard.rs` : `pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8>` (retire `\e[200~` et `\e[201~` où
  qu'ils soient, CRLF et LF → CR, encadré par `\e[200~` … `\e[201~` si `BRACKETED_PASTE`) ;
  `pub enum ContextSource { Selection, LastOutput, Screen }` ; `pub fn context_text(selection: Option<String>,
  last: Option<v1::LastOutput>, screen: Vec<String>) -> (String, ContextSource)`.
- Copier : texte de la sélection → `cx.write_to_clipboard` (rien sans sélection). Coller : `read_from_clipboard` →
  `paste_bytes` → file d'entrée (morceaux de 64 KiB), sélection effacée, retour en bas. Tout sélectionner : de la
  plus ancienne ligne chargée à la dernière ligne de l'écran. Copier le contexte : sélection, sinon
  `terminal_last_output`, sinon écran visible avec le toast « Sortie de la dernière commande indisponible : écran
  copié. ». Effacer / Réinitialiser → `Outbound::Clear` / `Reset`. Taille de police : ±1 dans `6..=72`, rétablir =
  clé retirée ; enregistrée par `set_terminal_font_size` + `settings::save` (sauf `path == None`) ; toutes les vues
  remesurent.

- [ ] **Step 1 : tests rouges** : `paste_strips_bracket_markers` (`"a\e[201~b"` en mode crochets →
  `"\e[200~ab\e[201~"`) ; `paste_newlines_become_cr` (`"a\r\nb\nc"` → `"a\rb\rc"`) ; `context_falls_back`
  (sélection > dernière sortie > écran) ; `every_command_has_label_and_category` et `every_command_is_wired`
  (existants, verts avec les 15 actions du terminal) ; `defaults_cover_spec_table` (lignes du terminal ajoutées) ;
  `#[gpui::test] copy_writes_selection_to_clipboard` ; `#[gpui::test] paste_goes_through_input_queue` (presse-papiers
  « ls\n » → `Input("ls\r")`) ; `#[gpui::test] font_size_commands_save_and_resize` (`settings.json` temporaire avec
  `{"terminal":{"shell_integration":false}}` → `FontSizeIncrease` → `font_size` 15, `shell_integration` gardé, un
  `Resize` suit) ; `#[gpui::test] close_pane_shortcut_beats_close_window` (terminal focalisé, `secondary-w` → panneau
  fermé, fenêtre ouverte).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « app : commandes du terminal, copier / coller, taille de police ».

### Task 12 : accessibilité, vérification de bout en bout, documentation

**Files :** Modify `terminal/element.rs`, `terminal/view.rs`, `docs/features.md`, `docs/superpowers/specs/2026-12-18-j2-terminal-design.md`
(§7 : reports listés dans « Décisions du planificateur »), `THIRD_PARTY_NOTICES.md`.

**Interfaces :**
- `TerminalElement` : `id()` stable, `a11y_role() -> Some(Role::Terminal)`, `write_a11y_info` : `set_label("Terminal —
  <titre>")` (« Terminal » sans titre), `set_value(<lignes visibles>)`, `set_description("Ligne du curseur : <texte>")` ;
  ces textes ne sont calculés que si `window.is_a11y_active()`.
- Bandeau de sortie : bouton gpui-kit « Relancer » (focusable, `accessibility_label("Relancer le terminal")`) en plus
  d'Entrée.

- [ ] **Step 1 : test rouge** `#[gpui::test] a11y_exposes_text_and_cursor_line` (`simulate_accessibility_activation`,
  écran « bonjour » curseur ligne 0 → `debug_a11y_tree_json()` contient le rôle terminal, « bonjour » et « Ligne du
  curseur : bonjour »).
- [ ] **Step 2-4 :** rouge, implémenter, verts ; suite complète `--workspace` + clippy + fmt.
- [ ] **Step 5 : vérification manuelle** (Mac du propriétaire, `NYRIS_HOME` temporaire, une seule app, arrêtée par
  PID ; résultats dans le rapport) : touches mortes AZERTY (`^e`, `¨i`), IME japonais, répétition d'une touche
  maintenue dans vim ; vim, less, htop (souris), tmux, Claude Code ; couleurs 256 et truecolor ; é, 日本, emoji
  alignés ; défilement fluide ; `yes` 10 s sans gel ; ⌘T, ⌘D, ⌘⇧D, ⌘W, ⌘⌥↑/↓, ⌘C, ⌘V, ⌘=, ⌘-, ⌘0 en AZERTY (noter ceux
  qui ne répondent pas) ; F6 ; quitter puis rouvrir : panneaux et sorties identiques ; `nyris daemon stop` puis
  relance ; `nyris term new` app ouverte ; « SF Mono » trouvée ou non.
- [ ] **Step 6 :** `docs/features.md` : cocher les éléments J2b (terminal xterm, splits et opacité, défilement,
  copier le contexte, réinitialiser, thèmes / contraste / gras vif, Option comme Alt) et noter les reports ;
  notices complètes.
- [ ] **Step 7 :** commit « app : terminal accessible, vérification et documentation J2b ».

---

## Reports de J2a : où ils vont

| Report (progress.md) | Sort |
|---|---|
| Format de disposition figé par la CLI | Task 4 (module partagé) |
| « Entrée pour relancer » sans `TerminalInput` | Task 2 (`TerminalRelaunch`), Task 8 (Entrée), Task 12 (bouton) |
| L'app ignore `Lagged` ; événements plus anciens après un `TerminalExited` renvoyé | Task 10 (`Pumped::Resync`, `terminal_list` fait foi) |
| OSC 8 et couleurs dynamiques absents de l'instantané | couleurs : Task 1 ; OSC 8 → J2c (rien ne s'en sert avant les liens) |
| Titre brut dans l'instantané d'attache | Task 5 (`sanitize_title` sur instantané, images, événements) |
| `TerminalDetach` | déjà fait en J2a (`Detacher` au `Drop` du flux) ; Task 7 garde le flux dans la tâche Tokio |
| `scrolled_into_history` exact historique plein / `history_reset` | Task 1 (compteur vendu), Task 5 (`history_capped_at_limit`) |
| Défauts J1 Ctrl+Maj sous Linux et Windows | Task 8 |
| M6 : repères perdus à la relance | Task 3 |
| Aide `--scrollback`, commentaire `term.rs:271` | Task 3 |
| PID réutilisé sous Windows, sauts de ligne CRLF de ConPTY | J2c (travail Windows) |

## Décisions du planificateur

1. **Effacer et réinitialiser passent par le démon**, journalisés comme marques, avec `\x0c` au PTY seulement quand
   le shell est à l'invite : l'app n'a pas d'émulateur à vider.
2. **Relance par `TerminalRelaunch`** (même identifiant, historique gardé, chemin `reborn`) plutôt que
   tuer-créer-remplacer dans la disposition : la disposition et les autres clients ne voient rien changer.
3. **`LayoutChanged` diffusé** : sans lui, un `nyris term new` app ouverte serait invisible puis écrasé.
4. **Défilement exact par un compteur dans l'alacritty vendu** (≤ 4 lignes) : sans lui, chaque ligne au-delà de 5000
   lignes d'historique est une remise à zéro et l'app perdrait son historique en permanence.
5. **Dernière sortie extraite par le démon au repère D**, gardée en texte (1 Mio au plus) et en base ; un
   redimensionnement entre C et D l'annule (« écran copié » à la place).
6. **Raccourcis** : `cmd-w` / `ctrl-shift-w` ferment le panneau dans un terminal (habitude Orca), la fenêtre
   ailleurs ; panneaux suivant / précédent sur ⌘⌥↓ / ⌘⌥↑ (tapables en AZERTY, contrairement à ⌘] / ⌘[) ; effacer,
   réinitialiser et copier le contexte sans raccourci (Orca). `cmd-k` reste la palette (pas l'effacement d'iTerm).
7. **F6 reste à l'app** dans un terminal (J1) : le F6 de htop et mc demande `{"context":"Terminal","bindings":{"f6":null}}`
   dans `keybindings.json`.
8. **Copier sous Linux et Windows : `ctrl-shift-c` seulement**, jamais `ctrl-c` (SIGINT), malgré le « Ctrl+C
   intelligent » d'Orca.
9. **Réglages du terminal dans `settings.json` seulement** (sous-clé `terminal`), lus au lancement ; la taille de
   police change par commande. Pas de section dans la fenêtre Réglages (J14, cohérent avec la décision J2a sur la
   forme des réglages).
10. **Option-comme-Alt est un booléen** : GPUI ne distingue pas Option gauche et droite.
11. **Une touche maintenue se répète** (`apple_press_and_hold_enabled = false`), comme iTerm et Terminal.app.
12. **`NewTerminal` ouvre à droite du panneau actif** (comme `nyris term new`) ; J4 en fera un nouvel onglet.
    Disposition vide au lancement : un terminal neuf dans le dossier personnel (spec §2 objectif 3, « sans écran
    d'accueil ») ; dernier panneau fermé pendant la session : état vide J1 avec l'indication ⌘T.
13. **Reportés en J2c** : liens OSC 8, recherche, titres de panneau renommables, focus qui suit la souris (défaut
    d'Orca : non), sonnerie visuelle (`TerminalBell` ignoré), défilement automatique pendant une sélection glissée.
14. **Taille des panneaux** : `sizes` en pixels logiques dans l'arbre, redistribués par gpui-kit quand la fenêtre change
    de taille ; une longueur qui ne correspond pas (ajout par la CLI) rend des parts égales.
